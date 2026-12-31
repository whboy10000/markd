//! 账号中心：主界面「登录」入口、登录 / 注册弹窗、账号菜单与后台请求调度。
//!
//! 网络请求（注册 / 登录 / 刷新 / 退出）全部通过 `markd-auth` 在后台线程里发往
//! markd-backend，结果经 mpsc 通道回到 UI 线程，界面线程不做任何阻塞 I/O。

use super::dialogs::image_insert::paint_soft_shadow;
use super::paint::{paint_crisp_rounded_stroke, paint_gradient_rounded};
use super::*;
use markd_auth::{
    AccountClient, AccountStore, AuthError, AuthResponse, LoginRequest, RegisterRequest,
    RememberStore, RememberedLogin, StoredAccount, TokenDto,
};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// 弹窗内容区宽度（卡片总宽 = 内容宽 + 左右内边距 26 × 2 = 392）。
const CONTENT_W: f32 = 340.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AuthMode {
    Login,
    Register,
}

impl AuthMode {
    fn title(self) -> &'static str {
        match self {
            AuthMode::Login => "登录 Markd",
            AuthMode::Register => "注册 Markd 账号",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            AuthMode::Login => "使用账号密码登录，管理你的设备会话",
            AuthMode::Register => "创建一个账号，注册成功后将自动登录",
        }
    }
}

/// 后台线程回传的账号任务结果。
enum AccountTask {
    Login(Result<AuthResponse, AuthError>),
    Register(Result<AuthResponse, AuthError>),
    Logout(Result<(), AuthError>),
    /// 启动时恢复上次登录态（必要时先刷新 access token 再拉一次 `/me`）。
    Resume(Result<StoredAccount, AuthError>),
}

enum AccountDialogAction {
    None,
    Close,
    Switch(AuthMode),
    Submit,
}

/// 账号相关的全部界面状态。
pub(super) struct AccountUi {
    /// 登录 / 注册弹窗是否打开。
    pub(super) dialog_open: bool,
    /// 弹窗当前处于登录还是注册页。
    pub(super) mode: AuthMode,
    pub(super) login_identifier: String,
    pub(super) login_password: String,
    pub(super) remember_me: bool,
    pub(super) reg_username: String,
    pub(super) reg_email: String,
    pub(super) reg_password: String,
    pub(super) reg_confirm: String,
    pub(super) show_password: bool,
    /// 当前表单错误提示（客户端校验或后端返回的 message）。
    pub(super) error: Option<String>,
    /// 是否有账号请求在后台进行（按钮置灰 + 转圈）。
    pub(super) busy: bool,
    /// 当前登录态；`None` 表示未登录。
    pub(super) account: Option<StoredAccount>,
    /// 弹窗打开 / 切换页签后，把键盘焦点放到第一个输入框。
    focus_first: bool,
    /// 后台任务完成后要弹的轻提示，由 `MarkdApp::account_poll` 取出并转交 `notify`。
    toast: Option<String>,
    client: AccountClient,
    store: AccountStore,
    /// 「记住账号和密码」：登录成功时保存，退出登录后仍保留，下次打开登录弹窗自动回填。
    remember: RememberStore,
    pending: Option<Receiver<AccountTask>>,
    /// 后台静默续期 access token 的请求（与 `pending` 分开，不占用登录弹窗的 busy）。
    refresh_pending: Option<TokenRefresh>,
    /// 上次发起续期的时刻，网络失败时节流重试，避免每帧打账号服务。
    last_refresh_try: Option<Instant>,
    /// 本帧前刚续期成功（云端据此重新注册并刷新官方云盘）。
    cloud_token_refreshed: bool,
}

/// 一次在途的 access token 续期任务。
struct TokenRefresh {
    rx: Receiver<Result<TokenDto, AuthError>>,
    /// 发起时使用的 refresh token；回填前比对，防止登录态已切换时写错账号。
    refresh_token: String,
}

impl Default for AccountUi {
    /// 测试 harness 用：纯内存登录态，不读写 `~/.markd/account.json`。
    fn default() -> Self {
        Self::with_store(AccountStore::in_memory())
    }
}

impl AccountUi {
    /// 正式启动用：登录态与记住的凭据存进系统钥匙串（macOS）/ 0600 文件（其它平台），
    /// `store_path` 是旧版明文 `~/.markd/account.json` 的迁移来源。
    pub(super) fn new(store_path: PathBuf) -> Self {
        Self::with_store(AccountStore::secure(store_path))
    }

    /// 测试用：登录态与记住的凭据落到指定明文件（不碰系统钥匙串，可断言文件内容与权限）。
    #[cfg(test)]
    pub(super) fn new_file_store(store_path: PathBuf) -> Self {
        Self::with_store(AccountStore::new(store_path))
    }

    fn with_store(store: AccountStore) -> Self {
        let client = AccountClient::from_env();
        // 只认同一后端地址保存的登录态（切环境后旧 token 不通用）。
        let account = store.load().filter(|a| a.base_url == client.base_url());
        // 记住的账号密码跟登录态走同一介质（钥匙串 / 同目录 remember.json / 内存）。
        let remember = store.remember_store();
        let saved = remember.load();
        Self {
            dialog_open: false,
            mode: AuthMode::Login,
            login_identifier: saved
                .as_ref()
                .map(|r| r.identifier.clone())
                .unwrap_or_default(),
            login_password: saved
                .as_ref()
                .map(|r| r.password.clone())
                .unwrap_or_default(),
            remember_me: true,
            reg_username: String::new(),
            reg_email: String::new(),
            reg_password: String::new(),
            reg_confirm: String::new(),
            show_password: false,
            error: None,
            busy: false,
            account,
            focus_first: false,
            toast: None,
            pending: None,
            refresh_pending: None,
            last_refresh_try: None,
            cloud_token_refreshed: false,
            client,
            store,
            remember,
        }
    }

    /// 把上次记住的账号密码回填到登录表单（有记住记录时勾选「记住账号和密码」）。
    fn prefill_login(&mut self) {
        match self.remember.load() {
            Some(r) => {
                self.login_identifier = r.identifier;
                self.login_password = r.password;
                self.remember_me = true;
            }
            None => {
                self.login_password.clear();
            }
        }
    }

    #[cfg(test)]
    pub(super) fn set_base_url(&mut self, base_url: &str) {
        self.client = AccountClient::new(base_url);
    }

    #[cfg(test)]
    pub(super) fn switch_mode_for_test(&mut self, mode: AuthMode) {
        self.switch_mode(mode);
    }

    /// 打开登录弹窗（总是从「登录」页开始；记住过账号密码则自动回填，便于快速登录）。
    pub(super) fn open_login(&mut self) {
        self.dialog_open = true;
        self.mode = AuthMode::Login;
        self.error = None;
        self.focus_first = true;
        self.reg_password.clear();
        self.reg_confirm.clear();
        self.show_password = false;
        self.prefill_login();
    }

    pub(super) fn close_dialog(&mut self) {
        self.dialog_open = false;
        self.error = None;
        self.focus_first = false;
        self.reg_password.clear();
        self.reg_confirm.clear();
        self.show_password = false;
        // 关闭后表单回到「记住的账号密码」状态；没记住时只清密码，保留已填账号方便下次。
        self.prefill_login();
    }

    /// 后台请求用的客户端副本（个人中心拉取登录设备等复用它）。
    pub(super) fn client_clone(&self) -> AccountClient {
        self.client.clone()
    }

    fn switch_mode(&mut self, mode: AuthMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.error = None;
        self.focus_first = true;
        self.show_password = false;
    }

    // ------------------------------------------------------------------
    // 后台任务调度
    // ------------------------------------------------------------------

    /// 启动时恢复上次登录态：有本地账号则后台校验 / 刷新 token。
    pub(super) fn restore(&mut self, ctx: &egui::Context) {
        if self.account.is_none() || self.pending.is_some() {
            return;
        }
        let Some(cached) = self.account.clone() else {
            return;
        };
        let client = self.client.clone();
        self.pending = Some(spawn_task(ctx, move || {
            AccountTask::Resume(resume_session(&client, &cached))
        }));
    }

    /// 每帧轮询后台任务（在 `App::ui` 开头调用）。
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.pending.take() {
            match rx.try_recv() {
                Ok(task) => self.apply_task(task, ctx),
                Err(TryRecvError::Empty) => self.pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    if self.busy {
                        self.busy = false;
                        self.error = Some("请求线程意外中断，请重试".to_string());
                    }
                }
            }
        }
        self.poll_refresh(ctx);
    }

    /// 回收后台静默续期结果：成功则回写 token；refresh 被服务端判定失效则清会话。
    fn poll_refresh(&mut self, ctx: &egui::Context) {
        let Some(job) = self.refresh_pending.take() else {
            return;
        };
        match job.rx.try_recv() {
            Ok(Ok(tokens)) => {
                let can_apply = self
                    .account
                    .as_ref()
                    .is_some_and(|a| a.tokens.refresh_token == job.refresh_token);
                if can_apply {
                    if let Some(acc) = self.account.as_mut() {
                        acc.tokens = tokens;
                        let stored = acc.clone();
                        let _ = self.store.save(&stored);
                    }
                    self.last_refresh_try = None;
                    self.cloud_token_refreshed = true;
                    ctx.request_repaint();
                }
            }
            Ok(Err(e)) => {
                ctx.request_repaint();
                if e.is_network() || e.status().is_some_and(|s| s >= 500) {
                    // 账号服务暂时不可达：保留会话，等节流窗口过后自动重试。
                } else if e.is_unauthorized() {
                    let had = self.account.is_some();
                    self.clear_session();
                    if had {
                        self.notify(ctx, "登录状态已过期，请重新登录".to_string());
                    }
                }
                // 其它错误（如响应解析失败）同样不贸然清会话，按节流重试。
            }
            Err(TryRecvError::Empty) => self.refresh_pending = Some(job),
            Err(TryRecvError::Disconnected) => {
                ctx.request_repaint();
            }
        }
    }

    /// 返回当前是否有可直接给官方云盘使用的 access token；快过期时顺带在后台续期。
    pub(super) fn ensure_cloud_token(&mut self, ctx: &egui::Context) -> bool {
        let expired = self
            .account
            .as_ref()
            .is_some_and(|a| a.tokens.access_expired());
        if !expired {
            return self.account.is_some();
        }
        self.spawn_token_refresh(ctx, false);
        self.account
            .as_ref()
            .is_some_and(|a| !a.tokens.access_expired())
    }

    /// 官方云盘返回鉴权失败时调用：即使本地认为 access token 未到期也强制续期一次。
    pub(super) fn force_refresh_cloud_token(&mut self, ctx: &egui::Context) {
        if self.account.is_none() || self.pending.is_some() {
            return;
        }
        self.spawn_token_refresh(ctx, true);
    }

    /// 是否刚完成一次后台续期（取走即清零）。
    pub(super) fn take_cloud_token_refreshed(&mut self) -> bool {
        std::mem::take(&mut self.cloud_token_refreshed)
    }

    fn spawn_token_refresh(&mut self, ctx: &egui::Context, force: bool) {
        if self.pending.is_some() || self.refresh_pending.is_some() {
            return;
        }
        let Some((refresh_expired, refresh_token)) = self
            .account
            .as_ref()
            .map(|a| (a.tokens.refresh_expired(), a.tokens.refresh_token.clone()))
        else {
            return;
        };
        if refresh_expired {
            self.clear_session();
            self.notify(ctx, "登录状态已过期，请重新登录".to_string());
            return;
        }
        let wait = if force {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(10)
        };
        if self.last_refresh_try.is_some_and(|t| t.elapsed() < wait) {
            return;
        }
        self.last_refresh_try = Some(Instant::now());
        let client = self.client.clone();
        let rx = spawn_refresh(ctx, {
            let refresh_token = refresh_token.clone();
            move || client.refresh(&refresh_token)
        });
        self.refresh_pending = Some(TokenRefresh { rx, refresh_token });
    }

    fn apply_task(&mut self, task: AccountTask, ctx: &egui::Context) {
        match task {
            AccountTask::Login(res) => self.finish_auth(false, res, ctx),
            AccountTask::Register(res) => self.finish_auth(true, res, ctx),
            AccountTask::Logout(res) => {
                self.busy = false;
                match res {
                    Ok(()) => {
                        self.clear_account();
                        self.notify(ctx, "已退出登录".to_string());
                    }
                    Err(e) if e.is_unauthorized() => {
                        // 服务端已经认为这个会话无效了，本地跟着清掉即可。
                        self.clear_account();
                        self.notify(ctx, "登录已失效，已退出".to_string());
                    }
                    Err(e) => self.notify(ctx, format!("退出登录失败：{e}")),
                }
            }
            AccountTask::Resume(res) => match res {
                Ok(stored) => {
                    let prev = self.account.as_ref().map(|a| a.tokens.access_token.clone());
                    if prev.as_deref() != Some(stored.tokens.access_token.as_str()) {
                        self.cloud_token_refreshed = true;
                    }
                    self.account = Some(stored.clone());
                    let _ = self.store.save(&stored);
                    self.last_refresh_try = None;
                }
                Err(e) if e.is_network() => {
                    // 后端暂时连不上：保留本地缓存的登录态，等联网后再校验。
                }
                Err(_) => {
                    // 凭证已失效（过期 / 被吊销 / 重放保护）：清掉本地登录态。
                    let had = self.account.is_some();
                    self.account = None;
                    self.store.clear();
                    if had {
                        self.notify(ctx, "登录状态已过期，请重新登录".to_string());
                    }
                }
            },
        }
    }

    fn finish_auth(
        &mut self,
        registered: bool,
        res: Result<AuthResponse, AuthError>,
        ctx: &egui::Context,
    ) {
        self.busy = false;
        match res {
            Ok(resp) => {
                // 记住这次登录用的账号和密码（注册成功则记住新注册的账号），退出后可一键回填。
                let (remember_id, remember_pwd) = if registered {
                    (
                        self.reg_username.trim().to_string(),
                        self.reg_password.clone(),
                    )
                } else {
                    (
                        self.login_identifier.trim().to_string(),
                        self.login_password.clone(),
                    )
                };
                if self.remember_me && !remember_id.is_empty() {
                    let _ = self.remember.save(&RememberedLogin {
                        identifier: remember_id.clone(),
                        password: remember_pwd,
                    });
                    self.login_identifier = remember_id;
                } else if !self.remember_me {
                    self.remember.clear();
                }
                let stored = StoredAccount {
                    user: resp.user,
                    tokens: resp.tokens,
                    base_url: self.client.base_url().to_string(),
                };
                let name = stored.user.display_name().to_string();
                self.account = Some(stored.clone());
                let _ = self.store.save(&stored);
                self.refresh_pending = None;
                self.last_refresh_try = None;
                self.cloud_token_refreshed = true;
                self.close_dialog();
                let msg = if registered {
                    format!("注册成功，欢迎 {name}")
                } else {
                    format!("欢迎回来，{name}")
                };
                self.notify(ctx, msg);
            }
            Err(e) => {
                self.error = Some(e.to_string());
            }
        }
    }

    fn clear_account(&mut self) {
        self.account = None;
        self.store.clear();
        self.refresh_pending = None;
        self.last_refresh_try = None;
    }

    /// 登录态已失效（后端返回 401）时清掉本地会话（个人中心调用）。
    pub(super) fn clear_session(&mut self) {
        self.account = None;
        self.store.clear();
        self.refresh_pending = None;
        self.last_refresh_try = None;
    }

    pub(super) fn submit_login(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let identifier = self.login_identifier.trim().to_string();
        if identifier.is_empty() {
            self.error = Some("请输入账号（用户名 / 邮箱 / 手机号）".to_string());
            return;
        }
        if self.login_password.is_empty() {
            self.error = Some("请输入密码".to_string());
            return;
        }
        let req = LoginRequest {
            identifier,
            password: self.login_password.clone(),
            remember_me: Some(self.remember_me),
            device_name: Some(default_device_name()),
            platform: Some(platform_name()),
        };
        let client = self.client.clone();
        self.error = None;
        self.busy = true;
        self.pending = Some(spawn_task(ctx, move || {
            AccountTask::Login(client.login(&req))
        }));
    }

    fn submit_register(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let username = self.reg_username.trim().to_string();
        let name_len = username.chars().count();
        if !(3..=50).contains(&name_len) {
            self.error = Some("用户名长度需在 3-50 个字符之间".to_string());
            return;
        }
        if username.chars().any(|c| c.is_whitespace() || c == '@') {
            self.error = Some("用户名不能包含空格或 @".to_string());
            return;
        }
        let pwd_len = self.reg_password.chars().count();
        if !(8..=128).contains(&pwd_len) {
            self.error = Some("密码长度需在 8-128 个字符之间".to_string());
            return;
        }
        if self.reg_password != self.reg_confirm {
            self.error = Some("两次输入的密码不一致".to_string());
            return;
        }
        let email = self.reg_email.trim();
        let req = RegisterRequest {
            username,
            password: self.reg_password.clone(),
            email: (!email.is_empty()).then(|| email.to_lowercase()),
            phone: None,
            device_name: Some(default_device_name()),
            platform: Some(platform_name()),
        };
        let client = self.client.clone();
        self.error = None;
        self.busy = true;
        self.pending = Some(spawn_task(ctx, move || {
            AccountTask::Register(client.register(&req))
        }));
    }

    pub(super) fn logout(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let Some(acc) = self.account.clone() else {
            return;
        };
        let client = self.client.clone();
        let token = acc.tokens.access_token.clone();
        self.busy = true;
        self.error = None;
        self.pending = Some(spawn_task(ctx, move || {
            AccountTask::Logout(client.logout(&token))
        }));
    }

    fn notify(&mut self, _ctx: &egui::Context, msg: String) {
        self.toast = Some(msg);
    }
}

fn spawn_task(
    ctx: &egui::Context,
    job: impl FnOnce() -> AccountTask + Send + 'static,
) -> Receiver<AccountTask> {
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let task = job();
        let _ = tx.send(task);
        ctx.request_repaint();
    });
    rx
}

/// 静默续期任务：后台线程调 `/auth/refresh`，完成后唤醒 UI 线程。
fn spawn_refresh(
    ctx: &egui::Context,
    job: impl FnOnce() -> Result<TokenDto, AuthError> + Send + 'static,
) -> Receiver<Result<TokenDto, AuthError>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let res = job();
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// 恢复登录态：access 过期先刷新；`/me` 返回 401 时（且本轮没刷新过）再用 refresh 换一次。
/// 注意已经轮换过的 refresh 绝不能再用第二次，否则后端会按「重放」吊销整条登录链。
fn resume_session(
    client: &AccountClient,
    cached: &StoredAccount,
) -> Result<StoredAccount, AuthError> {
    let mut tokens: TokenDto = cached.tokens.clone();
    if tokens.access_expired() {
        if tokens.refresh_expired() {
            return Err(AuthError::Api {
                status: 401,
                code: "INVALID_TOKEN".to_string(),
                message: "登录已过期".to_string(),
            });
        }
        tokens = client.refresh(&tokens.refresh_token)?;
    }
    match client.me(&tokens.access_token) {
        Ok(user) => Ok(StoredAccount {
            user,
            tokens,
            base_url: cached.base_url.clone(),
        }),
        Err(e) if e.is_unauthorized() => {
            if tokens.refresh_token != cached.tokens.refresh_token {
                // 本轮已经刷新过一次，新 access 仍被判 401：不要再拿新 refresh 冒险。
                return Err(e);
            }
            let tokens = client.refresh(&tokens.refresh_token)?;
            let user = client.me(&tokens.access_token)?;
            Ok(StoredAccount {
                user,
                tokens,
                base_url: cached.base_url.clone(),
            })
        }
        Err(e) => Err(e),
    }
}

fn default_device_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("COMPUTERNAME")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "Markd Desktop".to_string())
}

fn platform_name() -> String {
    std::env::consts::OS.to_string()
}

// ===========================================================================
// 调色板与基础绘制
// ===========================================================================

/// 账号弹窗 / 按钮配色：与首页 HomePalette 同一套浅 / 深色。
#[derive(Clone, Copy)]
struct AccountPalette {
    card: Color32,
    card_border: Color32,
    field: Color32,
    field_border: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    primary2: Color32,
    hover: Color32,
    mask: Color32,
    danger: Color32,
    dark: bool,
}

impl AccountPalette {
    fn from_theme(theme: &Theme) -> Self {
        let rgba = Color32::from_rgba_unmultiplied;
        if theme.kind.is_dark() {
            Self {
                card: Color32::from_rgb(29, 30, 37),
                card_border: rgba(255, 255, 255, 26),
                field: Color32::from_rgb(38, 40, 49),
                field_border: rgba(255, 255, 255, 34),
                ink: Color32::from_rgb(236, 239, 247),
                ink_soft: Color32::from_rgb(198, 205, 220),
                muted: Color32::from_rgb(140, 149, 170),
                primary: Color32::from_rgb(129, 140, 248),
                primary2: Color32::from_rgb(167, 139, 250),
                hover: rgba(255, 255, 255, 16),
                mask: Color32::from_black_alpha(150),
                danger: Color32::from_rgb(248, 113, 113),
                dark: true,
            }
        } else {
            Self {
                card: Color32::WHITE,
                card_border: rgba(15, 23, 42, 26),
                field: Color32::from_rgb(246, 247, 251),
                field_border: rgba(15, 23, 42, 34),
                ink: Color32::from_rgb(18, 24, 38),
                ink_soft: Color32::from_rgb(71, 85, 105),
                muted: Color32::from_rgb(125, 137, 158),
                primary: Color32::from_rgb(79, 70, 229),
                primary2: Color32::from_rgb(124, 58, 237),
                hover: rgba(15, 23, 42, 10),
                mask: rgba(15, 23, 42, 78),
                danger: Color32::from_rgb(220, 38, 38),
                dark: false,
            }
        }
    }

    fn rgba(&self, c: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    }

    fn soft_danger(&self) -> Color32 {
        self.rgba(self.danger, if self.dark { 30 } else { 18 })
    }

    fn hairline(&self) -> Color32 {
        self.rgba(self.ink, if self.dark { 22 } else { 16 })
    }
}

fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

/// 按字符数截断过长的昵称（最多 `max` 个字符，超出补 `…`）。
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// 未登录胶囊里的「小人」图标（圆头 + 弧形肩）。
pub(super) fn paint_person_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    painter.circle_stroke(
        egui::pos2(c.x, c.y - 2.8),
        2.4,
        egui::Stroke::new(1.4, color),
    );
    let cy = c.y + 4.4;
    let pts: Vec<egui::Pos2> = (0..=14)
        .map(|i| {
            let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 14.0);
            egui::pos2(c.x + 5.2 * a.cos(), cy + 4.2 * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(pts, egui::Stroke::new(1.4, color)));
}

fn paint_close_x(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    let s = 4.5;
    painter.add(egui::Shape::line(
        vec![egui::pos2(c.x - s, c.y - s), egui::pos2(c.x + s, c.y + s)],
        egui::Stroke::new(1.6, color),
    ));
    painter.add(egui::Shape::line(
        vec![egui::pos2(c.x + s, c.y - s), egui::pos2(c.x - s, c.y + s)],
        egui::Stroke::new(1.6, color),
    ));
}

/// 旋转的圆弧加载指示（忙碌时出现在主按钮文字左侧）。
fn paint_spinner(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    time: f64,
    color: Color32,
) {
    let start = (time * 5.2) as f32 % std::f32::consts::TAU;
    let sweep = std::f32::consts::TAU * 0.72;
    let steps = 20;
    let pts: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let a = start + sweep * (i as f32 / steps as f32);
            egui::pos2(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(pts, egui::Stroke::new(1.8, color)));
}

// ===========================================================================
// 主界面顶栏的账号入口按钮（由 home.rs 调用）
// ===========================================================================

/// 首页顶栏最右侧的账号入口：未登录是渐变「登录」胶囊，已登录是头像 + 昵称胶囊。
/// 返回 `(本帧按钮矩形, 是否被点击)`；矩形交给 `AccountUi::anchor` 用来定位账号菜单。
pub(super) fn home_account_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    account: Option<&StoredAccount>,
) -> (egui::Rect, bool) {
    let pal = AccountPalette::from_theme(theme);
    let painter = ui.painter().clone();
    match account {
        None => {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(76.0, 34.0), egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let hovered = resp.hovered();
                if hovered {
                    paint_soft_shadow(
                        &painter,
                        rect,
                        17,
                        pal.rgba(pal.primary, if pal.dark { 120 } else { 86 }),
                        4.0,
                        14.0,
                    );
                }
                paint_gradient_rounded(&painter, rect, 17, pal.primary, pal.primary2);
                if hovered {
                    painter.rect_filled(
                        rect,
                        egui::CornerRadius::same(17),
                        Color32::from_white_alpha(22),
                    );
                }
                let white = Color32::WHITE;
                let g = painter.layout_no_wrap("登录".to_string(), bold_font(13.5), white);
                let group_w = 14.0 + 6.0 + g.size().x;
                let start_x = rect.center().x - group_w * 0.5;
                paint_person_icon(
                    &painter,
                    egui::Rect::from_center_size(
                        egui::pos2(start_x + 7.0, rect.center().y),
                        egui::vec2(14.0, 14.0),
                    ),
                    white,
                );
                painter.galley(
                    egui::pos2(
                        start_x + 14.0 + 6.0,
                        rect.center().y - g.size().y * 0.5 + 0.5,
                    ),
                    g,
                    white,
                );
            }
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("登录 / 注册 Markd 账号");
            (rect, resp.clicked())
        }
        Some(acc) => {
            let name = truncate_chars(acc.user.display_name(), 8);
            let g = ui.painter().layout_no_wrap(
                name.clone(),
                egui::FontId::proportional(13.0),
                pal.ink,
            );
            let name_w = g.size().x;
            let width = 8.0 + 24.0 + 7.0 + name_w + 17.0;
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let hovered = resp.hovered();
                painter.rect_filled(
                    rect,
                    egui::CornerRadius::same(17),
                    if hovered { pal.field } else { pal.card },
                );
                paint_crisp_rounded_stroke(
                    &painter,
                    rect,
                    17,
                    1.0,
                    if hovered {
                        pal.field_border
                    } else {
                        pal.hairline()
                    },
                );
                let av = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 5.0, rect.center().y - 12.0),
                    egui::vec2(24.0, 24.0),
                );
                paint_gradient_rounded(&painter, av, 12, pal.primary, pal.primary2);
                let initial = acc.user.initial();
                let ig = painter.layout_no_wrap(initial, bold_font(11.5), Color32::WHITE);
                painter.galley(
                    av.center() - ig.size() * 0.5 + egui::vec2(0.0, 0.5),
                    ig,
                    Color32::WHITE,
                );
                let color = if hovered { pal.ink } else { pal.ink_soft };
                let g = painter.layout_no_wrap(name, egui::FontId::proportional(13.0), color);
                let tx = av.right() + 7.0;
                painter.galley(
                    egui::pos2(tx, rect.center().y - g.size().y * 0.5 + 0.5),
                    g,
                    color,
                );
                // 右侧小 chevron（向下），提示这里可以展开菜单。
                let cx = tx + name_w + 8.0;
                let cy = rect.center().y;
                painter.add(egui::Shape::line(
                    vec![
                        egui::pos2(cx - 3.5, cy - 1.5),
                        egui::pos2(cx, cy + 2.0),
                        egui::pos2(cx + 3.5, cy - 1.5),
                    ],
                    egui::Stroke::new(1.5, color),
                ));
            }
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("已登录：{}（点击打开个人中心）", acc.user.username));
            (rect, resp.clicked())
        }
    }
}

// ===========================================================================
// 账号窗口（弹窗 + 账号菜单）
// ===========================================================================

impl MarkdApp {
    /// 每帧在 `App::ui` 开头调用：回收后台账号任务的结果，并把提示转交 `notify`。
    pub(super) fn account_poll(&mut self, ctx: &egui::Context) {
        self.account.poll(ctx);
        if let Some(msg) = self.account.toast.take() {
            self.notify(ctx, msg);
        }
    }

    /// 在 `windows()` 末尾调用：画登录 / 注册弹窗（挂在所有页面之上）。
    pub(super) fn account_windows(&mut self, ctx: &egui::Context) {
        self.account_dialog_overlay(ctx);
    }

    /// 登录 / 注册弹窗（模态：暗色遮罩 + 居中卡片）。
    fn account_dialog_overlay(&mut self, ctx: &egui::Context) {
        if !self.account.dialog_open {
            return;
        }
        let pal = AccountPalette::from_theme(&self.theme);
        let mut action = AccountDialogAction::None;
        let modal = egui::Modal::new(egui::Id::unique("markd_account_modal"))
            .backdrop_color(pal.mask)
            .frame(
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.card_border))
                    .corner_radius(egui::CornerRadius::same(18))
                    .inner_margin(egui::Margin {
                        left: 26,
                        right: 26,
                        top: 24,
                        bottom: 22,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 24],
                        blur: 70,
                        spread: 0,
                        color: if pal.dark {
                            Color32::from_black_alpha(150)
                        } else {
                            Color32::from_rgba_unmultiplied(30, 40, 100, 52)
                        },
                    }),
            )
            .show(ctx, |ui| {
                self.account_dialog_ui(ui, &pal, &mut action);
            });
        if !self.account.busy
            && (modal.backdrop_response.clicked()
                || ctx.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            action = AccountDialogAction::Close;
        }
        match action {
            AccountDialogAction::None => {}
            AccountDialogAction::Close => self.account.close_dialog(),
            AccountDialogAction::Switch(mode) => self.account.switch_mode(mode),
            AccountDialogAction::Submit => match self.account.mode {
                AuthMode::Login => self.account.submit_login(ctx),
                AuthMode::Register => self.account.submit_register(ctx),
            },
        }
    }

    /// 弹窗内容：头部、登录 / 注册分段切换、表单字段、错误提示、主按钮、底部切换链接。
    fn account_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        pal: &AccountPalette,
        action: &mut AccountDialogAction,
    ) {
        ui.set_width(CONTENT_W);
        ui.set_max_width(CONTENT_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;
        let time = ui.input(|i| i.time);
        let acc = &mut self.account;
        let mode = acc.mode;
        let busy = acc.busy;

        // ---------------- 头部：品牌图标 + 标题 / 副标题 + 关闭 ---------------- //
        let (head, _) = ui.allocate_exact_size(egui::vec2(CONTENT_W, 46.0), egui::Sense::hover());
        let icon = egui::Rect::from_min_size(head.min, egui::vec2(44.0, 44.0));
        paint_gradient_rounded(ui.painter(), icon, 13, pal.primary, pal.primary2);
        let mg = ui
            .painter()
            .layout_no_wrap("M".to_string(), bold_font(21.0), Color32::WHITE);
        ui.painter().galley(
            icon.center() - mg.size() * 0.5 + egui::vec2(0.0, 0.5),
            mg,
            Color32::WHITE,
        );
        let tx = icon.right() + 12.0;
        let title = mode.title();
        ui.painter().text(
            egui::pos2(tx, head.center().y - 10.0),
            egui::Align2::LEFT_CENTER,
            title,
            bold_font(18.0),
            pal.ink,
        );
        ui.painter().text(
            egui::pos2(tx, head.center().y + 10.0),
            egui::Align2::LEFT_CENTER,
            mode.subtitle(),
            egui::FontId::proportional(12.0),
            pal.muted,
        );
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(head.right() - 15.0, head.center().y),
            egui::vec2(30.0, 30.0),
        );
        let close_resp = ui.interact(
            close_rect,
            ui.make_persistent_id(("account_dialog", "close")),
            egui::Sense::click(),
        );
        if close_resp.hovered() && !busy {
            ui.painter()
                .rect_filled(close_rect, egui::CornerRadius::same(8), pal.hover);
        }
        paint_close_x(
            ui.painter(),
            close_rect,
            if close_resp.hovered() {
                pal.ink
            } else {
                pal.muted
            },
        );
        if !busy
            && close_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("关闭 (Esc)")
                .clicked()
        {
            *action = AccountDialogAction::Close;
            return;
        }

        // ---------------- 登录 / 注册 分段切换 ---------------- //
        ui.add_space(18.0);
        let (tabs, _) = ui.allocate_exact_size(egui::vec2(CONTENT_W, 40.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(tabs, egui::CornerRadius::same(11), pal.field);
        let inner = tabs.shrink(3.0);
        let half = inner.width() * 0.5;
        for (i, (m, label)) in [(AuthMode::Login, "登录"), (AuthMode::Register, "注册")]
            .into_iter()
            .enumerate()
        {
            let rect = egui::Rect::from_min_size(
                egui::pos2(inner.left() + i as f32 * half, inner.top()),
                egui::vec2(half, inner.height()),
            );
            let selected = mode == m;
            let resp = ui.interact(
                rect,
                ui.make_persistent_id(("account_dialog", "tab", i)),
                egui::Sense::click(),
            );
            if selected {
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::same(9), pal.card);
                paint_crisp_rounded_stroke(ui.painter(), rect, 9, 1.0, pal.card_border);
            } else if resp.hovered() && !busy {
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::same(9), pal.hover);
            }
            let color = if selected {
                pal.primary
            } else if resp.hovered() && !busy {
                pal.ink
            } else {
                pal.muted
            };
            let font = if selected {
                bold_font(13.5)
            } else {
                egui::FontId::proportional(13.5)
            };
            let g = ui.painter().layout_no_wrap(label.to_string(), font, color);
            ui.painter().galley(
                rect.center() - g.size() * 0.5 + egui::vec2(0.0, 0.5),
                g,
                color,
            );
            if !busy {
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() && !selected {
                    *action = AccountDialogAction::Switch(m);
                }
            }
        }

        // ---------------- 表单字段 ---------------- //
        ui.add_space(16.0);
        let mut any_focus = false;
        match mode {
            AuthMode::Login => {
                let first = std::mem::take(&mut acc.focus_first);
                let r1 = account_field(
                    ui,
                    &mut acc.login_identifier,
                    "login_identifier",
                    "账号",
                    "用户名 / 邮箱 / 手机号",
                    pal,
                    None,
                    !busy,
                );
                if first {
                    r1.request_focus();
                }
                any_focus |= r1.has_focus();
                ui.add_space(12.0);
                let r2 = account_field(
                    ui,
                    &mut acc.login_password,
                    "login_password",
                    "密码",
                    "请输入密码",
                    pal,
                    Some(&mut acc.show_password),
                    !busy,
                );
                any_focus |= r2.has_focus();
                ui.add_space(10.0);
                remember_row(ui, &mut acc.remember_me, !busy, pal);
            }
            AuthMode::Register => {
                let first = std::mem::take(&mut acc.focus_first);
                let r1 = account_field(
                    ui,
                    &mut acc.reg_username,
                    "reg_username",
                    "用户名",
                    "3-50 个字符，不含空格和 @",
                    pal,
                    None,
                    !busy,
                );
                if first {
                    r1.request_focus();
                }
                any_focus |= r1.has_focus();
                ui.add_space(12.0);
                let r2 = account_field(
                    ui,
                    &mut acc.reg_email,
                    "reg_email",
                    "邮箱（可选）",
                    "you@example.com",
                    pal,
                    None,
                    !busy,
                );
                ui.add_space(12.0);
                let r3 = account_field(
                    ui,
                    &mut acc.reg_password,
                    "reg_password",
                    "密码",
                    "至少 8 位",
                    pal,
                    Some(&mut acc.show_password),
                    !busy,
                );
                ui.add_space(12.0);
                let r4 = account_field(
                    ui,
                    &mut acc.reg_confirm,
                    "reg_confirm",
                    "确认密码",
                    "再次输入密码",
                    pal,
                    None,
                    !busy,
                );
                any_focus |= r2.has_focus() || r3.has_focus() || r4.has_focus();
            }
        }

        // ---------------- 错误提示 ---------------- //
        if let Some(err) = acc.error.clone() {
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(pal.soft_danger())
                .stroke(egui::Stroke::new(1.0, pal.rgba(pal.danger, 64)))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin {
                    left: 12,
                    right: 12,
                    top: 9,
                    bottom: 9,
                })
                .show(ui, |ui| {
                    ui.set_min_width(CONTENT_W - 24.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(err).size(12.5).color(pal.danger))
                            .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
        }

        // ---------------- 主按钮 ---------------- //
        ui.add_space(18.0);
        let label = if busy {
            match mode {
                AuthMode::Login => "登录中…",
                AuthMode::Register => "注册中…",
            }
        } else {
            match mode {
                AuthMode::Login => "登录",
                AuthMode::Register => "注册并登录",
            }
        };
        let submit_clicked = primary_button(ui, label, busy, pal, time);
        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if !busy && (submit_clicked || (enter_pressed && any_focus)) {
            *action = AccountDialogAction::Submit;
        }

        // ---------------- 底部：切换登录 / 注册 ---------------- //
        ui.add_space(16.0);
        if let Some(next) = switch_mode_footer(ui, mode, !busy, pal) {
            *action = AccountDialogAction::Switch(next);
        }
    }
}

// ===========================================================================
// 弹窗内的控件
// ===========================================================================

/// 带标题的单行输入框：浅底圆角 + 聚焦描边光圈；密码框右侧带「显示 / 隐藏」。
#[allow(clippy::too_many_arguments)]
fn account_field(
    ui: &mut egui::Ui,
    value: &mut String,
    id_salt: &'static str,
    label: &str,
    hint: &str,
    pal: &AccountPalette,
    show_password: Option<&mut bool>,
    enabled: bool,
) -> egui::Response {
    let w = ui.available_width();
    let (label_rect, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(label_rect.left(), label_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        bold_font(12.5),
        pal.ink_soft,
    );
    ui.add_space(6.0);
    let (field, _) = ui.allocate_exact_size(egui::vec2(w, 42.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(field, egui::CornerRadius::same(11), pal.field);

    let mut show_password = show_password;
    let trailing = if show_password.is_some() { 46.0 } else { 0.0 };
    let input_rect = egui::Rect::from_min_max(
        egui::pos2(field.left() + 12.0, field.top()),
        egui::pos2(field.right() - 10.0 - trailing, field.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(input_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 0.0;
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    child.style_mut().visuals.selection.bg_fill = pal.rgba(pal.primary, 70);
    child.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.primary);
    let masked = show_password.as_deref().is_some_and(|s| !*s);
    let mut te = egui::TextEdit::singleline(value)
        .id(ui.make_persistent_id(("account_dialog", id_salt)))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::same(0))
        .desired_width(input_rect.width())
        .hint_text(hint)
        .font(egui::FontId::proportional(13.5))
        .text_color(if enabled { pal.ink } else { pal.muted });
    if masked {
        te = te.password(true);
    }
    let resp = child.add(te);
    let focused = resp.has_focus();
    if focused {
        paint_crisp_rounded_stroke(ui.painter(), field, 11, 1.0, pal.primary);
        ui.painter().rect_stroke(
            field.expand(2.5),
            egui::CornerRadius::same(13),
            egui::Stroke::new(2.0, pal.rgba(pal.primary, if pal.dark { 58 } else { 36 })),
            egui::StrokeKind::Outside,
        );
    } else {
        paint_crisp_rounded_stroke(ui.painter(), field, 11, 1.0, pal.field_border);
    }

    if let Some(show) = show_password.as_deref_mut() {
        let toggle_rect = egui::Rect::from_min_max(
            egui::pos2(field.right() - 12.0 - 40.0, field.top()),
            egui::pos2(field.right() - 8.0, field.bottom()),
        );
        let tresp = ui.interact(
            toggle_rect,
            ui.make_persistent_id(("account_dialog", id_salt, "toggle")),
            egui::Sense::click(),
        );
        let color = if tresp.hovered() && enabled {
            pal.primary
        } else {
            pal.muted
        };
        ui.painter().text(
            toggle_rect.center(),
            egui::Align2::CENTER_CENTER,
            if *show { "隐藏" } else { "显示" },
            egui::FontId::proportional(11.5),
            color,
        );
        if enabled
            && tresp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            *show = !*show;
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::Text)
}

/// 「记住我」勾选行：左勾选框 + 文案，右侧说明会话有效期。
fn remember_row(ui: &mut egui::Ui, checked: &mut bool, enabled: bool, pal: &AccountPalette) {
    let w = ui.available_width();
    let (row, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
    let resp = ui.interact(
        row,
        ui.make_persistent_id(("account_dialog", "remember_me")),
        egui::Sense::click(),
    );
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(row.left(), row.center().y - 8.0),
        egui::vec2(16.0, 16.0),
    );
    if *checked {
        paint_gradient_rounded(ui.painter(), box_rect, 5, pal.primary, pal.primary2);
        let c = box_rect.center();
        ui.painter().add(egui::Shape::line(
            vec![
                egui::pos2(c.x - 3.8, c.y + 0.2),
                egui::pos2(c.x - 1.0, c.y + 2.8),
                egui::pos2(c.x + 4.0, c.y - 2.6),
            ],
            egui::Stroke::new(1.7, Color32::WHITE),
        ));
    } else {
        ui.painter()
            .rect_filled(box_rect, egui::CornerRadius::same(5), pal.card);
        paint_crisp_rounded_stroke(
            ui.painter(),
            box_rect,
            5,
            1.0,
            if resp.hovered() && enabled {
                pal.primary
            } else {
                pal.field_border
            },
        );
    }
    ui.painter().text(
        egui::pos2(box_rect.right() + 8.0, row.center().y),
        egui::Align2::LEFT_CENTER,
        "记住账号和密码",
        egui::FontId::proportional(12.5),
        pal.ink_soft,
    );
    ui.painter().text(
        egui::pos2(row.right(), row.center().y),
        egui::Align2::RIGHT_CENTER,
        "退出后自动回填，快速登录",
        egui::FontId::proportional(11.5),
        pal.muted,
    );
    if enabled
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    {
        *checked = !*checked;
    }
}

/// 全宽渐变主按钮；`busy` 时置灰并显示转圈 + 左侧文案。
fn primary_button(
    ui: &mut egui::Ui,
    label: &str,
    busy: bool,
    pal: &AccountPalette,
    time: f64,
) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::click());
    let active = !busy;
    let hovered = resp.hovered() && active;
    if active {
        if hovered {
            paint_soft_shadow(
                ui.painter(),
                rect,
                12,
                pal.rgba(pal.primary, if pal.dark { 120 } else { 86 }),
                5.0,
                16.0,
            );
        }
        paint_gradient_rounded(ui.painter(), rect, 12, pal.primary, pal.primary2);
        if hovered {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(12),
                Color32::from_white_alpha(20),
            );
        }
    } else {
        paint_gradient_rounded(
            ui.painter(),
            rect,
            12,
            pal.rgba(pal.primary, 120),
            pal.rgba(pal.primary2, 120),
        );
    }
    let color = Color32::from_white_alpha(if active { 255 } else { 232 });
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), bold_font(14.0), color);
    let text_w = g.size().x;
    let shift = if busy { 7.0 } else { 0.0 };
    if busy {
        paint_spinner(
            ui.painter(),
            egui::pos2(rect.center().x - text_w * 0.5 - 9.0, rect.center().y),
            5.5,
            time,
            color,
        );
        ui.ctx().request_repaint_after(Duration::from_millis(70));
    }
    ui.painter().galley(
        egui::pos2(
            rect.center().x - text_w * 0.5 + shift,
            rect.center().y - g.size().y * 0.5 + 0.5,
        ),
        g,
        color,
    );
    if active {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        false
    }
}

/// 底部居中的「还没有账号？立即注册 / 已有账号？去登录」；点链接返回目标模式。
fn switch_mode_footer(
    ui: &mut egui::Ui,
    mode: AuthMode,
    enabled: bool,
    pal: &AccountPalette,
) -> Option<AuthMode> {
    let w = ui.available_width();
    let (row, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
    let (prefix, link, next) = match mode {
        AuthMode::Login => ("还没有账号？", "立即注册", AuthMode::Register),
        AuthMode::Register => ("已有账号？", "去登录", AuthMode::Login),
    };
    let pg = ui.painter().layout_no_wrap(
        prefix.to_string(),
        egui::FontId::proportional(12.5),
        pal.muted,
    );
    let lg = ui
        .painter()
        .layout_no_wrap(link.to_string(), bold_font(12.5), pal.primary);
    let gap = 4.0;
    let total = pg.size().x + gap + lg.size().x;
    let x0 = row.center().x - total * 0.5;
    ui.painter().galley(
        egui::pos2(x0, row.center().y - pg.size().y * 0.5 + 0.5),
        pg.clone(),
        pal.muted,
    );
    let link_rect = egui::Rect::from_min_size(
        egui::pos2(x0 + pg.size().x + gap, row.top()),
        egui::vec2(lg.size().x, row.height()),
    );
    let resp = ui.interact(
        link_rect,
        ui.make_persistent_id(("account_dialog", "switch_mode")),
        egui::Sense::click(),
    );
    ui.painter().galley(
        egui::pos2(link_rect.left(), row.center().y - lg.size().y * 0.5 + 0.5),
        lg,
        pal.primary,
    );
    if resp.hovered() && enabled {
        let y = row.center().y + 8.0;
        ui.painter().line_segment(
            [
                egui::pos2(link_rect.left(), y),
                egui::pos2(link_rect.right(), y),
            ],
            egui::Stroke::new(1.0, pal.primary),
        );
    }
    if enabled
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    {
        Some(next)
    } else {
        None
    }
}

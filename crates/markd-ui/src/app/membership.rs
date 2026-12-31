//! 会员体系（客户端）：会员权益缓存、套餐 / 订单 / 兑换后台任务，以及升级引导与收银台弹窗。
//!
//! 对应 `markd-backend` 的 `/api/v1/membership/*`、`/api/v1/me/membership*` 与
//! `/api/v1/payments/mock/pay`。所有网络请求都丢到后台线程，`membership_poll`
//! 每帧回收结果；权益判断读 [`EntitlementCache`]（登录后拉取快照并缓存到
//! `~/.markd/membership.json`）。
//!
//! 会员门控入口统一走 [`MarkdApp::ensure_feature`]：无权限时弹出升级引导（Paywall），
//! 未登录先拉起登录弹窗。当前接入的门控点：
//! - `export.pdf`：自研 PDF 导出无水印（免费版强制加水印）
//! - `export.image.no_watermark`：代码块 / 表格导出图片无水印（免费版在图片右下角加「Markd 免费版」水印）
//! - `ai.assistant`：右侧 AI 助手（ACP）面板

use super::*;
use markd_auth::{
    AccountClient, AuthError, CreateOrderRequest, CreateOrderResult, EntitlementCache,
    EntitlementStore, MembershipLogsResponse, MembershipSnapshotDto, MockPayResponse, OrderDto,
    OrderListResponse, PlanDto, PlansResponse, RedeemResult, format_cents,
};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

/// 通用的异步加载状态。
pub(super) enum Load<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Default for Load<T> {
    fn default() -> Self {
        Load::Idle
    }
}

impl<T> Load<T> {
    pub(super) fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
}

/// 升级引导弹窗状态：某个会员专属功能被拦截时展示。
#[derive(Debug, Clone, Default)]
pub(super) struct PaywallState {
    pub label: String,
}

/// 收银台弹窗状态。
#[derive(Debug, Clone)]
pub(super) struct CheckoutState {
    pub plan_code: String,
    pub plan_name: String,
    pub amount_cents: i64,
    /// 当前选中的支付渠道。
    pub channel: String,
    /// 后端返回的可用渠道（为空时默认 mock）。
    pub channels: Vec<String>,
    /// 已创建的订单（`None` 尚未下单）。
    pub order: Option<OrderDto>,
    pub error: Option<String>,
    pub busy: bool,
    /// 幂等键：同一轮下单重试复用，避免重复创建订单。
    pub client_request_id: String,
    /// 下次自动轮询订单状态的时间（egui `ctx.input(|i| i.time)` 秒）。
    pub next_poll_at: Option<f64>,
    /// 从「我的订单」列表点「去支付」打开（订单已存在）。
    pub existing: bool,
}

/// 兑换码弹窗状态。
#[derive(Debug, Clone, Default)]
pub(super) struct RedeemState {
    pub code: String,
    pub error: Option<String>,
    pub busy: bool,
}

enum CheckoutMsg {
    Created(Result<CreateOrderResult, AuthError>),
    Checked(Result<OrderDto, AuthError>),
    MockPaid(Result<MockPayResponse, AuthError>),
    Cancelled(Result<OrderDto, AuthError>),
}

/// 会员相关的全部客户端状态（挂在 `MarkdApp::membership`）。
pub(super) struct MembershipUi {
    store: EntitlementStore,
    /// 权益缓存（有效会员快照 + 免费基线）；`None` 表示未登录或尚未拉到快照。
    pub(super) cache: Option<EntitlementCache>,
    pub(super) plans: Load<PlansResponse>,
    pub(super) orders: Load<OrderListResponse>,
    pub(super) logs: Load<MembershipLogsResponse>,
    pub(super) snapshot_error: Option<String>,
    pub(super) paywall: Option<PaywallState>,
    pub(super) checkout: Option<CheckoutState>,
    pub(super) redeem: Option<RedeemState>,
    snapshot_pending: Option<Receiver<Result<MembershipSnapshotDto, AuthError>>>,
    plans_pending: Option<Receiver<Result<PlansResponse, AuthError>>>,
    pub(super) orders_pending: Option<Receiver<Result<OrderListResponse, AuthError>>>,
    pub(super) logs_pending: Option<Receiver<Result<MembershipLogsResponse, AuthError>>>,
    /// 「我的订单」列表里取消订单的后台任务。
    cancel_pending: Option<(String, Receiver<Result<OrderDto, AuthError>>)>,
    checkout_pending: Option<Receiver<CheckoutMsg>>,
    redeem_pending: Option<Receiver<Result<RedeemResult, AuthError>>>,
    /// 当前缓存对应的登录用户 id；切换账号时据此重置。
    account_id: Option<i64>,
    /// 上次成功拉快照的 egui 时间（秒）。
    last_snapshot_at: f64,
    /// 已经触发过一次自动加载（避免同一账号每帧重复尝试）。
    auto_loaded_for: Option<i64>,
}

impl Default for MembershipUi {
    fn default() -> Self {
        Self::new(EntitlementStore::in_memory())
    }
}

impl MembershipUi {
    pub(super) fn new(store: EntitlementStore) -> Self {
        Self {
            store,
            cache: None,
            plans: Load::Idle,
            orders: Load::Idle,
            logs: Load::Idle,
            snapshot_error: None,
            paywall: None,
            checkout: None,
            redeem: None,
            snapshot_pending: None,
            plans_pending: None,
            orders_pending: None,
            logs_pending: None,
            cancel_pending: None,
            checkout_pending: None,
            redeem_pending: None,
            account_id: None,
            last_snapshot_at: f64::NEG_INFINITY,
            auto_loaded_for: None,
        }
    }

    /// 某项 boolean 权益当前是否可用（未登录 / 无缓存 / 免费基线关闭均为 false）。
    pub(super) fn has(&self, feature_key: &str) -> bool {
        self.cache.as_ref().is_some_and(|c| c.has(feature_key))
    }

    /// 当前是否是有效付费会员。
    pub(super) fn is_member(&self) -> bool {
        self.cache.as_ref().is_some_and(|c| c.is_member())
    }

    /// 当前套餐展示名（会员取套餐名，否则「免费版」；未登录为空串）。
    pub(super) fn tier_label(&self) -> String {
        match &self.cache {
            Some(c) => c.tier_label(),
            None => "免费版".to_string(),
        }
    }

    /// 快照（仅有效会员 / 已登录拉取过时存在）。
    pub(super) fn snapshot(&self) -> Option<&MembershipSnapshotDto> {
        self.cache.as_ref().map(|c| &c.snapshot)
    }

    /// 已上架的付费套餐（按 sort_order 原序，`id` 升序兜底）。
    pub(super) fn paid_plans(&self) -> Vec<&PlanDto> {
        let Some(plans) = self.plans.ready() else {
            return Vec::new();
        };
        plans.plans.iter().filter(|p| p.is_paid()).collect()
    }

    /// `free` 套餐（权益对比表的「免费版」列）。
    pub(super) fn free_plan(&self) -> Option<&PlanDto> {
        self.plans.ready()?.plans.iter().find(|p| p.tier == "free")
    }

    /// 某个套餐。
    pub(super) fn plan(&self, code: &str) -> Option<&PlanDto> {
        self.plans.ready()?.plans.iter().find(|p| p.code == code)
    }

    /// 可用支付渠道（为空回落 `["mock"]`）。
    pub(super) fn channels(&self) -> Vec<String> {
        match self.plans.ready() {
            Some(p) if !p.channels.is_empty() => p.channels.clone(),
            _ => vec!["mock".to_string()],
        }
    }

    fn reset_for_account(&mut self, uid: Option<i64>) {
        self.account_id = uid;
        self.paywall = None;
        self.checkout = None;
        self.redeem = None;
        self.orders = Load::Idle;
        self.logs = Load::Idle;
        self.snapshot_error = None;
        self.snapshot_pending = None;
        self.orders_pending = None;
        self.logs_pending = None;
        self.cancel_pending = None;
        self.checkout_pending = None;
        self.redeem_pending = None;
        self.last_snapshot_at = f64::NEG_INFINITY;
        self.auto_loaded_for = None;
        match uid {
            None => {
                self.cache = None;
                self.store.clear();
            }
            Some(id) => {
                self.cache = self
                    .store
                    .load()
                    .filter(|c| c.user_id == id && !c.snapshot.server_time.is_empty());
            }
        }
    }
}

impl MarkdApp {
    /// 某项会员权益当前是否可用（供门控点查询）。
    pub(super) fn membership_has(&self, feature_key: &str) -> bool {
        self.membership.has(feature_key)
    }

    /// 功能门控：有权限返回 `true`；否则弹出升级引导（未登录先拉起登录）并返回 `false`。
    pub(super) fn ensure_feature(
        &mut self,
        ctx: &egui::Context,
        feature_key: &str,
        label: &str,
    ) -> bool {
        // 企业能力（团队协作 / SSO / 审计 / 私有化部署）走许可凭证，不走个人会员体系
        if markd_license::ENTERPRISE_FEATURES.contains(&feature_key) {
            if self.license_enterprise_allowed(feature_key) {
                return true;
            }
            self.notify(ctx, format!("「{label}」需要商业授权，请先激活商业许可"));
            return false;
        }
        if self.membership_has(feature_key) {
            return true;
        }
        if self.account.account.is_none() {
            self.notify(ctx, format!("请先登录，开通会员后使用「{label}」"));
            self.account.open_login();
            return false;
        }
        self.membership.paywall = Some(PaywallState {
            label: label.to_string(),
        });
        false
    }

    /// 每帧轮询会员相关后台任务（在 `profile_poll` 之后调用）。
    pub(super) fn membership_poll(&mut self, ctx: &egui::Context) {
        let uid = self.account.account.as_ref().map(|a| a.user.id);
        if self.membership.account_id != uid {
            self.membership.reset_for_account(uid);
        }

        // ---- 回收快照结果 ----
        if let Some(rx) = self.membership.snapshot_pending.take() {
            match rx.try_recv() {
                Ok(res) => self.apply_member_snapshot(res),
                Err(TryRecvError::Empty) => self.membership.snapshot_pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    self.membership.snapshot_error = Some("请求线程意外中断".into());
                }
            }
        }
        // ---- 回收套餐结果 ----
        if let Some(rx) = self.membership.plans_pending.take() {
            match rx.try_recv() {
                Ok(Ok(plans)) => {
                    let free = plans
                        .plans
                        .iter()
                        .find(|p| p.tier == "free")
                        .map(|p| p.features.clone())
                        .unwrap_or_default();
                    self.membership.plans = Load::Ready(plans);
                    if let Some(cache) = self.membership.cache.clone()
                        && cache.free_features.is_empty()
                        && !free.is_empty()
                    {
                        let mut next = cache;
                        next.free_features = free;
                        self.membership.store.save(&next);
                        self.membership.cache = Some(next);
                    }
                }
                Ok(Err(e)) => self.membership.plans = Load::Failed(e.to_string()),
                Err(TryRecvError::Empty) => self.membership.plans_pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    self.membership.plans = Load::Failed("请求线程意外中断".into());
                }
            }
        }
        // ---- 回收订单列表 ----
        if let Some(rx) = self.membership.orders_pending.take() {
            match rx.try_recv() {
                Ok(Ok(list)) => self.membership.orders = Load::Ready(list),
                Ok(Err(e)) => self.membership.orders = Load::Failed(e.to_string()),
                Err(TryRecvError::Empty) => self.membership.orders_pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    self.membership.orders = Load::Failed("请求线程意外中断".into());
                }
            }
        }
        // ---- 回收流水 ----
        if let Some(rx) = self.membership.logs_pending.take() {
            match rx.try_recv() {
                Ok(Ok(list)) => self.membership.logs = Load::Ready(list),
                Ok(Err(e)) => self.membership.logs = Load::Failed(e.to_string()),
                Err(TryRecvError::Empty) => self.membership.logs_pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    self.membership.logs = Load::Failed("请求线程意外中断".into());
                }
            }
        }
        // ---- 回收兑换结果 ----
        if let Some(rx) = self.membership.redeem_pending.take() {
            match rx.try_recv() {
                Ok(Ok(res)) => {
                    if let Some(state) = self.membership.redeem.as_mut() {
                        state.busy = false;
                        state.code.clear();
                    }
                    self.membership.redeem = None;
                    let until = match res.grant.after_expires_at.as_deref() {
                        Some(t) if !res.grant.is_lifetime => {
                            format!("，有效期至 {}", super::profile::fmt_local_time(t))
                        }
                        _ if res.grant.is_lifetime => "，永久有效".to_string(),
                        _ => String::new(),
                    };
                    self.notify(ctx, format!("兑换成功：{}{until}", res.plan_name));
                    self.refresh_member_snapshot(ctx);
                    self.spawn_member_orders(ctx);
                }
                Ok(Err(e)) => {
                    if let Some(state) = self.membership.redeem.as_mut() {
                        state.busy = false;
                        state.error = Some(e.to_string());
                    }
                }
                Err(TryRecvError::Empty) => self.membership.redeem_pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    if let Some(state) = self.membership.redeem.as_mut() {
                        state.busy = false;
                        state.error = Some("请求线程意外中断".into());
                    }
                }
            }
        }
        // ---- 回收列表内「取消订单」任务 ----
        if let Some((no, rx)) = self.membership.cancel_pending.take() {
            match rx.try_recv() {
                Ok(Ok(_)) => {
                    self.notify(ctx, format!("已取消订单 {no}"));
                    self.spawn_member_orders(ctx);
                }
                Ok(Err(e)) => self.notify(ctx, format!("取消订单失败：{e}")),
                Err(TryRecvError::Empty) => self.membership.cancel_pending = Some((no, rx)),
                Err(TryRecvError::Disconnected) => {
                    self.notify(ctx, "取消订单失败：请求线程意外中断".to_string());
                }
            }
        }
        // ---- 回收收银台任务 ----
        if let Some(rx) = self.membership.checkout_pending.take() {
            match rx.try_recv() {
                Ok(msg) => self.apply_checkout_msg(ctx, msg),
                Err(TryRecvError::Empty) => self.membership.checkout_pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    if let Some(c) = self.membership.checkout.as_mut() {
                        c.busy = false;
                        c.error = Some("请求线程意外中断".into());
                    }
                }
            }
        }

        // ---- 自动加载：已登录且还没自动跑过一次 ----
        if let Some(id) = uid
            && self.membership.auto_loaded_for != Some(id)
        {
            self.membership.auto_loaded_for = Some(id);
            if matches!(self.membership.plans, Load::Idle) {
                self.spawn_member_plans(ctx);
            }
            if self.membership.cache.is_none() && self.membership.snapshot_error.is_none() {
                self.spawn_member_snapshot(ctx);
            } else if self.membership.cache.is_some() {
                self.membership.last_snapshot_at = ctx.input(|i| i.time);
            }
        }

        // ---- 收银台订单自动轮询（待支付时每 2 秒查一次） ----
        self.checkout_tick(ctx);

        // 收银台打开期间每秒重绘一次，保证倒计时刷新。
        if self
            .membership
            .checkout
            .as_ref()
            .is_some_and(|c| c.order.as_ref().is_some_and(|o| o.is_pending()))
        {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    /// 重新拉取套餐（失败后的「重试」）。
    pub(super) fn refresh_member_plans(&mut self, ctx: &egui::Context) {
        if self.membership.plans_pending.is_none() {
            self.spawn_member_plans(ctx);
        }
    }

    /// 在「我的订单」列表里取消一笔待支付订单。
    pub(super) fn cancel_member_order(&mut self, ctx: &egui::Context, no: &str) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        if self.membership.cancel_pending.is_some() {
            return;
        }
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        let no = no.to_string();
        let no2 = no.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-cancel-list".into())
            .spawn(move || {
                let _ = tx.send(client.cancel_order(&token, &no2));
                ctx2.request_repaint();
            });
        self.membership.cancel_pending = Some((no, rx));
    }

    fn apply_member_snapshot(&mut self, res: Result<MembershipSnapshotDto, AuthError>) {
        match res {
            Ok(snap) => {
                let base = self.account.client_clone().base_url().to_string();
                let plans = self.membership.plans.ready().cloned();
                let prev = self.membership.cache.clone();
                let mut cache = match (prev, plans) {
                    (Some(old), Some(plans)) if old.user_id == snap.user_id => {
                        let mut c = old.with_snapshot(snap);
                        if let Some(free) = plans.plans.iter().find(|p| p.tier == "free") {
                            c.free_features = free.features.clone();
                        }
                        c
                    }
                    (_, Some(plans)) => EntitlementCache::from_snapshot(&base, snap, &plans),
                    (Some(old), None) if old.user_id == snap.user_id => old.with_snapshot(snap),
                    (_, None) => EntitlementCache {
                        user_id: snap.user_id,
                        base_url: base.clone(),
                        snapshot: snap,
                        free_features: Vec::new(),
                        fetched_at: chrono::Utc::now().to_rfc3339(),
                    },
                };
                cache.base_url = base;
                self.membership.store.save(&cache);
                self.membership.cache = Some(cache);
                self.membership.snapshot_error = None;
                self.membership.last_snapshot_at = self.membership.last_snapshot_at.max(0.0);
            }
            Err(e) if e.is_unauthorized() => {
                // 登录态失效：和「账号与设备」一致地清掉会话并拉起登录。
                self.account.clear_session();
                self.close_profile_tab_if_open();
                self.account.open_login();
                self.membership.snapshot_error = Some("登录状态已失效，请重新登录".into());
            }
            Err(e) => {
                self.membership.snapshot_error = Some(e.to_string());
            }
        }
    }

    fn spawn_member_plans(&mut self, ctx: &egui::Context) {
        if self.membership.plans_pending.is_some() {
            return;
        }
        let client: AccountClient = self.account.client_clone();
        self.membership.plans = Load::Loading;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-plans".into())
            .spawn(move || {
                let res = client.plans();
                let _ = tx.send(res);
                ctx2.request_repaint();
            });
        self.membership.plans_pending = Some(rx);
    }

    /// 拉取（刷新）当前登录用户的会员快照。登录成功、打开个人中心、下单支付成功后调用。
    pub(super) fn refresh_member_snapshot(&mut self, ctx: &egui::Context) {
        self.spawn_member_snapshot(ctx);
    }

    fn spawn_member_snapshot(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        if self.membership.snapshot_pending.is_some() {
            return;
        }
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        self.membership.snapshot_error = None;
        self.membership.last_snapshot_at = ctx.input(|i| i.time);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-snapshot".into())
            .spawn(move || {
                let res = client.me_membership(&token);
                let _ = tx.send(res);
                ctx2.request_repaint();
            });
        self.membership.snapshot_pending = Some(rx);
    }

    /// 拉取「我的订单」列表。
    pub(super) fn spawn_member_orders(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        if self.membership.orders_pending.is_some() {
            return;
        }
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        self.membership.orders = Load::Loading;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-orders".into())
            .spawn(move || {
                let res = client.orders(&token, 50, 0);
                let _ = tx.send(res);
                ctx2.request_repaint();
            });
        self.membership.orders_pending = Some(rx);
    }

    /// 拉取会员变更流水。
    pub(super) fn spawn_member_logs(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        if self.membership.logs_pending.is_some() {
            return;
        }
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        self.membership.logs = Load::Loading;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-logs".into())
            .spawn(move || {
                let res = client.membership_logs(&token, 50);
                let _ = tx.send(res);
                ctx2.request_repaint();
            });
        self.membership.logs_pending = Some(rx);
    }

    /// 打开收银台：为某个套餐下单。
    pub(super) fn open_checkout_for_plan(&mut self, plan: &PlanDto) {
        let channels = self.membership.channels();
        let channel = channels
            .iter()
            .find(|c| c.as_str() == "mock")
            .cloned()
            .unwrap_or_else(|| channels[0].clone());
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        self.membership.checkout = Some(CheckoutState {
            plan_code: plan.code.clone(),
            plan_name: plan.name.clone(),
            amount_cents: plan.price_cents,
            channel,
            channels,
            order: None,
            error: None,
            busy: false,
            client_request_id: format!("cli-{nonce:x}"),
            next_poll_at: None,
            existing: false,
        });
    }

    /// 打开收银台：继续支付「我的订单」里已有的待支付订单。
    pub(super) fn open_checkout_for_order(&mut self, order: OrderDto) {
        let channels = self.membership.channels();
        self.membership.checkout = Some(CheckoutState {
            plan_code: order.plan_code.clone().unwrap_or_default(),
            plan_name: order
                .plan_name
                .clone()
                .unwrap_or_else(|| order.subject.clone()),
            amount_cents: order.amount_cents,
            channel: order.channel.clone(),
            channels,
            order: Some(order),
            error: None,
            busy: false,
            client_request_id: String::new(),
            next_poll_at: None,
            existing: true,
        });
    }

    fn checkout_start(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        let Some(c) = self.membership.checkout.as_mut() else {
            return;
        };
        if c.busy || c.order.is_some() {
            return;
        }
        c.busy = true;
        c.error = None;
        let req = CreateOrderRequest {
            plan_code: c.plan_code.clone(),
            channel: c.channel.clone(),
            client_request_id: Some(c.client_request_id.clone()),
        };
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-order".into())
            .spawn(move || {
                let res = client.create_order(&token, &req);
                let _ = tx.send(CheckoutMsg::Created(res));
                ctx2.request_repaint();
            });
        self.membership.checkout_pending = Some(rx);
    }

    fn checkout_check(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        let Some(c) = self.membership.checkout.as_mut() else {
            return;
        };
        let Some(order) = c.order.as_ref() else {
            return;
        };
        if c.busy {
            return;
        }
        c.busy = true;
        c.error = None;
        let no = order.out_trade_no.clone();
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-check".into())
            .spawn(move || {
                let _ = tx.send(CheckoutMsg::Checked(client.get_order(&token, &no)));
                ctx2.request_repaint();
            });
        self.membership.checkout_pending = Some(rx);
    }

    fn checkout_mock_pay(&mut self, ctx: &egui::Context) {
        let Some(c) = self.membership.checkout.as_mut() else {
            return;
        };
        let Some(order) = c.order.as_ref() else {
            return;
        };
        if c.busy {
            return;
        }
        c.busy = true;
        c.error = None;
        let no = order.out_trade_no.clone();
        let client: AccountClient = self.account.client_clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-mockpay".into())
            .spawn(move || {
                let _ = tx.send(CheckoutMsg::MockPaid(client.mock_pay(&no)));
                ctx2.request_repaint();
            });
        self.membership.checkout_pending = Some(rx);
    }

    fn checkout_cancel_order(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        let Some(c) = self.membership.checkout.as_mut() else {
            return;
        };
        let Some(order) = c.order.as_ref() else {
            return;
        };
        if c.busy {
            return;
        }
        c.busy = true;
        c.error = None;
        let no = order.out_trade_no.clone();
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-cancel".into())
            .spawn(move || {
                let _ = tx.send(CheckoutMsg::Cancelled(client.cancel_order(&token, &no)));
                ctx2.request_repaint();
            });
        self.membership.checkout_pending = Some(rx);
    }

    fn apply_checkout_msg(&mut self, ctx: &egui::Context, msg: CheckoutMsg) {
        let Some(c) = self.membership.checkout.as_mut() else {
            return;
        };
        c.busy = false;
        match msg {
            CheckoutMsg::Created(Ok(res)) => {
                c.error = None;
                c.order = Some(res.order);
                c.next_poll_at = None;
            }
            CheckoutMsg::Created(Err(e)) => c.error = Some(e.to_string()),
            CheckoutMsg::Checked(Ok(order)) => {
                let paid = order.is_paid();
                c.order = Some(order);
                if paid {
                    self.checkout_finish_paid(ctx);
                }
            }
            CheckoutMsg::Checked(Err(e)) => c.error = Some(e.to_string()),
            CheckoutMsg::MockPaid(Ok(res)) => {
                if let Some(order) = res.order {
                    c.order = Some(order);
                } else if let Some(order) = c.order.as_mut() {
                    order.status = "paid".into();
                }
                self.checkout_finish_paid(ctx);
            }
            CheckoutMsg::MockPaid(Err(e)) => c.error = Some(e.to_string()),
            CheckoutMsg::Cancelled(Ok(order)) => {
                c.order = Some(order);
                c.error = Some("订单已取消".into());
            }
            CheckoutMsg::Cancelled(Err(e)) => c.error = Some(e.to_string()),
        }
    }

    /// 支付成功：关闭收银台、刷新会员快照与订单列表并弹提示。
    fn checkout_finish_paid(&mut self, ctx: &egui::Context) {
        let Some(c) = self.membership.checkout.take() else {
            return;
        };
        let label = if c.existing || !c.plan_name.is_empty() {
            c.plan_name.clone()
        } else {
            "会员".to_string()
        };
        // 先给一个占位提示，等快照回来后再补一条带到期时间的提示。
        self.notify(ctx, format!("支付成功，已开通「{label}」"));
        self.refresh_member_snapshot(ctx);
        if self.profile_page_active() && self.profile.tab == super::profile::ProfileTab::Orders {
            self.spawn_member_orders(ctx);
        }
    }

    /// 收银台打开且有待支付订单时，每 2 秒自动查一次单。
    fn checkout_tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(c) = self.membership.checkout.as_ref() else {
            return;
        };
        let Some(order) = c.order.as_ref() else {
            return;
        };
        if !order.is_pending() || c.busy || self.membership.checkout_pending.is_some() {
            return;
        }
        // 订单已过支付时限：后端关单任务可能还没跑，这里先停掉轮询，由用户点「刷新状态」。
        if let Some(due) = c.next_poll_at
            && now < due
        {
            return;
        }
        // 防止从未设置过 `next_poll_at` 时每帧都请求。
        if let Some(c) = self.membership.checkout.as_mut() {
            c.next_poll_at = Some(now + 2.0);
        }
        self.checkout_check(ctx);
    }

    fn submit_redeem(&mut self, ctx: &egui::Context) {
        let Some(acc) = self.account.account.clone() else {
            return;
        };
        let Some(state) = self.membership.redeem.as_mut() else {
            return;
        };
        let code = state.code.trim().to_string();
        if code.is_empty() {
            state.error = Some("请输入兑换码".into());
            return;
        }
        if state.busy {
            return;
        }
        state.busy = true;
        state.error = None;
        let client: AccountClient = self.account.client_clone();
        let token = acc.tokens.access_token.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("markd-member-redeem".into())
            .spawn(move || {
                let _ = tx.send(client.redeem(&token, &code));
                ctx2.request_repaint();
            });
        self.membership.redeem_pending = Some(rx);
    }

    /// 打开兑换码弹窗（清空上次输入与错误）。
    pub(super) fn open_redeem_dialog(&mut self) {
        self.membership.redeem = Some(RedeemState::default());
    }

    /// 在 `windows()` 末尾调用：升级引导 / 收银台 / 兑换码三个模态弹窗。
    pub(super) fn membership_windows(&mut self, ctx: &egui::Context) {
        self.paywall_modal(ctx);
        self.redeem_modal(ctx);
        self.checkout_modal(ctx);
    }

    fn paywall_modal(&mut self, ctx: &egui::Context) {
        let Some(state) = self.membership.paywall.clone() else {
            return;
        };
        let pal = MemberPalette::from_theme(&self.theme);
        #[derive(PartialEq)]
        enum Act {
            None,
            Close,
            Plans,
            Redeem,
        }
        let mut act = Act::None;
        let modal = egui::Modal::new(egui::Id::unique("markd_member_paywall"))
            .backdrop_color(pal.mask)
            .frame(member_modal_frame(&pal, 18))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.style_mut().interaction.selectable_labels = false;

                // 顶部：金色会员徽标 + 标题
                ui.horizontal(|ui| {
                    let (badge, _) =
                        ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(badge.center(), 17.0, pal.gold_soft);
                    ui.painter().text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        "VIP",
                        egui::FontId::new(11.0, egui::FontFamily::Proportional),
                        pal.gold,
                    );
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("会员专属功能")
                                .size(16.5)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("开通会员，解锁 Markd 全部能力")
                                .size(11.5)
                                .color(pal.muted),
                        );
                    });
                });
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(format!(
                        "「{}」是会员专属功能，开通后即可使用。",
                        state.label
                    ))
                    .size(13.0)
                    .color(pal.text),
                );
                ui.add_space(10.0);
                let perks = [
                    "PDF / 代码块 / 表格 / 思维导图导出无水印",
                    "AI 助手（ACP 外部编码智能体）",
                    "高级主题包与会员专属模板",
                    "更高的公式识别、图床上传额度与云端存储",
                ];
                for p in perks {
                    ui.horizontal(|ui| {
                        ui.add_space(2.0);
                        ui.label(egui::RichText::new("✓").size(12.0).color(pal.gold));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(p).size(12.0).color(pal.sub));
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(12.0);
                let w = ui.available_width();
                let primary = egui::Button::new(
                    egui::RichText::new("查看会员套餐")
                        .size(13.5)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(pal.primary)
                .corner_radius(9)
                .min_size(egui::vec2(w, 38.0));
                if ui.add(primary).clicked() {
                    act = Act::Plans;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let bw = (w - 8.0) * 0.5;
                    let redeem = egui::Button::new(
                        egui::RichText::new("我有兑换码").size(12.5).color(pal.text),
                    )
                    .fill(pal.field)
                    .corner_radius(9)
                    .min_size(egui::vec2(bw, 34.0));
                    if ui.add(redeem).clicked() {
                        act = Act::Redeem;
                    }
                    ui.add_space(8.0);
                    let close = egui::Button::new(
                        egui::RichText::new("暂不需要").size(12.5).color(pal.sub),
                    )
                    .fill(pal.field)
                    .corner_radius(9)
                    .min_size(egui::vec2(bw, 34.0));
                    if ui.add(close).clicked() {
                        act = Act::Close;
                    }
                });
            });
        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            act = Act::Close;
        }
        match act {
            Act::None => {}
            Act::Close => self.membership.paywall = None,
            Act::Plans => {
                self.membership.paywall = None;
                self.open_member_center();
            }
            Act::Redeem => {
                self.membership.paywall = None;
                self.open_redeem_dialog();
            }
        }
    }

    /// 打开（或切换到）个人中心标签页并定位到「会员权益」页签。
    pub(super) fn open_member_center(&mut self) {
        self.open_profile_tab();
        self.profile.tab = super::profile::ProfileTab::Benefits;
    }

    fn checkout_modal(&mut self, ctx: &egui::Context) {
        let Some(c) = self.membership.checkout.clone() else {
            return;
        };
        let pal = MemberPalette::from_theme(&self.theme);
        #[derive(PartialEq)]
        enum Act {
            None,
            Close,
            Start,
            Check,
            MockPay,
            CancelOrder,
            Reset,
            SelectChannel(String),
        }
        let mut act = Act::None;
        let now = chrono::Utc::now();
        let modal = egui::Modal::new(egui::Id::unique("markd_member_checkout"))
            .backdrop_color(pal.mask)
            .frame(member_modal_frame(&pal, 18))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.style_mut().interaction.selectable_labels = false;

                let title = if c.existing { "订单支付" } else { "开通会员" };
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .size(16.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("关闭").size(12.0).color(pal.sub))
                                    .fill(Color32::TRANSPARENT)
                                    .frame(false),
                            )
                            .clicked()
                        {
                            act = Act::Close;
                        }
                    });
                });
                ui.add_space(12.0);

                // 套餐与金额
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(&c.plan_name)
                                .size(14.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                markd_auth::channel_label(&c.channel),
                                if c.plan_code.ends_with("lifetime") { "永久有效" } else { "单次购买，非自动续费" }
                            ))
                            .size(11.5)
                            .color(pal.muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format_cents(c.amount_cents))
                                .size(22.0)
                                .strong()
                                .color(pal.primary),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    egui::Stroke::new(1.0, pal.border),
                );
                ui.add_space(12.0);

                match &c.order {
                    None => {
                        // 选择支付渠道
                        ui.label(egui::RichText::new("支付方式").size(12.0).color(pal.sub));
                        ui.add_space(6.0);
                        for ch in &c.channels {
                            let selected = ch == &c.channel;
                            let btn = egui::Button::new(
                                egui::RichText::new(markd_auth::channel_label(ch))
                                    .size(12.5)
                                    .color(if selected { pal.primary } else { pal.text }),
                            )
                            .fill(if selected { pal.blue_soft } else { pal.field })
                            .stroke(egui::Stroke::new(
                                1.0,
                                if selected { pal.primary } else { pal.border },
                            ))
                            .corner_radius(8)
                            .min_size(egui::vec2(ui.available_width(), 34.0));
                            if ui.add(btn).clicked() && !selected {
                                act = Act::SelectChannel(ch.clone());
                            }
                            ui.add_space(6.0);
                        }
                        if c.channel == "mock" {
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new("模拟渠道仅用于本地联调：下单后可点「模拟支付成功」直接完成支付。")
                                    .size(11.0)
                                    .color(pal.muted),
                            );
                        }
                        ui.add_space(12.0);
                        let primary = egui::Button::new(
                            egui::RichText::new(format!("立即支付 {}", format_cents(c.amount_cents)))
                                .size(13.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(pal.primary)
                        .corner_radius(9)
                        .min_size(egui::vec2(ui.available_width(), 38.0));
                        if ui.add_enabled(!c.busy, primary).clicked() {
                            act = Act::Start;
                        }
                    }
                    Some(order) => {
                        // 订单信息
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("订单号").size(11.5).color(pal.muted));
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(&order.out_trade_no)
                                    .size(12.0)
                                    .color(pal.text),
                            );
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("订单状态").size(11.5).color(pal.muted));
                            ui.add_space(8.0);
                            let (label, color) = match order.status.as_str() {
                                "pending" => ("待支付", pal.gold),
                                "paid" => ("已支付", pal.ok),
                                "closed" => ("已关闭", pal.muted),
                                "failed" => ("支付失败", pal.danger),
                                "refunded" => ("已退款", pal.muted),
                                _ => ("未知", pal.muted),
                            };
                            ui.label(egui::RichText::new(label).size(12.0).strong().color(color));
                        });
                        if order.is_pending() {
                            if let Ok(due) = chrono::DateTime::parse_from_rfc3339(&order.pay_expires_at) {
                                let left = due.with_timezone(&chrono::Utc) - now;
                                let secs = left.num_seconds();
                                ui.add_space(6.0);
                                let text = if secs > 0 {
                                    format!("请在 {} 内完成支付", fmt_countdown(secs))
                                } else {
                                    "订单已超过支付时限，请重新下单".to_string()
                                };
                                ui.label(egui::RichText::new(text).size(11.5).color(pal.sub));
                            }
                        }
                        ui.add_space(12.0);

                        if order.is_pending() {
                            // 模拟支付：channel=mock 或 pay_url 指向 mock 支付地址
                            let mock_available = order.channel == "mock"
                                || order
                                    .pay_url
                                    .as_deref()
                                    .is_some_and(|u| u.contains("/payments/mock/pay"));
                            let w = ui.available_width();
                            if mock_available {
                                let pay = egui::Button::new(
                                    egui::RichText::new("模拟支付成功")
                                        .size(13.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.primary)
                                .corner_radius(9)
                                .min_size(egui::vec2(w, 38.0));
                                if ui.add_enabled(!c.busy, pay).clicked() {
                                    act = Act::MockPay;
                                }
                                ui.add_space(8.0);
                            } else {
                                if let Some(url) = order.pay_url.as_deref().filter(|u| !u.is_empty()) {
                                    ui.label(
                                        egui::RichText::new(format!("支付链接：{url}"))
                                            .size(11.0)
                                            .color(pal.sub),
                                    );
                                    ui.add_space(6.0);
                                    let copy = egui::Button::new(
                                        egui::RichText::new("复制支付链接").size(12.5).color(pal.text),
                                    )
                                    .fill(pal.field)
                                    .corner_radius(9)
                                    .min_size(egui::vec2(w, 34.0));
                                    if ui.add(copy).clicked() {
                                        ui.ctx().copy_text(url.to_string());
                                    }
                                    ui.add_space(8.0);
                                }
                                let done = egui::Button::new(
                                    egui::RichText::new("我已完成支付")
                                        .size(13.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.primary)
                                .corner_radius(9)
                                .min_size(egui::vec2(w, 38.0));
                                if ui.add_enabled(!c.busy, done).clicked() {
                                    act = Act::Check;
                                }
                                ui.add_space(8.0);
                            }
                            ui.horizontal(|ui| {
                                let bw = (w - 8.0) * 0.5;
                                let check = egui::Button::new(
                                    egui::RichText::new("刷新支付状态").size(12.5).color(pal.text),
                                )
                                .fill(pal.field)
                                .corner_radius(9)
                                .min_size(egui::vec2(bw, 34.0));
                                if ui.add_enabled(!c.busy, check).clicked() {
                                    act = Act::Check;
                                }
                                ui.add_space(8.0);
                                let cancel = egui::Button::new(
                                    egui::RichText::new("取消订单").size(12.5).color(pal.sub),
                                )
                                .fill(pal.field)
                                .corner_radius(9)
                                .min_size(egui::vec2(bw, 34.0));
                                if ui.add_enabled(!c.busy, cancel).clicked() {
                                    act = Act::CancelOrder;
                                }
                            });
                        } else if order.is_paid() {
                            ui.label(
                                egui::RichText::new("支付成功，会员权益已生效。")
                                    .size(12.5)
                                    .color(pal.ok),
                            );
                            ui.add_space(12.0);
                            let done = egui::Button::new(
                                egui::RichText::new("完成").size(13.5).strong().color(Color32::WHITE),
                            )
                            .fill(pal.primary)
                            .corner_radius(9)
                            .min_size(egui::vec2(ui.available_width(), 38.0));
                            if ui.add(done).clicked() {
                                act = Act::Close;
                            }
                        } else {
                            let text = match order.status.as_str() {
                                "closed" => "订单已关闭，如仍需开通请重新下单。",
                                "failed" => "支付失败，请重新下单。",
                                "refunded" => "该订单已退款。",
                                _ => "订单状态已变更。",
                            };
                            ui.label(egui::RichText::new(text).size(12.5).color(pal.sub));
                            ui.add_space(12.0);
                            if !c.existing {
                                let retry = egui::Button::new(
                                    egui::RichText::new("重新下单")
                                        .size(13.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.primary)
                                .corner_radius(9)
                                .min_size(egui::vec2(ui.available_width(), 38.0));
                                if ui.add(retry).clicked() {
                                    act = Act::Reset;
                                }
                                ui.add_space(8.0);
                            }
                            let close = egui::Button::new(
                                egui::RichText::new("关闭").size(12.5).color(pal.text),
                            )
                            .fill(pal.field)
                            .corner_radius(9)
                            .min_size(egui::vec2(ui.available_width(), 34.0));
                            if ui.add(close).clicked() {
                                act = Act::Close;
                            }
                        }
                    }
                }

                if c.busy {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("正在处理…").size(11.5).color(pal.muted));
                }
                if let Some(err) = c.error.as_deref()
                    && !err.is_empty()
                {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(err).size(11.5).color(pal.danger));
                }
            });
        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if !c.busy {
                act = Act::Close;
            }
        }
        if !matches!(act, Act::None) && !c.busy || matches!(act, Act::SelectChannel(_)) {
            match act {
                Act::None => {}
                Act::Close => self.membership.checkout = None,
                Act::Start => self.checkout_start(ctx),
                Act::Check => self.checkout_check(ctx),
                Act::MockPay => self.checkout_mock_pay(ctx),
                Act::CancelOrder => self.checkout_cancel_order(ctx),
                Act::Reset => {
                    if let Some(c) = self.membership.checkout.as_mut() {
                        c.order = None;
                        c.error = None;
                        c.next_poll_at = None;
                        let nonce = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_nanos())
                            .unwrap_or(0);
                        c.client_request_id = format!("cli-{nonce:x}");
                    }
                }
                Act::SelectChannel(ch) => {
                    if let Some(c) = self.membership.checkout.as_mut() {
                        c.channel = ch;
                    }
                }
            }
        }
    }

    fn redeem_modal(&mut self, ctx: &egui::Context) {
        let Some(state) = self.membership.redeem.clone() else {
            return;
        };
        let pal = MemberPalette::from_theme(&self.theme);
        #[derive(PartialEq)]
        enum Act {
            None,
            Close,
            Submit,
        }
        let mut act = Act::None;
        let modal = egui::Modal::new(egui::Id::unique("markd_member_redeem"))
            .backdrop_color(pal.mask)
            .frame(member_modal_frame(&pal, 18))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.style_mut().interaction.selectable_labels = false;
                ui.label(
                    egui::RichText::new("兑换码兑换")
                        .size(16.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("输入兑换码，兑换成功后会员时长立即生效。")
                        .size(11.5)
                        .color(pal.muted),
                );
                ui.add_space(12.0);
                let mut code = state.code.clone();
                let edit = egui::TextEdit::singleline(&mut code)
                    .hint_text("GIFT-XXXX-XXXX-XXXX-XXXX")
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(12, 10));
                let resp = ui.add(edit);
                if resp.changed() {
                    if let Some(s) = self.membership.redeem.as_mut() {
                        s.code = code.trim().to_uppercase();
                        s.error = None;
                    }
                }
                if !state.busy && resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    act = Act::Submit;
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let bw = (ui.available_width() - 8.0) * 0.5;
                    let cancel =
                        egui::Button::new(egui::RichText::new("取消").size(12.5).color(pal.sub))
                            .fill(pal.field)
                            .corner_radius(9)
                            .min_size(egui::vec2(bw, 36.0));
                    if ui.add_enabled(!state.busy, cancel).clicked() {
                        act = Act::Close;
                    }
                    ui.add_space(8.0);
                    let ok = egui::Button::new(
                        egui::RichText::new(if state.busy {
                            "兑换中…"
                        } else {
                            "立即兑换"
                        })
                        .size(13.5)
                        .strong()
                        .color(Color32::WHITE),
                    )
                    .fill(pal.primary)
                    .corner_radius(9)
                    .min_size(egui::vec2(bw, 36.0));
                    if ui.add_enabled(!state.busy, ok).clicked() {
                        act = Act::Submit;
                    }
                });
                if let Some(err) = state.error.as_deref() {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(err).size(11.5).color(pal.danger));
                }
            });
        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if !state.busy {
                act = Act::Close;
            }
        }
        match act {
            Act::None => {}
            Act::Close => self.membership.redeem = None,
            Act::Submit => self.submit_redeem(ctx),
        }
    }
}

/// 倒计时文案：`mm:ss`（超过 1 小时显示 `h:mm:ss`）。
fn fmt_countdown(secs: i64) -> String {
    let s = secs.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

// ===========================================================================
// 弹窗配色与边框
// ===========================================================================

#[derive(Clone, Copy)]
struct MemberPalette {
    mask: Color32,
    card: Color32,
    border: Color32,
    text: Color32,
    sub: Color32,
    muted: Color32,
    primary: Color32,
    blue_soft: Color32,
    field: Color32,
    danger: Color32,
    ok: Color32,
    gold: Color32,
    gold_soft: Color32,
}

impl MemberPalette {
    fn from_theme(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                mask: Color32::from_black_alpha(150),
                card: Color32::from_rgb(32, 35, 40),
                border: Color32::from_rgb(60, 64, 72),
                text: Color32::from_rgb(232, 234, 238),
                sub: Color32::from_rgb(170, 175, 183),
                muted: Color32::from_rgb(128, 133, 142),
                primary: Color32::from_rgb(74, 140, 255),
                blue_soft: Color32::from_rgb(40, 56, 86),
                field: Color32::from_rgb(42, 45, 52),
                danger: Color32::from_rgb(236, 96, 96),
                ok: Color32::from_rgb(64, 200, 116),
                gold: Color32::from_rgb(232, 176, 88),
                gold_soft: Color32::from_rgb(64, 52, 32),
            }
        } else {
            Self {
                mask: Color32::from_rgba_unmultiplied(20, 24, 40, 96),
                card: Color32::from_rgb(255, 255, 255),
                border: Color32::from_rgb(0xe6, 0xe9, 0xef),
                text: Color32::from_rgb(0x1f, 0x23, 0x29),
                sub: Color32::from_rgb(0x52, 0x59, 0x63),
                muted: Color32::from_rgb(0x8f, 0x95, 0x9e),
                primary: Color32::from_rgb(0x2a, 0x79, 0xff),
                blue_soft: Color32::from_rgb(0xee, 0xf4, 0xff),
                field: Color32::from_rgb(0xf4, 0xf5, 0xf8),
                danger: Color32::from_rgb(0xd9, 0x3d, 0x3d),
                ok: Color32::from_rgb(0x1f, 0xa8, 0x55),
                gold: Color32::from_rgb(0xc8, 0x86, 0x1e),
                gold_soft: Color32::from_rgb(0xfd, 0xf2, 0xdd),
            }
        }
    }
}

fn member_modal_frame(pal: &MemberPalette, radius: u8) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(egui::Stroke::new(1.0, pal.border))
        .corner_radius(egui::CornerRadius::same(radius))
        .inner_margin(egui::Margin {
            left: 24,
            right: 24,
            top: 22,
            bottom: 20,
        })
        .shadow(egui::epaint::Shadow {
            offset: [0, 20],
            blur: 60,
            spread: 0,
            color: Color32::from_black_alpha(110),
        })
}

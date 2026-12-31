//! Author: aurelianus <aurelianus@126.com>

//! 图床（图片托管）：把图片上传到远端仓库/存储，并下载远程图片供编辑器预览。
//!
//! 当前支持 Gitee 仓库、GitHub 仓库、阿里云 OSS 与七牛云 Kodo，设计成可扩展：新增平台时在
//! [`ImageHostKind`] 里加一个枚举值、在 [`upload`] 里加一个分派分支即可，
//! 通用配置（目录 / 保存路径模板）不需要改动。
//!
//! 安全提示：令牌与 AccessKey/SecretKey 保存在本地 `~/.markd/config.json`（明文），
//! 请勿把密钥提交进仓库；泄露后可在 Gitee「设置 → 私人令牌」、
//! GitHub「Settings → Developer settings」、阿里云「RAM 访问控制 → AccessKey」
//! 或七牛「个人面板 → 证书管理」里重新生成。

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// 单张图片上传/下载的大小上限（20 MB），避免误传超大文件把界面拖垮。
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// 支持的图床平台。新增平台时在这里加枚举值。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageHostKind {
    /// 关闭图床：插入图片仍然写本地路径。
    #[default]
    Disabled,
    /// Gitee 仓库（通过 OpenAPI v5 写入文件）。
    Gitee,
    /// GitHub 仓库（通过 REST Contents API 写入文件）。
    Github,
    /// 阿里云 OSS 对象存储（PUT Object + V1 签名）。
    Oss,
    /// 七牛云 Kodo 对象存储（表单上传 + 上传凭证）。
    Qiniu,
    /// 火山引擎 TOS 对象存储（PUT Object + TOS4-HMAC-SHA256 签名）。
    Volcengine,
    /// 百度智能云 BOS 对象存储（PUT Object + bce-auth-v1 签名）。
    Baidu,
    /// 华为云 OBS 对象存储（PUT Object + V2 签名）。
    Huawei,
    /// 腾讯云 COS 对象存储（PUT Object + v5 签名）。
    Tencent,
}

impl ImageHostKind {
    pub const ALL: [ImageHostKind; 9] = [
        ImageHostKind::Disabled,
        ImageHostKind::Gitee,
        ImageHostKind::Github,
        ImageHostKind::Oss,
        ImageHostKind::Qiniu,
        ImageHostKind::Volcengine,
        ImageHostKind::Baidu,
        ImageHostKind::Huawei,
        ImageHostKind::Tencent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ImageHostKind::Disabled => "关闭（使用本地图片）",
            ImageHostKind::Gitee => "Gitee 仓库",
            ImageHostKind::Github => "GitHub 仓库",
            ImageHostKind::Oss => "阿里云 OSS",
            ImageHostKind::Qiniu => "七牛云 Kodo",
            ImageHostKind::Volcengine => "火山引擎 TOS",
            ImageHostKind::Baidu => "百度智能云 BOS",
            ImageHostKind::Huawei => "华为云 OBS",
            ImageHostKind::Tencent => "腾讯云 COS",
        }
    }

    pub fn is_enabled(self) -> bool {
        self != ImageHostKind::Disabled
    }

    /// 拼进中文提示里的平台名。
    pub fn platform_name(self) -> &'static str {
        match self {
            ImageHostKind::Disabled => "图床",
            ImageHostKind::Gitee => "Gitee",
            ImageHostKind::Github => "GitHub",
            ImageHostKind::Oss => "阿里云 OSS",
            ImageHostKind::Qiniu => "七牛云",
            ImageHostKind::Volcengine => "火山引擎",
            ImageHostKind::Baidu => "百度智能云",
            ImageHostKind::Huawei => "华为云",
            ImageHostKind::Tencent => "腾讯云",
        }
    }
}

/// 图床配置：从 `Config` 取出后复制给后台线程，避免 UI 线程与网络线程共享状态。
#[derive(Clone, Debug)]
pub struct ImageHostConfig {
    pub kind: ImageHostKind,
    pub owner: String,
    pub repo: String,
    pub branch: String,
    /// 仓库里的图片目录，留空表示根目录。
    pub dir: String,
    /// 目录下的保存路径模板，支持 `{year}` `{month}` `{day}` `{hour}` `{minute}`
    /// `{random}` `{filename}` `{suffix}` `{.suffix}`。
    pub path_pattern: String,
    pub token: String,
    /// 可选的自定义访问前缀（如 CDN 域名）；留空时按平台默认规则生成 URL。
    pub public_base: String,
    /// GitHub 仓库是否走 jsDelivr 加速访问：开启后写进文档的是
    /// `https://cdn.jsdelivr.net/gh/<owner>/<repo>@<branch>/<path>`，否则用
    /// `raw.githubusercontent.com`；其它平台忽略。
    pub github_jsdelivr: bool,
    /// OSS 地域（已归一，如 `oss-cn-shanghai`）；其它平台忽略。
    pub oss_region: String,
    /// OSS 存储空间名（Bucket）。
    pub oss_bucket: String,
    pub oss_access_key_id: String,
    pub oss_access_key_secret: String,
    /// 七牛区域 ID（已归一，如 `z2`）；其它平台忽略。
    pub qiniu_region: String,
    /// 七牛空间名称（Bucket）。
    pub qiniu_bucket: String,
    pub qiniu_access_key: String,
    /// SecretKey：只保存在本地配置文件里，不会写进文档。
    pub qiniu_secret_key: String,
    /// 七牛空间的访问域名；写进文档的 URL 前缀，平台无法从桶名推出，必须填。
    pub qiniu_domain: String,
    /// 火山引擎 TOS 地域 ID（已归一，如 `cn-beijing`）；其它平台忽略。
    pub volc_region: String,
    /// 火山引擎 TOS 存储桶名。
    pub volc_bucket: String,
    pub volc_access_key_id: String,
    /// Secret Access Key：只保存在本地配置文件里，不会写进文档。
    pub volc_secret_access_key: String,
    /// 百度智能云 BOS 地域（已归一，如 `bj`）；其它平台忽略。
    pub bos_region: String,
    /// 百度智能云 BOS 存储桶名。
    pub bos_bucket: String,
    pub bos_access_key_id: String,
    /// Secret Access Key：只保存在本地配置文件里，不会写进文档。
    pub bos_secret_access_key: String,
    /// 华为云 OBS 区域（已归一，如 `cn-east-3`）；其它平台忽略。
    pub obs_region: String,
    /// 华为云 OBS 桶名。
    pub obs_bucket: String,
    pub obs_access_key_id: String,
    /// 秘密访问密钥：只保存在本地配置文件里，不会写进文档。
    pub obs_secret_access_key: String,
    /// 腾讯云 COS 地域（已归一，如 `ap-nanjing`）；其它平台忽略。
    pub cos_region: String,
    /// 腾讯云 COS 存储桶名（必须写成「名称-APPID」）。
    pub cos_bucket: String,
    /// SecretId：访问密钥 ID。
    pub cos_secret_id: String,
    /// SecretKey：只保存在本地配置文件里，不会写进文档。
    pub cos_secret_key: String,
}

impl ImageHostConfig {
    /// 从全局配置里取出图床所需的字段（复制一份，便于交给后台线程）。
    pub fn from_config(cfg: &crate::workspace::Config) -> Self {
        Self {
            kind: cfg.image_host,
            owner: cfg.image_host_owner.clone(),
            repo: cfg.image_host_repo.clone(),
            branch: cfg.image_host_branch.clone(),
            dir: cfg.image_host_dir.clone(),
            path_pattern: cfg.image_host_path.clone(),
            token: cfg.image_host_token.clone(),
            public_base: cfg.image_host_public_base.clone(),
            github_jsdelivr: cfg.image_host_github_jsdelivr,
            oss_region: normalize_oss_region(&cfg.image_host_oss_region),
            oss_bucket: cfg.image_host_oss_bucket.clone(),
            oss_access_key_id: cfg.image_host_oss_key_id.clone(),
            oss_access_key_secret: cfg.image_host_oss_key_secret.clone(),
            qiniu_region: normalize_qiniu_region(&cfg.image_host_qiniu_region),
            qiniu_bucket: cfg.image_host_qiniu_bucket.clone(),
            qiniu_access_key: cfg.image_host_qiniu_access_key.clone(),
            qiniu_secret_key: cfg.image_host_qiniu_secret_key.clone(),
            qiniu_domain: cfg.image_host_qiniu_domain.clone(),
            volc_region: normalize_volc_region(&cfg.image_host_volc_region),
            volc_bucket: cfg.image_host_volc_bucket.clone(),
            volc_access_key_id: cfg.image_host_volc_access_key.clone(),
            volc_secret_access_key: cfg.image_host_volc_secret_key.clone(),
            bos_region: normalize_bos_region(&cfg.image_host_bos_region),
            bos_bucket: cfg.image_host_bos_bucket.clone(),
            bos_access_key_id: cfg.image_host_bos_access_key.clone(),
            bos_secret_access_key: cfg.image_host_bos_secret_key.clone(),
            obs_region: normalize_obs_region(&cfg.image_host_obs_region),
            obs_bucket: cfg.image_host_obs_bucket.clone(),
            obs_access_key_id: cfg.image_host_obs_access_key.clone(),
            obs_secret_access_key: cfg.image_host_obs_secret_key.clone(),
            cos_region: normalize_cos_region(&cfg.image_host_cos_region),
            cos_bucket: cfg.image_host_cos_bucket.clone(),
            cos_secret_id: cfg.image_host_cos_secret_id.clone(),
            cos_secret_key: cfg.image_host_cos_secret_key.clone(),
        }
    }

    /// 检查必填项，返回给用户看的中文错误。
    pub fn validate(&self) -> Result<(), String> {
        if !self.kind.is_enabled() {
            return Err("图床未启用".to_string());
        }
        let p = self.kind.platform_name();
        if self.kind == ImageHostKind::Tencent {
            if self.cos_bucket.trim().is_empty() {
                return Err("请填写腾讯云 COS 的存储桶名（形如 名称-APPID）".to_string());
            }
            check_cos_region(&self.cos_region)?;
            if self.cos_secret_id.trim().is_empty() || self.cos_secret_key.trim().is_empty() {
                return Err("请填写腾讯云的 SecretId 与 SecretKey".to_string());
            }
            return Ok(());
        }
        if self.kind == ImageHostKind::Huawei {
            if self.obs_bucket.trim().is_empty() {
                return Err("请填写华为云 OBS 的桶名".to_string());
            }
            if let Err(e) = check_obs_region(&self.obs_region) {
                return Err(e);
            }
            if self.obs_access_key_id.trim().is_empty()
                || self.obs_secret_access_key.trim().is_empty()
            {
                return Err("请填写华为云的访问密钥 ID 与秘密访问密钥".to_string());
            }
            return Ok(());
        }
        if self.kind == ImageHostKind::Baidu {
            if self.bos_bucket.trim().is_empty() {
                return Err("请填写百度智能云 BOS 的存储桶名".to_string());
            }
            if let Err(e) = check_bos_region(&self.bos_region) {
                return Err(e);
            }
            if self.bos_access_key_id.trim().is_empty()
                || self.bos_secret_access_key.trim().is_empty()
            {
                return Err("请填写百度智能云的 AccessKey 与 Secret Access Key".to_string());
            }
            return Ok(());
        }
        if self.kind == ImageHostKind::Volcengine {
            if self.volc_bucket.trim().is_empty() {
                return Err("请填写火山引擎 TOS 的存储桶名".to_string());
            }
            if let Err(e) = check_volc_region(self.volc_region.trim()) {
                return Err(e);
            }
            if self.volc_access_key_id.trim().is_empty()
                || self.volc_secret_access_key.trim().is_empty()
            {
                return Err("请填写火山引擎的 AccessKey 与 Secret Access Key".to_string());
            }
            return Ok(());
        }
        if self.kind == ImageHostKind::Qiniu {
            if self.qiniu_bucket.trim().is_empty() {
                return Err("请填写七牛的空间名称（Bucket）".to_string());
            }
            if self.qiniu_region.trim().is_empty() {
                return Err("请填写七牛的区域，如 华南-广东（z2）".to_string());
            }
            let region = normalize_qiniu_region(&self.qiniu_region);
            if !QINIU_REGIONS.iter().any(|(id, _)| *id == region) {
                return Err(qiniu_unknown_region_error(self.qiniu_region.trim()));
            }
            if self.qiniu_access_key.trim().is_empty() || self.qiniu_secret_key.trim().is_empty() {
                return Err("请填写七牛的 AccessKey 与 SecretKey".to_string());
            }
            if self.qiniu_public_base().is_empty() {
                return Err("请填写七牛空间的访问域名，例如 xxx.hn-bkt.clouddn.com".to_string());
            }
            return Ok(());
        }
        if self.kind == ImageHostKind::Oss {
            if self.oss_bucket.trim().is_empty() {
                return Err("请填写 OSS 存储空间名（Bucket）".to_string());
            }
            if self.oss_region.trim().is_empty() {
                return Err("请填写 OSS 地域，如 oss-cn-shanghai（华东2·上海）".to_string());
            }
            if self.oss_access_key_id.trim().is_empty()
                || self.oss_access_key_secret.trim().is_empty()
            {
                return Err("请填写阿里云 AccessKey ID 与 AccessKey Secret".to_string());
            }
            return Ok(());
        }
        if self.owner.trim().is_empty() || self.repo.trim().is_empty() {
            return Err(format!("请填写 {p} 用户名和仓库名"));
        }
        if self.branch.trim().is_empty() {
            return Err("请填写分支（通常是 master）".to_string());
        }
        if self.token.trim().is_empty() {
            return Err(match self.kind {
                ImageHostKind::Github => "请填写 GitHub 令牌（需要 Contents 写权限）".to_string(),
                _ => format!("请填写 {p} 私人令牌"),
            });
        }
        Ok(())
    }

    /// 七牛访问域名（可以带 `http://` / `https://` 前缀）；没填时退回通用的自定义前缀。
    fn qiniu_public_base(&self) -> String {
        let d = self.qiniu_domain.trim();
        let raw = if d.is_empty() {
            self.public_base.trim()
        } else {
            d
        };
        raw.trim_end_matches('/').to_string()
    }

    /// 写进文档的七牛公网地址。
    fn qiniu_url(&self, key: &str) -> String {
        let base = self.qiniu_public_base();
        if base.is_empty() {
            return String::new();
        }
        // 实测：`*.clouddn.com` 这类七牛测试域名没有匹配该主名的 HTTPS 证书
        // （https 回 421、http 回 200），所以不带 scheme 时按 http 写；
        // 自定义域名（已备案、有证书）一律 https。域名里自己写了 scheme 就照用。
        let base = if base.starts_with("http://") || base.starts_with("https://") {
            base
        } else if base.ends_with(".clouddn.com") {
            format!("http://{base}")
        } else {
            format!("https://{base}")
        };
        format!("{base}/{key}")
    }
}

/// 归一 OSS 地域写法：用户在控制台看到的是「华东2（上海）」，
/// 而拼域名要的是 `oss-cn-shanghai`。常见写法都收一下：
/// 完整 endpoint、带桶名的三级域名、`cn-shanghai`、控制台中文名。
pub fn normalize_oss_region(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if let Some(named) = oss_region_by_chinese(&s) {
        return named.to_string();
    }
    let s = s
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_matches('/');
    // `markd-markd.oss-cn-shanghai.aliyuncs.com` → 从 `oss-` 段起截取。
    let core = s.trim_end_matches(".aliyuncs.com").trim_end_matches("/");
    let region = match core.find("oss-") {
        Some(i) => &core[i..],
        None => core,
    };
    // 只认「oss-xxx」「xxx」两种形态里像地域名的那部分，避免把整串带进去。
    let region = region.split('.').next().unwrap_or(region);
    if region.is_empty() {
        return String::new();
    }
    if region.starts_with("oss-") {
        region.to_string()
    } else if region.starts_with("cn-")
        || region.starts_with("ap-")
        || region.starts_with("us-")
        || region.starts_with("eu-")
        || region.starts_with("me-")
        || region.starts_with("rus-")
    {
        format!("oss-{region}")
    } else {
        // 认不出来就原样留着，让上传失败时错误里带上这个地域名，比静默改写诚实。
        region.to_string()
    }
}

/// 阿里云控制台上的中文地域名 → endpoint 地域 ID。
fn oss_region_by_chinese(s: &str) -> Option<&'static str> {
    // 控制台写成「华东2（上海）」，括号有全角/半角两种，先只留汉字和数字。
    let key: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || '\u{4e00}' <= *c && *c <= '\u{9fff}')
        .collect();
    const TABLE: [(&str, &str); 10] = [
        ("华东1杭州", "oss-cn-hangzhou"),
        ("华东2上海", "oss-cn-shanghai"),
        ("华北1青岛", "oss-cn-qingdao"),
        ("华北2北京", "oss-cn-beijing"),
        ("华北3张家口", "oss-cn-zhangjiakou"),
        ("华北5呼和浩特", "oss-cn-huhehaote"),
        ("华南1深圳", "oss-cn-shenzhen"),
        ("西南1成都", "oss-cn-chengdu"),
        ("香港", "oss-cn-hongkong"),
        ("新加坡", "oss-ap-southeast-1"),
    ];
    TABLE
        .iter()
        .find(|(name, _)| key == *name)
        .map(|(_, id)| *id)
}

/// 保存路径模板用到的日期时间与随机后缀（本地时区）。
#[derive(Clone, Debug)]
pub struct DateTimeParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    /// 每次上传换一个 6 位十六进制，供 `{random}` 占位符防撞名。
    pub random: String,
}

/// 模板里 `{filename}` `{suffix}` 需要的文件名信息（不含目录）。
#[derive(Clone, Copy, Debug)]
pub struct NameParts<'a> {
    pub stem: &'a str,
    /// 小写扩展名，不含点。
    pub suffix: &'a str,
}

fn now_parts() -> DateTimeParts {
    use chrono::{Datelike, Local, Timelike};
    let now = Local::now();
    DateTimeParts {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        hour: now.hour(),
        minute: now.minute(),
        random: random_suffix(),
    }
}

/// 时钟位与进程内序号如何合成一个 24 位散列值（`random_suffix` 的全部算术，拆出来才测得到）。
/// 只能相加，不能异或：序号 +1 恰好顶掉时钟进位的同一格时，异或会把两次变化互相抵消，
/// 后缀一模一样（CI 实测三连发报出过 `b9f5ee b9f5ee b9f5ed`）。
/// 相加则「时钟增量 + 序号增量」严格为正，24 位回绕一圈要 2^24 格 × 2^17ns ≈ 36 分钟，
/// 同一轮上传里不可能撞上。
fn suffix_mix(nanos: u64, seq: u64) -> u64 {
    nanos.rotate_right(17).wrapping_add(seq)
}

/// 随机后缀：纳秒时间戳与进程内自增序号混合后取 6 位十六进制。
/// 必须先把时间戳的高位转到低位再混合：直接 `nanos + seq` 的话，
/// 掩码会把序号整个丢掉，两次调用只要相隔 16.7ms 的整数倍就撞出同一个后缀。
fn random_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    hex_suffix(suffix_mix(nanos, SEQ.fetch_add(1, Ordering::Relaxed)))
}

/// 取低 24 位写成 6 位小写十六进制：宽度固定，模板拼出来的路径才对得齐。
fn hex_suffix(mix: u64) -> String {
    format!("{:06x}", mix & 0x00ff_ffff)
}

/// 展开保存路径模板：`{year}` `{month}` `{day}` `{hour}` `{minute}` `{random}`
/// `{filename}` `{suffix}` `{.suffix}`。
/// 结果按 `/` 分段清理：去掉空段、`.`/`..`，不安全字符替换成 `-`。
pub fn render_path_pattern(pattern: &str, name: NameParts, t: &DateTimeParts) -> String {
    let replaced = pattern
        .replace("{year}", &format!("{:04}", t.year))
        .replace("{month}", &format!("{:02}", t.month))
        .replace("{day}", &format!("{:02}", t.day))
        .replace("{hour}", &format!("{:02}", t.hour))
        .replace("{minute}", &format!("{:02}", t.minute))
        .replace("{random}", &t.random)
        .replace("{filename}", name.stem)
        .replace("{.suffix}", &format!(".{}", name.suffix))
        .replace("{suffix}", name.suffix);
    replaced
        .split('/')
        .filter_map(|segment| {
            let s: String = segment
                .trim()
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            let s = s.trim_matches('-').to_string();
            (!s.is_empty() && s != "." && s != "..").then_some(s)
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// 上传到仓库里的完整对象路径：`<目录>/<模板展开>/<文件名>`。
/// 模板里写了 `{filename}` 时，文件名已经由模板展开出来，不再追加。
pub fn object_path(cfg: &ImageHostConfig, file_name: &str, t: &DateTimeParts) -> String {
    let dir = cfg.dir.trim().trim_matches('/');
    let sub = render_path_pattern(&cfg.path_pattern, name_parts(file_name), t);
    let mut segs: Vec<&str> = vec![dir, sub.as_str()];
    if !pattern_has_name(&cfg.path_pattern) {
        segs.push(file_name);
    }
    segs.iter()
        .map(|s| s.trim_matches('/'))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// 设置页展示用的路径示例（按当前时间 + 示例文件名，与真实上传同一条命名规则）。
pub fn path_preview(cfg: &ImageHostConfig) -> String {
    let mut t = now_parts();
    // 随机后缀写成固定值：示例每帧重算，跟着变会让界面文字跳动。
    t.random = "a1b2c3".to_string();
    let name = if pattern_has_name(&cfg.path_pattern) {
        "example.png"
    } else {
        "1730000000000-example.png"
    };
    object_path(cfg, name, &t)
}

/// 模板里是否自己写了文件名：写了就不再自动加毫秒时间戳前缀。
fn pattern_has_name(pattern: &str) -> bool {
    pattern.contains("{filename}")
}

/// 文件名的主干与扩展名（给 `{filename}` / `{suffix}` 用）。
fn name_parts(file_name: &str) -> NameParts<'_> {
    let p = Path::new(file_name);
    NameParts {
        stem: p.file_stem().and_then(|s| s.to_str()).unwrap_or_default(),
        suffix: p.extension().and_then(|e| e.to_str()).unwrap_or_default(),
    }
}

/// 上传一张图片，返回可直接写进 Markdown 的公网 URL。
///
/// `original_name` 只用来生成远端文件名，真正的图片内容取 `bytes`。
pub fn upload(cfg: &ImageHostConfig, original_name: &str, bytes: &[u8]) -> Result<String, String> {
    cfg.validate()?;
    if bytes.is_empty() {
        return Err("图片内容为空".to_string());
    }
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!(
            "图片太大（{} MB），图床上限 {} MB",
            bytes.len() / 1024 / 1024,
            MAX_IMAGE_BYTES / 1024 / 1024
        ));
    }
    let name = remote_name_for(cfg, original_name);
    let path = object_path(cfg, &name, &now_parts());
    match cfg.kind {
        ImageHostKind::Gitee => upload_gitee(cfg, &path, bytes),
        ImageHostKind::Github => upload_github(cfg, &path, bytes),
        ImageHostKind::Oss => upload_oss(cfg, &path, bytes),
        ImageHostKind::Qiniu => upload_qiniu(cfg, &path, bytes),
        ImageHostKind::Volcengine => upload_volc(cfg, &path, bytes),
        ImageHostKind::Baidu => upload_bos(cfg, &path, bytes),
        ImageHostKind::Huawei => upload_obs(cfg, &path, bytes),
        ImageHostKind::Tencent => upload_cos(cfg, &path, bytes),
        ImageHostKind::Disabled => Err("图床未启用".to_string()),
    }
}

/// 判断上传失败是否值得退避重试：只重试限流、超时、5xx 和网络层失败，
/// 配置错误（401/403/404、桶名写错、校验失败）重试多少次都没用，直接返回。
fn is_retryable_upload_error(msg: &str) -> bool {
    if let Some(code) = http_status_in(msg) {
        return code == 408 || code == 425 || code == 429 || (500..600).contains(&code);
    }
    let lower = msg.to_ascii_lowercase();
    is_network_upload_error(msg) || lower.contains("temporarily") || lower.contains("rate limit")
}

/// 从错误文案里提取 `HTTP <code>` 状态码（有的话）。
fn http_status_in(msg: &str) -> Option<u16> {
    let pos = msg.find("HTTP ")?;
    let digits: String = msg[pos + 5..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u16>().ok()
}

/// 是否是「根本没连上服务器」一类的网络层错误（区别于已经拿到 HTTP 状态码的服务端错误）。
fn is_network_upload_error(msg: &str) -> bool {
    if http_status_in(msg).is_some() {
        return false;
    }
    let lower = msg.to_ascii_lowercase();
    msg.contains("网络请求失败")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("connection")
        || lower.contains("network")
        || lower.contains("dns")
        || lower.contains("resolve")
        || lower.contains("unreachable")
        || lower.contains("temporarily")
        || lower.contains("rate limit")
}

/// 无网络（或探测不到可用网络）时返回给用户的文案；应用层用
/// [`is_offline_upload_error`] 判断，避免再套一层「图片上传失败」变成重复提示。
pub fn offline_upload_message(detail: &str) -> String {
    let detail = detail.trim();
    if detail.is_empty() {
        "当前无网络连接，图片上传已取消（已保留本地图片）。请检查网络连接后重试。".to_string()
    } else {
        format!(
            "当前无网络连接，图片上传已取消（已保留本地图片）。请检查网络连接后重试（{detail}）。"
        )
    }
}

/// 上传失败文案是否属于「无网络」类，方便 UI 直接展示精简后的可操作提示。
pub fn is_offline_upload_error(msg: &str) -> bool {
    msg.starts_with("当前无网络连接")
}

/// 探测本机是否还有可用网络：IPv4 与 IPv6 公共目标交错尝试，
/// 任意一个能建立 TCP 连接就认为有网。纯 IPv6 环境不会被误判离线。
pub fn network_available() -> bool {
    markd_core_net::probe::network_available()
}

#[cfg(test)]
fn probe_network_addresses(addrs: &[std::net::SocketAddr], timeout: std::time::Duration) -> bool {
    markd_core_net::probe_any_address(addrs, timeout)
}

/// 带退避重试的执行器：最多 `max_attempts` 次，仅对 `is_retryable_upload_error`
/// 认定的暂时性错误重试；`sleep` 抽出来供测试注入零等待。
#[cfg(test)]
fn with_upload_retry<T>(
    mut attempt: impl FnMut() -> Result<T, String>,
    max_attempts: usize,
    base_delay_ms: u64,
    mut sleep: impl FnMut(u64),
) -> Result<T, String> {
    let max_attempts = max_attempts.max(1);
    let mut last = String::new();
    for i in 0..max_attempts {
        match attempt() {
            Ok(v) => return Ok(v),
            Err(e) => {
                let retryable = is_retryable_upload_error(&e);
                last = e;
                if !retryable || i + 1 >= max_attempts {
                    return Err(last);
                }
                // 指数退避：400ms、800ms；429 限流或弱网时给服务端一点恢复时间。
                let delay = base_delay_ms.saturating_mul(1u64 << i.min(4));
                sleep(delay);
            }
        }
    }
    Err(last)
}

/// 带网络探测的上传重试：
/// - 重试前先快速探测是否有网；断网直接返回 [`offline_upload_message`]，不白等网络超时；
/// - 有网时遇到 429 / 5xx / 超时 / 连接中断按指数退避自动重传（最多 5 次，约 10.6 秒窗口）；
/// - 重传途中发现网络断开（探测不到网络）也立刻停止并给出无网络提示；
/// - 配置类错误（401/403/400 等）不重试，直接返回。
fn with_upload_retry_online<T>(
    mut attempt: impl FnMut() -> Result<T, String>,
    max_attempts: usize,
    base_delay_ms: u64,
    max_delay_ms: u64,
    mut sleep: impl FnMut(u64),
    mut online: impl FnMut() -> bool,
) -> Result<T, String> {
    let max_attempts = max_attempts.max(1);
    if !online() {
        return Err(offline_upload_message(""));
    }
    let mut last = String::new();
    for i in 0..max_attempts {
        match attempt() {
            Ok(v) => return Ok(v),
            Err(e) => {
                let retryable = is_retryable_upload_error(&e);
                last = e;
                if !retryable {
                    return Err(last);
                }
                // 网络层失败时先探一下网络：真断网了就没必要一轮轮空等退避。
                if is_network_upload_error(&last) && !online() {
                    return Err(offline_upload_message(&last));
                }
                if i + 1 >= max_attempts {
                    return Err(format!("已自动重试 {} 次仍失败：{}", i + 1, last));
                }
                // 指数退避：800ms、1.6s、3.2s、5s（封顶），给弱网/限流一点恢复时间。
                let delay = base_delay_ms
                    .saturating_mul(1u64 << i.min(4))
                    .min(max_delay_ms);
                sleep(delay);
            }
        }
    }
    Err(last)
}

/// 上传图片并在遇到 429 / 5xx / 网络波动时自动退避重试。
///
/// 正式上传入口：先探测网络（断网立即失败并提示用户），有网时最多重试 5 次
/// （退避 800ms、1.6s、3.2s、5s）；重传过程中断网也会提前停止并返回无网络提示。
/// 应用层所有图床上传（单张插入、右键重传、批量上云、测试上传）都应走这个入口，
/// 直接调用 [`upload`] 不会重试。
pub fn upload_with_retry(
    cfg: &ImageHostConfig,
    original_name: &str,
    bytes: &[u8],
) -> Result<String, String> {
    with_upload_retry_online(
        || upload(cfg, original_name, bytes),
        5,
        800,
        5_000,
        |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
        network_available,
    )
}

/// 远端文件名：模板写了 `{filename}` 就用清理过的原名（日期与随机数由模板负责），
/// 否则加毫秒时间戳前缀避免同名覆盖。
fn remote_name_for(cfg: &ImageHostConfig, original: &str) -> String {
    if pattern_has_name(&cfg.path_pattern) {
        let stem = safe_stem(original);
        format!("{stem}.{}", safe_suffix(original))
    } else {
        remote_name(original)
    }
}

/// 远端文件名：毫秒时间戳 + ASCII 化后的原名，避免中文/空格/同名覆盖。
pub fn remote_name(original: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{stamp}-{}.{}", safe_stem(original), safe_suffix(original))
}

/// 原名主干的 ASCII 清理版：中文/空格换成 `-`，去首尾 `-`，最长 40 字符。
fn safe_stem(original: &str) -> String {
    let stem = Path::new(original)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let safe: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe = safe.trim_matches('-');
    let safe = if safe.is_empty() { "image" } else { safe };
    safe.chars().take(40).collect()
}

/// 扩展名小写版；不是支持的图片格式（或缺失）时回退 `png`。
fn safe_suffix(original: &str) -> String {
    Path::new(original)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp"))
        .unwrap_or_else(|| "png".to_string())
}

/// 上传一张 1×1 的测试图片，验证配置是否可用（设置页「测试上传」按钮）。
pub fn test_upload(cfg: &ImageHostConfig) -> Result<String, String> {
    // 1×1 透明 PNG，固定内容，不依赖本地文件。
    const TEST_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xFC,
        0xCF, 0xC0, 0x50, 0x0F, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xA9, 0x8C, 0x21, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    upload_with_retry(cfg, &format!("markd-selftest-{stamp}.png"), TEST_PNG)
}

/// 判断图片地址是否是 http(s) 远程地址（否则按本地文件处理）。
pub fn is_remote(url: &str) -> bool {
    let u = url.trim_start().to_ascii_lowercase();
    u.starts_with("http://") || u.starts_with("https://")
}

fn gitee_endpoint(cfg: &ImageHostConfig, path: &str) -> String {
    format!(
        "https://gitee.com/api/v5/repos/{}/{}/contents/{}",
        cfg.owner.trim(),
        cfg.repo.trim(),
        path
    )
}

fn gitee_public_url(cfg: &ImageHostConfig, path: &str) -> String {
    if !cfg.public_base.trim().is_empty() {
        return format!("{}/{}", cfg.public_base.trim().trim_end_matches('/'), path);
    }
    format!(
        "https://gitee.com/{}/{}/raw/{}/{}",
        cfg.owner.trim(),
        cfg.repo.trim(),
        cfg.branch.trim(),
        path
    )
}

/// 图床请求统一走显式双栈客户端（短建连超时 + IPv6/IPv4 自动回退）。
fn image_host_agent() -> ureq::Agent {
    markd_core_net::dual_stack_builder!()
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into()
}

fn upload_gitee(cfg: &ImageHostConfig, path: &str, bytes: &[u8]) -> Result<String, String> {
    use base64::Engine as _;

    let name = path.rsplit('/').next().unwrap_or(path);
    let body = serde_json::json!({
        "access_token": cfg.token.trim(),
        "content": base64::engine::general_purpose::STANDARD.encode(bytes),
        "message": format!("markd: 上传图片 {name}"),
        "branch": cfg.branch.trim(),
    });
    let agent = image_host_agent();
    let mut resp = agent
        .post(&gitee_endpoint(cfg, path))
        .header("User-Agent", "markd-image-host/1.0")
        .header("Content-Type", "application/json")
        .send_json(&body)
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => {
                format!("Gitee 返回 HTTP {code}（请检查令牌权限、用户名和仓库名）")
            }
            other => format!("网络请求失败：{other}"),
        })?;
    let status = resp.status();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "Gitee 上传失败（HTTP {}）：{}",
            status.as_u16(),
            brief(&text)
        ));
    }
    // 优先使用接口返回的 download_url；解析失败时按仓库规则自行拼接。
    let download = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("content")
                .and_then(|c| c.get("download_url"))
                .and_then(|u| u.as_str())
                .map(str::to_string)
        });
    Ok(download.unwrap_or_else(|| gitee_public_url(cfg, path)))
}

fn github_endpoint(cfg: &ImageHostConfig, path: &str) -> String {
    format!(
        "https://api.github.com/repos/{}/{}/contents/{}",
        cfg.owner.trim(),
        cfg.repo.trim(),
        path
    )
}

/// jsDelivr 的 GitHub 镜像地址：`https://cdn.jsdelivr.net/gh/<owner>/<repo>@<branch>/<path>`。
/// 只适合公开仓库，单文件不能超过 20MB（与 [`MAX_IMAGE_BYTES`] 一致）。
fn github_jsdelivr_url(cfg: &ImageHostConfig, path: &str) -> String {
    format!(
        "https://cdn.jsdelivr.net/gh/{}/{}@{}/{}",
        cfg.owner.trim(),
        cfg.repo.trim(),
        cfg.branch.trim(),
        path
    )
}

fn github_public_url(cfg: &ImageHostConfig, path: &str) -> String {
    if !cfg.public_base.trim().is_empty() {
        return format!("{}/{}", cfg.public_base.trim().trim_end_matches('/'), path);
    }
    if cfg.github_jsdelivr {
        return github_jsdelivr_url(cfg, path);
    }
    format!(
        "https://raw.githubusercontent.com/{}/{}/{}/{}",
        cfg.owner.trim(),
        cfg.repo.trim(),
        cfg.branch.trim(),
        path
    )
}

/// GitHub 常见状态码对应的中文补充说明。
fn github_hint(code: u16) -> &'static str {
    match code {
        401 => "（令牌无效或已过期，请重新生成）",
        403 => "（令牌没有 Contents 写权限，或触发了频率限制）",
        404 => "（用户名、仓库或分支不对；私有仓库要确认令牌能访问它）",
        409 => "（该路径已有同名文件且 SHA 对不上，稍后重试）",
        422 => "（保存路径模板展开出的文件名不合法，或仓库还是空的）",
        _ => "（请检查令牌权限、用户名和仓库名）",
    }
}

/// 一次 Contents API 写入的失败原因。
enum GithubError {
    /// GitHub 回了非 2xx。
    Status(u16),
    /// 请求本身没发出去（DNS/超时/TLS）。
    Transport(String),
}

impl GithubError {
    fn message(&self) -> String {
        match self {
            GithubError::Status(code) => {
                format!("GitHub 上传失败（HTTP {code}）：{}", github_hint(*code))
            }
            GithubError::Transport(e) => format!("网络请求失败：{e}"),
        }
    }
}

/// Contents API 的请求体。`sha` 只在覆盖已存在的文件时才给（实测缺了回 422）。
fn github_body(
    cfg: &ImageHostConfig,
    path: &str,
    bytes: &[u8],
    sha: Option<&str>,
) -> serde_json::Value {
    use base64::Engine as _;

    let name = path.rsplit('/').next().unwrap_or(path);
    let mut body = serde_json::json!({
        "message": format!("markd: 上传图片 {name}"),
        "content": base64::engine::general_purpose::STANDARD.encode(bytes),
        "branch": cfg.branch.trim(),
    });
    if let Some(sha) = sha {
        body["sha"] = serde_json::Value::String(sha.to_string());
    }
    body
}

/// 发一次写入请求，成功返回响应体文本。
fn github_put(
    cfg: &ImageHostConfig,
    path: &str,
    bytes: &[u8],
    sha: Option<&str>,
) -> Result<String, GithubError> {
    let agent = image_host_agent();
    let mut resp = agent
        .put(&github_endpoint(cfg, path))
        .header("Authorization", format!("Bearer {}", cfg.token.trim()))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "markd-image-host/1.0")
        .send_json(github_body(cfg, path, bytes, sha))
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => GithubError::Status(code),
            other => GithubError::Transport(other.to_string()),
        })?;
    let status = resp.status();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !status.is_success() {
        return Err(GithubError::Status(status.as_u16()));
    }
    Ok(text)
}

/// 读回同路径已有文件的 SHA：GitHub 覆盖写必须带上它。读不到返回 None。
fn github_existing_sha(cfg: &ImageHostConfig, path: &str) -> Option<String> {
    let url = format!("{}?ref={}", github_endpoint(cfg, path), cfg.branch.trim());
    let agent = image_host_agent();
    let mut resp = agent
        .get(&url)
        .header("Authorization", format!("Bearer {}", cfg.token.trim()))
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "markd-image-host/1.0")
        .call()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.body_mut().read_to_string().ok()?;
    github_sha_of(&text)
}

/// 从 Contents API 的响应里取文件 SHA。
fn github_sha_of(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    // 直接 GET 单个文件时 SHA 在顶层，且 `content` 是 base64 字符串（不是对象，
    // 拿它当对象找 sha 会得到 None）；写入响应里文件信息才放在 `content` 对象下。
    let top = v.get("sha").and_then(|s| s.as_str());
    let nested = v
        .get("content")
        .and_then(|c| c.get("sha"))
        .and_then(|s| s.as_str());
    top.or(nested).map(str::to_string)
}

/// 上传后的公网地址：优先用接口回的 `download_url`，缺失时按仓库规则拼。
/// 开了 jsDelivr 加速（且没填自定义访问前缀）时不用 `download_url`——它始终是
/// `raw.githubusercontent.com`，改按 `github_public_url` 拼镜像地址。
fn github_url(cfg: &ImageHostConfig, path: &str, body: &str) -> String {
    if cfg.github_jsdelivr {
        return github_public_url(cfg, path);
    }
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.get("content")
                .and_then(|c| c.get("download_url"))
                .and_then(|u| u.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| github_public_url(cfg, path))
}

fn upload_github(cfg: &ImageHostConfig, path: &str, bytes: &[u8]) -> Result<String, String> {
    let body = match github_put(cfg, path, bytes, None) {
        Ok(body) => body,
        // 同路径已经有文件：先 GET 回旧 SHA 再覆盖写一次。
        Err(err @ (GithubError::Status(409) | GithubError::Status(422))) => {
            let Some(sha) = github_existing_sha(cfg, path) else {
                return Err(err.message());
            };
            github_put(cfg, path, bytes, Some(&sha)).map_err(|e| e.message())?
        }
        Err(err) => return Err(err.message()),
    };
    Ok(github_url(cfg, path, &body))
}

/// `{bucket}.{region}.aliyuncs.com`。
fn oss_host(cfg: &ImageHostConfig) -> String {
    format!(
        "{}.{}.aliyuncs.com",
        cfg.oss_bucket.trim().trim_matches('/'),
        cfg.oss_region.trim().trim_matches('/')
    )
}

/// 写进文档的公网地址；设了自定义前缀（CDN/加速域名）就用它。
fn oss_public_url(cfg: &ImageHostConfig, key: &str) -> String {
    let base = cfg.public_base.trim().trim_end_matches('/');
    if !base.is_empty() {
        let base = if base.starts_with("http://") || base.starts_with("https://") {
            base.to_string()
        } else {
            format!("https://{base}")
        };
        return format!("{base}/{key}");
    }
    format!("https://{}/{key}", oss_host(cfg))
}

/// OSS V1 签名的待签字符串：
/// `VERB\nContent-MD5\nContent-Type\nDate\n{按名排序的 x-oss-* 头}{/桶/对象名}`。
/// 阿里云 OSS V1 与华为云 OBS V2 的待签字符串形态相同：
/// `动词\nContent-MD5\nContent-Type\nDate\n/{桶}/{对象名}`。
/// 注意 OBS 那侧的「对象名」要填百分号编码后的形式，OSS 填原样。
fn v1_string_to_sign(
    verb: &str,
    content_md5: &str,
    content_type: &str,
    date: &str,
    bucket: &str,
    key: &str,
) -> String {
    format!("{verb}\n{content_md5}\n{content_type}\n{date}\n/{bucket}/{key}")
}

/// base64(HMAC-SHA1(secret, 待签字符串))。
fn v1_signature(secret: &str, string_to_sign: &str) -> Result<String, String> {
    use base64::Engine as _;
    use hmac::{Hmac, Mac};
    use sha1::Sha1;

    let mut mac = Hmac::<Sha1>::new_from_slice(secret.as_bytes())
        .map_err(|_| "AccessKey Secret 长度不合法".to_string())?;
    mac.update(string_to_sign.as_bytes());
    Ok(base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
}

/// OSS 与 OBS 都要的 `Date` 头：RFC1123 GMT，月名/星期名必须是英文（`chrono` 的
/// `%a`/`%b` 不受系统 locale 影响，正合适）。
fn v1_date(t: chrono::DateTime<chrono::Utc>) -> String {
    t.format("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

fn v1_now_date() -> String {
    v1_date(chrono::Utc::now())
}

/// 按对象名扩展名定 Content-Type；OSS 用它当待签字符串的一部分，七牛只当表单里的文件类型。
fn content_type_by_ext(key: &str) -> String {
    let ext = Path::new(key)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// OSS 常见状态码对应的中文补充说明。
fn oss_hint(code: u16) -> &'static str {
    match code {
        400 => "（AccessKey ID 或签名格式不对，检查有没有多空格）",
        403 => "（AccessKey 没有写权限、签名不对，或本机时钟与标准时间差了 15 分钟以上）",
        404 => "（存储空间名或地域不对；桶不存在时也是这个错）",
        _ => "（请检查地域、存储空间名与 AccessKey）",
    }
}

/// 写入地址：永远是桶的 endpoint，不受自定义访问前缀影响（CDN 域名一般不接 PUT）。
fn oss_put_url(cfg: &ImageHostConfig, key: &str) -> String {
    format!("https://{}/{key}", oss_host(cfg))
}

fn upload_oss(cfg: &ImageHostConfig, key: &str, bytes: &[u8]) -> Result<String, String> {
    let ct = content_type_by_ext(key);
    let date = v1_now_date();
    let sts = v1_string_to_sign(
        "PUT",
        "",
        &ct,
        &date,
        cfg.oss_bucket.trim().trim_matches('/'),
        key,
    );
    let sig = v1_signature(cfg.oss_access_key_secret.trim(), &sts)?;
    let agent = image_host_agent();
    agent
        .put(&oss_put_url(cfg, key))
        .header("Date", &date)
        .header("Content-Type", &ct)
        .header(
            "Authorization",
            format!("OSS {}:{}", cfg.oss_access_key_id.trim(), sig),
        )
        .header("User-Agent", "markd-image-host/1.0")
        .send(bytes)
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => {
                format!("OSS 上传失败（HTTP {code}）：{}", oss_hint(code))
            }
            other => format!("网络请求失败：{other}"),
        })?;
    Ok(oss_public_url(cfg, key))
}

// ---------------------------------------------------------------------------
// 七牛云 Kodo：表单上传（multipart/form-data）+ 上传凭证（uptoken）
// ---------------------------------------------------------------------------

/// 上传凭证的有效期（秒）。每次上传现签现用，过期后七牛返回 401。
const QINIU_TOKEN_TTL: i64 = 3600;

/// 区域 ID → 控制台上的区域名（上传域名由区域 ID 拼出来）。
const QINIU_REGIONS: [(&str, &str); 8] = [
    ("z0", "华东-浙江"),
    ("cn-east-2", "华东-浙江2"),
    ("z1", "华北-河北"),
    ("z2", "华南-广东"),
    ("na0", "北美-洛杉矶"),
    ("as0", "亚太-新加坡"),
    ("ap-southeast-2", "亚太-河内"),
    ("ap-southeast-3", "亚太-胡志明"),
];

/// 归一七牛区域写法：控制台与文档里写「华南-广东」，拼上传域名要的是 `z2`。
/// 常见写法都收一下：区域 ID、`up-z2.qiniup.com` 这类上传/管理域名、中文区域名。
pub fn normalize_qiniu_region(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if let Some(id) = qiniu_region_by_chinese(&s) {
        return id.to_string();
    }
    let s = s
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if QINIU_REGIONS.iter().any(|(id, _)| *id == s) {
        return s.to_string();
    }
    // `up-z2.qiniup.com` / `rs-z2.qiniuapi.com` / `s3-z2.qiniucs.com` → 取首段里的区域 ID。
    for prefix in ["up-", "upload-", "s3-", "rs-", "rsf-", "iovip-"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let id = rest.split('.').next().unwrap_or(rest);
            if QINIU_REGIONS.iter().any(|(known, _)| *known == id) {
                return id.to_string();
            }
        }
    }
    // 认不出来就原样留着，让上传失败的错误里带上这个区域名，比静默改写诚实。
    s.to_string()
}

/// 中文区域名（含只写大区/省份的简写）→ 区域 ID。
fn qiniu_region_by_chinese(s: &str) -> Option<&'static str> {
    // 括号有全角/半角两种，先只留字母数字和汉字。
    let key: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || '\u{4e00}' <= *c && *c <= '\u{9fff}')
        .collect();
    const TABLE: [(&str, &str); 25] = [
        ("华东浙江", "z0"),
        ("浙江", "z0"),
        ("杭州", "z0"),
        ("华东", "z0"),
        ("华东浙江2", "cn-east-2"),
        ("华东2", "cn-east-2"),
        ("华北河北", "z1"),
        ("河北", "z1"),
        ("北京", "z1"),
        ("华北", "z1"),
        ("华南广东", "z2"),
        ("广东", "z2"),
        ("深圳", "z2"),
        ("华南", "z2"),
        ("北美洛杉矶", "na0"),
        ("北美", "na0"),
        ("洛杉矶", "na0"),
        ("亚太新加坡", "as0"),
        ("亚太东南", "as0"),
        ("东南亚", "as0"),
        ("新加坡", "as0"),
        ("亚太河内", "ap-southeast-2"),
        ("河内", "ap-southeast-2"),
        ("亚太胡志明", "ap-southeast-3"),
        ("胡志明", "ap-southeast-3"),
    ];
    TABLE
        .iter()
        .find(|(name, _)| key == *name)
        .map(|(_, id)| *id)
}

/// 源站上传域名，实测 `https://up-z2.qiniup.com/` 直接可传。
/// 区域在这里再归一一次：`ImageHostConfig` 可以绕过 [`ImageHostConfig::from_config`]
/// 直接构造，写成「华南-广东」也该拼得出域名。
fn qiniu_upload_host(region: &str) -> String {
    format!("up-{}.qiniup.com", normalize_qiniu_region(region))
}

/// 区域不在已知列表里时的中文提示（列表由 [`QINIU_REGIONS`] 生成，不会写串）。
fn qiniu_unknown_region_error(raw: &str) -> String {
    let list: Vec<String> = QINIU_REGIONS
        .iter()
        .map(|(id, name)| format!("{name}（{id}）"))
        .collect();
    format!("七牛区域「{raw}」认不出来，可填：{}", list.join("、"))
}

/// 七牛「URL 安全的 Base64」：`+`→`-`、`/`→`_`，**保留**末尾 `=` 填充
/// （官方文档示例与各家 SDK 都带填充，实测服务端接受）。
fn urlsafe_base64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE.encode(bytes)
}

/// urlsafe_base64(HMAC-SHA1(SecretKey, 待签数据))。
fn qiniu_sign(secret: &str, data: &str) -> Result<String, String> {
    use hmac::{Hmac, Mac};
    use sha1::Sha1;

    let mut mac = Hmac::<Sha1>::new_from_slice(secret.as_bytes())
        .map_err(|_| "七牛 SecretKey 长度不合法".to_string())?;
    mac.update(data.as_bytes());
    Ok(urlsafe_base64(&mac.finalize().into_bytes()))
}

/// 上传策略 JSON，七牛要求紧凑无空格：`{"scope":"桶:对象名","deadline":秒}`。
pub fn qiniu_put_policy(bucket: &str, key: &str, deadline: i64) -> String {
    format!(
        "{{\"scope\":\"{}:{}\",\"deadline\":{deadline}}}",
        json_escape(bucket.trim()),
        json_escape(key)
    )
}

/// 字符串值里的 JSON 转义（对象名允许用户自己写路径模板，引号得能活着进去）。
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// 上传凭证：`AccessKey:urlsafe_base64(签名):urlsafe_base64(上传策略)`。
pub fn qiniu_upload_token(
    access_key: &str,
    secret_key: &str,
    put_policy: &str,
) -> Result<String, String> {
    let encoded = urlsafe_base64(put_policy.as_bytes());
    let sign = qiniu_sign(secret_key, &encoded)?;
    Ok(format!("{}:{sign}:{encoded}", access_key.trim()))
}

/// 表单里的 `filename` 只给人看，桶内名字由 `key` 决定；去掉会破坏 multipart 头的字符。
fn qiniu_file_name(key: &str) -> String {
    key.rsplit('/')
        .next()
        .unwrap_or(key)
        .chars()
        .filter(|c| !matches!(c, '"' | '\\' | '\r' | '\n'))
        .collect()
}

/// multipart 分隔符：出现在文件内容里会把请求体截断，所以撞上就换一个。
fn qiniu_boundary(bytes: &[u8]) -> String {
    boundary_for(&random_suffix(), bytes)
}

/// 用给定种子生成分隔符；内容与它冲突时按 `-1`、`-2` 递增重试。
fn boundary_for(seed: &str, bytes: &[u8]) -> String {
    let mut b = format!("----markd{seed}qiniu");
    let mut n = 0u32;
    while !b.is_empty() && bytes.windows(b.len()).any(|w| w == b.as_bytes()) {
        n += 1;
        b = format!("----markd{seed}-{n}qiniu");
    }
    b
}

/// 表单上传的请求体：`key`、`token` 两个普通域加一个 `file` 文件域。
pub fn qiniu_form_body(
    boundary: &str,
    key: &str,
    token: &str,
    file_name: &str,
    content_type: &str,
    bytes: &[u8],
) -> Vec<u8> {
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"key\"\r\n\r\n{key}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"token\"\r\n\r\n{token}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: {content_type}\r\n\r\n"
    );
    let mut out = Vec::with_capacity(head.len() + bytes.len() + boundary.len() + 8);
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

/// 七牛失败时的中文说明。错误正文 `{"error":"..."}` 里常常直接写着该怎么办——
/// 实测选错区域时它回「incorrect region, please use up-z2.qiniup.com」，
/// 把这句话原样带出来比只报状态码有用得多。
fn qiniu_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| e.as_str())
                .map(|s| s.to_string())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| brief(body));
    let advice = match status {
        401 => "请核对 AccessKey 与 SecretKey；上传凭证只有 1 小时有效，本机时钟偏差太大也会这样",
        400 => "多半是区域与空间不匹配，或空间名写错",
        573 => "空间不存在，请核对空间名称",
        579 => "空间访问受限（可能被冻结或欠费）",
        599 => "七牛服务端错误，稍后重试",
        _ => "请检查区域、空间名称与密钥",
    };
    let mut msg = format!("七牛上传失败（HTTP {status}）：{advice}");
    if !detail.is_empty() {
        msg.push_str("；七牛说：");
        msg.push_str(&detail);
        if detail.contains("incorrect region") {
            msg.push_str("——把偏好设置里的「区域」改成七牛点名的那个即可");
        }
    }
    msg
}

fn upload_qiniu(cfg: &ImageHostConfig, key: &str, bytes: &[u8]) -> Result<String, String> {
    let url = format!("https://{}/", qiniu_upload_host(&cfg.qiniu_region));
    let deadline = chrono::Utc::now().timestamp() + QINIU_TOKEN_TTL;
    let policy = qiniu_put_policy(&cfg.qiniu_bucket, key, deadline);
    let token = qiniu_upload_token(&cfg.qiniu_access_key, &cfg.qiniu_secret_key, &policy)?;
    let boundary = qiniu_boundary(bytes);
    let body = qiniu_form_body(
        &boundary,
        key,
        &token,
        &qiniu_file_name(key),
        &content_type_by_ext(key),
        bytes,
    );
    // 关掉「非 2xx 直接抛错」，这样才能读到七牛的错误正文。
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut resp = agent
        .post(&url)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("User-Agent", "markd-image-host/1.0")
        .send(&body)
        .map_err(|e| format!("网络请求失败：{e}（上传地址 {url}）"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp
            .body_mut()
            .with_config()
            .limit(8 * 1024)
            .read_to_vec()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
        return Err(qiniu_error(status, &text));
    }
    Ok(cfg.qiniu_url(key))
}

// ---------------------------------------------------------------------------
// 火山引擎 TOS：PUT Object + V4 签名（`TOS4-HMAC-SHA256`）
// ---------------------------------------------------------------------------

/// 实测在线的 TOS 地域 ID：`https://{桶}.tos-{地域}.volces.com/` 能解析并完成 TLS 握手
/// （不存在的regionTLS 直接断在握手，比如 `tos-cn-shenzhen`）。
const VOLC_REGIONS: [&str; 7] = [
    "cn-beijing",
    "cn-shanghai",
    "cn-guangzhou",
    "cn-hongkong",
    "ap-southeast-1",
    "ap-southeast-3",
    "me-central-1",
];

/// 控制台写法里的城市名 → 地域 ID。按城市名包含匹配，「华北2（北京）」「北京」都能认，
/// 不必跟控制台的地域前缀写法较劲。
fn volc_region_by_city(s: &str) -> Option<&'static str> {
    const TABLE: [(&str, &str); 5] = [
        ("北京", "cn-beijing"),
        ("上海", "cn-shanghai"),
        ("广州", "cn-guangzhou"),
        ("香港", "cn-hongkong"),
        ("新加坡", "ap-southeast-1"),
    ];
    TABLE
        .iter()
        .find(|(city, _)| s.contains(city))
        .map(|(_, id)| *id)
}

/// 归一 TOS 地域写法：城市名、`cn-beijing`、`tos-cn-beijing.volces.com`、
/// 桶的三级域名（`markd-markd.tos-cn-beijing.volces.com`）都收。
pub fn normalize_volc_region(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if VOLC_REGIONS.contains(&s.as_str()) {
        return s;
    }
    if let Some(id) = volc_region_by_city(&s) {
        return id.to_string();
    }
    let s = s
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if VOLC_REGIONS.contains(&s) {
        return s.to_string();
    }
    // 从域名里抠 `tos-` 后面那一段：`tos-cn-beijing.volces.com` → `cn-beijing`。
    for token in s.split('.') {
        if let Some(rest) = token
            .strip_prefix("tos-s3-")
            .or_else(|| token.strip_prefix("tos-"))
        {
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    // 认不出来原样返回，交给 `check_volc_region` 决定是放行还是点名报错。
    s.to_string()
}

/// 地域校验。认得出的 ID 直接过；形如 `xx-yyyy` 的陌生 ID 也放行（火山新开的地域
/// Markd 不一定及时跟上）；只有明显不是地域 ID 的才报错，并把认得的列出来。
fn check_volc_region(region: &str) -> Result<(), String> {
    if region.is_empty() {
        return Err("请填写火山引擎 TOS 的地域，如 cn-beijing（华北2·北京）".to_string());
    }
    if VOLC_REGIONS.contains(&region) {
        return Ok(());
    }
    let plausible = region.len() >= 4
        && region.contains('-')
        && !region.starts_with('-')
        && !region.ends_with('-')
        && region
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if plausible {
        return Ok(());
    }
    Err(format!(
        "火山引擎 TOS 地域「{region}」认不出来，可填：{}",
        VOLC_REGIONS.join("、")
    ))
}

/// 桶的访问域名。**写入永远走这个端点**，CDN 前缀只改文档里的链接。
/// 实测原生端点只认 `TOS4-HMAC-SHA256`：给它 AWS SigV4 会回
/// `400 InvalidArgument: Unsupported Authorization Type`。
/// 地域在这里再归一一次：`ImageHostConfig` 可以绕过 `from_config` 直接构造。
fn volc_host(cfg: &ImageHostConfig) -> String {
    format!(
        "{}.tos-{}.volces.com",
        cfg.volc_bucket.trim().trim_matches('/'),
        normalize_volc_region(&cfg.volc_region)
    )
}

/// 写进文档的公网地址；设了自定义前缀（CDN/加速域名）就用它。
fn volc_public_url(cfg: &ImageHostConfig, key: &str) -> String {
    let base = cfg.public_base.trim().trim_end_matches('/');
    if !base.is_empty() {
        let base = if base.starts_with("http://") || base.starts_with("https://") {
            base.to_string()
        } else {
            format!("https://{base}")
        };
        return format!("{base}/{key}");
    }
    format!("https://{}/{key}", volc_host(cfg))
}

/// 小写十六进制的 SHA-256：既当请求体摘要，也当规范请求的哈希。
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest as _, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    let out = h.finalize();
    let mut s = String::with_capacity(out.len() * 2);
    for b in out {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// 不参与百分号编码的字符：字母数字与 `-` `_` `.` `~`（`/` 由调用方决定）。
fn uri_unreserved(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~')
}

/// 与官方签名规则一致的百分号编码：保留未保留字符，`/` 仅在 `encode_slash` 时编码，
/// 其余按 UTF-8 字节写成大写 `%XX`。
fn uri_encode(s: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '/' {
            out.push_str(if encode_slash { "%2F" } else { "/" });
        } else if uri_unreserved(c) {
            out.push(c);
        } else {
            for b in c.to_string().as_bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// 头部值参与签名前要把连续空白压成一个空格（与官方规则一致，也和各家 SDK 一样）。
fn volc_header_value(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 规范请求：`方法\n路径\n查询\n每个头 k:v 一行\n空行\n参与签名的头名\n体摘要`。
/// 头必须按名字排序，本平台的对象写入没有查询串，所以那一行恒为空。
fn volc_canonical_request(
    method: &str,
    path: &str,
    headers: &[(String, String)],
    payload_sha: &str,
) -> String {
    let names: Vec<&str> = headers.iter().map(|(k, _)| k.as_str()).collect();
    let mut out = String::new();
    out.push_str(method);
    out.push('\n');
    out.push_str(&uri_encode(path, false));
    out.push_str("\n\n");
    for (k, v) in headers {
        out.push_str(k);
        out.push(':');
        out.push_str(&volc_header_value(v));
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&names.join(";"));
    out.push('\n');
    out.push_str(payload_sha);
    out
}

/// 待签字符串：`算法\n时间\n日期/地域/tos/request\n规范请求的哈希`。
fn volc_string_to_sign(
    canonical: &str,
    date_iso: &str,
    date_compact: &str,
    region: &str,
) -> String {
    format!(
        "TOS4-HMAC-SHA256\n{date_iso}\n{date_compact}/{region}/tos/request\n{}",
        sha256_hex(canonical.as_bytes())
    )
}

fn hmac_sha256(key: &[u8], data: &str) -> Vec<u8> {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hmac_sha256_hex(key: &[u8], data: &str) -> String {
    let mut out = String::with_capacity(64);
    for b in hmac_sha256(key, data) {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// hex(SHA1(数据))——腾讯云 COS 的格式串摘要用。
fn sha1_hex(data: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(data);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// hex(HMAC-SHA1(key, 数据))——腾讯云 COS 的两段式密钥与签名都是这个。
fn hmac_sha1_hex(key: &[u8], data: &str) -> String {
    use hmac::{Hmac, Mac};
    use sha1::Sha1;
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(data.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 派生签名密钥：`SK → 日期 → 地域 → "tos" → "request"`（四轮 HMAC-SHA256，无固定前缀）。
fn volc_signing_key(secret: &str, date_compact: &str, region: &str) -> Vec<u8> {
    let k_date = hmac_sha256(secret.as_bytes(), date_compact);
    let k_region = hmac_sha256(&k_date, region);
    let k_service = hmac_sha256(&k_region, "tos");
    hmac_sha256(&k_service, "request")
}

/// `Authorization` 头的值：
/// `TOS4-HMAC-SHA256 Credential={AK}/{日期}/{地域}/tos/request,SignedHeaders={头名},Signature={hex}`。
/// 三段之间是**逗号 + 空格**（官方 SDK 同款）。少那个空格服务端解析不出信任状，
/// 回的是 `InvalidAccessKeyId` 而不是签名错——实测踩过，别改回去。
fn volc_authorization(
    access_key: &str,
    secret: &str,
    region: &str,
    date_iso: &str,
    date_compact: &str,
    signed_headers: &str,
    canonical: &str,
) -> String {
    let sts = volc_string_to_sign(canonical, date_iso, date_compact, region);
    let key = volc_signing_key(secret, date_compact, region);
    // 官方 SDK 用「逗号 + 空格」分隔三段；省掉空格会让 TOS 解析不出信任状，
    // 反过来报 InvalidAccessKeyId（实测：火山说密钥不存在，其实是我这里少了一个空格）。
    format!(
        "TOS4-HMAC-SHA256 Credential={access_key}/{date_compact}/{region}/tos/request, SignedHeaders={signed_headers}, Signature={}",
        hmac_sha256_hex(&key, &sts)
    )
}

fn upload_volc(cfg: &ImageHostConfig, key: &str, bytes: &[u8]) -> Result<String, String> {
    let region = normalize_volc_region(&cfg.volc_region);
    check_volc_region(&region)?;
    let host = volc_host(cfg);
    let path = format!("/{}", uri_encode(key, false));
    let now = chrono::Utc::now();
    let date_iso = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_compact = now.format("%Y%m%d").to_string();
    let payload_sha = sha256_hex(bytes);
    let content_type = content_type_by_ext(key);
    let mut headers: Vec<(String, String)> = vec![
        ("content-type".to_string(), content_type.clone()),
        ("host".to_string(), host.clone()),
        ("x-tos-content-sha256".to_string(), payload_sha.clone()),
        ("x-tos-date".to_string(), date_iso.clone()),
    ];
    headers.sort();
    let canonical = volc_canonical_request("PUT", &path, &headers, &payload_sha);
    let signed_headers: Vec<&str> = headers.iter().map(|(k, _)| k.as_str()).collect();
    let auth = volc_authorization(
        cfg.volc_access_key_id.trim(),
        cfg.volc_secret_access_key.trim(),
        &region,
        &date_iso,
        &date_compact,
        &signed_headers.join(";"),
        &canonical,
    );
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut resp = agent
        .put(format!("https://{host}{path}"))
        .header("Content-Type", &content_type)
        .header("x-tos-date", &date_iso)
        .header("x-tos-content-sha256", &payload_sha)
        .header("Authorization", &auth)
        .header("User-Agent", "markd-image-host/1.0")
        .send(bytes)
        .map_err(|e| format!("网络请求失败：{e}（上传地址 https://{host}/）"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp
            .body_mut()
            .with_config()
            .limit(8 * 1024)
            .read_to_vec()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
        return Err(volc_error(status, &text));
    }
    Ok(volc_public_url(cfg, key))
}

/// TOS 的错误正文是 JSON（实测：`{"Code":"InvalidAccessKeyId","Message":...,"EC":...}`），
/// 里面的 `Code` 比状态码精确得多，直接翻成中文给用户。
fn volc_error(status: u16, body: &str) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|v| v.get("Code").and_then(|c| c.as_str()))
        .unwrap_or("")
        .to_string();
    let message = parsed
        .as_ref()
        .and_then(|v| v.get("Message").and_then(|m| m.as_str()))
        .unwrap_or("")
        .to_string();
    let advice = match code.as_str() {
        "InvalidAccessKeyId" => {
            "火山引擎查不到这个 AccessKey：确认填的是「访问控制 → API 访问密钥」里那把（不是 TOS 控制台显示的账号名），状态是「启用」，并且与桶属于同一个账号"
        }
        "SignatureDoesNotMatch" => {
            "Secret Access Key 不对，或本机时间与标准时间差太多（签名里带 UTC 时间戳）"
        }
        "AccessDenied" => "这把密钥没有该桶的写权限（TOS 的 PutObject），或桶策略拒绝了公网写入",
        "NoSuchBucket" => "存储桶不存在：核对桶名与地域是否配对",
        "InvalidArgument" => {
            "请求参数不对：常见是把 AWS S3 的签名发到原生端点（原生只认 TOS4-HMAC-SHA256）"
        }
        "RequestTimeTooSkewed" => "本机时间与标准时间差太多，签名失效",
        "" => "请核对地域、桶名与密钥",
        other => {
            return format!("火山引擎上传失败（HTTP {status}，{other}）：请核对地域、桶名与密钥");
        }
    };
    let mut msg = format!("火山引擎上传失败（HTTP {status}）：{advice}");
    // 有 Message 带 Message；正文不是 JSON（网关吐 HTML）时截一段原文带上，
    // 免得用户只看到一个没头没尾的状态码。
    let detail = if message.is_empty() {
        brief(body)
    } else {
        message.clone()
    };
    if !detail.is_empty() && detail != advice {
        msg.push_str("；火山说：");
        msg.push_str(&detail);
    }
    msg
}

/// 只截取错误响应的一小段，避免把整页 HTML 弹给用户。
fn brief(s: &str) -> String {
    let s = s.trim();
    let mut out: String = s.chars().take(300).collect();
    if s.chars().count() > 300 {
        out.push('…');
    }
    out
}

// ---------------------------------------------------------------------------
// 百度智能云 BOS：PUT Object + bce-auth-v1 签名
// ---------------------------------------------------------------------------

/// 信任状里写的有效期（秒），与官方 SDK 默认值一致。
const BOS_EXPIRATION_SECONDS: u32 = 1800;

/// 官方文档列出的地域 ID 与控制台中文名。实测：`bj` 上这个桶公共读回 200，
/// `bd`/`su`/`gz`/`cd`/`hkg`/`fwh` 都有 HTTP 响应（端点在），`fsh` 是金融云专用、公网握手不通。
const BOS_REGIONS: [(&str, &str); 8] = [
    ("bj", "华北-北京"),
    ("bd", "华北-保定"),
    ("su", "华东-苏州"),
    ("gz", "华南-广州"),
    ("cd", "西南-成都"),
    ("hkg", "中国香港"),
    ("fwh", "华中-武汉"),
    ("fsh", "华东金融-上海"),
];

/// 只写城市名也认（控制台上的区域全称容易少打个前缀）。
fn bos_region_by_city(s: &str) -> Option<&'static str> {
    if s.contains("北京") {
        return Some("bj");
    }
    if s.contains("保定") {
        return Some("bd");
    }
    if s.contains("苏州") {
        return Some("su");
    }
    if s.contains("广州") {
        return Some("gz");
    }
    if s.contains("成都") {
        return Some("cd");
    }
    if s.contains("香港") {
        return Some("hkg");
    }
    if s.contains("武汉") {
        return Some("fwh");
    }
    if s.contains("上海") {
        return Some("fsh");
    }
    None
}

/// 把用户可能写的形式归一成 BOS 地域 ID：`bj`、「华北-北京」、「北京」、
/// `bj.bcebos.com`、`https://bj.bcebos.com`、桶的三级域名 `markd-markd.bj.bcebos.com`。
/// 认不出的原样返回，交给 `check_bos_region` 报错，不静默改写。
pub fn normalize_bos_region(raw: &str) -> String {
    let mut t = raw.trim().to_ascii_lowercase();
    for pre in ["https://", "http://"] {
        if let Some(rest) = t.strip_prefix(pre) {
            t = rest.to_string();
        }
    }
    t = t.trim_matches('/').to_string();
    if t.is_empty() {
        return String::new();
    }
    if let Some(head) = t.strip_suffix(".bcebos.com") {
        // 三级域名取最后一段（bj），endpoint 本身取到的也是 bj
        if let Some(seg) = head.rsplit('.').next() {
            if !seg.is_empty() {
                return seg.to_string();
            }
        }
    }
    for (id, zh) in BOS_REGIONS {
        if t == *id || t == *zh {
            return id.to_string();
        }
    }
    bos_region_by_city(&t).unwrap_or(t.as_str()).to_string()
}

/// 校验归一后的地域：已知 ID 直接过；没在文档里但形如 2-4 个小写字母的放行
/// （百度会陆续开新区域，写对了不该拦）；其余报错并列出可用地域。
fn check_bos_region(region: &str) -> Result<(), String> {
    if region.is_empty() {
        return Err("请填写百度智能云 BOS 的地域，如 华北-北京（bj）".to_string());
    }
    if BOS_REGIONS.iter().any(|(id, _)| *id == region) {
        return Ok(());
    }
    let short_id =
        (2..=4).contains(&region.chars().count()) && region.chars().all(|c| c.is_ascii_lowercase());
    if short_id {
        return Ok(());
    }
    let list = BOS_REGIONS
        .iter()
        .map(|(id, zh)| format!("{zh}（{id}）"))
        .collect::<Vec<_>>()
        .join("、");
    Err(format!(
        "认不出百度智能云的地域「{region}」。可用地域：{list}；也可以直接粘 endpoint，如 bj.bcebos.com"
    ))
}

fn bos_host(cfg: &ImageHostConfig) -> String {
    format!(
        "{}.{}.bcebos.com",
        cfg.bos_bucket.trim().trim_matches('/'),
        normalize_bos_region(&cfg.bos_region)
    )
}

/// 规范请求里的 URI 与真正发出去的 URL 必须同一个编码：`/` 保留，其余按 `%XX`。
fn bos_canonical_uri(key: &str) -> String {
    format!("/{}", uri_encode(key, false))
}

/// 信任状与 `x-bce-date` 用的 UTC 时间：`%Y-%m-%dT%H:%M:%SZ`（官方 SDK 同格式）。
fn bos_canonical_time(t: chrono::DateTime<chrono::Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// 写进文档的公网地址；设了自定义前缀（CDN/加速域名）就用它。
fn bos_public_url(cfg: &ImageHostConfig, key: &str) -> String {
    let base = cfg.public_base.trim().trim_end_matches('/');
    if !base.is_empty() {
        let base = if base.starts_with("http://") || base.starts_with("https://") {
            base.to_string()
        } else {
            format!("https://{base}")
        };
        return format!("{base}/{key}");
    }
    format!("https://{}/{key}", bos_host(cfg))
}

/// BOS 的规范化头：头名转小写后与头值**都要**做百分号编码，空值的头不参与，
/// 整行 `名字:值` 按字节排序后用 `\n` 连接。
/// 实测：`image/png` 进签名是 `image%2Fpng`，时间里的 `:` 是 `%3A`——值不编码就签不上。
fn bos_canonical_headers(headers: &[(String, String)]) -> String {
    let mut lines: Vec<String> = headers
        .iter()
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(k, v)| {
            format!(
                "{}:{}",
                uri_encode(&k.trim().to_ascii_lowercase(), true),
                uri_encode(v.trim(), true)
            )
        })
        .collect();
    lines.sort();
    lines.join("\n")
}

/// 信任状信息：`bce-auth-v1/{AK}/{UTC 时间}/{有效期}`，时间是 `%Y-%m-%dT%H:%M:%SZ`。
fn bos_sign_key_info(access_key: &str, canonical_time: &str, expiration: u32) -> String {
    format!("bce-auth-v1/{access_key}/{canonical_time}/{expiration}")
}

/// 两段式密钥的第一步：`hex(HMAC-SHA256(SK, 信任状信息))`。
/// 反直觉但官方规则如此：这个十六进制**字符串**接着当第二步的密钥用。
fn bos_sign_key(secret: &str, sign_key_info: &str) -> String {
    hmac_sha256_hex(secret.as_bytes(), sign_key_info)
}

/// 规范请求：`方法\n规范化 URI\n规范化查询串\n规范化头`。
/// 对象写入没有查询串，所以第三行是空串；头那一段本身不再补空行（与 AWS 系不同）。
fn bos_string_to_sign(method: &str, canonical_uri: &str, canonical_headers: &str) -> String {
    format!("{method}\n{canonical_uri}\n\n{canonical_headers}")
}

/// `Authorization`：`{信任状}//{签名}`。中间「参与签名的头名」一段留空，
/// 表示服务端按默认集合算（host、content-md5、content-length、content-type 加所有 x-bce-*），
/// 与官方 SDK 在没显式指定 headers_to_sign 时发出去的形态一字不差（实测 200）。
fn bos_authorization(sign_key_info: &str, sign_key: &str, string_to_sign: &str) -> String {
    format!(
        "{sign_key_info}//{}",
        hmac_sha256_hex(sign_key.as_bytes(), string_to_sign)
    )
}

/// 参与签名的头集合，同时也是实际发出去的头：`host`、`content-type`、`content-length`
/// 加 `x-bce-date`。这是百度默认签名头集合（host/content-md5/content-length/content-type
/// 与所有 x-bce-*）在本请求下的实际形态；少签一个或多签一个都签不上。
/// `x-bce-date` 不能省：实测不带它服务端直接回 `400 MissingDateHeader`。
fn bos_signed_headers(
    host: &str,
    content_type: &str,
    length: usize,
    canonical_time: &str,
) -> Vec<(String, String)> {
    vec![
        ("content-length".to_string(), length.to_string()),
        ("content-type".to_string(), content_type.to_string()),
        ("host".to_string(), host.to_string()),
        ("x-bce-date".to_string(), canonical_time.to_string()),
    ]
}

fn upload_bos(cfg: &ImageHostConfig, key: &str, bytes: &[u8]) -> Result<String, String> {
    let region = normalize_bos_region(&cfg.bos_region);
    check_bos_region(&region)?;
    let host = bos_host(cfg);
    let canonical_uri = bos_canonical_uri(key);
    let content_type = content_type_by_ext(key);
    let canonical_time = bos_canonical_time(chrono::Utc::now());
    let headers = bos_signed_headers(&host, &content_type, bytes.len(), &canonical_time);
    let info = bos_sign_key_info(
        cfg.bos_access_key_id.trim(),
        &canonical_time,
        BOS_EXPIRATION_SECONDS,
    );
    let sign_key = bos_sign_key(cfg.bos_secret_access_key.trim(), &info);
    let sts = bos_string_to_sign("PUT", &canonical_uri, &bos_canonical_headers(&headers));
    let auth = bos_authorization(&info, &sign_key, &sts);
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut resp = agent
        .put(format!("https://{host}{canonical_uri}"))
        .header("Content-Type", &content_type)
        .header("x-bce-date", &canonical_time)
        .header("Authorization", &auth)
        .header("User-Agent", "markd-image-host/1.0")
        .send(bytes)
        .map_err(|e| format!("网络请求失败：{e}（上传地址 https://{host}/）"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp
            .body_mut()
            .with_config()
            .limit(8 * 1024)
            .read_to_vec()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        return Err(bos_error(status, &text));
    }
    Ok(bos_public_url(cfg, key))
}

/// 百度的错误正文是 JSON，键名小写：`{"code":"...","message":"...","requestId":"..."}`。
/// 按 code 翻成中文，并原样带出百度说的话。
fn bos_error(status: u16, body: &str) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|v| v.get("code").and_then(|c| c.as_str()))
        .unwrap_or("")
        .to_string();
    let message = parsed
        .as_ref()
        .and_then(|v| v.get("message").and_then(|m| m.as_str()))
        .unwrap_or("")
        .to_string();
    let advice = match code.as_str() {
        "AccessDenied" => {
            "桶是私有读或这把密钥没有写权限：把桶设成公共读，或在访问控制里授予对象存储写入权限"
        }
        "InvalidAccessKeyId" => {
            "百度查不到这个 AccessKey：确认取自「安全认证 → 访问控制 → AccessKey 管理」，且与桶属于同一个账号"
        }
        "SignatureDoesNotMatch" => {
            "Secret Access Key 不对，或本机时间与标准时间差太多（信任状里带 UTC 时间，默认 1800 秒有效）"
        }
        "NoSuchBucket" => "存储桶不存在：核对桶名与地域是否配对",
        "BucketAlreadyExists" => "桶名已被占用",
        "MissingDateHeader" => "请求没带 x-bce-date：这是 Markd 自己的缺陷，请反馈或升级版本",
        "RequestTimeTooSkewed" => "本机时间与标准时间差太多，信任状失效",
        "InvalidRequestRegion" | "PermanentRedirect" => {
            "地域与桶不配对：把「地域」改成桶实际所在的地域"
        }
        "" => "请核对地域、桶名与密钥",
        other => {
            return format!("百度智能云上传失败（HTTP {status}，{other}）：请核对地域、桶名与密钥");
        }
    };
    let mut msg = format!("百度智能云上传失败（HTTP {status}）：{advice}");
    let detail = if message.is_empty() {
        brief(body)
    } else {
        message.clone()
    };
    if !detail.is_empty() && detail != advice {
        msg.push_str("；百度说：");
        msg.push_str(&detail);
    }
    msg
}

// ---------------------------------------------------------------------------
// 华为云 OBS：PUT Object + V2 签名
// ---------------------------------------------------------------------------

/// 实测能解析并应答的区域编码（`obs.<编码>.myhuaweicloud.com` 都有 DNS，匿名请求回 403）。
/// 右列只填官方文档里查得到中文全称的七个：华为在不同产品文档里对同一编码写的中文名
/// 并不一致（例如新加坡一处 `ap-southeast-1`、另一处 `ap-southeast-3`），
/// 猜着映射会把用户引到错误的桶，所以其余区域只认编码本身。
const OBS_REGIONS: [(&str, &str); 16] = [
    ("cn-north-1", "华北-北京一"),
    ("cn-north-2", "华北-北京二"),
    ("cn-north-4", "华北-北京四"),
    ("cn-north-9", "华北-乌兰察布一"),
    ("cn-east-2", "华东-上海二"),
    ("cn-east-3", "华东-上海一"),
    ("cn-east-4", ""),
    ("cn-south-1", "华南-广州"),
    ("cn-south-2", ""),
    ("cn-southwest-2", "西南-贵阳一"),
    ("ap-southeast-1", ""),
    ("ap-southeast-2", ""),
    ("ap-southeast-3", ""),
    ("ap-southeast-4", ""),
    ("af-south-1", ""),
    ("na-mexico-1", ""),
];

/// 只映射「城市 + 序号」这种唯一写法。裸写「上海」「北京」不映射——
/// 两个城市各有多个区域编码，猜哪个都可能把桶拼到别的区去。
fn obs_region_by_city(s: &str) -> Option<&'static str> {
    match s {
        _ if s.contains("北京一") => Some("cn-north-1"),
        _ if s.contains("北京二") => Some("cn-north-2"),
        _ if s.contains("北京四") => Some("cn-north-4"),
        _ if s.contains("乌兰察布") => Some("cn-north-9"),
        _ if s.contains("上海一") => Some("cn-east-3"),
        _ if s.contains("上海二") => Some("cn-east-2"),
        _ if s.contains("广州") => Some("cn-south-1"),
        _ if s.contains("贵阳") => Some("cn-southwest-2"),
        _ => None,
    }
}

/// 归一区域写法：`cn-east-3`、「华东-上海一」、`obs.cn-east-3.myhuaweicloud.com`、
/// `https://obs.cn-east-3.myhuaweicloud.com`、桶的三级域名
/// `markd-markd.obs.cn-east-3.myhuaweicloud.com`。认不出的原样返回，交给校验报错。
pub fn normalize_obs_region(raw: &str) -> String {
    let mut t = raw.trim().to_ascii_lowercase();
    for pre in ["https://", "http://"] {
        if let Some(rest) = t.strip_prefix(pre) {
            t = rest.to_string();
        }
    }
    t = t.trim_matches('/').to_string();
    if t.is_empty() {
        return String::new();
    }
    if let Some(head) = t.strip_suffix(".myhuaweicloud.com") {
        // 最后一段就是区域编码：obs.cn-east-3 与 桶名.obs.cn-east-3 都成立
        if let Some(seg) = head.rsplit('.').next() {
            if !seg.is_empty() {
                return seg.to_string();
            }
        }
    }
    for (id, zh) in OBS_REGIONS {
        if t == *id {
            return id.to_string();
        }
        if !zh.is_empty() && (t == *zh || t.ends_with(zh)) {
            return id.to_string();
        }
    }
    obs_region_by_city(&t).unwrap_or(t.as_str()).to_string()
}

/// 已知编码放行；没在表里但形如「字母-字母-数字」的也放行（华为还在开新区）；
/// 其余报错并列出这份表。
fn check_obs_region(region: &str) -> Result<(), String> {
    if region.is_empty() {
        return Err("请填写华为云 OBS 的区域，如 华东-上海一（cn-east-3）".to_string());
    }
    if OBS_REGIONS.iter().any(|(id, _)| *id == region) {
        return Ok(());
    }
    let parts: Vec<&str> = region.split('-').collect();
    let shaped = parts.len() == 3
        && parts[0].len() == 2
        && parts[0].chars().all(|c| c.is_ascii_lowercase())
        && parts[1].chars().all(|c| c.is_ascii_lowercase())
        && !parts[1].is_empty()
        && parts[2].chars().all(|c| c.is_ascii_digit())
        && !parts[2].is_empty();
    if shaped {
        return Ok(());
    }
    let list = OBS_REGIONS
        .iter()
        .filter(|(_, zh)| !zh.is_empty())
        .map(|(id, zh)| format!("{zh}（{id}）"))
        .collect::<Vec<_>>()
        .join("、");
    Err(format!(
        "认不出华为云的区域「{region}」。有中文全称的区域是：{list}；\
         其它区域请写区域编码（如 ap-southeast-1）或直接粘 obs.<区域>.myhuaweicloud.com"
    ))
}

fn obs_host(cfg: &ImageHostConfig) -> String {
    format!(
        "{}.obs.{}.myhuaweicloud.com",
        cfg.obs_bucket.trim().trim_matches('/'),
        normalize_obs_region(&cfg.obs_region)
    )
}

/// 写进文档的公网地址；设了自定义前缀（CDN/漫游域名）就用它。
fn obs_public_url(cfg: &ImageHostConfig, key: &str) -> String {
    let base = cfg.public_base.trim().trim_end_matches('/');
    if !base.is_empty() {
        let base = if base.starts_with("http://") || base.starts_with("https://") {
            base.to_string()
        } else {
            format!("https://{base}")
        };
        return format!("{base}/{key}");
    }
    format!("https://{}/{key}", obs_host(cfg))
}

/// 对象名的百分号编码，请求行与待签字符串共用这一处。
/// 实测对象名里有空格、`#`、中文时，必须按编码后的形式签才签得上
/// （官方 SDK 也是这么做的：保留 `/~` 与字母数字和 `.-_`）。
fn obs_encoded_key(key: &str) -> String {
    uri_encode(key, false)
}

/// V2 的信任状头：`OBS {访问密钥 ID}:{base64(HMAC-SHA1(秘密访问密钥, 待签字符串))}`。
fn obs_authorization(access_key: &str, signature: &str) -> String {
    format!("OBS {access_key}:{signature}")
}

/// OBS V2 的待签字符串：`PUT\n<空 Content-MD5>\n<Content-Type>\n<Date>\n/<桶>/<编码后的对象名>`。
/// 与阿里云 OSS V1 同一条五段式（`v1_string_to_sign`），差别只在对象名要先编码。
fn obs_string_to_sign(content_type: &str, date: &str, bucket: &str, key: &str) -> String {
    v1_string_to_sign(
        "PUT",
        "",
        content_type,
        date,
        bucket.trim().trim_matches('/'),
        &obs_encoded_key(key),
    )
}

fn upload_obs(cfg: &ImageHostConfig, key: &str, bytes: &[u8]) -> Result<String, String> {
    let region = normalize_obs_region(&cfg.obs_region);
    check_obs_region(&region)?;
    let host = obs_host(cfg);
    let encoded_key = obs_encoded_key(key);
    let content_type = content_type_by_ext(key);
    let date = v1_now_date();
    let sts = obs_string_to_sign(&content_type, &date, cfg.obs_bucket.trim(), key);
    let sig = v1_signature(cfg.obs_secret_access_key.trim(), &sts)?;
    let auth = obs_authorization(cfg.obs_access_key_id.trim(), &sig);
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut resp = agent
        .put(format!("https://{host}/{encoded_key}"))
        .header("Content-Type", &content_type)
        .header("Date", &date)
        .header("Authorization", &auth)
        .header("User-Agent", "markd-image-host/1.0")
        .send(bytes)
        .map_err(|e| format!("网络请求失败：{e}（上传地址 https://{host}/）"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp
            .body_mut()
            .with_config()
            .limit(8 * 1024)
            .read_to_vec()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        return Err(obs_error(status, &text));
    }
    Ok(obs_public_url(cfg, key))
}

/// 从 XML 错误正文里取一个标签的内容（华为 OBS 与腾讯云 COS 的正文都形如
/// `<Error><Code>SignatureDoesNotMatch</Code><Message>…</Message><RequestId>…</RequestId></Error>`）。
/// XML 实体还原：腾讯云的错误正文里实测出现过
/// `Bucket format should be &lt;bucketname&gt;-&lt;appid&gt;`，照原样显示给用户就是一串转义符。
/// `&amp;` 放最后换，否则 `&amp;lt;` 会被二次解成 `<`。
fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn xml_tag(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let rest = body.split(&open).nth(1)?;
    rest.split(&close).next().map(|v| xml_unescape(v.trim()))
}

fn obs_error(status: u16, body: &str) -> String {
    let code = xml_tag(body, "Code").unwrap_or_default();
    let message = xml_tag(body, "Message").unwrap_or_default();
    let advice = match code.as_str() {
        "SignatureDoesNotMatch" => {
            "秘密访问密钥不对，或本机时间与标准时间差太多（V2 签名里的 Date 头允许偏差 15 分钟）"
        }
        "InvalidAccessKeyId" => {
            "华为云查不到这个访问密钥 ID：在「我的凭证 → 访问密钥」里核对，且要与桶属于同一个账号"
        }
        "AccessDenied" => {
            "没有写入权限：给这把密钥所属用户挂 OBS 的写权限（PutObject），或桶策略拒绝了公网写入"
        }
        "NoSuchBucket" => "桶不存在：核对桶名与区域是否配对（实测桶名对了、区域错了也回这一条）",
        "SlowDown" | "TooManyRequests" => "请求太密，稍后重试",
        "" => "请核对区域、桶名与密钥",
        other => {
            return format!("华为云上传失败（HTTP {status}，{other}）：请核对区域、桶名与密钥");
        }
    };
    let mut msg = format!("华为云上传失败（HTTP {status}）：{advice}");
    let detail = if message.is_empty() {
        brief(body)
    } else {
        message
    };
    if !detail.is_empty() && detail != advice {
        msg.push_str("；华为说：");
        msg.push_str(&detail);
    }
    msg
}

// ── 腾讯云 COS ────────────────────────────────────────────────────────────────

/// 腾讯云 COS 地域表：`{地域 ID, 控制台中文名}`。中文名照官方「地域和访问域名」页，
/// 用户在控制台看到的是「公有云园区-中国-南京」这种带前缀的写法，归一时按后缀匹配。
pub const COS_REGIONS: [(&str, &str); 22] = [
    ("ap-beijing-1", "北京一区（已售罄）"),
    ("ap-beijing", "北京"),
    ("ap-nanjing", "南京"),
    ("ap-shanghai", "上海"),
    ("ap-guangzhou", "广州"),
    ("ap-chengdu", "成都"),
    ("ap-chongqing", "重庆"),
    ("ap-shenzhen-fsi", "深圳金融"),
    ("ap-shanghai-fsi", "上海金融"),
    ("ap-beijing-fsi", "北京金融"),
    ("ap-hongkong", "中国香港"),
    ("ap-singapore", "新加坡"),
    ("ap-jakarta", "雅加达"),
    ("ap-seoul", "首尔"),
    ("ap-bangkok", "曼谷"),
    ("ap-tokyo", "东京"),
    ("ap-osaka", "大阪"),
    ("me-saudi-arabia", "利雅得"),
    ("na-siliconvalley", "硅谷（美西）"),
    ("na-ashburn", "弗吉尼亚（美东）"),
    ("sa-saopaulo", "圣保罗"),
    ("eu-frankfurt", "法兰克福"),
];

/// 只映射城市名本身，且先长后短：「北京一区」要在「北京」之前命中，「上海金融」在「上海」之前。
fn cos_region_by_city(s: &str) -> Option<&'static str> {
    match s {
        _ if s.contains("北京一区") || s.contains("北京一") => Some("ap-beijing-1"),
        _ if s.contains("上海金融") => Some("ap-shanghai-fsi"),
        _ if s.contains("深圳金融") => Some("ap-shenzhen-fsi"),
        _ if s.contains("北京金融") => Some("ap-beijing-fsi"),
        _ if s.contains("硅谷") => Some("na-siliconvalley"),
        _ if s.contains("弗吉尼亚") => Some("na-ashburn"),
        _ if s.contains("圣保罗") => Some("sa-saopaulo"),
        _ if s.contains("法兰克福") => Some("eu-frankfurt"),
        _ if s.contains("利雅得") => Some("me-saudi-arabia"),
        _ if s.contains("大阪") => Some("ap-osaka"),
        _ if s.contains("东京") => Some("ap-tokyo"),
        _ if s.contains("首尔") => Some("ap-seoul"),
        _ if s.contains("曼谷") => Some("ap-bangkok"),
        _ if s.contains("雅加达") => Some("ap-jakarta"),
        _ if s.contains("新加坡") => Some("ap-singapore"),
        _ if s.contains("香港") => Some("ap-hongkong"),
        _ if s.contains("南京") => Some("ap-nanjing"),
        _ if s.contains("广州") => Some("ap-guangzhou"),
        _ if s.contains("成都") => Some("ap-chengdu"),
        _ if s.contains("重庆") => Some("ap-chongqing"),
        _ if s.contains("上海") => Some("ap-shanghai"),
        _ if s.contains("北京") => Some("ap-beijing"),
        _ => None,
    }
}

/// 归一地域写法：`ap-nanjing`、「公有云园区-中国-南京」、「南京」、
/// `cos.ap-nanjing.myqcloud.com`、桶域名 `markd-1253518225.cos.ap-nanjing.myqcloud.com`。
/// 认不出的原样返回，交给校验报错。
pub fn normalize_cos_region(raw: &str) -> String {
    let mut t = raw.trim().to_ascii_lowercase();
    for pre in ["https://", "http://"] {
        if let Some(rest) = t.strip_prefix(pre) {
            t = rest.to_string();
        }
    }
    t = t.trim_matches('/').to_string();
    if t.is_empty() {
        return String::new();
    }
    if let Some(head) = t.strip_suffix(".myqcloud.com") {
        // 域名倒数第二段就是地域：cos.ap-nanjing 与 桶名.cos.ap-nanjing 都成立
        if let Some(seg) = head.rsplit('.').next()
            && !seg.is_empty()
        {
            return seg.to_string();
        }
    }
    for (id, zh) in COS_REGIONS {
        if t == *id {
            return id.to_string();
        }
        if !zh.is_empty() && (t == *zh || t.ends_with(zh)) {
            return id.to_string();
        }
    }
    cos_region_by_city(&t).unwrap_or(t.as_str()).to_string()
}

/// 表里的地域放行；没在表里但形如「ap-xxx」这种腾讯云样子的也放行（腾讯云还在开新区）；
/// 其余报错并列出中文对照表。
fn check_cos_region(region: &str) -> Result<(), String> {
    if region.is_empty() {
        return Err("请填写腾讯云 COS 的地域，如 南京（ap-nanjing）".to_string());
    }
    if COS_REGIONS.iter().any(|(id, _)| *id == region) {
        return Ok(());
    }
    if region == "accelerate" {
        return Err(
            "腾讯云 COS 的全球加速域名（cos.accelerate.myqcloud.com）Markd 不走，请填桶所在的地域，如 南京（ap-nanjing）"
                .to_string(),
        );
    }
    let shaped = ["ap-", "na-", "sa-", "eu-", "me-"]
        .iter()
        .any(|p| region.starts_with(p))
        && region.len() > 3
        && region
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if shaped {
        return Ok(());
    }
    let list = COS_REGIONS
        .iter()
        .map(|(id, zh)| format!("{zh}（{id}）"))
        .collect::<Vec<_>>()
        .join("、");
    Err(format!(
        "认不出腾讯云 COS 的地域「{region}」。可选地域是：{list}；也可以直接粘 cos.<地域>.myqcloud.com 或桶域名"
    ))
}

fn cos_host(cfg: &ImageHostConfig) -> String {
    format!(
        "{}.cos.{}.myqcloud.com",
        cfg.cos_bucket.trim().trim_matches('/'),
        normalize_cos_region(&cfg.cos_region)
    )
}

/// 写进文档的公网地址；设了自定义前缀（CDN 域名）就用它。
fn cos_public_url(cfg: &ImageHostConfig, key: &str) -> String {
    let base = cfg.public_base.trim().trim_end_matches('/');
    if !base.is_empty() {
        let base = if base.starts_with("http://") || base.starts_with("https://") {
            base.to_string()
        } else {
            format!("https://{base}")
        };
        return format!("{base}/{key}");
    }
    format!("https://{}/{key}", cos_host(cfg))
}

/// `q-sign-time`：`{现在-60};{现在+10000}`，与官方 SDK 一致（前头留 60 秒抵消时钟差）。
fn cos_sign_time(now: i64) -> String {
    format!("{};{}", now - 60, now + 10000)
}

/// 参与签名的头：`content-type` 与 `host`。头值要百分号编码（实测 `image/png` 签进去是
/// `image%2Fpng`），按名字排序；同时把 `q-header-list` 一起返回，两者必须同源——
/// 实测只声明不签、或签了不声明都回 `SignatureDoesNotMatch`。
fn cos_signed_headers(host: &str, content_type: &str) -> (String, String) {
    let mut pairs = [
        ("content-type", uri_encode(content_type, true)),
        ("host", uri_encode(host, true)),
    ];
    pairs.sort();
    let canonical = pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    let list = pairs.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(";");
    (canonical, list)
}

/// 格式串：`put\n/{对象名}\n\n{签名头}\n`。第三行是 URL 参数，对象写入恒为空。
/// **对象名按原样进签名**（实测空格、`#`、中文、`%`、`+` 都要原样），与华为 OBS 相反：
/// OBS 要先把对象名百分号编码，这里编码了反而 `SignatureDoesNotMatch`。
fn cos_format_str(key: &str, canonical_headers: &str) -> String {
    format!("put\n/{key}\n\n{canonical_headers}\n")
}

/// 待签字符串：`sha1\n{q-sign-time}\n{格式串的 SHA1}\n`。
fn cos_string_to_sign(sign_time: &str, format_str: &str) -> String {
    format!("sha1\n{sign_time}\n{}\n", sha1_hex(format_str.as_bytes()))
}

/// 两段式密钥（和百度 BOS 一个套路）：`SignKey = hex(HMAC-SHA1(SecretKey, q-sign-time))`，
/// 再把这段十六进制字符串本身当密钥去签待签字符串。
fn cos_signature(secret_key: &str, sign_time: &str, string_to_sign: &str) -> String {
    let sign_key = hmac_sha1_hex(secret_key.as_bytes(), sign_time);
    hmac_sha1_hex(sign_key.as_bytes(), string_to_sign)
}

/// `Authorization` 头：六个 `q-*` 字段用 `&` 连，`q-key-time` 与 `q-sign-time` 同值。
fn cos_authorization(
    secret_id: &str,
    sign_time: &str,
    header_list: &str,
    signature: &str,
) -> String {
    format!(
        "q-sign-algorithm=sha1&q-ak={secret_id}&q-sign-time={sign_time}&q-key-time={sign_time}&q-header-list={header_list}&q-url-param-list=&q-signature={signature}"
    )
}

fn upload_cos(cfg: &ImageHostConfig, key: &str, bytes: &[u8]) -> Result<String, String> {
    let region = normalize_cos_region(&cfg.cos_region);
    check_cos_region(&region)?;
    let host = cos_host(cfg);
    let content_type = content_type_by_ext(key);
    let (canonical, header_list) = cos_signed_headers(&host, &content_type);
    let sign_time = cos_sign_time(chrono::Utc::now().timestamp());
    let sts = cos_string_to_sign(&sign_time, &cos_format_str(key, &canonical));
    let sig = cos_signature(cfg.cos_secret_key.trim(), &sign_time, &sts);
    let auth = cos_authorization(cfg.cos_secret_id.trim(), &sign_time, &header_list, &sig);
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    // 请求行里的对象名要百分号编码（`/` 保留），签名的格式串用原样——两处不一样，别写反。
    let url = format!("https://{host}/{}", uri_encode(key, false));
    let mut resp = agent
        .put(&url)
        .header("Content-Type", &content_type)
        .header("Authorization", &auth)
        .header("User-Agent", "markd-image-host/1.0")
        .send(bytes)
        .map_err(|e| format!("网络请求失败：{e}（上传地址 https://{host}/）"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp
            .body_mut()
            .with_config()
            .limit(8 * 1024)
            .read_to_vec()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        return Err(cos_error(status, &text));
    }
    Ok(cos_public_url(cfg, key))
}

/// 把腾讯云的错误正文（XML，与华为 OBS 同构）翻成中文，并带上腾讯云原话。
/// 下面每条对应关系都是实测拿回来的。
fn cos_error(status: u16, body: &str) -> String {
    let code = xml_tag(body, "Code").unwrap_or_default();
    let message = xml_tag(body, "Message").unwrap_or_default();
    let advice = match code.as_str() {
        "SignatureDoesNotMatch" => {
            "SecretKey 不对，或声明的签名头与实际签进格式串的不一致（对象名要原样、头值要百分号编码）"
        }
        "InvalidAccessKeyId" => {
            "腾讯云查不到这个 SecretId：在「访问管理 → API 密钥管理」里核对，且要与桶属于同一个账号"
        }
        "AccessDenied" if message.contains("expired") => {
            "签名已过期：q-sign-time 只有 10000 秒，本机时钟不准就会一直这样"
        }
        "AccessDenied" => {
            "没有写入权限：给这把密钥挂 COS 的写权限（PutObject），或桶策略拒绝了公网写入"
        }
        "NoSuchBucket" => {
            "桶不存在：桶名要写成「名称-APPID」，且地域要与桶配对（实测桶名对、地域错了也回这一条）"
        }
        "InvalidRequest" if message.contains("Appid") => {
            "桶名格式不对：腾讯云的桶名必须是「名称-APPID」，例如 markd-1253518225"
        }
        "SlowDown" | "TooManyRequests" => "请求太密，稍后重试",
        "" => "请核对地域、桶名与密钥",
        other => {
            return format!("腾讯云上传失败（HTTP {status}，{other}）：请核对地域、桶名与密钥");
        }
    };
    let mut msg = format!("腾讯云上传失败（HTTP {status}）：{advice}");
    let detail = if message.is_empty() {
        brief(body)
    } else {
        message
    };
    if !detail.is_empty() && detail != advice {
        msg.push_str("；腾讯云说：");
        msg.push_str(&detail);
    }
    msg
}

/// 下载远程图片的原始字节；「上传覆盖」需要把云端图片重新交给图床上传。
/// 在后台线程里调用，不要直接放到 UI 线程。
/// 外部图片链接的健康检查结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageLinkCheck {
    /// 返回 2xx，链接可用。
    Ok(u16),
    /// 返回 4xx/5xx 或网络不可达。
    Broken { status: Option<u16>, reason: String },
}

impl ImageLinkCheck {
    pub fn is_broken(&self) -> bool {
        matches!(self, ImageLinkCheck::Broken { .. })
    }

    /// 给菜单/徽标用的短说明，如「HTTP 404」「无法连接」。
    pub fn label(&self) -> String {
        match self {
            ImageLinkCheck::Ok(code) => format!("HTTP {code}"),
            ImageLinkCheck::Broken { reason, .. } => reason.clone(),
        }
    }
}

/// 检测一个外部图片链接是否可访问：先发 HEAD（省流量），服务器不支持 HEAD
/// （405/501）时退回 GET 只读响应头。在后台线程里调用，不要卡住 UI。
pub fn check_remote_image_link(url: &str) -> ImageLinkCheck {
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .timeout_global(Some(std::time::Duration::from_secs(12)))
        .build()
        .into();
    let mut status = match agent
        .head(url)
        .header("User-Agent", "markd-image-link-check/1.0")
        .call()
    {
        Ok(resp) => Some(resp.status().as_u16()),
        Err(ureq::Error::StatusCode(code)) => Some(code),
        Err(e) => {
            return ImageLinkCheck::Broken {
                status: None,
                reason: format!("无法连接：{e}"),
            };
        }
    };
    if matches!(status, Some(405) | Some(501)) {
        status = match agent
            .get(url)
            .header("User-Agent", "markd-image-link-check/1.0")
            .call()
        {
            Ok(resp) => Some(resp.status().as_u16()),
            Err(ureq::Error::StatusCode(code)) => Some(code),
            Err(e) => {
                return ImageLinkCheck::Broken {
                    status: None,
                    reason: format!("无法连接：{e}"),
                };
            }
        };
    }
    match status {
        Some(code) if (200..300).contains(&code) => ImageLinkCheck::Ok(code),
        Some(code) => ImageLinkCheck::Broken {
            status: Some(code),
            reason: format!("HTTP {code}"),
        },
        None => ImageLinkCheck::Broken {
            status: None,
            reason: "没有响应状态码".to_string(),
        },
    }
}

pub fn fetch_remote_bytes(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    let mut resp = agent
        .get(url)
        .header("User-Agent", "markd-image-host/1.0")
        .call()
        .map_err(|e| format!("下载图片失败：{e}"))?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE_BYTES)
        .read_to_vec()
        .map_err(|e| format!("读取图片失败：{e}"))?;
    if bytes.is_empty() {
        return Err("图片内容为空".to_string());
    }
    Ok(bytes)
}

/// 从图片 URL 里取文件名，用于重新上传时生成远端路径。
/// 查询串/片段（图床签名、时间戳）要去掉，百分号编码要还原。
pub fn name_from_url(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    // 去掉协议与主机名：根目录 URL 的最后一个斜杠后面不能误取域名当文件名。
    let without_host = without_query
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(without_query);
    let path = without_host
        .split_once('/')
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let last = path.rsplit('/').find(|s| !s.is_empty()).unwrap_or("");
    let decoded = markd_core_ast::percent_decode(last);
    let name = Path::new(&decoded)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if name.is_empty() {
        "image.png".to_string()
    } else {
        name
    }
}

/// 下载远程图片并解码成 egui 图像；失败返回 None（编辑器显示占位框）。
/// 在后台线程里调用，不要直接放到 UI 线程。
pub fn fetch_remote_image(url: &str) -> Option<egui::ColorImage> {
    let bytes = fetch_remote_bytes(url).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w, h],
        img.as_raw(),
    ))
}

#[cfg(test)]
mod tests;

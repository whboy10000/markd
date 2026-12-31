//! Markd 许可心跳客户端：安装标识、Ed25519 许可凭证验签与降级策略。
//!
//! 本 crate 是「作为许可条件的许可心跳」（见仓库根目录 `TELEMETRY.md`）的客户端实现：
//! - [`install`]：`~/.markd/install_id` 安装标识；
//! - [`store`]：`~/.markd/license.json` 凭证缓存；
//! - [`client`]：`POST /api/v1/license/heartbeat` 心跳请求；
//! - [`keys`] / [`token`]：内置公钥 + compact JWS 验签；
//! - [`policy`]：有效 / 宽限期 / 降级三态判定与企业能力门控；
//! - [`sign`] + `markd-license-tool`：发布包签名、密钥生成与测试凭证签发。
//!
//! 只做阻塞式网络与本地文件操作，不依赖 egui。

pub mod build_info;
pub mod client;
pub mod error;
pub mod keys;
pub mod policy;
pub mod sign;
pub mod store;
pub mod token;

pub use build_info::{BUILD_ID, TARGET};
pub use client::{DEFAULT_BASE_URL, ENV_BASE_URL, HeartbeatRequest, HeartbeatResponse, LicenseClient};
pub use error::LicenseError;
pub use keys::KeySet;
pub use policy::{DegradeReason, ENTERPRISE_FEATURES, GRACE_DAYS, LicenseState};
pub use store::{
    INSTALL_ID_LEN, LicenseRecord, LicenseStore, is_valid_install_id, load_or_create_install_id,
    new_install_id,
};
pub use token::{
    INSTALL_LICENSE_TYP, InstallLicenseClaims, decode_install_license, verify_install_license,
};

//! Markd 账号服务客户端（对接 `markd-backend`）。
//!
//! 只负责「与账号后端通信 + 登录态存取」，不依赖 egui：
//! - [`AccountClient`]：注册 / 登录 / 刷新 / 退出 / 资料 / 会话列表等全部 HTTP 接口；
//! - [`AccountStore`]：把登录态（用户资料 + token 对）持久化到 `~/.markd/account.json`；
//! - [`dto`]：与后端 JSON 字段一一对应的请求 / 响应结构；
//! - [`AuthError`]：后端统一错误体（`{"error":{"code","message"}}`）与网络错误。
//!
//! 这个 crate 只做阻塞式 HTTP（ureq + rustls），界面层应把调用放到后台线程，
//! 不要在 UI 线程里直接 `login()` / `register()`。

pub mod client;
pub mod dto;
pub mod entitlement;
pub mod error;
pub mod store;

pub use client::{AccountClient, DEFAULT_BASE_URL, ENV_BASE_URL};
pub use dto::{
    AuthResponse, CreateOrderRequest, CreateOrderResult, FeatureStateDto, GrantOutcomeDto,
    HealthResponse, LicenseDto, LoginRequest, LogoutAllResponse, MembershipLogDto,
    MembershipLogsResponse, MembershipSnapshotDto, MockPayResponse, OrderDto, OrderListResponse,
    PlanDto, PlanFeatureDto, PlansResponse, RedeemResult, RefreshRequest, RegisterRequest,
    SessionDto, TokenDto, UserDto, channel_label, format_cents,
};
pub use entitlement::{EntitlementCache, EntitlementStore};
pub use error::AuthError;
pub use store::{AccountStore, RememberStore, RememberedLogin, StoredAccount};

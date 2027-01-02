//! `markd-ui-cloud`：Markd 云盘的界面层（设计文档 10.2）。
//!
//! - [`state::CloudUiState`]：持有 `CloudHandle`，把后台事件翻译成界面状态；
//! - [`page::cloud_page`]：首页「云文件 → Markd 云盘」整页；
//! - [`settings_panel::CloudSettingsPanel`]：设置页「云盘」分组；
//! - [`store`]：`~/.markd/cloud/providers.json` 的加密读写。

pub mod local_sync;
pub mod page;
pub mod settings_panel;
pub mod state;
pub mod store;

pub use page::{CloudPageAction, cloud_page, tab_upload_dialog, team_space_page};
pub use settings_panel::CloudSettingsPanel;
pub use state::{CloudAiFileAction, CloudUiEvent, CloudUiState, OfficialAuth};

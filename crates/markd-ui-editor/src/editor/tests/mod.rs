//! 编辑器测试，按主题拆分到子模块。

use self::support::*;
use super::*;

mod bench;
mod block_drag;
mod body_fold;
mod bookmark;
mod commands;
mod drag_matrix;
mod editing;
mod focus;
mod folds;
mod html_embed;
mod layout;
mod line_break;
mod probes;
mod quote_bar;
mod scrollbar;
mod selection;
mod selection_text;
mod stress;
mod support;
mod table_writeback;
mod tables;
mod typing;
mod viewport;

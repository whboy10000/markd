//! 渲染层单元测试，按主题拆分到子模块。

use super::*;
use crate::theme::ThemeKind;

mod all_templates;
mod attachment;
mod block;
mod code_chip;
mod code_wrap;
mod diagram;
mod html_embed;
mod inline;
mod interaction;
mod language;
mod lists;
mod matrix_inline;
mod media;
mod syntax;
mod timeline_block;
mod toc;
mod video;

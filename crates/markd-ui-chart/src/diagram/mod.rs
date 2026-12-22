//! Mermaid 图表渲染：流程图、时序图、饼图、类图、ER 图、甘特图、旅程图与 Git 图。
//! 所有图表都直接用 egui 画布绘制，不依赖外部渲染器。

use super::frames::*;
use crate::theme::Theme;
use egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashMap;

mod architecture;
mod blockdiagram;
mod boxes;
mod c4;
mod class;
mod config;
mod cynefin;
mod er;
mod eventmodeling;
mod flow;
mod gantt;
mod git;
mod ishikawa;
mod journey;
mod json;
mod kanban;
mod packet;
mod pie;
mod quadrant;
mod radar;
mod railroad;
mod requirement;
mod sankey;
mod sequence;
mod swimlane;
mod timeline;
mod treemap;
mod treeview;
mod usecase;
mod venn;
mod wardley;
mod xychart;
mod yaml;

pub use self::{
    architecture::*, blockdiagram::*, boxes::*, c4::*, class::*, config::*, cynefin::*, er::*,
    eventmodeling::*, flow::*, gantt::*, git::*, ishikawa::*, journey::*, json::*, kanban::*,
    packet::*, pie::*, quadrant::*, radar::*, railroad::*, requirement::*, sankey::*, sequence::*,
    swimlane::*, timeline::*, treemap::*, treeview::*, usecase::*, venn::*, wardley::*, xychart::*,
    yaml::*,
};

// 思维导图已拆分为独立 crate `markd-ui-mindmap`，这里整体重导出以保持原有路径兼容。
pub use markd_ui_mindmap::*;
// Git 图同样是自研模块（```gitgraph），与 Mermaid 的 gitGraph 渲染器无关。
pub use markd_ui_gitgraph::*;

/// 拆分 Mermaid 顶部的 YAML frontmatter（`---\n…\n---`）与图表正文。
///
/// Mermaid Studio 生成的配置写在围栏正文开头；画图前必须去掉它，否则首条
/// 非空行是 `---`，图表类型识别会失败并退回原始代码显示。
/// 没有 frontmatter 或未闭合时原样返回 `(None, code)`。
pub fn split_mermaid_frontmatter(code: &str) -> (Option<&str>, &str) {
    let mut it = code.split_inclusive('\n');
    let Some(first) = it.next() else {
        return (None, code);
    };
    if first.trim() != "---" {
        return (None, code);
    }
    let yaml_start = first.len();
    let mut consumed = first.len();
    for line in it {
        let line_start = consumed;
        consumed += line.len();
        let t = line.trim();
        if t == "---" || t == "..." {
            let yaml = code[yaml_start..line_start].trim_matches(['\r', '\n']);
            let body = code[consumed..].trim_start_matches(['\r', '\n']);
            return (Some(yaml), body);
        }
    }
    (None, code)
}

/// 无法识别的图表源码：按代码保真显示（绝不乱画）。
pub fn raw_code(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let r = panel_frame(theme).show(ui, |ui| {
        for line in code.lines() {
            ui.label(
                egui::RichText::new(line)
                    .monospace()
                    .small()
                    .color(theme.dim),
            );
        }
    });
    r.response.interact(Sense::click())
}

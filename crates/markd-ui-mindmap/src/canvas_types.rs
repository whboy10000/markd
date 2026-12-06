use crate::prelude::*;


/// 画布返回给编辑器的命中信息：节点源码行 + 它在屏幕上的矩形。
#[derive(Clone, Copy, Debug)]
pub struct MindHit {
    pub line: usize,
    pub rect: Rect,
}

pub struct MindCanvasOut {
    pub response: egui::Response,
    pub rect: Rect,
    /// 画布内容总尺寸（含编辑留白），编辑器据此把初始滚动居中。
    pub content_size: egui::Vec2,
    pub clicked: Option<MindHit>,
    pub double_clicked: Option<MindHit>,
    /// 右键命中的节点，用来弹 MindMaster 风格的节点菜单。
    pub secondary_clicked: Option<MindHit>,
    pub drag_started: Option<MindHit>,
    /// 鼠标当前悬停的节点；编辑器和画布用它切换抓手光标。
    pub hovered: Option<MindHit>,
    /// 当前帧所有节点的屏幕矩形，拖拽落点靠它吸附到兄弟槽位。
    pub nodes: Vec<MindHit>,
    /// 点中了某个收起节点的「+」徽标（值为源码行号），编辑器据此展开。
    pub collapse_clicked: Option<usize>,
}

impl MindCanvasOut {
    pub fn empty(response: egui::Response) -> Self {
        let rect = response.rect;
        Self {
            response,
            rect,
            content_size: egui::Vec2::ZERO,
            clicked: None,
            double_clicked: None,
            secondary_clicked: None,
            drag_started: None,
            hovered: None,
            nodes: Vec::new(),
            collapse_clicked: None,
        }
    }
}

//! Git 图的数据模型：提交是有 id / 父节点的有向无环图，分支只是指向某个提交的引用。

use egui::Color32;

pub const PALETTE: [[u8; 3]; 6] = [
    [37, 99, 235],
    [214, 158, 0],
    [30, 170, 78],
    [168, 85, 247],
    [234, 100, 40],
    [20, 160, 170],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitKind {
    Root,
    Normal,
    Merge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    /// 稳定标识：仓库导入时是短哈希，手工编辑时是 `editN`。
    pub id: String,
    pub message: String,
    pub author: String,
    pub time: String,
    /// 父提交在 `GitGraph::commits` 里的下标；第一个是主干父节点。
    pub parents: Vec<usize>,
}

impl Commit {
    pub fn kind(&self) -> CommitKind {
        match self.parents.len() {
            0 => CommitKind::Root,
            1 => CommitKind::Normal,
            _ => CommitKind::Merge,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchRef {
    pub name: String,
    pub commit: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitGraph {
    /// 拓扑序提交（父节点先于子节点）。
    pub commits: Vec<Commit>,
    /// 分支 / HEAD 引用，决定左侧泳道徽章的名字。
    pub refs: Vec<BranchRef>,
    /// 用户改过的车道颜色，按分支名匹配（大小写不敏感）。
    pub colors: Vec<(String, [u8; 3])>,
    /// 提交标签：(提交 id, 版本号)。与 ref 分开存，避免改动提交说明。
    pub tags: Vec<(String, String)>,
    /// 当前所在分支；表格里把它的引用标成「最新」。
    pub current_branch: String,
}

impl GitGraph {
    pub fn id_index(&self, id: &str) -> Option<usize> {
        self.commits.iter().position(|c| c.id == id)
    }

    pub fn ref_commit(&self, name: &str) -> Option<usize> {
        self.refs
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(name))
            .map(|r| r.commit)
    }
}

pub(super) fn rgb(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// 用户指定优先；否则按引用顺序取调色板。
pub fn color_of(graph: &GitGraph, name: &str) -> Color32 {
    graph
        .colors
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, c)| rgb(*c))
        .unwrap_or_else(|| {
            let i = graph
                .refs
                .iter()
                .position(|r| r.name.eq_ignore_ascii_case(name))
                .unwrap_or(0);
            rgb(PALETTE[i % PALETTE.len()])
        })
}

/// 兼容旧调用：按分支名找引用下标。
pub fn lane_index(graph: &GitGraph, name: &str) -> usize {
    graph
        .refs
        .iter()
        .position(|r| r.name.eq_ignore_ascii_case(name))
        .unwrap_or(0)
}

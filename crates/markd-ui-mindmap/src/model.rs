/// 一个节点的解析结果。`line` 是它在源码里的行号，插入弹窗用它把预览点选
/// 映射回大纲编辑器里的那一行。
#[derive(Clone, Debug)]
pub struct MindNode {
    pub label: String,
    pub depth: usize,
    pub parent: Option<usize>,
    pub branch: usize,
    pub line: usize,
}

pub fn mindmap_label(line: &str) -> String {
    let l = line.trim();
    if let Some(i) = l.find("((")
        && let Some(j) = l[i + 2..].find("))")
    {
        return l[i + 2..i + 2 + j].trim().to_string();
    }
    for (open, close) in [('[', ']'), ('(', ')'), ('{', '}')] {
        if let Some(i) = l.find(open) {
            let rest = &l[i + 1..];
            if let Some(j) = rest.rfind(close) {
                return rest[..j].trim().trim_matches('"').to_string();
            }
        }
    }
    l.trim_matches('"').to_string()
}

/// 按缩进建树：缩进更深的行是上一行的子节点。
pub fn parse_mindmap(code: &str) -> Vec<MindNode> {
    let mut nodes: Vec<MindNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for (line_no, raw) in code.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("%%")
            || trimmed.starts_with('@')
            || trimmed.eq_ignore_ascii_case("mindmap")
        {
            continue;
        }
        let indent: usize = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let parent = stack.last().map(|&(_, idx)| idx);
        let branch = match parent {
            None => nodes.len(),
            // 一级分支按同级序号取色（1..=6），不能跳着用节点总数，
            // 否则中间夹着孙节点时颜色会错位。
            Some(p) if nodes[p].parent.is_none() => {
                nodes.iter().filter(|n| n.parent == Some(p)).count() + 1
            }
            Some(p) => nodes[p].branch,
        };
        nodes.push(MindNode {
            label: mindmap_label(trimmed),
            depth: stack.len(),
            parent,
            branch,
            line: line_no,
        });
        stack.push((indent, nodes.len() - 1));
    }
    nodes
}

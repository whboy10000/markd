use super::*;

/// Typora 式任务列表：非空任务项回车 → 下一行继承任务标记；
/// 空任务项再回车 → 退出列表，变回普通段落。
#[test]
fn enter_task_list_inherits_then_exits() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();

    let enter = || {
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]
    };
    let is_task = |b: &Block| matches!(b, Block::List { items, .. } if items.last().is_some_and(|item| item.checked == Some(false)));

    // 从普通段落出发，先点「任务列表」转换成任务项（由 app 层 Command::Task 完成，
    // 这里用等价的 insert_task 模拟转换）。
    let mut doc = Document::new("- [ ] 写文档", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );

    // 光标到「写文档」末尾回车 → 下一行应继承任务标记
    state.last_cursor = "写文档".chars().count();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter(),
    );
    assert_eq!(doc.blocks.len(), 1, "回车应在同一列表块内新增任务项");
    assert!(
        is_task(&doc.blocks[0]),
        "非空任务项回车，下一行应仍是任务列表: {:?}",
        doc.blocks[0]
    );

    // 现在光标在新空任务项上，再回车 → 退出列表变普通段落（空行）
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter(),
    );
    assert!(
        !matches!(doc.blocks.last(), Some(Block::List { .. })),
        "空任务项再回车应退出列表、不再是任务项: {:?}",
        doc.blocks.last()
    );
}

/// Typora 式有序/无序列表：非空项回车继承标记，空项回车退出变普通段落。
#[test]
fn enter_list_inherits_then_exits() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let enter = || {
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]
    };

    for (src, body, label) in [
        ("1. 第一项", "第一项", "有序"),
        ("- 第一项", "第一项", "无序"),
    ] {
        let mut doc = Document::new(src, None);
        let mut state = EditorState::default();
        state.active = 0;
        state.focus_req = Some(0);
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        state.last_cursor = body.chars().count();
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            enter(),
        );
        assert_eq!(doc.blocks.len(), 1, "{label}列表回车仍是一个列表块");
        assert!(
            matches!(&doc.blocks[0], Block::List { items, .. } if items.len() == 2),
            "{label}列表非空项回车，同一列表块内应有新的一项: {:?}",
            doc.blocks[0]
        );
        // 空项再回车退出：原列表块拆成 列表 / 空段落
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            enter(),
        );
        assert_eq!(
            doc.blocks.len(),
            2,
            "{label}列表空项回车应把空项拆成独立段落: {:?}",
            doc.blocks
        );
        assert!(
            !matches!(doc.blocks.last(), Some(Block::List { .. })),
            "{label}列表空项再回车应退出: {:?}",
            doc.blocks.last()
        );
    }
}

/// 已勾选任务项回车，新项应为未勾选状态。
#[test]
fn enter_on_checked_task_inherits_unchecked() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let mut doc = Document::new("- [x] 已完成", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    state.last_cursor = "已完成".chars().count();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        matches!(&doc.blocks[0], Block::List { items, .. } if items.len() == 2
            && items[1].checked == Some(false)),
        "已勾选任务项回车，新项应未勾选: {:?}",
        doc.blocks[0]
    );
}

/// 任务列表项里按回车应当换行（拆出新块）；普通段落同理。
#[test]
fn enter_splits_task_item_and_paragraph() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();

    // 任务列表：光标在「任务一」末尾回车，应产生新的一行
    let mut doc = Document::new("- [ ] 任务一\n- [ ] 任务二", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);

    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    // 光标放到第一项文字末尾再回车
    state.last_cursor = "任务一".chars().count();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(doc.blocks.len(), 1, "连续任务列表仍是一个列表块");
    assert!(
        matches!(&doc.blocks[0], Block::List { items, .. } if items.len() == 3),
        "第一项末尾回车应在同一列表块内拆成两项，实际 {:?}",
        doc.blocks[0]
    );

    // 普通段落：光标在中间回车，拆成两段
    let mut doc = Document::new("第一行内容", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    state.last_cursor = 3;
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(
        doc.blocks.len(),
        2,
        "段落里回车应拆成两块，实际块数 {}",
        doc.blocks.len()
    );
}

/// 大纲跳转：点击标题后应把该块设为活动块，并消费滚动请求
/// （之前 scroll_req 只写不读，所以点大纲完全不会滚动）。
/// 行首按退格要把当前块并回上一块（Typora 行为）：
/// 当前块删空后再按一次，应当与上一块合并，而不是毫无反应。
#[test]
fn backspace_at_block_start_merges_previous_block() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("# 标题一\n## 标题二", None);
    assert_eq!(doc.blocks.len(), 2, "两行标题应解析成两个块");

    let mut state = EditorState::default();
    state.active = 1;
    state.focus_req = Some(1);

    let ctx = egui::Context::default();
    // 第一帧：让第二个块的 TextEdit 拿到焦点，光标落在行首
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert_eq!(
        ctx.memory(|m| m.focused()).is_some(),
        true,
        "编辑块应当拿到键盘焦点"
    );
    // 连续按 4 次退格：3 次删掉「标题二」，第 4 次（此时行已空）应当并回上一块
    for _ in 0..4 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
    }

    assert_eq!(
        doc.blocks.len(),
        1,
        "行首退格应把第二块并进第一块，实际仍有 {} 块：{:?}",
        doc.blocks.len(),
        doc.source()
    );
    assert_eq!(doc.source(), "# 标题一", "空行应被并入上一块");
}

// ==================== 围栏块行首退格 ====================
// 规则：` ``` ` 围栏是块语义本身，退格不许把它拆掉。
// 普通文本块（段落/标题/列表）行首退格仍照常并回上一块。

/// 键盘帧驱动器：把第 `idx` 块设为活动块、光标落在字符 `caret`，之后逐帧注入按键。
/// 同一个 Context 用到底，等价于用户真实连续按键。
struct Keys {
    ctx: egui::Context,
    theme: Theme,
    images: ImageCache,
    actions: Vec<crate::render::Action>,
}

impl Keys {
    fn new(doc: &mut Document, state: &mut EditorState, idx: usize, caret: usize) -> Self {
        let mut me = Self {
            ctx: egui::Context::default(),
            theme: Theme::get(crate::theme::ThemeKind::Light),
            images: ImageCache::new(),
            actions: Vec::new(),
        };
        state.active = idx;
        state.focus_req = Some(idx);
        state.caret_req = Some((idx, caret));
        state.last_cursor = caret;
        me.frame(doc, state, vec![]);
        me
    }

    fn frame(&mut self, doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>) {
        run_editor_frame(
            &self.ctx,
            doc,
            state,
            &self.theme,
            &mut self.images,
            &mut self.actions,
            events,
        );
    }

    fn key(&mut self, doc: &mut Document, state: &mut EditorState, key: egui::Key) {
        self.frame(
            doc,
            state,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
    }

    fn type_str(&mut self, doc: &mut Document, state: &mut EditorState, text: &str) {
        self.frame(doc, state, vec![egui::Event::Text(text.into())]);
    }
}

const CODE_SRC: &str = "para\n\n```rust\nlet a = 1;\nlet b = 2;\n```";

fn is_code(doc: &Document, i: usize) -> bool {
    matches!(doc.blocks.get(i), Some(Block::Code { .. }))
}

/// 代码块第一行行首按退格：光标原地不动，代码块原样保留。
/// 以前这一按会把围栏连同代码一起并回上一块，整块代码当场掉成普通段落。
#[test]
fn backspace_at_code_block_start_keeps_block_and_caret() {
    let mut doc = Document::new(CODE_SRC, None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    let mut keys = Keys::new(&mut doc, &mut state, idx, 0);
    for _ in 0..2 {
        keys.key(&mut doc, &mut state, egui::Key::Backspace);
    }
    assert_eq!(doc.source(), CODE_SRC, "退格不该改动代码块一个字节");
    assert_eq!(doc.blocks.len(), 3, "代码块不该被并回上一块");
    assert!(is_code(&doc, idx), "活动块还得是代码块");
    assert_eq!(state.active, idx, "活动块不该跳走");
    assert_eq!(state.last_cursor, 0, "光标应停在第一行第一个字符");
}

/// 删掉代码块里最后一个字符：留一个空代码块，不许塌成空段落。
/// 删到空那一帧同样满足「行首退格」条件，写回必须补回围栏。
#[test]
fn deleting_last_char_in_code_block_keeps_fence() {
    let mut doc = Document::new("para\n\n```rust\nx\n```", None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    let mut keys = Keys::new(&mut doc, &mut state, idx, 1);
    keys.key(&mut doc, &mut state, egui::Key::Backspace);
    assert_eq!(doc.blocks.len(), 3, "只剩一个字符时删掉它不该并块");
    assert!(
        is_code(&doc, idx),
        "删空代码块后要留空围栏，实际 {:?}",
        doc.source()
    );
    assert_eq!(doc.source(), "para\n\n```rust\n\n```");
    assert_eq!(state.active, idx, "活动块该留在代码块里继续写");
    assert_eq!(state.last_cursor, 0, "光标应停在这块唯一的空行行首");
}

/// 空代码块行首退格：整份文档逐字节不变（不写回、不标脏、不多一步撤销）。
#[test]
fn backspace_in_empty_code_block_changes_nothing() {
    let src = "para\n\n```rust\n```";
    let mut doc = Document::new(src, None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    let mut keys = Keys::new(&mut doc, &mut state, idx, 0);
    keys.key(&mut doc, &mut state, egui::Key::Backspace);
    assert_eq!(doc.source(), src, "空代码块里按退格不该写回任何改动");
    assert!(is_code(&doc, idx));
}

/// 空代码块里打一个空格（缩进的第一个字符）：围栏必须留着。
/// 写回空源码会让代码块在敲下第一个空格那一帧就变成普通段落。
#[test]
fn typing_space_in_empty_code_block_keeps_fence() {
    let mut doc = Document::new("para\n\n```rust\n```", None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    let mut keys = Keys::new(&mut doc, &mut state, idx, 0);
    keys.type_str(&mut doc, &mut state, " ");
    assert_eq!(
        doc.source(),
        "para\n\n```rust\n \n```",
        "空格要作为代码留着"
    );
    assert!(
        matches!(&doc.blocks[idx], Block::Code { code, .. } if code == " "),
        "实际 {:?}",
        doc.blocks[idx].source()
    );
}

/// 图表块同理：行首退格不许把 mermaid 围栏并回上一段。
#[test]
fn backspace_at_diagram_start_keeps_fence() {
    let src = "para\n\n```mermaid\ngraph TD;\nA-->B;\n```";
    let mut doc = Document::new(src, None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    let mut keys = Keys::new(&mut doc, &mut state, idx, 0);
    keys.key(&mut doc, &mut state, egui::Key::Backspace);
    assert_eq!(doc.source(), src, "图表块行首退格不该改文档");
    assert!(
        matches!(&doc.blocks[idx], Block::Diagram { .. }),
        "图表块不该被并成段落：{:?}",
        doc.blocks[idx].source()
    );
}

/// 代码组同理：行首退格不许把整组围栏塞进上一段。
/// 这条规则原先写在 merge_into_previous_block 里，现在统一到调用点的 is_fenced 判定。
#[test]
fn backspace_at_code_group_start_keeps_group() {
    let src = r###"para

````code-group
```java
int a = 1;
```
```python
a = 1
```
````"###;
    let mut doc = Document::new(src, None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    assert!(
        matches!(&doc.blocks[idx], Block::CodeGroup { .. }),
        "夹具应是代码组，实际 {:?}",
        doc.blocks[idx].source()
    );
    let mut keys = Keys::new(&mut doc, &mut state, idx, 0);
    keys.key(&mut doc, &mut state, egui::Key::Backspace);
    assert_eq!(doc.source(), src, "代码组行首退格不该改文档");
    assert!(
        matches!(&doc.blocks[idx], Block::CodeGroup { .. }),
        "代码组不该被并回上一段：{:?}",
        doc.blocks[idx].source()
    );
}

/// 退格不再并块之后，围栏块仍要有退出办法：空代码块连按两次回车变回普通段落
/// （块头「删除」按钮是另一条，见 app 层删除确认窗）。
#[test]
fn enter_twice_in_empty_code_block_exits_to_paragraph() {
    let mut doc = Document::new("para\n\n```rust\n```", None);
    let mut state = EditorState::default();
    let idx = doc.blocks.len() - 1;
    let mut keys = Keys::new(&mut doc, &mut state, idx, 0);
    for _ in 0..2 {
        keys.key(&mut doc, &mut state, egui::Key::Enter);
    }
    assert!(
        !is_code(&doc, state.active),
        "空代码块连按两次回车后应退出代码格式，实际 {:?}",
        doc.blocks[state.active].source()
    );
    assert!(
        !doc.blocks.iter().any(|b| matches!(b, Block::Code { .. })),
        "退出后不该还留着代码块：{:?}",
        doc.source()
    );
}

/// 公式块（`$$...$$`）现在是「只读渲染 + 右上角编辑按钮」交互：
/// 点击 / 激活它不能进入源码编辑，回车、退格等按键也不能改写公式源码。
#[test]
fn enter_in_math_block_does_not_edit_source() {
    let mut doc = Document::new("$$\nE = mc^2\n$$", None);
    let mut state = EditorState::default();
    assert!(
        matches!(&doc.blocks[0], Block::Math { .. }),
        "夹具应是公式块，实际 {:?}",
        doc.blocks[0]
    );
    let before = doc.source();
    let caret = "$$\nE = mc^2".chars().count();
    let mut keys = Keys::new(&mut doc, &mut state, 0, caret);
    keys.key(&mut doc, &mut state, egui::Key::Enter);
    keys.key(&mut doc, &mut state, egui::Key::Backspace);

    assert_eq!(doc.blocks.len(), 1, "公式块不应被拆块或合并/删除");
    assert!(
        matches!(&doc.blocks[0], Block::Math { .. }),
        "按键后仍应是公式块：{:?}",
        doc.source()
    );
    assert_eq!(doc.source(), before, "公式块激活态不应被回车/退格改写源码");
}

/// 内容提示下拉插入的提示框（Div 多行块）在编辑态回车应能在框内换行。
#[test]
fn enter_in_callout_block_inserts_newline_inside_box() {
    use crate::ast::{CalloutKind, callout_kind};
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let enter = || {
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]
    };

    for kind in CalloutKind::ALL {
        let src = format!("> {}\n> 第一行", kind.marker());
        let mut doc = Document::new(&src, None);
        let mut state = EditorState::default();
        state.active = 0;
        state.focus_req = Some(0);
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        assert!(
            matches!(&doc.blocks[0], Block::Div { tag, .. } if callout_kind(tag) == Some(kind)),
            "{kind:?} 夹具应是提示框: {:?}",
            doc.blocks[0]
        );
        state.last_cursor = src.chars().count();
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            enter(),
        );
        assert_eq!(
            doc.source(),
            format!("{src}\n> "),
            "{kind:?} 回车应在框内插入带引用前缀的新行"
        );
        // 紧接着打字必须落在新行前缀之后，再回车仍留在同一个框里。
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![egui::Event::Text("第二行".into())],
        );
        assert_eq!(
            doc.source(),
            format!("{src}\n> 第二行"),
            "{kind:?} 回车后打字应落在 `> ` 之后"
        );
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            enter(),
        );
        assert_eq!(doc.source(), format!("{src}\n> 第二行\n> "));
        assert_eq!(doc.blocks.len(), 1, "{kind:?} 连续回车不该拆块");
    }
}

/// 内容提示的编辑缓冲只含提示框正文（不含 `> [!KIND]` 与行首 `>`），
/// 自带 `**标题**` 的提示框标题也留在正文首行可直接改；写回时补回标记行与 `>`。
#[test]
fn callout_edit_buffer_hides_markers_and_roundtrips() {
    use crate::ast::{Block, CalloutKind, callout_kind};
    let src = "> [!TIP]\n> **标题**\n> 正文";
    let doc = Document::new(src, None);
    assert!(
        matches!(&doc.blocks[0], Block::Div { tag, .. } if callout_kind(tag) == Some(CalloutKind::Tip)),
        "夹具应解析为 Tip 提示框: {:?}",
        doc.blocks[0]
    );
    let buf = crate::editor::block_buffer(&doc.blocks[0]);
    assert_eq!(buf, "**标题**\n正文", "编辑缓冲不应露出标记行与 `>` 前缀");
    assert_eq!(
        crate::editor::rebuild_source(&doc.blocks[0], &buf),
        src,
        "未改动时写回必须无损往返"
    );
    // 改正文后写回仍是同一个提示框，标记行和每行 `>` 只应出现一次。
    let edited = crate::editor::rebuild_source(&doc.blocks[0], "**标题**\n正文补充\n第二行");
    let parsed = crate::ast::parse(&edited);
    assert_eq!(parsed.len(), 1, "编辑后仍应只解析出一个提示框: {edited:?}");
    assert!(
        matches!(&parsed[0], Block::Div { tag, .. } if callout_kind(tag) == Some(CalloutKind::Tip)),
        "编辑后应保持 Tip 类型: {:?}",
        parsed[0]
    );
    assert_eq!(
        parsed[0].plain(),
        "标题 正文补充 第二行",
        "编辑后的标题与正文都应保留"
    );
    assert_eq!(
        edited.matches("[!TIP]").count(),
        1,
        "标记行不应重复: {edited:?}"
    );
}

/// 刚插入的空内容提示在编辑态回车换行时不能被当成空块删掉/退化成普通段落。
#[test]
fn enter_in_empty_callout_keeps_callout_shell() {
    use crate::ast::{Block, CalloutKind, callout_kind};
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let mut doc = Document::new("> [!NOTE]\n> ", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    state.last_cursor = 0;
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        matches!(&doc.blocks[0], Block::Div { tag, .. } if callout_kind(tag) == Some(CalloutKind::Note)),
        "空提示框回车后仍应是原类型的提示框: {:?}",
        doc.blocks[0]
    );
    assert_eq!(doc.blocks.len(), 1);
}

/// 空行激活时与正文首行同高，光标高度 = 实际行高；回车拆段不会推动上方文字。
#[test]
fn enter_keeps_above_text_and_blank_caret_matches_font_size() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let mut doc = Document::new("第一行文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    for _ in 0..4 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    state.last_cursor = "第一行文字".chars().count();
    let find_text_pos = |shapes: &[egui::epaint::ClippedShape]| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("第一行") => Some(t.pos),
            _ => None,
        })
    };
    let caret_rect = |shapes: &[egui::epaint::ClippedShape]| -> Option<egui::Rect> {
        let color = egui::Color32::from_rgb(0x7c, 0x5c, 0xff);
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == color && r.rect.width() <= 2.5 => Some(r.rect),
            _ => None,
        })
    };
    let before_shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let before_pos = find_text_pos(&before_shapes).expect("回车前应画出首段文字");
    let band_rect = |shapes: &[egui::epaint::ClippedShape]| -> egui::Rect {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
                _ => None,
            })
            .expect("编辑态应画出当前行高亮带")
    };
    let before_caret = caret_rect(&before_shapes).expect("编辑态应画出自定义光标");
    let before_band = band_rect(&before_shapes);
    assert!(
        (before_caret.height() - before_band.height()).abs() <= 0.6,
        "自定义光标应与当前行高亮带同高：caret={:?} band={before_band:?}",
        before_caret
    );
    assert!(
        before_caret.height() >= theme.blank_edit_height() * 0.7,
        "光标不能塌成紧凑空行高度：caret={:?} 整行={}",
        before_caret,
        theme.blank_edit_height()
    );

    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter,
    );
    for _ in 0..3 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let after_shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let after_pos = find_text_pos(&after_shapes).expect("回车后首段文字仍应画出");
    assert!(
        (after_pos - before_pos).length() < 0.5,
        "回车后上方文字不应跳动：before={before_pos:?} after={after_pos:?}"
    );
    let blank_rect = state
        .last_block_rects
        .iter()
        .find(|(i, ..)| *i == 1)
        .map(|(_, (l, t, r, b))| egui::Rect::from_min_max(egui::pos2(*l, *t), egui::pos2(*r, *b)))
        .expect("回车后应产生空行块");
    assert!(
        (blank_rect.height() - theme.blank_edit_height()).abs() <= 1.0,
        "回车新建的空块应占完整段落高度（每次回车都是一个独立块）：rect={blank_rect:?}"
    );
    let after_caret = caret_rect(&after_shapes).expect("空行编辑态也应画出自定义光标");
    let after_band = band_rect(&after_shapes);
    assert!(
        (after_caret.height() - after_band.height()).abs() <= 0.6,
        "空行光标应与当前行高亮带同高：caret={:?} band={after_band:?}",
        after_caret
    );
    assert!(
        after_caret.height() >= theme.blank_edit_height() * 0.7,
        "空行光标不能塌成紧凑占位高度：caret={:?} 整行={}",
        after_caret,
        theme.blank_edit_height()
    );
}

/// 回归：空行上落字时，光标保持在原位置、不先往下滑一截。
/// 空行激活态必须按一整行正文高度排版，并且块顶位置不随 Blank→Paragraph 改变。
#[test]
fn typing_on_blank_line_keeps_caret_position() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let mut doc = Document::new("普通正文文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    for _ in 0..4 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    state.last_cursor = "普通正文文字".chars().count();
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter,
    );
    for _ in 0..2 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let caret_rect = |shapes: &[egui::epaint::ClippedShape]| -> Option<egui::Rect> {
        let color = egui::Color32::from_rgb(0x7c, 0x5c, 0xff);
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == color && r.rect.width() <= 2.5 => Some(r.rect),
            _ => None,
        })
    };
    let before_shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let before = caret_rect(&before_shapes).expect("空行上应显示自定义光标");
    // 落字前空行与普通段落同高：光标已经位于整行行高的垂直中心。
    let blank_top = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 1)
        .map(|(_, r)| r.1)
        .expect("应有空行块");
    assert!(
        (before.center().y - (blank_top + theme.blank_edit_height() * 0.5)).abs() <= 1.5,
        "空行光标应位于整行行高中心：caret={before:?} block_top={blank_top}"
    );
    state.last_cursor = 0;
    let text = vec![egui::Event::Text("字".into())];
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        text,
    );
    let after_shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let after = caret_rect(&after_shapes).expect("落字后应显示自定义光标");
    assert_eq!(doc.source(), "普通正文文字\n字");
    assert!(
        (after.center().y - before.center().y).abs() <= 1.0,
        "空行落字后光标不应往下滑：before={before:?} after={after:?}"
    );
    let after_block_top = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 1)
        .map(|(_, r)| r.1)
        .expect("应有新段落块");
    assert!(
        (after_block_top - blank_top).abs() <= 1.0,
        "空行变成段落时块顶不应移位：blank_top={blank_top} after_top={after_block_top}"
    );
}

/// 回归：空行小圆点处的光标必须真的可见且会闪烁（不能像之前那样被
/// TextEdit 内框裁成 0 宽/半截而整帧消失）。
#[test]
fn blank_line_caret_is_visible_and_blinks() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let mut doc = Document::new("普通正文文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    for _ in 0..4 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    state.last_cursor = "普通正文文字".chars().count();
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter,
    );
    let color = egui::Color32::from_rgb(0x7c, 0x5c, 0xff);
    let mut seen_on = false;
    let mut seen_off = false;
    let mut visible_width = 0.0f32;
    let mut visible_height = 0.0f32;
    for _ in 0..80 {
        let shapes = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let found = shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == color && r.rect.width() <= 2.5 => {
                Some((r.rect, cs.clip_rect))
            }
            _ => None,
        });
        if let Some((rect, clip)) = found {
            seen_on = true;
            let clipped = rect.intersect(clip);
            visible_width = visible_width.max(clipped.width());
            visible_height = visible_height.max(clipped.height());
        } else {
            seen_off = true;
        }
    }
    assert!(seen_on, "空行上应出现光标（不能整帧被裁掉）");
    assert!(seen_off, "空行光标应会闪烁，不能常亮不灭");
    assert!(
        visible_width >= 1.5,
        "空行光标不能被裁剪成看不见的细线：visible_width={visible_width}"
    );
    // 高亮带与光标按文字实际行框内缩（去掉上下行距留白）后仍应保持接近整行，
    // 不能被 TextEdit 内框裁成一小截。
    let content_h = theme.blank_edit_height();
    assert!(
        visible_height >= content_h * 0.7,
        "空行光标不能被裁短：visible_height={visible_height}, 整行={content_h}"
    );
    assert!(
        visible_height <= content_h - 1.0,
        "空行光标应按文字实际行框内缩，不能铺满整行行框：visible_height={visible_height}, 整行={content_h}"
    );
}

/// 主编辑区输入单个 `-` 不立刻变成列表项；只有补上空格 `- ` 才显示列表标记。
#[test]
fn lone_hyphen_stays_text_until_space_makes_list_item() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let mut keys = Keys::new(&mut doc, &mut state, 0, 0);
    keys.type_str(&mut doc, &mut state, "-");
    assert!(
        matches!(doc.blocks[0], Block::Paragraph { .. }),
        "只输入一个横杠应是普通段落，不应变成列表: {:?}",
        doc.blocks
    );
    assert_eq!(doc.blocks[0].source(), "-", "应原样显示一个横杠");
    assert_eq!(state.active, 0, "仍停留在当前编辑块");

    keys.type_str(&mut doc, &mut state, " ");
    assert!(
        matches!(&doc.blocks[0], Block::List { items, .. } if items.first().is_some_and(|item| item.marker == "-")),
        "横杠加空格后应变成无序列表项: {:?}",
        doc.blocks
    );
    assert_eq!(doc.source(), "- ", "列表标记应与输入一致");
}

/// 连续输入 `---` 先保留三根横杠文本；按回车后才提交为分割线，并在下方新起空段落。
#[test]
fn triple_hyphen_renders_as_text_until_enter_commits_rule() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let mut keys = Keys::new(&mut doc, &mut state, 0, 0);
    for ch in ["-", "-", "-"] {
        keys.type_str(&mut doc, &mut state, ch);
    }
    assert!(
        matches!(doc.blocks[0], Block::Paragraph { .. }),
        "输入 `---` 但未回车时应保持普通文本段落: {:?}",
        doc.blocks
    );
    assert_eq!(doc.blocks[0].source(), "---", "应原样显示三根横杠");
    assert_eq!(state.active, 0, "光标仍在输入中的块");

    keys.key(&mut doc, &mut state, egui::Key::Enter);
    assert!(
        matches!(doc.blocks[0], Block::Rule { .. }),
        "在 `---` 后按回车应提交成 Markdown 分割线: {:?}",
        doc.blocks
    );
    assert_eq!(doc.blocks.len(), 2, "分割线下方应新起一个空段落继续输入");
    assert_eq!(state.active, 1, "光标应落到分割线下方的空段落");
    assert_eq!(
        doc.blocks[1].source().trim(),
        "",
        "下方新段落应为空，便于继续输入: {:?}",
        doc.blocks[1]
    );
}

/// 回归：在普通段落里输入 `1.` 时不能立刻被识别成有序列表，否则接着输入
/// `1` 想得到 `1.1` 时会变成「有序列表 + 正文 1」；只有带空格的显式有序
/// 标记（如工具栏插入的 `1. `）才解析为列表。
#[test]
fn typing_ordered_marker_prefix_stays_plain_paragraph() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for (prefix, tail, expected) in [
        ("1.", "1", "1.1"),
        ("1)", "2", "1)2"),
        ("1.:cn", "条目", "1.:cn条目"),
    ] {
        let mut doc = Document::new("", None);
        let mut state = EditorState::default();
        state.active = 0;
        state.focus_req = Some(0);
        for _ in 0..2 {
            run_editor_frame(
                &ctx,
                &mut doc,
                &mut state,
                &theme,
                &mut images,
                &mut actions,
                vec![],
            );
        }
        // 逐字输入：先敲 `1.` / `1)` / `1.:cn`，此时仍应是普通段落。
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![egui::Event::Text(prefix.to_string())],
        );
        assert!(
            !doc.blocks.iter().any(|b| matches!(b, Block::List { .. })),
            "{prefix:?} 刚输入时不应变成有序列表: {:?}",
            doc.blocks
        );
        // 继续输入后续字符，应保持普通段落并得到字面文本。
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![egui::Event::Text(tail.to_string())],
        );
        assert!(
            !doc.blocks.iter().any(|b| matches!(b, Block::List { .. })),
            "{prefix:?} + {tail:?} 应保持普通段落: {:?}",
            doc.blocks
        );
        assert_eq!(doc.source().trim(), expected, "应保留字面文本 {expected:?}");
    }
}

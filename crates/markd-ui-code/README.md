# markd-ui-code

Markd 的**代码域 UI crate**：把原先散落在 `markd-ui-render`、`markd-ui-chart`、`markd-ui-editor`、`markd-ui`
与 `markd-ui` app 层里的行内代码、代码块、代码组、语言/语法高亮能力收口到一起。

## 依赖方向

```text
markd-ui-render ─┐
markd-ui-editor ─┼──► markd-ui-code ──► markd-core（ast / theme / inline_code 模型）
markd-ui        ─┘                    └► markd-ui-shared（Action 与文本/选区几何辅助）
```

- `markd-ui-code` 不依赖 `markd-ui-render` / `markd-ui-editor` / `markd-ui`，没有反向耦合。
- 行内代码的持久化模型（`InlineCodeStyle` / `InlineCodePrefs`、`<code class="ic-chip">` 解析与 HTML 往返）
  仍留在 `markd-core-ast`：它属于 AST / `Config` 的核心数据层。本 crate 只负责渲染与交互。

## 模块职责

| 模块 | 职责 |
| --- | --- |
| `syntax` | syntect + Oniguruma 后端；加载 VS Code 2026 Light/Dark 主题与 `bat-syntaxes.bin`，产出 egui `LayoutJob` 与折叠提示 |
| `language` | 语言表、别名归一、搜索展平、语言下拉、代码组顶部标签、自动换行按钮 |
| `codeblock` | 语言元数据、模糊搜索排序、粘贴语言识别、最近使用语言 |
| `code_ui` | 代码块工作台：44px 功能栏、语言/设置浮层、行号 gutter、全局 `CodePrefs` |
| `frames` | 三盒外框（`code_panel_shell` / `code_inner_card` / 功能栏 frame）、分隔线、滚动条、Front Matter 围栏 |
| `panel` | 渲染态代码块与代码组的完整绘制：折叠摘要、部分预览、行号、跨块选区与点击命中；由 `CodeRenderEnv` 注入通用渲染字段 |
| `inline_code` | 行内代码样式解析、芯片底形 / 渐变 / 阴影 / 文本格式、预览芯片 |
| `inline_code_popup` | 插入行内代码的样式轻弹窗：状态机、绘制、动效、键盘导航（不含 `MarkdApp`） |

## 上层接入

- `markd-ui-render` 在 `render/mod.rs` 重导出本 crate 的模块与公开项，旧路径（`render::code_job`、`render::press_cells`、
  `render::frames::code_panel_shell` 等）保持不变；`block.rs` 的 `Block::Code` / `Block::CodeGroup` 仅把 `RenderEnv`
  打包成 `CodeRenderEnv` 调 `render_code_panel` / `render_code_group`。
- `markd-ui-editor` 的 `code_edit.rs` 保留编辑态与 TextEdit 绑定（依赖 `EditorState` / `EditKind`），通过 `render::*` 使用本 crate 的 UI 组件。
- `markd-ui` 的 `app/inline_code_popup.rs` 仅剩命令入口、键盘拦截与插入 / 持久化胶水；弹窗本体来自 `markd_ui_code::inline_code_popup`。
- `test-support` feature 导出 `WRAP_TRACE` / `COMBO_TRACE` / `CODE_LANG_TRACE`，上层通过 feature 透传读取。
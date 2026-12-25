# VS Code 2026 主题资源

这里的主题 JSON 取自 Microsoft VS Code 的 `extensions/theme-defaults`（MIT License）：

- `vscode-2026-dark.json` ← `2026-dark.json`（VS Code「2026 Dark」）
- `vscode-2026-light.json` ← `2026-light.json`（VS Code「2026 Light」）

生成时做了四步预处理，供 `vscode-theme-syntect` / syntect 正确还原 VS Code 的配色效果：

1. 递归合并 `include`（`2026-dark → dark_modern → dark_plus → dark_vs`，
   `2026-light → light_modern → light_plus → light_vs`）：`colors` 由上层覆盖下层，
   `tokenColors` 按「基础在前、覆盖项在后」拼接；
2. 把 `scope` 数组 / 逗号 / 竖线拆成逐条单作用域规则，并对同一选择器只保留最后一条——
   syntect 对同分规则是「先出现者赢」，不拆开去重的话 VS Code 2026 的覆盖色会被旧主题压住；
3. 将 `colors.foreground` 与 `colors.editor.foreground` 对齐（转换器会同时读这两个键且遍历顺序不定）；
4. 去掉 JSONC 注释与尾随逗号，整理为合法 JSON。

运行时 `markd-ui-render` 会再把 `fontStyle` 归一成转换器需要的 `font_style`
（`strikethrough` 因 syntect 无对应位而忽略），以保留粗体 / 斜体 / 下划线样式。
# 语言图标素材

本目录收录 [Devicon](https://devicon.dev/)（<https://github.com/devicons/devicon>）的
编程语言 / 工具品牌 SVG，用于代码块语言选择浮层、最近使用 chip 与代码组语言下拉行。

- 每个 `*.svg` 保持 Devicon 原始文件名（如 `cplusplus.svg`、`rust.svg`、`vuejs.svg`）。
- `mapping.tsv` 把围栏语言写法（规范 id，以及 `c++` / `py` / `k8s` 等别名）映射到图标文件名。
- 构建脚本 `crates/markd-ui-code/build.rs` 在编译期把全部 SVG 用 `include_bytes!` 嵌入二进制，
  运行时用 `resvg` 栅格化成 64px 纹理并缓存；发布包不携带本目录、也不在运行时读盘。
- 未收录的冷门语言 / 自定义语言不显示随机缩写，统一绘制简洁的 `</>` 代码徽标。

许可证见同目录 `LICENSE`（MIT，Copyright (c) 2015 konpa）。

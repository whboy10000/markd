# 思维导图分支曲线：项目难点说明

这是本项目思维导图模块里最容易被低估的一块：**看起来只是一根弧线，实际上要同时满足布局、交互、导出、视觉一致性和参考项目 1:1 还原**。本文记录最终采用的算法、为什么它是难点，以及它在项目里的落点。

## 1. 结论：统一算法

主分支连线统一采用 Mind Elixir（`ssshooter/mind-elixir-core`，MIT）里的二次贝塞尔画法：

```text
pct    = clamp(|child.y - root.y| / containerHeight, 0, 1)
offset = (1 - pct) * 0.25 * (rootWidth / 2)
startX = root.centerX + side * (rootWidth * 0.10 + offset)
startY = root.centerY
end    = child 节点靠近中心一侧的边缘中点
curve  = quadratic(start, control(startX, end.y), end)
```

即：

```text
M startX startY Q startX endY endX endY
```

含义：

- 分支靠近中线时，`pct` 小，起点更靠中心卡外侧；分支越靠上/下，起点越往中心卡内侧收。
- 控制点和起点同 X，所以出线方向接近竖直。
- 终点和控制点同 Y，所以入节点时是水平切线。
- 1 个子节点时 `startY == endY`，二次曲线退化为直线；2 个时两条都弯；3 个时中间直、两边弯。

子主题连接和 TaperLine 的水平尾段复用同一算法，再在末端接一段等宽水平线；收细比例按弧长和水平段长度计算，保证「弧段由粗到细、水平段等宽」。

## 2. 为什么这是项目难点

### 2.1 视觉上很简单，数学上很敏感

控制点稍微偏一点，就会出现三种明显错误：

- 出线不是竖直，而是斜着从中心卡里穿出去；
- 入节点时不是水平切线，和文字栏接不上；
- 多个分支同时出现时，弧线互相压在一起，像一捆绳子。

Mind Elixir 的 `pct` 动态内缩解决了第三点：分支越多、越分散，起点分布越均匀，不会挤在中心框同一处。

### 2.2 画布和 SVG 导出必须完全一致

项目里同一条线有两套绘制路径：

- egui 画布用 `painter.add(Shape::line(...))`；
- SVG 导出用 `<path>` 或变宽 `<polygon>`。

如果两边采样方式不同，就会出现「编辑器里好看，导出的图变了形」。现在两边都走同一组采样点：`quad_samples` / `elixir_main_pts`。

### 2.3 曲线要和交互共存

分支线不是静态图，用户会：

- 拖动一级分支或子节点；
- 把分支拖到另一侧；
- 框选后删除；
- 撤销 / 重做。

因此曲线算法必须只依赖「当前节点矩形 + 中心矩形 + 侧别」，不能缓存绝对控制点。拖动时才不会出现线跟不上节点、或者中心节点被带着乱跑的情况。

### 2.4 起点冻结是另一个坑

拖动子节点时，布局重算会重新计算内容包围盒。早期实现里中心节点没有冻结，导致拖子节点时中心也会抖动。现在拖动开始时冻结所有节点（包括中心），布局缓存也允许应用根节点的手动坐标，从而保证中心锚定不动。

## 3. 代码落点

| 位置 | 职责 |
| --- | --- |
| `crates/markd-ui-mindmap/src/paint_basic.rs` | `elixir_main_pts()`：统一生成主分支采样点；`basic_conn()`：Card / TaperLine / 其它基础样式的一级分支调用它 |
| `crates/markd-ui-mindmap/src/geometry.rs` | `connector_points()`：通用连线类型的 Curve / CurveBranch 使用同一二次贝塞尔；`connector_icon_paths()`：连线类型缩略图 1:1 对应项目算法 |
| `crates/markd-ui/src/app/dialogs/mindmap/skeleton_glyph.rs` | 骨架画廊缩略图的统一 `curve()`；锥形分支缩略图的起点也按距离内缩 |
| `crates/markd-ui-mindmap/src/svg.rs` / `paint_basic.rs` | SVG 导出复用同一采样点，变宽时输出多边形 |

## 4. 关键不变量

1. 起点切向竖直、终点切向水平。
2. 起点 X 随分支相对中心的纵向距离动态变化，不写死。
3. 曲线采样点数量固定，egui 与 SVG 共用。
4. TaperLine 只在弧段收细，水平尾段保持等宽。
5. 骨架缩略图、连线类型图标、主画布、导出图片使用同一视觉语言。

## 5. 回归测试

- `elixir_curve_start_moves_with_branch_distance`：验证起点随分支距离内缩。
- `card_branches_straight_and_curved_by_count`：验证 1/2/3 个子节点的直线/弯曲规则。
- `free_layout_keeps_root_anchor_when_child_dragged`：验证拖子节点时中心不被带走。
- `connector_icons_match_project_shapes`：验证连线类型缩略图路径。
- `generic_curve_connector_uses_project_quadratic`：验证通用 Curve 连线确实按二次贝塞尔采样。
- `line_width_and_taper_options_change_rendered_strokes`：验证粗细与渐细导出。

这些测试共同保证：这个「只是画一条线」的功能，在后续改动里不会悄悄退化。

## 6. 参考与许可

算法思路来自 [mind-elixir-core](https://github.com/SSShooter/mind-elixir-core)，该项目使用 MIT 许可证。本项目按其数学思想用 Rust 重新实现，没有直接复制其 TypeScript 源码。

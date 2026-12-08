# 轨道特效与事件工程规范

无需外部图片装饰，仅靠《红与蓝之舞》原生支持的轨道与地砖动效系统，就能做出极具结构感与高级感的段落演变。本手册涵盖轨道动效工具箱、拒绝僵硬预设的 `MoveTrack` 定制范式、机制咬合手法，以及多事件分层编排的工程操作纪律。

---

## 一、静态基调层 vs 动态演出层（职责与选型优先级）

先分清两类轨道事件的本质差异——**编辑器即时可见（静态预处理）**与**游玩触发（动态补间）**：

| 层次 | 事件 | 行为与本项目支持边界 | 实战选型定位 |
| --- | --- | --- | --- |
| **静态基调层** | `ColorTrack` | 预处理着色，从本砖向后沿用（`just_this_tile: True` 限单砖）。本作仅支持单色 `Single`（`RRGGBB`/`RRGGBBAA`/`null` 复位），砖面实际显色为 **`tint * 0.54`**。 | **段落色板定调**与单砖重音点缀（注：原版 `RecolorTrack` 与 `trackStyle` 本作不导入，分段变色由 `ColorTrack` 承接）。 |
| | `PositionTrack` | 预处理静态预摆（`position_offset`、`relative_to`、`rotation`、`scale`、`opacity`、`stick_to_floors`、`just_this_tile`、`editor_only`）。默认向后沿用拖移整段后续轨。 | 轨道静态错层、断口空隙、预散落/预倾斜初始姿态（配合 `MoveTrack` 归位）。 |
| **动态演出层** | `MoveTrack` | **轨道动态演出的绝对主力**。按 `floor` 进砖时刻 + `angle_offset` 定时调度，独立驱动 6 通道（X/Y 位移、旋转、双轴缩放、透明度），支持全套 DOTween 缓动与 `gap_length`。 | 自定义曲线入/退场、暂停砖滑轨接驳、重拍弹跳、高潮散开与聚拢。 |
| | `AnimateTrack` / `ChangeTrack` | 按砖切入/退场动画规则。本作仅支持入场 `None`/`Fade`/`Extend`、退场 `None`/`Fade`/`Retract`，单次过渡时长 `min(半拍, 0.5 秒)`。 | **优先用于轻量淡入/伸展与快速退场防叠砖**；切忌依赖原版那种满屏乱飞的“聚合/分散”僵硬预设。 |
| | `LightBridge` | 本作原生支持。目标区间砖块 5 步闪烁显现（`turn_off: False`）或闪烁隐去（`turn_off: True`），可配 `brightness`（0–1）与闪光 `color`。 | 科技/电音风“断桥点亮”、间奏分段显现与旧轨清理。 |
| | `CollectTrack` | 本作原生支持。已通过轨道按 `InCubic` 吸入目标坐标或目标砖并旋转缩小隐藏。 | 极具冲击力的尾段收束与同步清理旧轨防遮挡。 |

### 地砖配色安全线（针对本作 `tint * 0.54` 特性）
- 本作 `ColorTrack` 将 `tint` 用作砖边高光，砖面底色为 **`tint * 0.54`**。
- 过暗色（如 `#222222`）会导致砖面融进黑底；过亮纯白（`#FFFFFF`）又会压过砖面图标。
- **推荐范围**：砖色明度保持在 **55%–85%**，且与 GLSL 背景保持至少 **4.5:1** 亮度反差。
- **段落色彩叙事范式**：Intro 冷灰/暗青 → Verse 暖铜/柔色 → Build-up 渐亮或转警报色 → Drop 高对比主题色 → Break 褪色/冷调 → Outro 沉静收束。

---

## 二、`MoveTrack` 高阶动效范式与读谱安全窗口

### 2.1 三段式自定义“丝滑入/退场动画”（替代僵硬内置预设）
原版内置的 `聚合/分散` 动画轨迹死板、碎砖乱飞极易干扰读谱。若希望做出富有弹性与曲线质感的高级入/退场，优先用 `MoveTrack` 搭建标准三段式结构：

1. **阶段 1：全局或段首预隐藏**
   - 在起点或段落前，用 `MoveTrack`（`duration: 0`、`opacity: 0`）或 `PositionTrack(opacity=0)` 将待入场区段砖块预先隐身。
2. **阶段 2：提前负角度瞬移预置 + 同拍号弹性归位**
   - **预置事件（1/2）**：`start_tile: (0, "ThisTile")`, `end_tile: (0, "ThisTile")`（或小区间），`duration: 0`, `position_offset: (5, 0)`（或轻微旋转/缩放），`opacity: 0`, **`angle_offset: -1440`**（提前 8 拍），`ease: "Linear"`。
   - **归位事件（2/2）**：同区间、`duration: 4`（拍）、`position_offset: (0, 0)`（归零即精准回到预摆真位）、`opacity: 100`、**`angle_offset: -1440`**（与上一步相同负偏移）、**`ease: "OutBack"`**（轻快过冲回弹）或 **`"OutCubic"`**（丝滑刹停）。
3. **阶段 3：过砖干净退场**
   - 小球踩过之后（如 `angle_offset: 180–360`），触发 `MoveTrack` 向反侧轻微滑开并 `opacity: 0`（`ease: "OutQuad"`），或直接用 `AnimateTrack(track_disappear_animation="Fade", beats_behind=1.0)` / `CollectTrack` 清理旧轨。

### 2.2 读谱安全窗口硬性红线（提前量 > 动画时长）
- **核心约束**：任何“飞入/淡入归位”的轨道动效，**提前触发拍数必须严格大于动画持续拍数**，最迟在小球抵达前 **2–4 拍**完成 90%–100% 归位并完全静止！
  - 例：上文提前 8 拍（`-1440°`）启动、耗时 4 拍完成，恰好留出 4 拍完全静止的读谱窗口。
- `AnimateTrack` 的 `beats_ahead` 常规段严禁 `< 2.5` 拍，高速段（≥180 BPM）须提至 **`4–6` 拍**。
- 正在击打的砖块严禁剧烈乱飞；若想做极微小的装饰性弹跳/震颤而不干扰读球，必须把该段设 `stick_to_floors: False`。

### 2.3 机制与动效咬合：暂停砖“滑轨接驳”配方
轨道位移不应无端晃动，而应可视化音乐与机制语义。经典范例：
1. 在 `Pause(duration=2)` 暂停砖后方，用 `PositionTrack` 为下一段轨道留出固定空间断口（如 `position_offset: (2, 0)`）。
2. 在该暂停砖上同步挂载 `MoveTrack`：
   - 目标：`start_tile: (0, "ThisTile")`, `end_tile: (0, "ThisTile")`（仅移动暂停砖自身）；
   - **`duration: 2`**（严格等于暂停拍数）；
   - **`position_offset: (2, 0)`**（严格等于断口距离）；
   - **`ease: "OutExpo"`**（起步干脆、尾段精准贴合）。
3. 实机表现：小球在暂停砖等待的 2 拍内，暂停砖载着小球以机械渡槽般的平滑曲线滑行 2 格，恰好在暂停结束起跳瞬间与下段轨道严丝合缝接驳！

### 2.4 区间索引与隔砖波浪技巧
- **局部固定段演出**：切 `Start` 基准（如 `(7, "Start")` ~ `(16, "Start")`），打开砖号编号核对绝对索引，避免前方改砖连累区间；
- **通用模板复用**：保持 `ThisTile` 相对索引（`(0, "ThisTile")` ~ `(0, "ThisTile")`），按目标砖列表通过 `adrb-editor` MCP 的 `add_actions` 批量写入并赋予统一 `event_tag` 便于整组调优；
- **隔砖波浪**：用 `gap_length: 1`（隔一砖作用一砖）搭配错开的 `angle_offset`，做出交错起伏的韵律波浪；
- **旧砖盖新砖必清原则**：凡折返、发卡弯、循环圈、风车段，必须主动把 `beats_behind` 压至 **`0.5–1.5` 拍**，或配 `MoveTrack(opacity=0)` / `CollectTrack` / `LightBridge(turn_off=True)` 确保新砖压过前旧砖已完全透明。

---

## 三、`PositionTrack` 四大实战避坑与性能边界

1. **严防“球轨分离”灾难（`stick_to_floors`）**：
   - 若用 `PositionTrack` 做了真实空间断层或位移却把 `stick_to_floors` 设为 `False`，星球会继续停在旧坐标虚空中空转，而远处错位的轨道自己逐个亮起，彻底毁灭读谱！
   - 凡真实空间断层接驳，必须确保 `stick_to_floors: True`（默认）。仅在装饰性原地微震时才谨慎关闭。
2. **单砖调整必开 `just_this_tile: True`**：
   - `PositionTrack` 与 `ColorTrack` 默认向后沿用，修改单砖位置/角度/颜色时漏开 `just_this_tile`，会把整张谱后半截全部拖歪或染变色。
3. **排障用 `editor_only: True` 须区分实机需求**：
   - 编辑器中可用 `editor_only: True` 临时拉开重叠轨道方便选砖绑事件，游戏渲染会忽略它；凡需要实机生效的断层或错层，必须确认 `editor_only: False`。
4. **严守图集包络性能边界（`TRACK_CELL_TILES`）**：
   - 本作烘焙时，每个受 `MoveTrack` 影响的砖会在空间哈希中登记其**整个动画运动包络覆盖的全部网格**（含 `OutBack`/`Elastic` 越界余量）。
   - 避免让上百块砖同时平移几十砖距或缩放 5 倍，防止片元着色器单格循环数暴涨拖垮帧率；每次大范围增改 `MoveTrack` 后立即调用 `validate_chart` 核查图集尺寸（`≤512×4096`）与 `TRACK_CELL_TILES` 预警，同时严守非初始检查点总数上限 **7 个**。

---

## 四、多通道特效工程与 `adrb-editor` MCP 高效操作纪律

通过 `adrb-editor` MCP 组织大量视觉事件时，务必遵守以下四条工程纪律：

1. **先稳轨道主走向，再数字化精确锚定**
   - 视觉演出必须建立在走向规整的轨道之上；动手排事件前先调用 `manage_sections(op="list")` 与 `query_tiles` 获取精确乐段锚点与每砖时刻/坐标，并可用 `control_editor_view(show_tile_numbers=true)` 在编辑器画面直观对照砖号，所有跨砖持续时间与索引区间均以精确数值核算，严禁肉眼盲估。
2. **非破坏性分层叠加（绝不误覆同砖其他通道）**
   - 一块砖常同时挂着镜头、轨道位移、染色与屏幕后处理事件。通过 `adrb-editor` MCP 编辑时，必须遵循“**先查再增/改**”原则：
     - 用 `query_actions(start_floor=..., end_floor=...)` 先确认该区间已有事件；
     - 用 `add_actions` 增量追加新通道（天然不覆盖同砖已有事件）；
     - 修改既有事件只用 `update_actions(updates=[{id, patch}])` 做局部字段更新，避免整段误删；
     - 同一 `floor` 上核查是否存在互相覆盖的同通道补间。
3. **语义化 `event_tag` 分组与批量管理**
   - 给同一套轨道动效、波浪入场或乐段变色批量写入统一 `event_tag`（如 `"intro_reveal"`、`"drop1_wave"`）；调优或返工时直接 `query_actions(event_tag=...)` 检视、`update_actions` 批改或 `remove_actions(event_tag=...)` 精准清除，误操作随时调用 `undo_redo` 回退。
4. **短闭环实时预览与截帧校验**
   - 每编排完一个乐段，立即调用 `validate_chart` 查红线、调用 `render_preview_frames` 截关键帧确认入退场提前量与旧砖清理效果，并调用 `control_editor_view(viewport="chart", preview_camera=true, floor=..., speed=50/100, playing=true)` 在 ADRB Editor 中实时慢放与原速核查曲线过渡。

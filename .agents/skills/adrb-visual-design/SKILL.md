---
name: adrb-visual-design
description: >-
  《红与蓝之舞》（ADanceOfRedAndBlue）专业视觉演出与特效设计指南。全程基于 adrb-editor MCP（内置实时编辑器服务器）完成街机与 Minecraft 玩家双镜头运镜（MoveCamera / ShakeScreen / playerRoll / playerFovOffset / playerStrength）、原生屏幕后处理（Flash / 21 种 SetFilter / Bloom）、轨道动态特效（ColorTrack / AnimateTrack / ChangeTrack / PositionTrack / MoveTrack / LightBridge / CollectTrack）、滤镜美学与光污染控制、装饰/视差/轴心原理转译，以及 GLSL 逐曲背景着色器（adrb_bg_<song_id>.h / SONG_BACKGROUNDS）的实时 OpenGL 编译校验、离屏截帧自检、编辑器视口联动预览与导出实装。谱面采音、BPM/偏移校准与轨道几何构型请先使用 adrb-chart-design 技能完成。
---

# 红与蓝之舞视觉演出与特效设计指南

本技能专注**双镜头运镜、原生屏幕后处理、轨道动效、特效美学、视差构图与 GLSL 逐曲背景演出**，严格对齐《红与蓝之舞》的街机屏幕着色器、轨道图集烘焙与 Minecraft 第一人称 3D 双镜头管线，**全程通过 `adrb-editor` MCP 在 ADRB Editor 中实时编辑、编译校验并直接查看真实渲染效果**。

> **前置协作约定**：开工前确认谱面已由 `adrb-chart-design` 在 `.adrb` 工程中完成纯轨道采音、BPM/偏移锁死与基础读谱验收。**视觉阶段严禁私自篡改谱面节奏时间轴或为炫技牺牲前方 3–4 砖可读性。**

## 视觉设计四条铁律

1. **可读性绝对优先（视觉层级不可倒置）**：画面权重严格遵循 `红蓝双球与待击 3–4 砖 > 砖面图标与判定字 > 轨道色彩与动效 > 环境背景与后处理滤镜`。任何导致“看不清下一砖去哪”的效果一律判为设计失误。
2. **暗底托前景，严守光敏与防晕红线**：常态背景明度压在 `0.04–0.28`，避开高饱和纯红/纯蓝吞球；严禁 3–60 Hz 满屏强闪与叠加过曝爆白；严守 MC 第一人称 3D 视角横滚/震屏/FOV 防晕红线。
3. **音乐节拍锚定与非破坏性分组管理**：周期性镜头呼吸、重拍脉冲一律锚定**音乐节拍/原曲时间轴**，通过 `adrb-editor` MCP 批量生成并加注语义化 `event_tag` 方便整组查询/更新/清理，拒绝破坏同砖其他通道（注：`RepeatEvents`、`SetConditionalEvents`、`SetInputEvent` 已被转换器过滤，不予使用）。
4. **原生事件与 GLSL 背景分工清晰**：运镜（`MoveCamera`/`ShakeScreen`）、轨道动效（`ColorTrack`/`AnimateTrack`/`ChangeTrack`/`PositionTrack`/`MoveTrack`/`LightBridge`/`CollectTrack`）与节拍后处理（`Flash`、21 种 `SetFilter`、`Bloom`）直接走本项目原生事件；背景图案、多层视差、轴心运动、宽屏遮幅、主题转场与非原生装饰意图统一实现为**无状态纯函数 GLSL 背景着色器** `adrb_bg_<song_id>.h`。

## 全程 `adrb-editor` MCP 视觉编辑与效果验收门禁

所有运镜、轨道特效、后处理事件与 GLSL 背景着色器的编写、编译调试与预览验收，**全程通过 `adrb-editor` MCP 工具操作**，修改实时同步到正在运行的 ADRB Editor，并经由真实 OpenGL 3.3 管线渲染（不再编写独立 HTML/WebGL 预览页面）。

1. **未过审禁止写入模组工程**：在用户通过 ADRB Editor 实时观看视觉效果并明确审核通过前，**只保存为 `.adrb` 工程文件**（`save_project`）；**不得**导出写入 `src/bp/adrb_scripts/lib/charts/<song_id>.py`、**不得**新增或修改 `src/rp/shaders/glsl/adrb_bg_<song_id>.h` 与 `renderer/background/config.py` 的 `SONG_BACKGROUNDS`，也**不得**执行 `tools/build_charts.py` 改动游戏资源。
2. **着色器实时真机级编译校验**：通过 `set_background_shader` 写入 GLSL 背景源码，编辑器立即调用真实 OpenGL 3.3 管线编译；编译失败会直接返回报错行号与日志，编译通过立即在编辑器预览画面生效。
3. **设计完后直接通过 MCP 查看效果与交付审核**：
   - **完整规则审计**：调用 `validate_chart` 检查图集尺寸（`512×4096` 上限）、`TRACK_CELL_TILES` 性能预算、检查点上限（`≤7`）、坐标范围（`±2048`）、图标冲突及 MC 第一人称 3D 防晕阈值（`player_roll` / `player_fov_offset`）。
   - **运行时状态精查**：调用 `inspect_frame_state` 核对关键乐段与切镜时刻的镜头 `focus`/`rotation`/`zoom` 以及生效中的 `Flash`/`SetFilter`/`Bloom` 后处理参数。
   - **真实 OpenGL 离屏截帧**：调用 `render_preview_frames` 批量渲染各乐段代表帧、高潮强效帧、检查点续玩帧与尾奏帧（含真实 GLSL 背景、轨道动效、双球、闪光、滤镜与 Bloom；支持 `grid: true` 拼多宫格或保存 PNG 至 `.tmp/`），直接核对对比度、读谱安全与视觉层次并呈现给用户。
   - **实时联动编辑器界面**：调用 `control_editor_view` 切换 `viewport: "chart"`、`preview_camera: true`（开启谱面作者镜头），跳至开局或指定乐段/时刻并播放（支持 `speed` 0–100 慢放检查缓动曲线，或切换 `viewport: "shader"` 查看着色器代码），让用户在 ADRB Editor 中直接实时观看动态效果。
4. **过审后再导出实装**：按用户反馈通过 MCP 快速迭代（可随时 `undo_redo`、`update_actions`、`set_background_shader`、`save_project`），待用户明确确认通过后，再用 `export_project` 导出 `.py` 谱面与 `.h` 背景着色器并完成工程构建。

## 视觉演出六阶段制作管线（全程 `adrb-editor` MCP）

1. **载入工程、核对结构与参考主关范例**
   - 调用 `open_project` 打开由 `adrb-chart-design` 产出的 `.adrb` 工程（或通过 `get_project_summary` / 只读资源 `adrb://project/current` 确认当前工程状态），读取 `adrb://schema/events` 与 `adrb://schema/enums` 核对全部 16 种合法事件与枚举白名单。
   - 调用 `manage_sections(op="list")`、`query_tiles`、`query_actions` 核对乐段表（Intro / Verse / Build-up / Drop / Break / Outro）、检查点砖号与原曲时长。
   - 查阅 [视觉参考谱面索引](examples/INDEX.md)（8 份代表性官谱主关）及项目实装范例 `adrb_bg_artificial_chariot.h`，确定本曲视觉母题、主色板与双镜头风格。
2. **双端全局设置与轨道动效编排**
   - 调用 `update_settings` 配置 `camera_rotation_target`、`camera_shake_target`、`camera_pulse_target`、`stick_to_floors` 及开局镜头初始态（`relative_to`/`position`/`rotation`/`zoom`）。
   - 调用 `add_actions`（配合 `query_actions`/`update_actions`/`remove_actions`）编排轨道静态与动态视觉层：`ColorTrack`（段落配色基调，留意 `tint * 0.54` 显色）、`PositionTrack`（静态预摆/错层）、`MoveTrack`（优先三段式自定义缓动入退场替代僵硬预设）、`AnimateTrack`/`ChangeTrack`（防旧砖盖新砖）、`LightBridge`、`CollectTrack`。
   - 详见 [轨道特效与事件工程规范](references/track-vfx-and-workflow.md)。
3. **双镜头运镜与原生后处理编排（街机 2D × MC 玩家 3D）**
   - 通过 `add_actions` 编排街机 2D 取景（`MoveCamera` 的景别缩放方向、前瞻偏移、5 种参照系、DOTween 缓动与定镜微晃保活）与玩家 3D 通道（`player_roll`、`player_fov_offset`、`player_strength`），严防 3D 眩晕；周期性重拍呼吸按节拍精确计算后批量写入并打统一 `event_tag` 便于维护，检查点处显式补齐镜头复位。
   - 节拍强冲击与段落氛围可克制叠加原生 `Flash`、`SetFilter`（21 种滤镜）与 `Bloom`，严格避开光污染、爆白与滤镜隐藏零点陷阱。
   - 详见 [双镜头运镜编排指南](references/camera-choreography.md)。
4. **编写 GLSL 逐曲背景着色器并实时 OpenGL 编译校验**
   - 调用 `get_shader_template` 获取标准签名与内置变量约定（或 `get_background_shader` 读取现有源码）。
   - 编写无状态纯函数 `vec3 drawBackground_<song_id>(vec2 uv, highp vec2 world, highp float songTime)`，严禁依赖全局 `TIME`；运用双坐标系（`uv` vs `world`）、多层视差与轴心变换、SDF 形状与色板解耦、黑场非对称转场、宽屏电影遮幅与暗底可控辉光构建高级质感。
   - 调用 **`set_background_shader`** 写入工程并实时经 OpenGL 3.3 管线编译校验，有报错按返回行号即刻修正。
   - 详见 [装饰视差、滤镜美学与 GLSL 背景演出](references/background-filters-and-shaders.md)。
5. **通过 MCP 审计、离屏截帧与编辑器实时预览（实装门禁）**
   - 调用 `save_project` 保存当前 `.adrb` 工程（内嵌完整谱面、音频与 GLSL 着色器）。
   - 调用 `validate_chart` 清零红线错误并审查警告；调用 `inspect_frame_state` 核对关键帧镜头与后处理参数；调用 `render_preview_frames` 批量截帧（涵盖准备起播、各乐段、高潮强效、各检查点与尾奏，`grid: true` 拼多宫格直观对比）。
   - 调用 `control_editor_view(viewport="chart", preview_camera=true, ...)` 联动 ADRB Editor 窗口实时播放与定位，让用户直接观看动态效果并提出调优意见，按反馈循环迭代直至明确批准。
6. **审核通过后 MCP 导出、登记构建与视觉四轮验收**
   - 用户确认通过后，先 `save_project` 存盘，再分别调用：
     - `export_project(format="py", output_path="src/bp/adrb_scripts/lib/charts/<song_id>.py", audio_segments=True, song_id="<song_id>")`
     - `export_project(format="shader_h", output_path="src/rp/shaders/glsl/adrb_bg_<song_id>.h")`
   - 在 `src/bp/adrb_scripts/modules/renderer/background/config.py` 的 `SONG_BACKGROUNDS` 登记精准采样时长（`原曲总采样数 / 采样率`）；
   - 运行 `py -3 -B tools/build_charts.py --tracks-only`（全量上线时跑 `build_charts.py`），逐项完成对比度与读谱验收、MC 第一人称防晕疲劳度测试、准备/游玩/续关/失败/通关五态无状态一致性测试与性能终检。
   - 详见 [视觉常见错误与验收清单](references/visual-mistakes-and-review.md)。

## `adrb-editor` MCP 常用工具速查（视觉阶段）

| 阶段 | MCP 工具 / 资源 | 用途 |
| --- | --- | --- |
| **工程与协议** | `open_project` / `get_project_summary` / `save_project` / `undo_redo` / 资源 `adrb://schema/events`、`adrb://schema/enums`、`adrb://project/current` | 载入 `.adrb` 工程、核对 16 种事件与 21 种滤镜枚举、保存与回退 |
| **设置与结构** | `get_settings` / `update_settings` / `manage_sections` / `query_tiles` | 配置双镜头路由与初始视野、查阅乐段和精确落拍秒数 |
| **视觉事件编排** | `query_actions` / `add_actions` / `update_actions` / `remove_actions` | 按 `event_tag` / 砖区间管理镜头、轨道动效与 `Flash`/`SetFilter`/`Bloom` |
| **GLSL 背景** | `get_shader_template` / `get_background_shader` / `set_background_shader` | 获取模板、读写背景着色器并经 OpenGL 3.3 实时编译校验 |
| **审计与看效果** | `validate_chart` / `inspect_frame_state` / `render_preview_frames` / `control_editor_view` | 图集/防晕审计、帧状态查询、真实 OpenGL 离屏截帧/多宫格、实时控制编辑器播放与镜头预览 |
| **过审导出** | `export_project` | 导出模组 `.py` 谱面（`format="py"`）与独立 GLSL 背景文件（`format="shader_h"`） |

## 《红与蓝之舞》视觉引擎能力边界速查

完整字段以只读资源 `adrb://schema/events`、`adrb://schema/enums` 及 `docs/谱面编写.md`、`docs/红与蓝之舞谱面参数.md` 为准：

| 类别 | 本项目原生支持（共 16 种标准事件） | 转换器剔除 / 须改由 GLSL 背景或批量生成替代 |
| --- | --- | --- |
| **地砖表现** | `tile_shape`（统一 `Long`）、`stick_to_floors`、`PositionTrack`、`MoveTrack`（按进砖时刻定时调度）、`ColorTrack`（单色 `Single`）、`AnimateTrack`（`Fade`/`Extend`/`Retract`）、`ChangeTrack`、`LightBridge`、`CollectTrack` | `Short` 砖型、`trackStyle`、`RecolorTrack`、多色渐变/彩虹/贴图地砖 |
| **双镜头运镜** | `MoveCamera`、`ShakeScreen`；**本项目扩展**：`camera_rotation_target`/`camera_shake_target`/`camera_pulse_target`、`player_roll`、`player_fov_offset`、`player_strength` | `RepeatEvents`、`SetConditionalEvents`、`SetInputEvent`（已被转换器过滤，周期运镜改为按拍批量生成事件）；任何 `hitbox="Event"` 装饰碰撞触发事件 |
| **原生屏幕后处理** | **`Flash`**（`Background`/`Foreground`）、**`SetFilter`**（21 种原生滤镜：6 畸变 `Fisheye`/`Waves`/`LightWater`/`Aberration`/`Glitch`/`MotionBlur` + 7 色彩 `Grayscale`/`Sepia`/`Invert`/`Contrast`/`Posterize`/`Drawing`/`OilPaint` + 8 氛围 `VHS`/`Static`/`Grain`/`Compression`/`EightiesTV`/`Rain`/`Blizzard`/`PixelSnow`）、**`Bloom`**（均编译至原曲时间轴，实时可预览） | `SetFilterAdvanced`、`HallOfMirrors`、`ScreenTile`、`ScreenScroll`、`SetFrameRate` 及未在 21 种列表内的滤镜（转译至 GLSL 背景或改用原生滤镜近似） |
| **逐曲背景与场景** | **独立 GLSL 管线**：`src/rp/shaders/glsl/adrb_bg_<song_id>.h` + `SONG_BACKGROUNDS`（严格按 `songTime` 绘制，早于轨道与双球，输入/判定/事件均不触发背景动画） | `.adofai` 内的 `CustomBackground`、`SetBackgroundColor`、`AddDecoration`/`MoveDecorations`/`AddText`/`SetText`/`AddObject`/`SetObject`/`AddParticle`/`SetParticle`/`EmitParticle` |

### 视觉工程硬限制（编译与性能红线）

- **轨道时钟与空间范围**：`MoveTrack` 及地砖特效时钟量化为 256 刻/秒（有效范围约 `-8 s` 至 `504 s`）；`PositionTrack` / `MoveTrack` 坐标范围 `±2048` 砖距。
- **检查点上限**：非初始检查点总数不得超过 **7 个**。
- **图集与片元性能**：全轨道数据贴图 `TEXTURE_2` 上限 `512×4096`（`validate_chart` 自动审计）；严禁把上百砖同时大范围平移或大幅缩放（会急剧撑大 `TRACK_CELL_TILES` 包络循环）；背景着色器贴图统一进 `TEXTURE_1`，善用包围盒早退与 O(1) 网格散点控帧。
- **四组 uniform 协议铁律**：街机屏通信固定为 `EXTRA_ACTOR_UNIFORM1..4`，视觉扩展不得绕过 `ScreenView.frame()` / `draw_planets()` 私自提交或新增第五组。

## 视觉资源导出与构建命令

> **执行前提**：以下导出写入与构建步骤**仅在用户通过 ADRB Editor / MCP 预览效果明确审核通过后执行**。

1. **通过 MCP 导出谱面与背景着色器（推荐首选）**：
   - 先调用 `save_project` 保存最终 `.adrb` 工程；
   - 导出谱面：`export_project(format="py", output_path="src/bp/adrb_scripts/lib/charts/<song_id>.py", audio_segments=True, song_id="<song_id>")`；
   - 导出背景：`export_project(format="shader_h", output_path="src/rp/shaders/glsl/adrb_bg_<song_id>.h")`。
2. **登记背景与执行资源构建**：
   - 在 `src/bp/adrb_scripts/modules/renderer/background/config.py` 的 `SONG_BACKGROUNDS` 注册 `("<曲名>", <原曲总采样数> / <采样率>.0)`；
   - 运行构建命令：
     ```powershell
     py -3 -B tools/build_charts.py --tracks-only    # 仅改轨道特效或 GLSL 背景时快速重建图集与背景分发
     py -3 -B tools/build_charts.py                  # 全量构建（含音轨、封面粒子与字形图集）
     ```

## 参考手册与示例导航

- [视觉参考谱面索引](examples/INDEX.md)：8 份官谱主关的运镜/轨道动效/视效编排对照与项目实装 GLSL 范例索引。
- [双镜头运镜编排指南](references/camera-choreography.md)：`MoveCamera` 缩放反向直觉与 5 种参照系、DOTween 缓动与对称呼吸/重力公式、定镜微晃保活、基于 `adrb-editor` MCP 的节拍批量生成与 `event_tag` 分组管理、街机 2D × MC 3D 双镜头防晕红线。
- [轨道特效与事件工程规范](references/track-vfx-and-workflow.md)：静态与动态轨道事件分层、`MoveTrack` 三段式自定义入退场、读谱提前量硬约束、暂停砖滑轨接驳、`PositionTrack` 避坑、本作 `LightBridge`/`CollectTrack` 与基于 `adrb-editor` MCP 的非破坏性多通道操作纪律。
- [装饰视差、滤镜美学与 GLSL 背景演出](references/background-filters-and-shaders.md)：视觉层级与明度安全线、原生 `Flash`/`SetFilter`/`Bloom` 与 GLSL 背景的协同分工、装饰双坐标系与轴心/平行/视差偏移原理、虚拟深度栈与混合/遮罩公式、经典配方及基于 `adrb-editor` MCP 的 GLSL 实时编译开发闭环。
- [视觉常见错误与验收清单](references/visual-mistakes-and-review.md)：运镜眩晕、轨道动效遮挡、球轨分离、滤镜零点/爆白与无状态破坏等高频错误清单，及基于 `adrb-editor` MCP 的视觉四轮验收协议。

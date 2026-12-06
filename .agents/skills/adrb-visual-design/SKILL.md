---
name: adrb-visual-design
description: >-
  《红与蓝之舞》（ADanceOfRedAndBlue）专业视觉演出与特效设计指南。凡涉及为本项目设计、编写、移植、审核或优化街机与 Minecraft 玩家双镜头运镜（MoveCamera / ShakeScreen / playerRoll / playerFovOffset）、轨道动态特效（ColorTrack / AnimateTrack / ChangeTrack / PositionTrack / MoveTrack / LightBridge / CollectTrack）、事件复用与条件触发（RepeatEvents / SetConditionalEvents / SetInputEvent）、滤镜美学与光污染控制、装饰/视差/轴心原理转译，以及编写与注册 GLSL 逐曲背景着色器（adrb_bg_<song_id>.h / SONG_BACKGROUNDS）时，均启用本技能。谱面采音、BPM/偏移校准与轨道几何构型请先使用 adrb-chart-design 技能完成。
---

# 红与蓝之舞视觉演出与特效设计指南

本技能专注**双镜头运镜、轨道动效、特效美学、视差构图与 GLSL 逐曲背景演出**，严格对齐《红与蓝之舞》的街机屏幕着色器、轨道图集烘焙与 Minecraft 第一人称 3D 双镜头管线。

> **前置协作约定**：开工前确认谱面已由 `adrb-chart-design` 完成纯轨道采音、BPM/偏移锁死与基础读谱验收。**视觉阶段严禁私自篡改谱面节奏时间轴或为炫技牺牲前方 3–4 砖可读性。**

## 视觉设计四条铁律

1. **可读性绝对优先（视觉层级不可倒置）**：画面权重严格遵循 `红蓝双球与待击 3–4 砖 > 砖面图标与判定字 > 轨道色彩与动效 > 环境背景与滤镜`。任何导致“看不清下一砖去哪”的效果一律判为设计失误。
2. **暗底托前景，严守光敏与防晕红线**：常态背景明度压在 `0.04–0.28`，避开高饱和纯红/纯蓝吞球；严禁 3–60 Hz 满屏强闪与叠加过曝爆白；严守 MC 第一人称 3D 视角横滚/震屏/FOV 防晕红线。
3. **声明式复用与非破坏性叠加**：周期性镜头呼吸、重拍脉冲一律锚定**音乐节拍/原曲时间轴**并通过 `RepeatEvents` 或纯函数模板声明式驱动，拒绝暴力复制粘贴与覆盖破坏同砖其他通道。
4. **原生能力与 GLSL 背景分工清晰**：运镜与轨道动效走本作原生事件；原版 `.adofai` 中的背景、滤镜、闪光、Bloom 与装饰物不会被转换器导入，必须将其视觉意图（色板、视差、遮罩、转场呼吸、宽屏构图、轴心运动）转译为**无状态纯函数 GLSL 背景着色器** `adrb_bg_<song_id>.h`。

## 交付门禁：先交付 HTML 预览，审核通过后才实装

任何双镜头运镜、轨道动态特效或 GLSL 逐曲背景演出在写入游戏工程前，**必须先交付可交互 HTML 预览给用户查看真实动态效果，待用户明确审核通过后才可实装**：

1. **未过审禁止实装**：在用户确认 HTML 视觉预览通过前，**不得**将运镜/轨道特效事件写入 `src/bp/adrb_scripts/lib/charts/<song_id>.py`，**不得**新增或修改 `src/rp/shaders/glsl/adrb_bg_<song_id>.h` 与 `renderer/background/config.py` 的 `SONG_BACKGROUNDS`，也**不得**执行 `tools/build_charts.py` 改动游戏资源。
2. **预览文件位置与形式**：保存为工作区临时目录内的独立单文件 HTML（如 `.tmp/<song_id>_visual_preview.html`），按街机屏 **3×2 比例**实时渲染，支持载入对应 `.ogg` 原曲同步播放。
3. **HTML 预览必备审核要素**：
   - **WebGL 实时复现 GLSL 背景着色器**：直接以等价的 `uv`、`world` 与 `songTime` 纯函数片元逻辑渲染背景演出（包含多层视差、轴心动画、转场呼吸、遮幅与辉光）；
   - **叠加轨道动效与双球读谱实景**：同步渲染待击地砖（`ColorTrack` 含 `tint * 0.54` 显色、`AnimateTrack`、`PositionTrack`、`MoveTrack`、`LightBridge`、`CollectTrack`）、红蓝双球与砖面图标，直检对比度与前瞻读谱清晰度；
   - **双镜头同步示意**：还原街机 2D 镜头（`MoveCamera` 平移/旋转/缩放、`ShakeScreen`），并可视化呈现 MC 第一人称 3D 视角的 `playerRoll`、`playerFovOffset` 与 `playerStrength` 变化曲线/边框提示；
   - **全状态审核控件**：支持播放/暂停、时间轴拖拽、检查点瞬间跳转、**五态切换（准备页 / 游玩 / 检查点续关 / 失败定格 / 通关尾奏）**及 80% 安全区参考线开关。
4. **过审后再实装**：根据用户对 HTML 预览的视觉反馈快速迭代，待用户明确确认通过后，再将视觉事件与 GLSL 背景正式落入工程并执行构建。

## 视觉演出六阶段制作管线

1. **审阅谱面结构与参考主关范例**
   - 核对曲目乐段表（Intro / Verse / Build-up / Drop / Break / Outro）、检查点砖号与原曲精确秒数（`采样数 / 采样率`）。
   - 查阅 [视觉参考谱面索引](examples/INDEX.md)（8 份代表性官谱主关的镜头与轨道事件编排）及项目实装范例 `adrb_bg_artificial_chariot.h`、`adrb_bg_flight_of_the_bumblebee.h`，确定本曲视觉母题与主色板。
2. **轨道静态基调与动态动效编排**
   - 用 `ColorTrack` 定段落配色基调，用 `PositionTrack` 做静态预摆/错层（核对 `stick_to_floors` 防球轨分离）；
   - 用 `MoveTrack`（优先自定义缓动入退场替代僵硬预设）、`AnimateTrack`（防旧砖盖新砖）、`LightBridge`、`CollectTrack` 塑造空间叙事与机制咬合（如暂停砖滑轨接驳）。
   - 详见 [轨道特效与事件工程规范](references/track-vfx-and-workflow.md)。
3. **双镜头运镜编排（街机 2D × MC 玩家 3D）**
   - 先规划街机 2D 取景（`MoveCamera` 的景别缩放方向、前瞻偏移、5 种参照系、DOTween 缓动与定镜微晃保活），再显式划分 `cameraRotationTarget` / `cameraShakeTarget` / `cameraPulseTarget` 与 `playerRoll` / `playerFovOffset` / `playerStrength`，严防 3D 眩晕；
   - 周期律动使用节拍模式 `RepeatEvents` 封装，检查点恢复补齐镜头与 `on_checkpoint_tag` 复位。
   - 详见 [双镜头运镜编排指南](references/camera-choreography.md)。
4. **设计 GLSL 逐曲背景演出与滤镜质感方案**
   - 构思并编写与 `src/rp/shaders/glsl/adrb_bg_<song_id>.h`（签名 `vec3 drawBackground_<song_id>(vec2 uv, highp vec2 world, highp float songTime)`）等价的无状态纯函数背景着色器逻辑，严禁依赖全局 `TIME`；
   - 运用双坐标系（`uv` vs `world`）、视差与轴心变换、SDF 形状与色板解耦、混合模式与遮罩、黑场非对称转场、宽屏电影遮幅与暗底可控辉光构建高级质感；
   - 详见 [装饰视差、滤镜美学与 GLSL 背景演出](references/background-filters-and-shaders.md)。
5. **交付 HTML 视觉预览并等待用户审核（实装门禁）**
   - 生成独立单文件预览 `.tmp/<song_id>_visual_preview.html`（WebGL 实时背景 + 轨道动效 + 双镜头示意 + 五态与检查点切换），交付用户直观查看实际效果；按意见调优直至用户明确通过。
6. **审核通过后写入工程、烘焙构建与视觉四轮验收**
   - 用户确认 HTML 预览通过后，正式写入轨道/镜头事件、`src/rp/shaders/glsl/adrb_bg_<song_id>.h` 并登记 `SONG_BACKGROUNDS` 精确采样时长；
   - 运行 `py -3 -B tools/build_charts.py --tracks-only`（全量上线时跑 `build_charts.py`），逐项完成对比度与读谱验收、MC 第一人称防晕疲劳度测试、准备/续关/失败/通关五态无状态一致性测试、以及图集性能边界终检。
   - 详见 [视觉常见错误与验收清单](references/visual-mistakes-and-review.md)。

## 《红与蓝之舞》视觉引擎能力边界速查

完整字段见 `docs/谱面编写.md` 与 `docs/红与蓝之舞谱面参数.md`：

| 类别 | 本项目原生支持 | 转换器自动剔除 / 须改由 GLSL 背景转译 |
| --- | --- | --- |
| **地砖表现** | `tileShape`（统一 `Long`）、`stickToFloors`、`PositionTrack`、`MoveTrack`（定时或 `onCheckpointTag` 恢复）、`ColorTrack`（单色 `Single`）、`AnimateTrack`（`Fade`/`Extend`/`Retract`）、`ChangeTrack`、`LightBridge`、`CollectTrack` | `Short` 砖型、`trackStyle`、`RecolorTrack`、多色渐变/彩虹/贴图地砖、未转为定时的命中触发 `MoveTrack`（需 `--time-move-track-tag`） |
| **镜头与触发** | `MoveCamera`、`ShakeScreen`、`RepeatEvents`、`SetConditionalEvents`、`SetInputEvent`，以及场景导入的 `JerkCamera`/`RestoreCamera`/`SetCameraPulse`/`RotateCamera`；**本项目扩展**：`cameraRotationTarget`/`cameraShakeTarget`/`cameraPulseTarget`、`playerRoll`、`playerFovOffset`、`playerStrength` | 任何由 `hitbox="Event"` 装饰碰撞触发的镜头、震动、轨道或条件/重复事件 |
| **背景、滤镜与装饰** | **独立 GLSL 管线**：`src/rp/shaders/glsl/adrb_bg_<song_id>.h` + `SONG_BACKGROUNDS`（严格按 `songTime` 绘制，早于轨道与双球，输入/判定/事件均不触发背景动画） | `.adofai` 内的 `CustomBackground`、`SetBackgroundColor`、`Flash`、`SetFilter`、`SetFilterAdvanced`、`Bloom`、`HallOfMirrors`、`ScreenTile`、`ScreenScroll`、`SetFrameRate`、`AddDecoration`/`MoveDecorations`/`AddText`/`SetText`/`AddObject`/`SetObject`/`AddParticle`/`SetParticle`/`EmitParticle` |

### 视觉工程硬限制（编译与性能红线）

- **轨道时钟与空间范围**：`MoveTrack` 及地砖特效时钟量化为 256 刻/秒（有效范围约 `-8 s` 至 `504 s`）；`PositionTrack` / `MoveTrack` 坐标范围 `±2048` 砖距。
- **检查点变体上限**：带 `on_checkpoint_tag` 恢复的 `MoveTrack` 谱面，非初始检查点总数不得超过 **7 个**。
- **图集与片元性能**：全轨道数据贴图 `TEXTURE_2` 上限 `512×4096`；严禁把上百砖同时大范围平移或大幅缩放（会急剧撑大 `TRACK_CELL_TILES` 包络循环）；背景着色器贴图统一进 `TEXTURE_1`，善用包围盒早退与 O(1) 网格散点控帧。
- **四组 uniform 协议铁律**：街机屏通信固定为 `EXTRA_ACTOR_UNIFORM1..4`，视觉扩展不得绕过 `ScreenView.frame()` / `draw_planets()` 私自提交或新增第五组。

## 视觉资源构建命令

> **执行前提**：以下源码写入与构建命令**仅在 HTML 视觉预览已交付并获得用户明确审核通过后执行**。

```powershell
py -3 -B tools/convert_chart.py "assets/charts/<song_id>.adofai" --audio-segments  # 含命中标签转定时加 --time-move-track-tag <tag>
py -3 -B tools/build_charts.py --tracks-only                                        # 仅改轨道特效或 GLSL 背景时快速重建图集与背景分发
py -3 -B tools/build_charts.py                                                      # 全量构建（含音轨、封面粒子与字形图集）
```

## 参考手册与示例导航

- [视觉参考谱面索引](examples/INDEX.md)：8 份官谱主关的运镜/轨道动效/视效编排对照与项目实装 GLSL 范例索引。
- [双镜头运镜编排指南](references/camera-choreography.md)：`MoveCamera` 缩放反向直觉与 5 种参照系、DOTween 缓动与对称呼吸/重力公式、定镜微晃保活、`RepeatEvents`/`SetConditionalEvents`/`SetInputEvent` 复用架构、街机 2D × MC 3D 双镜头防晕红线。
- [轨道特效与事件工程规范](references/track-vfx-and-workflow.md)：静态与动态轨道事件分层、`MoveTrack` 三段式自定义入退场、读谱提前量硬约束、暂停砖滑轨接驳、`PositionTrack` 避坑、本作 `LightBridge`/`CollectTrack` 与编辑器高效非破坏性操作流。
- [装饰视差、滤镜美学与 GLSL 背景演出](references/background-filters-and-shaders.md)：视觉层级与明度安全线、装饰双坐标系与轴心/平行/视差偏移原理、虚拟深度栈与混合/遮罩公式、原版 11 种视效与隐藏零点避坑、经典配方（黑场转场/电影宽屏/暗底辉光/隧道）向无状态 GLSL 背景着色器的系统转译。
- [视觉常见错误与验收清单](references/visual-mistakes-and-review.md)：运镜眩晕、轨道动效遮挡、球轨分离、滤镜零点/爆白与无状态破坏等高频错误清单，及视觉四轮验收协议。

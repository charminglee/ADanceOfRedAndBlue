---
name: adrb-chart-design
description: >-
  《红与蓝之舞》（ADanceOfRedAndBlue）专业谱面设计与轨道采音指南。全程基于 adrb-editor MCP（内置实时编辑器服务器）完成选曲拆解、Demucs 分轨波形分析、BPM 与偏移（Offset）测定、乐理采音、参考内置示例谱面构型、轨道多样性演进、中旋（999）与旋转（Twirl）用法、乐段与逐砖采音标注、检查点规划、规避采音硬错，以及通过 MCP 实时预览、截帧检查与导出实装。运镜编排、后处理滤镜、轨道视觉特效与 GLSL 逐曲背景演出请配合使用 adrb-visual-design 技能。
---

# 红与蓝之舞谱面设计指南

本技能专注**采音、节奏架构、轨道几何构型与读谱手感**，严格对齐《红与蓝之舞》的判定引擎与轨道烘焙管线，**全程通过 `adrb-editor` MCP 在 ADRB Editor 中实时完成制作与预览验收**；所有双镜头运镜、屏幕后处理、轨道动态特效与 GLSL 逐曲背景演出由配套技能 `adrb-visual-design` 负责。

## 强制要求：必须以内置示例谱面为参考，严禁随意设计轨道

本技能在 `examples/` 下内置了源自 `assets/adofai-research-20261123` 的全部 **168 份标准参考谱面**（`examples/main/` 17 份完整主关 + `examples/tutorials/` 151 份节奏与键型教学小关）。

**轨道设计硬性协议（违反即视为不合格）**：

1. **动笔前必查示例库**：在编写任何新曲轨道、重排旧谱或设计某段节奏键型前，**必须先打开 [示例谱面索引](examples/INDEX.md)**，按目标节奏型与难度梯度检索并**实际阅读至少 2–3 份对应示例 `.adofai` 文件**的 `angleData` 与事件落位。
2. **以参考库几何范式为母体**：所有常规段落（直道、直角弯、反拍、蛇形、斜步、三连音、六边形、中旋补拍、发卡弯、多押等）必须沿用、镜像或合理组合示例谱面中已验证的经典几何结构；严禁脱离示例库凭空编造违背直觉的拐弯路径、无规律碎角度或无理折返。
3. **坚持“角度具象化节奏”本质**：ADOFAI 的核心体验是看到角度就能瞬间读出拍值。不得为追求表面花哨而随意堆砌纯匀拍雪花、乱插异角中旋突刺或频繁无动机换向。
4. **“先会走，再学跑”**：先用示例库中最清晰工整的常规键型把节奏踩死、走顺，再在重复乐段通过标准四维变换（倍速、旋转展开、中旋重置、弧线包络）增加多样性；严禁在基础节奏未对齐前强行做炫技花活。

## 全程 `adrb-editor` MCP 协同与效果验收门禁

所有谱面新建、导入、分轨分析、铺砖、加事件、标乐段、写采音注释与预览验收，**全程通过 `adrb-editor` MCP 工具操作**，所有修改都会实时同步到正在运行的 ADRB Editor 界面（不再手工编写独立 HTML 预览页面，也不直接手写临时 JSON/Python 谱面绕过编辑器）。

1. **未过审禁止写入模组工程**：在用户通过 ADRB Editor 实时查看并明确审核通过前，**只保存为 `.adrb` 工程文件**（`save_project`）；**不得**导出写入 `src/bp/adrb_scripts/lib/charts/<song_id>.py`、**不得**修改 `src/bp/adrb_scripts/common/worlds.py`，也**不得**执行 `tools/build_charts.py` 改动游戏包资源。
2. **工程内必备可审信息（全程通过 MCP 写入）**：
   - **完整元数据与全局设置**：通过 `update_project_metadata` 写入曲名、作者、谱师、难度；通过 `update_settings` 锁死 `bpm`、`offset`、`countdown_ticks`、`separate_countdown_time`。
   - **内嵌音频与 Demucs 分轨波形**：通过 `set_project_audio` 导入原曲并用 `separate_audio_stems` 生成多轨分轨波形，编辑器实时显示多轨波形并支持试听、进度拖动与 0%–100% 倍速慢放。
   - **乐段标记**：通过 `manage_sections` 标出全部乐段（Intro / Verse / Build-up / Drop / Break / Outro），支持在编辑器内一键跳转。
   - **逐砖采音与乐器标注**：通过 `set_tile_annotations` 为地砖写入采音说明（`note`）与乐器声部（`instrument`），选中任意地砖即可在编辑器检查器中直观查看。
3. **设计完后直接通过 MCP 查看效果与交付审核**：
   - **自动审计**：调用 `validate_chart` 检查坐标边界（`±2048`）、检查点数量（`≤7`）、单砖单图标覆盖冲突（`Checkpoint > Speed > Twirl > Pause`）、网格重叠密度与图集尺寸（`512×4096`）。
   - **帧态与截帧自检**：调用 `inspect_frame_state` 核对关键砖号/时刻的瞬时 BPM 与双球位置；调用 `render_preview_frames`（支持单帧或多帧 `grid: true` 拼图）用真实 OpenGL 管线输出关键乐段构型图，直接检查读谱空间并呈现给用户。
   - **实时联动编辑器界面**：调用 `control_editor_view` 切至 `viewport: "chart"`、开启 `show_tile_numbers: true`，跳转至起始或指定乐段/砖号，按需设置 `speed`（如 `50` 慢放核拍或 `100` 原速）与 `playing: true`，让用户直接在 ADRB Editor 实时观看、试听、试玩与微调。
4. **过审后再导出实装**：根据用户反馈继续用 `adrb-editor` MCP 迭代（随时可 `undo_redo` 与 `save_project`），待用户明确批准后，再通过 `export_project` 导出 `.py` 并完成模组接入与资源构建。

## 专业谱师四条铁律

1. **先对，再好（准确度一票否决）**：BPM、全局偏移与每一拍的角度比例必须严格精准。你可以排版普通，但绝不能踩错拍或犯低级逻辑错（低 BPM 误用窄角双押、`45°+90°` 冒充三压/轮指、双押 `Twirl` 或 `SetSpeed` 放错格）。
2. **听感先于炫技**：每个落脚点都必须有明确音乐依据（人声、主旋律、鼓点或钢琴骨架），闭眼凭听觉能对齐，睁眼看几何能预判。
3. **可读性与实机手感先于理论对称**：保持轨道主走向稳定、预判前方 3–4 砖、零无意义自重叠；任何编辑器里好看但上机易起手癖或遮挡视线的图形必须推翻重做。
4. **纯轨道先独立成立，并为演出留位**：不靠运镜和特效遮丑，纯轨道本身就必须好打好玩；同时在采音阶段就固定整体推进趋势，并为后续 `adrb-visual-design` 的歌词/主题展示段预留简洁直线空间。

## 纯谱面设计七阶段管线（全程 `adrb-editor` MCP）

按顺序推进，前一步未锁死并验收前不进入下一步（杜绝后期改 BPM 牵一发而动全身）：

1. **建工程、导入音频与 Demucs 分轨波形提取（前置步骤）**
   - 准备 44.1 kHz / 48 kHz 无损或高码率 `.ogg` 音源至 `assets/songs/<song_id>.ogg`（曲目 ID 满足 `[a-z][a-z0-9_]*`）；严禁用 MP3 测完偏移再转 OGG。
   - 调用 `create_project` 新建空白 `.adrb` 工程（或 `open_project` 打开已有 `.adrb` / 导入 `.adofai` / `.json` / `.txt` / `.py`），并用 `update_project_metadata` 补齐曲名、作者、谱师与难度，调用 `save_project` 存盘至 `.tmp/<song_id>.adrb`（或用户指定路径）。
   - 调用 `set_project_audio(action="import", path="assets/songs/<song_id>.ogg")` 内嵌原曲音频，再调用 **`separate_audio_stems()`** 执行 Demucs（`htdemucs_6s`）分轨（已有缓存自动复用），同步更新编辑器多轨波形并获取各分轨路径与统计信息。
   - 结合 `get_waveform_slice` 查看各分轨能量分布、辨识各轨实际音色乐器，划定全曲乐段表（Intro / Verse / Build-up / Drop / Break / Outro）、主采/补拍声部、主走向趋势与检查点规划。
2. **锁定 BPM 与偏移（Offset）**
   - 调用 `detect_audio_onsets` 在打击乐/底鼓分轨检测开头与中后段（≥64–128 拍跨度）瞬态起音时间戳，结合 `get_waveform_slice` 精细复核，将恒速段误差压至 $\le 3\text{ ms}$；真变速曲分段标定节点。
   - 调用 `update_settings` 锁定 `bpm`、`offset`、`countdown_ticks` 与 `separate_countdown_time`（随时可用 `get_settings` 核对）。
   - 详见 [BPM、偏移与采音方法论](references/bpm-sync-and-mapping.md)。
3. **查阅示例谱面并通过 MCP 搭建纯轨道骨架**
   - 按 [示例谱面索引](examples/INDEX.md) 查出本曲涉及的全部节奏型范例（教学关 + 同风格主关），选定对应几何骨架。
   - 通过 `insert_tiles` / `set_tile_angles` / `delete_tiles` 编排 `angle_data`，通过 `add_actions` / `update_actions` / `remove_actions` 写入纯节奏与机制事件：`SetSpeed`、`Twirl`、`Pause`、`Checkpoint`（及必要的防重叠 `PositionTrack` 错层）。
   - 遵循 `180° = 1 拍`、$\Delta t = \frac{\theta}{3 \cdot \text{BPM}}$，同步用 `manage_sections` 标注乐段、用 `set_tile_annotations` 写入逐砖采音与乐器标注，配合 `query_tiles` 与 `control_editor_view`（`speed: 50`–`70` 慢放精校 → `100` 原速验收）按“小段铺砖 + 实时核拍”闭环推进。
   - 详见 [BPM、偏移与采音方法论](references/bpm-sync-and-mapping.md)。
4. **轨道多样性演化与中旋/旋转精修**
   - 重复乐段（如第二遍副歌/Drop 2）通过「同音异形」四维变换、主体不变+中旋补拍或重编新节奏（若编曲改变）消除复读疲劳；用中旋消除多余折返与纯凑角度 `Twirl`。
   - 用 `query_tiles` / `query_actions` 核对变更区间，用 `set_tile_angles` / `insert_tiles` / `update_actions` 精修，误改随时 `undo_redo`。
   - 详见 [键型词典、轨道多样性与读谱规范](references/patterns-and-readability.md)。
5. **空间排布、防重叠与本作专属规则审计**
   - 整理全曲主轴走向，确保前后乐段空间隔离、多圈回环错层提示；严格核对“旧砖盖新砖”渲染顺序、单砖单图标覆盖优先级（`Checkpoint > Speed > Twirl > Pause`）以及多按豁免阈值（2–3 押 $\le 30^\circ$，4 押 $\le 15^\circ$）。
   - 调用 **`validate_chart`** 执行自动规则审计，清零全部 `errors` 并逐条消解 `warnings`（尤其图标覆盖冲突、坐标越界、高密重叠与检查点上限）。
   - 详见 [键型词典、轨道多样性与读谱规范](references/patterns-and-readability.md)。
6. **通过 MCP 实时查看效果并交付用户审核（实装门禁）**
   - 调用 `save_project` 保存当前 `.adrb` 工程。
   - 调用 `render_preview_frames` 批量渲染各乐段代表帧与难点构型帧（`grid: true` 拼多宫格或单帧检视），配合 `inspect_frame_state` 复核关键拍点状态。
   - 调用 `control_editor_view` 将编辑器切换到 `viewport: "chart"`、`show_tile_numbers: true`，定位至首砖或重点乐段，向用户展示截帧与审计摘要并引导用户在 ADRB Editor 中直接实时播放/慢放/试玩验收；按反馈在工程内迭代直至用户明确批准。
7. **审核通过后 MCP 导出实装与纯谱面四轮审谱**
   - 用户明确通过后，调用 `export_project(format="py", output_path="src/bp/adrb_scripts/lib/charts/<song_id>.py", audio_segments=True, song_id="<song_id>")` 导出模组谱面，完成曲目登记与资源构建，并完成纯谱面四轮审谱。
   - 详见 [谱面常见错误与审谱清单](references/chart-mistakes-and-review.md)。
   - **交接**：保存好最终 `.adrb` 工程文件，直接交由 **`adrb-visual-design`** 技能在同一 `.adrb` 工程上继续通过 `adrb-editor` MCP 编排双镜头运镜、轨道特效、原生后处理与 GLSL 逐曲背景演出。

## `adrb-editor` MCP 常用工具速查（谱面阶段）

| 阶段 | MCP 工具 / 资源 | 用途 |
| --- | --- | --- |
| **工程与元数据** | `create_project` / `open_project` / `save_project` / `get_project_summary` / `update_project_metadata` / `undo_redo` | 新建/打开/保存 `.adrb` 工程、查状态、改元数据、撤销重做 |
| **音频与测速** | `set_project_audio` / `separate_audio_stems` / `get_waveform_slice` / `detect_audio_onsets` | 导入原曲、Demucs 分轨、查分轨波形包络与起音时间戳 |
| **设置与协议** | `get_settings` / `update_settings` / 资源 `adrb://schema/events`、`adrb://schema/enums` | 读写 BPM/Offset/倒数设置，查阅合法字段与枚举白名单 |
| **轨道与标注** | `query_tiles` / `insert_tiles` / `set_tile_angles` / `delete_tiles` / `manage_sections` / `set_tile_annotations` | 查坐标时刻、增删改砖角、标乐段、写逐砖采音与乐器说明 |
| **节奏事件** | `query_actions` / `add_actions` / `update_actions` / `remove_actions` | 管理 `SetSpeed` / `Twirl` / `Pause` / `Checkpoint` / `PositionTrack` |
| **审计与看效果** | `validate_chart` / `inspect_frame_state` / `render_preview_frames` / `control_editor_view` | 编译规则审计、查单帧运行时态、OpenGL 截帧预览、实时控制编辑器播放与视角 |
| **过审导出** | `export_project` | 导出模组 `.py` 谱面（含 `audio_segments`）或标准 `.json` |

## 《红与蓝之舞》轨道与节奏引擎边界

完整字段以 `adrb://schema/events`、`docs/谱面编写.md` 与 `docs/红与蓝之舞谱面参数.md` 为准：

| 类别 | 本项目原生支持 | 转换器剔除 / 不支持 |
| --- | --- | --- |
| **轨道与节奏** | `angle_data`（含 `999` 中旋）、`SetSpeed`（`bpm` / `multiplier` / `angle_offset`）、`Twirl`、`Pause`、`Checkpoint`、`PositionTrack`（用于错层与预摆） | `pathData` 旧字符谱（导入 `open_project` 时须先为 `angleData`）、`pitch != 100`、`Hold`、`FreeRoam`、`MultiPlanet`（三球）、`ScaleRadius`、`AutoPlayTiles`、`Multitap` |
| **地砖统一形态** | 统一使用 `tile_shape = "Long"`、`stick_to_floors` | `Short` 砖型、`trackStyle` |
| **视觉/镜头/背景** | 交由 `adrb-visual-design` 在同一 `.adrb` 工程中统一处理 | 本技能阶段不混写运镜、滤镜或复杂轨道动效 |

### 轨道工程硬限制（编译/烘焙红线）

- **曲目槽位**：`TRACK_CHART_BASE = 16`，总登记曲目数须小于 16 首（编号 1–15）。
- **坐标与时钟**：`PositionTrack` 坐标范围 `±2048` 砖距；全轨道数据贴图 `TEXTURE_2` 上限 `512×4096`，避免在极小区域堆叠大量重叠砖（`validate_chart` 自动校验）。
- **检查点上限**：非初始检查点总数不得超过 **7 个**；检查点不可指向轨道末尾或纯中旋尾段。
- **单砖单图标覆盖**：每块砖仅显示 1 个图标，优先级 `Checkpoint > Speed > Twirl > Pause`；严禁同砖堆叠吞掉 `Twirl`。

## 工程接入与构建命令

> **执行前提**：以下导出写入与构建步骤**仅在用户通过 ADRB Editor / MCP 预览效果明确审核通过后执行**。

1. **通过 MCP 导出本项目 Python 谱面（推荐首选）**：
   - 先调用 `save_project` 保存 `.adrb` 工程，再调用 `export_project`：
     - `format`: `"py"`
     - `output_path`: `"src/bp/adrb_scripts/lib/charts/<song_id>.py"`
     - `audio_segments`: `true`
     - `song_id`: `"<song_id>"`
   - 若需从外部 `.adofai` / `.txt` 命令行批量转换作为补充，可使用：
     ```powershell
     py -3 -B tools/convert_chart.py "assets/charts/<song_id>.adofai" --audio-segments
     ```
2. **登记曲目**：
   - 在 `src/bp/adrb_scripts/common/worlds.py` 的目标世界 `charts` 中加入 `("<显示曲名>", "adrb_scripts.lib.charts.<song_id>")`。
   - 准备原曲 `assets/songs/<song_id>.ogg` 与选曲封面 `src/rp/textures/particle/adrb/song_cover/<显示曲名>.png`。
3. **生成游戏资源**：
   ```powershell
   py -3 -B tools/build_charts.py                  # 全量构建：音轨 + 轨道数据图集 + 背景分发 + 字形 + 封面粒子
   py -3 -B tools/build_charts.py --tracks-only    # 仅改轨道/地砖时快速重建
   py -3 -B tools/build_resume_audio.py "assets/songs/<song_id>.ogg" "src/bp/adrb_scripts/lib/charts/<song_id>.py" "<song_id>"
   ```

## 参考手册与示例导航

- [示例谱面索引](examples/INDEX.md)：168 份标准示例谱面（17 份主关 + 151 份教学关）的主题检索表与全量清单，**设计轨道前必查**。
- [BPM、偏移与采音方法论](references/bpm-sync-and-mapping.md)：基于 `adrb-editor` MCP 分轨与起音检测的测速校轴、倒数语义、声部互补、人声节制、50% 降速精校闭环、段间差异化与常见节奏型角度实现。
- [键型词典、轨道多样性与读谱规范](references/patterns-and-readability.md)：角度与判定数学、多按豁免阈值、「同音异形」四维变换与 8 组经典演变、中旋 7 大用法与防重叠方案、轮指纠错、防雪花泛滥与本作专属读谱铁律。
- [谱面常见错误与审谱清单](references/chart-mistakes-and-review.md)：采音四大硬错与高频轨道反例清单，以及基于 `adrb-editor` MCP 的纯谱面四轮审谱协议。

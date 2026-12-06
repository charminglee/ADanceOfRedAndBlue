---
name: adrb-chart-design
description: >-
  《红与蓝之舞》（ADanceOfRedAndBlue）专业谱面设计与轨道采音指南。凡涉及为本项目设计、编写、审核、润色、排错或从原版冰与火之舞（ADOFAI）移植谱面的节奏与轨道部分，包括选曲拆解、BPM 与偏移（Offset）测定、乐理采音、参考内置示例谱面构型、轨道多样性演进、中旋（999）与旋转（Twirl）用法、判定与读谱空间排布、检查点规划、规避常见采音硬错，以及执行谱面转换与轨道资源构建时，均启用本技能。运镜编排、轨道视觉特效、滤镜美学与 GLSL 逐曲背景演出请配合使用 adrb-visual-design 技能。
---

# 红与蓝之舞谱面设计指南

本技能专注**采音、节奏架构、轨道几何构型与读谱手感**，严格对齐《红与蓝之舞》的判定引擎与轨道烘焙管线；所有运镜、轨道动态特效、配色滤镜与 GLSL 逐曲背景演出由配套技能 `adrb-visual-design` 负责。

## 强制要求：必须以内置示例谱面为参考，严禁随意设计轨道

本技能在 `examples/` 下内置了源自 `assets/adofai-research-20261123` 的全部 **168 份标准参考谱面**（`examples/main/` 17 份完整主关 + `examples/tutorials/` 151 份节奏与键型教学小关）。

**轨道设计硬性协议（违反即视为不合格）**：

1. **动笔前必查示例库**：在编写任何新曲轨道、重排旧谱或设计某段节奏键型前，**必须先打开 [示例谱面索引](examples/INDEX.md)**，按目标节奏型与难度梯度检索并**实际阅读至少 2–3 份对应示例 `.adofai` 文件**的 `angleData` 与事件落位。
2. **以参考库几何范式为母体**：所有常规段落（直道、直角弯、反拍、蛇形、斜步、三连音、六边形、中旋补拍、发卡弯、多押等）必须沿用、镜像或合理组合示例谱面中已验证的经典几何结构；严禁脱离示例库凭空编造违背直觉的拐弯路径、无规律碎角度或无理折返。
3. **坚持“角度具象化节奏”本质**：ADOFAI 的核心体验是看到角度就能瞬间读出拍值。不得为追求表面花哨而随意堆砌纯匀拍雪花、乱插异角中旋突刺或频繁无动机换向。
4. **“先会走，再学跑”**：先用示例库中最清晰工整的常规键型把节奏踩死、走顺，再在重复乐段通过标准四维变换（倍速、旋转展开、中旋重置、弧线包络）增加多样性；严禁在基础节奏未对齐前强行做炫技花活。

## 交付门禁：先交付 HTML 预览，审核通过后才实装

任何新谱面或大幅轨道重构在正式接入游戏前，**必须先交付交互式 HTML 预览给用户查看效果，待用户明确审核通过后才可实装**：

1. **未过审禁止实装**：在用户确认 HTML 预览通过前，**不得**写入 `src/bp/adrb_scripts/lib/charts/<song_id>.py`、**不得**修改 `src/bp/adrb_scripts/common/worlds.py`，也**不得**执行 `tools/convert_chart.py` / `tools/build_charts.py` 改动游戏包资源。
2. **预览文件位置与形式**：保存为工作区临时目录内的独立单文件 HTML（如 `.tmp/<song_id>_chart_preview.html`），双击或在浏览器中直接打开即可使用（本地音频可选载入对应 `.ogg` 同步试听）。
3. **HTML 预览必备审核要素**：
   - 完整轨道几何路径俯视图与自动播放（Autoplay）双球绕转模拟，实时显示旋转方向、当前支点与砖号；
   - 清晰标注所有节奏/机制事件图标（`SetSpeed`、`Twirl`、`999` 中旋、`Pause`、`Hold`、`Checkpoint`）与乐段名称；
   - 支持播放/暂停、进度条与检查点快速跳转、**50% / 70% / 100% 变速核拍**及打拍提示音；
   - 自动高亮潜在风险（轨道自重叠区域、同砖图标覆盖冲突、疑似多按豁免越界夹角），方便用户直观核对与提出修改意见。
4. **过审后再实装**：用户审核反馈后先在 HTML 预览上迭代修订，直到用户明确批准，再执行下文「工程接入与构建命令」正式实装。

## 专业谱师四条铁律

1. **先对，再好（准确度一票否决）**：BPM、全局偏移与每一拍的角度比例必须严格精准。你可以排版普通，但绝不能踩错拍或犯低级逻辑错（低 BPM 误用窄角双押、`45°+90°` 冒充三压/轮指、双押 `Twirl` 或 `SetSpeed` 放错格）。
2. **听感先于炫技**：每个落脚点都必须有明确音乐依据（人声、主旋律、鼓点或钢琴骨架），闭眼凭听觉能对齐，睁眼看几何能预判。
3. **可读性与实机手感先于理论对称**：保持轨道主走向稳定、预判前方 3–4 砖、零无意义自重叠；任何编辑器里好看但上机易起手癖或遮挡视线的图形必须推翻重做。
4. **纯轨道先独立成立，并为演出留位**：不靠运镜和特效遮丑，纯轨道本身就必须好打好玩；同时在采音阶段就固定整体推进趋势，并为后续 `adrb-visual-design` 的歌词/主题展示段预留简洁直线空间。

## 纯谱面设计七阶段管线

按顺序推进，前一步未锁死并验收前不进入下一步（杜绝后期改 BPM 牵一发而动全身）：

1. **选曲拆解与音频预处理**
   - 准备 44.1 kHz / 48 kHz 无损或高码率 `.ogg` 音源至 `assets/songs/<song_id>.ogg`（曲目 ID 满足 `[a-z][a-z0-9_]*`）；严禁用 MP3 测完偏移再转 OGG。
   - 盲听全曲 2–3 遍，写出乐段表（Intro / Verse / Build-up / Drop / Break / Outro），定好目标难度、每段主采声部与补拍声部、主走向趋势和检查点落位。
2. **锁定 BPM 与偏移（Offset）**
   - 用波形工具做长跨度（≥64–128 拍）双校验，将恒速段误差压至 $\le 3\text{ ms}$；真变速曲分段标 Tempo Map；明确 `countdown_ticks` 与 `separate_countdown_time`。
   - 详见 [BPM、偏移与采音方法论](references/bpm-sync-and-mapping.md)。
3. **查阅示例谱面并搭建纯轨道骨架**
   - 按 [示例谱面索引](examples/INDEX.md) 查出本曲涉及的全部节奏型范例（教学关 + 同风格主关），选定对应几何骨架。
   - 只写 `angle_data`、`SetSpeed`、`Twirl`、`Pause`、`Hold`、`Checkpoint`（及必要的防重叠 `PositionTrack` 错层），遵循 `180° = 1 拍`、$\Delta t = \frac{\theta}{3 \cdot \text{BPM}}$，采用“2–8 砖小步试听 + 50%–70% 降速精校 + 100% 原速验收”闭环推进。
   - 详见 [BPM、偏移与采音方法论](references/bpm-sync-and-mapping.md)。
4. **轨道多样性演化与中旋/旋转精修**
   - 重复乐段（如第二遍副歌/Drop 2）通过「同音异形」四维变换、主体不变+中旋补拍或重编新节奏（若编曲改变）消除复读疲劳；用中旋消除多余折返与纯凑角度 `Twirl`。
   - 详见 [键型词典、轨道多样性与读谱规范](references/patterns-and-readability.md)。
5. **空间排布、防重叠与本作专属规则校验**
   - 整理全曲主轴走向，确保前后乐段空间隔离、多圈回环错层提示；严格核对本作“旧砖盖新砖”渲染顺序、单砖单图标覆盖优先级（`Hold > Checkpoint > Speed > Twirl > Pause`）以及多按豁免阈值（2–3 押 $\le 30^\circ$，4 押 $\le 15^\circ$）。
   - 详见 [键型词典、轨道多样性与读谱规范](references/patterns-and-readability.md)。
6. **交付 HTML 交互预览并等待用户审核（实装门禁）**
   - 生成独立单文件预览 `.tmp/<song_id>_chart_preview.html`，展示完整轨道几何、双球自动播放、事件图标、检查点跳转与 50%/70%/100% 变速核拍，交付给用户直观验收；按反馈迭代直至用户明确通过。
7. **审核通过后转换实装与纯谱面四轮审谱**
   - 用户确认预览通过后，再执行转换、曲目登记与资源构建，完成听觉与慢放核拍、纯轨道示例对照手感测试、全检查点回归与编译边界核查。
   - 详见 [谱面常见错误与审谱清单](references/chart-mistakes-and-review.md)。
   - **交接**：纯轨道定稿实装后，交由 **`adrb-visual-design`** 技能编排双镜头运镜、轨道视觉动效与 GLSL 逐曲背景演出。

## 《红与蓝之舞》轨道与节奏引擎边界

完整字段以 `docs/谱面编写.md` 与 `docs/红与蓝之舞谱面参数.md` 为准：

| 类别 | 本项目原生支持 | 转换器剔除 / 不支持 |
| --- | --- | --- |
| **轨道与节奏** | `angleData`（含 `999` 中旋）、`SetSpeed`（`bpm` / `multiplier` / `angleOffset`）、`Twirl`、`Pause`、`Hold`、`Checkpoint`、`PositionTrack`（用于错层与预摆） | `pathData` 旧字符谱（须先迁移为 `angleData`）、`pitch != 100`、`FreeRoam`、`MultiPlanet`（三球）、`ScaleRadius`、`AutoPlayTiles`、`Multitap` |
| **地砖统一形态** | 统一使用 `tileShape = "Long"`、`stickToFloors` | `Short` 砖型、`trackStyle` |
| **视觉/镜头/背景** | 交由 `adrb-visual-design` 统一处理 | 本技能阶段不混写滤镜、装饰或复杂特效 |

### 轨道工程硬限制（编译/烘焙红线）

- **曲目槽位**：`TRACK_CHART_BASE = 16`，总登记曲目数须小于 16 首（编号 1–15）。
- **坐标与时钟**：`PositionTrack` 坐标范围 `±2048` 砖距；全轨道数据贴图 `TEXTURE_2` 上限 `512×4096`，避免在极小区域堆叠大量重叠砖。
- **检查点上限**：若后续配合 `on_checkpoint_tag` 的 `MoveTrack` 恢复分支，非初始检查点总数不得超过 **7 个**；检查点不可指向轨道末尾或纯中旋尾段。
- **单砖单图标覆盖**：每块砖仅显示 1 个图标，优先级 `Hold > Checkpoint > Speed > Twirl > Pause`；严禁同砖堆叠吞掉 `Twirl`。

## 工程接入与构建命令

> **执行前提**：以下写入与构建步骤**仅在 HTML 预览已交付并获得用户明确审核通过后执行**。

1. **从 `.adofai` / `.txt` 转换为本项目 Python 谱面**：
   ```powershell
   py -3 -B tools/convert_chart.py "assets/charts/<song_id>.adofai" --audio-segments
   ```
   输出写入 `src/bp/adrb_scripts/lib/charts/<song_id>.py`，并自动执行 `Chart`、`CameraTrack`、`TrackLayout` 校验。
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
- [BPM、偏移与采音方法论](references/bpm-sync-and-mapping.md)：测速校轴、倒数语义、声部互补、人声节制、50% 降速精校闭环、段间差异化与常见节奏型角度实现。
- [键型词典、轨道多样性与读谱规范](references/patterns-and-readability.md)：角度与判定数学、多按豁免阈值、「同音异形」四维变换与 8 组经典演变、中旋 7 大用法与防重叠方案、轮指纠错、防雪花泛滥与本作专属读谱铁律。
- [谱面常见错误与审谱清单](references/chart-mistakes-and-review.md)：采音四大硬错与高频轨道反例清单，以及上线前纯谱面四轮审谱协议。

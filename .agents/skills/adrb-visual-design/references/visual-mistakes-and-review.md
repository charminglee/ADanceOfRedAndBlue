# 视觉常见错误与专业验收清单

视觉演出哪怕再华丽，只要让玩家晕眩、刺眼、丢失读谱方向，或在检查点续玩时错位卡帧，就是负分设计。下面总结运镜、轨道特效、滤镜与 GLSL 背景阶段最高发的 **20 个典型错误**，并附上上线前 **视觉四轮验收协议**。

---

## 一、视觉演出常见 20 个经典错误

### A. 双镜头运镜与事件复用类

1. **【本作专属】把 2D 大幅旋屏或高强度震屏直接灌进 MC 第一人称玩家相机**
   - *现象*：照原版 2D 习惯写了 `90°` 旋转 + `strength: 100` 震屏，在 MC 里盯着街机屏玩 10 秒就严重 3D 眩晕。
   - *原因*：本作默认 `cameraRotationTarget`、`cameraShakeTarget`、`cameraPulseTarget` 均为 `"Player"`，`strength=100` 对应 10° 甩头。
   - *修法*：超 `±12°` 旋转与持续/高幅震动路由至 `"Arcade"`；玩家端严守微倾 `±2°–8°`、点震 `1.5°–4°` 与 FOV `-12°~+10°`。

2. **全篇 `Linear` 线性运镜、高频狂抖，或定镜僵硬死板**
   - *现象*：镜头机械生硬，要么狂摇晃吐，要么锁 `Tile` 后完全死板不动。
   - *修法*：主用 `InOutSine` / `OutCubic` / `OutExpo` 与对称 `OutCirc+InCirc` 呼吸公式（复制回弹段别忘反转曲线）；长定镜可叠加 `strength: 5, intensity: 10`（`"Arcade"`）微晃赋予生命力。

3. **缩放方向搞反或极端缩放/忘切回 `Player` 把双球甩出屏幕**
   - *现象*：想拉远却把 `zoom` 调小成 `50`，或切 `Tile` 定机位后覆盖不住后续轨道把双球甩出视野。
   - *修法*：牢记 **`zoom` 越大越远、越小越近**；定机位须核对整段包围盒落在中央 80% 安全区，离开定机位及时切回 `Player`。

4. **切换 `relative_to` 留空轴或长补间半途覆盖同轴导致画面突跳**
   - *现象*：只想微调 X 偏移，画面突然猛扯回 Y=0 或旧补间瞬移跳终点。
   - *修法*：微调单轴不重复写不同的 `relative_to`；切换参照系显式填全 `(x, y)`；避免在旧补间未完前覆盖同一轴。

5. **按固定砖数机械批铺周期运镜，或间隔短于单轮动画总时长**
   - *现象*：遇到折角、短拍或变速时，按砖数等距复制的呼吸镜头节奏全乱、互相打断瞬跳。
   - *修法*：周期运镜一律先用 `query_tiles` 核算音乐节拍时间，按真实拍距批量生成事件并确保拍距 $\ge$ 子动画总拍数。

6. **批量写入视觉事件不打 `event_tag`，或误删同砖其他通道**
   - *现象*：改一个脉冲幅度或清理一段特效时无法精准定位，手工批量删除把同砖镜头/变速一并清空。
   - *修法*：每组批量特效通过 `add_actions` 赋予清晰 `event_tag`，维护时始终先 `query_actions`，局部改用 `update_actions`，整组删用 `remove_actions(event_tag=...)`，误操作立即 `undo_redo`。

7. **强行写入已被过滤的触发器事件或装饰碰撞标签**
   - *现象*：尝试写入 `RepeatEvents`、`SetConditionalEvents`、`SetInputEvent` 或依赖 `hitbox="Event"` 触发的镜头，被 MCP 校验拒绝或导入转换时整组剔除。
   - *修法*：动笔前查 `adrb://schema/events` 确认 16 种合法事件；周期动效改按节拍批量生成，检查点复位显式放回正 `MoveCamera`。

---

### B. 轨道动效与读谱干扰类

8. **滥用僵硬内置轨道动画（满屏聚合/分散），或入场太晚变成背板谱**
   - *现象*：碎砖漫天乱飞遮挡视线，或砖块直到球快撞上去才淡入/飞到位。
   - *修法*：改用 `MoveTrack` 三段式自定义曲线入场，且**提前量必须大于动画时长**（落砖前至少 2–4 拍完全静止）；`AnimateTrack.beats_ahead` 常规 ≥2.5 拍、高速 ≥4–6 拍。

9. **轨道折返/绕圈重叠却不设快速退场（旧砖盖新砖）**
   - *现象*：后方新砖穿过旧轨时被暗色旧砖稳稳压盖在下方，图标全消失。
   - *修法*：重叠段主动把 `beats_behind` 压至 `0.5–1.5` 拍，或配 `MoveTrack(opacity=0)`、`CollectTrack`、`LightBridge(turn_off=True)`。

10. **`PositionTrack` 误关 `stick_to_floors` 导致“球轨分离”，或漏开 `just_this_tile` / 忘关 `editor_only`**
    - *现象*：做了断层偏移，结果球留在虚空空转、轨道在远处自己亮；或改单砖把后半首谱拖偏；或排障偏移忘了关闭 `editor_only` 导致实机没生效。
    - *修法*：真实断层保持 `stick_to_floors: True`、`editor_only: False`；单砖调位/改色必开 `just_this_tile: True`。

11. **`ColorTrack` 选色过暗融底或过白压图标**
    - *现象*：选深灰/深蓝砖面（`tint * 0.54` 后更暗）直接消失在背景里；或纯白砖面让浅色图标难辨。
    - *修法*：砖色明度保持在 55%–85%，与背景保持 ≥4.5:1 明度对比。

---

### C. 滤镜美学、装饰原理与光污染类

12. **高饱和/高亮背景或“假轨道背景图案”吞没双球与主轨**
    - *现象*：背景大红大蓝高饱和，或者在背景里画了和真砖一样亮、一样粗的方块线条，玩家分不清哪里是真路。
    - *修法*：常态背景明度压在 `0.04–0.28`，避开高饱和纯红纯蓝；呼应轨道/双球的背景母题必须低对比、低明度或虚化线框处理。

13. **高频强闪光污染，或叠加反馈过曝爆白**
    - *现象*：每 16 分音符全屏明暗闪屏（光敏癫痫风险）；或类似原版“镜厅 + Bloom + 30% 低透明黑膜”导致画面正反馈爆成刺眼纯白。
    - *修法*：严禁 3–60 Hz 满屏闪烁；重拍脉动仅作背景低幅短衰（0.15–0.35 s）；GLSL 输出必须做亮度软限幅 / Clamp，暗底配克制辉光。

14. **误踩原版滤镜隐藏零点与禁用值（移谱/预研高发坑）**
    - *现象*：把原版色差/鱼眼渐变终点设为 `0%` 引发极端畸变色散；把 `Pixelate` 渐隐到 `0%` 或 `ScreenTile` 填 `0` 导致画面瞬间灰屏消失；在游玩段乱用 `ScreenScroll` / 负值倒置 / `0 fps` 冻帧盲打。
    - *修法*：牢记色差与鱼眼中性值为 `50%`、像素下限 `1%`、平铺绝不填 `0`；转译至本作 GLSL 时用连续安全的数学映射替代所有破坏读谱的空间撕裂与冻帧效果。

15. **把本项目不支持的原版装饰或非原生滤镜当成核心演出或玩法提示**
    - *现象*：在原版 `.adofai` 里摆了大量图片装饰、`HallOfMirrors`、`ScreenTile` 或未支持滤镜，导入后全部被剔除导致画面空洞。
    - *修法*：开局先查 `adrb://schema/events` 与 `adrb://schema/enums`；节拍闪光/21 种原生滤镜/Bloom 走原生事件，所有背景图景、视差、遮罩与非原生滤镜意象统一在 `adrb_bg_<song_id>.h` 实现。

16. **GLSL 背景未做宽高比归一化或随意混用 `uv` 与 `world` 参照系**
    - *现象*：背景里的圆形和正六边形在 3×2 街机屏上全被压扁成椭圆；或本该稳定的天幕/宽屏遮幅随镜头歪斜倒转让人眩晕。
    - *修法*：屏幕空间几何一律乘 `vec2(1.5, -1.0)` 归一化；稳定构图走 `uv`，世界穿行景物走 `world` 与 `focus * p` 视差。

---

### D. 工程规范、无状态与性能红线类

17. **背景着色器错误使用全局 `TIME` 或依赖历史状态，破坏无状态一致性**
    - *现象*：从检查点续玩时背景与音乐对不上；准备页与失败定格画面乱跳或仍在空转。
    - *修法*：严禁使用全局 `TIME`！全部背景动画、粒子、闪烁和段间过渡一律由 `songTime` 确定性纯函数求值。

18. **谱面 `settings.background` 时长估算不准或漏跑构建脚本**
    - *现象*：中后段背景重拍脉冲越跑越偏；或新增着色器进游戏不显示。
    - *修法*：时长严格按 `原曲总采样数 / 采样率` 登记，改完必跑 `py -3 -B tools/build_charts.py --tracks-only` 重新生成 `adrb_backgrounds.h`。

19. **大范围暴力 `MoveTrack` 撑爆图集空间格或检查点超 7 个**
    - *现象*：构建报错 `超过 512×4096` 或 `validate_chart` 报 `TRACK_CELL_TILES` 过高，进游戏片元着色器严重掉帧。
    - *修法*：控制单次 `MoveTrack` 位移/缩放包络面积，每次大改后跑 `validate_chart` 检查图集与 `TRACK_CELL_TILES`；严守非初始检查点 ≤7 个；背景着色器用包围盒早退与 O(1) 散点控帧。

20. **绕过统一渲染协议私自拼接 uniform 或重画小球**
    - *现象*：页面/转场自行提交额外 uniform 或自画拖尾小球，破坏 `EXTRA_ACTOR_UNIFORM1..4` 编码协议。
    - *修法*：严格遵守 `AGENTS.md`，视觉背景仅走 `adrb_bg_<song_id>.h`，不私自改动 uniform 协议与小球绘制入口。

---

## 二、视觉交付门禁与四轮专业验收协议（全程 `adrb-editor` MCP）

> **强制交付门禁**：在导出写入游戏谱面、生成 `adrb_bg_<song_id>.h` / 写入 `settings.background` 以及执行构建前，**必须先在 ADRB Editor 中通过 `adrb-editor` MCP 完成实时 OpenGL 渲染检查（`validate_chart` + `inspect_frame_state` + `render_preview_frames` + `control_editor_view`），让用户直接查看效果并明确审核通过后方可导出实装**。

视觉、运镜与背景演出实装上线前，必须完整通过以下四轮验收：

1. **第 1 轮：MCP 离屏截帧与实时画面对比度、读谱安全、光敏终检**
   - 调用 `render_preview_frames`（支持 `grid: true` 多宫格）渲染各乐段、高潮重拍、滤镜/Bloom 峰值与切景关键帧，并用 `control_editor_view(viewport="chart", preview_camera=true, playing=true)` 完整播放检视；
   - 验证：任意时刻前方 3–4 砖轮廓、红蓝双球与所有砖面图标清晰锐利；入场动画均在落砖前 ≥2 拍完成静止；无旧砖盖新砖；无高饱和纯红/纯蓝吞球；无假轨道误导；无 3–60 Hz 强闪或过曝爆白。
2. **第 2 轮：双镜头与 MC 第一人称 3D 防晕疲劳度核查**
   - 先用 `validate_chart` 与 `inspect_frame_state` 核对所有 `MoveCamera` / `ShakeScreen` 的 `player_roll`、`player_fov_offset`、`player_strength` 及切镜参照系，确认无坐标突跳、无半途截断补间、无超限眩晕参数；
   - 过审实装后在 MC 第一人称实机连打 2 遍，复核高潮旋转、重拍震屏、FOV 推拉与 80% 中心安全区。
3. **第 3 轮：五态无状态一致性与全检查点回归**
   - 用 `inspect_frame_state` + `render_preview_frames` 抽检 **开局起播时刻**、**游玩重拍时刻**、**每个检查点续玩时刻** 与 **曲终尾奏时刻**，确认 GLSL 背景严格随 `songTime` 确定性求值、每个检查点镜头回正无跑偏；
   - 实装后在游戏内完整核查准备页、游玩推进、检查点续玩、中途失败定格与通关尾奏五态一致。
4. **第 4 轮：用户过审后的 MCP 导出与构建性能红线终检**
   - 确认用户已在 ADRB Editor 实时查看效果并明确放行，先调用 `save_project` 保存最终 `.adrb` 工程；
   - 调用 `export_project(format="py", output_path="src/bp/adrb_scripts/lib/charts/<song_id>.py", audio_segments=True, song_id="<song_id>")` 与 `export_project(format="shader_h", output_path="src/rp/shaders/glsl/adrb_bg_<song_id>.h")`，并在谱面 `CHART['settings']['background']` 登记精确采样时长；
   - 运行 `py -3 -B tools/build_charts.py` 全量构建零报错，结合 `validate_chart` 确认 `TEXTURE_2` 未超限、`adrb_backgrounds.h` 已更新且实机帧率稳定。

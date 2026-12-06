# 视觉演出与运镜参考谱面索引

本目录从 `assets/adofai-research-20261123` 完整主关中精选了 **8 份最具视觉编排代表性的参考谱面**（已剔除本项目不支持的外部图片 `decorations` 与 `MoveDecorations` 坐标噪音，保留完整轨道、`settings` 以及全部镜头、轨道动效、重复/条件事件与原版滤镜/闪光/Bloom 节拍演出数据）。

> **使用原则**：参考原版主关的运镜节奏、轨道动效区间（`MoveTrack` / `PositionTrack` / `ColorTrack` / `AnimateTrack`）和 `RepeatEvents` 组织方式；在接入《红与蓝之舞》时，严格对照本项目能力边界——镜头与轨道事件直接转译（注意 MC 第一人称 3D 防晕路由），原版 `Flash` / `Bloom` / `SetFilter` / `CustomBackground` 则转译为 `src/rp/shaders/glsl/adrb_bg_<song_id>.h` 无状态背景着色器演出。

## 一、8 份主关视效参考谱面总表（`main/`）

| 文件 | 曲目 | 砖数 | BPM | Cam | MoveTrack | Color | Anim | Pos | Shake | Repeat | Flash/Bloom/Filter | 参考重点 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `main/AR-X_Libertas.adofai` | AR-X Libertas | 653 | 160 | 373 | 170 | 96 | 46 | 46 | 35 | 90 | 6/0/76 | 高阶全能综合：MoveCamera(373) + MoveTrack(170) + RepeatEvents(90) + SetConditionalEvents(16) + ShakeScreen(35) + AnimateTrack(46) + PositionTrack(46) |
| `main/EMOMOMO.adofai` | EMOMOMO | 679 | 145 | 58 | 50 | 13 | 41 | 0 | 1 | 0 | 0/0/0 | 轻量高效 MoveCamera(58) + MoveTrack(50) + AnimateTrack(41) 轨道入退场范例 |
| `main/CE-X_Dramatic_Entrance.adofai` | CE-X Dramatic Entrance! | 476 | 160 | 348 | 256 | 146 | 0 | 5 | 15 | 76 | 55/15/15 | 高阶戏剧张力：MoveCamera(348) + MoveTrack(256) + Flash(55) + Bloom(15) + SetFilter(15) + RepeatEvents |
| `main/5-X_The_Midnight_Train.adofai` | 5-X The Midnight Train | 165 | 170 | 30 | 7 | 28 | 0 | 0 | 0 | 5 | 0/2/2 | 克制镜头 MoveCamera + ColorTrack + 轻度 Bloom/SetFilter（对应本项目 test_chart5） |
| `main/3-X_THE_WIND-UP.adofai` | 3-X THE WIND-UP | 160 | 170 | 1 | 64 | 6 | 0 | 18 | 24 | 15 | 0/0/8 | 经典 PositionTrack 预摆 + MoveTrack 位移旋转 + ShakeScreen + 滤镜（对应本项目 test_chart3） |
| `main/4-X_cursed.adofai` | 4-X? [[4J-X.title]] | 342 | 85 | 4 | 83 | 24 | 19 | 1 | 0 | 0 | 9/0/0 | MoveTrack(83) + ColorTrack/RecolorTrack(24) + AnimateTrack(19) + Flash(9) 段落变色与动效 |
| `main/1-X_cursed.adofai` | 1-X? [[1J-X.title]] | 161 | 150 | 69 | 48 | 0 | 2 | 16 | 0 | 9 | 0/0/18 | 中量 MoveCamera(69) + MoveTrack(48) + PositionTrack(16) + 节奏滤镜范例 |
| `main/B-X_cursed.adofai` | B-X? [[BJ-X.title]] | 485 | 150 | 134 | 80 | 6 | 9 | 6 | 0 | 0 | 9/0/9 | 高频 MoveCamera(134) + MoveTrack(80) + 变速(47) 协同运镜范例 |

## 二、本项目仓库内实装视觉范例对照

- **场景转换与轨道特效实装**：`assets/charts/test_chart3.txt`（3-X THE WIND-UP，`PositionTrack` + `MoveTrack` + `ShakeScreen`）、`assets/charts/test_chart5.txt`（5-X The Midnight Train）、`assets/charts/test_chart11.txt`（Heracles）、`assets/charts/test_chart12.txt`（Artificial Chariot）。
- **逐曲 GLSL 背景着色器范例**：
  - `src/rp/shaders/glsl/adrb_bg_artificial_chariot.h`：工业暗红主题，演示贴图图集复用、确定性烟雾粒子、多层世界视差与 `songTime` 段落时间轴。
  - `src/rp/shaders/glsl/adrb_bg_flight_of_the_bumblebee.h`：纯过程化鎏金蜂巢 × 暗夜弦浪，演示分段 Tempo Map、SDF 六边形、O(1) 散点花粉层、强击扩张波环与低明度读谱保护。

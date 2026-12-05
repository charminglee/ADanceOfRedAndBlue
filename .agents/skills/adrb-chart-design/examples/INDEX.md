# 示例谱面索引与强制参考检索表

本目录收录了源自 `assets/adofai-research-20261123` 的全部 **168 份官方标准参考谱面**（**17 份完整主关** + **151 份节奏与键型教学小关**）。
为便于直接读取 `angleData` 与节奏骨架，所有文件均已统一为标准 `angleData` 格式（9 份旧版 `pathData` 已按原版 `FloorHelper.MigratePathData` 无损转换），并剔除与轨道结构无关的图片装饰坐标，100% 完整保留轨道角度序列、核心歌曲设置与节奏/转向/变速/布局事件。

> **强制参考要求**：设计任何新谱面、乐段键型或节奏过渡前，**必须先按下方主题表定位并阅读至少 2–3 份对应节奏型或难度的示例谱面**，沿用并组合经过验证的经典几何键型与角度比例，严禁脱离参考库凭空胡乱拼凑轨道。

## 一、按节奏与键型主题快速检索（设计前必查）

| 目标节奏 / 键型需求 | 必看教学小关（`tutorials/`） | 必看完整主关（`main/`） | 核心观察点 |
| --- | --- | --- | --- |
| **基础直线与 90° 常规弯道** | `1-1_Playing_it_Straight`、`1-2_S-Bend`、`1-3_Z-Bend`、`1-4_More_Bends`、`1-5_Turn_Up`、`1-6_Get_Ready` | `1-X_cursed` | 正拍直线与单折/S 弯/Z 弯的空间延展与起承转合 |
| **反拍（Offbeat）与 1.5+0.5 切分** | `2-1_North_and_South_are_Always_Off_Beat`、`2-2_Big_Step`、`2-3_Upbeat`、`XF-1`~`XF-3` | `2-X_cursed`、`3-X_THE_WIND-UP` | `270°` 外角与 `90°` 内角交替切分，如何让玩家凭视觉直观辨识反拍 |
| **蛇形（Serpentine）与三点转弯** | `3-1_Three_Point_Turns`、`3-2_More_Three_Point_Turns`、`3-3_Serpentine`、`3-4_SSSSSS`、`3-5_More_SSSSSS` | `3-X_THE_WIND-UP`、`3-X_cursed` | 连续往复折返、轴线对齐与不叠砖的蛇形走位 |
| **十六分音符、斜步与三连音** | `4-1_Sixteenths`、`4-2_Firestone`、`4-3_Spaghetti`、`4-4_Congratulations_You_ve_Got_Triplets`、`4-5_Triplets_and_a_Breakbeat` | `4-X_cursed`、`EMOMOMO` | `45°` 十六分、`60°` 三连音、`135°+45°` 附点与 Twirl 配合 |
| **斜角步（Skewed）与 120°/60° 摇摆** | `5-1_Skewed_Step`、`5-2_Bigger_Skewed_Step`、`5-3_Cliffhanger`、`5-4_Skewed_Loops`、`XS-6_Hexagonal_Staircase` | `5-X_The_Midnight_Train`、`XS-X_Party_of_spirits` | `120°/60°/240°/300°` 摇摆与六边形阶梯的空间排布 |
| **反向折弯与高频交互** | `6-1_Good_Luck`、`6-2_Inverse_Kinks`、`6-3_You_Brave_Soul`、`6-4`、`7-1`~`7-5`、`8-1`~`8-8` | `6-X_cursed`、`B-X_cursed` | 经典反向折转、高密度交替与变速梯度衔接 |
| **中旋（Midspin `999`）专项范式** | `XM-1_Hello_Again_Midspin_Tiles`、`XM-2_Spiky_Tresillos`、`XM-3_Flamingos`、`XM-4_Turnarounds_and_Midspins` | `XM-X_Miko_skip`、`CE-TX_Dramatic_Entrance`、`3-X_cursed` | 中旋补拍、Tresillo 3-3-2、发卡弯+中旋不掉头与控向 |
| **旋转（Twirl）展开与连续急转** | `10-1`~`10-8`、`11-1`~`11-6`、`XI-1_Winding_Path`~`XI-7_Rapidfire_Bends`、`CE-1_Listing_to_Starboard`~`CE-5_Lift_off` | `XI-X_It_Go`、`CE-X_Dramatic_Entrance`、`AR-X_Libertas` | 高密 `Twirl` 节奏统一、消除自重叠与高速直道/急转切换 |
| **复杂切分、方形回环与退场防重叠** | `XS-1_Trapezoidal_Loops`~`XS-8_Diving_Sea_Serpent`、`AR-1_Sailboats`~`AR-4_ZZZ`、`CI-1_Wotagei_Rehearsal`~`CI-3_Muramasa_Shuffle` | `XS-X_Party_of_spirits`、`AR-X_Libertas`、`CI-X_REINCARNATION` | 方形/梯形闭环、`AnimateTrack` 退场防压砖、多段式曲式演化 |
| **五边形、蛇形变体与特殊多边形** | `XT-1_Diamonds`~`XT-8_The_Drunken_Python`、`XN-1_Waves_of_the_Astral_Shore`~`XN-3_The_Fuzzy_Snake`、`XR-1_Rose_and_Thorn`~`XR-3_Blooming_Rose` | `CE-TX_Dramatic_Entrance` | 菱形、蜂巢、五边形、`22.5°`/`30°` 高阶技巧键型 |
| **重复循环、网格与多击节奏** | `RJ-1_Trickle_Down`~`RJ-7_Fish_Hooks`、`ML-1`~`ML-7`、`MN-1`~`MN-4`、`MO-1`~`MO-3` | `EMOMOMO` | 模块化循环单元复用与渐进变奏结构 |

## 二、完整主关参考谱面总表（17 份，`main/`）

| 文件 | 曲目 | 砖数 | BPM | 中旋 | Twirl | 变速 | 主要转角分布（Top 4） |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| `main/1-X_cursed.adofai` | 1-X? [[1J-X.title]] | 161 | 150 | 0 | 2 | 2 | 180°×131, 360°×13, 90°×7, 45°×6 |
| `main/2-X_cursed.adofai` | 2-X? [[2J-X.title]] | 354 | 160 | 0 | 0 | 6 | 180°×318, 90°×20, 270°×15 |
| `main/3-X_THE_WIND-UP.adofai` | 3-X THE WIND-UP | 160 | 170 | 0 | 0 | 0 | 180°×67, 270°×47, 90°×45 |
| `main/3-X_cursed.adofai` | 3-X? [[3J-X.title]] | 748 | 180 | 14 | 14 | 17 | 180°×317, 270°×205, 90°×197 |
| `main/4-X_cursed.adofai` | 4-X? [[4J-X.title]] | 342 | 85 | 0 | 11 | 13 | 90°×112, 135°×98, 180°×93, 225°×14 |
| `main/5-X_The_Midnight_Train.adofai` | 5-X The Midnight Train | 165 | 170 | 0 | 0 | 0 | 180°×103, 120°×25, 240°×22, 60°×8 |
| `main/5-X_cursed.adofai` | 5-X? [[5J-X.title]] | 165 | 170 | 0 | 0 | 0 | 180°×103, 300°×25, 60°×22, 240°×8 |
| `main/6-X_cursed.adofai` | 6-X? [[6J-X.title]] | 359 | 175 | 0 | 0 | 149 | 180°×168, 90°×108, 270°×82 |
| `main/B-X_cursed.adofai` | B-X? [[BJ-X.title]] | 485 | 150 | 2 | 4 | 47 | 180°×250, 90°×167, 270°×59, 360°×4 |
| `main/AR-X_Libertas.adofai` | AR-X Libertas | 653 | 160 | 1 | 30 | 10 | 90°×267, 180°×205, 270°×49, 135°×38 |
| `main/CE-TX_Dramatic_Entrance.adofai` | CE-TX Dramatic Entrance! | 1132 | 160 | 10 | 254 | 13 | 180°×255, 22.5°×243, 90°×184, 157.5°×120 |
| `main/CE-X_Dramatic_Entrance.adofai` | CE-X Dramatic Entrance! | 476 | 160 | 0 | 73 | 0 | 90°×223, 45°×102, 180°×75, 135°×54 |
| `main/CI-X_REINCARNATION.adofai` | CI-X REINCARNA†ION!! Idol Graduation | 609 | 90 | 4 | 68 | 7 | 90°×319, 180°×156, 45°×58, 135°×46 |
| `main/EMOMOMO.adofai` | EMOMOMO | 679 | 145 | 0 | 29 | 5 | 180°×338, 90°×179, 60°×69, 270°×60 |
| `main/XI-X_It_Go.adofai` | XI-X It Go | 1324 | 320.474 | 0 | 154 | 9 | 180°×597, 90°×498, 270°×112, 360°×72 |
| `main/XM-X_Miko_skip.adofai` | Miko skip - Kiraramagic | 340 | 126 | 17 | 46 | 0 | 90°×154, 180°×55, 135°×55, 270°×25 |
| `main/XS-X_Party_of_spirits.adofai` | XS-X Party of spirits | 557 | 130 | 0 | 22 | 16 | 180°×291, 90°×75, 120°×70, 60°×42 |

## 三、节奏与键型教学小关总表（151 份，`tutorials/`）

| 世界 | 文件 | 主题 / 标题 | 砖数 | BPM | 中旋 | 主要转角分布（Top 4） | 关键事件 |
| --- | --- | --- | ---: | ---: | ---: | --- | --- |
| 1 | `tutorials/1-1_Playing_it_Straight.adofai` | 1-1 Playing it Straight | 9 | 140 | 0 | 180°×8 | 纯角度 |
| 1 | `tutorials/1-2_S-Bend.adofai` | 1-2 S-Bend | 17 | 140 | 0 | 180°×14, 270°×1, 90°×1 | 纯角度 |
| 1 | `tutorials/1-3_Z-Bend.adofai` | 1-3 Z-Bend | 17 | 140 | 0 | 180°×14, 90°×1, 270°×1 | 纯角度 |
| 1 | `tutorials/1-4_More_Bends.adofai` | 1-4 More Bends | 17 | 140 | 0 | 180°×12, 90°×2, 270°×2 | 纯角度 |
| 1 | `tutorials/1-5_Turn_Up.adofai` | 1-5 Turn Up | 17 | 140 | 0 | 180°×8, 90°×4, 270°×4 | 纯角度 |
| 1 | `tutorials/1-6_Get_Ready.adofai` | 1-6 Get Ready | 15 | 142 | 0 | 180°×10, 270°×2, 90°×2 | SetSpeed×1 |
| 2 | `tutorials/2-1_North_and_South_are_Always_Off_Beat.adofai` | 2-1 North and South are Always Off Beat | 13 | 120 | 0 | 180°×10, 270°×1, 90°×1 | 纯角度 |
| 2 | `tutorials/2-2_Big_Step.adofai` | 2-2 Big Step | 13 | 120 | 0 | 180°×10, 90°×1, 270°×1 | 纯角度 |
| 2 | `tutorials/2-3_Upbeat.adofai` | 2-3 Upbeat | 14 | 120 | 0 | 180°×11, 90°×2 | 纯角度 |
| 3 | `tutorials/3-1_Three_Point_Turns.adofai` | 3-1 Three Point Turns | 17 | 140 | 0 | 180°×12, 270°×2, 90°×2 | 纯角度 |
| 3 | `tutorials/3-2_More_Three_Point_Turns.adofai` | 3-2 More Three Point Turns | 17 | 140 | 0 | 180°×12, 90°×2, 270°×2 | 纯角度 |
| 3 | `tutorials/3-3_Serpentine.adofai` | 3-3 Serpentine | 37 | 150 | 0 | 180°×20, 270°×8, 90°×8 | 纯角度 |
| 3 | `tutorials/3-4_SSSSSS.adofai` | 3-4 SSSSSS | 25 | 150 | 0 | 180°×8, 270°×8, 90°×8 | 纯角度 |
| 3 | `tutorials/3-5_More_SSSSSS.adofai` | 3-5 More SSSSSS | 33 | 160 | 0 | 90°×13, 270°×13, 180°×6 | 纯角度 |
| 3 | `tutorials/3-6_These_Tutorials_Are_Inadequate_for_What_s_Coming_Forgive_Me.adofai` | 3-6 These Tutorials Are Inadequate for What's Coming, Forgive Me | 24 | 160 | 0 | 270°×9, 180°×7, 90°×7 | 纯角度 |
| 4 | `tutorials/4-1_Sixteenths.adofai` | 4-1 Sixteenths | 9 | 85 | 0 | 180°×4, 135°×2, 225°×2 | 纯角度 |
| 4 | `tutorials/4-2_Firestone.adofai` | 4-2 Firestone | 9 | 85 | 0 | 135°×4, 270°×2, 180°×2 | 纯角度 |
| 4 | `tutorials/4-3_Spaghetti.adofai` | 4-3 Spaghetti | 17 | 85 | 0 | 135°×6, 90°×5, 180°×5 | Twirl×2 |
| 4 | `tutorials/4-4_Congratulations_You_ve_Got_Triplets.adofai` | 4-4 Congratulations, You've Got Triplets! | 13 | 85 | 0 | 180°×6, 60°×6 | 纯角度 |
| 4 | `tutorials/4-5_Triplets_and_a_Breakbeat.adofai` | 4-5 Triplets and a Breakbeat | 13 | 85 | 0 | 180°×4, 60°×4, 150°×2, 90°×2 | 纯角度 |
| 5 | `tutorials/5-1_Skewed_Step.adofai` | 5-1 Skewed Step | 9 | 120 | 0 | 180°×6, 120°×1, 240°×1 | 纯角度 |
| 5 | `tutorials/5-2_Bigger_Skewed_Step.adofai` | 5-2 Bigger Skewed Step | 10 | 120 | 0 | 180°×7, 120°×1, 240°×1 | 纯角度 |
| 5 | `tutorials/5-3_Cliffhanger.adofai` | 5-3 Cliffhanger | 10 | 140 | 0 | 180°×7, 300°×1, 60°×1 | 纯角度 |
| 5 | `tutorials/5-4_Skewed_Loops.adofai` | 5-4 Skewed Loops | 25 | 140 | 0 | 180°×12, 120°×6, 60°×6 | 纯角度 |
| 6 | `tutorials/6-1_Good_Luck.adofai` | 6-1 Good Luck | 17 | 140 | 0 | 180°×8, 90°×8 | 纯角度 |
| 6 | `tutorials/6-2_Inverse_Kinks.adofai` | 6-2 Inverse Kinks | 17 | 140 | 0 | 180°×8, 90°×5, 270°×3 | 纯角度 |
| 6 | `tutorials/6-3_You_Brave_Soul.adofai` | 6-3 You Brave Soul | 22 | 140 | 0 | 180°×9, 90°×6, 270°×6 | 纯角度 |
| 6 | `tutorials/6-4.adofai` | 6-3 You Brave Soul | 35 | 165 | 0 | 270°×16, 90°×16, 180°×2 | 纯角度 |
| 7 | `tutorials/7-1.adofai` | 7-1 | 19 | 140 | 0 | 270°×12, 180°×6 | Twirl×5 |
| 7 | `tutorials/7-2.adofai` | 7-2 | 26 | 140 | 0 | 270°×16, 90°×6, 180°×3 | Twirl×4 |
| 7 | `tutorials/7-3.adofai` | 7-3 | 31 | 150 | 0 | 180°×14, 90°×8, 270°×8 | 纯角度 |
| 7 | `tutorials/7-4.adofai` | 7-4 | 34 | 160 | 0 | 90°×19, 180°×14 | 纯角度 |
| 7 | `tutorials/7-5.adofai` | 7-5 | 26 | 160 | 0 | 90°×15, 180°×10 | 纯角度 |
| 8 | `tutorials/8-1.adofai` | 8-1 | 17 | 130 | 0 | 180°×12, 120°×2, 240°×2 | 纯角度 |
| 8 | `tutorials/8-2.adofai` | 8-2 | 31 | 130 | 0 | 180°×18, 120°×6, 60°×6 | 纯角度 |
| 8 | `tutorials/8-3.adofai` | 8-3 | 25 | 150 | 0 | 180°×12, 300°×6, 60°×6 | 纯角度 |
| 8 | `tutorials/8-4.adofai` | 8-4 | 36 | 150 | 0 | 120°×18, 180°×17 | Twirl×2 |
| 8 | `tutorials/8-5.adofai` | 8-5 | 25 | 155 | 0 | 180°×12, 300°×3, 60°×3, 120°×3 | 纯角度 |
| 8 | `tutorials/8-6.adofai` | 8-6 | 25 | 155 | 0 | 180°×12, 300°×3, 60°×3, 120°×3 | 纯角度 |
| 8 | `tutorials/8-7.adofai` | 8-7 | 27 | 160 | 0 | 180°×10, 60°×7, 120°×7, 300°×1 | 纯角度 |
| 8 | `tutorials/8-8.adofai` | 8-8 | 32 | 160 | 0 | 120°×18, 180°×13 | 纯角度 |
| 9 | `tutorials/9-1.adofai` | 9-1 | 21 | 120 | 0 | 90°×6, 135°×5, 180°×4, 45°×3 | 纯角度 |
| 9 | `tutorials/9-2.adofai` | 9-2 | 22 | 120 | 0 | 90°×10, 180°×7, 135°×4 | 纯角度 |
| 9 | `tutorials/9-3.adofai` | 9-3 | 23 | 120 | 0 | 90°×10, 135°×8, 180°×4 | 纯角度 |
| 9 | `tutorials/9-4.adofai` | 9-4 | 26 | 120 | 0 | 90°×12, 135°×8, 180°×5 | 纯角度 |
| 9 | `tutorials/9-5.adofai` | 9-5 | 19 | 120 | 0 | 45°×7, 315°×6, 180°×4, 135°×1 | 纯角度 |
| 10 | `tutorials/10-1.adofai` | 10-1 | 28 | 160 | 0 | 180°×18, 120°×3, 60°×3, 135°×2 | Twirl×2 |
| 10 | `tutorials/10-2.adofai` | 10-2 | 39 | 160 | 0 | 180°×22, 120°×8, 60°×6, 240°×2 | Twirl×2 |
| 10 | `tutorials/10-3.adofai` | 10-3 | 32 | 160 | 0 | 180°×19, 135°×12 | Twirl×2 |
| 10 | `tutorials/10-4.adofai` | 10-4 | 29 | 160 | 0 | 180°×13, 135°×9, 270°×3, 225°×3 | 纯角度 |
| 10 | `tutorials/10-5.adofai` | 10-5 | 35 | 160 | 0 | 135°×12, 180°×10, 210°×6, 60°×6 | Twirl×5 |
| 10 | `tutorials/10-6.adofai` | 10-6 | 38 | 160 | 0 | 135°×16, 180°×13, 300°×4, 240°×4 | 纯角度 |
| 10 | `tutorials/10-7.adofai` | 10-7 | 34 | 160 | 0 | 135°×24, 180°×9 | 纯角度 |
| 10 | `tutorials/10-8.adofai` | 10-8 | 29 | 190 | 0 | 180°×14, 300°×4, 60°×4, 135°×4 | SetSpeed×4 |
| 11 | `tutorials/11-1.adofai` | 11-1 | 19 | 160 | 0 | 135°×9, 45°×3, 90°×3, 180°×3 | SetSpeed×1 |
| 11 | `tutorials/11-2.adofai` | 11-2 | 37 | 130 | 0 | 135°×16, 90°×16, 180°×4 | Twirl×5 |
| 11 | `tutorials/11-3.adofai` | 11-3 | 50 | 175 | 0 | 120°×31, 180°×14, 240°×4 | Twirl×4 |
| 11 | `tutorials/11-4.adofai` | 11-4 | 22 | 175 | 0 | 120°×9, 180°×6, 270°×6 | SetSpeed×5 |
| 11 | `tutorials/11-5.adofai` | 11-5 | 45 | 140 | 0 | 90°×18, 180°×14, 135°×12 | 纯角度 |
| 11 | `tutorials/11-6.adofai` | 11-6 | 63 | 180 | 0 | 90°×34, 180°×24, 135°×4 | Twirl×1 |
| 12 | `tutorials/12-1.adofai` | 12-1 | 27 | 120 | 0 | 180°×11, 45°×10, 90°×5 | 纯角度 |
| 12 | `tutorials/12-2.adofai` | 12-2 | 43 | 120 | 0 | 135°×18, 45°×18, 270°×3, 90°×3 | 纯角度 |
| 12 | `tutorials/12-3.adofai` | 12-3 | 25 | 120 | 0 | 45°×8, 135°×6, 180°×6, 90°×2 | 纯角度 |
| 12 | `tutorials/12-4.adofai` | 12-4 | 41 | 120 | 0 | 180°×10, 90°×10, 45°×8, 270°×8 | 纯角度 |
| 12 | `tutorials/12-5.adofai` | 12-5 | 31 | 120 | 0 | 135°×14, 180°×8, 90°×6, 225°×2 | 纯角度 |
| 12 | `tutorials/12-6.adofai` | 12-6 | 37 | 130 | 0 | 135°×12, 180°×9, 90°×9, 45°×6 | 纯角度 |
| B | `tutorials/B-1.adofai` | B-1 | 29 | 145 | 0 | 180°×28 | SetSpeed×2 |
| AR | `tutorials/AR-1_Sailboats.adofai` | AR-1 Sailboats | 24 | 110 | 0 | 90°×9, 135°×6, 45°×4, 225°×2 | 纯角度 |
| AR | `tutorials/AR-2_Barbed_Wire.adofai` | AR-2 Barbed Wire | 25 | 120 | 0 | 90°×10, 45°×5, 135°×4, 270°×3 | 纯角度 |
| AR | `tutorials/AR-3_Double_Up.adofai` | AR-3 Double Up | 45 | 280 | 0 | 120°×18, 90°×13, 180°×12, 270°×1 | PositionTrack×6, AnimateTrack×4 |
| AR | `tutorials/AR-4_ZZZ.adofai` | AR-4 ZZZ | 19 | 110 | 0 | 45°×6, 135°×3, 90°×3, 225°×3 | 纯角度 |
| AR | `tutorials/AR-5_Coat_Rack.adofai` | AR-5 Coat Rack | 25 | 130 | 0 | 45°×8, 180°×4, 135°×4, 90°×4 | 纯角度 |
| AR | `tutorials/AR-6_Monkey_Bars.adofai` | AR-6 Monkey Bars | 57 | 280 | 0 | 90°×26, 180°×21, 360°×9 | PositionTrack×6, Twirl×6, AnimateTrack×3 |
| AR | `tutorials/AR-7_Back-to-back_Turns.adofai` | AR-7 Back-to-back Turns | 40 | 290 | 0 | 90°×20, 180°×17, 270°×2 | Twirl×8 |
| AR | `tutorials/AR-8_Fire_Escape.adofai` | AR-8 Fire Escape | 43 | 145 | 0 | 90°×19, 180°×12, 270°×11 | Twirl×3, SetSpeed×1 |
| CE | `tutorials/CE-1_Listing_to_Starboard.adofai` | CE-1 Listing to Starboard | 41 | 132 | 0 | 90°×23, 135°×14, 360°×3 | Twirl×11, Hold×1, PositionTrack×1 |
| CE | `tutorials/CE-2_Rudders.adofai` | CE-2 Rudders | 56 | 132 | 0 | 90°×23, 180°×16, 45°×16 | Twirl×7 |
| CE | `tutorials/CE-3_Double_Trouble.adofai` | CE-3 Double Trouble | 52 | 135 | 0 | 90°×22, 45°×20, 180°×9 | Twirl×5 |
| CE | `tutorials/CE-4_The_More_the_Merrier.adofai` | CE-4 The More the Merrier | 71 | 140 | 0 | 90°×36, 45°×24, 135°×8, 180°×2 | Twirl×13 |
| CE | `tutorials/CE-5_Lift_off.adofai` | CE-5 Lift off! | 28 | 140 | 0 | 90°×21, 45°×6 | Twirl×8 |
| CI | `tutorials/CI-1_Wotagei_Rehearsal.adofai` | CI-1 Wotagei Rehearsal | 57 | 150 | 0 | 90°×33, 45°×10, 180°×7, 225°×3 | Twirl×4 |
| CI | `tutorials/CI-2_Wotagei_Routine.adofai` | CI-2 Wotagei Routine | 39 | 155 | 0 | 135°×12, 90°×10, 180°×8, 45°×8 | 纯角度 |
| CI | `tutorials/CI-3_Muramasa_Shuffle.adofai` | CI-3 Muramasa Shuffle | 26 | 160 | 0 | 90°×10, 135°×8, 270°×4, 180°×3 | Twirl×3 |
| ML | `tutorials/ML-1.adofai` | ML-1 | 38 | 175 | 0 | 180°×19, 60°×7, 120°×4, 90°×4 | 纯角度 |
| ML | `tutorials/ML-2.adofai` | ML-2 | 64 | 175 | 0 | 180°×22, 60°×18, 120°×9, 300°×5 | 纯角度 |
| ML | `tutorials/ML-3.adofai` | ML-3 | 31 | 175 | 0 | 120°×15, 180°×9, 90°×3, 210°×3 | 纯角度 |
| ML | `tutorials/ML-4.adofai` | ML-4 | 46 | 175 | 0 | 60°×24, 180°×19, 120°×1, 240°×1 | 纯角度 |
| ML | `tutorials/ML-5.adofai` | ML-5 | 43 | 175 | 0 | 60°×16, 180°×15, 120°×8, 240°×3 | Twirl×4 |
| ML | `tutorials/ML-6.adofai` | ML-6 | 43 | 175 | 0 | 60°×14, 180°×12, 120°×7, 90°×4 | Twirl×2 |
| ML | `tutorials/ML-7.adofai` | ML-7 | 39 | 175 | 0 | 90°×18, 180°×12, 60°×4, 120°×2 | 纯角度 |
| MN | `tutorials/MN-1.adofai` | MN-1 | 24 | 132 | 4 | 135°×8, 180°×7 | 纯角度 |
| MN | `tutorials/MN-2.adofai` | MN-2 | 49 | 132 | 3 | 135°×32, 90°×7, 180°×3 | Twirl×6 |
| MN | `tutorials/MN-3.adofai` | MN-3 | 55 | 132 | 11 | 180°×16, 90°×11, 135°×4, 270°×1 | Twirl×8 |
| MN | `tutorials/MN-4.adofai` | MN-4 | 25 | 132 | 8 | 90°×8 | Twirl×7 |
| MO | `tutorials/MO-1.adofai` | MO-1 | 70 | 230 | 0 | 180°×29, 60°×18, 90°×8, 270°×8 | Twirl×3, AnimateTrack×1 |
| MO | `tutorials/MO-2.adofai` | MO-2 | 50 | 230 | 0 | 60°×21, 180°×20, 90°×8 | Twirl×17, AnimateTrack×1 |
| MO | `tutorials/MO-3.adofai` | MO-3 | 91 | 250 | 0 | 90°×50, 180°×37, 60°×3 | Twirl×3 |
| PA | `tutorials/PA-1.adofai` | PA-1 | 23 | 100 | 3 | 180°×7, 135°×6, 90°×3 | 纯角度 |
| RJ | `tutorials/RJ-1_Trickle_Down.adofai` | Trickle Down | 14 | 95 | 0 | 315°×7, 90°×4, 135°×1, 180°×1 | Twirl×3 |
| RJ | `tutorials/RJ-2_Two-Button_Rhythm_Game.adofai` | Two-Button Rhythm Game | 32 | 130 | 0 | 180°×30, 90°×1 | Multitap×8 |
| RJ | `tutorials/RJ-3_Stomp_Breaks.adofai` | Stomp Breaks | 25 | 170 | 0 | 180°×12, 270°×8, 360°×3, 90°×1 | Multitap×8 |
| RJ | `tutorials/RJ-4_In_the_Loop.adofai` | In the Loop | 53 | 160 | 0 | 180°×29, 90°×17, 270°×6 | Multitap×12, AnimateTrack×2, PositionTrack×2 |
| RJ | `tutorials/RJ-5_The_Loop_s_Brother.adofai` | The Loop's Brother | 46 | 170 | 0 | 180°×25, 90°×15, 270°×5 | Multitap×15, PositionTrack×2 |
| RJ | `tutorials/RJ-6_Lattice.adofai` | Lattice | 38 | 190 | 0 | 180°×22, 90°×14, 270°×1 | Multitap×14 |
| RJ | `tutorials/RJ-7_Fish_Hooks.adofai` | Fish Hooks | 40 | 190 | 0 | 90°×20, 180°×16, 270°×3 | 纯角度 |
| XC | `tutorials/XC-1.adofai` | XC-1 | 22 | 160 | 0 | 270°×11, 180°×7, 90°×3 | SetSpeed×6, Twirl×4 |
| XC | `tutorials/XC-2.adofai` | XC-2 | 37 | 179 | 0 | 90°×20, 270°×8, 180°×8 | 纯角度 |
| XC | `tutorials/XC-3.adofai` | XC-3 | 59 | 179 | 0 | 180°×28, 90°×27, 270°×3 | 纯角度 |
| XC | `tutorials/XC-4.adofai` | XC-4 | 46 | 155 | 0 | 135°×30, 90°×15 | Twirl×14 |
| XC | `tutorials/XC-5.adofai` | XC-5 | 49 | 155 | 0 | 135°×24, 90°×24 | Twirl×11 |
| XF | `tutorials/XF-1.adofai` | XF-1 | 17 | 150 | 0 | 180°×12, 90°×2, 270°×2 | 纯角度 |
| XF | `tutorials/XF-2.adofai` | XF-2 | 22 | 160 | 0 | 180°×18, 270°×3 | 纯角度 |
| XF | `tutorials/XF-3.adofai` | XF-3 | 37 | 170 | 0 | 180°×24, 90°×11, 270°×1 | 纯角度 |
| XH | `tutorials/XH-1.adofai` | 1 | 81 | 180 | 0 | 180°×80 | 纯角度 |
| XH | `tutorials/XH-2.adofai` | 2 | 31 | 160 | 0 | 120°×12, 180°×6, 300°×3, 60°×3 | 纯角度 |
| XH | `tutorials/XH-3_7_Hit_Combo.adofai` | 7 Hit Combo | 49 | 220 | 0 | 180°×24, 90°×24 | Twirl×4, AnimateTrack×1 |
| XI | `tutorials/XI-1_Winding_Path.adofai` | XI-1 Winding Path | 43 | 180.47 | 0 | 90°×23, 180°×16, 270°×3 | Twirl×2 |
| XI | `tutorials/XI-2_Chaotic_Descent.adofai` | XI-2 Chaotic Descent | 43 | 250 | 0 | 90°×23, 180°×16, 270°×3 | Twirl×2 |
| XI | `tutorials/XI-3_Turnaround_Ladder.adofai` | XI-3 Turnaround Ladder | 25 | 250 | 0 | 180°×16, 360°×8 | PositionTrack×8 |
| XI | `tutorials/XI-4_Hexagonal_Bends.adofai` | XI-4 Hexagonal Bends | 45 | 200.09 | 0 | 120°×24, 90°×13, 180°×6, 270°×1 | Twirl×5 |
| XI | `tutorials/XI-5_Quick_Rhythm_Switchup.adofai` | XI-5 Quick Rhythm Switchup | 45 | 250 | 0 | 120°×24, 90°×13, 180°×6, 270°×1 | Twirl×5 |
| XI | `tutorials/XI-6_Twirl_Ladders.adofai` | XI-6 Twirl Ladders | 34 | 274.254 | 0 | 90°×20, 180°×11, 270°×2 | Twirl×9 |
| XI | `tutorials/XI-7_Rapidfire_Bends.adofai` | XI-7 Rapidfire Bends | 44 | 300 | 0 | 90°×30, 180°×13 | Twirl×10 |
| XM | `tutorials/XM-1_Hello_Again_Midspin_Tiles.adofai` | XM-1 Hello Again, Midspin Tiles | 22 | 126 | 3 | 90°×7, 180°×6, 135°×2 | 纯角度 |
| XM | `tutorials/XM-2_Spiky_Tresillos.adofai` | XM-2 Spiky Tresillos | 41 | 126 | 6 | 90°×17, 180°×8, 135°×3 | Twirl×4 |
| XM | `tutorials/XM-3_Flamingos.adofai` | XM-3 Flamingos | 34 | 126 | 0 | 180°×12, 90°×12, 45°×6, 270°×3 | Twirl×2 |
| XM | `tutorials/XM-4_Turnarounds_and_Midspins.adofai` | XM-4 Turnarounds and Midspins | 44 | 126 | 2 | 90°×21, 135°×8, 180°×7, 360°×3 | Twirl×3, PositionTrack×1 |
| XN | `tutorials/XN-1_Waves_of_the_Astral_Shore.adofai` | Waves of the Astral Shore | 53 | 100 | 0 | 120°×32, 240°×8, 360°×6, 90°×4 | Twirl×3, PositionTrack×1, SetSpeed×1 |
| XN | `tutorials/XN-2_Cosmic_Honeycomb.adofai` | Cosmic Honeycomb | 67 | 105 | 0 | 120°×51, 240°×15 | Twirl×11, PositionTrack×3, SetSpeed×1 |
| XN | `tutorials/XN-3_The_Fuzzy_Snake.adofai` | The Fuzzy Snake | 49 | 110 | 0 | 240°×24, 120°×24 | PositionTrack×1, SetSpeed×1 |
| XO | `tutorials/XO-1.adofai` | One forgotten night (Extra) | 55 | 262 | 0 | 180°×44, 360°×10 | AnimateTrack×4 |
| XO | `tutorials/XO-2.adofai` | One forgotten night (Extra) | 87 | 262 | 0 | 90°×44, 180°×42 | AnimateTrack×6 |
| XR | `tutorials/XR-1_Rose_and_Thorn.adofai` | XR-1 장미와 가시덤불 (XR-1 Rose and Thorn) | 44 | 125 | 0 | 90°×18, 180°×17, 60°×4, 30°×4 | 纯角度 |
| XR | `tutorials/XR-2_Fence.adofai` | XR-2 울타리 (XR-2 Fence) | 26 | 125 | 0 | 180°×10, 45°×10, 90°×5 | 纯角度 |
| XR | `tutorials/XR-3_Blooming_Rose.adofai` | XR-3 피어난 장미 (XR-3 Blooming Rose) | 48 | 125 | 0 | 180°×19, 90°×16, 60°×5, 30°×5 | Twirl×5 |
| XS | `tutorials/XS-1_Trapezoidal_Loops.adofai` | XS-1 Trapezoidal Loops | 35 | 200 | 0 | 180°×18, 120°×6, 60°×6, 300°×2 | 纯角度 |
| XS | `tutorials/XS-2_Squares_and_Rectangles.adofai` | XS-2 Squares & Rectangles | 37 | 210 | 0 | 180°×20, 90°×12, 270°×4 | 纯角度 |
| XS | `tutorials/XS-3_Outside_Triangles.adofai` | XS-3 Outside Triangles | 21 | 210 | 0 | 180°×14, 300°×6 | 纯角度 |
| XS | `tutorials/XS-4_Right_angles_at_all_angles.adofai` | XS-4 Right angles at all angles | 19 | 120 | 0 | 90°×5, 180°×4, 45°×4, 135°×4 | 纯角度 |
| XS | `tutorials/XS-5_Grapevine.adofai` | XS-5 Grapevine | 39 | 210 | 0 | 180°×26, 120°×6, 60°×6 | Twirl×1 |
| XS | `tutorials/XS-6_Hexagonal_Staircase.adofai` | XS-6 Hexagonal Staircase | 37 | 210 | 0 | 120°×27, 240°×9 | Twirl×6 |
| XS | `tutorials/XS-7_The_Return_of_the_Crumbling_Boxes.adofai` | XS-7 The Return of the Crumbling Boxes | 65 | 210 | 0 | 180°×34, 90°×27, 270°×3 | AnimateTrack×7 |
| XS | `tutorials/XS-8_Diving_Sea_Serpent.adofai` | XS-8 Diving Sea Serpent | 29 | 210 | 0 | 180°×16, 300°×3, 240°×3, 120°×3 | 纯角度 |
| XT | `tutorials/XT-1_Diamonds.adofai` | Diamonds | 24 | 87 | 0 | 90°×12, 135°×8, 180°×3 | 纯角度 |
| XT | `tutorials/XT-2_Geese.adofai` | Geese | 47 | 150 | 0 | 45°×16, 180°×14, 90°×12, 270°×4 | 纯角度 |
| XT | `tutorials/XT-3_Fast_Lanes.adofai` | Fast Lanes | 62 | 150 | 0 | 180°×27, 90°×18, 45°×16 | SetSpeed×7, Twirl×4 |
| XT | `tutorials/XT-4_Elevators.adofai` | Elevators | 33 | 250 | 0 | 180°×25, 360°×7 | PositionTrack×7 |
| XT | `tutorials/XT-5_Elevator_Dance.adofai` | Elevator Dance | 64 | 250 | 0 | 180°×25, 90°×19, 360°×15, 120°×3 | PositionTrack×15, AnimateTrack×1 |
| XT | `tutorials/XT-6_Unlimited_Flexibility.adofai` | Unlimited Flexibility | 65 | 250 | 0 | 180°×27, 90°×18, 360°×12, 270°×4 | PositionTrack×12, AnimateTrack×2, Twirl×1 |
| XT | `tutorials/XT-7_Pentagons.adofai` | Pentagons?! | 35 | 160 | 0 | 108°×15, 180°×11, 90°×4, 270°×4 | 纯角度 |
| XT | `tutorials/XT-8_The_Drunken_Python.adofai` | The Drunken Python | 17 | 160 | 0 | 225°×4, 120°×4, 270°×2, 90°×2 | 纯角度 |

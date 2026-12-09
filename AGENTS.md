# AGENTS.md

## Unity 资源

`assets/adofai-research-20261123/` 中存放了使用 Unity 编写的资源，这些资源均为我的原创资源，可以安全地移植到模组中，无需担心版权风险。

## 街机屏幕着色器图集

- `TEXTURE_0` 是字体图集。所有界面文字、数字和判定字统一从该图集取样，使用项目内的 `TerrarumSansBitmap` 字体按统一字号生成。
- `TEXTURE_1` 是图标和纹理图集。地砖图标、地砖纹理及后续新增的图标或纹理统一放入该图集。
- `TEXTURE_2` 是数据图集，存放全轨道数据、地砖轮廓距离场等供着色器读取的数据。
- 标题界面由着色器直接绘制，标题文字从 `TEXTURE_0` 取样。
- 构建脚本按单个字符记录已生成的字形和对应 UV。每个字形使用相同尺寸的图格，同一字符复用已有图集区域。

## 街机屏幕四组 uniform 编码

- 槽位 1–4 固定对应 GLSL 的 `EXTRA_ACTOR_UNIFORM1..4`，每槽一个 `vec4`。Python 侧由 `ScreenView.frame()` 和 `draw_planets()` 返回按槽位排列的元组，再由 `view.py` 依次调用 `SetBlockEntityExtraUniforms`；页面和转场不得绕过该入口自行拼装或提交 uniform。
- `EXTRA_ACTOR_UNIFORM1.x` 是屏幕启用字，必须由 `pack_screen_word()` 生成负值；着色器在 `>= 0` 时 `discard`。模式从 `mod(decodeRenderWord(x).z, 8.0)` 解出，其余槽位按模式复用。
- 局内棋盘解码后的字段含义如下：

| uniform | 分量 | 内容 |
| --- | --- | --- |
| `EXTRA_ACTOR_UNIFORM1` | `x` | 屏幕字，含模式、球色、轨道相位、粒子时钟与连接标志 |
| | `y` | 拖尾采样字；准备、通关时为 0 |
| | `z` | 镜头字，含整圈角度、正交倍率和作者镜头标志；部分页面存放页面状态 |
| | `w` | 拖尾采样字；准备、通关时为 0 |
| `EXTRA_ACTOR_UNIFORM2` | `x` | 节奏图标帧；背景时间的低位复用其空位 |
| | `y` | 游玩时的拖尾采样字；失败、准备、通关时为 0 |
| | `z` | 游玩、通关时的错误输入标记；失败前段为拖尾采样字，收拢后为 0 |
| | `w` | 游玩时的拖尾采样字；失败时为最后一个拖尾采样字，准备、通关时为 0 |
| `EXTRA_ACTOR_UNIFORM3` | `xy` | 当前支点的世界坐标 |
| | `z` | 轨道字，含曲目编号、检查点轨道分支和歌曲时钟 |
| | `w` | 当前绝对砖号；判定数据复用其高位 |
| `EXTRA_ACTOR_UNIFORM4` | `xy` | 绕行球相对支点的方向与径向长度，使用世界单位 |
| | `zw` | 镜头焦点相对当前支点的世界偏移 |

- 上表只描述局内棋盘分支。标题、选曲地图、曲目封面、校准、失败前段、多米诺转场和双球引路都会复用这些分量；多米诺转场会把第四组改为翻砖数据，双球引路会临时把时间和路径分布到四组槽位。读取字段时必须同时核对 `ScreenView.frame()`、`draw_planets()`、`PageMotion.compose()` 和 `adrb_screen.fragment` 的 `mode` 分支，不能只按槽位名称推断。
- `pack_render_word()` 以 1024 进制把最多三十位整数写入 float32 尾数和指数：`number = value0 + 1024 * value1 + 1024 * 1024 * value2`，再拆成 23 位尾数和指数。GLSL 必须继续用 `decodeRenderWord()` 反向拆解；Python 的打包顺序和 GLSL 的拆解顺序必须完全一致。
- `pack_screen_word()` 的三个 1024 进制字段依次为 `dash_phase + 256 * smoke_link`、`phase`、`mode + 8 * color + 16 * smoke_clock`，最后整体取负标记屏幕启用。修改字段等宽时必须同时更新 `adrb_planets.h` 和 `adrb_title.h`。
- `pack_camera_word()` 把 `rotation % 360` 量化为 14 位整圈角度，把正交倍率编码为 13 位非零浮点尺度，并把 `authored` 写入最高位；`decodeBoardView()` 按同一顺序反解。
- `EXTRA_ACTOR_UNIFORM3.z` 的动画轨道字为 `曲目编号 + 16 * 检查点轨道分支 + 128 * 歌曲时钟刻度`；时钟每秒 256 个刻度，0 秒对应 2048。未启用轨道动画时只写曲目编号。
- `pack_board_frame()` 会把最多五条判定和 14 位背景时间叠加到上述字段的空闲高位，并用六组编码值的符号保存背景时间高 6 位。叠加布局为：

| 分量 | 棋盘字段位宽 | 判定 |
| --- | ---: | --- |
| `EXTRA_ACTOR_UNIFORM2.x` | 10 | 第三条与第五条低 7 位 |
| `EXTRA_ACTOR_UNIFORM3.z` | 24 | 第五条高 6 位 |
| `EXTRA_ACTOR_UNIFORM3.w` | 18 | 第四条低 12 位 |
| `EXTRA_ACTOR_UNIFORM4.x` | 16 | 第一条 |
| `EXTRA_ACTOR_UNIFORM4.y` | 16 | 第二条与第四条高 1 位 |

- 判定每条使用 3 位相对落砖序号、4 位等级和 6 位透明度，完整字为 0 表示空槽；第五条的高位拆入轨道时钟字。修改判定布局时必须同步 `judgments.py` 的 `pack_board_frame()`、`pack_board_flight_tail()` 和 `adrb_judgments.h` 的 `decodeBoardFields()`。
- 完整轨道和大型谱面数据继续放在 `TEXTURE_2`，不得塞入这四组 uniform。当前通信协议只有四组，新增字段时先确认空闲位或复用规则；不得在单个页面私自新增第五组。

## 小球绘制

- 所有显示红蓝小球的页面和转场统一调用：
  - Python 侧：`src/bp/adrb_scripts/modules/renderer/planets.py` 的 `draw_planets`。页面和转场提供运动、时间与镜头数据，球位投影、虚线轨道、拖尾和双球引路的 uniform 编码由该入口处理。页面和转场不得单独组装小球渲染字段。
  - Shaders 侧：`src/rp/shaders/glsl/adrb_planets.h` 提供的 `drawPlanets`。标题、开始地图、校准、关卡的准备／游玩／失败／通关，以及双球引路均走此入口。
- 调用方只提供坐标、镜头、可见状态与运动数据。球体尺寸、光照、光晕、虚线轨道、烟尘拖尾、火花和碰撞爆散统一由 `adrb_planets.h` 实现。
- 新增页面和转场不得另画小球或拖尾，不得直接调用内部绘制函数。

## 曲目背景演出

- 每首歌独立编写背景，文件放在 `src/rp/shaders/glsl/adrb_bg_<曲名>.h`。曲名标识使用小写英文、数字和下划线，以字母开头。`drawBackground_<曲名>(uv, world, songTime)` 返回背景颜色。
- 在对应谱面文件的 `CHART['settings']['background']` 登记 `("<曲名>", <原曲采样数> / <采样率>.0)`。时长按原曲采样数计算，同一首歌的多个谱面可共用一个着色器文件。运行 `python tools/build_charts.py --tracks-only`（或在编辑器内点击“构建”）生成分发文件。逐曲接入期间，尚未登记背景的曲目沿用街机屏幕底色。
- 背景完全由着色器按原曲绝对秒数绘制。按曲风、主题和节奏设计演出，使用固定时间轴安排段落、过渡和重拍。谱面转换忽略背景颜色、图像、视频、背景闪光与滤镜等背景参数和事件，输入、判定、地砖和谱面事件均不触发背景动画。
- 背景先于轨道、双球和判定绘制。`uv` 为屏幕坐标，`world` 为棋盘世界坐标。可按曲目用世界坐标实现随镜头平移和旋转的背景，时间轴由原曲播放位置推进。
- 准备页显示本次起播位置，失败或中断冻结在对应帧。检查点续玩直接取原曲对应画面。通关后在结算画面中随尾奏播放，到曲终停在最后一帧。

## 粒子 UI 控件

- 通用控件放在 `src/bp/adrb_scripts/modules/particle/ui/widgets/`，每种基础控件独立成模块。页面共享的卡片、偏移调节和环形指标也由控件库提供。
- `screens/` 通过控件组合页面，负责布局、页面数据和业务交互。页面专属效果优先组合已有控件，需要新的绘制能力时优先在控件库补齐。

## 粒子 UI 动画

- 粒子 UI 的动画统一由 `src/bp/adrb_scripts/modules/particle/ui/animations.py` 实现。新增效果先复用通用的插值、滑动、关键帧、序列帧和反馈接口，需要组合效果时在动画库内定义。
- 界面只负责触发、传入时间和状态、采样动画结果并绘制。界面代码不得自行编写动画曲线、关键帧、错峰规则或序列帧时序。

## 粒子 UI 主题与设计规范

- 粒子 UI 的视觉设计语言、色板、文字层级、透明度与控件去样式参数约束见 `docs/红与蓝之舞粒子UI设计规范.md`。
- 所有样式定义统一收口在 `src/bp/adrb_scripts/modules/particle/ui/theme.py`。控件库在内部引用 `theme`，对外接口不暴露与样式有关的原始参数；页面代码不得硬编码颜色或重复定义样式。
- 粒子界面文字使用 `ui/theme.py` 的文字角色与字号常量，着色器使用 `adrb_labels.h` 中的对应字号。文字空间不足时调整布局或按既有规则省略长曲名，保持对应层级的字号。

# 红与蓝之舞：Python 与着色器通信

## 结论

这个模组不是把完整谱面对象直接传给着色器，也不是由 Python 逐砖调用绘制接口。

通信分成两条通道：

1. **运行时状态通道**：客户端通过 `SetBlockEntityExtraUniforms` 把轨道、镜头、UI 和判定文字写入屏幕主方块，片元着色器从四组 `EXTRA_ACTOR_UNIFORM1..4` 读取数据。
2. **静态谱面数据通道**：谱面仍在 Python 2.7 模块中编写。构建工具把每条完整轨道编译成哈希索引和 24 位 RGB 数据像素，写进 `track_data.png`，同时生成 `adrb_track_layout.h`。运行时传曲目编号、歌曲时钟和检查点分支，片元着色器从 `TEXTURE_2` 按网格查询并取样完整轨道。

因此：

- **谱面逻辑、判定、音频和状态机由 Python 负责。**
- **像素绘制、逐像素轨道查询、镜头变换、文字和图标合成由 GLSL 负责。**
- **两边通过四组 `vec4`、三张纹理和一套预先对齐的整数打包协议通信。**

## 总体链路

```text
谱面 Python 模块 CHART
    └─ 客户端 load_chart ──> Chart
        ├─ ScreenPlayback / RhythmRun ──> 本地结算 ──> 服务端转发快照 ──> 旁观客户端
        └─ BoardChart / CameraTrack

本地或旁观状态 + BoardChart / CameraTrack
    └─ ScreenView.draw ──> 四组 vec4 ──> SetBlockEntityExtraUniforms
        └─ EXTRA_ACTOR_UNIFORM1..4 ──> adrb_screen.fragment

构建期：
Chart ──> tools/build_tracks.py ──> track_data.png
                                └─> adrb_track_layout.h

运行时：
曲目编号 + 当前砖号 + 网格坐标
    └─> GLSL trackCell() ──> TEXTURE_2 查询完整轨道
```

## 相关模块

| 层 | 文件 | 职责 |
| --- | --- | --- |
| 谱面注册 | `src/bp/adrb_scripts/common/worlds.py` | 世界、显示名与谱面模块路径 |
| 谱面原件 | `src/bp/adrb_scripts/lib/charts/*.py` | 导出 `CHART` 字典 |
| 谱面编译 | `src/bp/adrb_scripts/lib/chart.py` | 校验字段、计算角度、落点、时间轴、检查点和音频切片 |
| 服务端会话 | `src/bp/adrb_scripts/modules/arcade/server.py` | 屏幕占用、菜单、对局快照缓存与转发 |
| 对局同步字段 | `src/bp/adrb_scripts/modules/arcade/screen_state.py` | 屏幕初始状态与同步快照字段 |
| 客户端结算 | `src/bp/adrb_scripts/modules/arcade/session.py` | 更新步号、分数、检查点和失败／通关状态 |
| 客户端输入 | `src/bp/adrb_scripts/modules/arcade/client.py` | 键盘、鼠标、触屏、本地判定与服务端同步 |
| 本地节奏状态 | `src/bp/adrb_scripts/modules/arcade/rhythm.py` | 按歌曲时刻计算判定等级、长按、连击和漏拍 |
| 渲染入口 | `src/bp/adrb_scripts/modules/renderer/client.py` | 接收状态，建立屏幕视图，每帧提交绘制参数 |
| 视图组装 | `src/bp/adrb_scripts/modules/renderer/view.py` | 把谱面和 UI 状态组装成四组 uniform |
| 棋盘数据 | `src/bp/adrb_scripts/modules/renderer/board/board.py` | 每砖坐标、方向、图集编号和当前砖打包 |
| 数值编码 | `src/bp/adrb_scripts/modules/renderer/packing.py` | 把多个整数压进 float32 |
| 棋盘与判定编码 | `src/bp/adrb_scripts/modules/renderer/judgments.py` | 复用棋盘字段的空余位传送最多五条判定 |
| GPU 提交 | `src/bp/adrb_scripts/modules/renderer/view.py` | 调用 `SetBlockEntityExtraUniforms` |
| 背景层 | `src/bp/adrb_scripts/modules/renderer/background/background.py` | 开始地图背景及打歌背景演出（待办） |
| 着色器 | `src/rp/shaders/glsl/adrb_screen.fragment` | 解码状态、查询轨道并绘制 |
| 材质 | `src/rp/materials/entity.material` | 将实体材质绑定到该片元着色器 |
| 轨道构建 | `tools/build_tracks.py` | 生成轨道数据贴图与着色器布局常量 |
| 完整资源构建 | `tools/build_charts.py` | 同时生成轨道、共用字形图集、音频切片和音效注册 |

## 谱面如何加载

### 1. 谱面是 Python 模块，不是运行时 JSON

每首谱面是一个 Python 2.7 模块，例如：

```python
CHART = {
    'angle_data': (0, 37.25, 999, 90),
    'settings': {
        'bpm': 120,
        'offset': 0,
        'countdown_ticks': 4,
    },
    'actions': (),
}
```

`worlds.py` 保存曲名到模块路径的映射：

```python
(("A Dance of Fire and Ice", "adrb_scripts.lib.charts.test_chart1"),)
```

游玩端和旁观端都通过客户端的 `ImportModule` 加载该路径，再读取模块中的 `CHART`：

```python
chart = load_chart(path, client_api.ImportModule)
```

`load_chart` 会按 `(导入器, 模块路径)` 缓存编译结果。也就是：

- 游玩端加载谱面用来判定和渲染，旁观端加载同一谱面用来渲染和播放音频，服务端不加载谱面。
- 谱面本身不通过网络传输。
- 各客户端得到同一条谱面时间轴和地砖数据。
- 网络传输当前对局快照、镜头所需的输入和文字与镜头共用的判定事件。

### 2. `Chart` 把作者数据编译成共用时间轴

`Chart._compile()` 根据 `angle_data`、BPM、事件和动作生成：

- `tiles`：每块砖的棋盘坐标。
- `directions`：每块砖的出段方向。
- `arcs`：每段的角度、起止时刻、拍长、变速段、长按和停顿。
- `marks`：检查点、长按、加速、减速、旋转标记。
- `next_steps`：人工可落砖序列，中旋砖会被跳过。
- `checkpoints` 与 `checkpoint_targets`：续玩位置。
- `music` 与 `count_in_cues()`：开局和检查点音轨入口，以及构建时混入的倒数时刻。

这份编译结果用于客户端判定、音频调度和渲染。

### 3. 完整轨道在构建期进入着色器

运行时 GLSL 不适合接收任意长度的砖数组，因此完整轨道在构建期被转换成数据贴图。

执行：

```powershell
py -3 -B tools/build_charts.py
```

构建过程会：

1. 用项目自己的 `load_chart` 编译全部已注册谱面。
2. 预摆 `PositionTrack`，将定时 `MoveTrack` 编成按通道分开的补间，包括检查点恢复分支；按起始姿态及动画扫过的范围登记每块砖可能覆盖的网格。
3. 为每个网格建立哈希桶，候选记录保存砖号和姿态地址。每砖只存一份几何、初始姿态和补间：`Long` 存两端的连接方向，`Short` 存轮廓编号和旋转角。
4. 从 `src/rp/textures/entity/adrb/track_data.png` 的第一行起，把整数写成 24 位 RGB 像素。`Short` 按原版进出角生成的轮廓接在轨道数据后面，同尺寸、同夹角的砖可旋转复用。`Long` 由着色器直接绘制切角砖芯和连接段。
5. 生成 `src/rp/shaders/glsl/adrb_track_layout.h`，同步图集尺寸、轮廓起始行、最大探测次数和单格最大砖数。

生成后的常量类似：

```glsl
const highp vec2 TRACK_ATLAS_SIZE = vec2(512.0, 512.0);
const highp float TRACK_SHAPE_ROW = 283.0;
const int TRACK_BUCKET_PROBES = 7;
const int TRACK_CELL_TILES = 27;
```

材质中只对采样器 2 使用点采样：

```json
{
    "samplerIndex": 2,
    "textureFilter": "Point"
}
```

这保证 RGB 字节被精确读取，不会因为线性插值混合出错误地址。轮廓距离在着色器内从同一图块手动双线性插值。

### 4. Python 与 GLSL 用同一个曲目编号

`src/bp/adrb_scripts/modules/renderer/board/track.py` 把所有谱面路径排序后编号：

```python
TRACK_PATHS = tuple(sorted({path for world in WORLDS for _, path in world["charts"]}))
TRACK_NUMBERS = {path: index + 1 for index, path in enumerate(TRACK_PATHS)}
```

`BoardChart` 把当前谱面的编号写进每砖渲染参数：

```python
self.track = tuple(
    (x, y, atlas, pack_render_word((code, step % WORD_BASE, step // WORD_BASE)))
    for ...
)
```

`atlas` 是运行时轨道字低位的曲目编号；本帧的歌曲刻度和检查点分支一起写进 `EXTRA_ACTOR_UNIFORM3.z`。着色器用曲目编号定位数据头部：

```glsl
float header = (chart - 1.0) * TRACK_CHART_HEADER;
float size = trackTexel(header);
float base = trackTexel(header + 1.0);
vec2 factors = vec2(trackTexel(header + 2.0), trackTexel(header + 3.0));
float longHalfWidth = trackPose(header + 4.0); // 0 表示使用轮廓图块
float tileSize = trackPose(header + 5.0); // 世界砖距
```

随后按当前网格坐标查找桶，读取覆盖该像素的所有砖并逐层合成：

```glsl
highp float start = trackCell(cell, header);
highp float count = trackTexel(start);
```

因此“谱面进入着色器”实际包含两部分：

- 完整轨道：构建期进入 `TEXTURE_2`。
- 当前播放状态：运行时进入 `EXTRA_ACTOR_UNIFORM1..4`。

## 运行时如何进入着色器

### 1. 每帧调用顺序

客户端 `ArcadeClient.GameRenderTickEvent()` 在每个游戏渲染 tick 中：

1. 建立当前歌曲时间。
2. 处理排队输入和漏拍检查。
3. 发出本地事件 `ClientEvent.AdrbRenderFrame`。

渲染模块 `RendererClient.AdrbRenderFrame()` 接收该事件，并按距离、维度和可见性筛选屏幕。对每个可见屏幕：

```python
view.draw(now, active, reload_status, input_offset, calibration)
```

`ScreenView.draw()` 调用 `frame()` 组装当前画面。待开始、游玩、失败和通关页面还会调用 `pack_board_frame()`，随后依次写入四组参数。

```python
SetBlockEntityExtraUniforms(anchor, 1, frame[0])
SetBlockEntityExtraUniforms(anchor, 2, frame[1])
SetBlockEntityExtraUniforms(anchor, 3, frame[2])
SetBlockEntityExtraUniforms(anchor, 4, frame[3])
```

实际代码会缓存上一次成功提交的值，值未变化的槽位会跳过，避免重复上传。

### 2. GLSL 中的接收点

`adrb_screen.fragment` 直接声明：

```glsl
uniform highp vec4 EXTRA_ACTOR_UNIFORM1;
uniform highp vec4 EXTRA_ACTOR_UNIFORM2;
uniform highp vec4 EXTRA_ACTOR_UNIFORM3;
uniform highp vec4 EXTRA_ACTOR_UNIFORM4;
```

在 `main()` 中：

```glsl
highp vec4 session = EXTRA_ACTOR_UNIFORM1;
if (session.x >= 0.0) {
    discard;
}
```

`EXTRA_ACTOR_UNIFORM1.x` 为负数时表示该屏幕启用。`ScreenView` 通过 `pack_screen_word()` 生成带负号的编码值，同时把模式号写在其中。

## 四组 uniform 的局内含义

不同页面会复用同一槽位，语义由 `EXTRA_ACTOR_UNIFORM1.x` 解出的 `mode` 决定。下表为 `decodeBoardFields()` 拆出判定数据之后的棋盘字段。

| uniform | 分量 | 内容 | 着色器用途 |
| --- | --- | --- | --- |
| `EXTRA_ACTOR_UNIFORM1` | `x` | 负数屏幕字，含模式、球色、轨道相位、粒子时钟等 | 判断可见、页面分支、历史拖尾 |
| | `y` | 粒子状态，通关时为稍快／完美计数 | 拖尾或结算统计 |
| | `z` | 镜头字或重载提示 | 角度、缩放、是否使用作者镜头、着色器重载状态 |
| | `w` | 拖尾历史，通关时为稍慢／提前计数 | 拖尾或结算统计 |
| `EXTRA_ACTOR_UNIFORM2` | `x` | 游玩时为倒数阶段 + 6 × 图标帧；待开始与结算时为图标帧 + 32 × 曲名字图行 | 倒数、兔/蜗牛节奏动画或曲名 |
| | `y` | 游玩时为粒子状态，失败时为整首谱面的整数完成度百分比（向下取整），通关时为精准度百分比 × 100（100% 时显示整数，其余值保留两位小数） | 拖尾、完成度或精准度 |
| | `z` | 错误输入编码，通关时为太快／太慢计数 | 错误位置标记或结算统计 |
| | `w` | 拖尾参数，失败时为检查点可用标志，通关时为已用检查点次数 | 拖尾、继续按钮或结算统计 |
| `EXTRA_ACTOR_UNIFORM3` | `xy` | 当前支点的世界坐标 | 将当前像素定位到轨道，并以砖距为单位查询图集 |
| | `z` | 曲目编号、检查点分支、歌曲时钟 | 查轨道图集并采样地砖补间 |
| | `w` | 当前绝对砖号 | 轨道前后层次、判定落砖序号查询 |
| `EXTRA_ACTOR_UNIFORM4` | `xy` | 绕行球方向与径向长度编码，使用世界单位 | `drawPlanets()` |
| | `zw` | 镜头焦点相对于支点的世界偏移 | 把棋盘世界坐标与屏幕坐标对齐 |

局内砖距和满幅公转半径都取谱面的 `tile_shape`。`Short` 为 1.0 世界单位，`Long` 为 1.5。谱面镜头以自身缩放值投影世界坐标，轨道图集与粒子字仍以砖距为单位读取。

屏幕保留最新五条判定，每条记录地砖、等级和触发时刻，沿客户端时钟独立淡出 0.8 秒。编码使用 3 位相对落砖序号、4 位等级和 6 位透明度。可落拍序号跳过中旋砖，范围为相对当前砖 −6 至 +1。完整字为零时表示空槽。

`pack_board_frame()` 和 `decodeBoardFields()` 使用以下布局。低位存储棋盘字段，高位存储判定。

| 分量 | 棋盘字段位数 | 判定 |
| --- | ---: | --- |
| `UNIFORM2.x` | 10 | 第三条与第五条低 7 位 |
| `UNIFORM3.z` | 24 | 第五条高 6 位 |
| `UNIFORM3.w` | 18 | 第四条低 12 位 |
| `UNIFORM4.x` | 16 | 第一条 |
| `UNIFORM4.y` | 16 | 第二条与第四条高 1 位 |

轨道图集在曲目头部保存两张索引的地址，分别由砖号查可落拍序号、由可落拍序号查姿态。主着色器与地砖共用姿态补间、镜头和失败震屏，在地砖上方绘制正向字图。笔画按等级色与棋盘混合，阴影先于笔画消退。

通关页的判定计数每两项打包成一个渲染字，各占 15 位。旧检查点存档没有判定快照，结算统计显示短横线。

失败动画沿用 `FAIL` 模式：屏幕字的第二个 10 位字段以 0～1023 表示失败后的 0～1.68 秒。前 0.6 秒延续原有转向和球面样式，绕行半径从第 0.3 秒开始缩小，收拢阶段持续 0.3 秒，末段平滑减速到半径为零、两球中心重合后再绘制红蓝粒子、光圈与短暂闪光。失败时钟向下量化，避免编码舍入使爆炸早于收拢终点。第 1.32 秒开始淡入原有失败页，第 1.68 秒恢复按钮输入和自由瞄准。歌曲、地砖补间与谱面镜头停在失败时刻；碰撞冲击只偏移棋盘绘制坐标。

第 1.32 秒以前，`EXTRA_ACTOR_UNIFORM1.yw` 与 `EXTRA_ACTOR_UNIFORM2.zw` 依次保存四个原有拖尾历史字；完成度仍位于 `EXTRA_ACTOR_UNIFORM2.y`。之后 `EXTRA_ACTOR_UNIFORM2.zw` 恢复为零和检查点可用标志，失败页的文字、按钮、颜色与布局沿用现有绘制函数。

失败拖尾的每个历史字独立选择坐标精度：两个采样点都在当前支点一砖距内时，负号表示 1/31 砖距；较远的旧支点粒子仍使用正值和 1/8 砖距，保留原有颜色与坐标范围。着色器仅在失败模式下对连接的采样点使用共享切线的三次曲线，消除直线拼接的折角；烟尘覆盖、宽度和消散计算沿用原实现。

菜单、选曲列表和校准页会复用这些槽位传递地图行、按钮页状态、校准采样等数据，因此不能只看槽位名字就假设其永远表示同一种字段。应以 `ScreenView.frame()` 返回的元组和 GLSL 的 `mode` 分支为准。

## 数值打包协议

四个 `vec4` 一共只有 16 个 float 分量，但每帧需要的字段远多于 16 个，所以 Python 把多个整数打包进一个 float32。

轨道字也不占新槽位：`曲目编号 + 16 × 恢复分支 + 128 × 时钟刻度`，刻度每秒 256 个，歌曲 0 秒对应刻度 2048。着色器取出当前分支及刻度，在每砖每个通道上选择最后一段已开始的补间。暂停／结算沿用冻结的歌曲时刻，检查点倒数至少取该检查点已恢复的轨道状态。通关时绕行球使用独立的计时，沿末段速度和方向继续绕终点旋转。屏幕字的第二个 10 位字段编码有方向的拖尾弧长（0～1022 对应 −2.8～2.8 弧度），着色器沿公转弧绘制拖尾，不读取判定统计占用的粒子槽位。

`pack_render_word()` 使用 1024 进制：

```python
number = value0 + 1024 * value1 + 1024 * 1024 * value2
exponent, mantissa = divmod(number, 2**23)
return math.ldexp(1.0 + float(mantissa) / 2**23, exponent)
```

着色器反向执行：

```glsl
vec3 decodeRenderWord(float word)
```

得到的三个整数再按约定拆位。例如：

- 屏幕模式：`mod(screen.z, 8.0)`。
- 球色：`mod(floor(screen.z / 8.0), 2.0)`。
- 粒子时钟：`floor(screen.z / 16.0)`。
- 镜头角度、缩放、作者镜头标志和重载结果分别从 `pack_camera_word()` 的三个整数拆出。

这套编码的关键约束是 **Python 的打包顺序和 GLSL 的拆解顺序必须完全一致**。增加字段时不能只改一端。

## 键盘、鼠标与触屏输入

### 1. 输入入口

| 输入类型 | Python 入口 | 行为 |
| --- | --- | --- |
| 键盘 | `OnKeyPressInGame(args)` | `args.isDown == "0"` 为松开，其他值为按下 |
| 鼠标左键 | `LeftClickBeforeClientEvent()` | 按下时取消原生攻击并交给街机 |
| 鼠标右键 | `RightClickBeforeClientEvent()` | 按下时取消原生放置/使用并交给街机 |
| 鼠标松开 | `LeftClickReleaseClientEvent()` / `RightClickReleaseClientEvent()` | 释放对应按键 |
| 触屏按下 | `GetEntityByCoordEvent()` | 合并同次按下的多个引擎回调 |
| 触屏松开 | `GetEntityByCoordReleaseClientEvent()` / `TapOrHoldReleaseClientEvent()` | 释放 `touch` |

这些引擎事件由客户端 `KeymapClient` 接收。街机通过 `AdrbKeymapContext` 通知它何时接管和释放输入。街机外的点击按原版规则处理，开发环境的 F10 仍可重载着色器。

### 2. 本地广播与击打键位

其他客户端模块可订阅来自 `KeymapClient` 的 `AdrbKeymapInput`。每次物理按下或松开各广播一次。事件包含街机 `id`、物理键码 `key`、设备 `source`、动作 `command`、能否击打 `hit`、谱面镜头标签 `targets`、按下状态 `pressed` 和采集时刻 `now`。例如默认 W 同时携带 `command="up"` 和 `hit=True`，菜单优先处理上移，游玩页按击打处理。松开沿用按下时的键位和标签。

`KeymapClient.get_hit_bindings()` 返回三组独立的键码列表。修改后调用 `set_hit_bindings(bindings)` 提交完整配置，返回 `True` 表示已保存到本机跨世界配置。分组如下。

| 配置组 | 谱面镜头标签 | 默认输入 |
| --- | --- | --- |
| `left` | `Action1` | 左半区字母键 |
| `right` | `Action2` | 右半区字母键 |
| `plain` | 无左右手标签 | 鼠标左右键 |

键码取自 `KeyBoardType`，同一个键只能属于一个击打组。固定操作优先，例如 Windows 上的 Esc 和鼠标右键始终返回。触屏始终可击打，点中菜单控件时由控件先处理。菜单导航和开发快捷键使用固定映射。

### 3. 屏幕按钮与谱面打拍的分流

每次按下都会先进入 `_press_screen()`，再按当前 `ScreenMode` 分流：

- `IDLE`：请求展开标题地图。
- `SELECT`：按当前球方位尝试落到相邻地图格。
- `SONGS`：上一页、下一页或选择曲目。
- `CALIBRATION`：采样或调整输入偏移。
- `READY`：按任意普通键、鼠标左键或轻触即可开局，返回和着色器重载快捷键保留各自用途。启动键的按下与松开只用于开局。
- `PLAY`：输入直接交给本地打拍判定。
- `CLEAR`：击打后返回地图。

失败演出结束后，按键或点击可以重试。返回键仍按界面导航处理。

触屏通过 `GetChosen()` 取得命中方块，`block_hit_uv()` 把命中位置换算成街机屏幕的归一化坐标。粒子界面优先处理触点命中的控件。桌面菜单使用固定导航键和确认键操作。

### 4. 本地判定

选曲、重试或继续游玩时，游玩客户端直接建立对局，不等待服务端响应：

```python
screen['start'] = now + START_LEAD
```

客户端按键到达后：

```python
elapsed = now - view.start
grade = self.local_run.update(elapsed, pressed, key, released)
```

`RhythmRun.update()` 使用：

```python
song_time = elapsed + (self.origin - self.input_offset)
error = song_time - arc.target
```

由此计算过早、完美、过晚、多按、长按和失败等结果。

如果没有输入，`GameRenderTickEvent()` 每帧仍会调用一次 `_judge(view, now)`，用于检测漏拍。

### 5. 本地结算与旁观同步

`RhythmRun` 在游玩客户端计算命中、未命中和漏拍；`apply_judgment()` 更新步号、显示等级、分数、检查点与结算状态。失败立即停音，先播放旋转收拢和碰撞爆炸动画，再显示原有失败页；未接入失败音效。检查点保存分数、判定快照和已用检查点次数；通关按 X-Accuracy 的权重计算「精准度」，不改变存档的 X-Score 计分。这些操作都不依赖网络回包。

进入待开始画面、按键开局、实际歌曲时钟建立以及每次有结果的判定之后，`ArcadeClient` 先更新本地画面，再用 `AdrbArcadeAction` 的 `run_state` 消息提交快照。快照包含对局编号、谱面路径、步号、显示等级、错误按键、分数、检查点、当前页面与歌曲经过时间。通关时附带判定统计。每次判定事件随对应快照转发，供旁观端播放文字和触发镜头效果。

服务端确认消息归属当前屏幕占用者，并缓存和转发快照。游玩端成功启动音轨后附上本局开播信号，服务端按对局编号转发一次。同维度、听音范围内的旁观端通过 `AdrbScreenUpdate` 触发同一条音轨。新加入的客户端只收到用于画面同步的缓存状态和经过时间。

## 谱面、判定和画面的同步时钟

`Chart.song_origin(first_step)` 给出本次开局或检查点对应的谱面时刻。客户端 `ScreenPlayback` 保存：

- `start`：客户端本地时间轴上歌曲时间零点的位置。
- `origin`：谱面绝对时间轴进入本地时钟时的偏移。
- 本局的完整音轨 ID 和播放实例。

待开始画面冻结在倒数前。红球停在起始砖，轨道虚线按该段公转方向旋转。音乐和漏拍检测在白名单输入后启动，游玩端以本局音轨提交给音频引擎的时刻建立歌曲时钟。

渲染时：

```python
elapsed = now - self.start if playing else state["elapsed"]
origin = self.origin - input_offset
```

`input_offset` 取本机校准的输入偏移并换算成秒。判定与画面从同一歌曲时钟扣除该偏移。

## 材质、纹理和方块实体

### 1. 实体材质

屏幕主方块在 `src/rp/blocks.json` 中声明客户端实体：

```json
"client_entity": {
    "identifier": "nuoyan:adrb_screen_anchor",
    "hand_model_use_client_entity": false
}
```

实体定义选择材质：

```json
"materials": {
    "default": "adrb_screen"
}
```

材质定义：

```json
"adrb_screen:entity_alphatest": {
    "fragmentShader": "shaders/adrb_screen.fragment"
}
```

几何体是一张覆盖 3×2 格的 48×32 平面。其余五格是 `screen_part`，用于占位、射线命中和拆除，不各自运行一份着色器。

### 2. 三张纹理

渲染控制器按顺序提供：

| GLSL | 实体纹理键 | 文件 | 用途 |
| --- | --- | --- | --- |
| `TEXTURE_0` | `Texture.font_atlas` | `font_atlas.png` | 共用字形，含标题、判定和粒子界面文字 |
| `TEXTURE_1` | `Texture.graphics_atlas` | `graphics_atlas.png` | 地砖图标、地砖纹理和供着色器采样的其他图形 |
| `TEXTURE_2` | `Texture.track_data` | `track_data.png` | 完整轨道哈希数据、开始地图格和砖轮廓距离场 |

标题星空和地图展开时的标题淡出由 `adrb_title.h` 绘制。修改界面静态文字时更新 `texts.py` 并运行 `py -3 -B tools/build_charts.py --song-select-only`。构建脚本使用 TerrarumSansBitmap，以 64×64 像素图格生成字形，每行 16 格，并在 `font_layout.py` 记录每个字符的 UV 和进位。新增着色器图标或纹理时，在 `graphics_atlas.png` 放置图块并在 `adrb_graphics.h` 登记取样坐标。

### 3. 方块实体 uniform

每个屏幕主方块拥有独立的方块实体 uniform 槽位：

```python
SetBlockEntityExtraUniforms(anchor, slot, vec4_values)
```

所以多块街机屏幕可以各自显示不同谱面和不同进度，互不覆盖。

在同一维度中远离屏幕时，Python 会向槽位 1 写 `(0.0, 0.0, 0.0, 0.0)`；着色器在 `session.x >= 0.0` 时 `discard`，避免继续采样和绘制。维度不一致时，客户端停止跟踪该屏幕的方块实体 uniform，不跨维度提交。

## 开发期着色器热重载

调试环境下按 F10 会调用：

```python
client_api.ReloadOneShader("glsl/adrb_screen.fragment")
```

随后把成功或失败状态写入 uniform，并在屏幕底部显示提示。这个入口只在调试模块已加载时启用：

```python
"DEBUG_ENV_SCRIPT.Config" in sys.modules
```

修改 uniform 布局时需要同步更新 Python 和着色器。调整轨道图集布局时还要重载资源包里的数据贴图。

## 修改谱面时必须同步什么

### 只改角度、事件、长按、检查点或镜头

修改谱面 Python 模块后执行：

```powershell
py -3 -B tools/build_charts.py
```

这会重新生成：

- 完整轨道数据贴图。
- `adrb_track_layout.h`。
- 共用字形图集和 UV 索引。
- 音频切片和音效注册。

如果音频切片已经存在且只想刷新棋盘，可执行：

```powershell
py -3 -B tools/build_charts.py --tracks-only
```

### 新增谱面

需要同时：

1. 新建 `src/bp/adrb_scripts/lib/charts/<name>.py` 并导出 `CHART`。
2. 在 `common/worlds.py` 注册显示名和模块路径。
3. 准备原曲音源或用 `audio_segments` 引用已注册的完整音轨。
4. 运行 `tools/build_charts.py`。

不能只把谱面模块放进目录。没有进入 `WORLDS` 的谱面不会出现在选曲列表，也不会进入 `TRACK_PATHS` 和轨道图集。

### 新增 uniform 字段

需要同步修改：

- `ScreenView.frame()` 的元组布局。
- `packing.py` 的打包函数或位域。
- `adrb_screen.fragment` 的解码和消费逻辑。
- 如果新模式复用槽位，还要补 `mode` 分支。

不要尝试把完整轨道数组直接塞进 uniform。完整轨道应继续走 `TEXTURE_2` 数据贴图。

## 一次完整游玩的数据流

1. 玩家使用准星点击屏幕主方块。
2. `ArcadeClient.ClientItemUseOnEvent()` 拦截原版使用并发送 `enter`。
3. 服务端校验正面、距离、占用状态后广播屏幕状态。
4. 客户端进入固定机位，隐藏原版手和 HUD，锁定移动、攻击、聊天等操作。
5. 选曲后，游玩客户端通过 `load_chart` 载入谱面，显示待开始画面并向旁观端同步。
6. 玩家按键后，客户端建立本地歌曲时钟和 `RhythmRun`，发出开局快照供旁观端对时。
7. `GameRenderTickEvent` 每帧处理输入、漏拍和音频。
8. `AdrbRenderFrame` 驱动 `ScreenView.frame()`。
9. 四组 `vec4` 写入方块实体。
10. GLSL 解码模式、镜头、砖号、判定和轨道窗口。
11. GLSL 用曲目编号在 `TEXTURE_2` 查完整轨道并绘制。
12. 游玩客户端就地结算，将判定后的状态用于下一帧。
13. 服务端转发结果，旁观客户端用同步状态渲染相应画面。

# 红与蓝之舞：粒子 UI 设计规范

本文档定义街机粒子 UI 的统一视觉设计语言、主题架构和控件样式约束。所有粒子 UI 样式统一在 `src/bp/adrb_scripts/modules/particle/ui/theme.py` 中维护。

## 设计原则

- **深空暗夜街机 + 红蓝双极对比**：以 768×512 为设计坐标，通过低明度深海蓝灰底板压暗背景星点，用暖象牙白、冷灰蓝与暗板岩灰建立三级信息层次，用红蓝双色承担视觉锚点、错色标题阴影、极性光效与焦点反馈。
- **单一数据源**：所有颜色、字号、文字样式、透明度、控件外观规格和业务语义色均定义在 `ui/theme.py`。`screens/` 与 `widgets/` 均不得自行硬编码 RGB 色值或重复定义同类色板。
- **语义驱动、控件去样式参数**：高层控件接口不对外暴露原始样式参数（RGB 元组、像素字号、阴影开关、渐变数组等），仅接收业务数据或语义标识（如 `TextRole`、`Tone`、`Surface`、`GlowVariant`、`SegmentState`、`compact`），并在内部直接引用 `theme`。

## 语义色板

| 分类 | 常量名 | 8-bit RGB | 用途 |
| --- | --- | --- | --- |
| **文字与中性** | `WHITE` | `(255, 255, 255)` | 纯白高光：错色标题主字、选曲页码、连击高光、离群标记、贴图原色 |
| | `INK` | `(242, 242, 235)` | 主字色（暖象牙白）：一级正文、曲名、主数值、有效样本格 |
| | `MUTED` | `(158, 176, 191)` | 次级字色（冷灰蓝）：作者、单位、状态说明、禁用文字、常规边框 |
| | `DIM` | `(94, 107, 125)` | 弱化字色（暗板岩灰）：BPM、空列表提示、圆环英文副标 |
| **品牌双极** | `RED` | `(255, 59, 77)` | 红星主色：红球极性光效、标题左错色阴影、圆环渐变起点 |
| | `BLUE` | `(61, 173, 255)` | 蓝星主色：蓝球极性光效、标题右错色阴影、圆环渐变终点、默认按钮强调色 |
| | `VIOLET` | `(173, 41, 250)` | 双星交汇紫：指标圆环红→紫→蓝渐变中点 |
| **语义状态** | `SUCCESS` | `(102, 219, 176)` | 成功/完成/青绿：校准完成、已通关徽标、倒数「开始！」、开关开启、平均轴 |
| | `ALERT` | `(255, 112, 125)` | 提示/新曲/珊瑚红：新曲徽标、选曲 Toast 提示、警告闪光 |
| | `FAULT` | `(217, 88, 255)` | 失误/过载/品红：断连残影、结算失误统计、校准过载提示（与着色器 `adrb_judgments.h` 同步） |
| | `RANK_HIGH` | `(128, 189, 235)` | 校准稳定度 S 级高亮蓝 |
| **暗面与边框** | `SURFACE_VOID` | `(11, 14, 22)` | 空封面占位底色 |
| | `SURFACE_FACE` | `(24, 30, 41)` | 键帽与按钮常态底面 |
| | `SURFACE_DISABLED` | `(23, 26, 33)` | 按钮禁用底面 |
| | `SURFACE_SLOT` | `(34, 41, 56)` | 未填充进度格底色 |
| | `TOGGLE_TRACK` | `(51, 71, 82)` | 开关轨道底色 |
| | `BORDER_SUBTLE` | `(38, 46, 64)` | 缩略图细边框 |
| | `BORDER_DISABLED` | `(71, 84, 102)` | 按钮禁用描边 |
| | `KEYCAP_BORDER` | `(101, 114, 135)` | 街机键帽外框 |
| **局内判定** | `JUDGMENT_PERFECT` | `(96, 255, 78)` | 完美（与 `adrb_judgments.h` 严格同源） |
| | `JUDGMENT_SLIGHT` | `(252, 255, 77)` | 稍快 / 稍慢 |
| | `JUDGMENT_FAR` | `(255, 111, 78)` | 太快 / 太慢 |
| | `JUDGMENT_EARLY` | `(255, 0, 0)` | 提前 |
| | `JUDGMENT_MISS` | `FAULT` | 失误 |

## 排版与文字角色

以 768×512 为设计坐标，通过 `TextRole` 统一绑定字号、默认字色与错色阴影（`TITLE_SHADOWS` 为左 `(-2, -1)` `RED` + 右 `(+2, +1)` `BLUE`）：

| `TextRole` | 字号 (px) | 默认字色 | 错色阴影 | 典型用途 |
| --- | ---: | --- | :---: | --- |
| `TITLE` | 40 | `WHITE` | 是 | 页面主标题：暂停、菜单、设置、校准、通关！、世界名 |
| `HEADLINE` | 40 | `INK` | 否 | 无错色主视觉字：局内曲名、准备提示、失败完成度 |
| `SUBTITLE` | 24 | `INK` | 否 | 阶段标题、曲目卡片主标题、空列表标题、校准评级、标准偏移步长 |
| `BODY` | 18 | `INK` | 否 | 普通按钮标签、卡片名称、主上下文、底部说明、紧凑偏移步长 |
| `MUTED` | 18 | `MUTED` | 否 | 作者、状态说明、数据项标签、标准毫秒单位 |
| `DIM` | 18 | `DIM` | 否 | BPM、空列表副提示、圆环英文副标 |
| `CAPTION` | 14 | `MUTED` | 否 | COMBO 角标、紧凑毫秒单位 |
| `COUNTDOWN` | 54 | `INK` | 否 | 例外：倒数数字 `1`–`3` 与「预备」 |
| `COUNTDOWN_START` | 46 | `SUCCESS` | 否 | 例外：倒数「开始！」 |

例外情况补充：开场「红与蓝之舞」主标题沿用着色器 80 px 字号；局内判定字沿用谱面坐标原始尺寸，随镜头缩放。文字空间不足时调整布局或按 `Label` 既有规则截断省略，保持对应层级的字号。

## 状态透明度与控件规范

- **通用透明度**：
  - `DISABLED_ALPHA = 0.38`：禁用菜单卡片图标/文字、禁用翻页按钮。
  - `INACTIVE_ICON_ALPHA = 0.62`：未启用的模式切换图标。
  - `AXIS_ALPHA = 0.75`：校准平均轴虚点；`OVERLOAD_MARK_ALPHA = 0.35`：过载时采样点衰减；`CAPTION_ALPHA = 0.92`：连击角标。
- **按钮与开关（`Button` / `ToggleButton`）**：由 `theme.button_colors(tone, focus, enabled)` 统一计算边框、焦点提亮底面、禁用态和字色；开关滑轨使用 `TOGGLE_TRACK`。
- **街机键帽（`draw_keycap`）**：外框使用 `KEYCAP_BORDER`，键面使用 `KEYCAP_FACE`。
- **指标圆环（`MetricRing`）**：`METRIC_RING_STYLE` 统一提供 `(RED, VIOLET, BLUE)` 渐变与值/标题/副标字色。
- **进度格条（`draw_segment_bar`）**：按 `SegmentState`（`FILLED` / `OUTLIER` / `EMPTY`）查 `SEGMENT_COLORS`。
- **满成绩流光边框（`GlowFrame`）**：由单粒子着色器 `adrb_ui_glow_frame.fragment` 统一绘制底板、极光、双层外晕、1px 光谱边框、四角星芒与星尘；`GlowVariant.PRISM`（100% 满准度虹彩极光）与 `GlowVariant.GOLD`（全连鎏金）的变体编号、滚动速度及前景文字提亮色统一由 `theme.GLOW_FRAMES` 管理。
- **警告闪色**：底部提示闪光字色由 `theme.warning_tint(flash)` 统一插值，不写在动画库内。

## 模块分层与调用约束

- `ui/theme.py` 不得反向依赖 `widgets/`、`screens/`、`atlas.py` 或 `animations.py`。
- `Label` 在构造时按 `role`（及可选语义 `tone`）解析字号、阴影和默认字色；底层绘图原语（`Canvas.image`、`draw_image`、`draw_overlay_image`、`draw_clipped_image`、`draw_panel`）默认 `tint=None`，自动对 `Label` 取 `region.tint`、对图集 `Region` 取 `WHITE`，仅在控件内部或动态特效（如连击冲击波、警告闪色）时显式传入颜色。
- 高层控件（`Label`、`Badge`、`Button`、`ToggleButton`、`CardButton`/`CardPose`、`MetricRing`、`OffsetButton`、`GlowFrame`、`SegmentBar`、`number` 等）对外只接收语义标识或布局/业务参数，不在签名中暴露原始样式值。

# AGENTS.md

本文档适用于 `editor/` 目录下的《红与蓝之舞》谱面编辑器（adrb-editor）。根目录 `AGENTS.md` 中关于模组着色器、图集、uniform 编码与曲目背景演出的约束同样适用。

## 平台与工具链约束

- 编辑器仅在 Windows 平台运行（Rust 2024 + GPUI + Win32 API + WGL）。禁止新增 Linux/macOS 依赖、条件编译（`#[cfg(target_os = ...)]` / `cfg!(target_os = ...)`）或非 Windows 回退分支。
- 所有后台子进程（Python、Cargo、PowerShell 等）必须通过 `CommandExt::creation_flags` 传入 `CREATE_NO_WINDOW`，禁止弹出控制台窗口。
- 编辑器不做系统 Python 自动发现：开发态固定使用 `.venv/Scripts/python.exe`，发布包固定使用 `resources/python/python.exe`。
- 编译与测试统一指定 `--target-dir editor/build`。发布脚本与内置热重载均使用 `--locked`；修改 `editor/Cargo.toml` 后必须同步更新 `editor/Cargo.lock` 并验证 `cargo check --locked`。

## 模块划分

| 路径 | 职责 |
| --- | --- |
| `src/main.rs` | 程序入口、`--register-adofai` 注册、启动资源同步、窗口状态恢复 |
| `src/theme.rs` | 全局色板、缩放比例与单位换算、字体常量、基础绘制原语、内置 SVG 图标库 `Icons` |
| `src/editor.rs` | `Editor` 状态机、事件与快捷键分发、文件操作与异步任务调度 |
| `src/editor/view.rs` | 主界面布局、顶栏/检视器/时间轴视图、通用按钮与 Tooltip |
| `src/editor/code_editor.rs` | JSON / GLSL 多行代码编辑器 |
| `src/editor/text_field.rs` | 单行文本输入控件 |
| `src/editor/titlebar.rs` | Win32 原生标题栏子类化命中测试 |
| `src/editor/metadata_modal.rs` / `build_modal.rs` / `reload.rs` | 工程信息、构建实装与全屏热重载界面 |
| `src/editor/history.rs` / `state.rs` | 无上限撤销/重做栈、窗口位置与最近打开持久化 |
| `src/preview/` | 后台线程 WGL 离屏 OpenGL 3.3 渲染、双 PBO 流式出图、着色器热编与后处理 |
| `src/builder/` | Rust 实现的单项目构建与实装流水线（音频、轨道图集、字体、封面粒子、diff 预览） |
| `src/mcp/` & `src/editor/mcp_api.rs` | 内置 HTTP MCP 服务、工具 Schema、会话持久化与编辑器状态桥接 |
| `src/windows_integration/` | Win32 窗口图标、`.adofai` 文件关联与 OLE 文件拖放 |
| `preview*.py` / `extract_stem_waveforms.py` | 调用模组运行时编译/仿真谱面与 Demucs 分轨波形提取的 Sidecar 脚本 |

新增功能按职责放入对应子模块，不要把独立弹窗或子系统逻辑堆进 `src/editor.rs` 或 `src/editor/view.rs`。

## UI 设计规范与原则

### 视觉基准与克制原则

- 界面风格参考 **Rerun Viewer** 的专业暗色工作台美学：克制、紧凑、高信息密度、扁平清晰。
- **不做多余设计**：只实现明确需要的功能与信息，不擅自添加未要求的操作按钮、冗余说明文案、装饰性背景层或“边框套边框”结构；动画与特效保持简约克制。
- **去除无障碍/选中外框**：不渲染默认无障碍聚焦边框或多余的按钮选中边框。
- **对齐与视觉干净**：严格保持行间距均匀、底边/右边对齐；diff 与扁平容器不加凹凸阴影；列表项的次级图标与统计数（如静音图标、最近打开删除按钮、差异计数）统一右对齐；列表项删除按钮（`X`）仅在鼠标悬停该项时显示。

### 色板与字体

- 颜色统一收口在 `src/theme.rs`，通过 `rgb(...)` 与 `theme::tone(color, alpha)` 使用：
  - **层级底色**：`CANVAS`（`0x080808`，预览/画布）→ `WINDOW`（`0x0d0d0d`，主窗口）→ `CARD`（`0x171717`，卡片/浮层/Tooltip）；
  - **边框与状态**：`BORDER`（`0x272626`）、`DIVIDER`（`0x353434`）、`HOVER`（`0x212121`）、`PRESSED`（`0x454545`）；
  - **文字层级**：`WHITE` > `BRIGHT` > `VALUE` > `TEXT` > `MUTED`；
  - **功能语义色**：`BLUE` / `BLUE_HOVER` / `BLUE_TRACK` / `BLUE_TEXT`（主操作、选中与数值）、`GREEN`（保存成功/MCP 已连接）、`ERROR`（错误/静音/删除）、`CLOSE`（标题栏关闭悬停）、`ORB_RED` / `ORB_BLUE`（品牌双球）。
- 独立深色遮罩（如 `build_modal.rs`、`reload.rs`）若需细分局部暗色或更鲜艳的 diff 删除行红色（`DIFF_DEL_FG = 0xff4d5e`），必须在模块顶部声明具名常量并与整体暗色体系协调，禁止在布局代码中散落魔法数字。
- 字体规范：UI 正文与标签使用 `theme::FONT`（`Segoe UI`）；数值、时间码、BPM、砖号、JSON/GLSL 代码、日志与 diff 使用 `theme::MONO`（`Consolas`），检视器数值项使用 `theme::BLUE_TEXT`。

### 缩放、布局与通用控件

- 全局缩放比例为 `theme::UI_SCALE = 1.2`。所有尺寸、间距、字号与图标大小必须经 `theme::ui(...)` 或 `theme::scaled(...)` 计算，圆角使用 `px(theme::RADIUS)` 或紧凑控件的 `ui(4.0)`，禁止混用未缩放的裸 `px(...)`。
- 字号层级：正文 `ui(12.5)`（行高 `ui(18.0)`）、表单与标签 `ui(12.0)`、Tooltip `ui(11.5)`、区块标题（eyebrow）`ui(11.0)` + `FontWeight::MEDIUM` + `MUTED`。
- 图标统一注册在 `src/theme.rs` 的 `Icons`（`viewBox="0 0 16 16"`，线框 `stroke-width="1.4"`，实心 `fill="white"`），通过 `theme::icon(name, size, color)` 渲染，禁止散落内联 SVG。
- 按钮与控件约定：
  - 常规工具栏操作统一使用**纯图标按钮**（不带文字）并按功能分组；仅“构建”使用主按钮样式（`ButtonStyle::Primary` + 扳手图标 `build` + 文字）；
  - 所有图标按钮必须提供 `tooltip(label, shortcut)`；

### 对话框、输入与快捷键

- **所有模态对话框与浮层必须吞噬鼠标与键盘事件**：滚轮不得缩放底层谱面，点击不得穿透触发底层按钮，快捷键不得穿透触发全局播放或编辑。
- 模态对话框尺寸必须随窗口尺寸自适应（全屏下不可显得过小），同类选择器（如“世界”悬浮下拉框 + 右侧添加按钮）在工程信息与构建对话框中保持完全一致的命名与交互，不在下拉框右侧重复展示内部 ID。
- 所有文本输入框（`TextField` / `CodeEditor`）必须支持完整的文字选中、光标移动与剪贴板操作。

## 渲染与构建约束

- 实时预览必须直接调用模组真实 GLSL 着色器（`src/rp/shaders/glsl/`）与 Python 模组运行时（`editor/preview.py`），不得在编辑器源码中拷贝或分叉一份独立游戏逻辑；OpenGL 渲染严格局限在后台 `preview` 线程，通过双 PBO 异步回读交付 `Arc<RenderImage>`。
- 每次构建**只处理当前项目对应资源**，不对其他曲目做全量校验；内嵌封面导出到 `song_cover/` 时统一使用英文标识，封面粒子仅维护当前项目；


## 内置 MCP 服务约束

- MCP 服务直接内置于主程序并随启动自动运行，不拆分为独立可执行文件。
- 增改 MCP 工具时，必须同步更新 `src/mcp/schema.rs`、`src/mcp/ops.rs`、`src/mcp/bridge.rs` 与 `src/editor/mcp_api.rs`，并确保与撤销栈、JSON 面板及实时预览一致。

## 发布、资源同步与缓存

- 新增或移动编辑器运行依赖的脚本、着色器、图集路径时，必须同步更新 `src/resources.rs`（`STATIC_PATHS` / `MOD_PY_ROOTS`）、`editor/release.cmd` 与 `src/editor/reload.rs`。
- `release.cmd` 为快速发布脚本（不重打 Python 环境），`release_py.cmd` 用于更新内嵌 `resources/python/`。
- 运行时缓存（`state.json`、`mcp_sessions.json`、着色器二进制缓存、音频/分轨缓存）统一放在可执行文件同级 `cache/` 目录，发布与重载临时目录放在仓库 `.tmp/` 下。

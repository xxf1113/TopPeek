# TopPeek 项目交接文档

> 基线：`v1.3.9`（标签 `v1.3.9`），新增后台串行预加载全部站点、交互插队与代次清理（见 8.7）
>
> 整理日期：2026-12-19
>
> 适用范围：Windows 10/11 x64，纯 Rust + 原生 Win32 + GDI/GDI+ + DWM

本文面向后续接手开发、修复和发布 TopPeek 的人员。它记录当前实现、关键不变量、已验证问题的根因以及操作方法。具体功能说明以 [README.md](README.md) 为准，版本变化以 [CHANGELOG.md](CHANGELOG.md) 为准。

## 1. 项目定位与当前基线

TopPeek 是一个贴靠屏幕顶部的 Edge 站点面板。鼠标移入顶部热区后，程序把托管的 Edge `--app` 窗口以动画方式带到屏幕中央；鼠标移出、前台切换到其他应用或进入全屏时，面板会自动收回。项目保留 Edge 登录态，同时用独立窗口提供站点切换、刷新、固定、调宽、拖放和主题等功能。

当前最新发布为 `v1.3.9`：启动后由后台串行队列静默预加载所有站点（屏外创建、捕获即隐藏、300ms 错峰），用户呼出或切站时高优先级插队/升级，站点增删重排重载用代次号丢弃过期窗口（见 8.7）。`v1.3.7` 首次引入该队列；`v1.3.8` 针对 Edge 忽略屏外坐标的情况在捕获瞬间即隐藏窗口；`v1.3.9` 将窗口探测轮询收紧到 5ms，把可见到隐藏的间隔压到一帧以内。`v1.3.6` 新增顶栏齿轮设置按钮与托盘「设置...」入口，可录制、检测冲突并即时生效全局显隐热键（见 8.6）。`v1.3.5` 则在 `v1.3.4` 基础上把应用图标改为用户提供的黑白线稿风（白底圆角方块、墨色顶条与面板卡片、浅灰投影），并让托盘图标直接复用 EXE 内嵌图标资源。`v1.3.4` 则在 `v1.3.3` 基础上把可执行文件更名为 `TopPeek.exe`、内嵌图标与版本信息，并把仓库内 `config.ini` 调优为个人常用布局（高度 `76%`、宽度 `56%`、居中、热区 `22–78%`、七个站点、`ToggleHotkey` 留空）。最后一处只改仓库里跟踪的本地配置示例，`src/config.rs` 内嵌的新用户默认值仍是 `72% / 55% / Ctrl+Alt+Space / Muse、ChatGPT、Gemini`。各版本的 CI 资产大小与校验值以对应发布页的 `SHA256SUMS.txt` 为准。

上一公开基线（更名前）为 `v1.3.3`：

- 仓库：<https://github.com/xxf1113/TopPeek>
- 发布页：<https://github.com/xxf1113/TopPeek/releases/tag/v1.3.3>
- 标签提交：`380585e51531c491218809ceaa430c46667b7d87`
- 当前自动化测试：`31 passed`
- CI 生成的 `TopHoverPanel.exe`：603,136 字节
- EXE SHA-256：`b7926c67a090ac66de2262b93d2fa860c00a9aca3e1bda2b38e314b841405f54`
- CI 生成的 `TopPeek-v1.3.3-windows-x64.zip`：296,930 字节
- ZIP SHA-256：`0828a7b1ad8cfb0e97d1698b4fabb23c28c7ff93bedca5d3856a828346a6e6f8`

Release ZIP 内含 `TopHoverPanel.exe` 和 `README.md`。GitHub Release 另附 `SHA256SUMS.txt`。

> 命名说明：以上是更名前已发布的 `v1.3.3` 资产。自 `v1.3.4` 起可执行文件已更名为 `TopPeek.exe`（见 9.3），后续 CI 产出的文件名以 `TopPeek.exe` 为准，体积、哈希也因图标和版本信息资源而增加。

工程依赖只有 `windows-sys = "0.59"` 与 `windows = "0.58"`。Release 使用 `opt-level = "z"`、LTO、单代码生成单元、`panic = "abort"` 和符号剥离，CI 通过静态 CRT 编译出单文件 EXE，体积控制目标是小于 1 MB。

### 交接时先看什么

1. 阅读 [README.md](README.md) 的安装和配置说明。
2. 浏览 [CHANGELOG.md](CHANGELOG.md)，确认目标版本已经包含哪些修复。
3. 阅读本文第 6 至第 9 节，理解窗口协作、焦点判断、动画交接和输入钩子。
4. 修改后执行本文第 11 节的静态检查、测试和手工验收。
5. 只有收到明确发布要求时，才执行版本号、标签、推送和 Release 操作。

## 2. 仓库、工作区与产物

当前开发仓库位于：

```text
C:\Users\Administrator\Documents\Codex\2026-12-08\files-pasted-by-the-user-toppeek\work\toppeek-delivery
```

常用位置如下：

| 路径 | 用途 |
|---|---|
| `src/` | 全部 Rust 源码 |
| `assets/site-icons/` | 切换器内嵌的站点图标 |
| `assets/app.ico`、`build.rs` | 可执行文件图标及其嵌入逻辑；ICO 由 `tools/make_app_icon.py` 生成 |
| `config.ini` | 本地配置；仓库跟踪了默认示例，本地运行经常把它改成个人站点布局 |
| `target/release/TopPeek.exe` | 本地编译产物 |
| `Cargo.toml`、`Cargo.lock` | 包版本与锁定依赖；发布时两处版本需要同步 |
| `.github/workflows/release.yml` | 标签构建、校验和与 GitHub Release 发布 |
| `README.md`、`README.en.md` | 中文和英文用户文档 |

`config.ini` 是高风险工作区文件。开发者本机的站点和窗口尺寸经常与仓库默认值不同。提交前按明确路径暂存文件，避免使用会把个人配置一并加入的笼统暂存命令。`TopPeek.exe`、ZIP 和校验文件属于发布产物，不提交到源码仓库。

## 3. 源码模块地图

项目规模不大，但窗口、焦点、动画和输入逻辑高度耦合。可按下面的职责边界定位问题。

| 文件 | 核心职责 | 修改时的关注点 |
|---|---|---|
| `src/main.rs` | 程序入口、单实例、消息循环、`AppState`、面板状态机、拖拽和调宽、键盘与前台钩子、托盘消息、站点生命周期、后台启动队列与代次 | 最主要的调度中心。改动常会同时影响焦点、动画、钩子和配置 |
| `src/config.rs` | INI 默认值、解析、裁剪、保注释写回、站点规范化、URL 名称推断、热键解析、旧默认迁移 | 保持字段兼容，写回不能破坏用户注释和未知配置 |
| `src/tabbar.rs` | 顶栏窗口、GDI+ 分段胶囊、按钮矢量图标、标签重排、左右边缘调宽、拖动区和 Tooltip | 绘制、命中测试、鼠标捕获和控制器消息应一起检查 |
| `src/tab_switcher.rs` | 长按 Tab 的三列站点切换器、自适应布局、方向键与鼠标选择、双缓冲、品牌图标匹配 | 布局、按键状态和销毁清理容易出回归 |
| `src/hotzone_editor.rs` | 顶部触发区可视化编辑器、拖拽和划选、高度微调、预设 | 编辑器的几何值最终写入 `HotZone*` 配置 |
| `src/animator.rs` | 屏幕快照、动画代理窗口、Pop/Slide/Reveal、真实窗口唤醒和快速反向动画 | 处理 GDI 资源、全透明层、唤醒阈值和窗口交接 |
| `src/edge.rs` | Edge 探测、启动、窗口捕获、圆角边框、尺寸、Z 序、VSync、刷新和关闭；可在线程内执行的 `spawn_and_find_app_window` 与屏外启动参数 | Edge 启动参数、进程与窗口映射、窗口样式集中在这里 |
| `src/dialog.rs` | 原生站点新增和编辑弹窗、主题适配、键盘导航 | 弹窗属于模态输入阶段，会暂停自动聚焦和自动收起 |
| `src/settings_dialog.rs` | 原生设置弹窗、自绘热键录制框、冲突探测回调、恢复默认/清除 | 录制态要直接路由键盘消息并吞掉 `WM_SYSCHAR`，否则 Alt 组合会被对话框管理器吃掉 |
| `src/tray.rs` | 自绘托盘图标、系统托盘菜单、宽度和位置菜单 | 菜单命令应回到控制器统一处理 |
| `src/monitor.rs` | 主显示器信息、DIP 换算、工作区、触发区和面板几何、全屏判断、缓动 | 坐标错误通常先核对这里，区分物理像素和 DIP |
| `src/focus.rs` | 强制把窗口带到前台并验证结果、UI Automation 异步聚焦网页输入框 | 必须检查 `GetForegroundWindow()` 的实际结果，不能只看 API 返回 |

`main.rs` 是当前最集中的维护风险点。后续如有必要，可以沿“输入钩子”“站点与 Edge 生命周期”“面板状态机”拆分，但应把重构和功能修复分开提交，并用实机行为验证边界。

## 4. 运行架构与窗口职责

程序围绕一个隐藏的 Controller 窗口协调多个可见窗口。

| 窗口 | 生命周期与样式 | 职责 |
|---|---|---|
| `TopHoverPanelController` | 隐藏消息窗口，随程序运行 | 持有 `AppState`，接收定时器、托盘、热键、顶栏、切换器和钩子转发的消息 |
| `TabBar` | 顶层、`WS_EX_NOACTIVATE`、双缓冲 | 显示站点胶囊和工具按钮，接收点击、拖动、边缘调宽和重排 |
| `TabSwitcher` | 顶层、`WS_EX_TOOLWINDOW`、`WS_EX_NOACTIVATE`、DWM 圆角 | 长按 Tab 时显示站点网格，不抢走当前键盘焦点 |
| `AnimProxy` | 顶层、不可交互的分层快照窗口 | 动画期间遮住尚未准备好的真实页面，进度越过唤醒阈值后交接 |
| 托管的 Edge 页面 | 独立 Edge `--app` 窗口，按站点保存 HWND | 承载网页并复用用户 Edge 登录态 |
| 托盘、热键及按需事件钩子 | 随程序运行，钩子按状态装卸 | 提供外部入口和全局按键拦截 |

顶栏和应用页面是两个独立 HWND。顶栏空白区域不能简单设为 `HTCAPTION`，否则 Windows 只会移动顶栏，页面不会跟随。拖动由控制器统一维护 `ActiveDrag`，主动同时移动顶栏和页面。

## 5. 面板状态与运行数据

### 5.1 `PanelState`

面板状态机定义在 `src/main.rs`：

| 状态 | 含义 |
|---|---|
| `Hidden` | 面板和页面已收起 |
| `Showing` | 正在从顶部或热区快照转换到中央面板 |
| `Shown` | 页面已经展开，可进行站点、焦点和鼠标操作 |
| `Switching` | 正在执行同面板内的站点切换动画 |
| `Hiding` | 正在把页面收回顶部并进入隐藏状态 |

`Showing` 保存起始时间、初始动画进度、起始 Y 坐标和相关标志。`Hiding` 保存反向动画信息，使快速重新打开时能从当前进度继续。

### 5.2 `AppState` 关键字段

`AppState` 按职责保存以下数据：

- 站点数据：每个站点的 HWND、最近快照和导航 URL。
- 选择与切换：`active_site`、`pinned`、`paused`。
- 动画与几何：`panel_state`、`current_top_y`、`anim_progress`、`active_drag`。
- 鼠标停留：`hot_since`、`away_since`、`hot_rearm_required`。
- 焦点：`edge_focused_since`、`focus_lost_since`、`focus_acquired_since_show`。
- 输入与模态状态：`tab_bar`、`tab_switcher`、`modal_open`、标签重排状态。
- 窗口与托盘：`anim_proxy`、`tray`。
- 站点创建和外部改动：`spawning`、`external_resize_dirty`。

这些字段之间存在时序约束。例如，只有本次展示已经连续稳定取得 Edge 焦点，失焦才会触发隐藏；触发焦点失焦隐藏后，鼠标还留在热区时不能立即再次打开。

## 6. 定时器、消息与状态同步

### 6.1 定时器和时间常量

| 常量 | 当前值 | 用途 |
|---|---:|---|
| `POLL_INTERVAL_MS` | 50 ms | 控制器轮询鼠标、焦点、全屏和几何变化 |
| `TAB_HOLD_DELAY_MS` | 180 ms | 区分短按和长按 Tab |
| `FOCUS_STABLE_MS` | 300 ms | 判定 Edge 已稳定取得前台 |
| `TIMER_POLL` | 1 | 周期轮询定时器 |
| `TIMER_PRELOAD` | 3 | 延迟预加载 |
| `TIMER_TAB_HOLD` | 4 | 长按 Tab 超时 |
| `TIMER_PRELOAD_NEXT` | 5 | 后台预加载相邻站点 300ms 错峰 |

### 6.2 钩子转发的消息

从键盘和前台钩子发往控制器的主要自定义消息为：

| 消息 | 含义 |
|---|---|
| `WM_APP_FOREGROUND_CHANGED` | 前台窗口发生变化 |
| `WM_APP_TAB_HOLD_DOWN` | 首次按下 Tab，开始长按计时 |
| `WM_APP_TAB_HOLD_UP` | Tab 已释放 |
| `WM_APP_SWITCHER_NAV` | 切换器内方向移动 |
| `WM_APP_SWITCHER_CANCEL` | Esc 取消切换器 |
| `WM_APP_SPAWN_DONE` | 后台启动线程完成，携带 request_id 与原始 HWND（`WM_APP + 35`，因 33 已被 `WM_APP_SWITCHER_NAV` 占用） |

Hook 回调运行在输入链路的短临界区。它应只做必要的按键判定、原子状态更新和消息投递，不能在其中绘制窗口或执行长时间任务。

### 6.3 顶栏发往控制器的消息

顶栏窗口通过消息请求控制器执行动作，包括：

- `WM_TAB_SWITCH_SITE`
- `WM_TAB_REFRESH`
- `WM_TAB_TOGGLE_PIN`
- `WM_TAB_HIDE_NOW`
- `WM_TAB_NARROW`
- `WM_TAB_WIDEN`
- `WM_TAB_BEGIN_DRAG`，参数 0 表示移动，1 表示左缘调宽，2 表示右缘调宽
- `WM_TAB_BEGIN_REORDER`
- `WM_TAB_CONTEXT_MENU`
- `WM_TAB_OPEN_SETTINGS`（`WM_APP + 26`），打开设置弹窗

所有可见窗口共享的状态变化都应回到 Controller 执行，避免顶栏、切换器、动画代理和 `AppState` 各自推断状态。

## 7. 主要交互状态流

### 7.1 弹出面板

1. 轮询判断顶部热区条件、鼠标停留时长和重新触发许可。
2. 装入目标站点配置和已有 Edge 页面，按需创建或恢复页面。
3. 获取屏幕或站点快照，创建或复用动画代理。
4. 初始化 `PanelState::Showing` 和当前几何。
5. 开始弹出动画，同时尝试把真实 Edge 窗口带到前台并聚焦网页。
6. 聚焦 API 成功后还要用 `GetForegroundWindow()` 验证。
7. 若展开动作未能稳定聚焦 Edge，则保留真实页面的 TopMost 兜底，确保页面可见。
8. 动画越过唤醒阈值后显示真实页面，撤下代理并更新顶栏位置。

频繁弹出失败的问题通常同时涉及三层：真实窗口是否被显示、焦点是否真的到达目标 HWND、代理在何时退出。排查时应分别观察 `PanelState`、真实窗口可见性和系统前台窗口，不能仅凭截图判断页面已获得焦点。

### 7.2 自动收起

自动隐藏有多类来源：

- 鼠标离开面板超过 `HideDelayMs`。
- 本次展示已稳定获得 Edge 焦点，随后前台切到其他应用。
- `PauseOnFullscreen=1` 且检测到其他应用进入全屏。
- 用户从顶栏主动隐藏。
- 程序退出或配置、设备状态触发清理。

以下状态会暂停自动收起或禁止自动抢占：

- `pinned`
- 面板拖动
- 标签重排
- 鼠标左键仍处于按下状态
- 模态编辑框打开
- 长按 Tab 切换器展开

鼠标从热区移向中央页面时还有一段宽限。显示初段尚未真正进入面板的情况下，允许鼠标在约 1200 ms 的移动窗口内到达页面。

`KeepOpenWhenFocused=0` 时，普通鼠标移出规则仍然生效。把它设为 1 后，Edge 稳定持有焦点时可以根据该配置保持面板。

### 7.3 焦点规则与 Obsidian 循环修复

`v1.3.2` 修复了从 Obsidian 触发后反复弹出、收回以及只剩透明层的问题。

已验证的故障过程如下：

1. Obsidian 使用 `Chrome_WidgetWin_1` 类窗口和自定义标题栏。
2. 从 Obsidian 触发 TopPeek 时，Edge 和 Obsidian 会在短时间内来回竞争前台。
3. 旧逻辑只要瞬时看到 Edge 在前台，就认为聚焦成功，并把 Edge 移出 TopMost。
4. 前台随即回到 Obsidian，TopPeek 按失焦逻辑收起真实页面。
5. 鼠标仍在热区，轮询又发起展示，循环由此形成。动画代理或顶栏可以留在屏幕上，看起来像透明面板。

当前实现采用更严格的判定：

1. 展示开始时调用 `focus::force_foreground_window(hwnd)`。
2. 函数以 `GetForegroundWindow() == hwnd` 确认是否真正成功。
3. 初次聚焦失败时，对真实 Edge 页面启用 TopMost，先保证内容稳定可见。
4. 前台事件只记录 `edge_focused_since`，不会立刻取消页面的 TopMost。
5. Edge 连续保持前台至少 `FOCUS_STABLE_MS`，即 300 ms 后，才设置 `focus_acquired_since_show=true` 并撤销 TopMost。
6. 只有本次展示已经确认稳定获得焦点，后续失焦才允许自动收起。
7. 因失焦开始收起时设置 `hot_rearm_required=true`。鼠标仍留在热区期间禁止再次打开，离开热区后才恢复触发资格。

## 8. 关键功能实现

### 8.1 短按与长按 Tab

Tab 功能依赖键盘低级钩子和控制器定时器配合。钩子明确忽略注入事件中的 `LLKHF_INJECTED`，因此用程序注入按键的自动化测试不会经过这条逻辑，必须进行人工键盘验收。

触发前提包括：

- `ENABLE_TAB_CYCLE` 已开启。
- 面板可见或鼠标位于 TopBar。
- 当前 Tab 没有 Alt 或 Win 修饰。

处理流程如下：

1. 首次 `WM_KEYDOWN` 通过 `TAB_IS_HELD.swap(true)` 去重，吞掉按键并忽略系统连发，启动 180 ms 的 `TIMER_TAB_HOLD`。
2. 180 ms 内收到 `WM_KEYUP`，取消定时器，执行原来的 `cycle_site(forward)` 单步切站。
3. 超时仍未释放，显示 `TabSwitcher`。初始高亮是下一站，按住 Shift 时取上一站。
4. 松开 Tab 时确认当前高亮。
5. 方向键移动高亮；数字 `1` 至 `9` 直接选择；Enter 确认；Esc 只取消选择，面板保持展开。
6. 鼠标悬停改变高亮，左键点击直接确认。

使用 `TAB_HOLD_DONE` 一类状态防止释放 Tab 时重复确认。`TAB_IS_HELD`、`TAB_SWITCHER_OPEN` 和控制器内的实际窗口状态必须在异常路径中一起复位。面板收起、配置重载、主题切换、模态框打开、显示设置变化和程序退出都要执行清理，避免按键被永久吞掉或切换器残留。

切换器默认三列。站点不超过两个时使用两列；可用宽度不足以让每格达到 72 DIP 时也降为两列。布局使用 12 DIP 外内边距、8 DIP 间距和 76 DIP 磁贴高度。非满行的方向导航要钳位到最后一个合法列，防止越过 `sites.len()`。

### 8.2 动画与代理交接

`src/animator.rs` 用屏幕位图保存站点快照。`SiteSnapshot` 在释放时清理位图资源。动画代理不接收鼠标输入，也不显示 DWM 外阴影，负责在真实页面准备好之前维持视觉连续性。

当前动画参数：

| 样式 | 位移或表现 | 真实窗口唤醒阈值 |
|---|---|---:|
| `Pop` | 20 DIP 位移、透明度变化 | 0.9 |
| `Slide` | 24 DIP 位移、透明度变化 | 0.9 |
| `Reveal` | 高度卷帘 | 0.85 |

弹出动画在前约 0.8 的进度内逐步达到全不透明。收起使用与弹出不同的缓动。代理持续以 `DwmFlush()` 对齐显示刷新。

动画交接顺序是：代理遮住冷页面；动画进度越过阈值；唤醒真实 Edge 窗口；代理退出；顶栏与页面最终几何对齐。快速反向操作会从代理当前进度继续，不能无条件重新从 0 开始。

没有有效快照时，冷启动路径要让真实窗口至少部分露出屏幕，避免 Chromium 把完全遮挡的窗口视为无需绘制。修改动画时，应分别检查已有页面、首次创建页面、快速反向和暗色桌面四类场景。

### 8.3 拖动、调宽、调高与重排

顶栏空白拖动、左右边缘调宽、底部或高度调节以及标签重排都由控制器统一维护。鼠标捕获期间，消息参数中的坐标必须按有符号 16 位整数解析，不能直接当成永远非负的坐标。

鼠标调节左右宽度时，组件需要同时处理以下约束：

- 记录拖拽开始状态，直到 `WM_LBUTTONUP` 或捕获丢失才退出。
- 拖动期间暂停鼠标移出和焦点自动收起。
- 顶栏与真实页面保持同一组目标几何。
- 动画代理、标签命中区和后续宽度限制使用更新后的尺寸。
- 松开后把宽度和位置写回 INI。

这类交互必须使用真实的鼠标按键按住与移动路径验收。仅调用“高亮选中”或发送一次点击消息，无法覆盖半秒移动过程中是否自动收起。

### 8.4 全屏应用

`PauseOnFullscreen=1` 时，检测到需要避让的全屏应用后，应同时隐藏真实页面、顶栏和动画代理。只关闭动画代理或只把 Edge 移出前台都会留下顶部残影。

全屏判断不能把普通最大化窗口、普通全屏宽窗口或 Obsidian 的自定义标题栏一概视为全屏。几何判断应结合显示器边界、窗口样式和当前前台窗口。显示设置变化后需要重新读取显示器与 DPI 数据。

### 8.5 主题、模态框和配置重载

主题切换会影响 GDI+ 颜色、顶栏按钮和切换器磁贴。颜色值同时存在两种字节顺序：

- GDI+ `Color` 使用 `0xAARRGGBB`。
- GDI 画刷、文本颜色和 DWM 边框颜色通常使用 `0x00BBGGRR`。

切换主题前先关闭临时浮层并清理按键状态，再刷新窗口和托盘，避免旧主题窗口在动画或模态阶段重新出现。配置编辑框打开期间保持模态状态，暂停自动收放和全局键盘接管。保存后重新解析站点、热键、几何和动画设置，并把控制器向各窗口同步。

### 8.6 设置窗口与热键录制

`v1.3.6` 起顶栏右侧新增 28×28 DIP 齿轮按钮（`HitTarget::Settings`，位于刷新左侧，消息 `WM_TAB_OPEN_SETTINGS`），托盘菜单也有同名入口，两者都调用 `AppState::open_settings_dialog()`。

- 弹窗是独立原生模态窗（`src/settings_dialog.rs`），复用站点弹窗的 DWM 圆角、双主题、DPI 缩放与独立消息循环；打开前关闭切换器、卸载键盘钩子并置 `modal_open`，避免录制期间面板自动收起或 Tab/Esc 被低级钩子截走。
- 录制框是自绘子窗口 `TopHoverPanelHotkeyBox`，不是只读 EDIT。点击进入录制态后，模态消息循环把 `WM_KEYDOWN` / `WM_SYSKEYDOWN` / `WM_SYSCHAR` 等直接投递给录制框；否则 `IsDialogMessageW` 会把 Alt 组合当作菜单输入吞掉。`WM_SYSCHAR` 必须返回 0，否则 Alt+Space 一类组合会发出系统提示音。
- 键名映射用 `config::hotkey_from_vk`（与 `parse_hotkey` 互逆），合法性用 `is_valid_global_hotkey`：拒绝纯修饰键、裸字母/数字/Space、Alt+F4、Ctrl+Alt+Del、Win+L，允许带 Ctrl/Alt/Win 的组合和单独 F1–F12。
- 打开前先 `UnregisterHotKey`，保存时用闭包 `RegisterHotKey` 试注册再立即注销来探测冲突；被占用时保留弹窗并红字提示，成功或清空后以保注释方式写回 `ToggleHotkey`（空串表示禁用）并重新注册。
- 热键工具函数有单元测试覆盖往返解析与保留组合。合成键盘注入（`keybd_event`）的消息顺序不可靠，Alt 组合与冲突提示仍需真实键盘/真实占用场景验收。

### 8.7 后台串行预加载、插队与代次

`v1.3.7` 起站点窗口不再在 UI 线程同步创建，而是由后台串行队列预热：

- `spawn_and_find_app_window` 在 `std::thread` 里拉起 Edge 并 diff 窗口句柄，只接受纯整数句柄，不碰 `AppState`。后台预热追加 `--window-position=-32000,-32000` 屏外创建；但 Edge 在已有浏览器进程下可能忽略该参数并以最大化尺寸出现，所以工作线程首次扫描不等待、之后每 5ms 轮询一次（8 秒超时），捕获到新窗口的同一轮立即 `ShowWindow(SW_HIDE)`，再通过 `WM_APP_SPAWN_DONE`（携带 request_id 与原句柄）回主线程。主线程的 `prepare_panel_window` 先隐藏，并在隐藏状态下清除 `WS_MAXIMIZE` / `WS_MINIMIZE` 样式位（Edge 可能以最大化尺寸创建窗口），随后 `position_edge_window` 将窗口归位到顶部隐藏坐标；全程不会为了取消最大化而重新显示窗口。
- `spawn_queue: VecDeque<SpawnJob>` 同一时刻只允许一个 `active_spawn`，保证 `snapshot_edge_windows` 前后 diff 唯一。对同一站点最多一个排队项：`Interactive` 请求插到队首并覆盖旧 `Preload`；若该站点正在 `active_spawn` 则直接把其优先级升级为 `Interactive`。`Preload` 依次排在队尾，相邻间隔由 `TIMER_PRELOAD_NEXT`（300ms）错峰。
- `site_generation` 在新增、编辑 URL、删除、重排、重载配置时递增并清空旧队列（重排/增删后会为缺窗口的站点重新入队）。回调发现代次/URL 不匹配或正在退出时，直接 `close_edge_window` 新窗口，不存入槽位。拖拽重排中 `move_site_item` 每次移动都会递增代次，旧队列作废并重新入队。
- 交互请求（呼出面板、切站、刷新/编辑/删除后的目标站点）先查槽位；未就绪就入队并返回，`handle_spawn_done` 调 `on_interactive_window_ready`：面板隐藏时重新走 `start_slide_in`，面板可见时由 `present_site_window` 接续代理动画或直接展示。等待期间 `poll` 通过 `has_pending_interactive` 保留面板，不会因活动槽位尚空而提前清理。
- 后台预热完成时若面板处于 `Hidden` 且新 Edge 窗口抢走了前台，会用启动前的 `prev_foreground` 恢复用户窗口焦点。
- `shutdown_cleanup` 置 `shutting_down`、清空队列、销毁 `TIMER_PRELOAD_NEXT`，对在途任务置取消标记并 `join` 工作线程（取消时发现的新窗口立即关闭，晚存结果也由主线程关闭），最后关闭所有已托管站点窗口。
- 配置 `[Behavior] PreloadAllSites` 默认 `1`：预热全部站点；设为 `0` 时回退 `PreloadDefaultSite` 行为仅预热首站。设置弹窗的「启动时预加载所有站点」复选框保存后写回该项，关闭时仅丢弃尚未开始的队列任务，已在途的预热让其完成。
- 单测覆盖 `app_window_args` 屏外参数、`PreloadAllSites` 解析，以及队列去重/插队/升级/代次过滤（`queue_spawn_job`、`pop_runnable_spawn`）。

## 9. 配置、站点与图标

默认配置文件是与 EXE 同目录的 `config.ini`。当前主要默认值为：

| 配置项 | 默认值 | 说明 |
|---|---|---|
| `Height` | `72%` | 面板高度 |
| `Width` | `55%` | 面板宽度 |
| `PosX` | `Center` | 水平居中 |
| `TitleBarCropDip` | `36` | 裁掉 Edge 标题栏的 DIP 高度 |
| `TabBarHeightDip` | `40` | 顶栏高度 |
| `Theme` | `light` | 支持 `light` 与 `dark` |
| `HotZonePx` | `2` | 主屏顶部触发厚度 |
| `HotZoneStartPct` | `75` | 热区水平起点 |
| `HotZoneEndPct` | `100` | 热区水平终点 |
| `ShowDelayMs` | `200` | 鼠标停留后弹出延迟 |
| `HideDelayMs` | `120` | 鼠标离开后隐藏延迟 |
| `AnimDurationMs` | `160` | 动画时长 |
| `AnimStyle` | `Pop` | 支持 `Pop`、`Slide`、`Reveal` |
| `BottomTolerancePx` | `8` | 底部位置容差 |
| `PauseOnFullscreen` | `1` | 进入全屏时暂停并隐藏 |
| `ToggleHotkey` | `Ctrl+Alt+Space` | 手动切换快捷键 |
| `KeepOpenWhenFocused` | `0` | Edge 聚焦时是否覆盖普通移出隐藏规则 |
| `PreloadDefaultSite` | `1` | 启动时预加载默认站点 |
| `AutoFocusOnShow` | `1` | 展示后聚焦网页 |
| `EdgePath` | 空 | 空值表示自动探测 |
| `EdgeProfile` | 空 | 空值表示默认 profile |

默认站点为 Muse、ChatGPT、Gemini。

配置加载会迁移一组很旧的默认值：仅当用户仍使用旧组合 `HideDelayMs=300` 且 `AnimDurationMs=220` 时，迁移为当前的 `120/160`。自定义设置应保留。新增字段时沿用“缺省值可用、旧配置可读、未知项不主动破坏”的策略，不要每改一个默认值就覆盖用户现有设置。

写回配置时保持 INI 注释和原布局。站点名称可从 URL 推断时使用现有规范化规则，但最终名称和 URL 以用户保存的配置为准。热键解析结果要与展示字符串一致。

### 9.1 内嵌站点图标

`assets/site-icons/*.bgra` 每张都是 64×64、32 位 BGRA，原始文件大小固定为 16,384 字节。当前内嵌七种图标：

- Muse
- Gemini
- ChatGPT
- DeepSeek
- Telegram
- Todoist
- LiteMonitor

匹配发生在 `tab_switcher.rs`，规则基于站点名称和域名标签：

- Telegram：名称或域名标签含 `telegram`，或者域名为 `t.me`。
- Gemini：名称或域名标签为 `gemini`。
- ChatGPT：名称或域名标签为 `chatgpt`，或域名标签为 `openai`。
- DeepSeek、Muse、Todoist：按对应名称或域名标签匹配。
- LiteMonitor：名称包含 `litemonitor` 或 `lite monitor`。

未知站点使用稳定哈希调色板和首字符徽章。首字符必须通过 UTF-8 的 `chars().next()` 获取，不能直接按字节切字符串。配色映射应保持确定性，避免同一站在两次打开时换色。

增加一个图标的完整事项包括：准备 64×64 BGRA 文件，加入项目资产，在匹配逻辑中注册名称与域名规则，扩展现有单元测试，检查浅色和深色背景上的对比度，再做 Release 体积检查。不要从网络在运行时下载图标，这会引入网络、缓存和许可证问题。

### 9.2 可执行文件图标

可执行文件（当前名 `TopPeek.exe`，更名前为 `TopHoverPanel.exe`）过去没有任何 PE 图标资源，资源管理器和快捷方式只能显示 Windows 通用程序图标。现在：

- `assets/app.ico` 为多尺寸 ICO（16、20、24、32、40、48、64、128、256 px）。16–64 px 以 32 位 DIB 存储，128/256 px 以 PNG 存储。
- 画面自 `v1.3.5` 起为用户提供的黑白线稿风：白底圆角方块配 `#1A1A1A` 描边，内部是顶部触发条胶囊、带浅灰投影（`#D6D6D8`，相对卡片右移 3.6%、下移 4.0%）的面板卡片与向下箭头；具体比例是从 2048 px 参考图量得并写在 `tools/make_app_icon.py` 顶部。`v1.3.4` 及以前为蓝底白字的渐变图形。
- 32 px 及以上渲染完整线稿与投影；16/20/24 px 将边缘对齐到整数像素、去掉投影，并把描边顶条换成实心墨色圆角条，否则 1 px 描边无法描述 2 px 高的胶囊，会糊成灰块。
- `tools/make_app_icon.py` 是生成脚本（依赖 Pillow，只在改图时运行，构建不依赖它）。`--preview 目录` 可输出各尺寸 PNG 和明暗背景对照图。
- `build.rs` 不引入任何 crate，自行把 ICO 转成链接器输入：MSVC 目标写出 `.res`（`link.exe` 直接识别，CI 走这条）；GNU 目标写出带 `.rsrc` 段的 COFF 目标文件（rustup 的 MinGW 工具链没有 `windres`，所以脚本自己按 windres 的布局生成，仅支持 x86_64）。两者都通过 `cargo:rustc-link-arg` 交给链接器。
- MSVC 的 `.res` 必须与 `rc.exe` 的输出一致，否则 `link.exe` 会报 `LNK1136: invalid or corrupt file`：文件以一个 32 字节空哨兵条目开头（DataSize 0、HeaderSize 32、类型和名称都是序数 0）；`MemoryFlags` 按类型取 `0x1010`（RT_ICON）、`0x1030`（RT_GROUP_ICON）、`0x0030`（RT_VERSION）；`VERSIONINFO` 文本值的 `wValueLength` 是含结尾 NUL 的 UTF-16 字符数而非字节数，StringTable 键为小写 `040904b0`。已用微软 `rc.exe` 对同一 ICO 生成基准并逐条目比对，图标、图标组与版本块的载荷字节完全一致（版本资源使用数字 ID 1，rc 生成的基准使用命名资源 `VS_VERSION_INFO`，两者均合法）。
- 目录项偏移在 `.rsrc` 段内是相对偏移，不参与重定位；只有 `IMAGE_RESOURCE_DATA_ENTRY.OffsetToData` 是 RVA，用 `IMAGE_REL_AMD64_ADDR32NB` 重定位。把目录偏移当 RVA 重定位会让高位置位后溢出、资源树错位。
- 校验方式：构建后用 `PrivateExtractIcons` 或 `System.Drawing.Icon.ExtractAssociatedIcon` 读取 EXE 图标；资源树中应出现 `RT_ICON` 1–9、`RT_GROUP_ICON` 1 与 `RT_VERSION` 1。
- 图标资源 ID 固定为 1（组）和 1…N（各尺寸帧）。Explorer 依赖 `RT_GROUP_ICON`；`src/tray.rs` 的托盘图标自 `v1.3.5` 起通过 `LoadImageW` 直接加载本资源（按 `SM_CXSMICON`/`SM_CYSMICON` 取尺寸），不再运行时自绘，托盘与资源管理器、任务管理器显示同一图案。
- `build.rs` 同时写入 `RT_VERSION`（`VERSIONINFO`）：`ProductName`、`FileDescription`、`InternalName` 均为 `TopPeek`，`OriginalFilename` 为 `TopPeek.exe`，版本号取自 `CARGO_PKG_VERSION`。文件属性→详细信息、任务管理器描述列因此都显示 TopPeek，而不是仅依赖文件名。

### 9.3 程序名称

程序对外名称统一为 `TopPeek`，可执行文件名为 `TopPeek.exe`：

- `Cargo.toml` 包名与 `Cargo.lock` 中的包条目均为 `TopPeek`，因此 cargo 产出的二进制自动是 `TopPeek.exe`；`.github/workflows/release.yml`、两份 README 和本节提到的发布路径都已同步。
- 用户可见字符串：托盘提示 `TopPeek - 顶部悬停网页面板`（`src/tray.rs`）、控制器窗口标题 `TopPeek`（`src/main.rs`）、PE 版本信息资源。触发区域编辑器原本就是 `TopPeek 触发区域设置`。
- 内部标识符不动：窗口类名 `TopHoverPanelController` / `TopHoverPanelTabBar` / `TopHoverPanelTabSwitcher` / `TopHoverPanelAnimProxy` / `TopHoverPanelProxy` / `TopHoverPanelSiteDialog` / `TopHoverPanelHotZoneEditor`，以及单实例互斥量 `Local\TopHoverPanel_SingleInstance_v1`。它们对用户不可见，且保留旧名可让新旧版本实例互相识别，避免同时运行两份控制器。若要彻底去掉旧名，需要同步修改所有 `RegisterClassExW`、`FindWindowW` 和互斥量创建点，并接受新旧版本可并行运行的后果。
- `config.ini` 仍按 EXE 所在目录读取，改名不需要迁移配置；快捷方式需要重建或改指向 `TopPeek.exe`。

## 10. Win32、GDI 与 DWM 不变量

以下约束来自真实问题，修改相关代码时需要保留。

1. **先确认焦点，再调整 TopMost。** 调用聚焦 API 不等于系统已经把前台切到目标窗口。前台事件只能记录时间戳，连续稳定后才撤掉兜底层级。
2. **成功聚焦时可以回到普通层。** 正常稳定聚焦的 Edge 页面不应永远强制置顶；初次聚焦失败的可见性兜底必须保留。
3. **失焦隐藏需要重新布防。** 焦点触发隐藏后，鼠标仍处于热区期间不能立刻重开。
4. **调宽期间禁止自动隐藏。** 鼠标离开其原始热区并不代表用户已经结束窗口尺寸操作。
5. **收放要同步所有可见层。** 页面、顶栏、切换器和代理中任何一个残留都会形成残影。
6. **DWM 圆角按窗口分别设置。** Edge 页面使用圆角；顶栏使用 `DWMWCP_DONOTROUND`，否则两者接缝处会出现缺角。
7. **同一 HDC 不混用 GDI+ 与 GDI 生命周期。** 先销毁 GDI+ `Graphics`，再调用 GDI 的 `DrawTextW`、`BitBlt` 等函数，避免绘制状态损坏。
8. **双缓冲避免闪烁。** 自绘窗口拦截 `WM_ERASEBKGND` 返回 1，在内存 DC 完成绘制后一次呈现。
9. **鼠标捕获坐标按有符号值处理。** `lparam` 的低 16 位和高 16 位要分别转换，不能直接做无符号移位。
10. **不要用系统标题栏拖动替代联合移动。** `HTCAPTION` 只移动当前顶栏 HWND，页面会与顶栏脱节。
11. **钩子按状态装卸。** 模态框、编辑器和退出阶段需要卸载或忽略接管，并复位全部原子标志。
12. **Esc 只接管明确场景。** 无修饰键的单独 Esc 只在真正的 active Edge 主窗口处于前台，或鼠标在 TopBar 时处理，避免吞掉子对话框和输入法组合键。
13. **颜色空间不能混用。** 对照主题色定义确认 ARGB 与 BGR 的排列。
14. **Per-Monitor DPI 统一在几何层处理。** 窗口消息和鼠标坐标多为物理像素，样式的内边距、圆角和图标尺寸以 DIP 定义，进入绘制或 Win32 调用前再换算。

## 11. 构建、检查和验收

### 11.1 本地检查

在仓库根目录执行：

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

静态 Release 构建：

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --offline --locked
```

产物位于 `target\release\TopPeek.exe`。发布前核对文件存在、大小小于 1 MB，并在干净配置下实际启动一次。

### 11.2 自动化测试边界

单元测试适合覆盖：

- INI 解析、裁剪、迁移、站点规范化与名称推断。
- 热键解析。
- 切换器列数、矩阵坐标和非满行导航。
- 图标哈希和 Unicode 首字符。
- 显示器几何、全屏判定和缓动计算。
- 动画阈值等纯逻辑。

真实的 DWM、TopMost、焦点竞争、鼠标捕获和低级键盘钩子无法只靠这些测试证明。键盘钩子还会主动忽略注入事件，因此长按 Tab 必须用真实键盘验收。

### 11.3 手工验收清单

每次涉及核心窗口或输入逻辑的修改，至少检查：

1. 从空配置启动，执行 `EdgePath` 自动探测；默认站点只创建各自的一个页面，不出现多个 Muse、Gemini、ChatGPT 或 DeepSeek 标签页。
2. 短按 Tab 和 Shift+Tab 立即单步切站；180 ms 以内释放不会弹出切换器。
3. 长按 Tab 后弹出三列切换器；方向键、数字键、Enter、鼠标悬停和点击都按约定工作。
4. 切换器内按 Esc 仅关闭切换器；面板继续展开，Tab 与后续普通输入不会卡住。
5. 从 Edge、普通应用和 Obsidian 三类窗口触发，页面稳定出现且不会来回收放。
6. 按住左键拖动顶栏两个边缘调宽，再缓慢移出原热区；面板全程不自动收回，松开后尺寸可以持久化。
7. 面板已稳定获得焦点后，Alt+Tab 切到其他应用，页面、顶栏和代理均隐藏。
8. 前台切到全屏应用时没有顶栏残留在屏幕顶部；退出全屏后可以正常重新触发。
9. 固定状态下不因焦点变化隐藏；取消固定后恢复自动隐藏。
10. 标签重排、模态编辑和拖动期间不自动收起，结束后输入状态正常。
11. 浅色、深色主题互换后顶栏按钮、站点标签、切换器和弹窗颜色正确。
12. 在 100%、125%、150% 等 DPI 和主屏分辨率变化后重新触发，圆角、命中区和文本尺寸正确。
13. `Pop`、`Slide`、`Reveal` 三种动画均能展示；中途快速移出再移入可以从当前进度反向衔接。
14. 有快照和首次冷启动都没有明显闪烁、透明面板或只有顶栏的情况。

## 12. 发布流程

发布前先确认当前分支、工作区状态和公开版本，避免把个人配置或无关改动带入标签。

### 12.1 版本同步

一次正常发布需要同步：

1. `Cargo.toml` 的包版本。
2. `Cargo.lock` 中 `TopPeek` 包的版本。
3. [CHANGELOG.md](CHANGELOG.md) 顶部精确的 `## vX.Y.Z` 标题。
4. 功能、平台或体积表述变化时，同步中文和英文 README。
5. 工作流中存在固定文案时，检查它是否适用于本次版本。

Release 工作流从 CHANGELOG 中读取与标签一致的 `## vX.Y.Z` 小节作为更新内容。标题不匹配时可能退回 Git 提交记录，导致发布说明不准确。

### 12.2 提交、标签与推送

建议顺序：

1. 本地执行格式化、Clippy、测试和静态 Release 构建。
2. 用 `git diff` 和 `git status` 审查改动。
3. 按明确文件路径暂存源码、配置模板、文档和版本文件，确认未包含个人 `config.ini` 变更与 EXE。
4. 提交发布版本。
5. 创建与版本一致的附注标签，例如 `vX.Y.Z`。
6. 推送 `main` 和标签。
7. 等待 GitHub Actions 完成，再用 `gh release view` 检查资产、更新说明和发布状态。
8. 下载 CI 实际生成的 EXE、ZIP 和校验文件，核对 ZIP 内容与 SHA-256。

`.github/workflows/release.yml` 在推送 `v*` 标签或手动触发时运行。它使用 `windows-latest`、Rust stable 和 `x86_64-pc-windows-msvc`，在静态 CRT 环境下构建，并生成：

- `TopPeek.exe`
- `TopPeek-vX.Y.Z-windows-x64.zip`
- `SHA256SUMS.txt`

ZIP 内包含 EXE 和 README。已存在的同名 Release 会更新资产和说明；新标签会创建 Release。

工作流内部目前只执行 `cargo test --locked`，没有把格式化和 Clippy 设成远程门禁。本地必须主动运行两项静态检查，不能把 CI 成功等同于所有质量检查已通过。

## 13. 已验证问题的根因记录

### 13.1 启动 Edge 时重复出现四个标签页

站点创建和预加载路径曾重复打开 Muse、Gemini、ChatGPT、DeepSeek。`v1.3.0` 之后已修复。相关回归重点在 Edge 启动参数、已有窗口识别、站点到 HWND 的映射以及预加载去重。修改站点恢复逻辑时，应以干净 profile 和已有运行实例两种情况分别验收。

### 13.2 刷新图标和缩放图标方向错误

顶栏的自绘矢量图标以像素坐标和中心点为基准。旋转方向、左右镜像和中心轴一旦和按钮语义不一致，箭头就会反向。现在刷新图标方向已修正，缩放按钮会同时向两侧扩大或缩小。后续修改 GDI+ 变换时要检查 `Y` 轴方向和偏置中心。

### 13.3 调宽时面板自动收回

调宽依赖持续鼠标捕获。旧逻辑没有把拖动状态贯穿到自动隐藏判断，鼠标移到原始触发区之外就被视为离开。当前实现通过拖拽和捕获状态阻止自动收起，并在结束后持久化几何。已有回归检查和提交记录见 `Keep panel open while resizing width`。

### 13.4 焦点来回抖动与 Obsidian 透明面板

根因和当前处理见第 7.3 节。修复的关键是“连续稳定 300 ms”以及失焦后要求鼠标先离开热区。后续如果新增其他类似 Obsidian 的自定义标题栏应用，应沿用稳定焦点模型，不能退回只用一次前台事件判断。

### 13.5 Alt+Tab 后不收回或全屏顶部残留

自动隐藏需要跟踪前台变化，并区分本次展示是否已经稳定获得 Edge 焦点。进入其他应用的全屏状态时还必须同步隐藏顶栏和代理。检查重点是 `WM_APP_FOREGROUND_CHANGED`、全屏轮询、`focus_acquired_since_show` 和各窗口隐藏调用是否都进入同一清理路径。

### 13.6 资源管理器中 EXE 显示通用图标

构建链路从未向 PE 写入图标资源，属于缺失而非回归。修复见第 9.2 节。注意两点：`cargo:rustc-link-arg` 只在链接阶段生效，资源文件写到 `OUT_DIR` 并用 `rerun-if-changed` 跟踪 ICO；修改 `build.rs` 或替换 ICO 后应确认 EXE 体积增加了约 60 KB，否则说明链接参数没有生效。

## 14. 已知限制与技术债

当前明确的用户层限制：

- 热区只支持主显示器顶部，不支持副屏顶边和上下拼接。
- 网页内部超出窗口矩形的自定义浮层会被裁剪；网页原生 `<select>` 不受这个窗口限制。
- 托管 Edge 窗口与网页进程生命周期联动，用户关闭对应页面后 TopPeek 需要重新创建窗口。
- 图标表只有当前七种，其他站点使用首字符徽章。

当前维护层技术债：

- `main.rs` 同时承载窗口过程、状态机、输入、站点管理和托盘调度，后续修复的耦合成本最高。
- GitHub Actions 未运行 `cargo fmt --check` 和 Clippy。
- 配置只有针对特定旧默认值的迁移，没有通用 schema 版本号。
- 自动化测试覆盖纯逻辑，真实焦点、DWM、鼠标捕获、多显示器和 Hook 仍依赖人工验收。
- 单屏主显示器假设贯穿几何计算，新增多屏支持需要先整理坐标模型，不能只在热区函数中追加显示器判断。
- 切换器品牌图标是内嵌二进制资源，新增图标需要重新编译，资源来源和授权记录也应随项目维护。

## 15. 接手后的建议工作顺序

第一次接手时，建议只做以下事项：

1. 确认工作区有没有个人 `config.ini` 修改，保留它。
2. 用当前 Release 或本地构建做一轮弹出、Alt+Tab、全屏、Obsidian、调宽和长按 Tab 验收。
3. 针对要修的 bug 建立一条可重复的现象描述，记录触发应用、鼠标路径、面板状态和其他正在运行的全屏或置顶应用。
4. 从 Controller 状态和消息入口定位问题，再分别追踪真实页面、顶栏、切换器和代理的同步。
5. 保持修改范围集中在单一问题。动画、焦点和重构同时改动会使实机回归很难归因。
6. 修改完成后运行第 11 节的检查，并补做受影响的手工场景。
7. 新发现需要长期保留的约束时，更新本文对应章节，删除已经失效的旧结论。

交接时最需要避免的三个做法是：只根据窗口截图判断焦点状态、在拖动或动画中间状态提前清除顶层标记、以及把 CI 测试通过视为 Win32 实机行为已经验证。TopPeek 的多数问题发生在窗口协作和时序交界处，稳定的状态模型和实机复现记录比局部补丁更重要。

## 16. 协作约定（每次任务后自动发布）

自 `v1.3.5` 起，本项目默认规则：每次任务完成（代码、资源、配置或文档改动）后自动提交并发布 Release，不需要用户再次提醒。流程：

1. 在交付仓库完成改动并通过 `cargo fmt --all -- --check`、`cargo clippy --all-targets --locked -- -D warnings`、`cargo test --locked`，涉及资源时回读 PE 图标与版本信息。
2. 版本号按补丁位递增（`Cargo.toml` 与 `Cargo.lock` 同步），`CHANGELOG.md` 顶部新增 `## vX.Y.Z` 小节，更新本文基线与受影响的 README/发布说明。
3. 按明确路径暂存并提交，创建附注标签 `vX.Y.Z`，推送 `main` 与标签。
4. 等待 GitHub Actions 的 Release 工作流成功，核对 Release 资产大小、SHA-256 与 ZIP 内容；下载 CI 产出的 `TopPeek.exe` 部署到 `D:\APP\TopHoverPanel`（先备份旧 EXE 到 `legacy\`，再停止运行中的实例、替换并重启），并把该目录快进到发布提交。
5. 纯只读问答或用户明确要求不发布的任务除外；发布失败时修复后重新触发，不留下半成品 Release。

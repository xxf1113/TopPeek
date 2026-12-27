# TopPeek 项目交接文档

> 基线：`v1.6.4`（标签 `v1.6.4`），设置中心 Notion/Linear 风格、站点管理页、安装版一键升级与本地/WebDAV 配置备份版本
>
> 整理日期：2026-12-27
>
> 适用范围：Windows 10/11 x64，纯 Rust + 原生 Win32 + WebView2/Edge + GDI/GDI+ + DWM

## 1. 项目定位与当前基线

TopPeek 是一个贴靠屏幕顶部的网页面板。鼠标移入顶部热区后，程序把托管的 WebView2 面板（或回退模式下的 Edge `--app` 窗口）以动画方式带到屏幕中央；鼠标移出、前台切换到其他应用或进入全屏时，面板会自动收回。WebView2 是默认宿主，使用独立数据目录；需要旧版行为时可在设置中切到 Edge 回退模式并重启。

当前最新发布为 `v1.6.4`（2026-12-27）：

- 仓库：<https://github.com/xxf1113/TopPeek>
- 发布页：<https://github.com/xxf1113/TopPeek/releases/tag/v1.6.4>
- 标签提交：`f1c5edb0c9657fdd21752be1d4f3213f2c9880e8`（`v1.6.4`）
- 附注标签对象：`f0d87c64c8a89c3e222db198b0090c35ba9dcfb3`
- 自动化测试：`53 passed`
- GitHub Actions Release 运行：`52064100138`（成功，`2m24s`）
- CI 生成的 `TopPeek-v1.6.4-setup-x64.exe`：2,638,689 字节
- 安装包 SHA-256：`0bce027edc496279cfe21e8e409c2bd8ef169ae4eb3c270167ee072037496930`
- CI 生成的 `TopPeek.exe`：1,289,728 字节
- EXE SHA-256：`a93def2d562b5c597d39f104d5679aa49010d9fc78c621725f10ecba49a0160a`
- CI 生成的 `TopPeek-v1.6.4-windows-x64.zip`：673,023 字节
- ZIP SHA-256：`cc91bd503a4c7292a9db2fc74152779e145838022f97e4d0f8f68cc18682032d`
- `SHA256SUMS.txt` SHA-256：`7de83e43750ef1308651e3895e5d62c155aa58a256e9a35968c05a61d2dee2eb`

Release ZIP 内含 `TopPeek.exe` 和 `README.md`。GitHub Release 另附 `TopPeek-v1.6.4-setup-x64.exe` 安装包与 `SHA256SUMS.txt`。本机部署目录为 `D:\APP\TopHoverPanel`，旧 EXE 备份在 `D:\APP\TopHoverPanel-backup`。

`v1.6.4` 主要变化：安装版点击「检查更新」发现新版本时支持应用内一键下载 `-setup-x64.exe`、纯 Rust FIPS 180-4 校验 `SHA256SUMS.txt` 并启动升级（便携版保持打开 GitHub 发布页）；设置中心「高级」页新增本地配置导出/导入（默认文件名自动附带日期时间，导入前校验并自动备份为 `config.ini.bak`）以及 WebDAV 配置云备份/恢复（自动 `MKCOL` 创建独立 `TopPeek_Backup/` 目录，优先平级、403 回退子目录，文件名带日期时间 `TopPeek-config-YYYYMMDD-HHMMSS.ini`，恢复时 `PROPFIND` 自动选取最新备份）。此前 `v1.6.3` 新增了设置中心「站点管理」分页（集中增删改、按钮排序与列表拖动排序，修复 `SetCapture` / `WM_CAPTURECHANGED` 重入自取消）并将设置窗口全面重构为 Notion / Linear 极简双栏无卡片风格；`v1.6.2` 将默认热区改为 `22.5%–77.5%` 居中对齐并补齐文档；`v1.6.1` 新增 Inno Setup 6 安装版与配置目录分流；`v1.6.0` 引入站点直达全局快捷键、5% 步进缩放记忆、标签静音、外链策略与 `AnimProxy` 包络画布宽度动画。

历史命名说明：`v1.3.4` 起可执行文件由 `TopHoverPanel.exe` 更名为 `TopPeek.exe`，内部窗口类和单实例互斥量仍保留旧名以兼容旧实例。后续 CI 资产文件名以 `TopPeek.exe` 为准，体积和哈希也因图标与版本信息资源而变化。

工程依赖为 `windows-sys = "0.59"`、`windows = "0.58"`、`roxmltree = "0.20"`、`webview2-com = "0.33"` 和 `zip = "9.10"`。Release 使用 `opt-level = "z"`、LTO、单代码生成单元、`panic = "abort"` 和符号剥离，CI 通过静态 CRT 编译出单文件 EXE，当前体积约 1.2 MB。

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
| `installer/TopPeek.iss` | Inno Setup 6 安装脚本（UTF-8 with BOM）；发布时同步默认宏 `AppVersion` |
| `.github/workflows/release.yml` | 标签构建、安装包编译、校验和与 GitHub Release 发布 |
| `README.md`、`README.en.md` | 中文和英文用户文档 |
| `D:\APP\TopHoverPanel` | 本机运行目录，放置发布 EXE、`config.ini`、`favicons` 与 `scripts` |
| `D:\APP\TopHoverPanel-backup` | 覆盖部署前的旧 EXE 备份目录 |

`config.ini` 是高风险工作区文件。开发者本机的站点和窗口尺寸经常与仓库默认值不同。提交前按明确路径暂存文件，避免使用会把个人配置一并加入的笼统暂存命令。`TopPeek.exe`、ZIP 和校验文件属于发布产物，不提交到源码仓库。

## 3. 源码模块地图

项目规模不大，但窗口、焦点、动画和输入逻辑高度耦合。可按下面的职责边界定位问题。

| 文件 | 核心职责 | 修改时的关注点 |
|---|---|---|
| `src/main.rs` | 程序入口、单实例、消息循环、`AppState`、面板状态机、拖拽和调宽、键盘与前台钩子、托盘消息、站点生命周期 | 最主要的调度中心。改动常会同时影响焦点、动画、钩子和配置 |
| `src/config.rs` | INI 默认值、解析、裁剪、校验（`validate_config_ini`）、保注释写回、安装/便携配置路径分流（`config_path`）、开机自启路径精确校验、站点规范化（含三段式直达快捷键）、`[SiteZoom]`、外链打开策略、热键解析、旧默认迁移 | 保持字段兼容，写回不能破坏用户注释和未知配置；所有写入前确保父目录存在 |
| `src/tabbar.rs` | 顶栏窗口、GDI+ 分段胶囊、按钮矢量图标、标签重排、左右边缘调宽、拖动区、自适应状态胶囊、`muted_sites` 静音角标和 Tooltip（含站点直达快捷键提示） | 绘制、命中测试、鼠标捕获和控制器消息应一起检查 |
| `src/tab_switcher.rs` | 长按 Tab 的三列站点切换器、自适应布局、方向键与鼠标选择、双缓冲、品牌图标匹配 | 布局、按键状态和销毁清理容易出回归 |
| `src/hotzone_editor.rs` | 顶部触发区可视化编辑器、拖拽和划选、高度微调、预设 | 编辑器的几何值最终写入 `HotZone*` 配置 |
| `src/animator.rs` | 屏幕快照、动画代理窗口、Pop/Slide/Reveal、真实窗口唤醒、快速反向动画，以及宽度缩扩预建包络画布遮罩 | 处理 GDI 资源、`UpdateLayeredWindow` 与 `SetLayeredWindowAttributes` 切换、alpha 预乘与唤醒交接 |
| `src/edge.rs` | Edge 回退模式的探测、启动、窗口捕获、圆角边框、尺寸、Z 序、VSync、刷新和关闭 | Edge 启动参数、进程与窗口映射、窗口样式集中在这里 |
| `src/webview_host.rs` | 默认 WebView2 宿主：`PanelHost`、每站点 `SiteSession`、共享环境、主题/UA、下载目录、安装版相对路径与配置目录 `scripts/` 扫描、5% 步进缩放与记忆、静音、回到首页、前进后退、外链策略、内存水位、挂起与唤醒、弹窗与脚本注入 | 会话生命周期、COM 回调、`set_visible`、缩放脚本注入与内存水位最容易互相影响 |
| `src/dialog.rs` | 原生站点新增和编辑弹窗（含自绘直达快捷键录制框与冲突校验）、主题适配、键盘导航 | 弹窗属于模态输入阶段，会暂停自动聚焦和自动收起；录制态须绕过 `IsDialogMessageW` |
| `src/settings_dialog.rs` | Notion/Linear 极简双栏六页设置弹窗（`700×580` DIP，含 GDI+ 侧栏线性图标、`Ghost` 按钮）、分页懒创建、「站点管理」增删改与列表拖动排序、自绘热键录制框、「站点快捷键...」子弹窗、外链打开方式开关、本地/WebDAV 配置备份与恢复、`SettingsDialogOutcome::{Saved, Imported}` | 录制态要直接路由键盘消息并吞掉 `WM_SYSCHAR`；懒创建页未构建时保存必须沿用原配置；列表拖动须做 `GetCapture`/`WM_CAPTURECHANGED` 守卫 |
| `src/tray.rs` | 自绘/资源加载托盘图标、系统托盘菜单（含「重启软件」）、宽度和位置菜单 | 菜单命令应回到控制器统一处理 |
| `src/screenshot.rs` | 两阶段截图覆盖层、选区拖动/缩放、红框/箭头/马赛克标注、快捷提示词工具条、PNG 与 DIB 输出 | 全屏遮罩、选区坐标、撤销栈和剪贴板/网页注入路径必须分别验收 |
| `src/dav_client.rs` | WebDAV 目录访问、坚果云/篡改猴备份 ZIP 解析、脚本正文下载、`MKCOL`/`PUT`/`PROPFIND` 配置云备份至 `TopPeek_Backup/`、系统代理与安全重定向 | 网络访问、目录歧义、脚本大小限制、403 平级回退子目录与失败重试 |
| `src/dav_sync.rs` | WebDAV 凭据保存、同步间隔与状态、待确认/已同步管理、后台 `tick`、配置备份与恢复封装（`backup_config` / `download_config_backup`） | Windows 凭据管理器只保存应用密码，不写入 INI |
| `src/userscript.rs` | `.user.js` 元数据解析、脚本作用域与执行时机、`GM_*`/`GM.*` 兼容层、`@require` 缓存 | 仅 WebView2 模式生效；脚本执行在网页上下文，不能暴露本机凭据 |
| `src/updater.rs` | 通过 GitHub Release API 异步检查更新；安装版支持应用内一键下载 `-setup-x64.exe`、FIPS 180-4 SHA-256 校验 `SHA256SUMS.txt` 并启动升级；便携版打开下载页 | 仅信任官方 `releases/download/` 前缀，拒绝非 HTTPS 与 HTTPS→HTTP 降级重定向 |
| `src/monitor.rs` | 主显示器信息、DIP 换算、工作区、触发区和面板几何、全屏判断、缓动 | 坐标错误通常先核对这里，区分物理像素和 DIP |
| `src/focus.rs` | 强制把窗口带到前台并验证结果、UI Automation 异步聚焦网页输入框 | 必须检查 `GetForegroundWindow()` 的实际结果，不能只看 API 返回 |

`main.rs` 是当前最集中的维护风险点。后续如有必要，可以沿“输入钩子”“页面宿主与会话生命周期”“面板状态机”拆分，但应把重构和功能修复分开提交，并用实机行为验证边界。

## 4. 运行架构与窗口职责

程序围绕一个隐藏的 Controller 窗口协调面板、顶栏和辅助窗口。默认宿主是 `webview_host::PanelHost`；`HostType=edge` 时回退到旧的 Edge `--app` 窗口模式。

| 窗口 | 生命周期与样式 | 职责 |
|---|---|---|
| `TopHoverPanelController` | 隐藏消息窗口，随程序运行 | 持有 `AppState`，接收定时器、托盘、热键、顶栏、切换器、截图和钩子转发的消息 |
| `PanelHost`（`TopPeekWebPanel`） | 顶层、`WS_EX_TOOLWINDOW \| WS_EX_LAYERED`、`WS_POPUP \| WS_CLIPCHILDREN`、DWM 圆角与边框 | WebView2 模式下承载每站点 `ICoreWebView2Controller`，负责显示/隐藏、尺寸、主题、下载和内存水位 |
| `TabBar` | WebView2 模式下是 `PanelHost` 的 `WS_CHILD`；Edge 回退模式为独立顶层窗口 | 显示站点胶囊和工具按钮，接收点击、拖动、边缘调宽和重排 |
| `TabSwitcher` | 顶层、`WS_EX_TOOLWINDOW`、`WS_EX_NOACTIVATE`、DWM 圆角 | 长按 Tab 时显示站点网格，不抢走当前键盘焦点 |
| `AnimProxy` | 顶层、不可交互的分层快照窗口 | 展开动画期间遮住尚未准备好的真实页面，进度越过唤醒阈值后交接 |
| WebView2 站点会话 / Edge 回退页面 | 每站点一个 controller；Edge 回退模式为独立 `--app` 窗口 | 承载网页，保存导航 URL、挂起状态和最近活跃时间 |
| 托盘、热键及按需事件钩子 | 随程序运行，钩子按状态装卸 | 提供外部入口和全局按键拦截 |

顶栏和网页区域是两个层次。WebView2 模式下顶栏是面板宿主窗口的子窗口，页面控制器在客户区内按 bounds 布置；Edge 回退模式下顶栏和页面是两个独立 HWND，拖动由控制器统一维护 `ActiveDrag`，不能把顶栏空白区简单设为 `HTCAPTION`，否则 Windows 只会移动顶栏，页面不会跟随。

WebView2 的站点切换不是销毁重建：`PanelHost::set_visible` 先显示目标会话，再隐藏旧会话；活动站点切回 `NORMAL` 内存水位，后台站点降为 `LOW`，空闲后台会话可 `TrySuspend`，再次显示时按需唤醒。切换期间的旧画面遮罩和 32/95/38 ms 时序见 8.2。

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
- 窗口与宿主：`anim_proxy`、`tray`、`host`（`PanelHost` 或 Edge 回退）以及每站点会话状态。
- 站点创建和外部改动：`spawning`、`external_resize_dirty`。

这些字段之间存在时序约束。例如，只有本次展示已经连续稳定取得页面焦点，失焦才会触发隐藏；触发焦点失焦隐藏后，鼠标还留在热区时不能立即再次打开。

## 6. 定时器、消息与状态同步

### 6.1 定时器和时间常量

| 常量 | 当前值 | 用途 |
|---|---:|---|
| `POLL_INTERVAL_MS` | 50 ms | 控制器轮询鼠标、焦点、全屏和几何变化 |
| `TAB_HOLD_DELAY_MS` | 120 ms | 区分短按和长按 Tab |
| `FOCUS_STABLE_MS` | 300 ms | 判定真实页面已稳定取得前台 |
| `WEBVIEW_SWITCH_HOLD_MS` | 32 ms | WebView2 切换时保留旧画面遮罩的时长 |
| `WEBVIEW_SWITCH_FADE_MS` | 95 ms | WebView2 切换遮罩的缓出淡入时长 |
| `WEBVIEW_SWITCH_NO_ANIM_HOLD_MS` | 38 ms | 关闭动画时的最短隐藏保持时长 |
| `TIMER_POLL` | 1 | 周期轮询定时器 |
| `TIMER_PRELOAD` | 3 | 延迟预加载 |
| `TIMER_TAB_HOLD` | 4 | 长按 Tab 超时 |
| `TIMER_DAV` | 5 | WebDAV 自动检查定时器 |

### 6.2 钩子转发的消息

从键盘和前台钩子发往控制器的主要自定义消息为：

| 消息 | 含义 |
|---|---|
| `WM_APP_FOREGROUND_CHANGED` | 前台窗口发生变化 |
| `WM_APP_TAB_HOLD_DOWN` | 首次按下 Tab，开始长按计时 |
| `WM_APP_TAB_HOLD_UP` | Tab 已释放 |
| `WM_APP_SWITCHER_NAV` | 切换器内方向移动 |
| `WM_APP_SWITCHER_CANCEL` | Esc 取消切换器 |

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
- `WM_APP_HOST_ZOOM`（`WM_APP + 47`），WebView2 宿主上报站点缩放比例变更（随后持久化到 `[SiteZoom]` 并在顶栏显示胶囊提示）

站点直达全局热键使用 `SITE_HOTKEY_ID_BASE = 100` 起连续 ID（`id - 100` 对应站点索引）。

顶栏标签右键菜单包含：`在默认浏览器打开`（`5`）、`复制当前链接`（`6`）、`回到首页`（`7`）、`静音此标签 / 取消静音`（`8`）、当前站点缩放非 100% 时追加 `重置缩放 (100%)`（`9`），以及原有的 `编辑` / `删除`。`resolve_site_http_url` 统一优先读取 WebView2 实时 URL 并回退配置 URL。

托盘右键菜单「退出」上方新增 `重启软件`（`ID_RESTART = 1017`），通过 `RESTART_REQUESTED` 标记在释放 `AppState`、GDI+ 与单实例互斥量后再启动新进程。

所有可见窗口共享的状态变化都应回到 Controller 执行，避免顶栏、切换器、动画代理和 `AppState` 各自推断状态。

## 7. 主要交互状态流

### 7.1 弹出面板

1. 轮询判断顶部热区条件、鼠标停留时长和重新触发许可。
2. 装入目标站点配置和已有页面，按需创建或恢复 WebView2/Edge 会话。
3. 获取屏幕或站点快照，创建或复用动画代理。
4. 初始化 `PanelState::Showing` 和当前几何。
5. 开始弹出动画，同时尝试把真实页面窗口带到前台并聚焦网页。
6. 聚焦 API 成功后还要用 `GetForegroundWindow()` 验证。
7. 若展开动作未能稳定聚焦真实页面，则保留页面窗口的 TopMost 兜底，确保页面可见。
8. 动画越过唤醒阈值后显示真实页面，撤下代理并更新顶栏位置。

频繁弹出失败的问题通常同时涉及三层：真实页面是否被显示、焦点是否真的到达目标 HWND、代理在何时退出。排查时应分别观察 `PanelState`、WebView2 controller/Edge 窗口可见性和系统前台窗口，不能仅凭截图判断页面已获得焦点。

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
3. 初次聚焦失败时，对真实页面窗口启用 TopMost，先保证内容稳定可见。
4. 前台事件只记录 `edge_focused_since`，不会立刻取消页面的 TopMost。
5. 页面窗口连续保持前台至少 `FOCUS_STABLE_MS`，即 300 ms 后，才设置 `focus_acquired_since_show=true` 并撤销 TopMost。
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

1. 首次 `WM_KEYDOWN` 通过 `TAB_IS_HELD.swap(true)` 去重，吞掉按键并忽略系统连发，启动 120 ms 的 `TIMER_TAB_HOLD`。
2. 120 ms 内收到 `WM_KEYUP`，取消定时器，执行原来的 `cycle_site(forward)` 单步切站。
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

WebView2 模式的站点切换使用独立遮罩：先把目标会话显示出来，再用旧页面区域快照覆盖网页区，保持 `32 ms` 后以 `95 ms` 缓出淡入；关闭动画时使用 `38 ms` 的最短保持。遮罩只覆盖网页区，不覆盖顶栏，尺寸变化或收起时立即清理。后台会话超过空闲阈值且未播放音频时调用 `TrySuspend`，再次显示时由 `wake_active_if_suspended` 唤醒，避免展开白屏。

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

设置窗口是独立原生模态窗（`src/settings_dialog.rs`），采用 Notion / Linear 极简双栏无卡片风格（客户区 `700×580` DIP，`sidebar_w = 176`，`footer_h = 56`，浅色暖纸白 `#F7F7F5` + 纯白画布 `#FFFFFF` / 深色 Linear 炭黑 `#16171A` + `#1C1E22`，GDI+ `14×14` 线性侧栏图标，`ButtonKind::{Primary, Secondary, Ghost}`），复用 DWM 圆角、DPI 缩放与独立消息循环。当前有六个页签（命名常量）：`PAGE_APPEARANCE`（外观与布局）、`PAGE_SITES`（站点管理）、`PAGE_TRIGGER`（触发与动画）、`PAGE_HOTKEYS`（快捷键与行为）、`PAGE_ADVANCED`（高级）、`DAV_PAGE`（脚本同步）。

打开前会关闭切换器、卸载键盘钩子并置 `modal_open`，避免录制期间面板自动收起或 Tab/Esc 被低级钩子截走。打开时把主程序已经查询到的 `initial_autostart` 传入设置窗口，避免在弹窗内重复查询注册表。

分页懒创建（`v1.5.5`）：

- `SettingsState::page_built: [bool; 6]` 记录各页是否已创建；`PageLayout` 缓存 `content_x/content_w/label_w/field_x/field_w/label_h/ctrl_h/btn_h/y0/row_h/edit_w/unit_gap`。
- `ensure_page_built(state_ptr, page)` 在页号有效且未创建时按 `cfg_snapshot` / `sites_draft` 创建控件，并登记到 `controls` / `edits` / `buttons`；首次打开只创建导航、标题、底部操作栏和第 0 页。
- `switch_page` 先 `WM_SETREDRAW(0)`，再 `ensure_page_built`，按 `GWL_STYLE & WS_VISIBLE` 判断子控件自身显隐并切换，最后 `WM_SETREDRAW(1)` 和一次 `RedrawWindow(... RDW_ALLCHILDREN | RDW_UPDATENOW)`。不能在内层用 `IsWindowVisible(ctrl)` 判断，因为父窗口暂停重绘时它会误判，导致旧页控件残留。
- `collect_result` 对未创建的分页直接沿用 `cfg` 原值；`sites` 统一来自单一事实源 `sites_draft`，`screenshot_target_site` 跟踪 `screenshot_target_draft`。只有 `dav_dirty` 为真时才读取 `DAV_PAGE` 的 `dav_draft`。
- 不要重新加回 `DWMWA_CLOAK` 或 `DWMWA_TRANSITIONS_FORCEDISABLED`；当前按 `ShowWindow` → `UpdateWindow` → `force_foreground_window` → `SetFocus` 的顺序显示，保留 Windows 11 原生弹窗缩放淡入动画。`WS_CLIPCHILDREN` 和 `apply_font` 的 `lParam = 0` 可以保留。
- 自绘热键录制框 `TopHoverPanelHotkeyBox` 不是只读 EDIT。点击进入录制态后，模态消息循环把 `WM_KEYDOWN` / `WM_SYSKEYDOWN` / `WM_SYSCHAR` 等直接投递给录制框；否则 `IsDialogMessageW` 会把 Alt 组合当作菜单输入吞掉。`WM_SYSCHAR` 必须返回 0，否则 Alt+Space 一类组合会发出系统提示音。
- 键名映射用 `config::hotkey_from_vk`（与 `parse_hotkey` 互逆），合法性用 `is_valid_global_hotkey`：拒绝纯修饰键、裸字母/数字/Space、Alt+F4、Ctrl+Alt+Del、Win+L，允许带 Ctrl/Alt/Win 的组合和单独 F1–F12。
- 打开前先 `UnregisterHotKey`，保存时用闭包 `RegisterHotKey` 试注册再立即注销来探测冲突；被占用时保留弹窗并红字提示，成功或清空后以保注释方式写回 `ToggleHotkey`（空串表示禁用）并重新注册。全局显隐热键与截图发送热键不能相同。
- 热键工具函数有单元测试覆盖往返解析与保留组合。合成键盘注入（`keybd_event`）的消息顺序不可靠，Alt 组合、冲突提示和原生弹窗动画仍需真实键盘/实机验收。

### 8.7 站点直达全局快捷键与双入口配置（`v1.6.0`）

- `SiteEntry.hotkey: Option<HotkeySpec>`；INI `[Sites]` 兼容两段式 `name|url` 与三段式 `name|url|hotkey`。
- 入口 1（`src/dialog.rs`）：新增/编辑网址弹窗高度约 `276 DIP`，提供自绘录制框（`TopHoverPanelSiteHotkeyBox`）+「清除」按钮，录制态绕过 `IsDialogMessageW` 以捕获 `Alt+...`，确定时检查已占用热键和系统占用。
- 入口 2（`src/settings_dialog.rs`）：设置第 2 页新增「站点快捷键...」按钮（`ID_MANAGE_SITE_HOTKEYS`），打开模态子弹窗统一编辑各站点直达热键，主窗保存时统一做两两冲突与系统占用校验。
- `main.rs` 维护 `site_hotkey_ids`，在启动、重载配置、设置保存、增删改站点和拖动重排后重建；打开设置/站点弹窗前临时注销全部热键（总热键、截图热键、站点热键），关闭后恢复注册。
- 按下热键时（`toggle_or_switch_site_by_hotkey`）：已展开且在当前站点则 `start_slide_out()` 收起；已展开但不在当前站点则切到目标站点；已收起则切换并 `start_slide_in(true, true)` 显式展开（鼠标不在面板上不会立即缩回）。
- 顶栏 `sync_tooltips` 为站点标签动态注册 Tooltip（`SITE_TOOLTIP_UID_BASE = 100`），有快捷键时显示 `"{name} ({hk.display})"`。

### 8.8 站点级 5% 步进缩放记忆、标签静音与前进后退（`v1.6.0`）

- WebView2 关闭原生固定档位缩放（`SetIsZoomControlEnabled(0)`），改由 `ZOOM_WHEEL_SCRIPT`（拦截 `Ctrl+滚轮` 与触控板捏合，带小增量累加器，向宿主发 `TP_ZOOM\t±5`）和 `AcceleratorKeyPressedEventHandler`（拦截 `Ctrl+±/0`）统一按 5% 步进缩放到 `50..=200`。
- 缩放变化通过 `WM_APP_HOST_ZOOM` 回到控制器写入 `[SiteZoom]`（`100%` 不持久化）；新建会话时自动恢复记忆缩放，顶栏右键可「重置缩放 (100%)」。
- 每个站点维护 `muted: bool`，通过 `ICoreWebView2_8::SetIsMuted` 控制静音；顶栏 `TabBarState.muted_sites` 仅在变化时重绘右上角极简静音角标，拖动重排、编辑 URL 和删除站点后同步刷新。
- 顶栏 `status_hint` 泛化自原 `opacity_hint`，按文本宽度自适应胶囊尺寸（用于透明度、复制链接、缩放百分比提示）。
- 前进/后退支持 `Alt+Left/Right`、键盘浏览器键（`0xA6/0xA7`）和鼠标侧键 `XBUTTON1/2`（`panel_wnd_proc` 的 `WM_XBUTTONUP`）。

### 8.9 外链打开策略（`v1.6.0`）

- `ExternalLinkMode`（`Popup` / `Browser`，默认 `Popup`）写入 `[Behavior] ExternalLinkMode`，在设置「快捷键与行为」页切换并即时同步到 `PanelHost::set_external_link_mode`。
- `handle_new_window` 对 `http://` / `https://` 外链判断：按住 `Ctrl`，或处于 `Browser` 模式且非显式指定尺寸的弹窗（`!WindowFeatures().HasSize()`，用于保留 OAuth 登录弹窗），则直接 `SetHandled(1)` 并调用 `ShellExecuteW` 在默认浏览器打开。

### 8.10 宽度缩扩动画（`v1.6.0`）

- 动画启动时立即调用 `PanelHost::prepare_width_target` 将 WebView2 后台预扩至目标宽度，避免逐帧 `ctrl.SetBounds` 引发 DirectComposition SwapChain 扩容滞后黑影。
- `AnimProxy` 在 `begin_width_overlay` 内一次性预建覆盖起止区间的包络 32bpp DIB 画布（仅在快速连击导致新包络更大时通过 `rebuild_width_canvas` 重建）；动画每帧零分配、零像素循环，位置/尺寸变化时裁切提交 `UpdateLayeredWindow`，仅改透明度时零上传更新 GPU Alpha。
- `WidthResizeAnim` 使用 `ease_out_quart`（时长钳位 `150..=180 ms`），尾部 `35 ms` 淡出从 `55%` 进度开始重叠（`ease_out_cubic`），跳过 `(cur_x, cur_w)` 未变化的冗余帧，所有打断路径（收起、切站、重载布局、打开切换器/设置弹窗）均调用 `cancel_width_anim` 清理遮罩。

### 8.11 Windows 安装版与配置目录分流（`v1.6.1`）

- 安装脚本 `installer/TopPeek.iss`（Inno Setup 6，**UTF-8 with BOM**）支持 `/DAppVersion`、`/DAppTag`、`/DSourceExe`、`/DOutputDir` 覆写；`.gitattributes` 已标记 `installer/*.iss linguist-vendored`。
- 默认 `PrivilegesRequired=lowest`（免 UAC 当前用户安装至 `{autopf}\TopPeek`），`PrivilegesRequiredOverridesAllowed=dialog` 允许切为所有用户安装。
- 不设置 `AppMutex`（避免升级向导启动前被拦截），改由 `PrepareToInstall` / `InitializeUninstall` 调用 `CloseRunningTopPeek` 向 `TopHoverPanelController` 发送 `WM_CLOSE` 并轮询等待最多 2000ms 优雅退出；`RestartApplications=no`，`[Run]` 带 `runasoriginaluser` 确保提权安装后降权以原桌面用户启动。
- `ssPostInstall` 写入 `{app}\.installed` 标记文件；若 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\TopPeek` 已存在则自动刷新为新安装路径（迁移接管）。卸载时在 `usUninstall` 显式调用 `RegDeleteValue` 清理自启项，`usPostUninstall` 非静默模式下弹窗（默认 `IDNO`）询问是否删除 `%LOCALAPPDATA%\TopPeek`。
- `src/config.rs` 的 `config_path()` 解析优先级：`portable.txt`（显式便携）→ `.installed`（安装版，`%LOCALAPPDATA%\TopPeek\config.ini`）→ 同目录 `config.ini` → 可写目录（便携单文件）→ `%LOCALAPPDATA%\TopPeek\config.ini`（只读目录兜底）→ 当前目录 `config.ini`。全部 5 处 `fs::write` 路径写入前调用 `ensure_parent_dir(path)`。
- `is_autostart_enabled()` 实际读取 `REG_SZ` 宽字符串、去首尾空白与成对引号、统一 `/`→`\`，与 `current_exe()` 做大小写不敏感精确比对。
- `src/webview_host.rs` 新增 `resolve_relative_base()`：安装模式（配置目录与 EXE 目录不同）下 `user_data_dir` 与 `resolve_download_dir` 的相对路径基于配置目录解析；`script_dirs` 按 `[data_dir_parent/scripts, cfg_dir/scripts, exe_dir/scripts]` 去重并保证 `exe_dir/scripts` 最高优先级。

### 8.12 站点管理页与列表拖动排序（`v1.6.3`）

- 设置中心以 `sites_draft: Vec<SiteEntry>` 作为唯一站点草稿事实源，返回 `SettingsDialogOutcome::Saved(res)` 中的 `res.sites`；保存时若与 `self.cfg.sites` 不同，按 URL 保留 `active_site`，重建 `site_urls`，WebView2 同步 `sync_web_sites()` + `set_active` + `sync_muted_badges()`，Edge 回退模式按 URL 池迁移 `site_hwnds` / `site_snapshots` 并关闭已删除窗口。
- `PAGE_SITES` 提供集中新增/编辑（复用 `dialog::show_site_dialog`）/删除/上移/下移/置顶按钮及双击编辑，并与「快捷键与行为」页的 `screenshot_target_combo`、`ID_MANAGE_SITE_HOTKEYS` 双向联动。
- `site_list_subclass_proc` 子类化 `LISTBOX` 实现拖动排序（`2px` 强调色插入指示线、边缘自动滚动、`IDC_SIZENS` 光标、`Esc` 拦截取消）。`WM_LBUTTONDOWN` 命中有效行且站点 `> 1` 时不再转发 `call_old`，自行 `SetFocus`/`LB_SETCURSEL`/按需 `SetCapture(hwnd)`，并在 `WM_CAPTURECHANGED` 忽略 `(lparam as HWND) == hwnd`，彻底避免原生 `LISTBOX` 与自定义拖动抢捕获导致的重入自取消。

### 8.13 安装版应用内一键下载升级（`v1.6.4`）

- `src/updater.rs` 通过 `is_installed_edition()` 检测同目录是否存在 `.installed`；`fetch_latest_release()` 扫描 `"assets"` 数组提取 `-setup-x64.exe` 与 `SHA256SUMS.txt`（严格校验 `https://github.com/xxf1113/TopPeek/releases/download/` 前缀）。
- 安装版发现新版本且存在安装包资产时，弹出 `是/否/取消`：「是」流式下载至 `%TEMP%\TopPeek-update\`（`.part` 原子重命名，上限 `64 MiB`，禁 HTTPS→HTTP 降级重定向），用纯 Rust FIPS 180-4 `sha256_file_hex()` 校验 `SHA256SUMS.txt`（不一致则删包并询问是否打开浏览器），随后通过 `ShellExecuteW` 启动安装器；「否」打开 GitHub 发布页。便携版保持原逻辑不变。

### 8.14 本地与 WebDAV 配置备份/恢复（`v1.6.4`）

- 「高级」页新增「配置备份」区：`导出配置…` / `导入配置…` / `WebDAV 备份` / `WebDAV 恢复`。
- 本地导出通过 `GetSaveFileNameW`，默认文件名使用 `local_timestamp_compact()` 生成 `TopPeek-config-backup-YYYYMMDD-HHMMSS.ini`。
- 本地导入与 WebDAV 恢复统一经 `apply_config_import()`：校验 `<= 2 MiB`、UTF-8 与 `config::validate_config_ini()`，二次确认后尽力将原文件备份为 `config.ini.bak`，写盘并置 `imported_config = true` 返回 `SettingsDialogOutcome::Imported`，由 `main.rs` 调用 `reload_config()` 热重载。
- WebDAV 备份复用「脚本同步」页已保存的凭据：`dav_client::put_config_backup()` 先通过 `MKCOL` 自动创建独立的 `TopPeek_Backup/` 目录（与 `Tampermonkey` 等目录平级；平级返回 HTTP `403` 时自动回退至子目录，`200..300` 与 `405` 视为成功），上传带日期时间的 `TopPeek-config-YYYYMMDD-HHMMSS.ini` 并展示完整远端 URL；恢复时 `get_config_backup()` 通过 `PROPFIND` 优先选取时间戳最新的备份并兼容旧版 `TopPeek-config.ini`。

## 9. 配置、站点与图标

便携版默认配置文件是与 EXE 同目录的 `config.ini`；安装版（存在 `.installed`）或只读目录默认位于 `%LOCALAPPDATA%\TopPeek\config.ini`（完整解析顺序见 8.11）。当前主要默认值为：

| 配置项 | 默认值 | 说明 |
|---|---|---|
| `Height` | `72%` | 面板高度 |
| `Width` | `55%` | 面板宽度 |
| `PosX` | `Center` | 水平居中 |
| `TitleBarCropDip` | `36` | Edge 回退模式裁掉标题栏的 DIP 高度 |
| `TabBarHeightDip` | `40` | 顶栏高度 |
| `Theme` | `light` | 支持 `light` 与 `dark` |
| `OpacityPct` | `100` | 面板不透明度，范围 30–100 |
| `HotZonePx` | `2` | 主屏顶部触发厚度 |
| `HotZoneStartPct` | `22.5` | 热区水平起点（默认跟随居中 55% 面板） |
| `HotZoneEndPct` | `77.5` | 热区水平终点（默认跟随居中 55% 面板） |
| `ShowDelayMs` | `200` | 鼠标停留后弹出延迟 |
| `HideDelayMs` | `120` | 鼠标离开后隐藏延迟 |
| `AnimDurationMs` | `160` | 动画时长 |
| `AnimStyle` | `Pop` | 支持 `Pop`、`Slide`、`Reveal` |
| `BottomTolerancePx` | `8` | 底部位置容差 |
| `PauseOnFullscreen` | `1` | 进入全屏时暂停并隐藏 |
| `ToggleHotkey` | `Ctrl+Alt+Space` | 全局显隐热键 |
| `ScreenshotHotkey` | `Ctrl+Alt+A` | 截图发送热键，空串表示禁用 |
| `ScreenshotTargetSite` | 空 | 截图目标站点，空表示第一个站点 |
| `KeepOpenWhenFocused` | `0` | 面板获得焦点时是否阻止自动收起 |
| `PreloadDefaultSite` | `1` | 启动时预加载默认站点 |
| `AutoFocusOnShow` | `1` | 展示或切站后聚焦网页输入框 |
| `HostType` | `webview2` | `webview2`（默认）或 `edge`（旧版回退） |
| `MaxPreloadSites` | `0` | WebView2 预加载上限，0 表示不限 |
| `Portable` | `0` | WebView2 数据目录放到 EXE 同目录 |
| `UserDataDir` | 空 | WebView2 用户数据目录覆盖值 |
| `DownloadDir` | 空 | WebView2 下载目录覆盖值，空表示系统下载目录 |
| `ExternalLinkMode` | `popup` | 外链打开策略：`popup`（面板内弹窗）或 `browser`（默认浏览器，保留指定尺寸登录弹窗） |
| `EdgePath` | 空 | Edge 回退模式可执行文件路径，空表示自动探测 |
| `EdgeProfile` | 空 | Edge 回退模式 profile 目录名 |

默认站点为 Muse、ChatGPT、Gemini。`[Sites]` 兼容两段式 `序号=名称|URL` 和三段式 `序号=名称|URL|直达快捷键`；`[SiteZoom]` 按 `序号=百分比|URL` 保存非 `100%` 的站点缩放记忆（范围 `50–200`）。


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

### 9.4 WebView2 宿主、数据目录与后台会话

- 默认 `HostType=webview2`，共享一个 WebView2 Environment；每个站点一个 `SiteSession`/`ICoreWebView2Controller`，按 URL 差量复用，避免重复标签页。
- 默认用户数据目录为 `%LOCALAPPDATA%\TopPeek\WebView2Data`；`Portable=1` 时放到 EXE 同目录的 `WebView2Data`；`UserDataDir` 可使用绝对路径或相对 EXE 的路径。修改宿主或数据目录需要重启。
- 脚本目录优先读 EXE 同级 `scripts`，再读 WebView2 数据目录旁的同名目录；同名脚本以 EXE 同级为准。Favicon 缓存写在 `config.ini` 同级的 `favicons`。下载目录由 `DownloadDir` 覆盖，空值使用系统下载目录。
- 活动站点切回 `NORMAL` 内存水位，后台站点降为 `LOW`；后台会话空闲超过 180 秒、未播放音频且不在导航中时可 `TrySuspend`，截图目标站点跳过。再次显示前调用唤醒路径，挂起失败时回退 `Reload()`。
- 修改会话逻辑时，分别验收首次创建、已有会话切换、后台挂起后展开、截图目标站点、关闭网页弹窗和程序退出六类路径。

## 10. Win32、GDI 与 DWM 不变量

以下约束来自真实问题，修改相关代码时需要保留。

1. **先确认焦点，再调整 TopMost。** 调用聚焦 API 不等于系统已经把前台切到目标窗口。前台事件只能记录时间戳，连续稳定后才撤掉兜底层级。
2. **成功聚焦时可以回到普通层。** 正常稳定聚焦的真实页面不应永远强制置顶；初次聚焦失败的可见性兜底必须保留。
3. **失焦隐藏需要重新布防。** 焦点触发隐藏后，鼠标仍处于热区期间不能立刻重开。
4. **调宽期间禁止自动隐藏。** 鼠标离开其原始热区并不代表用户已经结束窗口尺寸操作。
5. **收放要同步所有可见层。** 页面、顶栏、切换器和代理中任何一个残留都会形成残影。
6. **DWM 圆角按窗口分别设置。** 页面面板使用圆角；顶栏使用 `DWMWCP_DONOTROUND`，否则两者接缝处会出现缺角。
7. **同一 HDC 不混用 GDI+ 与 GDI 生命周期。** 先销毁 GDI+ `Graphics`，再调用 GDI 的 `DrawTextW`、`BitBlt` 等函数，避免绘制状态损坏。
8. **双缓冲避免闪烁。** 自绘窗口拦截 `WM_ERASEBKGND` 返回 1，在内存 DC 完成绘制后一次呈现。
9. **鼠标捕获坐标按有符号值处理。** `lparam` 的低 16 位和高 16 位要分别转换，不能直接做无符号移位。
10. **不要用系统标题栏拖动替代联合移动。** `HTCAPTION` 只移动当前顶栏 HWND，页面会与顶栏脱节。
11. **钩子按状态装卸。** 模态框、编辑器和退出阶段需要卸载或忽略接管，并复位全部原子标志。
12. **Esc 只接管明确场景。** 无修饰键的单独 Esc 只在活动页面窗口处于前台，或鼠标在 TopBar 时处理，避免吞掉子对话框和输入法组合键。
13. **颜色空间不能混用。** 对照主题色定义确认 ARGB 与 BGR 的排列。
14. **Per-Monitor DPI 统一在几何层处理。** 窗口消息和鼠标坐标多为物理像素，样式的内边距、圆角和图标尺寸以 DIP 定义，进入绘制或 Win32 调用前再换算。
15. **设置分页是懒创建的。** 未构建页没有可靠控件值，保存时必须沿用原 `Config`；不能把空句柄读成 0 或空串后覆盖用户配置。
16. **暂停重绘时不要用 `IsWindowVisible` 判断子控件。** 父窗口 `WM_SETREDRAW(0)` 会让它返回假值，隐藏旧页会失效；应检查 `GetWindowLongPtrW(ctrl, GWL_STYLE) & WS_VISIBLE`。
17. **设置窗口不要主动禁用 DWM 过渡。** `DWMWA_CLOAK` / `DWMWA_TRANSITIONS_FORCEDISABLED` 会破坏 Windows 11 原生打开动画；当前只保留 `WS_CLIPCHILDREN` 与一次完整绘制。
18. **WebView2 先显示目标再隐藏旧会话。** 隐藏活动会话前要确保目标会话已可见；挂起会话先唤醒再设置 bounds，避免展开白屏。
19. **后台内存水位按会话生命周期设置。** 活动站点 `NORMAL`、后台 `LOW`，挂起回调必须检查导航、音频和截图目标状态，不能无条件挂起。
20. **同一分层窗口切换绘制模式前重置 `WS_EX_LAYERED`。** `AnimProxy` 不能在未开关 `WS_EX_LAYERED` 的情况下混用 `SetLayeredWindowAttributes` 与 `UpdateLayeredWindow`，否则提交会静默失败。
21. **GDI `BitBlt` 到 32bpp DIB 后必须补齐 Alpha。** 从不透明屏幕 DDB 拷贝进 `CreateDIBSection` 会把字节 3 留成 `0x00`，提交 `UpdateLayeredWindow(ULW_ALPHA)` 前需把贴入区域 OR `0xFF00_0000`。
22. **WebView2 5% 缩放必须关闭原生固定档位。** 仅开 `SetIsZoomControlEnabled(1)` 会沿用 Chromium 固定缩放表；需设为 `0` 并通过脚本与加速键自行接管步进。
23. **宽度缩扩动画禁止逐帧调用 `ctrl.SetBounds`。** 应在第 0ms 后台预扩 WebView2 并由 `AnimProxy` 包络画布遮罩过渡，打断路径必须调用 `cancel_width_anim` 避免遮罩残留。
24. **Inno Setup 脚本必须保持 UTF-8 with BOM 且不加 `AppMutex`。** 否则中文乱码或覆盖升级时向导会被直接阻塞；应保留 `CloseRunningTopPeek` 与 `runasoriginaluser`。
25. **安装版 `config.ini` 写入前必须确保父目录存在。** 首次启动时 `%LOCALAPPDATA%\TopPeek` 可能尚未创建，须经 `ensure_parent_dir`。
26. **版本号必须使用严格三段式 SemVer（`MAJOR.MINOR.PATCH`）。** `Cargo.toml` 和 `src/updater.rs::parse_semver()` 均不接受四段式版本号（如 `1.6.1.1`）。
27. **子类化 `LISTBOX` 拖动排序须接管 `WM_LBUTTONDOWN` 并守卫 `WM_CAPTURECHANGED`。** 原生 `LISTBOX` 在 `WM_LBUTTONDOWN` 中会抢占鼠标捕获；须自行选中并按需 `SetCapture`，且在 `WM_CAPTURECHANGED` 忽略 `(lparam as HWND) == hwnd`，否则拖动会瞬间自我取消。
28. **配置导入/恢复必须先校验并自动备份 `.bak`。** 导入前经 `validate_config_ini` 校验非空、有效节与至少 1 个站点；覆盖前尽力备份为 `config.ini.bak` 并通过 `SettingsDialogOutcome::Imported` 触发 `reload_config()`。

## 11. 构建、检查和验收

### 11.1 本地检查

在仓库根目录执行：

```powershell
cargo test --locked
```

静态 Release 构建：

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked
```

产物位于 `target\release\TopPeek.exe`。发布前核对文件存在、大小约 1.2 MB，并在干净配置下实际启动一次。CI 目前只执行 `cargo test --locked`，没有把格式化和 Clippy 设成远程门禁；本地是否运行 `cargo fmt --check` / `cargo clippy` 由改动范围决定，不能把 CI 成功等同于所有静态检查已通过。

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

1. 从空配置启动，确认默认 WebView2 引擎可用；切到 Edge 回退模式时确认 `EdgePath` 自动探测有效。默认站点只创建各自的一个页面，不出现多个 Muse、Gemini、ChatGPT 或 DeepSeek 标签页。
2. 短按 Tab 和 Shift+Tab 立即单步切站；120 ms 以内释放不会弹出切换器。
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
15. 首次打开设置窗口没有明显卡顿；直接切换六个页签时只显示当前页控件，没有旧页控件重叠。
16. 设置窗口打开保留 Windows 11 原生缩放淡入动画；保存未打开过的分页不会把原配置写成默认值。
17. 顶栏标签右键「在默认浏览器打开」能打开当前站点，面板状态不被意外改变。
18. 站点直达全局快捷键在顶栏右键编辑弹窗和设置中心均能录制（含 `Alt+...`）并检出冲突；按下直达对应站点，已在当前站点再按一次收起，拖动重排后绑定不乱。
19. WebView2 中 `Ctrl+滚轮`、`Ctrl+±` / `Ctrl+0` 按 5% 步进缩放并在重启后恢复，右键可「重置缩放 (100%)」。
20. 顶栏右键「复制当前链接」「回到首页」「静音此标签 / 取消静音」正常工作；静音角标在重排、编辑 URL、删除站点后位置准确；`Alt+Left/Right` 与鼠标侧键可前进后退。
21. 外链打开策略切换为「默认浏览器打开」后，普通新窗口外链在默认浏览器打开且 OAuth 尺寸弹窗仍保留面板内；按住 `Ctrl` 点击链接强制用默认浏览器打开。
22. 快速连击顶栏缩小/增大宽度按钮，全程无黑影、无掉帧、无遮罩残留；托盘「重启软件」可正常退出并拉起新实例。
23. 全新默认配置（空 `config.ini`）启动时，默认热区为 `22.5%–77.5%`，与默认居中 `55%` 宽面板对齐。
24. 安装版（`TopPeek-*-setup-x64.exe`）覆盖升级运行中的 TopPeek 时自动优雅退出旧进程、安装后以原桌面用户启动且配置保留在 `%LOCALAPPDATA%\TopPeek\`。
25. 卸载安装版时清理 `HKCU\...\Run\TopPeek` 自启项，非静默卸载弹窗默认选「否」不误删用户数据。
26. 「站点管理」页新增/编辑/删除/上移/下移/置顶与拖动排序均正常工作，保存后顶栏、站点快捷键和「截图目标站点」即时同步。
27. 设置窗口在浅/深双主题下均呈现 Notion / Linear 无卡片双栏布局，侧栏线性图标清晰、底部 `Ghost` 按钮正常悬停且无控件重叠。
28. 安装版点击「检查更新」检测到新版本时可一键下载校验并拉起安装器；便携版仍直接打开 GitHub 发布页。
29. 「高级」页本地导出默认文件名带 `YYYYMMDD-HHMMSS`；WebDAV 备份自动在 `TopPeek_Backup/` 生成带日期时间文件并显示完整路径，恢复时自动拉取最新备份、备份 `config.ini.bak` 并重载生效。

## 12. 发布流程

发布前先确认当前分支、工作区状态和公开版本，避免把个人配置或无关改动带入标签。

### 12.1 版本同步

一次正常发布需要同步：

1. `Cargo.toml` 的包版本（严格三段式 SemVer）。
2. `Cargo.lock` 中 `TopPeek` 包的版本。
3. `installer/TopPeek.iss` 中的默认宏 `#define AppVersion "X.Y.Z"`（保持 UTF-8 with BOM）。
4. [CHANGELOG.md](CHANGELOG.md) 顶部精确的 `## vX.Y.Z` 标题。
5. 功能、平台或体积表述变化时，同步中文和英文 README。
6. 工作流中存在固定文案时，检查它是否适用于本次版本。

Release 工作流从 CHANGELOG 中读取与标签一致的 `## vX.Y.Z` 小节作为更新内容。标题不匹配时可能退回 Git 提交记录，导致发布说明不准确。

### 12.2 提交、标签与推送

建议顺序：

1. 本地执行 `cargo test --locked` 和静态 Release 构建；按改动范围运行格式化和 Clippy。
2. 用 `git diff` 和 `git status` 审查改动。
3. 按明确文件路径暂存源码、配置模板、文档和版本文件，确认未包含个人 `config.ini` 变更与 EXE。
4. 提交发布版本。
5. 创建与版本一致的附注标签，例如 `vX.Y.Z`。
6. 推送 `main` 和标签。
7. 等待 GitHub Actions 完成，再用 `gh release view` 检查资产、更新说明和发布状态。
8. 下载 CI 实际生成的 EXE、ZIP 和校验文件，核对 ZIP 内容与 SHA-256。
9. 把官方 Release EXE 覆盖到 `D:\APP\TopHoverPanel`：先把旧 EXE 移到 `D:\APP\TopHoverPanel-backup`，保留 `config.ini` 不动；程序运行时不要强行结束进程，覆盖后提醒用户重启生效。

`.github/workflows/release.yml` 在推送 `v*` 标签或手动触发时运行。它使用 `windows-latest`、Rust stable 和 `x86_64-pc-windows-msvc`，在静态 CRT 环境下构建，并自动查找/安装 Inno Setup 6（`ISCC.exe`）生成：

- `TopPeek-vX.Y.Z-setup-x64.exe`（Windows 安装版，推荐）
- `TopPeek.exe`（单文件便携版）
- `TopPeek-vX.Y.Z-windows-x64.zip`（便携版压缩包，内含 EXE 与 README）
- `SHA256SUMS.txt`

已存在的同名 Release 会更新资产和说明；新标签会创建 Release。

工作流内部目前只执行 `cargo test --locked`，没有把格式化和 Clippy 设成远程门禁。CI 成功不等于所有质量检查已通过；涉及格式、Clippy 或实机行为时仍需本地补做。

## 13. 已验证问题的根因记录

### 13.1 启动 Edge 回退模式时重复出现四个标签页

站点创建和预加载路径曾重复打开 Muse、Gemini、ChatGPT、DeepSeek。`v1.3.0` 之后已修复。相关回归重点在 Edge 启动参数、已有窗口识别、站点到 HWND 的映射以及预加载去重。修改站点恢复逻辑时，应以干净 profile 和已有运行实例两种情况分别验收。

### 13.2 刷新图标和缩放图标方向错误

顶栏的自绘矢量图标以像素坐标和中心点为基准。旋转方向、左右镜像和中心轴一旦和按钮语义不一致，箭头就会反向。现在刷新图标方向已修正，缩放按钮会同时向两侧扩大或缩小。后续修改 GDI+ 变换时要检查 `Y` 轴方向和偏置中心。

### 13.3 调宽时面板自动收回

调宽依赖持续鼠标捕获。旧逻辑没有把拖动状态贯穿到自动隐藏判断，鼠标移到原始触发区之外就被视为离开。当前实现通过拖拽和捕获状态阻止自动收起，并在结束后持久化几何。已有回归检查和提交记录见 `Keep panel open while resizing width`。

### 13.4 焦点来回抖动与 Obsidian 透明面板

根因和当前处理见第 7.3 节。修复的关键是“连续稳定 300 ms”以及失焦后要求鼠标先离开热区。后续如果新增其他类似 Obsidian 的自定义标题栏应用，应沿用稳定焦点模型，不能退回只用一次前台事件判断。

### 13.5 Alt+Tab 后不收回或全屏顶部残留

自动隐藏需要跟踪前台变化，并区分本次展示是否已经稳定获得页面焦点。进入其他应用的全屏状态时还必须同步隐藏顶栏和代理。检查重点是 `WM_APP_FOREGROUND_CHANGED`、全屏轮询、`focus_acquired_since_show` 和各窗口隐藏调用是否都进入同一清理路径。

### 13.6 资源管理器中 EXE 显示通用图标

构建链路从未向 PE 写入图标资源，属于缺失而非回归。修复见第 9.2 节。注意两点：`cargo:rustc-link-arg` 只在链接阶段生效，资源文件写到 `OUT_DIR` 并用 `rerun-if-changed` 跟踪 ICO；修改 `build.rs` 或替换 ICO 后应确认 EXE 体积增加了约 60 KB，否则说明链接参数没有生效。

### 13.7 增大宽度时 WebView2 出现黑影与掉帧

根因是增大宽度期间每帧调用 `ctrl.SetBounds` 导致 Chromium DirectComposition SwapChain 扩容滞后，露出未覆盖区域；改用每帧重建 DIB 遮罩又会造成约 200 万像素循环掉帧。最终方案见第 8.10 节：第 0ms 后台预扩 WebView2 + `AnimProxy` 一次性预建包络画布 + `ease_out_quart` 缓动与 55% 重叠柔淡出，同时动画期间父窗口仅调整外框，彻底消除黑影与掉帧。

## 14. 已知限制与技术债

当前明确的用户层限制：

- 热区只支持主显示器顶部，不支持副屏顶边和上下拼接。
- 网页内部超出窗口矩形的自定义浮层会被裁剪；网页原生 `<select>` 不受这个窗口限制。
- WebView2 会话与页面进程生命周期联动；用户关闭对应页面或页面崩溃后，TopPeek 需要重新创建会话（Edge 回退模式同理）。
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
2. 用当前 Release 或本地构建做一轮 WebView2/Edge 回退、弹出、Alt+Tab、全屏、Obsidian、调宽和长按 Tab 验收。
3. 针对要修的 bug 建立一条可重复的现象描述，记录触发应用、鼠标路径、面板状态和其他正在运行的全屏或置顶应用。
4. 从 Controller 状态和消息入口定位问题，再分别追踪真实页面、顶栏、切换器和代理的同步。
5. 保持修改范围集中在单一问题。动画、焦点和重构同时改动会使实机回归很难归因。
6. 修改完成后运行第 11 节的检查，并补做受影响的手工场景。
7. 新发现需要长期保留的约束时，更新本文对应章节，删除已经失效的旧结论。

交接时最需要避免的三个做法是：只根据窗口截图判断焦点状态、在拖动或动画中间状态提前清除顶层标记、以及把 CI 测试通过视为 Win32 实机行为已经验证。TopPeek 的多数问题发生在窗口协作和时序交界处，稳定的状态模型和实机复现记录比局部补丁更重要。

## 16. 协作约定（提交、部署与发布）

当前默认规则不是每次任务都发 Release，而是：

1. 完成代码、资源、配置或文档改动后，按明确文件路径暂存并提交；普通提交完成后自动 `git push origin main`。
2. 每次构建或改完后，把 release EXE 覆盖到 `D:\APP\TopHoverPanel`。旧 EXE 移到 `D:\APP\TopHoverPanel-backup`，`config.ini` 保持原样；程序运行时用“移动旧 EXE + 复制新 EXE”的方式替换，不强行结束用户进程，并在交付说明中提醒重新启动才生效。
3. 日常修复不要修改版本号、不要打标签、不要创建或发布 Release；只有用户明确说“发布 / 发版 / 发布 release”时才进入发布流程。
4. 发布流程：同步 `Cargo.toml` 与 `Cargo.lock` 版本号，在 `CHANGELOG.md` 顶部新增精确的 `## vX.Y.Z`，更新本文件基线与受影响的 README；提交后创建附注标签 `vX.Y.Z`，推送 `main` 和标签。
5. 等待 GitHub Actions 的 Release 工作流成功，用 `gh release view` 检查资产、说明和发布状态；下载 CI 资产核对 SHA-256 与 ZIP 内容，再把官方 EXE 部署到 `D:\APP\TopHoverPanel`。
6. 发布失败时修复后重新触发，不留下半成品 Release；不要在普通提交中夹带版本号、标签或个人 `config.ini` 变更。
7. 用户明确要求跳过测试时可以不运行自动化测试或人工 UI 测试，但仍要完成可执行的编译检查；任何情况下都不要在文档、提交或回复中泄露账号、密码、WebDAV 应用密码或 GitHub 凭据。

# TopPeek (`TopHoverPanel`) — Codex 接手开发交接文档

> **项目定位**：基于纯 Rust + 原生 Win32 + GDI+ + UI Automation + `dwmapi` 的 Windows 11 顶部悬停网页面板（单文件便携版 `< 1 MB`，静态链接 CRT），直接托管本机 Microsoft Edge `--app` 窗口以原生复用登录态、Cookie 与扩展。

---

## 1. 仓库与当前状态速览

| 项目信息 | 当前值 |
|---|---|
| **产品名称 / Crate 名** | **TopPeek** / `TopHoverPanel` |
| **GitHub 仓库** | `https://github.com/xxf1113/TopPeek.git`（分支 `main`） |
| **本地路径** | `D:\APP\TopHoverPanel` |
| **当前最新版本 / Tag** | `v1.2.1` |
| **当前 `HEAD` 提交** | `a2713a1` (`Bump version to 1.2.1`) |
| **已有 Release 标签** | `v0.1.0`, `v1.1.0`, `v1.1.1`, `v1.1.2`, `v1.1.3`, `v1.2.0`, `v1.2.1` |
| **技术栈与依赖** | Rust (edition `2021`)、`windows-sys = "0.59"`、`windows = "0.58"`（无重型 GUI/WebView 包装框架） |
| **体积与性能红线** | Release 单文件 `< 1 MB`（当前 `v1.2.1` 本地产物约 `492 KB`，CI `+crt-static` 后约 `473 KB`）；后台 50ms 轮询，空闲 CPU ~0% |

---

## 2. 目录结构与模块清单

### 2.1 源码模块（`src/*.rs`）

| 文件 | 行数 | 核心职责与关键导出 |
|---|---:|---|
| `src/main.rs` | 2545 | 程序入口、单实例互斥锁、Win32 主消息循环、50ms 轮询状态机 `PanelState`、低级键盘钩子 (`Tab` / `Esc`)、`SetWinEventHook` 前台监听、GDI+ 生命周期与托盘/顶栏菜单调度 |
| `src/tabbar.rs` | 1357 | Win11 浅色/深色分段胶囊顶栏 `TabBar`：双缓冲 GDI+ 抗锯齿圆角与 `14×14 DIP` 矢量图标、ClearType 标签文本、`tooltips_class32` Tooltip、左右边缘调宽柄、标签拖拽重排命中计算 (`compute_reorder_target`) 与进程内截图 (`render_snapshot`) |
| `src/hotzone_editor.rs` | 1237 | 所见即所得顶部触发热区可视化编辑器 `show_hotzone_editor`：半透明顶边刻度尺、拖拽/划选水平百分比、滚轮/`−`/`+` 调节物理像素高度、快捷预设与单元测试 |
| `src/config.rs` | 983 | `config.ini` 解析与保注释原地写回（`parse_ini` / `update_ini_key` / `save_ini_sites`）、`DEFAULT_CONFIG_INI`、`Theme` / `AnimStyle` / `Dimension` / `HorizontalPos`、`normalize_hot_zone` / `normalize_site_url` / `infer_site_name` 与单元测试 |
| `src/edge.rs` | 537 | Edge `--app` 进程探测与窗口捕获 (`spawn_and_capture_app_window`)、Win11 `DWMWCP_ROUND` 与 `DWMWA_BORDER_COLOR` (`apply_edge_window_theme`)、`DWMWA_EXTENDED_FRAME_BOUNDS` 边框测量、无闪烁 `SetWindowPos` 层级管理 (`show_edge_notopmost` / `position_edge_window` / `move_panel_pair_fast`)、`wait_vsync` (`DwmFlush`) |
| `src/animator.rs` | 513 | `SiteSnapshot` 位图快照捕获 (`capture_screen_rect`) 与全不透明穿透代理窗口 `AnimProxy`：支持 `Pop` / `Slide` / `Reveal` 三种弹出收起动画与 `begin_switch` 切页零闪烁交接 |
| `src/dialog.rs` | 469 | 原生 Win32 模态对话框 `show_site_dialog`（右键新增/编辑网址，支持 `Enter`/`Esc`/`Tab` 键盘导航与浅/深主题适配） |
| `src/monitor.rs` | 351 | 主显示器 DPI/工作区探测 (`primary_monitor`)、几何计算 (`compute_geometry`)、热区与面板边界判断 (`is_in_hot_zone` / `is_in_panel_area`)、全屏避让 (`is_fullscreen_active`) 与缓动曲线 |
| `src/tray.rs` | 343 | 32×32 自绘托盘图标 `TrayIcon` 与右键菜单构建，导出 `append_width_pos_submenu` 供托盘与顶栏右键复用 |
| `src/focus.rs` | 188 | 强制前置 (`force_foreground_window`) 与异步 Windows UI Automation 输入框聚焦 (`focus_webpage_input_async`) |

### 2.2 工程与发布配置

- `Cargo.toml` / `Cargo.lock`：Rust 依赖与 release LTO/size 优化配置（`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`）。
- `.github/workflows/release.yml`：推送 `v*` 标签或手动 `workflow_dispatch` 时在 `windows-latest` 执行 `cargo test --locked` → `cargo build --release --locked --target x86_64-pc-windows-msvc`（`+crt-static`）→ 从 `CHANGELOG.md` 提取对应版本说明（或回退读取 git log）→ 打包 `TopHoverPanel.exe`、`TopPeek-<tag>-windows-x64.zip`、`SHA256SUMS.txt` 并发布 GitHub Release。
- `CHANGELOG.md`：按 `## vX.Y.Z` 格式维护中文发布日志（`v0.1.0` ~ `v1.2.1`），CI 发布时会自动读取。
- `README.md` / `README.zh-CN.md`：中英文双语文档（`README.md` 会被打包进发布压缩包）。
- `.gitignore`：忽略 `/target/`、`*.exe`、`*.exe.*`、`*.old`、`*.prev`、`*.bak`、`*.pdb`。

---

## 3. 核心架构与状态机

程序核心围绕 4 个独立 Win32 HWND 与一个消息驱动 + `50ms` 轮询控制器协作：

```mermaid
flowchart TD
    CTRL["Controller 隐藏消息窗口\n(AppState / 50ms WM_TIMER + Hotkey + Tray)"]
    TB["TabBar 顶栏窗口\n(WS_EX_TOPMOST | WS_EX_NOACTIVATE)\n40 DIP, 自绘 GDI+ 胶囊与矢量按钮"]
    PROXY["AnimProxy 动画快照替身\n(WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED)\n无 DWM 阴影/圆角"]
    EDGE["托管 Edge --app 窗口\n(Chrome_WidgetWin_1, WS_EX_TOOLWINDOW)\nDWMWCP_ROUND + 1px 描边"]

    CTRL -->|控制坐标与 Z-Order| TB
    CTRL -->|播放弹出/收起/切页快照| PROXY
    CTRL -->|唤醒/隐藏/裁剪顶部标题栏| EDGE
    TB -->|WM_TAB_* 消息| CTRL
```

### 3.1 `PanelState` 状态流转

- `Hidden` → 鼠标停留在 `[Trigger]` 顶边热区达到 `ShowDelayMs`（且非全屏 / 非暂停 / 非 `modal_open`）或热键触发 → `Showing`
- `Showing`（`use_proxy = true/false`）→ 若目标站点有匹配宽高的 `SiteSnapshot`，先显示不透明 `AnimProxy` 执行 `Pop`/`Slide`/`Reveal` 动画，当进度越过 `wake_threshold`（`Pop: 0.50` / `Slide: 0.68` / `Reveal: 0.75`）时在代理背后提前唤醒真实 `Edge` 与 `TabBar`，最后 `wait_vsync()` 撤下代理并锁定 `TabBar` 置顶 → `Shown`
- `Shown` → 点击标签 / 按 `Tab` / `Shift+Tab` → 截图当前站点，覆盖 `AnimProxy`（复合旧/新内容图 + 进程内实时渲染的新 `TabBar` 快照）在背后隐藏旧 Edge、拉起新 Edge 并聚焦 → `Switching` → `Shown`
- `Shown` → 鼠标移出面板超过 `HideDelayMs`（且未 `pinned`、非拖动中、非弹窗中）或按 `Esc` / 点击收起 / 触发热键 → `Hiding` → `Hidden`

### 3.2 关键全局原子状态与自定义消息（`src/main.rs` & `src/tabbar.rs`）

- 原子变量：`CONTROLLER_HWND`、`ACTIVE_EDGE_HWND`、`TABBAR_HWND`、`ENABLE_TAB_CYCLE`、`SWALLOWED_TAB_DOWN`、`SWALLOWED_ESC_DOWN`。
- `TabBar → Controller` 消息：`WM_TAB_SWITCH_SITE`、`WM_TAB_REFRESH`、`WM_TAB_TOGGLE_PIN`、`WM_TAB_HIDE_NOW`、`WM_TAB_NARROW`、`WM_TAB_WIDEN`、`WM_TAB_BEGIN_DRAG`（`0`=平移, `1`=左缘调宽, `2`=右缘调宽）、`WM_TAB_BEGIN_REORDER`、`WM_TAB_CONTEXT_MENU`。
- `Hook → Controller` 消息：`WM_APP_FOREGROUND_CHANGED`（`EVENT_SYSTEM_FOREGROUND`）、`WM_APP_CYCLE_SITE`（`Tab`/`Shift+Tab`）。

---

## 4. 已完成功能清单（截至 `v1.2.1`）

1. **零空白快照替身弹出/收起与切页（`v1.1.0`–`v1.1.1`）**：通过 `AnimProxy` 背后唤醒与进程内 `TabBar::render_snapshot()` 交接，消除冷唤醒空白、切换闪烁和 DWM 阴影残影；支持 `AnimStyle = Pop | Slide | Reveal`。
2. **Win11 浅色原生卡片风 & 双主题切换（`v1.2.0`）**：默认 `light` 主题（`#F3F5F8` 顶栏 `40px`、`#E6E9EF` 凹槽、`#FFFFFF` 激活胶囊、GDI+ 矢量线稿分组图标 + Tooltip、`DWMWCP_ROUND` + `1px` `#D8DEE6` 描边），支持在托盘菜单或 `[Appearance] Theme = light | dark` 一键切换浅/深主题。
3. **顶部切换栏全交互（`v0.1.0`–`v1.1.3`）**：
   - 标签点击秒切、多站点 `Tab` / `Shift+Tab` 循环切页；
   - 按住站点标签左右拖动实时调整顺序并写回 `config.ini` `[Sites]`；
   - 空白区域拖动水平移位（带边缘/居中 `14px` 吸附）、左右边缘/按钮调节宽窄；
   - 右键顶部栏支持：新增/编辑/删除网址（深/浅色原生弹窗，自动补全 `https://` 与推断名称）、调节触发区域、面板宽度与位置预设子菜单。
4. **顶部热区可视化编辑器（`v1.1.3`）**：主屏顶边半透明标尺，支持拖拽/划选水平范围、滚轮或按键微调 `1`–`50px` 物理高度、`右上 1/4 / 右上 1/2 / 顶部居中 / 整条顶部 / 跟随面板` 一键预设，结果原地写入 `config.ini`。
5. **键盘快捷操作与全屏避让（`v0.1.0`, `v1.2.1`）**：`Ctrl+Alt+Space` 全局显隐、弹出自动 UIA 聚焦网页输入框、无修饰键 `Esc` 一键收回面板、全屏游戏/视频自动暂停触发。

---

## 5. 开发避坑指南（关键 Win32 / GDI+ / DWM 不变量）

1. **前台 Edge 窗口绝对不能设为 `HWND_TOPMOST`**：一旦聚焦中的 Edge 被设为 TopMost，点击它时桌面窗口管理器会将其压在同样 TopMost 的 `TabBar` 之上导致顶栏闪烁或被遮挡。约定：**平时非聚焦且 `pinned` 时可临时 TopMost，一旦前台聚焦必须 `set_edge_topmost(hwnd, false)`**，让 Normal 层的 Edge 永远严格位于 TopMost 层的 `TabBar` 与 `AnimProxy` 之下。
2. **不要把 `TabBar` 的空白拖拽区改为返回 `HTCAPTION`**：若 `TabBar` 自行响应 `WM_NCHITTEST -> HTCAPTION`，Windows 内置移动循环会单独拖走 `TabBar`，导致顶栏与下方 `Edge` 窗口撕裂。必须继续通过 `HTCLIENT` + `WM_TAB_BEGIN_DRAG(0)` 在主循环 `step_drag` 中同步移动双窗口。
3. **GDI+ 与 GDI 颜色通道与绘制顺序**：
   - GDI+（`GdipCreatePen1` / `GdipCreateSolidFill`）使用 **ARGB (`0xAARRGGBB`)**；
   - GDI（`CreateSolidBrush` / `SetTextColor`）与 `DWMWA_BORDER_COLOR` 使用 **BGR (`0x00BBGGRR`)**；
   - 同一 `HDC` 上必须先 `GdipDeleteGraphics(g)` 再调用 GDI `DrawTextW` / `BitBlt`，否则混合渲染可能丢字或损坏缓冲。
4. **模态窗口打开时的防重入与层级保护（`modal_open`）**：打开编辑弹窗或热区编辑器时必须保持 `self.modal_open = true` 且先卸载键盘钩子，并在 `poll()`（Hidden 热区触发 + Shown 顶栏置顶检查）及 `WM_APP_FOREGROUND_CHANGED` 中跳过抢占，防止遮挡编辑器或吞掉输入框的 `Tab`/`Esc`。
5. **有符号屏幕坐标解析**：在 `WM_MOUSEMOVE` / `WM_LBUTTONDOWN` / `WM_LBUTTONUP` 中捕获鼠标后拖出窗口会产生负坐标，必须写 `(lparam & 0xFFFF) as u16 as i16 as i32`，切勿直接强转无符号整型。
6. **`Esc` 钩子过滤边界**：必须要求 **无任何修饰键**（排除 `Ctrl+Esc`、`Ctrl+Shift+Esc`、`Alt+Esc`、`Win+Esc`）且 `fg == active_edge`（不用 `is_owned_by_edge`，以免吞掉 Edge 打开的文件选择框等子对话框里的 `Esc`）或鼠标正悬停 `TabBar`。
7. **`TabBar` 保持 `DWMWCP_DONOTROUND`**：顶栏紧贴屏幕顶部并覆盖 Edge 上沿，只有底部的 Edge 窗口使用 `DWMWCP_ROUND`；若给 `TabBar` 开启圆角，底边接缝两侧会出现微小的缺角露底。

---

## 6. 仓库规范、配置保护与发布流程

### 6.1 `config.ini` 与本地运行规矩（非常重要）

- **`config.ini` 已被 Git 追踪，但本地工作区常带有用户的私人站点、宽高与位置配置（`git status` 常显 ` M config.ini`）。除非明确要修改默认仓库示例且经过确认，否则绝对不要执行 `git add -A` 或提交 `config.ini`，也不要提交任何 `.exe` 文件！**
- 始终只显式 `git add <具体源码或文档文件>`。

### 6.2 本地构建与测试命令（Windows PowerShell 5.1）

```powershell
# PowerShell 5.1 注意：不要用 &&，请用 ; 并检查 $LASTEXITCODE
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location 'D:\APP\TopHoverPanel'

# 运行全部 19 项单元测试（必须 0 警告）
cargo test

# 编译 Release 单文件（若根目录或 target\release\TopHoverPanel.exe 正在运行被占用，请换用 --target-dir）
cargo build --release
```

> **提示**：用户平时可能以管理员身份直接运行着 `D:\APP\TopHoverPanel\TopHoverPanel.exe` 或 `target\release\TopHoverPanel.exe`，非提权终端执行 `Stop-Process` 或覆盖运行中的 exe 会遇到 `Access is denied` / `os error 5`。此时可使用 `--target-dir <临时构建目录>` 验证 Release 编译并提示用户从托盘右键「退出」后再替换文件。

### 6.3 发布新版本标准流程

当需要发布新版本 `vX.Y.Z` 时，按以下步骤执行：
1. 更新 `Cargo.toml` 中的 `version = "X.Y.Z"`。
2. 在 `CHANGELOG.md` 顶部按 `## vX.Y.Z` 格式补充本次中文更新说明。
3. 如功能特性有较大变化，同步更新 `.github/workflows/release.yml` 中 `### 主要特性` 文案与 `README.md` / `README.zh-CN.md`。
4. 运行 `cargo test`（确保 `Cargo.lock` 版本号同步刷新且全部测试通过）。
5. 只暂存相关源码/版本文件（**跳过 `config.ini`**）并提交推送到 `origin main`。
6. 打附注标签并推送，由 GitHub Actions 自动完成测试、打包与 Release 创建：
   ```powershell
   git tag -a vX.Y.Z -m "TopPeek vX.Y.Z"
   git push origin vX.Y.Z
   gh run list --workflow=release.yml --limit 3
   gh run watch <run_id> --exit-status
   ```

---

## 7. 已知限制与后续建议优化项

### 7.1 当前已知限制

- 仅支持检测**主显示器**顶部边缘热区，不支持副屏顶部悬停或上下拼接显示器。
- 网页内自定义的脱离文档流浮层到达卡片外边界时会被窗口矩形裁剪（系统原生 `<select>` 不受影响）。
- 依赖系统已安装的 Microsoft Edge，若全部 Edge 进程被手动杀掉，下次触发会重新拉起。

### 7.2 推荐给 Codex 的后续技术改进方向

1. **`hotzone_editor.rs` 浅色主题适配**：当前 `hotzone_editor.rs` 仍为深色刻度条样式，可按 `Theme::Light | Dark` 同步接入 Win11 浅色面板配色，保持视觉统一。
2. **`main.rs` 模块拆分重构**：`src/main.rs` 目前已达 2545 行，建议将键盘/前台钩子 (`hooks.rs`)、面板状态机 (`panel_controller.rs` 或 `app.rs`) 从 `main.rs` 拆出，提升可维护性。
3. **完善双语文档与 `release.yml` 对比链接排查**：`README.md` / `README.zh-CN.md` 建议补充 `v1.2.1` 默认主题截图展示；另可排查 `.github/workflows/release.yml` 在打 Tag 触发时 `git describe --tags --abbrev=0 "$tag^"` 是否受标签检出方式影响导致部分新 Release 未附带 `compare/...` 链接。
4. **多显示器热区与 DPI 热插拔支持**：目前几何与热区只读取 `primary_monitor()`，后续可扩展为基于鼠标所在屏幕或配置指定显示器索引。
5. **开机自启与配置内一键开关**：当前通过 `shell:startup` 手动创建快捷方式，后续可在托盘菜单或设置弹窗中加入写 `HKCU\...\Run` 注册表的一键「开机自启」勾选框。

---

## 8. 给 Codex 的开场接手提示词模板

你可以直接把下面这段话作为第一条指令发给 Codex：

```text
请先完整阅读仓库根目录的 HANDOFF.md、CHANGELOG.md 和 Cargo.toml，了解 TopPeek (TopHoverPanel) v1.2.1 的架构、Win32/DWM/GDI+ 不变量以及提交规矩。

特别注意：
1. 本仓库是纯 Rust + 原生 Win32 + GDI+ + UIA 项目，禁止引入重型 GUI 框架，Release 单文件体积必须保持 < 1 MB。
2. 本地 config.ini 包含个人运行时配置（git status 中通常显示修改），绝对不要 git add / 提交 config.ini 或任何 .exe 文件。
3. 每次代码改动后请运行 cargo test（确保无编译警告）并将修改提交推送到 GitHub origin main。

阅读完后先用 PowerShell 确认 cargo test 通过、列出你的理解要点，并等待我的下一个需求。
```

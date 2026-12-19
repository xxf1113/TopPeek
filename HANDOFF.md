# TopPeek（TopHoverPanel）项目交接文档

> 代码基线：`v1.3.9`（标签 `v1.3.9`）
> 文档发布：`v1.3.10`（仅同步版本号与本交接文档，程序行为与 v1.3.9 相同）
> 整理日期：2026-12-20
> 适用平台：Windows 10/11 x64；纯 Rust + 原生 Win32 + GDI/GDI+ + DWM + UI Automation

本文面向后续接手开发、修复、发布和运维 TopPeek 的人员。它描述当前代码的真实实现、关键不变量、已经踩过的坑、构建与发布步骤，以及本机部署状态。功能说明以 [README.md](README.md) 为准，版本变化以 [CHANGELOG.md](CHANGELOG.md) 为准；两者与本文冲突时，以代码为准并回头修正文档。

---

## 1. 项目定位与当前状态速览

TopPeek 是一个贴靠屏幕顶部的 Edge 站点面板。鼠标移入主屏顶部热区后，程序把托管的 Microsoft Edge `--app` 窗口以动画方式带到屏幕中央；鼠标移出、前台切换到其他应用或进入全屏时自动收回。程序复用本机 Edge 登录态、Cookie 与扩展，并提供独立顶栏（站点切换、设置、刷新、置顶、调宽、收起）、托盘菜单、全局显隐热键、长按 Tab 站点切换器与原生设置窗口。

### 1.1 关键事实

| 项目 | 当前值 |
|---|---|
| 公开仓库 | <https://github.com/xxf1113/TopPeek> |
| 最新代码发布 | `v1.3.9`：<https://github.com/xxf1113/TopPeek/releases/tag/v1.3.9> |
| `v1.3.9` 标签提交 | `a7a6f1bce65998d93ef9e0fda05ffa8d85834abf`（代码提交 `56940bf` + Release 提交） |
| 当前 `Cargo.toml` 版本 | `1.3.10`（文档发布版本） |
| 自动化测试 | `38 passed`（`cargo test --locked`） |
| `v1.3.9` CI `TopPeek.exe` | 694,784 字节；SHA-256 `cd286ac9166a36c8a2d9a28fd1c8777706807865f551a301822618c5fb42261a` |
| `v1.3.9` CI ZIP | `TopPeek-v1.3.9-windows-x64.zip`，339,889 字节；SHA-256 `d0fcc6b8f9542c0181d6d6c15d386a897122fe6cce5dbca99c41dc5b0e75c8c8` |
| `v1.3.9` 发布工作流 | <https://github.com/xxf1113/TopPeek/actions/runs/50506953016>（全绿） |
| 开发仓库（唯一开发源） | `C:\Users\Administrator\Documents\Codex\2026-12-08\files-pasted-by-the-user-toppeek\work\toppeek-delivery` |
| 本机安装/部署目录 | `D:\APP\TopHoverPanel`（同时是 Project 默认工作台） |
| 运行中实例（交接时） | `D:\APP\TopHoverPanel\TopPeek.exe`，PID 78864，文件版本 1.3.9，2026-12-20 00:10 启动 |
| 本机配置 | `D:\APP\TopHoverPanel\config.ini`（个人布局 7 站点、宽 56%、高 76%、居中、热区 22–78%；工作区有未提交个人改动） |

> 命名说明：程序对外的可执行文件、托盘提示、窗口标题、PE 版本信息全部是 **TopPeek / `TopPeek.exe`**（自 v1.3.4 起）。仓库名、ZIP 名、文档一直叫 TopPeek；历史文档文件名里的 TopHoverPanel 只是旧名遗留，窗口类名与单实例互斥量仍保留 `TopHoverPanel*` 内部前缀（见 §7.2）。

### 1.2 近期版本演进（v1.3.3 → v1.3.10）

| 版本 | 主要变化 |
|---|---|
| `v1.3.3` | 长按 Tab 三列站点切换器、内嵌站点图标（7 种）、焦点稳定 300ms 模型、Obsidian 循环修复；**更名前最后一版**，资产仍叫 `TopHoverPanel.exe` |
| `v1.3.4` | Cargo 包/二进制改为 `TopPeek`；新增应用图标与 `RT_VERSION` 版本资源；首次真实跑通 MSVC `.res`（修 LNK1136）；README/工作流/文档同步；仓库内 `config.ini` 调优为个人布局（由用户提交 `92bd97f`） |
| `v1.3.5` | 应用图标换成用户提供的黑白线稿风（白底圆角方块 + 顶条 + 卡片 + 下箭头 + 浅灰投影）；托盘图标改为加载 EXE 内嵌资源 |
| `v1.3.6` | 顶栏刷新左侧新增齿轮设置按钮、托盘新增「设置...」；原生模态设置窗支持全局显隐热键可视化录制、冲突探测、恢复默认/清除、即时生效并保注释写回 |
| `v1.3.7` | 启动时后台串行静默预加载全部站点：工作线程 + 优先级队列 + 站点代次 + 屏外参数 + 300ms 错峰；新增 `PreloadAllSites` 配置与设置窗复选框 |
| `v1.3.8` | 捕获到新 Edge 窗口同一轮立即 `SW_HIDE`，`prepare_panel_window` 隐藏优先（缓解 Edge 忽略 `--window-position` 的闪现） |
| `v1.3.9` | 轮询收紧为 5ms；在隐藏状态下清除 `WS_MAXIMIZE`/`WS_MINIMIZE` 样式位，修复 Edge 以最大化创建窗口导致的几何异常 |
| `v1.3.10` | 仅版本号与本交接文档更新，无程序行为变化 |

### 1.3 三分钟上手

```powershell
# 唯一开发仓库
cd C:\Users\Administrator\Documents\Codex\2026-12-08\files-pasted-by-the-user-toppeek\work\toppeek-delivery

cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked                       # 期望 38 passed

$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --offline --locked  # 本机 GNU 工具链产物 target\release\TopPeek.exe
```

本机只有 `x86_64-pc-windows-gnu` 工具链（rustc/cargo 1.100.1），**没有 MSVC `link.exe` / `rc.exe`**；发布用的 MSVC 产物由 GitHub Actions 的 `windows-latest` 生成。不要把本机 GNU 构建的字节数/哈希当成 Release 资产。

---

## 2. 仓库、工作区与文件地图

### 2.1 两个目录的关系

| 目录 | 角色 | 注意 |
|---|---|---|
| `...\work\toppeek-delivery` | 唯一开发源，所有提交、标签、推送从这里发出 | `git status` 通常干净；`config.ini` 是仓库跟踪的个人调优示例，不要随意覆盖 |
| `D:\APP\TopHoverPanel` | 本机安装/运行目录 + 同一 Git 仓库的另一份检出（通过本地 fetch/reset 对齐到同一提交） | 同时存放 `TopPeek.exe`、`config.ini`、`Target` 构建缓存、`legacy\` 旧版 EXE 备份、快捷方式；**工作区 `config.ini` 常驻未提交个人改动** |

对齐安装目录的标准动作（务必遵守，见 §3.5）：先把 `D:\APP\TopHoverPanel\config.ini` 复制到临时目录 → `git fetch origin main --tags` → `git reset --hard origin/main` → 把备份的 `config.ini` 复制回来 → 替换 EXE → 启动。

### 2.2 关键文件

| 路径 | 说明 |
|---|---|
| `src/` | 全部 Rust 源码，共 12 个文件（见 §5） |
| `assets/app.ico` | 可执行文件/T 托盘图标源（62,709 字节，9 帧，见 §7.4） |
| `assets/site-icons/*.bgra` | 切换器内嵌的 7 种站点图标，每个固定 16,384 字节（64×64×4） |
| `tools/make_app_icon.py` | 应用图标生成脚本（Pillow；只在改图时运行，构建不依赖） |
| `build.rs` | 零依赖资源嵌入脚本：生成 MSVC `.res` 或 GNU `.rsrc` COFF 对象（见 §7.5） |
| `config.ini` | 仓库跟踪的配置示例（被用户调优为个人布局；`src/config.rs` 的 `DEFAULT_CONFIG_INI` 才是新用户默认模板） |
| `config.ini`（`D:\APP`） | 运行配置；包含用户个人设置，**不可被 reset 覆盖** |
| `README.md` / `README.en.md` | 中英文用户文档 |
| `CHANGELOG.md` | 版本日志；Release 工作流从中读取 `## vX.Y.Z` 作为更新内容 |
| `HANDOFF.md` | 本文 |
| `.github/workflows/release.yml` | 标签构建、打包、校验和与 GitHub Release 发布 |
| `TopPeek.lnk` / `TopPeek.ink` | 用户提交进仓库的快捷方式文件；`.lnk` 指向 `D:\APP\TopHoverPanel\TopPeek.exe`；`.ink` 是扩展名写错、Windows 不识别的 755 字节副本（历史遗留，未清理） |
| `D:\APP\TopHoverPanel\legacy\` | 旧 EXE 归档（TopHoverPanel 时代与 TopPeek 各版本） |

### 2.3 不应提交的内容

`/target/`、`*.exe`、`*.exe.*`、`*.old`、`*.prev`、`*.bak`、`*.pdb` 已在 `.gitignore`。`TopPeek.exe`、ZIP、`SHA256SUMS.txt` 属于发布资产，不进源码仓库。`D:\APP\TopHoverPanel\Target`、`legacy\` 仅本机存在。

### 2.4 `D:\APP\TopHoverPanel` 中保留的历史数据

- `stash@{0}`：`pre-align drift snapshot 2026-12-19 (v1.2.1 working tree, before v1.3.3+TopPeek alignment)` —— 对齐前旧 v1.2.1 工作区快照。
- `stash@{1}`：`menu guard experiment (unverified)` —— 旧 `main.rs` 的未验证实验（守卫分支改用 `DefWindowProcW` 兜底 + `TOPPEEK_INSTANCE_ID` 环境变量区分互斥量便于并行测试），未合入主线。
- 分支 `backup/v1.2.2-batch2`：更早的备份分支。
- `legacy\` 包含：`TopHoverPanel.exe`（v1.2.1 本地 + 图标重建）、`.old`、`.prev`、`TopPeek.exe.prev-local-build`、`TopPeek.exe.prev-v1.3.4` … `prev-v1.3.8`。

---

## 3. 构建、测试、发布与运维

### 3.1 本地静态检查（每次改动必跑）

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

当前测试分布（共 38）：`config.rs` 15、`tab_switcher.rs` 5、`main.rs` 4、`monitor.rs` 4、`hotzone_editor.rs` 4、`edge.rs` 3、`animator.rs` 2、`tabbar.rs` 1。

### 3.2 本地 Release 构建

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --offline --locked
# 产物：target\release\TopPeek.exe（本机 GNU 静态 CRT，约 706 KB）
```

`Cargo.toml` Release profile：`opt-level = "z"`、`lto = true`、`codegen-units = 1`、`panic = "abort"`、`strip = true`。工程依赖只有 `windows-sys = "0.59"` 与 `windows = "0.58"`，不引入新 crate；`build.rs` 只用标准库。体积目标 < 1 MB。

### 3.3 CI 工作流（`.github/workflows/release.yml`）

- 触发：推送 `v*` 标签，或手动 `workflow_dispatch`（可传 tag 名；默认 `v<Cargo.toml version>`）。
- 环境：`windows-latest`、Rust stable、`x86_64-pc-windows-msvc`、`RUSTFLAGS=-C target-feature=+crt-static`。
- 步骤：`cargo test --locked` → `cargo build --release --locked --target x86_64-pc-windows-msvc` → 打包 `dist\TopPeek.exe` 与 `README.md` 为 `TopPeek-<tag>-windows-x64.zip` → 生成 `SHA256SUMS.txt` → 从 `CHANGELOG.md` 抽取 `## <tag>` 小节作为更新内容（缺失则退回 git log）→ `gh release create/upload/edit`。
- CI 只跑测试，不跑 fmt/clippy；本地必须自己跑。
- MSVC 构建时 `build.rs` 走 `link.exe` + `.res` 分支；这是唯一真实检验 `.res` 格式的路径。

### 3.4 自动发布规则（用户指定，2026-12-19）

**每次任务完成后自动提交并发布 GitHub Release，无需再次询问；纯只读问答或用户明确表示不发布时除外。** 标准流程：

1. 在交付仓库完成改动，通过 §3.1 三项检查；涉及资源/构建时做 Release 构建与资源回读。
2. 补丁版本号 +1：同步 `Cargo.toml`、`Cargo.lock`；`CHANGELOG.md` 顶部新增 `## vX.Y.Z` 小节；更新本文件基线与受影响的 README/工作流固定文案。
3. 按明确路径 `git add`（不要 `git add -A`，避免带入个人 `config.ini`），分别提交代码与 `Release vX.Y.Z` 提交。
4. 创建附注标签：`git tag -a vX.Y.Z -m "Release vX.Y.Z" HEAD`；推送 `git push origin main` 与 `git push origin vX.Y.Z`。
5. 等待 Actions 成功：`gh run watch <id> --exit-status`；用 `gh release view vX.Y.Z` 检查草稿/预发布状态、资产列表与说明。
6. 下载资产核对：实算 SHA-256 与 `SHA256SUMS.txt`、GitHub digest 一致；ZIP 内 `TopPeek.exe` 与外置 EXE 同哈希且含 `README.md`；回读 EXE 的 `VersionInfo`（FileDescription/ProductName=TopPeek、FileVersion 与版本一致）。
7. 按 §3.5 部署到 `D:\APP\TopHoverPanel`，启动并确认进程版本；把部署目录同步到同一提交。

失败处理：若工作流在发布前失败（如 v1.3.4 首次 LNK1136），修复后把标签移到修复提交并强推重跑，或直接升到下一补丁版本；若 Release 已公开并发现功能缺陷，**优先补丁发新版（如 v1.3.7→v1.3.8→v1.3.9）而不是反复移动已公开标签**。

### 3.5 部署到本机的标准动作

```powershell
$dst = "D:\APP\TopHoverPanel"
# 1) 保存工作区个人配置（应用会写回；reset 会覆盖）
Copy-Item "$dst\config.ini" "$env:TEMP\config.backup.ini" -Force
# 2) 停掉正在运行的实例（运行中的 EXE 被锁，且单实例互斥量会让新进程直接退出 0）
#    尽量用托盘退出/向控制器 PostMessage WM_COMMAND ID_EXIT(1007)，让 Edge 子窗口被一并关闭；
Get-Process TopPeek -ErrorAction SilentlyContinue | Stop-Process -Force   # 兜底；强杀可能遗留隐藏 Edge 窗口
# 3) 归档旧 EXE 到 legacy\，复制 CI 产物
Move-Item "$dst\TopPeek.exe" "$dst\legacy\TopPeek.exe.prev-vX.Y.Z" -Force
Copy-Item "<下载目录>\TopPeek.exe" "$dst\TopPeek.exe" -Force
# 4) 对齐仓库并还原配置
cd $dst
git fetch origin main --tags
git reset --hard origin/main
Copy-Item "$env:TEMP\config.backup.ini" "$dst\config.ini" -Force
# 5) 启动并核对版本
Start-Process "$dst\TopPeek.exe" -WorkingDirectory $dst
(Get-Process TopPeek).Path; (Get-Item "$dst\TopPeek.exe").VersionInfo.FileVersion
```

要点：

- **`config.ini` 必须备份/还原**。`D:\APP` 的工作区配置含用户个人热键与布局，与 git 中跟踪的版本不同；`git status` 显示 `M config.ini` 是预期状态。
- 强杀 `TopPeek.exe` 不会执行 `shutdown_cleanup`，可能留下隐藏的 Edge `--app` 窗口；应优先用托盘退出或向控制器 `PostMessageW(hwnd, WM_COMMAND, 1007, 0)`。上一轮任务中一次强杀曾遗留隐藏 Edge 窗口，后通过枚举 `Chrome_WidgetWin_1` + `WS_EX_TOOLWINDOW` 隐藏窗口发送 `WM_CLOSE` 清理（注意这类窗口也包含 Edge 内部辅助窗口，能优雅退出就不要强杀）。
- 部署后本机配置若没有 `PreloadAllSites` 键，默认按 `1` 预加载全部站点——启动后内存会上升、任务栏托盘可见，但预加载窗口均隐藏。

### 3.6 发布相关已知坑

| 现象 | 根因 | 处理 |
|---|---|---|
| CI `link.exe` 报 `LNK1136: invalid or corrupt file`（指向 `app.res`） | 手写 `.res` 缺少 rc.exe 的 32 字节空哨兵条目，或 flags/`VERSIONINFO` 长度格式不对 | 见 §7.5；已修复并记录 |
| 新建标签指向旧提交 / 想重跑 | 标签已推送后本地又修了代码 | 发布未公开时可 `git tag -fa` + `git push origin vX.Y.Z --force`；已公开则发新补丁版本 |
| 新启动进程立刻退出、退出码 0 | 已有 `TopPeek` 实例持有单实例互斥量 `Local\TopHoverPanel_SingleInstance_v1` | 属于单实例保护；先退出旧实例（托盘或 WM_COMMAND 1007），再测试 |
| `D:\APP` 个人 `config.ini` 被覆盖 | 直接 `git reset --hard` 前未备份 | 见 §3.5；恢复备份或让用户重设 |
| 部署后资源管理器图标/版本显示旧值 | Explorer 图标缓存 | 在目录按 F5 或重启资源管理器 |
| Release 说明变成 git log 而非 CHANGELOG | `CHANGELOG.md` 顶部没有与标签完全一致的 `## vX.Y.Z` | 发版前同步标题 |

---

## 4. 运行架构、线程与消息

### 4.1 窗口与线程

| 对象 | 生命周期/样式 | 职责 |
|---|---|---|
| `TopHoverPanelController` | 隐藏消息窗口（标题 `TopPeek`），随程序运行 | 持有 `AppState`，接收定时器、托盘、热键、顶栏、切换器、钩子与后台线程消息 |
| `TabBar` | 顶层、`WS_EX_NOACTIVATE`、双缓冲 | 站点胶囊、设置/刷新/置顶/缩小/放大/收起按钮；拖动、边缘调宽、标签重排 |
| `TabSwitcher` | 顶层、工具窗口、`WS_EX_NOACTIVATE`、DWM 圆角 | 长按 Tab 的三列站点网格 |
| `AnimProxy` | 顶层、不可交互的分层快照窗口 | 动画期间遮住尚未准备好的真实页面，进度过阈值后交接 |
| 托管的 Edge 页面 | 独立 `msedge.exe --app` 窗口，按站点槽位保存 HWND | 承载网页、复用 Edge 登录态 |
| `TopHoverPanelSettingsDialog` / `TopHoverPanelSiteDialog` / 触发区编辑器 | 模态原生窗，各自独立消息循环 | 设置、网址增改、热区调整；模态期间 `modal_open=true` |
| 站点启动工作线程（每任务一个 `std::thread`） | `spawn_and_find_app_window`，只操作 Win32 不碰 `AppState` | 拉起 Edge、diff 捕获新 HWND、立即隐藏，`PostMessageW(WM_APP_SPAWN_DONE)` 回主线程 |
| 托盘 / 全局热键 / 按需事件钩子 | 随程序运行；键盘低级钩子按状态装卸 | 外部入口与 Tab/Esc 接管 |

顶栏与应用页面是两个独立 HWND。顶栏空白区域不能设为 `HTCAPTION`，拖动由控制器维护 `ActiveDrag` 同时移动顶栏与页面。

### 4.2 主线程消息循环

- 普通状态：`GetMessageW` 阻塞取消息 → `TranslateMessage` / `DispatchMessageW`。
- 动画/拖动/重排状态（`is_animating() || active_drag || tab_reorder`）：`PeekMessageW` 泵消息 + 每帧 `step_animation/step_drag/step_tab_reorder` + `wait_vsync()`。
- 模态弹窗（站点、设置、热区编辑器）在自身函数里跑嵌套 `GetMessage` 循环，阻塞控制器过程；`modal_open=true` 暂停自动收放、Tab 接管与预加载队列出队。
- 后台线程只投递消息；所有 `prepare_panel_window`、定位、焦点、配置、队列变更都在主线程完成。

### 4.3 定时器

| 常量 | ID | 周期/用途 |
|---|---:|---|
| `TIMER_POLL` | 1 | 50ms 轮询鼠标热区、面板几何、焦点/全屏、自动收起 |
| `TIMER_PRELOAD` | 3 | 启动后 150ms 触发一次 `enqueue_startup_preload` |
| `TIMER_TAB_HOLD` | 4 | 180ms 判定 Tab 长按 |
| `TIMER_PRELOAD_NEXT` | 5 | 后台预加载相邻站点 300ms 错峰（模态阻塞时交互任务用 120ms 重试） |

### 4.4 自定义消息一览

**键盘/前台钩子 → 控制器**（`WM_APP` 基址 0x8000）：

| 消息 | 值 | 含义 |
|---|---:|---|
| `WM_APP_FOREGROUND_CHANGED` | +30 | 前台窗口变化（WinEvent 钩子） |
| `WM_APP_TAB_HOLD_DOWN` | +31 | 首次按下 Tab，携带方向 |
| `WM_APP_TAB_HOLD_UP` | +32 | Tab 释放（wparam=1 表示确认/回车类） |
| `WM_APP_SWITCHER_NAV` | +33 | 切换器内方向移动 |
| `WM_APP_SWITCHER_CANCEL` | +34 | Esc 取消切换器 |

**启动工作线程 → 控制器**：

| `WM_APP_SPAWN_DONE` | +35 | wparam=request_id，lparam=原始 HWND（0 表示失败）。注意 33 已被切换器导航占用，所以没有按早期草案用 +33 |

**顶栏 `tabbar.rs` → 控制器**：

`WM_TAB_SWITCH_SITE` +20、`WM_TAB_REFRESH` +21、`WM_TAB_TOGGLE_PIN` +22、`WM_TAB_HIDE_NOW` +23、`WM_TAB_NARROW` +24、`WM_TAB_WIDEN` +25、`WM_TAB_OPEN_SETTINGS` +26、`WM_TAB_BEGIN_DRAG` +27（wparam：0 移动 / 1 左缘调宽 / 2 右缘调宽）、`WM_TAB_BEGIN_REORDER` +28、`WM_TAB_CONTEXT_MENU` +29。

**托盘 `tray.rs`**：`WM_APP_TRAY = WM_APP + 1`（回调消息）；命令通过 `WM_COMMAND` 的 ID 范围分发：

`ID_TOGGLE 1001`、`ID_REFRESH 1002`、`ID_PIN 1003`、`ID_PAUSE 1004`、`ID_OPEN_CONFIG 1005`、`ID_RELOAD_CONFIG 1006`、`ID_EXIT 1007`、`ID_EDIT_HOTZONE 1008`、`ID_TOGGLE_THEME 1009`、宽度 1010–1014、`ID_SETTINGS 1015`、位置 1020–1022、站点菜单 2000+idx。

**热键**：`WM_HOTKEY` wparam=`HOTKEY_ID`（1）。热键与 `RegisterHotKey`/`UnregisterHotKey` 全部在控制器线程。

**Tab 切换器**：`tab_switcher.rs` 的 `WM_SWITCHER_PICK`（鼠标点击格子）由控制器转给 `confirm_tab_switcher_index`。

---

## 5. 源码模块地图（v1.3.9 实际行数）

| 文件 | 行数 | 核心职责 | 修改关注点 |
|---|---:|---|---|
| `src/main.rs` | 3372 | 入口、单实例、消息循环、`AppState`、面板状态机、拖拽/调宽/重排、站点增删改、托盘命令分发、键盘/前台钩子、设置与热区调度、后台预加载队列 | 最大耦合点；改动常同时影响焦点、动画、钩子、配置与队列 |
| `src/tabbar.rs` | 1317 | 顶栏窗口、GDI+ 分段胶囊与矢量图标（含齿轮）、命中测试、Tooltip、边缘调宽、重排目标计算 | 绘制/命中/鼠标捕获/控制器消息必须一起检查 |
| `src/config.rs` | 1138 | INI 默认模板、解析、裁剪、旧值迁移、保注释写回、站点规范化、URL 名称推断、热键解析/反向构建/合法性校验 | 保持字段兼容与注释布局 |
| `src/hotzone_editor.rs` | 1158 | 顶部热区可视化编辑器：拖拽/划选/滚轮调高度/预设 | 几何值最终写回 `HotZone*`，模态期间暂停自动收放 |
| `src/tab_switcher.rs` | 839 | 长按 Tab 的三列站点网格、自适应布局、方向键/数字/鼠标、双缓冲、品牌图标匹配 | 布局钳位、按键状态与销毁清理易回归 |
| `src/settings_dialog.rs` | 790 | 设置模态窗：卡片分组布局、自绘热键录制框 `TopHoverPanelHotkeyBox`、合法性提示、冲突回调、复选框 | 录制态键盘直投与 `WM_SYSCHAR` 抑制；主题/DPI |
| `src/edge.rs` | 579 | Edge 探测、启动参数、工作线程捕获、`prepare_panel_window`、主题圆角、定位/显隐、刷新/关闭、输入模拟 | Edge 启动行为差异、窗口样式、线程边界 |
| `src/animator.rs` | 569 | 屏幕快照、动画代理窗口、Pop/Slide/Reveal、唤醒阈值、快速反向 | GDI 资源、透明层、窗口交接 |
| `src/dialog.rs` | 443 | 原生站点新增/编辑弹窗、主题、键盘导航 | 模态生命周期、输入校验 |
| `src/monitor.rs` | 327 | 主显示器信息、DIP 换算、工作区/热区/面板几何、全屏判定、缓动 | 物理像素 vs DIP、多屏假设 |
| `src/tray.rs` | 260 | 托盘图标（加载 EXE 资源 ID 1）、上下文菜单、宽度/位置子菜单 | 菜单命令一律回控制器 |
| `src/focus.rs` | 173 | 强制前台并验证结果、UI Automation 异步聚焦网页输入 | 必须检查 `GetForegroundWindow()` 实际结果 |
| `build.rs` | — | PE 图标/版本资源生成与链接参数（见 §7.5） | MSVC/GNU 双分支格式差异 |
| `tools/make_app_icon.py` | — | 从参考图比例绘制 9 档 ICO | 只在改图时运行 |
| `.github/workflows/release.yml` | — | CI 构建与发布 | 固定发版文案/路径 |

---

## 6. 核心状态与主要流程

### 6.1 `AppState` 字段分组（`src/main.rs`）

- 身份与配置：`controller_hwnd`、`cfg_path`、`cfg`、`edge_exe`。
- 站点数据：`site_hwnds: Vec<Option<HWND>>`、`site_snapshots: Vec<Option<SiteSnapshot>>`、`site_urls: Vec<String>`、`active_site`。
- 面板状态：`panel_state`、`current_top_y`、`anim_progress`、`pinned`、`paused`、`external_resize_dirty`。
- 鼠标/焦点：`hot_since`、`away_since`、`hot_rearm_required`、`edge_focused_since`、`focus_lost_since`、`focus_acquired_since_show`、`shown_at`、`cursor_entered_panel`、`insets`、`mon`、`geom`。
- 窗口对象：`tab_bar`、`tab_switcher`、`anim_proxy`、`tray`、`fg_hook`、`kb_hook`、`active_drag`、`tab_reorder`。
- 输入/模态：`modal_open`、`hotkey_registered`。
- **后台启动**：`active_spawn: Option<ActiveSpawn>`、`spawn_queue: VecDeque<SpawnJob>`、`next_spawn_id`、`site_generation`、`shutting_down`。

关联类型：

```rust
enum SpawnPriority {
    Interactive { show_panel: bool, activate: bool },
    Preload,
}
struct SpawnJob { site_idx: usize, url: String, generation: u64, priority: SpawnPriority }
struct ActiveSpawn {
    request_id: usize, job: SpawnJob, prev_foreground: isize,
    cancel: Arc<AtomicBool>, result: Arc<Mutex<Option<isize>>>, handle: Option<JoinHandle<()>>,
}
```

### 6.2 `PanelState`

`Hidden` → `Showing { start, from_progress, from_y, activate_on_finish, use_proxy, edge_woken }` → `Shown` ↔ `Switching { start, duration_ms }` → `Hiding { start, from_progress, from_y, use_proxy }` → `Hidden`。`Showing`/`Hiding` 保存反向动画所需进度与 Y 坐标。

### 6.3 弹出、焦点稳定与自动收起

1. 轮询判断热区、停留时长与 `hot_rearm_required`；`start_slide_in(activate)` 先 `refresh_monitor_geometry`，再 `ensure_site_window(idx, Interactive { show_panel: true, activate })`。
2. 若窗口未就绪：加入交互队列并返回，面板状态保持原样；`handle_spawn_done` → `on_interactive_window_ready` 会重新调用 `start_slide_in` 或 `present_site_window`。
3. 可用快照时用 `AnimProxy` 播 Pop/Slide/Reveal，进度过阈值（Pop/Slide 0.9、Reveal 0.85）唤醒真实窗口并交接；无快照时冷启动把真实窗口起点放在屏内几像素，避免 Chromium 认为完全遮挡而不绘制。
4. 展示后 `focus_shown_edge`：`force_foreground_window` 校验 `GetForegroundWindow()`；失败则给真实页面 `TopMost` 兜底。前台事件只记录时间戳，Edge 连续稳定 `FOCUS_STABLE_MS=300ms` 才置 `focus_acquired_since_show` 并撤销 TopMost（Obsidian 自定义标题栏循环的关键）。
5. 自动收起来源：鼠标离开超过 `HideDelayMs`；已稳定获得焦点后前台切走（`Alt+Tab`）；其他应用全屏且 `PauseOnFullscreen=1`；顶栏收起；退出清理。暂停条件：`pinned`、拖动、调宽、标签重排、左键按下、`modal_open`、长按 Tab 切换器展开。失焦触发隐藏后置 `hot_rearm_required`，鼠标仍在热区期间不重开。
6. `KeepOpenWhenFocused=1` 时 Edge 稳定持有焦点可覆盖普通鼠标移出规则；默认 0。

### 6.4 短按/长按 Tab

- 低级键盘钩子忽略 `LLKHF_INJECTED` 注入事件，程序模拟按键不会走这条逻辑，需真键盘验收。
- 前提：`ENABLE_TAB_CYCLE`、面板可见或鼠标在 TopBar、无 Alt/Win 修饰。
- 首次 `WM_KEYDOWN`：`TAB_IS_HELD.swap(true)` 去重，吞掉并启动 `TIMER_TAB_HOLD` 180ms；期间松开 → 取消定时器并 `cycle_site(forward)` 单步切站；超时 → `TabSwitcher` 展示，初始高亮下一站（Shift 为上一站）。
- 松开 Tab 确认、方向键移动、数字 1–9 直选、Enter 确认、Esc 仅取消切换器且面板保持展开；鼠标悬停/点击。`TAB_HOLD_DONE`、`TAB_IS_HELD`、`TAB_SWITCHER_OPEN` 在收起、重载、主题切换、模态打开、显示变化、退出时统一清理。
- 布局：默认三列；站点 ≤2 或可用宽度不足 72 DIP/格时两列；12 DIP 外内边距、8 DIP 间距、76 DIP 磁贴高度；非满行方向导航钳位到合法列。

### 6.5 动画与代理交接（`animator.rs`）

| 样式 | 表现 | 唤醒阈值 |
|---|---|---:|
| `Pop` | 20 DIP 位移 + 透明度 | 0.9 |
| `Slide` | 24 DIP 位移 + 透明度 | 0.9 |
| `Reveal` | 高度卷帘 | 0.85 |

代理不接收鼠标、无 DWM 外阴影，持续 `DwmFlush()` 对齐刷新；`SiteSnapshot` 释放时清理位图。快速反向从当前进度继续。修改动画需分别验收：已有页面、首次创建页面、快速反向、暗色桌面。

### 6.6 拖动、调宽、调高、标签重排、站点编辑

- 顶栏空白拖动（`WM_TAB_BEGIN_DRAG` 0）、左右边缘（1/2）由 `ActiveDrag` 同时移动顶栏与页面；鼠标捕获坐标按有符号 16 位解析。拖动/调宽期间暂停自动收起；松开后宽度/位置写回 `[Panel] Width/PosX`（`format_dimension` / `format_horizontal_pos`）。
- 标签重排：`TabReorderDrag`；`move_site_item(from,to)` 同步搬移 `sites/site_hwnds/site_snapshots/site_urls` 并修正 `active_site`，同时递增 `site_generation`、清空队列、为缺窗口站点重新入队。
- 顶栏右键菜单：新增网址 / 编辑当前 / 删除当前 / 调节触发区域 / 宽度与位置。新增站点在 `site_hwnds` 等 push 后递增代次并重新预热，然后 `switch_site(new_idx,false)`；编辑 URL 会关闭旧窗口、清空快照、递增代次；删除会 `close_edge_window` 并修正活动站点，若删除的是当前站点则请求交互窗口重新展示。
- 站点对话框（`dialog.rs`）与热区编辑器打开时 `modal_open=true`，结束后 `resume_spawn_queue()`。

### 6.7 设置窗口与全局热键录制（`settings_dialog.rs` + `main.rs`）

- 入口：顶栏右侧 `[设置][刷新][置顶] | [缩小][放大][收起]` 的齿轮按钮（`HitTarget::Settings`，`WM_TAB_OPEN_SETTINGS = WM_APP+26`）与托盘「设置...」（`ID_SETTINGS=1015`）。两者调用 `AppState::open_settings_dialog()`。
- 打开前：关闭切换器、`reset_tab_hold()`、`modal_open=true`、清空 `hot_since/away_since`、卸载键盘钩子、`UnregisterHotKey(HOTKEY_ID)` 并置 `hotkey_registered=false`（录当前热键不会触发面板）。
- 窗口：原生 `WS_POPUP|WS_CAPTION|WS_SYSMENU`，`WS_EX_TOPMOST|WS_EX_DLGMODALFRAME`，DWM 圆角 `DWMWCP_ROUND`、深浅色、Per-Monitor DPI 缩放、独立消息循环；白色/深灰卡片、标题「设置」、分区「快捷键」、录制框 + 「恢复默认」「清除」、提示标签、错误标签、「保存」「取消」，下方预加载复选框。
- 录制框：自绘子窗口类 `TopHoverPanelHotkeyBox`（不是 EDIT），`WM_LBUTTONDOWN` 进入录制态（蓝框 + 「请按下组合键...」）。录制态下模态消息循环把 `WM_KEYDOWN/WM_KEYUP/WM_SYSKEYDOWN/WM_SYSKEYUP/WM_SYSCHAR/WM_CHAR` 直接 `SendMessageW` 给录制框（否则 `IsDialogMessageW` 会把 Alt 组合当菜单输入吞掉）；`WM_SYSCHAR` 返回 0 消除系统蜂鸣。
- 键处理：单独 `Esc` 退出录制恢复旧值；无修饰 `Backspace/Delete` 清空为「未设置（已禁用）」；修饰键自身忽略；其他键用 `GetKeyState` 组成 `MOD_CONTROL/ALT/SHIFT/WIN`，`hotkey_from_vk` 生成 `HotkeySpec`，`is_valid_global_hotkey` 校验；合法则回显并退出录制，非法则红字提示原因。失焦 `WM_KILLFOCUS` 结束录制。
- 校验规则（`config.rs`）：`hotkey_from_vk` 与 `parse_hotkey` 互逆（A–Z、0–9、F1–F12、Space、Tab、Enter、Esc、`` ` ``）；修饰键顺序固定 Ctrl、Alt、Shift、Win，自动附 `MOD_NOREPEAT`。`is_valid_global_hotkey` 拒绝纯修饰键、无 Ctrl/Alt/Win 的非功能键（裸字母/数字/Space 等）、Alt+F4、Ctrl+Alt+Del、Win+L；允许带 Ctrl/Alt/Win 的组合及单独 F1–F12。
- 保存：`IDOK` 若草稿为 `Some(hk)` 调用闭包 `validate`（由 main 注入：在控制器线程 `RegisterHotKey(controller, HOTKEY_ID, hk.modifiers, hk.vk)` 试注册，成功立即 `UnregisterHotKey`；失败返回 false）→ 冲突时保持弹窗、红字「该热键已被其他程序占用，请更换组合」；通过或清空则返回 `SettingsDialogResult { toggle_hotkey, preload_all_sites }`。取消/关闭返回 `None`。
- 提交：保存 → 更新 `cfg.toggle_hotkey`，`update_ini_key(cfg_path, "Behavior", "ToggleHotkey", display 或 "")` 保注释写回；比较 `preload_all_sites` 变化则写 `Behavior/PreloadAllSites`，开启立即 `enqueue_preload_all()`，关闭只丢弃未开始的 Preload 队列项。之后无论保存/取消都 `register_configured_hotkey()` 重新注册，`modal_open=false`、恢复 TopBar 层级、`sync_keyboard_hook()`、`resume_spawn_queue()`。
- 已知验收边界：合成键盘注入（`keybd_event`/SendInput）的消息顺序与真实键盘不同，Alt 组合录制、真实热键占用冲突提示需用真键盘/真实占用程序人工确认。

### 6.8 后台串行预加载、插队与代次（核心新增）

- **启动**：主程序设置 `TIMER_PRELOAD=150ms`（条件：`PreloadAllSites || PreloadDefaultSite` 且站点非空）。到期 `enqueue_startup_preload`：`PreloadAllSites=1` → `enqueue_preload_all`（先活动站点，再按 0..len 顺序依次入队，跳过已有窗口/已排队/在途同站）；否则仅当 `PreloadDefaultSite=1` 时以 `Preload` 预热活动站点。
- **队列规则**（`queue_spawn_job` / `merge_spawn_priority` / `pop_runnable_spawn`，纯函数有单测）：
  - 同一站点最多一个排队项；重复 `Preload` 原位更新不改变顺序。
  - `Interactive` 请求：若同站已有排队项，合并优先级（`show_panel`/`activate` 取或）并 `push_front`；若同站正在 `active_spawn` 且代次相同，直接升级该在途任务的 `priority`；否则 `push_front` 新任务。
  - `Preload`：`push_back`。
- **出队**（`pump_spawn_queue`）：若 `active_spawn.is_some()`、`shutting_down` 或 `modal_open` 直接返回。循环调用 `pop_runnable_spawn(queue, site_generation, urls, has_window)`：丢弃代次不等、URL 已变、槽位已有有效窗口的条目；拿到可运行 job 且 `edge_exe` 存在后：记录 `GetForegroundWindow()`（仅 Preload 需要），分配 `request_id`，`thread::spawn` 调 `spawn_and_find_app_window(..., offscreen = is_preload)`；线程返回后若 `cancel` 为真则直接 `close_edge_window(raw)`，否则把结果写入 `result: Arc<Mutex<Option<isize>>>` 并 `PostMessageW(controller, WM_APP_SPAWN_DONE, request_id, raw)`。`active_spawn` 保存 job/handle/cancel/result。
- **工作线程**（`edge.rs`）：`snapshot_edge_windows()` 记录 before（`HashSet<isize>` 的 msedge `Chrome_WidgetWin_1` 顶层窗口），启动 Edge（`CREATE_NO_WINDOW`），对 `now - before - already_managed` 筛选：`IsWindowVisible`、无 owner、未 cloaked、`WS_CAPTION|WS_THICKFRAME`、非 `WS_EX_TOOLWINDOW`、尺寸 ≥200×150；**首次扫描不等待、之后每 5ms 轮询，最多 1600 次（约 8s）**；命中后立即 `ShowWindow(hwnd, SW_HIDE)` 并返回。后台 `offscreen=true` 会加 `--window-position=-32000,-32000`（但 Edge 在已有进程下常忽略，见 §9）。
- **完成**（`handle_spawn_done`）：校验 `active_spawn.request_id`；taken 后检查 `shutting_down`、`job.generation == site_generation`、`cfg.sites[job.site_idx].url == job.url`；无效则 `close_edge_window`（交互任务且 `show_panel` 且面板仍隐藏时 `finish_hide_cleanup`），然后 `advance_spawn_queue()`。有效则：`prepare_panel_window(hwnd, theme)` → `position_edge_window(hwnd, geom, mon.top - geom.vis_h, insets, false, false, None)` 归位到顶部隐藏坐标 → 存入 `site_hwnds[idx]`。
  - `Preload`：若面板 `Hidden`，检查前台是否被新 Edge 占用（`is_owned_by_edge(fg, hwnd)`），是则用 `prev_foreground`（有效窗口）`SetForegroundWindow` 恢复用户焦点。
  - `Interactive { show_panel, activate }`：`on_interactive_window_ready` → 若 `idx != active_site` 仅保留隐藏窗口；面板 `Hidden/Hiding` 且 `show_panel` → `start_slide_in(activate)`；面板 `Shown/Showing/Switching` → `present_site_window(idx, hwnd)`（有代理活动则 `position_behind` + `show_edge_notopmost` + `focus_shown_edge` 进入 `Switching`；否则更新顶栏、显示并聚焦、`Shown`、`mark_shown_cursor_state`、`sync_keyboard_hook`）。
- **错峰与插队**：完成后 `advance_spawn_queue`：队列非空时，队首是 `Interactive` 且非模态 → 立即 `pump_spawn_queue()`（模态中则 `SetTimer(TIMER_PRELOAD_NEXT, 120ms)` 重试）；队首是 `Preload` → `SetTimer(TIMER_PRELOAD_NEXT, 300ms)`；`WM_TIMER TIMER_PRELOAD_NEXT` 清定时器后 `pump_spawn_queue`。用户交互入队时 `ensure_site_window` 会直接 `pump_spawn_queue()`，若当前无在途任务立即执行交互任务，不必等 300ms。
- **代次失效**：`site_generation` 在 `move_site_item`、新增站点、编辑 URL 变化、删除站点、`reload_config` 时 `wrapping_add(1)` 并 `spawn_queue.clear()`；新增/编辑/删除/重排后如 `PreloadAllSites=1` 立即 `enqueue_preload_all()` 重新补齐缺窗口站点。在途旧代次任务不会被强杀，完成后在 `handle_spawn_done` 关闭新窗口并丢弃。
- **面板等待保护**：`poll` 的 `Shown` 分支若活动窗口暂时缺失/不可见，先 `has_pending_interactive(active_site)`（检查 `active_spawn` 与队列中同站同代次的交互任务）；有则直接返回保持面板/代理，不 `finish_hide_cleanup`。
- **`prepare_panel_window` 与最大化窗口**：工作线程已隐藏窗口；主线程 `ShowWindow(SW_HIDE)` 后在隐藏状态下清除 `GWL_STYLE` 的 `WS_MAXIMIZE(0x01000000)` / `WS_MINIMIZE(0x20000000)` 位，再应用 DWM 过渡禁用、主题圆角/边框、`WS_EX_TOOLWINDOW`、`SetWindowPos(SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_FRAMECHANGED)`。`position_edge_window` / `show_edge_notopmost` 仅在 `make_visible` 且窗口仍 iconic/zoomed 时才 `SW_RESTORE`（此时窗口本来就要显示）。
- **退出**：`shutdown_cleanup` 置 `shutting_down=true`、清空队列、`KillTimer(TIMER_PRELOAD_NEXT)`；若 `active_spawn` 存在，置 `cancel=true` 并 `join` 工作线程（取消路径下工作线程发现的新窗口直接关闭；若已写入 `result` 主线程也会关闭晚到 raw）；随后取消热键、卸钩子、销毁托盘/代理/切换器/顶栏、对每个 `site_hwnds` 调 `close_edge_window(WM_CLOSE)`。
- **实机行为与边界**：见 §9，尤其 Edge 忽略屏外位置、最大化和可见到隐藏 ≤1 帧的残余窗口。

---

## 7. 配置、站点、图标与 PE 资源

### 7.1 `config.ini` 结构与默认值

文件位置：EXE 同目录 `config.ini`（`config_path()`）。首次运行由 `load_or_create_config` 生成。`src/config.rs::DEFAULT_CONFIG_INI` 的默认值（新用户生效，与仓库跟踪的 `config.ini` 不同）：

| Section | Key | 默认 | 说明 |
|---|---|---|---|
| `Panel` | `Url` | `https://chatgpt.com` | `[Sites]` 为空时的兜底站点 |
| | `Height` | `72%` | 支持 `%`、`Full`（或像素） |
| | `Width` | `55%` | 支持 `Full`、`%`、像素 |
| | `PosX` | `Center` | `Right`/`Center`/`Left`/`%`/像素 |
| | `TitleBarCropDip` | `36` | 裁掉 Edge 标题栏的 DIP 高 |
| | `TabBarHeightDip` | `40` | 顶栏高度 DIP；0 隐藏 |
| `Appearance` | `Theme` | `light` | `light` / `dark` |
| `Sites` | `1..n` | `1=Muse\|https://muse.ai`、`2=ChatGPT\|https://chatgpt.com`、`3=Gemini\|https://gemini.google.com` | `序号=名称\|URL`；空名称从 URL 推断 |
| `Trigger` | `HotZonePx` | `2` | 顶部热区高度物理像素 |
| | `HotZoneStartPct` / `EndPct` | `75` / `100` | 热区水平范围 |
| | `ShowDelayMs` / `HideDelayMs` | `200` / `120` | 弹出停留 / 离开收起延时（裁剪到上限） |
| | `AnimDurationMs` | `160` | `0` 瞬间切换 |
| | `AnimStyle` | `Pop` | `Pop` / `Slide` / `Reveal` |
| | `BottomTolerancePx` | `8` | 防误收容差带 |
| `Behavior` | `PauseOnFullscreen` | `1` | 全屏应用时暂停隐藏 |
| | `ToggleHotkey` | `Ctrl+Alt+Space` | 标准或 AHK（`^!Space`）；空串/`none` 表示禁用 |
| | `KeepOpenWhenFocused` | `0` | Edge 聚焦时是否覆盖鼠标移出规则 |
| | `PreloadDefaultSite` | `1` | 旧开关：仅预热首站（当 `PreloadAllSites=0` 时生效） |
| | `PreloadAllSites` | `1` | **v1.3.7+**：后台静默预热全部站点；0 回退 `PreloadDefaultSite` |
| | `AutoFocusOnShow` | `1` | 展示/切站后 UI Automation 聚焦网页输入框 |
| | `EdgePath` | 空 | 留空自动探测 `msedge.exe` |
| | `EdgeProfile` | 空 | 如 `Default` / `Profile 1` |

解析细节：键名大小写不敏感、值 trim；`parse_ini` 维护 `raw_sites` 并按序号排序，空 `[Sites]` 回退 `Url`；热区结束必须大于起始；`HotZonePx`/延时/动画时长有上下限裁剪；旧默认组合 `HideDelayMs=300 && AnimDurationMs=220` 才迁移为 `120/160`，自定义值不动。`update_ini_key` 读-改-写保留 BOM、换行风格、注释与未知键；`save_ini_sites` 重写站点列表并保留其余内容。

仓库内跟踪的 `config.ini` 被用户调优为个人布局（`Height=76%`、`Width=56%`、`PosX=Center`、`TabBarHeightDip=36`、热区 `22–78%`、7 个站点、`ToggleHotkey` 留空；不含 `PreloadAllSites`，按默认 1 生效）。`D:\APP\TopHoverPanel\config.ini` 工作区另外把 `ToggleHotkey` 改成了用户自定义组合（未提交），部署时必须保留。

### 7.2 程序名

- 对外：Cargo 包 `TopPeek` → `TopPeek.exe`；托盘提示 `TopPeek - 顶部悬停网页面板`；控制器窗口标题 `TopPeek`；PE `VERSIONINFO`：`FileDescription`/`ProductName`/`InternalName`=`TopPeek`，`OriginalFilename`=`TopPeek.exe`，版本号来自 `CARGO_PKG_VERSION`。
- 内部保持不变：窗口类名 `TopHoverPanelController`、`TopHoverPanelTabBar`、`TopHoverPanelTabSwitcher`、`TopHoverPanelAnimProxy`、`TopHoverPanelProxy`、`TopHoverPanelSiteDialog`、`TopHoverPanelHotZoneEditor`、`TopHoverPanelSettingsDialog`、`TopHoverPanelHotkeyBox`；单实例互斥量 `Local\TopHoverPanel_SingleInstance_v1`。保留旧名是有意的：对用户不可见，并让新旧版本互相识别，避免同时运行两份控制器。
- `TopPeek.exe` 与配置同目录即可工作，改名不需要迁移配置；快捷方式需指向新 EXE。

### 7.3 站点图标（`assets/site-icons/*.bgra`）

每张 64×64、32 位 BGRA、16,384 字节。内嵌 7 种：Muse、Gemini、ChatGPT、DeepSeek、Telegram、Todoist、LiteMonitor。匹配在 `tab_switcher.rs` 基于站点名称与域名标签（Telegram 含 `telegram`/`t.me`；Gemini；ChatGPT 含 `chatgpt` 或 `openai`；DeepSeek/Muse/Todoist 名称或域名；LiteMonitor 含 `litemonitor`/`lite monitor`）。未知站点用确定性哈希调色板 + UTF-8 `chars().next()` 首字符徽章。新增内嵌图标：准备 BGRA → 加入资产 → 注册匹配 → 扩单元测试 → 检查明暗对比 → 看 Release 体积；不要在运行时联网下载。

### 7.4 应用图标 `assets/app.ico`

- 生成脚本 `tools/make_app_icon.py`（Pillow，仅重绘时手动运行）：`python tools/make_app_icon.py [--preview 目录]`；`--preview` 输出各尺寸 PNG 与明暗背景对照图。
- 视觉（v1.3.5 起）：白底圆角方块 + `#1A1A1A` 墨色描边，内部为顶部触发条胶囊、带 `#D6D6D8` 投影（相对卡片右移 3.6%、下移 4.0%）的面板卡片与向下箭头；比例从 2048 px 参考图量得并写在脚本顶部常量。
- 9 档：16、20、24、32、40、48、64、128、256 px；≤64 px 存 32 位 DIB（`_dib_frame` 含 AND mask），128/256 存 PNG。当前 ICO 62,709 字节。
- 小尺寸策略：<32 px 在目标像素网格上做像素对齐、去投影，并把描边顶条改为实心墨色圆角条（1 px 描边无法描述 2 px 高胶囊）；≥32 px 保留完整线稿与投影。
- 抗锯齿合成：RGB 画布圆角方块外侧填 INK 而非白色，再与单独 alpha 蒙版分别 Lanczos 缩放后合并，避免半透明边缘出现灰/白描边光晕。
- 托盘图标：`tray.rs::create_tray_hicon` 用 `LoadImageW(GetModuleHandleW(null), MAKEINTRESOURCE(1), IMAGE_ICON, SM_CXSMICON, SM_CYSMICON, LR_DEFAULTCOLOR)` 加载同一 EXE 资源 ID 1（`std::ptr::without_provenance::<u16>(1)`），不再自绘；`TrayIcon::drop` 调 `DestroyIcon`。

### 7.5 `build.rs`：PE 图标与版本资源（零新依赖）

rustc 不能自行附加 PE 资源，项目不引入 crate，`build.rs` 自己把 `assets/app.ico` 与 `VERSIONINFO` 转成链接器输入，`cargo:rustc-link-arg` 传给链接器；`rerun-if-changed=assets/app.ico|build.rs`。

- 资源：`RT_ICON(3)` 每帧一个（ID 1..N）、`RT_GROUP_ICON(14)` ID 1、`RT_VERSION(16)` ID 1；语言 `0x0409`。`VERSIONINFO` 含 `VS_FIXEDFILEINFO`（File/Product 1.3.x.0）与 `StringFileInfo` 字符串（FileDescription/FileVersion/InternalName/OriginalFilename/ProductName/ProductVersion）。
- **MSVC 分支**（`CARGO_CFG_TARGET_ENV=msvc`，CI 走这条）：输出 `OUT_DIR/app.res` 交给 `link.exe`。经微软 `rc.exe` 生成基准逐字节比对后确认必须满足：
  1. 文件以 **32 字节空哨兵条目**开头：DataSize 0、HeaderSize 32、类型/名称为序数 `0xFFFF 0x0000`，后 16 字节 0；
  2. 每个条目：`DataSize(u32) HeaderSize=32(u32) 0xFFFF type 0xFFFF id DataVersion=0 MemoryFlags(u16) Lang=0x0409 Version=0 Characteristics=0 data`，数据后按 DWORD 对齐补零；`MemoryFlags`：RT_ICON `0x1010`、RT_GROUP_ICON `0x1030`、RT_VERSION `0x0030`；
  3. `VERSIONINFO` 文本值的 `wValueLength` 是含结尾 NUL 的 UTF-16 字符数（不是字节数）；StringTable 键 `040904b0`；各块长度/对齐与 rc.exe 一致。
  缺哨兵或格式不符 → `link.exe` 报 `LNK1136: invalid or corrupt file`（v1.3.4 首次 CI 即因此失败）。资源生效前请用微软 rc.exe 生成基准比对（历史上用临时 `probe/res` 分支在 Actions 上跑 `rc.exe`，对比完即删）。
- **GNU 分支**（`x86_64`）：rustup 的 MinGW 工具链没有 `windres`，`build.rs` 自己组装带 `.rsrc` 段的 COFF 目标文件 `OUT_DIR/app_rsrc.o`：目录偏移是段内相对偏移（不重定位），仅 `IMAGE_RESOURCE_DATA_ENTRY.OffsetToData` 是 RVA，用 `IMAGE_REL_AMD64_ADDR32NB`（type 3）重定位到 `.rsrc` 节符号；机器 `0x8664`，节特征 `0x40500040`（16 字节对齐）。仅支持 x86_64。
- 校验：`PrivateExtractIcons` / `System.Drawing.Icon.ExtractAssociatedIcon` 回读各尺寸图标；资源树应含 `RT_ICON` 1–9、`RT_GROUP_ICON` 1、`RT_VERSION` 1；`(Get-Item exe).VersionInfo` 核对 ProductName/FileVersion。本机无 `link.exe`/`rc.exe`/`lld-link(.res)`，MSVC 分支只能由 CI 验证。

---

## 8. Win32 / GDI / DWM 不变量（修改相关代码必须保留）

1. **先确认焦点，再调整 TopMost。** API 返回成功不等于前台已切换，必须检查 `GetForegroundWindow()`；前台事件只记时间戳，稳定 300ms 后才撤兜底 TopMost。
2. **成功聚焦可回普通层，初次失败保留置顶兜底。**
3. **失焦隐藏需重新布防。** 失焦触发隐藏后鼠标仍在热区期间不重开。
4. **调宽/拖动/重排/左键按下期间禁止自动隐藏**；结束后清理焦点计时。
5. **收放同步所有可见层**（页面、顶栏、切换器、代理），任一残留即残影。
6. **全屏避让同时隐藏页面、顶栏、代理**；全屏判定不能把普通最大化/Obsidian 自定义标题栏当全屏。
7. **DWM 圆角按窗口设置**：Edge 页面 `DWMWCP_ROUND`，顶栏 `DWMWCP_DONOTROUND`。
8. **同一 HDC 不混用 GDI+ 与 GDI 生命周期**：先 `GdipDeleteGraphics` 再 GDI 文本/BitBlt。
9. **双缓冲**：自绘/对话框 `WM_ERASEBKGND` 返回 1，在内存 DC 完成后一次呈现。
10. **鼠标捕获坐标按有符号 16 位解析**，不能直接无符号移位。
11. **不用 `HTCAPTION` 替代联合移动**。
12. **钩子按状态装卸**，退出/模态时卸载并复位原子标志；忽略 `LLKHF_INJECTED`。
13. **Esc 只接管明确场景**（活动 Edge 主窗口前台或鼠标在 TopBar，无修饰键），避免吞输入法与子对话框。
14. **颜色字节序**：GDI+ `0xAARRGGBB`；GDI 画刷/文本/DWM 边框 `0x00BBGGRR`。
15. **Per-Monitor DPI 几何层换算**：窗口消息/鼠标为物理像素，内边距/圆角/图标 DIP，绘制或 Win32 调用前换算。
16. **后台启动只在线程内做无状态 Win32 操作**（枚举、捕获、立即隐藏）；`prepare_panel_window`/定位/焦点/配置/队列只能在控制器线程。
17. **`spawn_queue` 串行、一次一个 `active_spawn`**：`snapshot_edge_windows` 的 before/after diff 才能唯一对应新窗口。
18. **录制态键盘消息直接投递录制框并吞 `WM_SYSCHAR`**；否则 Alt 组合被 `IsDialogMessageW` 吞掉、系统蜂鸣。
19. **隐藏窗口不要通过 `ShowWindow(SW_RESTORE)` 取消最大化**（会重新可见）；用隐藏态清除 `WS_MAXIMIZE/WS_MINIMIZE` 样式位。
20. **对齐/重置安装目录前备份 `config.ini`**。

---

## 9. 已知限制、残余问题与技术债

### 9.1 后台预加载与闪窗（重点）

- Edge 在**已有 msedge 浏览器进程**时，`--app=url` 新窗口会复用进程并**忽略 `--window-position=-32000,-32000`**，甚至按最大化尺寸创建并把窗口放在可见屏幕（实测矩形 `(-7,-7,1721,975)` 或默认恢复尺寸 `(10,10,...)`）；实测 `CreateProcessW` 的 `STARTUPINFO.wShowWindow=SW_HIDE` 也会被 Edge 自己后续 `ShowWindow` 覆盖。
- 当前方案：工作线程 5ms 轮询，捕获候选后同轮 `SW_HIDE`；主线程隐藏态清 `WS_MAXIMIZE/WS_MINIMIZE` 再定位。实测 3 站 `about:blank` 15 秒采样全部隐藏、切换尺寸正确、退出清零；7 个真实站点约 7 秒预热完毕。**残余**：Edge 从自己调用 `ShowWindow` 到工作线程轮询发现并隐藏之间存在最多约一个轮询周期（实测采样偶尔在 1 秒边界命中 1 个可见窗口，可见时长应为 ≤1 帧量级）。若用户肉眼仍觉闪动，可考虑更重的方案（独立临时 profile 预热后移交、线程内同步 WinEvent/questionable hook、隐藏桌面/虚拟桌面）；当前没有采用。
- 预加载全部站点会显著增加 Edge 内存占用（7 个托管窗口）；用户可通过设置窗复选框或 `PreloadAllSites=0` 关闭（回退 `PreloadDefaultSite` 仅首站）。关闭时不会关闭已预热的窗口，只停止排队任务；已在途的 Preload 会完成。
- 预加载完成若发现 Edge 抢前台且面板隐藏，会恢复 `prev_foreground`；若原前台窗口已关闭/无效则保持现状。

### 9.2 其它用户层限制

- 热区只支持主显示器顶部，不支持副屏顶边/上下拼接；几何计算贯穿单屏假设。
- 网页内部超出窗口矩形的自定义浮层会被裁剪；网页原生 `<select>` 不受限。
- 托管 Edge 与网页进程生命周期联动，用户关闭页面后 TopPeek 按需重建。
- 内嵌站点图标只有 7 种，其他用首字符徽章。
- 设置窗当前只有「快捷键」分区（热键 + 预加载复选框），无滚动容器；窗口高度按内容固定 280 DIP。
- 程序托盘图标/文件名/版本资源只跟随 EXE，`TopPeek.lnk` 仍指向 `D:\APP\TopHoverPanel\TopPeek.exe`；仓库里的 `TopPeek.ink` 是无效残留。

### 9.3 维护层技术债

- `main.rs` 3372 行，窗口过程、状态机、输入、站点、托盘、热键、预加载队列高度集中；建议后续按「输入钩子 / 站点与 Edge 生命周期 / 面板状态机 / 预加载队列」拆分，但重构与功能修复分开提交并做实机回归。
- CI 只跑 `cargo test --locked`，未把 `fmt --check` / Clippy 设为门禁；MSVC `.res` 分支仅 CI 实际验证。
- 自动化测试只覆盖纯逻辑（38 项）；真实焦点竞争、DWM/TopMost、鼠标捕获、键盘低级钩子、Alt 热键录制、热键占用冲突、预加载闪窗只能实机/真键盘验收。
- 配置只有针对 `300/220` 旧默认的迁移，没有通用 schema 版本号。
- 热键录制的 `GetKeyState` 读取修饰键状态；极端情况下系统修饰键状态与队列消息不同步（合成注入时明显），真实键盘正常。
- 预加载窗口默认所有新增 Edge 窗口都会以 `Preload` 方式处理：Edge 自身弹出额外窗口（如登录弹窗）可能被误判为新 app 窗口；`spawn_and_find` 已过滤 owner/ToolWindow/大小/样式，但无法完全区分 Edge 自己弹出的其他顶层窗口。
- 文档/资产（`TopPeek.lnk/.ink`、仓库 `config.ini` 个人布局）随源码仓库提交；发布 ZIP 只含 EXE 与 README，不含配置与快捷方式。

---

## 10. 验收清单与故障排查

### 10.1 每次改动后的自动检查

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked          # 38 passed
$env:RUSTFLAGS = "-C target-feature=+crt-static"; cargo build --release --offline --locked
```

涉及 `build.rs`/`assets/app.ico` 时额外用 `PrivateExtractIcons` 回读 7 档图标并检查 `VersionInfo`。

### 10.2 手工验收清单（核心窗口/输入/预加载改动）

1. 空配置启动：仅自动探测 Edge；默认站点各只创建一个页面；`PreloadAllSites=1` 时数秒内所有站点在后台创建且桌面不出现连续白窗；不抢当前打字窗口焦点。
2. 启动 1 秒内（刚预热 1–2 站）立刻呼出面板并切到最后一个站点：界面不冻结，目标快速插队/升级并显示，其余站点继续安静补齐。
3. 短按 Tab / Shift+Tab 单步切站；180ms 内释放不弹切换器；长按 Tab 弹出三列切换器，方向/数字/Enter/鼠标/Esc 正常，Esc 只关切换器。
4. 从 Edge、普通应用、Obsidian 触发面板稳定不循环；稳定聚焦后 Alt+Tab 切走，页面/顶栏/代理全部隐藏；全屏应用进入时无顶栏残留；退出全屏可再触发。
5. 顶栏齿轮位于刷新左侧，浅/深主题与 100%/150% DPI 下居中清晰、Tooltip「设置」；点击打开设置窗；托盘「设置...」在面板隐藏时也能打开。
6. 设置窗：录制框点击后蓝框提示，按 `Ctrl+Shift+P` 实时回显；单独 Esc 退出录制；Backspace/Delete 清空；「恢复默认」回 `Ctrl+Alt+Space`；非法组合（裸字母、Alt+F4 等）红字提示；Alt 组合（`Ctrl+Alt+P`/`Alt+Space`）真实键盘录制无蜂鸣；保存时被占用热键红字冲突且不关窗；保存后 `config.ini` 注释完好、新热键立即生效；取消恢复原热键。
7. 设置窗复选框切换预加载开关并保存，`PreloadAllSites=0/1` 写回；0 时下次启动仅首站预热（或按 `PreloadDefaultSite`）。
8. 按住左键拖顶栏两边缘调宽并缓慢移出原热区：不自动收起，松开后尺寸持久化；标签重排后不重开已有窗口；增删/编辑站点后无孤儿 Edge 窗口。
9. 托盘退出：进程消失，任务管理器无残留托管 Edge 窗口（用 `WM_COMMAND 1007` 优雅退出验收，不要用强杀代替）。
10. 浅/深主题、DPI/分辨率变化后重触发，圆角、命中区、文本尺寸正确。
11. Pop/Slide/Reveal 三种动画正常，中途快速反向从当前进度衔接；有快照与冷启动无明显闪烁/透明面板。
12. 资源管理器/任务栏/托盘显示同一新图标，文件属性显示 TopPeek 与版本号。

### 10.3 故障排查速查

| 症状 | 优先检查 | 处理 |
|---|---|---|
| 新进程秒退、退出码 0 | 单实例互斥量是否已有实例 | 退出已有 TopPeek；测试用隔离目录也要先停主实例 |
| 启动后托盘没有图标/没有面板 | `View→` 资源 ID 1 是否加载成功、`TrayIcon::create` 返回值 | 确认 `assets/app.ico` 嵌入（`.rsrc` 含 `RT_GROUP_ICON 1`）；用 PrivateExtractIcons 验证 |
| 预加载只出现部分站点/一直少一个 | Edge 复用进程时机、`spawn_and_find` 是否超时（8s）、队列是否被旧代次清空 | 重新 `enqueue_preload_all`；查是否恰有弹窗/登录窗口被过滤；看 `active_spawn` 是否卡住（线程 join/取消路径） |
| 7 站启动有轻微闪动 | Edge 忽略 offscreen、轮询周期 | 已是 v1.3.9 最优轮询 5ms；若不可接受需换更重方案（§9.1） |
| 面板显示成全屏/最大化 | `prepare_panel_window` 是否清掉 `WS_MAXIMIZE`；是否错误 `ShowWindow(SW_RESTORE)` 后未重新定位 | 保留 §6.8 隐藏态清样式逻辑；在显示路径才 restore |
| 设置窗里 Alt 组合录不到/蜂鸣 | 录制态消息循环是否直投；`WM_SYSCHAR` 是否吞掉；真实键盘测试 | 检查 `settings_dialog.rs` 录制分支；不要用合成注入判定 |
| 热键保存后不生效 | `register_configured_hotkey` 是否被调用；`ToggleHotkey` 写回值是否为空 | `WM_HOTKEY` wparam==HOTKEY_ID；冲突探测后 reg 状态 |
| `config.ini` 注释丢失/个人设置被覆盖 | `update_ini_key` 写入；部署前是否备份 | 恢复备份；用 `update_ini_key` 而不是整文件重写 |
| 动画后只剩透明层/顶栏 | 代理是否退出、真实窗口是否可见、焦点是否稳定 | 查 `PanelState`、`AnimProxy::is_active`、`focus_acquired_since_show` |
| CI 构建失败 LNK1136 | `.res` 哨兵/flags/VERSIONINFO | 对照 §7.5；可在临时分支用 rc.exe 生成基准比对 |

---

## 11. 日常维护与扩展指南

- **新增设置项**：`Config` 加字段 + `DEFAULT_CONFIG_INI` 加注释默认值 + `parse_ini` 解析 + 设置窗加控件 + `SettingsDialogResult` 回传 + main 写回 `update_ini_key`；补解析单测。
- **新增顶栏按钮**：`tabbar.rs` 加 `HitTarget` 分支、`WM_TAB_*` 消息（确保不与 +20..+35 已用值冲突）、`recompute_layout` 顺序、Tooltip 数组、`draw_vector_icon` 分支、`WM_LBUTTONUP` 投递、`paint_tabbar_into_dc` 匹配、main 的 `controller_wnd_proc` 分发；浅/深主题与 Tooltip 一起检查。
- **新增资源/PE 信息**：修改 `build.rs` 按 MSVC `.res` 与 GNU COFF 两分支同步实现，并记得跑 CI 或本地以真实 `link.exe` 验证；不要假定 GNU 链接通过等于 MSVC 通过。
- **修改图标**：改 `tools/make_app_icon.py` → 生成 `assets/app.ico` → 预览明暗与 16/24/32 px → 重新构建验证 7 档回读；不要手改二进制 ICO。
- **热键相关**：`parse_hotkey` / `parse_vk` / `vk_label` / `hotkey_from_vk` 必须保持互逆；加键位要四处同步并扩单元测试。
- **文档同步**：版本/行为/资产/命令变化时更新 README（中英）、CHANGELOG、本文件；发版前检查 workflow 中固定中文文案是否仍准确（例如默认宽度/热键描述是否因默认配置变化而过时）。

---

## 12. 交接后建议的第一步

1. 阅读 §1、§3、§6.8、§7.5、§9，然后打开 `src/main.rs` 对照 `AppState` 与 `controller_wnd_proc`。
2. 确认 `D:\APP\TopHoverPanel` 当前运行版本与 `config.ini` 备份；不要在工作区有个人改动时执行硬重置。
3. 用真键盘重新验收 §10.2 第 6 项的 Alt 组合与占用冲突提示（这是上一轮遗留未实机覆盖的两项）；再用 7 个真实站点观察启动闪窗是否在可接受范围。
4. 若要修 bug：先写可重复现象（触发应用、鼠标路径、面板状态、是否全屏/置顶应用），从 Controller 状态与消息入口定位，再同时追踪真实页面/顶栏/切换器/代理/预加载队列的同步。
5. 修改后跑 §10.1、补手工场景，并按 §3.4 自动发布。
6. 新的长期约束/失效旧结论及时更新到本文对应章节。

> 最需要避免的四个做法：只根据截图判断焦点状态；在拖动/动画中间态提前清除 TopMost；把 CI 单元测试通过当作 Win32 实机行为已验证；在未备份 `D:\APP\TopHoverPanel\config.ini` 的情况下重置/对齐该目录。

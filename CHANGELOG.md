# 更新日志 (Changelog)

## v1.4.8
- **全局热键框选截图**：新增 `Ctrl+Alt+A` 截图发送热键（可在设置中修改或禁用），支持全虚拟桌面框选与尺寸提示；WebView2 模式下自动定位目标 AI 站点输入框并注入 `screenshot.png` 粘贴事件（不自动发送），失败时回退复制到剪贴板并托盘提示按 `Ctrl+V`；Edge 模式直接复制剪贴板并提示粘贴。
- **截图热键与目标站点设置**：设置「快捷键与行为」页新增截图发送热键录制、目标站点下拉选择和双热键冲突校验；配置新增 `ScreenshotHotkey`、`ScreenshotTargetSite`。
- **截图框选性能优化**：预生成压暗底图并复用全屏双缓冲与字体，拖动选区仅恢复选区原图并局部绘制边框、尺寸胶囊，消除拖动卡顿与首帧白闪。
- **重写中英文 README**：补充截图发送、设置中心、油猴脚本安装与 WebDAV 同步、自定义 Favicon、检查更新、数据位置及最新配置说明。

## v1.4.7
- **开机自启动开关**：设置窗口新增「开机时自动启动 TopPeek」，读写当前用户开机启动项，失败时托盘气泡提示。
- **顶栏滚轮调节透明度**：在顶栏滚动鼠标滚轮即可按 5% 步进实时调节面板不透明度（30%–100%），显示 1 秒胶囊提示，并写入 `config.ini` 的 `OpacityPct` 持久保存。
- **油猴脚本菜单入口**：接通 `GM_registerMenuCommand` / `GM_unregisterMenuCommand`，在顶栏右键菜单中以「油猴脚本菜单」子菜单显示并执行脚本注册的菜单命令。
- **自定义站点 Favicon 自动获取**：WebView2 模式下自动抓取未内置图标站点的 Favicon 并缓存到 `favicons` 目录；优先通过页面高分辨率图标栅格化为 128×128 PNG，跨域时回退 WinHTTP 下载，并防止低分辨率图标覆盖高清缓存。
- **Favicon 渲染优化**：三列切换器自定义图标增加白色圆角底与内边距，启用高质量缩放和半像素偏移提升清晰度；修复自定义图标背景透出彩色首字母底块的问题。
- **一键检查更新**：托盘菜单与设置窗口新增「检查更新」，通过 GitHub Release API 比较版本并打开下载页面；修复提示弹窗被置顶设置窗口遮挡的问题。

## v1.4.6
- **补充油猴脚本兼容层**：为脚本作用域新增 `GM_*`、`GM.*` 和 `unsafeWindow` 轻量兼容接口，支持本地存储、样式注入、菜单命令、通知、下载、剪贴板和基于 `fetch` 的 `GM_xmlhttpRequest`。
- **修复脚本执行时机与顶层 `this`**：用户脚本统一以 `window` 作为顶层 `this` 执行，修复 FileSaver 等依赖库初始化问题；`@run-at` 不区分大小写，页面已加载完成时 `document-end` / `document-idle` 脚本会直接执行，不再错过 `DOMContentLoaded`。
- **修复外部依赖下载网络问题**：WebDAV 与 `@require` 下载改用系统自动代理（Clash / Mihomo / 企业代理等），匿名依赖下载跟随安全 HTTPS 重定向，修复 GreasyFork / CDN 跳转导致的依赖加载失败。

> 以上用户脚本兼容功能仅适用于 WebView2；部分篡改猴专用 API 尚未支持。

## v1.4.5
- **自定义下载目录**：在「设置 → 高级」中选择文件夹，或输入绝对路径、相对 EXE 目录的路径。WebView2 模式下保存或重载配置即生效，清空后恢复 Windows 系统下载目录。
- **本地安装油猴脚本**：在「设置 → 高级」中安装或更新 `.user.js`，确认前可查看脚本名称、版本和匹配网址。
- **WebDAV 只读同步**：在「设置 → 脚本同步」中手动或定时检查 HTTPS 目录。优先读取独立的 `.user.js`，没有时读取最新的篡改猴 `backup-chrome-…Z.zip` 备份。账号和应用密码保存在 Windows 凭据管理器中。
- **管理同步脚本**：新增和更新需逐项确认，可在本地停用、启用或删除。云端文件消失时保留本地副本，手动安装的脚本优先。
- **修复 Picviewer CE+ 初始化失败**：支持按声明顺序加载 `@require` 依赖，首次下载前提示确认，之后复用本地缓存。

> 用户脚本仅适用于 WebView2。安装、更新或更改启用状态后请重启 TopPeek。仅允许可信脚本及依赖，部分篡改猴专用 API 尚未支持。

## v1.4.4
- **顶栏站点标签加入品牌图标**：Gemini、Muse、ChatGPT、DeepSeek、Telegram、Todoist 和 LiteMonitor 的图标显示在名称左侧，图文整体居中。空间不足时优先保留图标，未识别的站点仍显示名称。
- **更新 Muse 和 DeepSeek 图标**：顶栏与长按 `Tab` 打开的站点切换器共用新版透明图标，无需联网下载。
- **重绘六个顶栏按钮**：设置、刷新、图钉和收起采用统一的圆头细线；缩小和增大面板宽度改为向内、向外的双尖括号。
- **重写中文 README**：补充首次使用、快捷键和设置指南，说明 WebView2 登录状态、预加载上限及用户脚本的安装方式。

## v1.4.3
- **设置窗口视觉升级**：改用 `Microsoft YaHei UI`，增加页签标题与分割线，窗口调整为约 `640×468` DIP；数值输入框收窄并贴合单位提示。
- **现代化控件绘制**：保存、取消及辅助按钮统一使用 6 DIP 圆角自绘样式，支持主次按钮配色、hover / pressed 状态；输入框增加圆角边框与聚焦强调色；深色主题适配原生下拉框和复选框。
- **顶栏设置图标重绘**：改为六齿连续闭合圆角齿轮图标，保持与其他 14×14 DIP 工具图标一致的线宽与中心孔比例。
- **Windows 视觉与 DPI 清单**：嵌入 ComCtl32 `6.0.0.0` 及 `PerMonitorV2` 应用清单，改善原生控件视觉并声明高 DPI 行为。
- **设置交互与资源修复**：修复热键冲突提示切页后丢失、热区编辑器嵌套消息循环重入，以及设置窗口新增 GDI 字体未释放的问题。

## v1.4.2
- **WebView2 宿主支持轻量级用户脚本（`scripts/*.user.js`）**：启动时扫描 `%LOCALAPPDATA%\TopPeek\scripts\` 与 `TopPeek.exe` 同级 `scripts/`（后者优先覆盖同名脚本），解析 `@name` / `@version` / `@match` / `@include`（无 `@match` 时回退 `@include`，均缺失则跳过）；在站点首次创建 WebView2、`Navigate` 之前通过 `AddScriptToExecuteOnDocumentCreated` 注入，等价 `@run-at document-start`，脚本外层带 top-frame 守卫、`location.href` 精确正则校验、局部 `GM_info` 与 `try/catch`，OAuth 登录弹窗不注入；不新增任何 Cargo 依赖。
- **修复裸域名站点漏注入**：站点配置写为 `https://gemini.google.com`（无路径）时，`@match https://gemini.google.com/*` 也会命中并注入（Rust 侧做同源粗筛，精确路径仍由 JS 守卫把关）；注入前补 `UserScript: 注入 …` 日志，并增加 `document.documentElement` 就绪守卫，避免 `document-start` 时机过早导致脚本本体写 `:root` 变量时抛错。
- **内置示例脚本**：仓库存放 `scripts/gemini-web-enhancer.user.js`（Gemini 网页增强助手 v1.1.0），README 新增「用户脚本（WebView2）」章节说明目录、优先级与生效方式。

## v1.4.1
- **修复 OAuth 弹窗生命周期**：`NewWindowRequested` 自建弹窗在 `SetNewWindow` 成功后补 `SetHandled(true)`，显式声明由宿主弹窗承载新窗口；注册 `WindowCloseRequested`，页面 `window.close()` 时销毁弹窗，计数与 controller 清理统一留在 `WM_DESTROY` 只做一次；弹窗同样套用主题 / UA / 背景色与 DWM 圆角。
- **修复 `MaxPreloadSites > 0` 时切换站点白屏**：预加载上限改为按“已加载 + 在建”会话计数（活动站点占名额，但不受已加载会话占满名额的影响）；`PanelHost::set_active` 先释放借用再触发懒加载，`switch_site_webview` 改为先 `set_active` 再 `sync_web_sites`；补充 4 个单元测试。
- **修复加速键双触发与聚焦脚本**：`AcceleratorKeyPressed` 只处理 `KEY_DOWN`，`Tab` / `Esc` 不再一次按键转发两次；自动聚焦脚本过滤不可见 / 只读 / 搜索框，按“页面靠下 + 宽度大 + 提示词命中”打分，并把命中结果写入日志。
- **恢复 WebView2 面板弹出 / 收起动画**：面板宿主窗口加 `WS_EX_LAYERED`，与旧版 `AnimProxy` 共用同一套 `animation_frame` 曲线——淡入淡出、Pop / Slide 对称微位移与 Reveal 卷帘，支持动画中途反向折返；不再硬闪现或把整窗拖出屏幕顶部。
- **修复 WebView2 模式下顶栏右键菜单**：弹出菜单 owner 改为 TOPMOST 的面板窗口，不再被网页子 HWND 遮挡；补齐右键菜单“编辑 / 删除网址”的 WebView2 同步逻辑，菜单关闭后恢复面板前台焦点。
- **设置窗口升级为四页签统一配置中心**：原生 Win32 窗口约 `620×440` DIP（按 DPI 缩放、亮 / 暗双主题），左侧导航（外观与布局 / 触发与动画 / 快捷键与行为 / 高级）+ 右侧圆角卡片 + 底部「打开 config.ini」「保存」「取消」；面板宽高位置、顶栏高度、触发热区、显隐 / 动画延迟与风格、全局热键、行为开关、预加载上限、宿主引擎、便携模式与数据目录全部收拢到设置窗口，保存后写回 INI 并即时热生效（主题、布局、热键、预加载上限；宿主 / 数据目录提示重启后生效）。
- **其他**：清理 panel 窗口 `GWLP_USERDATA`、移除 `Cargo.toml` 的 UTF-8 BOM；`TabBarHeightDip` 解析上限放宽到 `80` 与设置窗口一致。

## v1.4.0
- **嵌入式 WebView2 宿主（PanelHost）**：面板不再托管 Edge `--app` 窗口，改为进程内直接承载 WebView2——独立无边框面板窗口（`WS_POPUP | WS_CLIPCHILDREN`、`WS_EX_TOOLWINDOW`、`DWMWCP_ROUND` 圆角与 `DWMWA_BORDER_COLOR` 边框色）、单一共享 `ICoreWebView2Environment`、每站点一个 `ICoreWebView2Controller`；切换站点只切 `SetIsVisible` + `SetBounds`，默认全站预加载（`[Behavior] MaxPreloadSites`，`0` = 不限），未改动的站点会话不会被销毁。
- **顶栏改为 PanelHost 子窗口**：顶部控制条的各类按钮、标签与拖动区域改为宿主面板的独立 `WS_CHILD` 子窗口，不再被网页子 HWND 遮盖（旧版单窗口自绘的结构瓶颈）；网页区固定在 `tab_bar_h..vis_h` 并四边内缩 `2px`，避免网页内容顶出 DWM 圆角。
- **`[Behavior] HostType=webview2|edge` 双后端可回退**：默认 `webview2`；旧版托管 Edge 窗口逻辑（`edge.rs`）完整保留，改为 `edge` 即回退到旧行为。
- **独立 WebView2 数据目录**：新增 `[Behavior] UserDataDir`（自定义路径，支持相对 EXE 目录）与 `[Behavior] Portable`（`1` = 放 EXE 同目录 `WebView2Data`，也识别同级 `portable.txt`）；默认 `%LOCALAPPDATA%\TopPeek\WebView2Data`，与 Edge 浏览器配置目录分离。
- **刷新与聚焦改用 WebView2 API**：顶栏刷新直接调用 `ICoreWebView2::Reload()`；“自动聚焦网页输入框”改为 `ICoreWebView2Controller::MoveFocus(PROGRAMMATIC)` + `ExecuteScript`，不再依赖 `SendInput` 模拟按键。
- **OAuth 弹窗与自动收起**：`NewWindowRequested` 使用 deferral 自建带 owner 的弹窗完成第三方登录，弹窗存活期间暂停自动收起；`AcceleratorKeyPressed` 对无修饰键的 `Tab` / `Esc` 置 `Handled(true)` 兜底（`WH_KEYBOARD_LL` 钩子仍保留为主路径）。
- **主题与 UA**：按 `[Appearance] Theme` 通过 `ICoreWebView2_13::Profile::SetPreferredColorScheme` 与 `ICoreWebView2Controller2::SetDefaultBackgroundColor` 同步浅色 `#FFFFFF` / 深色 `#181A1F`；使用标准桌面 Edge UA，关闭状态栏与缩放控件。
- **健壮性**：环境创建失败或 WebView2 Runtime 缺失时弹出托盘气泡提示并自动回退 Edge 模式，不崩溃；单实例互斥量保留（数据目录被浏览器进程独占，第二实例会直接退出）。

> **升级注意（必读）**
> 1. 首次升级到 v1.4.0 后，每个站点需要在面板里**重新登录一次**：WebView2 使用独立数据目录，不再继承本机 Edge 配置文件的登录态、Cookie 与扩展。后续登录状态在面板内持久保存。
> 2. v1.4.0 依赖 **Microsoft Edge WebView2 Runtime**（Windows 11 已内置，Windows 10 通常随 Edge 自动安装）。若运行时缺失或初始化失败，程序会弹出托盘气泡提示并自动回退到 `HostType=edge` 的旧版 Edge 窗口模式，网页仍可用。

## v1.3.6
- **顶栏与托盘设置入口**：顶部控制条在刷新按钮左侧新增 28×28 DIP 齿轮按钮（顺序为 `[设置] [刷新] [置顶] | [缩小] [放大] [收起]`），托盘菜单同步新增「设置...」，面板未展开时也可打开。
- **全局热键可视化设置**：新增原生模态设置窗（分组卡片式布局、浅/深主题、Per-Monitor DPI），可点击录制框直接按组合键，支持恢复默认 `Ctrl+Alt+Space` 与清除禁用；录制时处理 Alt 组合并抑制系统提示音，非法组合（裸字母、纯修饰键、Alt+F4、Ctrl+Alt+Del、Win+L 等）给红字提示。
- **冲突检测与即时生效**：保存时用 `RegisterHotKey` 试注册探测占用，被其他软件占用则不关弹窗并提示更换；保存后立即重新注册新热键，并以保注释方式写回 `config.ini` 的 `ToggleHotkey`（空串表示禁用）。新增 `hotkey_from_vk` / `is_valid_global_hotkey` 及对应单元测试。

## v1.3.5
- **全新应用图标**：按用户提供的参考图重绘为黑白线稿风——白底圆角方块配近黑色描边（`#1A1A1A`），内部是顶部触发条胶囊、带浅灰投影（`#D6D6D8`）的面板卡片与向下箭头；共 16–256 px 九档，32 px 及以上保留完整线稿与投影，16/20/24 px 做像素对齐、去投影并将顶条简化为实心墨条以保证任务栏与资源管理器小图标清晰。
- **托盘图标同步**：通知区域图标改为直接加载 EXE 内嵌的图标资源（`SM_CXSMICON` 尺寸），不再运行时自绘蓝色旧图标，与资源管理器、任务栏和窗口属性显示同一图案。

## v1.3.4
- **程序更名为 TopPeek**：可执行文件由 `TopHoverPanel.exe` 更名为 `TopPeek.exe`（Cargo 包名同步为 `TopPeek`），托盘提示改为 `TopPeek - 顶部悬停网页面板`，PE 版本信息资源写入 `ProductName` / `FileDescription` / `OriginalFilename` 均为 TopPeek，CI 产出的 EXE、发布说明和 README 一并更新。`config.ini` 仍与 EXE 同目录自动读取，无需迁移；窗口类名与单实例互斥量保留 `TopHoverPanel*` 内部前缀，不影响显示。
- **可执行文件图标**：为 `TopPeek.exe` 内嵌多尺寸应用图标（16–256 px，与托盘图标同一蓝底圆角方块＋顶部触发条＋下探面板视觉），资源管理器、任务栏和快捷方式不再显示 Windows 通用程序图标。图标源文件为 `assets/app.ico`，由 `build.rs` 在构建时自动嵌入，不引入新依赖；需要重绘时运行 `tools/make_app_icon.py`。

## v1.3.3
- **新增站点图标**：长按 `Tab` 切换器新增 Todoist 与 LiteMonitor 图标，分别匹配 `todoist` 名称或 `todoist.com` 域名，以及 `LiteMonitor` / `Lite Monitor` 站点名称。

## v1.3.2
- **Obsidian 触发循环与透明面板修复**：当 Edge 面板从自定义标题栏应用（如 Obsidian）前台触发时，避免短暂焦点抖动误触发自动收起；仅在 Edge 连续稳定获得焦点 `300ms` 后才启用失焦收起。自动聚焦失败时保持真实页面置顶，并且失焦收起的同一次悬停不会再次打开面板，鼠标离开热区后才会重新允许触发。

## v1.3.1
- **默认布局调整**：新安装默认使用屏幕宽度 `55%` 的面板，并水平居中显示。
- **Edge 冷启动多标签页修复**：移除与 `--app=URL` 冲突的 `--new-window` 参数，并禁用 Edge 会话恢复和崩溃恢复气泡，避免 TopPeek 启动应用窗口时把 Muse、Gemini、ChatGPT、DeepSeek 等历史托管站点恢复成多个普通标签页。
- **更快的鼠标移开收起**：自动收起等待从 `300ms` 缩短为 `120ms`，动画时长从 `220ms` 缩短为 `160ms`；旧版仍保留默认 `300/220ms` 的配置会自动迁移，自定义动画参数保持不变。

## v1.3.0
- **长按 `Tab` 三列站点切换器**：保留短按 `Tab` / `Shift+Tab` 立即单步切换，长按约 `180ms` 弹出居中三列磁贴网格；支持方向键、数字键、`Enter`、鼠标悬停与点击选择，松开 `Tab` 立即确认，按 `Esc` 仅取消选择。
- **品牌图标与高 DPI 绘制**：Muse、Gemini、ChatGPT、DeepSeek、Telegram 使用参考图中的原生品牌图标，未知站点继续使用首字母徽章；图标内嵌至 EXE，并适配浅色/深色主题、Per-Monitor DPI、DWM 圆角与 GDI+ 双缓冲绘制。
- **切换器状态兜底**：切换器展开期间暂停自动收起，并在面板滑出、配置重载、主题切换、模态框打开、显示变化和程序退出时统一清理键盘状态与定时器。

## v1.2.5
- **宽度拖拽自动收起修复**：鼠标按住、左右宽度拖拽和标签拖拽期间暂停焦点自动收起，并在交互开始与结束时清理旧焦点计时，避免拖动边缘调整宽度时面板突然收回。

## v1.2.4
- **顶部栏图标优化**：刷新按钮改为方向正确的逆时针圆箭，宽度缩小与放大按钮改为左右双向箭头，分别清晰表示同时向内收拢和向两侧扩展。

## v1.2.3
- **焦点切换自动收起修复**：面板展开后通过 `Alt+Tab` 切换到其他应用时，即使鼠标仍停留在面板或顶部热区，也会在 `HideDelayMs` 后自动收起。
- **全屏应用残留修复**：切换到全屏应用时立即隐藏 Edge 面板、顶部切换栏和动画代理，避免全屏应用上方残留顶部栏；弹窗、拖动和标签重排期间保持原有避让行为。

## v1.2.2
- **更流畅的显隐动画**：默认 `Pop` 改为 20 DIP 固定尺寸短滑＋淡入，`Slide` 改为 24 DIP 短滑＋淡入，并采用更柔和的三次缓动，避免动画前段跳变与收起突然消失。
- **快照绘制与反向连续性优化**：动画快照改为预合成并复用 GDI 位图，仅在位置或透明度实际变化时更新代理窗口；快速反向显隐时从当前画面连续过渡，并适配高 DPI 显示。

## v1.2.1
- **`Esc` 一键收回面板**：面板展开且网页处于前台，或鼠标悬停在顶部切换栏上时，按下 `Esc` 即可立即收回面板；仅响应无修饰键的单独 `Esc`，不影响网页内 `Shift+Esc`、`Ctrl+Esc` 等组合键与输入法取消操作。
- **键盘钩子按需启用**：单站点配置下也会安装键盘钩子以支持 `Esc` 收回（`Tab` / `Shift+Tab` 循环切换仍仅在多站点时启用）；新增/编辑网址等弹窗打开期间自动暂停键盘钩子，避免干扰弹窗内的按键操作。

## v1.2.0
- **Win11 浅色原生卡片风（方案 A）**：默认切换为 `#F3F5F8` 浅灰白顶栏（默认高度 `40px`）+ `1px` `#E5E8EE` 底部分割线，托管 Edge 窗口接入 Win11 原生圆角（`DWMWCP_ROUND`）与 `1px` `#D8DEE6` 柔和外边框，自然融入浅色网页。
- **分段胶囊标签与 GDI+ 矢量分组图标**：左侧改用 `#E6E9EF` 圆角凹槽 + `#FFFFFF` 悬浮胶囊标签（微投影 + 半粗体 `#1F2328`）；右侧按钮统一 `28×28px` 并按页面/状态操作（刷新、置顶蓝底实心高亮）与窗口操作（缩小、放大、收起红底悬停）以 `1px × 14px` 竖线分组，全部采用 GDI+ 抗锯齿矢量线稿绘制并补充标准 Win32 Tooltip 提示。
- **浅/深双主题切换**：新增 `[Appearance] Theme = light | dark` 配置（默认 `light`），支持在系统托盘一键切换浅色/深色主题并同步应用至顶栏、弹窗与窗口边框。

## v1.1.3
- **可视化调节鼠标触发区域**：在顶部切换栏右键菜单及系统托盘菜单新增「调节触发区域...」，支持在主屏幕顶边半透明标尺上直接拖拽调整触发水平范围（`HotZoneStartPct` / `HotZoneEndPct`）、空白处划选区域、滚轮或 `−`/`+` 调节触发像素高度（`HotZonePx`），并提供「右上 1/4 / 右上 1/2 / 顶部居中 / 整条顶部 / 跟随面板」快捷预设，确定后即时生效并保存至 `config.ini`。
- **顶部切换栏右键新增「面板宽度与位置」**：将托盘菜单中的面板宽度预设（24% / 35% / 50% / 75% / 100%）与停靠位置（贴靠右上角 / 水平居中 / 贴靠左上角）同步加入顶部切换栏右键子菜单，操作更顺手。

## v1.1.2
- **标签页拖动排序**：在顶部切换栏按住任意站点标签左右拖动即可实时调整顺序，松手后自动保存至 `config.ini`，不中断当前网页会话。
- **右键新增 / 编辑 / 删除网址**：右键点击顶部切换栏（空白处或站点标签）弹出快捷菜单，支持通过内置深色弹窗新增、编辑或删除网址，自动补全 `https://`、按域名推断默认名称并即时生效。

## v1.1.1
- **修复切换标签页闪烁**：切换站点标签时启用不透明快照替身平滑交接，避免切换瞬间的画面闪烁。
- **优化窗口层级与进程内顶部栏快照**：保持前台 Edge 窗口处于普通置顶层之下，并改为进程内直接渲染顶部切换条快照，彻底解决标签切换时的闪烁与错层问题。

## v1.1.0
- **零空白快照替身弹出动画**：引入不透明快照替身并在背后提前唤醒 Edge 窗口，解决弹出时先出现空白的问题；默认启用 `C2 (Pop)` 动画，支持在 `config.ini` 中配置 `AnimStyle = Pop | Slide | Reveal`。
- **去除弹出四周阴影**：禁用窗口 DWM 外阴影，消除弹出时面板四周的阴影残留。
- **修复顶部切换栏闪烁并统一图标尺寸**：消除首次启动或闲置一段时间后再弹出时的顶部栏闪烁，统一 `Segoe Fluent Icons` 工具按钮尺寸。
- **双语文档**：新增英文主 `README.md`，中文说明迁移至 `README.zh-CN.md`。

## v0.1.0
- **首个公开发布版本**：基于 Rust 原生 Win32 单文件（`< 1 MB`，静态链接 CRT）的 Windows 11 顶部悬停网页面板。
- **核心能力上线**：支持托管本机 Microsoft Edge `--app` 窗口复用登录态、顶部右侧 1/4 悬停触发与 DWM 动画、弹出即聚焦网页主输入栏、极简顶部切换条（图钉固定、拖拽移动、左右边缘调节宽窄）、`Tab` / `Shift+Tab` 与 `Ctrl+Alt+Space` 快捷键以及全屏避让。
- **自动化构建与发布**：接入 GitHub Actions 自动编译与 Release 打包流程。

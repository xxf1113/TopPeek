# TopPeek

**不用切到浏览器，随手问 AI、查资料、记待办，还能框选截图直接贴进对话。**

TopPeek 是一个从 Windows 屏幕顶边滑出的网页面板。写文档、开会或敲代码时，把鼠标贴到屏幕顶边，或按 `Ctrl + Alt + Space`，常用网页就会出现在当前窗口上方。鼠标移开后面板自动收起，手头的工作不被打断。

[下载 Windows 安装版 / 最新 Release](https://github.com/xxf1113/TopPeek/releases/latest) · [单文件便携版 TopPeek.exe](https://github.com/xxf1113/TopPeek/releases/latest/download/TopPeek.exe) · [更新日志](https://github.com/xxf1113/TopPeek/blob/main/CHANGELOG.md) · [English](https://github.com/xxf1113/TopPeek/blob/main/README.en.md)
<img width="1434" height="1094" alt="image" src="https://github.com/user-attachments/assets/a473d74b-5a84-4ce9-842c-b65a18e92b2d" />
<img width="978" height="373" alt="file-20261223161756118" src="https://github.com/user-attachments/assets/0c724847-9d50-4620-b3ea-dcde91076e0e" />
#### 长按tab

![zdOCkQ9ZaQaswD8LgpQfGlL0Gca](https://cdn3.ldstatic.com/original/4X/f/6/d/f6dbe9a0d3a15ddb1b63cc87996a1050feea82ea.png)


## TopPeek 能做什么

- **问 AI、记待办、查资料**：把 ChatGPT、Gemini、DeepSeek、Todoist、文档站等常用网页放在一起，不用在多个浏览器窗口间来回切换。TopPeek 直接打开网站页面，不需要给它配置模型 API Key。
- **全局热键呼出**：默认按 `Ctrl + Alt + Space` 随时展开或收起面板；也可以把鼠标贴到主显示器顶边热区触发（默认跟随面板水平居中，宽度 `55%`，即 `22.5%–77.5%`）。
- **截图直接发给 AI**：默认按 `Ctrl + Alt + A` 框选屏幕区域，TopPeek 会展开指定站点，并尝试把截图粘贴进网页输入框，不会自动按回车发送。
- **多站点切换**：点击标签、短按 `Tab` / `Shift + Tab` 切换站点；长按 `Tab` 弹出三列磁贴切换器，适合收藏了较多站点时快速定位。
- **固定与缩放**：点击图钉把面板固定在屏幕上；拖动顶栏空白处调整水平位置，拖动左右边缘调整宽度；在顶栏滚动滚轮还能调节面板不透明度。
- **设置中心**：主题、布局、触发区、动画、全局热键、开机自启动、WebView2 宿主、数据目录、下载目录、油猴脚本和 WebDAV 同步都可以在图形界面中调整。
- **轻量油猴脚本支持**：WebView2 模式下可直接安装 `.user.js`，也可从 WebDAV 只读同步脚本；支持 `@require` 依赖确认与缓存、常用 `GM_*` / `GM.*` 接口以及顶栏右键「油猴脚本菜单」。
- **自定义站点图标**：内置 Gemini、Muse、ChatGPT、DeepSeek、Telegram、Todoist 和 LiteMonitor 图标；其他站点在 WebView2 模式下会自动抓取并缓存 Favicon。
- **检查更新**：托盘菜单和设置窗口都提供「检查更新」，有新版本时打开 GitHub Release 页面供下载。

## 第一次使用

1. **安装或运行程序**：推荐在 [Releases](https://github.com/xxf1113/TopPeek/releases/latest) 下载 `TopPeek-*-setup-x64.exe` 安装版（默认免管理员权限安装，配置与数据保存在 `%LOCALAPPDATA%\TopPeek\`）；也可以直接下载单文件便携版 `TopPeek.exe`，放进有写入权限的固定文件夹双击运行（首次运行会在同目录生成 `config.ini`）。
2. **展开面板**：把鼠标贴到**主显示器顶边**（默认跟随面板水平居中，即 `22.5%–77.5%` 区域），停留约 200 毫秒；也可以直接按 `Ctrl + Alt + Space`。
3. **安排站点**：在顶栏右键 →「新增网址」，加入常用的 AI 网站、待办清单或文档站。拖动标签可以调整顺序，右键已有标签可以编辑或删除。
4. **收起面板**：鼠标移开约 120 毫秒后自动收起。想对照原文慢慢看，先点图钉固定；需要立即收起时按 `Esc` 或点顶栏右侧的收起按钮。

> **运行环境**：Windows x64，推荐 Windows 11。默认使用 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)（Windows 11 通常已预装）。首次打开站点时可能需要在面板中登录；默认使用独立的 WebView2 数据目录，不继承 Edge 浏览器的登录状态。WebView2 不可用时可回退到旧版 Edge 窗口模式。

## 日常操作与快捷键

| 想做什么 | 怎么操作 |
| --- | --- |
| 展开 / 收起面板 | 鼠标贴近顶部热区，或按全局显隐热键 `Ctrl + Alt + Space`；面板内按 `Esc` 或点顶栏收起按钮也可以收起。 |
| 截图发送到 AI 站点 | 按 `Ctrl + Alt + A`（可在设置中修改或禁用），拖动选择一个屏幕区域，松开鼠标后自动展开目标站点并尝试粘贴图片。 |
| 在站点之间切换 | 面板获得焦点或鼠标位于顶栏时，短按 `Tab` 下一站、`Shift + Tab` 上一站，也可以直接点击标签。 |
| 快速打开多个站点之一 | 按住 `Tab` 约 180 毫秒打开三列切换器；方向键移动、数字键 `1`–`9` 直选、`Enter` 或松开 `Tab` 确认，`Esc` 取消。 |
| 固定面板 / 调整宽度位置 | 点击顶栏图钉固定；拖动顶栏空白处水平移动，拖动左右边缘调整宽度；再次点击图钉恢复自动收起。 |
| 调节面板不透明度 | 鼠标位于顶栏时滚动滚轮，每次调整 5%，范围 30%–100%，顶栏会短暂显示当前百分比并自动写入 `config.ini`。 |
| 管理网址和脚本菜单 | 右键顶栏空白处或标签，可新增、编辑、删除网址，调节宽度位置和触发热区；安装了带菜单的油猴脚本时会显示「油猴脚本菜单」子菜单。 |
| 托盘操作 | 右键托盘图标可切换站点、刷新、固定、暂停顶部热区、开关主题、打开设置、检查更新、编辑/重载配置或退出程序。 |

### 顶栏怎么看

左侧是站点标签，右侧依次是**设置、刷新、固定、缩小宽度、增大宽度、收起**。`×` 只收起面板；要结束程序，请右键托盘图标 →「退出」。

## 截图发送到 AI

1. 在「设置 → 快捷键与行为」中确认截图发送热键（默认 `Ctrl + Alt + A`），并选择「截图目标站点」。不选择时默认使用站点列表中的第 1 个站点。
2. 按截图热键，鼠标会变成十字光标，整个虚拟桌面被压暗。按住左键拖动框选区域，松开完成；右键或按 `Esc` 取消。
3. 如果面板当时正展开，TopPeek 会先隐藏面板再截屏，避免把面板自身截进去。松开选区后会切换到目标站点并展开面板。
4. **WebView2 模式**下，TopPeek 会尝试定位网页输入框并派发带截图的粘贴事件。若页面不支持自动注入或暂时找不到输入框，截图会复制到系统剪贴板并弹出托盘提示，此时按 `Ctrl + V` 粘贴即可。
5. **Edge 回退模式**下不会自动注入网页，筛选完成后直接把截图复制到剪贴板并提示按 `Ctrl + V` 粘贴。
6. TopPeek 只负责粘贴图片，**不会自动按回车发送**，发送前请确认图片和文字。

截图同时准备 PNG 与兼容剪贴板的 DIB 数据；如果目标站点尚未加载完成，会等待页面导航完成后尝试延迟注入，超过 15 秒仍未就绪则回退到剪贴板方案。

## 设置中心

点击顶栏齿轮，或右键托盘图标 →「设置...」。设置窗口目前分为五个页签：

| 设置页 | 可以调整 |
| --- | --- |
| 外观与布局 | 浅色 / 深色主题、面板宽度、高度、水平位置、顶栏高度。 |
| 触发与动画 | 顶部热区（支持「可视化调节」手柄编辑）、触发延迟、收起延迟、动画风格（Pop / Slide / Reveal）和动画时长。 |
| 快捷键与行为 | 全局显隐热键、截图发送热键、截图目标站点、全屏应用时暂停触发、面板获得焦点时阻止自动收起、自动聚焦网页输入框、启动时预加载默认站点、开机时自动启动 TopPeek。 |
| 高级 | 预加载站点上限、面板宿主（WebView2 / Edge，重启生效）、便携模式、自定义数据目录、自定义下载目录、本地安装/更新油猴脚本、打开脚本目录、检查更新。 |
| 脚本同步 | WebDAV 地址、账号、应用密码、自动检查间隔、「测试连接」「立即同步」「查看待确认」「管理已同步」。 |

- 底部操作栏还提供「打开 config.ini」和「检查更新」。
- 设置中的热键、主题、布局、透明度、下载目录等保存后即时生效；宿主引擎、数据目录和油猴脚本的安装/启用状态通常需要重启 TopPeek。
- 全局显隐热键与截图发送热键不能相同；录制新热键时会检测是否已被其他程序占用。
- 顶部热区只在主显示器顶边生效；全屏游戏或视频播放时默认暂停触发。

## 站点、顶栏图标与自定义 Favicon

默认站点是 Muse、ChatGPT、Gemini，可以在设置中或通过顶栏右键调整。Muse 的默认网址是 `https://muse.ai`，如果你的 Muse 站点地址不同，请改成实际地址。

- 顶栏和切换器共用图标。内置图标支持 Gemini、Muse、ChatGPT、DeepSeek、Telegram、Todoist 和 LiteMonitor；标签变窄时，已识别的图标会优先保留。
- 其他站点在 **WebView2 模式**下会自动抓取 Favicon，并缓存到 `config.ini` 同级的 `favicons` 文件夹。TopPeek 优先读取页面声明的多种图标并栅格化为 128×128 PNG；跨域 CDN 不允许页面读取时，会回退用 WinHTTP 下载 PNG，并避免低分辨率图标覆盖已有的高清缓存。
- 如果自定义图标抓取错误或想重新抓取，关闭 TopPeek 后删除 `favicons` 目录中对应缓存（或整个目录），重新启动并打开该站点即可；抓取失败时切换器会回退显示首字母徽章。

## 油猴脚本与 WebDAV 同步

油猴脚本功能仅适用于 **WebView2 模式**。TopPeek 提供的是轻量兼容环境，不是完整的 Tampermonkey。

### 本地安装与目录

1. 从可信来源下载 `.user.js` 原始文件，确认扩展名是 `.user.js` 而不是 `.user.js.txt`。
2. 在「设置 → 高级」点击「安装脚本…」选择文件，确认脚本名称、版本和匹配网址后安装；也可以手动把脚本放进 `TopPeek.exe` 同级的 `scripts` 文件夹。
3. 脚本目录还包括 WebView2 数据目录旁的 `scripts` 文件夹（默认 `%LOCALAPPDATA%\TopPeek\scripts\`）。两处有同名脚本时，优先加载 EXE 旁的版本。
4. 安装、更新、启用或停用脚本后，请右键托盘图标 →「退出」再重新运行 TopPeek；仅收起面板不会重新加载脚本。

### 从 WebDAV 同步脚本

在「设置 → 脚本同步」中填写 HTTPS WebDAV 目录地址、账号和应用密码，例如坚果云 WebDAV 目录。应用密码保存在 Windows 凭据管理器中，不会以明文写入 `config.ini`。

- 支持手动「测试连接」「立即同步」「查看待确认」「管理已同步」，也可以设置每 15 / 30 / 60 / 120 分钟自动检查；设为 `0` 关闭定时检查。
- 同步目录中有散装 `.user.js` 时优先读取散装脚本；否则读取最新的篡改猴备份 `backup-chrome-YYYY-MM-DDTHH-MM-SS-mmmZ.zip` 中的脚本。
- 云端新增或更新的脚本需要逐项确认后才保存到本地；可以在「管理已同步」中停用、启用或删除。云端文件消失时保留本地副本，手动安装的脚本优先。
- 使用系统代理（如 Clash / Mihomo / 企业代理）访问 WebDAV 和下载 `@require` 依赖；匿名依赖下载不会携带账号凭据，并禁止 HTTPS 降级到 HTTP 的重定向。

### 脚本兼容范围

- **元数据**：UTF-8 编码，保留 `// ==UserScript==` 和 `// ==/UserScript==` 脚本头；支持 `@name`、`@version`、`@match`、`@include`、`@exclude` / `@exclude-match`、`@run-at`（`document-start` / `document-end` / `document-idle`，不区分大小写）与 `@require`。
- **匹配与运行**：脚本只在匹配的顶层页面创建时注入，不进入 iframe 和 OAuth 登录弹窗；页面尚未加载完成时会等待 `DOMContentLoaded`，页面已经加载完成时按当前 `readyState` 直接执行。
- **`@require` 依赖**：最多 8 个，按声明顺序加载并缓存到本地；首次下载前会提示确认，之后直接复用缓存。下载支持系统代理和安全 HTTPS 重定向。
- **`GM_*` / GM4 接口**：提供 `unsafeWindow`；基于 `localStorage`（按脚本文件名命名空间隔离）的 `GM_getValue` / `GM_setValue` / `GM_deleteValue` / `GM_listValues`；`GM_addStyle`、`GM_openInTab`、`GM_setClipboard`、`GM_registerMenuCommand`、`GM_unregisterMenuCommand`、`GM_download`、`GM_xmlhttpRequest`、`GM_notification`（空实现）；以及对应的 `GM.info`、`GM.getValue`、`GM.setValue`、`GM.deleteValue`、`GM.listValues`、`GM.addStyle`、`GM.openInTab`、`GM.setClipboard`、`GM.registerMenuCommand`、`GM.unregisterMenuCommand`、`GM.notification`、`GM.download`、`GM.xmlHttpRequest`（常用值操作返回 `Promise`）。
- **脚本菜单**：脚本调用 `GM_registerMenuCommand` 注册的菜单项，会出现在顶栏右键菜单的「油猴脚本菜单」子菜单中，点击后在当前活动站点执行对应回调。
- **限制**：不支持 `GM_addValueChangeListener`、`GM_getResourceText` 等完整篡改猴专属接口；`GM_xmlhttpRequest` 基于页面 `fetch` 实现，仍受页面跨域策略限制；脚本顶层 `this` 已绑定到 `window`，以兼容 FileSaver 等依赖库。脚本可以读取和修改匹配网页内容，请只安装可信脚本及依赖。

## 配置速查

`config.ini` 位于 `TopPeek.exe` 同目录。可以在界面中修改设置，也可以编辑文件后通过托盘菜单或顶栏右键菜单选择「重新加载配置」。下面列出一份完整默认配置（`[Sites]` 示例包含三个默认站点）：

```ini
[Panel]
Url=https://chatgpt.com
Width=55%
Height=72%
PosX=Center
TabBarHeightDip=40
TitleBarCropDip=36

[Appearance]
Theme=light
OpacityPct=100

[Sites]
1=Muse|https://muse.ai
2=ChatGPT|https://chatgpt.com
3=Gemini|https://gemini.google.com

[Trigger]
HotZonePx=2
HotZoneStartPct=22.5
HotZoneEndPct=77.5
ShowDelayMs=200
HideDelayMs=120
AnimDurationMs=160
AnimStyle=Pop
BottomTolerancePx=8

[Behavior]
PauseOnFullscreen=1
ToggleHotkey=Ctrl+Alt+Space
ScreenshotHotkey=Ctrl+Alt+A
ScreenshotTargetSite=
KeepOpenWhenFocused=0
PreloadDefaultSite=1
AutoFocusOnShow=1
EdgePath=
EdgeProfile=
HostType=webview2
MaxPreloadSites=0
Portable=0
UserDataDir=
DownloadDir=
```

- `Width`、`Height` 可填写百分比或像素值；`PosX` 支持 `Left`、`Center`、`Right` 或百分比；`TabBarHeightDip=0` 可隐藏顶栏。
- `Theme` 可选 `light` / `dark`；`OpacityPct` 范围 30–100，顶栏滚轮调节会同步写回；`AnimStyle` 可选 `Pop` / `Slide` / `Reveal`。
- `HotZonePx` 单位为物理像素；`HotZoneStartPct`、`HotZoneEndPct` 是相对显示器宽度的百分比；`BottomTolerancePx` 用于减少鼠标擦过底边时的误收起。
- `ToggleHotkey`、`ScreenshotHotkey` 支持 `Ctrl+Alt+Space` 或 `^!Space` 格式；留空或写 `None` 可禁用对应热键。`ScreenshotTargetSite` 填 `[Sites]` 中的显示名称，留空或找不到时使用第 1 个站点。
- `HostType=webview2` 为默认内置 WebView2 面板；`HostType=edge` 使用旧版本机 Edge 应用窗口。`EdgePath`、`EdgeProfile`、`TitleBarCropDip` 主要供 Edge 模式使用。
- `MaxPreloadSites` 限制 WebView2 预加载的站点数量（`0` 不限）；该值不会关闭已经打开的页面。
- `Portable=1` 或在 EXE 同目录创建 `portable.txt` 会使用 EXE 同目录的 `WebView2Data`；`UserDataDir` 非空时优先于便携模式，支持绝对路径或相对 EXE 的路径。
- `DownloadDir` 可指定保存下载文件的目录（绝对路径或相对 EXE 目录）；留空使用系统下载目录，仅 WebView2 模式生效，保存或重载后即时应用。
- 布尔选项使用 `1` 开启、`0` 关闭。

## 数据位置与隐私

| 内容 | 默认位置 / 说明 |
| --- | --- |
| WebView2 用户数据 | `%LOCALAPPDATA%\TopPeek\WebView2Data`；便携模式使用 `TopPeek.exe` 同目录下的 `WebView2Data`。 |
| WebView2 登录状态 | 使用独立数据目录，不与 Edge 浏览器共享 Cookie 和扩展；各站点共用这个 WebView2 环境，不是彼此隔离的浏览器配置。 |
| 本地油猴脚本 | `TopPeek.exe` 同级 `scripts\`（优先）和 `%LOCALAPPDATA%\TopPeek\scripts\`。 |
| `@require` 依赖缓存 | WebView2 数据目录/脚本目录旁的 `.requires`（默认 `%LOCALAPPDATA%\TopPeek\.requires`）。 |
| 自定义站点 Favicon | `config.ini` 同级的 `favicons\`。 |
| WebDAV 账号与密码 | 应用密码保存在 Windows 凭据管理器；`config.ini` 只保存同步地址、用户名和间隔。 |
| 下载文件 | 默认使用 Windows 下载目录，可在「设置 → 高级」指定其他目录。 |

- 想沿用 Edge 浏览器配置时，在「设置 → 高级」选择 Edge，或设置 `HostType=edge` 并重启；该模式使用本机 Microsoft Edge，拥有与普通 Edge 相同的登录状态和扩展环境。
- TopPeek 不保存网站账号、不内置模型 API Key；检查更新只在点击时请求 GitHub Release API，用于比较版本并打开下载页面。

## 更新与排查

- **检查更新**：右键托盘图标 →「检查更新...」，或在设置窗口底部点击「检查更新」。发现新版本时会询问是否打开 GitHub 下载页面，不会自动替换程序。
- **手动升级**：先从托盘退出，再下载新版 `TopPeek.exe` 替换旧文件。保留原来的 `config.ini`、`scripts\`、`favicons\` 和数据目录，避免丢失配置与脚本。
- **开机自启动**：在「设置 → 快捷键与行为」勾选「开机时自动启动 TopPeek」，保存后写入当前用户开机启动项；取消勾选并保存即可关闭。
- **顶部热区没有反应**：先按全局显隐热键确认程序在运行；再检查鼠标是否位于主显示器顶边、托盘是否启用了「暂停顶部热区触发」、是否有全屏应用，以及高分屏下热区高度是否过小。
- **截图没有自动粘贴**：如果页面找不到输入框或拒绝粘贴事件，TopPeek 会把截图放进剪贴板并弹出托盘提示，点击输入框后按 `Ctrl + V` 即可；也可以尝试在目标站点加载完成后再按截图热键。
- **油猴脚本没有生效**：确认使用 WebView2 宿主、脚本位于正确目录或已通过「安装脚本…」安装、`@match` 匹配当前网址，并完全退出后重新启动 TopPeek。依赖 `@require` 的脚本首次运行需要确认依赖下载。
- **自定义 Favicon 显示不正确**：关闭 TopPeek 后删除 `favicons` 目录中对应缓存，再启动并打开站点重新抓取；抓取失败会自动回退为首字母徽章。
- **校验下载文件**：在下载目录运行 `Get-FileHash .\TopPeek.exe -Algorithm SHA256`，与同一版本的 `SHA256SUMS.txt` 比对；ZIP 请使用对应的 ZIP 文件名校验。
- **反馈问题**：请在 [Issues](https://github.com/xxf1113/TopPeek/issues) 提供复现步骤、TopPeek 版本、Windows 版本、显示缩放、宿主模式和是否使用油猴脚本，并隐去私人网址、账号和登录信息。

## 从源码构建

项目使用 Rust、Win32、GDI+ 和 WebView2，不依赖第三方 UI 框架。在 Windows 上安装 Rust stable（MSVC）、Visual Studio C++ 构建工具和 Windows SDK 后，在仓库根目录使用 PowerShell：

```powershell
rustup target add x86_64-pc-windows-msvc
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked --target x86_64-pc-windows-msvc
```

输出：`target\x86_64-pc-windows-msvc\release\TopPeek.exe`。发布版静态链接 CRT 和 WebView2Loader，不需要单独分发 `WebView2Loader.dll`；网页渲染仍需要 WebView2 Runtime 或回退使用 Edge。

**社区友链**：[LinuxDo](https://linux.do/)

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。

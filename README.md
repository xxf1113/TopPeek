# TopPeek

**不用切到浏览器，随手问 AI、记待办、查资料。**

TopPeek 是一个从 Windows 屏幕顶边滑出的网页面板。写文档、开会或敲代码时，按 `Ctrl + Alt + Space`，常用网页就会出现在当前窗口上方。用完移开鼠标，面板自动收起，接着做刚才的事。

[下载 Windows x64 单文件版](https://github.com/xxf1113/TopPeek/releases/latest/download/TopPeek.exe) · [最新版与校验文件](https://github.com/xxf1113/TopPeek/releases/latest) · [更新日志](https://github.com/xxf1113/TopPeek/blob/main/CHANGELOG.md) · [English](https://github.com/xxf1113/TopPeek/blob/main/README.en.md)

![TopPeek 演示：从屏幕顶部展开网页面板并切换站点](https://img.cdn1.vip/i/6b18dba232192_1796791202.webp)

## 手头的事做到一半，顺手用一下

- **问 AI**：写邮件时拿不准一句话的语气？复制这句话，呼出 ChatGPT、Gemini 或 DeepSeek，问一句「怎么写更委婉？」选好措辞，收起面板，继续写邮件。
- **记待办**：开会时听到「周五前把报价发给客户」，直接在面板里的 Todoist 新增一条任务。记完收起，会议窗口还在眼前。
- **查资料**：写代码时忘了一个参数的含义？打开常用的文档站，点图钉把面板固定在一侧，边看参数说明边改代码，不用在两个窗口之间来回切换。

右键顶栏 → **新增网址**，就能把常用的 AI 网站、待办清单或知识库放在一起。TopPeek 打开的是各自的网页，使用你在这些网站上的账号，不需要给 TopPeek 配置模型 API Key。

默认的 WebView2 模式还支持[自行安装油猴脚本](#自行安装油猴脚本)，无需另外安装浏览器扩展。例如，给 Gemini 加上对话宽度调节和回到顶部按钮，长对话读起来更方便。

## 第一次使用

1. **运行**：下载 `TopPeek.exe`，放进一个有写入权限的固定文件夹，双击运行。程序常驻系统托盘，首次运行会在同目录生成 `config.ini`。
2. **展开**：把鼠标贴到**主显示器顶边最右侧的四分之一**，停留约 200 毫秒。也可以直接按 `Ctrl + Alt + Space`，不必找热区。
3. **安排站点**：先放一个常用的 AI 网站，再加上 [Todoist](https://app.todoist.com) 和最常查的文档站。拖动标签即可调整顺序，右键已有标签可以编辑或删除。
4. **收起**：鼠标移开约 120 毫秒后面板自动收起。想对照原文慢慢看，先点顶栏的图钉；需要立即收起时，按 `Esc` 或点 `×`。

> **运行环境**：Windows x64，推荐 Windows 11。默认使用 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)，Windows 11 通常已预装。首次打开网站可能需要在面板中登录，默认不继承 Edge 的登录状态。

## 切换站点与固定面板

| 想做什么 | 怎么操作 |
| --- | --- |
| 在两个网页之间来回看 | 面板获得焦点或鼠标停在顶栏时，短按 `Tab` 切到下一站，`Shift + Tab` 切回上一站。也可以直接点击标签。 |
| 从多个站点里快速挑一个 | 按住 `Tab` 约 180 毫秒打开三列切换器。方向键移动，松开 `Tab` 或按 `Enter` 确认。也可按 `1`–`9` 或点击磁贴；`Esc` 只取消这次选择。 |
| 一边看网页一边操作桌面 | 点击图钉固定面板，拖动顶栏空白处水平移动，拖动左右边缘调宽度。再次点击图钉恢复自动收起。 |

### 顶栏怎么看？

左侧是站点标签，右侧依次是**设置、刷新、固定、缩小宽度、增大宽度、收起**。`×` 只收起面板；要结束程序，请右键托盘图标 → **退出**。

从 **v1.4.4** 起，顶栏与切换器共用内置图标，支持 Gemini、Muse、ChatGPT、DeepSeek、Telegram、Todoist 和 LiteMonitor。标签变窄时，已识别的站点优先保留图标。其他站点在顶栏显示名称，在切换器中使用首字母徽章。

## 把面板调顺手

点击顶栏齿轮，或右键托盘图标 → **设置**。常用选项都可以直接改，无需手写配置文件。

| 设置页 | 可以调整 | 建议从这里开始 |
| --- | --- | --- |
| 外观与布局 | 浅色 / 深色、面板宽高、水平位置、顶栏高度 | 默认宽 55%、高 72%、水平居中。对照文档时可以调窄并靠右。 |
| 触发与动画 | 顶部热区、展开和收起延迟、动画样式与时长 | 经常误触就缩短热区或增加触发延迟；不想等动画就把时长设为 `0`。 |
| 快捷键与行为 | 全局热键、全屏避让、焦点行为、启动预加载 | 全局热键冲突时在这里重新录制。打字时不想意外收起，可启用「面板获得焦点时阻止自动收起」。 |
| 高级 | 预加载站点上限、宿主引擎、便携模式、数据目录 | 站点较多时，把预加载上限从 `0` 调至 `1` 或 `2`。切换宿主或数据目录后请重启。 |

**调节热区**：在「触发与动画」中点击「可视化调节」，拖动左右手柄改变范围，滚动鼠标滚轮调整高度。热区只在主显示器顶边生效；全屏游戏或视频播放时默认暂停触发。

## 站点和配置

默认站点为 Muse、ChatGPT、Gemini。可以从顶栏逐个调整，也可以打开 EXE 同目录的 `config.ini`，将原来的 `[Sites]` 段替换为自己的列表。以下为示例，不是首次运行的默认配置：

```ini
[Sites]
1=ChatGPT|https://chatgpt.com
2=Todoist|https://app.todoist.com
3=MDN|https://developer.mozilla.org/zh-CN/
```

每行写成 `序号=显示名称|网址`。保存后，右键托盘图标 → **重新加载配置**。站点列表为空时使用 `[Panel]` 中的 `Url`。

<details>
<summary>配置速查：布局、触发、快捷键和引擎</summary>

以下为常用默认值。修改已有配置时，更新对应分区内的键即可，不必重复添加分区。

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

[Trigger]
HotZonePx=2
HotZoneStartPct=75
HotZoneEndPct=100
ShowDelayMs=200
HideDelayMs=120
AnimDurationMs=160
AnimStyle=Pop
BottomTolerancePx=8

[Behavior]
ToggleHotkey=Ctrl+Alt+Space
PauseOnFullscreen=1
KeepOpenWhenFocused=0
AutoFocusOnShow=1
PreloadDefaultSite=1
MaxPreloadSites=0
HostType=webview2
Portable=0
UserDataDir=
EdgePath=
EdgeProfile=
```

- `Width`、`Height` 可填写百分比或像素值；`PosX` 支持 `Left`、`Center`、`Right` 或百分比。`TabBarHeightDip=0` 隐藏顶栏，仍可从托盘打开设置。
- `Theme` 可选 `light`、`dark`。`AnimStyle` 可选 `Pop`（轻滑淡入）、`Slide`（滑动淡入）、`Reveal`（卷帘展开）。
- `HotZonePx` 是热区高度，单位为物理像素；`HotZoneStartPct` 和 `HotZoneEndPct` 是相对屏幕宽度的起止百分比。`BottomTolerancePx` 用于减少鼠标擦过底边时的误收起。
- 布尔选项用 `1` 开启、`0` 关闭。`AutoFocusOnShow` 控制展开或切站时是否尝试聚焦网页输入框，实际效果取决于页面结构。
- `TitleBarCropDip`、`EdgePath`、`EdgeProfile` 用于旧版 Edge 窗口模式。`EdgeProfile` 填配置目录名，如 `Default` 或 `Profile 1`。

</details>

## 登录、内存和数据位置

**为什么浏览器已经登录，面板还要登录？** 默认的 `HostType=webview2` 在面板中直接加载网页，使用独立于 Edge 浏览器的用户数据目录。各站点有自己的页面，但共用同一 WebView2 环境，并非彼此隔离的浏览器配置。登录是否持续有效取决于网站的会话策略。

| 使用方式 | WebView2 数据位置 |
| --- | --- |
| 默认 | `%LOCALAPPDATA%\TopPeek\WebView2Data` |
| 便携模式 | 设置 `Portable=1` 或在 EXE 旁创建 `portable.txt`，使用同目录的 `WebView2Data` 文件夹。 |
| 指定目录 | `UserDataDir` 可填绝对路径或相对 EXE 的路径。非空时优先于便携模式。 |

**想沿用 Edge 配置？** 在「高级」选择 Edge，或设置 `HostType=edge`，重启后使用本机 Edge 应用窗口。WebView2 Runtime 缺失或初始化失败时，程序也会尝试回退到 Edge。该模式需要已安装 Microsoft Edge。

**想减少启动时加载的网页？** `MaxPreloadSites=0` 表示不限量预加载。设为 `1` 时，其他站点会等到首次切换时再加载。这个值限制的是预加载数量，**不会关闭已经打开的页面**。EXE 的文件大小也不代表网页运行时的内存占用。

## 自行安装油猴脚本

TopPeek 在 **WebView2 模式**下可以直接加载兼容的油猴脚本（`.user.js`）。例如，安装 [Gemini 网页增强助手](https://github.com/xxf1113/TopPeek/blob/main/scripts/gemini-web-enhancer.user.js) 后，可以调整对话和输入框宽度、让表格适应面板宽度，或一键回到长对话顶部。示例脚本需要单独安装，不包含在 Release 压缩包中。

### 安装与停用

1. **下载脚本**：从可信来源取得 `.user.js` 文件。使用上面的示例时，打开链接，点击 GitHub 的 **Download raw file** 下载原始文件。确认文件名以 `.user.js` 结尾，而不是 `.user.js.txt`。
2. **放入目录**：在 `TopPeek.exe` 旁新建 `scripts` 文件夹，把脚本直接放进去，例如 `scripts\gemini-web-enhancer.user.js`。
3. **重启生效**：右键托盘图标 → **退出**，再运行 `TopPeek.exe`。打开脚本匹配的站点，例如 Gemini。仅收起面板再展开不会重新加载脚本。
4. **停用或更新**：把脚本移出 `scripts` 文件夹即可停用；更新时用新版替换原文件。两种操作都需要重启 TopPeek。

> 脚本可以读取和修改匹配网页的内容，包括你在页面中输入的信息。安装前请确认来源和适用网址。

### 兼容范围

- **目录**：还会扫描 WebView2 数据目录旁的 `scripts` 文件夹，默认是 `%LOCALAPPDATA%\TopPeek\scripts\`。两处存在同名脚本时，优先加载 EXE 旁的版本。
- **匹配**：使用 UTF-8 编码，保留 `// ==UserScript==` 和 `// ==/UserScript==` 脚本头。支持 `@name`、`@version` 和 `@match`；没有 `@match` 时读取 `@include`，两者都没有则跳过。
- **运行**：脚本在匹配的顶层页面创建时运行（`document-start`），不会注入 iframe 或 OAuth 登录弹窗。
- **限制**：TopPeek 提供轻量级脚本支持，并非完整的 Tampermonkey 环境。依赖 `@require` 或必须使用 `GM_getValue`、`GM_setValue` 等扩展接口的脚本可能无法正常运行。

## 更新与排查

- **升级版本**：先从托盘退出，再用新版 `TopPeek.exe` 替换旧文件。保留 `config.ini`、`scripts\` 和原有数据目录，不要把个人数据目录分享给别人。
- **开机启动**：按 `Win + R`，输入 `shell:startup`，把 `TopPeek.exe` 的快捷方式放进去。
- **顶部没有反应**：先试全局热键，再检查是否在主显示器、托盘是否暂停触发、是否有全屏应用。高分屏可以适当增加热区高度。
- **校验下载**：在下载目录运行 `Get-FileHash .\TopPeek.exe -Algorithm SHA256`，与同一版本的 `SHA256SUMS.txt` 比对。ZIP 请用对应的 ZIP 文件名校验。
- **反馈问题**：请在 [Issues](https://github.com/xxf1113/TopPeek/issues) 提供复现步骤、TopPeek 版本、Windows 版本、显示缩放和宿主模式。请隐去私人网址、账号和登录信息。

## 从源码构建

项目使用 Rust、Win32、GDI+ 和 WebView2。在 Windows 上安装 Rust stable（MSVC）、Visual Studio C++ 构建工具与 Windows SDK 后，在仓库根目录使用 PowerShell：

```powershell
rustup target add x86_64-pc-windows-msvc
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked --target x86_64-pc-windows-msvc
```

输出：`target\x86_64-pc-windows-msvc\release\TopPeek.exe`。发布版静态链接 CRT 和 WebView2Loader，不需要单独分发 `WebView2Loader.dll`；网页渲染仍需要 WebView2 Runtime 或回退使用 Edge。

# TopPeek

简体中文 | [English](README.en.md)

![pasted-image.gif · 6631](https://img.cdn1.vip/i/6b18dba232192_1796791202.webp)

TopPeek 是一个轻量级 Windows 11 顶部悬停网页面板。程序使用 Rust、原生 Win32、GDI+ 和**嵌入式 WebView2 宿主**实现：面板本身直接承载网页，每个站点一个独立的 WebView2 会话，不再需要外部 Edge 窗口。仍可通过 `[Behavior] HostType=edge` 回退到旧版托管 Edge `--app` 窗口（复用本机 Edge 登录态）的模式。

面板默认水平居中，宽度为屏幕的 `55%`。将鼠标移动到主显示器顶部边缘的触发区域，即可展开常用站点。短按 `Tab` 快速轮换站点，长按 `Tab` 打开三列站点切换器。

## 主要功能

- **嵌入式 WebView2 宿主（默认）**。面板进程内直接承载网页，共享一个 WebView2 环境、每站点一个 controller；切换站点只切可见性与尺寸，秒切且保留各站会话。旧版托管 Edge `--app` 窗口的模式保留在 `HostType=edge`，可随时回退。
- **登录态持久**。各站点登录状态保存在独立 WebView2 数据目录（默认 `%LOCALAPPDATA%\TopPeek\WebView2Data`，可用 `UserDataDir` / `Portable` 改路径），重启后保活；首次升级需在面板内重新登录一次。
- **顶部悬停触发**。默认只在主显示器顶部最右侧四分之一区域响应，减少误触。
- **长按 Tab 站点切换器**。短按 `Tab` / `Shift+Tab` 立即切换站点，长按约 `180ms` 打开三列磁贴网格。
- **品牌图标**。内置 Muse、Gemini、ChatGPT、DeepSeek、Telegram、Todoist 和 LiteMonitor 图标，未知站点自动使用首字母徽章。
- **多种选择方式**。切换器支持方向键、数字键 `1` 至 `9`、`Enter`、鼠标悬停和点击选择。
- **浅色与深色主题**。支持 Win11 原生圆角、DWM 边框颜色、Per-Monitor DPI 和 GDI+ 双缓冲绘制。
- **顶部控制条**。支持站点切换、拖动排序、增删改网址、刷新、置顶、缩小、放大和收起。
- **宽度与位置调节**。可拖动顶部栏空白区域移动面板，也可拖动左右边缘或窗口边框调节宽度，结果自动保存到 `config.ini`。
- **可视化触发区域编辑器**。可以在屏幕顶部直接调整触发范围、触发高度和常用预设。
- **全屏避让与焦点处理**。检测到全屏应用时暂停触发，通过 `Alt+Tab` 离开面板后会按延时自动收起。
- **系统托盘与全局热键**。默认使用 `Ctrl+Alt+Space` 显示或隐藏面板，并可从托盘重新加载配置、切换主题和暂停触发。
- **单文件运行**。当前 Release 主程序约 `0.72 MiB`，静态链接 CRT 且静态链接 `WebView2Loader`，不需要额外运行库或外挂 DLL。

## 系统要求

- Windows 11 x64（Windows 10 x64 也可运行）
- **Microsoft Edge WebView2 Runtime**：Windows 11 已内置；若缺失或初始化失败，程序会弹出托盘气泡提示并自动回退到 `HostType=edge`（需要本机安装 Microsoft Edge）
- 顶部热区检测作用于主显示器顶部边缘

## 下载与安装

1. 打开 [Releases](https://github.com/xxf1113/TopPeek/releases)。
2. 下载 `TopPeek.exe` 或 `TopPeek-<版本>-windows-x64.zip`。
3. 将程序放到任意固定目录后双击运行。
4. 首次启动时，程序会在 EXE 同目录自动生成 `config.ini`。
5. 程序启动后没有主窗口，图标会出现在系统托盘中。

Release 页面同时提供 `SHA256SUMS.txt`。下载后可以校验 EXE 或 ZIP 的完整性。

```powershell
Get-FileHash .\TopPeek.exe -Algorithm SHA256
```

## 基本使用

### 展开与收起

将鼠标移动到主显示器顶部最右侧区域，停留约 `200ms` 后面板展开。鼠标离开面板约 `120ms` 后，面板自动收起。

以下操作也可以控制面板：

- 按 `Ctrl+Alt+Space` 全局显示或隐藏面板。
- 面板展开且网页处于前台，或鼠标悬停在顶部切换栏时，按 `Esc` 立即收起面板。
- 点击顶部栏右侧的收起按钮。
- 通过托盘菜单显示或隐藏面板。

### 短按 Tab

多站点配置下，短按 `Tab` 切换到下一个站点。短按 `Shift+Tab` 切换到上一个站点。

### 长按 Tab

按住 `Tab` 约 `180ms`，面板中央会打开三列站点切换器。

切换器打开后可以：

- 按 `←` / `→` / `↑` / `↓` 移动高亮项。
- 按数字键 `1` 至 `9` 直接选择对应站点。
- 按 `Enter` 确认当前高亮项。
- 将鼠标移到磁贴上更新高亮，左键点击立即确认。
- 松开 `Tab` 确认当前高亮站点。
- 按 `Esc` 取消选择并关闭切换器，面板保持展开。

切换器展开期间，面板的自动收起逻辑会暂停，避免选择过程中面板突然消失。

### 顶部控制条

顶部控制条提供以下操作：

- 左键站点标签切换页面。
- 拖动站点标签调整顺序。
- 拖动空白区域水平移动面板。
- 拖动左右边缘调节面板宽度。
- 右键空白区域或站点标签打开快捷菜单。
- 点击刷新、置顶、缩小、放大和收起按钮。

右键菜单支持新增、编辑和删除站点，也支持快速切换面板宽度、位置和触发区域。

### 系统托盘

托盘菜单支持：

- 显示或隐藏面板。
- 切换站点。
- 固定面板。
- 暂停或恢复顶部触发。
- 切换浅色和深色主题。
- 调节触发区域。
- 切换面板宽度和位置。
- 编辑并重新加载 `config.ini`。
- 退出程序。

## 配置文件

配置文件位于 `TopPeek.exe` 同目录。首次运行会自动生成默认配置。修改后可以在托盘菜单或顶部栏右键菜单中选择“重新加载配置”。

### 配置示例

```ini
[Panel]
Url=https://chatgpt.com
Height=72%
Width=55%
PosX=Center
TitleBarCropDip=36
TabBarHeightDip=40

[Appearance]
Theme=light

[Sites]
1=Muse|https://muse.ai
2=ChatGPT|https://chatgpt.com
3=Gemini|https://gemini.google.com
4=DeepSeek|https://chat.deepseek.com
5=Telegram|https://web.telegram.org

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
PauseOnFullscreen=1
ToggleHotkey=Ctrl+Alt+Space
KeepOpenWhenFocused=0
PreloadDefaultSite=1
AutoFocusOnShow=1
HostType=webview2
MaxPreloadSites=0
UserDataDir=
Portable=0
EdgePath=
EdgeProfile=
```

### Panel

| 键 | 默认值 | 说明 |
|---|---|---|
| `Url` | `https://chatgpt.com` | `[Sites]` 为空时使用的兜底网址 |
| `Height` | `72%` | 面板总高度，支持百分比、`Full` 或像素值，例如 `900` |
| `Width` | `55%` | 面板宽度，支持 `Full`、百分比或像素值，建议最小 `16%` 或 `360px` |
| `PosX` | `Center` | 水平位置，支持 `Center`、`Right`、`Left` 或百分比 |
| `TitleBarCropDip` | `36` | Edge 应用窗口标题栏裁剪高度，单位为 DIP，`0` 表示保留原生标题栏 |
| `TabBarHeightDip` | `40` | 顶部站点切换条高度，单位为 DIP，`0` 表示隐藏 |

### Appearance

| 键 | 默认值 | 说明 |
|---|---|---|
| `Theme` | `light` | 界面主题，支持 `light` 和 `dark` |

### Sites

站点格式为 `序号=显示名称|网址`。

```ini
[Sites]
1=ChatGPT|https://chatgpt.com
2=Gemini|https://gemini.google.com
```

每个站点拥有独立的页面状态。站点顺序可以修改，也可以直接在顶部栏右键菜单中增删改。

### Trigger

| 键 | 默认值 | 说明 |
|---|---|---|
| `HotZonePx` | `2` | 顶部触发带高度，单位为物理像素 |
| `HotZoneStartPct` | `75` | 触发区域水平起点百分比 |
| `HotZoneEndPct` | `100` | 触发区域水平终点百分比 |
| `ShowDelayMs` | `200` | 悬停多少毫秒后展开 |
| `HideDelayMs` | `120` | 鼠标离开多少毫秒后收起 |
| `AnimDurationMs` | `160` | 动画时长，单位为毫秒，`0` 表示关闭动画 |
| `AnimStyle` | `Pop` | 动画风格，支持 `Pop`、`Slide` 和 `Reveal` |
| `BottomTolerancePx` | `8` | 底部容差带，减少擦边时误收起 |

### Behavior

| 键 | 默认值 | 说明 |
|---|---|---|
| `PauseOnFullscreen` | `1` | 全屏应用运行时暂停顶部触发 |
| `ToggleHotkey` | `Ctrl+Alt+Space` | 全局显隐热键，也支持 `^!Space` 格式 |
| `KeepOpenWhenFocused` | `0` | `0` 表示鼠标离开后收起，`1` 表示获得焦点时保持展开 |
| `PreloadDefaultSite` | `1` | 启动时预加载第一个站点 |
| `AutoFocusOnShow` | `1` | 展开或切换站点时聚焦网页输入区域 |
| `HostType` | `webview2` | 面板宿主：`webview2`（嵌入式，默认）或 `edge`（旧版托管 Edge `--app` 窗口，可回退） |
| `MaxPreloadSites` | `0` | WebView2 宿主预加载站点数量上限，`0` 表示不限（全站预加载）；限制后可降低内存占用 |
| `UserDataDir` | 空 | WebView2 用户数据目录；留空用默认位置，支持绝对路径或相对 EXE 目录的相对路径 |
| `Portable` | `0` | `1` 表示 WebView2 数据目录放到 EXE 同目录 `WebView2Data`（也识别同级 `portable.txt`） |
| `EdgePath` | 空 | 仅 `HostType=edge` 时生效：自定义 `msedge.exe` 路径，留空时自动探测 |
| `EdgeProfile` | 空 | 仅 `HostType=edge` 时生效：Edge 配置文件目录名，例如 `Default` 或 `Profile 1` |

## 用户脚本（WebView2）

TopPeek 的 WebView2 宿主自带一套轻量级用户脚本系统，在页面脚本执行前注入增强脚本，等价 Tampermonkey 的 `@run-at document-start`：

- 把任意 `*.user.js` 放到 `TopPeek.exe` 同级的 `scripts/` 目录即可；也可以放到 `%LOCALAPPDATA%\TopPeek\scripts\`（与 WebView2 数据目录同级）。同名脚本以 `TopPeek.exe` 同级目录为准。
- 只解析 `@name` / `@version` / `@match` / `@include`：没有 `@match`（或 `@include`）的脚本会被跳过；脚本外层带 top-frame 守卫与 `location.href` 精确校验，子 iframe 和 OAuth 登录弹窗都不会被注入。
- 仓库内置 `scripts/gemini-web-enhancer.user.js`（Gemini 网页增强助手 v1.1.0）作为内置示例：打开 Gemini 站点后，在页面右下角边缘悬停即可唤出设置面板，可调整对话/输入框宽度、表格自适应、长对话渲染优化、侧边栏置顶分组、默认模型与推理强度、剩余额度圆环、默认主题等。
- 新增或修改脚本后需重启 TopPeek 生效（脚本在 `PanelHost::create` 时扫描加载）。

## 触发区域编辑器

在顶部栏或托盘菜单中打开“调节触发区域”，可以直接调整顶部触发范围。

- 拖动左右手柄调整水平范围。
- 在空白刻度区域划选新的触发范围。
- 使用滚轮或 `−` / `+` 调整触发高度。
- 选择“右上 1/4”“右上 1/2”“顶部居中”“整条顶部”或“跟随面板”预设。
- 确认后立即生效并写入 `config.ini`。

## 开机自启

1. 按 `Win + R` 打开运行窗口。
2. 输入 `shell:startup` 并回车。
3. 为 `TopPeek.exe` 创建快捷方式。
4. 将快捷方式放入打开的启动文件夹。

## 从源码构建

### 开发检查

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

### 静态 Release 构建

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked
```

构建结果位于：

```text
target\release\TopPeek.exe
```

仓库的 GitHub Actions 会在推送 `v*` 标签后自动运行测试、构建 Windows x64 静态版本，并上传 EXE、ZIP 和 SHA256 校验文件。

## 故障排查

### 鼠标移到顶部后没有展开

- 确认鼠标位于主显示器顶部边缘。
- 检查 `HotZoneStartPct` 和 `HotZoneEndPct` 是否覆盖当前位置。
- 检查托盘菜单中的顶部触发是否被暂停。
- 全屏应用运行时，`PauseOnFullscreen=1` 会暂停触发。
- 尝试增大 `HotZonePx`，或使用触发区域编辑器重新设置。

### 面板中显示的不是期望的 Edge 配置

仅 `HostType=edge` 时生效：在 `config.ini` 中设置 `EdgeProfile`（常见值为 `Default` 或 `Profile 1`），修改后重新加载配置。`HostType=webview2`（默认）使用独立数据目录，不读取 Edge 配置文件。

### 升级到 v1.4.0 后网站要求重新登录

v1.4.0 默认使用嵌入式 WebView2 与独立数据目录（默认 `%LOCALAPPDATA%\TopPeek\WebView2Data`），不继承 Edge 浏览器的登录态，因此每个站点首次需要在面板内登录一次，之后重启依然保活。如果希望回退到复用 Edge 登录态的旧模式，在 `config.ini` 中设置 `HostType=edge`。

### 提示 WebView2 运行时不可用

安装 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)，或确认本机已安装 Microsoft Edge（Windows 11 已内置）。程序会弹出托盘气泡提示并自动回退到 `HostType=edge` 模式，不影响继续使用网页。

### 内存占用偏高

WebView2 会为每个站点拉起独立渲染进程。可在 `config.ini` 中设置 `[Behavior] MaxPreloadSites`（例如 `3`）限制同时预加载的站点数量，未预加载的站点会在首次切换时再创建。

### Edge 无法启动

检查 `EdgePath`。留空时程序会自动探测 Edge，也可以手动填写 `msedge.exe` 的完整路径。

### 配置修改后没有生效

通过托盘菜单或顶部栏右键菜单选择“重新加载配置”。部分窗口相关配置会在面板重新展开或重启程序后完全生效。

### 手动关闭了面板窗口

`HostType=webview2` 时面板窗口由程序自己持有，手动关闭只会收起面板；`HostType=edge` 时会复用受管的 Edge 应用窗口，关闭受管窗口后下次触发会重新启动对应窗口。

## 已知限制

- 顶部热区检测只作用于主显示器顶部边缘。
- 网页自定义的浮层如果超出面板边界，会被窗口范围裁剪。原生 `<select>` 下拉框等系统控件不受影响。
- `HostType=webview2` 时每个站点一个 WebView2 渲染进程，内存占用与预加载站点数正相关（可用 `MaxPreloadSites` 限制）；`HostType=edge` 时页面运行在 Microsoft Edge 进程中，会与 Edge 的进程生命周期联动。
- 品牌图标目前内置 Muse、Gemini、ChatGPT、DeepSeek、Telegram、Todoist 和 LiteMonitor，其他站点使用首字母徽章。

## 反馈与贡献

遇到问题时，可以在 [Issues](https://github.com/xxf1113/TopPeek/issues) 中提交复现步骤、Windows 版本、DPI 缩放和 `config.ini` 中与问题相关的配置。

提交代码前请运行本 README 中的开发检查命令，确保格式、Clippy 和测试全部通过。

# TopPeek

[English](README.md) | 简体中文

轻量级 Windows 11 顶部悬停网页面板（Rust 原生 Win32 实现，单文件 `< 1 MB`），复用本机 Microsoft Edge 的真实登录状态、Cookie 与自动填充，无需重复登录。

## 特性

- **原生复用 Edge 登录态**：通过 Edge `--app` 模式托管网页窗口，与日常使用的 Edge 共享登录状态。
- **Win11 浅色原生卡片风**：默认采用偏窄偏高的竖屏卡片（`24%` 宽 × `72%` 高，默认停靠右上角），接入 Win11 原生圆角（`DWMWCP_ROUND`）与 `1px` `#D8DEE6` 柔和外边框，顶部 `#F3F5F8` 浅灰白控制条自然融入浅色网页（可在托盘或 `[Appearance] Theme = dark` 切回深色风）。
- **低资源占用**：Rust 原生 Win32 + GDI+ 矢量自绘与 50ms 轻量轮询，后台常驻内存约数 MB，空闲 CPU 接近 0%。
- **顶部极简分段控制条**：左侧圆角凹槽胶囊支持 **Muse / ChatGPT / Gemini** 秒切（`Tab` / `Shift+Tab` 循环切换、拖动标签排序、右键顶部栏增删改网址/调节触发区域/快速切换宽度位置）；拖动空白处水平移动卡片，拖拽左右边缘调节宽窄；右侧图标按页面控制（刷新、置顶）与窗口控制（缩小、放大、收起）分组，采用 GDI+ 抗锯齿矢量线稿与原生 Tooltip 提示。
- **防误触与全屏避让**：默认仅在顶部最右侧 1/4 区域（2px 高）+ 200ms 悬停触发，配合 DWM 垂直同步丝滑动画；弹出后自动聚焦网页输入栏，全屏游戏/视频时自动暂停触发。
- **可视化调节触发区域**：右键顶部切换栏或系统托盘图标选择「**调节触发区域...**」，可直接在屏幕顶边拖拽左右范围、在空白刻度区划选区域、滚轮或 `−`/`+` 调节垂直像素高度，或一键切换「右上 1/4 / 右上 1/2 / 顶部居中 / 整条顶部 / 跟随面板」（自动保存至 `config.ini`）。
- **托盘与热键兜底**：支持 `Ctrl+Alt+Space` 全局显隐面板、面板展开且聚焦或悬停顶部栏时按 `Esc` 立即收回面板、托盘右键切换站点、固定面板、暂停触发、编辑并热重载 `config.ini`。

## 快速开始

1. 从 [Releases](https://github.com/xxf1113/TopPeek/releases) 下载 `TopHoverPanel.exe`（或压缩包）放到任意目录，首次运行会在同目录自动生成默认 `config.ini`。
2. 如需调整网址，打开同目录下的 `config.ini`，确认 `[Sites]` 中的网址（例如 **Muse**、**ChatGPT**、**Gemini**）。
3. 双击运行 `TopHoverPanel.exe`（程序无主窗口，启动后图标会出现在系统托盘，并后台预加载第一个站点）。
4. 将鼠标移动到主屏幕**顶部最右侧 1/4 边缘**停留约 200ms，面板即随显示器刷新率丝滑滑出；移开鼠标约 300ms 后自动滑回收起。

## 常用配置说明（`config.ini`）

| 节 | 键 | 默认值 | 说明 |
|---|---|---|---|
| `Panel` | `Height` | `72%` | 面板总高度，支持百分比（如 `72%`）或像素值（如 `900`） |
| `Panel` | `Width` | `24%` | 面板宽度（最小 `16%` / `360px`），支持 `Full`、百分比或像素值；可在顶部栏 `− / +` 或拖拽左右边缘实时调整并保存 |
| `Panel` | `PosX` | `Right` | 面板水平位置：`Right`（右上角，默认）/ `Center` / `Left` / 百分比（如 `68%`），也可拖动顶部栏水平移动 |
| `Panel` | `TitleBarCropDip` | `36` | Edge App 自带标题栏的覆盖偏移高度（逻辑像素，自动适配 DPI；`0` 表示保留） |
| `Panel` | `TabBarHeightDip` | `40` | 顶部站点切换条高度（逻辑像素，`40` 适配 Win11 浅色卡片风；`0` 表示隐藏） |
| `Appearance` | `Theme` | `light` | 界面主题：`light`（Win11 浅色原生卡片风，默认）或 `dark`（深色风） |
| `Sites` | `1`, `2`, ... | Muse / ChatGPT / Gemini | 格式为 `名称\|网址`，可自由增删顺序 |
| `Trigger` | `HotZonePx` | `2` | 顶部热区高度（物理像素，`1`~`50`，支持可视化调节） |
| `Trigger` | `HotZoneStartPct` | `75` | 顶部热区水平起始位置百分比（`75`~`100` 即最右侧 1/4，支持可视化拖拽调节） |
| `Trigger` | `HotZoneEndPct` | `100` | 顶部热区水平结束位置百分比（支持可视化拖拽调节） |
| `Trigger` | `ShowDelayMs` | `200` | 触发滑出前的悬停延时（毫秒） |
| `Trigger` | `HideDelayMs` | `300` | 鼠标离开面板后的收起延时（毫秒） |
| `Trigger` | `AnimDurationMs` | `220` | 滑出/收起动画时长（毫秒，DWM 垂直同步，`0` 为瞬间切换） |
| `Trigger` | `AnimStyle` | `Pop` | 弹出动画风格：`Pop`（20 DIP 短滑＋淡入，默认）/ `Slide`（24 DIP 短滑＋淡入）/ `Reveal`（顶部卷帘展开） |
| `Trigger` | `BottomTolerancePx` | `8` | 面板底部容差带（物理像素），防擦边误收 |
| `Behavior` | `PauseOnFullscreen` | `1` | 检测到全屏游戏/视频时暂停顶部触发（`1`/`0`） |
| `Behavior` | `ToggleHotkey` | `Ctrl+Alt+Space` | 全局显隐热键，支持 `Ctrl+Alt+Space` 或 `^!Space` |
| `Behavior` | `KeepOpenWhenFocused` | `0` | `0` 移开鼠标即收起；`1` 面板有焦点时不自动收起 |
| `Behavior` | `PreloadDefaultSite` | `1` | 启动时自动在后台预加载第一个站点（`1`/`0`） |
| `Behavior` | `AutoFocusOnShow` | `1` | 面板滑出或切换站点时自动前置并聚焦到网页主输入栏（`1`/`0`） |
| `Behavior` | `EdgePath` | 空 | 自定义 `msedge.exe` 路径，留空自动探测 |
| `Behavior` | `EdgeProfile` | 空 | Edge 配置文件名（如 `Default` 或 `Profile 1`），留空使用默认 |

修改 `config.ini` 后，右键托盘图标选择 **「重新加载配置」** 即可立即生效。

## 开机自启

1. 按 `Win + R` 打开运行框，输入 `shell:startup` 并回车打开「启动」文件夹。
2. 右键 `TopHoverPanel.exe` 创建快捷方式，将快捷方式拖入该启动文件夹即可。

## 已知限制

- **与 Edge 生命周期联动**：托管窗口依托本机 Edge 进程；如果你手动关闭了所有 Edge 进程或点掉了受管面板窗口，面板会在下次触发滑出时自动重新拉起。
- **页面内自定义浮层**：网页自定义的绝对定位浮层会在面板边界处被裁剪（原生 `<select>` 下拉框等不受影响）。
- **双屏上下拼接**：热区检测仅作用于主显示器顶部边缘。

## 从源码编译

```powershell
cargo test
cargo build --release
```

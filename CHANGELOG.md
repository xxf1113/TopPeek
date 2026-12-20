# 更新日志 (Changelog)

## v1.4.3
- **彻底修复 `ClipHost` 单窗口模式下切换标签失灵与垂直标签栏展开遮挡**：
  - 移除在 `SetParent` 子窗口下失效的 `Ctrl+1..8` 快捷键切站路径，恢复带代次取消的异步 UIA `EdgeTab` 切换（`select_edge_tab_async`）。
  - 针对 UIA `EdgeTab.Select()` 使 Edge Views `FocusManager` 焦点滞留导致 `EdgeVerticalTabContainerView` 从 `62px` 展开为 `386px` 的问题，切换完成且面板持有前台时先将焦点移至已裁剪到屏幕外的 `OmniboxViewViews`（必要时经内容区回弹触发失焦收起），再等待新的可见 `Chrome_RenderWidgetHostHWND` 就绪并归还输入焦点。
- **修复 `tabs` 模式下刷新、新增、删除标签页**：
  - 刷新改为异步调用 UIA `ReloadButton` `InvokePattern`（`reload_edge_tab_async`），新增优先调用 `EdgeNewTabButton` `InvokePattern` 并精准锁定 `OmniboxViewViews` 导航（仅持有前台时发送回车，失败自动回滚）。
  - 删除标签页改为向目标 `EdgeTab` 中心投递中键点击（`WM_MBUTTONDOWN/UP`）替代在折叠态和 `SetParent` 下失效的 `EdgeTabCloseButton` / `Ctrl+W`，随后发送 `WM_MOUSEMOVE` + `WM_MOUSELEAVE` 清除合成悬停残留防止垂直标签栏保持展开；删除非当前项后同步切回激活站点标签，删除失败时回退重建 `ClipHost`。
- **修复 `KeepOpenWhenFocused=0` 自动收起、网页弹窗失焦与全屏误判**：
  - 新增 `is_edge_popup_window` 区分网页内容子窗口与真正的独立顶层弹窗；`is_owned_by_edge` 遍历 `GW_OWNER` 链（最多 8 层）识别被 `ch.child()` 拥有的右键菜单、`<select>` 下拉框与扩展弹窗；`is_fullscreen_active` 同步兼容 `ClipHost` 深层子窗口。
- **修复交互、焦点竞态、资源泄漏与边界防护**：
  - 异步聚焦 `focus_webpage_input_async` 新增 `FOCUS_INPUT_SEQ` 取消令牌与前台/窗口边界校验，配合 `tabs_select_in_flight` 消除切换期提前聚焦与错误快照污染。
  - 顶栏修复快速点击/触控板轻点被 `begin_tab_reorder` 丢弃的问题，补充 `pressed` 按下校验防止拖入松手误触，隐藏/离开时清理悬停状态，收紧窄屏布局避免标签覆盖右侧按钮。
  - 托盘右键菜单与 `WM_HOTKEY` / `WM_APP_TRAY` / `WM_COMMAND` / `WM_TAB_*` 补齐 `modal_open` 防护；`GdiplusStartup` 移至单实例锁后并改为 RAII 释放；`shutdown_cleanup()` 增加幂等保护并在 `WM_QUIT` 退出路径兜底调用；`dialog.rs` / `settings_dialog.rs` / `hotzone_editor.rs` 统一改为 `std::sync::Once` 单次注册窗口类，消除 `dialog.rs` 画刷泄漏并修复 `settings_dialog.rs` 深色复选框文字色；`save_ini_sites` 清洗站点名中的 `|` 与换行，`normalize_site_url` 拒绝空 scheme/host 的无效 URL。

## v1.4.2
- **修复切换标签后 Edge 垂直标签栏展开遮挡网页 & 消除高频 `SWP_FRAMECHANGED` 抖动**：
  - `ClipHost` 切换站点时，若焦点已在 Edge 子窗口内且目标标签位于前 8 个，优先发送 `Ctrl+1..8` 原生切标签（毫秒级响应，不触碰 Edge 垂直标签栏）；其余场景使用 UIA `EdgeTab` 切换后立即将焦点移至网页 `Document`，避免折叠态垂直标签栏保持展开遮挡页面。
  - 为 `sync_tabs_region` 增加 `tabs_fit_key` 尺寸缓存，且常规 `fit_child` 不再传递 `SWP_FRAMECHANGED`，消除原先 `poll()` 每秒 20 次向 Edge 发送重布局消息导致的闪烁与悬停状态异常。

## v1.4.1
- **修复单窗口 `ClipHost` 模式下 `Tab` / `Shift+Tab`、长按 `Tab` 切换器与 `Esc` 失效**：Edge 被 `SetParent` 嵌入 `ClipHost` 后，点击网页时 `GetForegroundWindow()` 返回的是深层子窗口 `Chrome_RenderWidgetHostHWND`（而非 `ClipHost`），其 `GW_OWNER` 为空。现在 `is_owned_by_edge` 与 `force_foreground_window` 同步校验 `GetAncestor(hwnd, GA_ROOT) == root_edge`，`Esc` 与动画交接处的焦点判定统一改用 `is_owned_by_edge`，一次性恢复短按 `Tab` / `Shift+Tab` 切站、长按 `Tab` 三列切换器、`Esc` 收起面板、失焦自动收起与置顶释放。
- **避免网页内 `role="tab"` 干扰标签索引**：`find_edge_tabs` 优先筛选 `ClassName == "EdgeTab"` 的原生浏览器标签项，防止网页自身的标签控件混入 UIA 结果导致切错页。

## v1.4.0
- **切换网址零弹窗（单窗口多标签 `ClipHost` 托管模式）**：新增 `[Behavior] WindowMode = tabs | app`（默认 `tabs`）。默认将全部配置站点托管到同一个 Edge 窗口的原生标签页中，并通过 `ClipHost`（`SetParent` + `WS_CHILD` 裁剪容器）按 `Chrome_RenderWidgetHostHWND` 实际边界自动裁剪掉顶部标签栏、地址栏、书签栏和左侧垂直标签栏（兼容展开/收起垂直标签与不同 DPI）。
- **彻底解决切换网站弹出 Edge 窗口问题**：切换 `Muse` / `Gemini` / `ChatGPT` / `Deepseek` / `Telegram` / `LiteMonitor` / `Todoist` 等站点时不再创建或弹出任何新 Edge 窗口，所有页面保留完整 DOM、草稿、WebSocket、Edge 登录态与扩展；切站采用带代次丢弃的异步 UI Automation（`select_edge_tab_async`），避免 `SetParent` 跨进程死锁并在切换完成后自动聚焦输入框。
- **原生 Win11 卡片外框**：`ClipHost` 容器直接应用 `DWMWCP_ROUND` 与 `DWMWA_BORDER_COLOR`（浅/深主题自动切换），与顶栏 0 像素齐平且无任何左侧/底部溢色边框。
- **站点管理联动**：单窗口模式下拖动重排仅调整映射零重载；右键新增/编辑/删除站点直接在托管窗口内操作（`Ctrl+T` / 地址栏导航 / `Ctrl+W`），失败时自动回退重建；退出时先安全 `SetParent(null)` 还原再关闭窗口。如需旧版每站点独立窗口模式，可在 `config.ini` 中设置 `WindowMode=app`。

## v1.3.11
- **修复启动时连续弹出站点窗口与抢焦点**：Microsoft Edge 在已有浏览器进程（含后台启动增强）时，会忽略 `--window-position`、`--window-size`、`--start-minimized` 和 `STARTUPINFO.wShowWindow`，导致 `v1.3.7` 默认开启 `PreloadAllSites=1` 后，启动时依次在屏幕上弹出全部站点窗口并多次抢占前台。现在将 `PreloadAllSites` 默认值改为 `0`（仅按 `PreloadDefaultSite` 预热首站，恢复 `v1.3.6` 前的启动行为），设置弹窗复选框同步提示开启后会闪窗且占内存。
- **隐藏后立即归还前台焦点**：新增 `restore_foreground_if_owned` 辅助函数，工作线程捕获并 `SW_HIDE` 新窗口后立即检查并归还前台焦点，不再等待主线程 `prepare_panel_window` 的多次跨进程调用；同时防止将焦点错误“归还”给隐藏的 Edge 自身。

## v1.3.10
- **重写项目交接文档**：按 v1.3.9 实际代码完整重写 `HANDOFF.md`，覆盖仓库与部署双目录关系、构建/测试/自动发布流程、线程与消息表、源码模块地图、设置窗与热键录制、后台预加载队列、图标与 PE 资源配置格式、Win32/GDI/DWM 不变量、已知限制与故障排查。本版本仅同步版本号与文档，无程序行为改动。

## v1.3.9
- **进一步缩短预加载闪窗窗口**：`spawn_and_find_app_window` 首次扫描不再等待，之后以 5ms 间隔轮询（总超时仍为 8 秒），捕获到 Edge 窗口的同一轮即 `SW_HIDE`，把可见到隐藏的间隔从最多约 20ms 压到一帧以内。
- **修复最大化初始状态导致的几何异常**：Edge 在已有进程下可能把新窗口创建为最大化。工作线程隐藏后，`prepare_panel_window` 在隐藏状态下清除 `WS_MAXIMIZE` / `WS_MINIMIZE` 样式位再 `SetWindowPos`，无需重新显示窗口也能让隐藏坐标与面板几何保持正确。

## v1.3.8
- **进一步抑制预加载闪窗**：Edge 在已有浏览器进程下会忽略 `--window-position` 并以最大化尺寸创建新窗口。现在工作线程一捕获到新窗口就立即 `SW_HIDE`，主线程 `prepare_panel_window` 也先隐藏，只对原本仍可见且最大化/最小化的窗口才做恢复；预加载与交互启动全程不在桌面闪现窗口，隐藏后仍能正确归位到面板几何。

## v1.3.7
- **启动时后台静默预加载全部站点**：启动后由单独的串行工作线程依次创建 Edge `--app` 窗口；后台预热以 `--window-position=-32000,-32000` 屏外创建，主线程收到完成消息后隐藏、去掉任务栏样式并归位到顶部隐藏坐标，相邻站点间隔 300ms，不阻塞界面、不连闪白窗。
- **优先级插队与代次校验**：用户呼出面板或切到尚未预热的站点时，该站点以交互优先级插到队首；若它正在预热则直接升级为交互任务，当前任务结束后无缝接上并显示。增删/编辑/重排站点、重载配置时递增站点代次，过期回调窗口直接关闭；托盘退出时取消队列与在途任务、等待工作线程并关闭全部托管窗口。
- **`PreloadAllSites` 配置与界面开关**：新增 `[Behavior] PreloadAllSites`（默认 `1`；设为 `0` 时回退旧的 `PreloadDefaultSite` 仅预热首站），设置弹窗新增「启动时预加载所有站点」复选框并即时写回生效。新增队列调度与配置解析单元测试。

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

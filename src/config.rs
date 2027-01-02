use std::fs;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_DELETE, VK_ESCAPE,
    VK_F1, VK_F4, VK_LWIN, VK_MENU, VK_OEM_3, VK_RETURN, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dimension {
    Full,
    Percent(f32),
    Pixels(i32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HorizontalPos {
    Left,
    Center,
    Right,
    Percent(f32),
    Pixels(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteEntry {
    pub name: String,
    pub url: String,
    pub hotkey: Option<HotkeySpec>,
    pub auto_focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PromptNewChatMode {
    #[default]
    FollowDefault,
    NewChat,
    CurrentChat,
}

impl PromptNewChatMode {
    pub fn resolve(self, default_new_chat: bool) -> bool {
        match self {
            PromptNewChatMode::FollowDefault => default_new_chat,
            PromptNewChatMode::NewChat => true,
            PromptNewChatMode::CurrentChat => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotPrompt {
    pub label: String,
    pub prompt: String,
    pub target_site: Option<String>,
    pub new_chat: PromptNewChatMode,
}

pub fn default_screenshot_prompts() -> Vec<ScreenshotPrompt> {
    vec![
        ScreenshotPrompt {
            label: "讲解".to_string(),
            prompt: "详细讲解这道题".to_string(),
            target_site: None,
            new_chat: PromptNewChatMode::FollowDefault,
        },
        ScreenshotPrompt {
            label: "整理".to_string(),
            prompt: "整理，简单符号用unicode，公式行内用 $...$，独立公式用 $$...$$".to_string(),
            target_site: None,
            new_chat: PromptNewChatMode::FollowDefault,
        },
        ScreenshotPrompt {
            label: "翻译".to_string(),
            prompt: "翻译成自然流畅的中文".to_string(),
            target_site: None,
            new_chat: PromptNewChatMode::FollowDefault,
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimStyle {
    Pop,
    Slide,
    Reveal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

/// 用户的主题偏好：手动浅色、手动深色，或跟随 Windows 系统主题。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePref {
    Light,
    Dark,
    System,
}

impl ThemePref {
    pub fn resolve(self) -> Theme {
        match self {
            ThemePref::Light => Theme::Light,
            ThemePref::Dark => Theme::Dark,
            ThemePref::System => detect_windows_theme(),
        }
    }
}

/// 读取 Windows 当前应用深浅色模式（HKCU\...\Personalize\AppsUseLightTheme）。
pub fn detect_windows_theme() -> Theme {
    unsafe {
        let subkey: Vec<u16> =
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
        let val_name: Vec<u16> = "AppsUseLightTheme"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        ) != 0
        {
            return Theme::Light;
        }
        let mut data: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut reg_type: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            (&mut data as *mut u32).cast(),
            &mut size,
        );
        RegCloseKey(hkey);
        if rc == 0 && data == 0 {
            Theme::Dark
        } else {
            Theme::Light
        }
    }
}

/// 面板宿主类型：内置 WebView2（默认）或旧版托管 Edge 窗口（可回退）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostType {
    WebView2,
    Edge,
}

/// 外链打开策略：面板内弹窗打开（默认）或使用默认浏览器打开（自动保留 OAuth 尺寸弹窗）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalLinkMode {
    Popup,
    Browser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub vk: u32,
    pub display: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub fallback_url: String,
    pub height: Dimension,
    pub width: Dimension,
    pub pos_x: HorizontalPos,
    pub titlebar_crop_dip: i32,
    pub tab_bar_height_dip: i32,
    pub theme_pref: ThemePref,
    pub theme: Theme,
    /// [Appearance] OpacityPct：面板不透明度百分比（30-100）
    pub opacity_pct: u8,
    pub sites: Vec<SiteEntry>,
    pub hot_zone_px: i32,
    pub hot_zone_start_pct: f32,
    pub hot_zone_end_pct: f32,
    pub show_delay_ms: u32,
    pub hide_delay_ms: u32,
    pub anim_duration_ms: u32,
    pub anim_style: AnimStyle,
    pub bottom_tolerance_px: i32,
    pub pause_on_fullscreen: bool,
    pub toggle_hotkey: Option<HotkeySpec>,
    pub screenshot_hotkey: Option<HotkeySpec>,
    pub screenshot_target_site: String,
    pub screenshot_prompts: Vec<ScreenshotPrompt>,
    /// [Behavior] PromptAutoSend：点击快捷提示词时是否自动回车/点击发送（默认 0=仅填入不自动发送）
    pub prompt_auto_send: bool,
    /// [Behavior] PromptNewChat：截图/划词发送到 AI 前是否默认新开空白会话（默认 0=沿用当前会话）
    pub prompt_new_chat: bool,
    pub keep_open_when_focused: bool,
    pub preload_default_site: bool,
    pub auto_focus_on_show: bool,
    pub edge_path: String,
    pub edge_profile: String,
    /// [Behavior] HostType：webview2（默认）/ edge（旧版逻辑，可回退）
    pub host_type: HostType,
    /// [Behavior] MaxPreloadSites：WebView2 宿主预加载上限，0 = 不限（全站预加载）
    pub max_preload_sites: usize,
    /// [Behavior] Portable：1 = WebView2 用户数据目录放到 EXE 同目录
    pub portable: bool,
    /// [Behavior] UserDataDir：自定义 WebView2 用户数据目录（留空=默认；相对路径基于 EXE 目录）
    pub user_data_dir: String,
    pub download_dir: String,
    /// [SiteZoom] 站点级缩放记忆：键为站点 URL，值为百分比（50..=200；100 不持久化）
    pub site_zoom: std::collections::HashMap<String, u16>,
    /// [Behavior] ExternalLinkMode：popup（默认）/ browser（保留 OAuth 尺寸弹窗）
    pub external_link_mode: ExternalLinkMode,
}

const DEFAULT_HIDE_DELAY_MS: u32 = 120;
const DEFAULT_ANIM_DURATION_MS: u32 = 160;
const LEGACY_DEFAULT_HIDE_DELAY_MS: u32 = 300;
const LEGACY_DEFAULT_ANIM_DURATION_MS: u32 = 220;

pub const DEFAULT_CONFIG_INI: &str = r#"[Panel]
; 单站点兜底 URL（仅在 [Sites] 为空时生效）
Url=https://chatgpt.com
; 面板总高度：支持百分比（如 72%）或物理像素（如 640）
Height=72%
; 面板宽度：Full（全屏宽）或百分比（如 60%）或像素值；也可通过顶部控制条按钮或边缘拖拽实时调节
Width=60%
; 面板水平位置（当宽度小于 Full 时生效）：Center（水平居中，默认）/ Right（右上角）/ Left / 百分比（如 70%）
PosX=Center
; Edge App 顶部标题栏裁剪高度（逻辑像素 DIP，自动按显示器 DPI 缩放；设为 0 则保留标题栏）
TitleBarCropDip=36
; 顶部极简站点切换条高度（逻辑像素 DIP；设为 0 隐藏切换条）
TabBarHeightDip=40

[Appearance]
; 界面主题：light（Win11 浅色原生卡片风，默认）/ dark（深色风）
Theme=light
; 面板不透明度百分比（30-100，在顶栏滚动滚轮也可实时调节）
OpacityPct=100

[Sites]
; 站点列表，格式：序号=显示名称|网址（切换时保持各自页面状态，复用 Edge 登录态）
; 注意：Muse 请按你实际使用的网址修改（例如 https://muse.chat 或其他地址）
1=Muse|https://muse.ai
2=ChatGPT|https://chatgpt.com
3=Gemini|https://gemini.google.com

[Trigger]
; 顶部热区高度（物理像素）
HotZonePx=2
; 顶部热区水平起始与结束百分比（默认 20~80，跟随默认水平居中、宽度 60% 的面板）
HotZoneStartPct=20.0
HotZoneEndPct=80.0
; 鼠标停留在顶部热区多久后滑出（ms）
ShowDelayMs=200
; 鼠标移出面板多久后自动收起（ms）
HideDelayMs=120
; 滑出/收起动画时长（ms，采用 DWM 垂直同步渲染，0 表示无动画瞬间切换）
AnimDurationMs=160
; 弹出动画风格：Pop（20 DIP 短滑＋淡入，默认）/ Slide（24 DIP 短滑＋淡入）/ Reveal（顶部卷帘展开）
AnimStyle=Pop
; 面板底部防误收容差带（物理像素）
BottomTolerancePx=8

[Behavior]
; 全屏应用（游戏/全屏视频）时暂停热区触发：1=暂停，0=不暂停
PauseOnFullscreen=1
; 全局手动切换面板显隐热键：支持 Ctrl+Alt+Space 或 ^!Space 格式
ToggleHotkey=Ctrl+Alt+Space
; 截图发送到 AI 站点的全局热键：格式同上，留空表示禁用
ScreenshotHotkey=Ctrl+Alt+A
; 截图目标站点名称（留空=默认第 1 个站点）
ScreenshotTargetSite=
; 点击快捷提示词后是否自动回车发送：1=自动发送，0=仅填入输入框（默认）
PromptAutoSend=0
; 截图/划词发送到 AI 前是否默认新开空白会话：1=新开会话，0=沿用当前会话（默认）
PromptNewChat=0
; 面板获得焦点时是否阻止自动收起：0=移开鼠标即自动收起（推荐，配合固定按钮使用），1=保持展开直到点击外部
KeepOpenWhenFocused=0
; 启动时自动预加载第一个站点：1=是，0=首次滑出时再打开
PreloadDefaultSite=1
; 面板滑出或切换站点时自动聚焦到网页输入框：1=是，0=否
AutoFocusOnShow=1
; Edge 可执行文件路径（留空则自动探测系统安装的 Edge）
EdgePath=
; Edge 配置文件目录名（留空使用 Edge 默认配置，如 Default 或 Profile 1）
EdgeProfile=
; 面板宿主类型：webview2（内置 WebView2，默认）/ edge（旧版托管 Edge 窗口，可回退）
HostType=webview2
; WebView2 宿主预加载站点数量上限（0=不限，全站预加载）
MaxPreloadSites=0
; 便携模式：1=WebView2 用户数据目录放到 EXE 同目录（默认放 %LOCALAPPDATA%\TopPeek\WebView2Data）
Portable=0
; WebView2 用户数据目录（留空=默认；支持绝对路径，或相对 EXE 目录的相对路径）
UserDataDir=
; 自定义下载目录（留空=系统默认下载目录；支持绝对路径或相对 EXE 目录，仅 WebView2，即时生效）
DownloadDir=

[ScreenshotPrompts]
; 截图浮条自定义快捷提示词，格式：序号=按钮名称|提示词内容（换行用 \n 表示）
1=讲解|详细讲解这道题
2=整理|整理，简单符号用unicode，公式行内用 $...$，独立公式用 $$...$$
3=翻译|翻译成自然流畅的中文
"#;

impl Default for Config {
    fn default() -> Self {
        Self {
            fallback_url: "https://chatgpt.com".to_string(),
            height: Dimension::Percent(72.0),
            width: Dimension::Percent(60.0),
            pos_x: HorizontalPos::Center,
            titlebar_crop_dip: 36,
            tab_bar_height_dip: 40,
            theme_pref: ThemePref::Light,
            theme: Theme::Light,
            opacity_pct: 100,
            sites: vec![
                SiteEntry {
                    name: "Muse".to_string(),
                    url: "https://muse.ai".to_string(),
                    hotkey: None,
                    auto_focus: true,
                },
                SiteEntry {
                    name: "ChatGPT".to_string(),
                    url: "https://chatgpt.com".to_string(),
                    hotkey: None,
                    auto_focus: true,
                },
                SiteEntry {
                    name: "Gemini".to_string(),
                    url: "https://gemini.google.com".to_string(),
                    hotkey: None,
                    auto_focus: true,
                },
            ],
            hot_zone_px: 2,
            hot_zone_start_pct: 20.0,
            hot_zone_end_pct: 80.0,
            show_delay_ms: 200,
            hide_delay_ms: DEFAULT_HIDE_DELAY_MS,
            anim_duration_ms: DEFAULT_ANIM_DURATION_MS,
            anim_style: AnimStyle::Pop,
            bottom_tolerance_px: 8,
            pause_on_fullscreen: true,
            toggle_hotkey: parse_hotkey("Ctrl+Alt+Space"),
            screenshot_hotkey: parse_hotkey("Ctrl+Alt+A"),
            screenshot_target_site: String::new(),
            screenshot_prompts: default_screenshot_prompts(),
            prompt_auto_send: false,
            prompt_new_chat: false,
            keep_open_when_focused: false,
            preload_default_site: true,
            auto_focus_on_show: true,
            edge_path: String::new(),
            edge_profile: String::new(),
            host_type: HostType::WebView2,
            max_preload_sites: 0,
            portable: false,
            user_data_dir: String::new(),
            download_dir: String::new(),
            site_zoom: std::collections::HashMap::new(),
            external_link_mode: ExternalLinkMode::Popup,
        }
    }
}

fn local_app_data_dir() -> Option<PathBuf> {
    let v = std::env::var_os("LOCALAPPDATA")?;
    if v.is_empty() {
        return None;
    }
    Some(PathBuf::from(v).join("TopPeek"))
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".toppeek_write_probe_{}", std::process::id()));
    let ok = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    if ok {
        let _ = fs::remove_file(&probe);
    }
    ok
}

fn ensure_parent_dir(path: &Path) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
}

pub fn config_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            // 1. 显式便携模式
            if exe_dir.join("portable.txt").exists() {
                return exe_dir.join("config.ini");
            }
            // 2. 安装版模式
            if exe_dir.join(".installed").exists() {
                if let Some(dir) = local_app_data_dir() {
                    return dir.join("config.ini");
                }
            }
            // 3. 兼容现有便携 / 开发目录
            if exe_dir.join("config.ini").exists() {
                return exe_dir.join("config.ini");
            }
            // 4. 单文件放可写目录时保持便携体验
            if dir_is_writable(exe_dir) {
                return exe_dir.join("config.ini");
            }
            // 5. 只读目录兜底
            if let Some(dir) = local_app_data_dir() {
                return dir.join("config.ini");
            }
        }
    }
    PathBuf::from("config.ini")
}

const AUTOSTART_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE: &str = "TopPeek";

fn registry_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn normalize_win_path(s: &str) -> String {
    let trimmed = s.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    unquoted.trim().replace('/', "\\")
}

/// 检查当前用户的 Run 注册表项中是否存在指向当前 TopPeek.exe 的启动命令。
pub fn is_autostart_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let subkey = registry_wide(AUTOSTART_SUBKEY);
    let value_name = registry_wide(AUTOSTART_VALUE);
    let mut hkey: HKEY = std::ptr::null_mut();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if opened != 0 || hkey.is_null() {
        return false;
    }
    let mut value_type = 0u32;
    let mut bytes = 0u32;
    let queried = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    let matches = if queried == 0 && value_type == REG_SZ && bytes >= 2 {
        let len = (bytes as usize).div_ceil(2);
        let mut buf = vec![0u16; len];
        let mut read_bytes = (len * 2) as u32;
        let read_status = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                std::ptr::null(),
                &mut value_type,
                buf.as_mut_ptr().cast(),
                &mut read_bytes,
            )
        };
        if read_status == 0 && value_type == REG_SZ {
            let actual_units = (read_bytes as usize) / 2;
            let slice = &buf[..actual_units.min(buf.len())];
            let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            let reg_path = String::from_utf16_lossy(&slice[..end]);
            let reg_norm = normalize_win_path(&reg_path);
            let exe_norm = normalize_win_path(&exe.to_string_lossy());
            !reg_norm.is_empty() && reg_norm.eq_ignore_ascii_case(&exe_norm)
        } else {
            false
        }
    } else {
        false
    };
    unsafe {
        RegCloseKey(hkey);
    }
    matches
}

/// 写入或删除当前用户的开机自启动项。
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let subkey = registry_wide(AUTOSTART_SUBKEY);
    let value_name = registry_wide(AUTOSTART_VALUE);
    let mut hkey: HKEY = std::ptr::null_mut();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if opened != 0 || hkey.is_null() {
        return Err(format!("无法打开开机自启动注册表项（Win32 错误 {opened}）"));
    }
    let result = if enabled {
        match std::env::current_exe() {
            Ok(exe) => {
                let command = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
                let status = unsafe {
                    RegSetValueExW(
                        hkey,
                        value_name.as_ptr(),
                        0,
                        REG_SZ,
                        wide.as_ptr().cast(),
                        (wide.len() * 2) as u32,
                    )
                };
                if status == 0 {
                    Ok(())
                } else {
                    Err(format!("写入开机自启动失败（Win32 错误 {status}）"))
                }
            }
            Err(err) => Err(format!("无法获取当前程序路径：{err}")),
        }
    } else {
        let status = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        if status == 0 || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("删除开机自启动失败（Win32 错误 {status}）"))
        }
    };
    unsafe {
        RegCloseKey(hkey);
    }
    result
}

pub(crate) fn atomic_write_string(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
    ensure_parent_dir(path);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.ini");
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.toppeek-{pid}-{seq}.tmp"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

fn read_ini_for_update(path: &Path) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(content) => Some(content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            Some(DEFAULT_CONFIG_INI.to_string())
        }
        Err(_) => None,
    }
}

fn strip_newlines(s: &str) -> String {
    s.chars().filter(|&c| c != '\r' && c != '\n').collect()
}

fn sanitize_pipe_field(s: &str) -> String {
    s.chars()
        .filter(|&c| c != '\r' && c != '\n')
        .map(|c| if c == '|' { '｜' } else { c })
        .collect()
}

pub fn load_or_create_config(path: &Path) -> Config {
    match fs::read_to_string(path) {
        Ok(content) => {
            let mut cfg = parse_ini(&content);
            if cfg.hide_delay_ms == LEGACY_DEFAULT_HIDE_DELAY_MS
                && cfg.anim_duration_ms == LEGACY_DEFAULT_ANIM_DURATION_MS
            {
                cfg.hide_delay_ms = DEFAULT_HIDE_DELAY_MS;
                cfg.anim_duration_ms = DEFAULT_ANIM_DURATION_MS;
                let _ = update_ini_key(
                    path,
                    "Trigger",
                    "HideDelayMs",
                    &DEFAULT_HIDE_DELAY_MS.to_string(),
                );
                let _ = update_ini_key(
                    path,
                    "Trigger",
                    "AnimDurationMs",
                    &DEFAULT_ANIM_DURATION_MS.to_string(),
                );
            }
            cfg
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let _ = atomic_write_string(path, DEFAULT_CONFIG_INI);
            parse_ini(DEFAULT_CONFIG_INI)
        }
        Err(_) => {
            // 读取异常（文件被占用、权限不足或非 UTF-8）时绝不覆盖用户原配置，仅内存回退默认配置。
            parse_ini(DEFAULT_CONFIG_INI)
        }
    }
}

pub fn validate_config_ini(content: &str) -> Result<(), String> {
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    if text.trim().is_empty() {
        return Err("配置文件为空。".to_string());
    }
    let mut has_section = false;
    let mut section = String::new();
    let mut has_explicit_site = false;
    let mut has_panel_url = false;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            let name = t[1..t.len() - 1].trim();
            if name.eq_ignore_ascii_case("Panel")
                || name.eq_ignore_ascii_case("Appearance")
                || name.eq_ignore_ascii_case("Sites")
                || name.eq_ignore_ascii_case("Trigger")
                || name.eq_ignore_ascii_case("Behavior")
                || name.eq_ignore_ascii_case("ScreenshotPrompts")
                || name.eq_ignore_ascii_case("SiteZoom")
            {
                has_section = true;
            }
            section = name.to_ascii_lowercase();
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            if section == "sites" && parse_site_entry(v).is_some() {
                has_explicit_site = true;
            } else if section == "panel"
                && k.trim().eq_ignore_ascii_case("url")
                && normalize_site_url(v).is_some()
            {
                has_panel_url = true;
            }
        }
    }
    if !has_section {
        return Err("缺少有效的 TopPeek 配置节（如 [Panel] / [Sites] / [Trigger]）。".to_string());
    }
    if !has_explicit_site && !has_panel_url {
        return Err("配置中未包含任何有效站点。".to_string());
    }
    Ok(())
}

pub fn parse_ini(content: &str) -> Config {
    let mut cfg = Config::default();
    let mut section = String::new();
    let mut raw_sites: Vec<(Option<i32>, usize, SiteEntry)> = Vec::new();
    let mut saw_sites_section = false;
    let mut raw_prompts: Vec<(Option<i32>, usize, ScreenshotPrompt)> = Vec::new();
    let mut saw_prompts_section = false;
    let mut saw_pos_x = false;
    let mut raw_zooms: Vec<(String, u16)> = Vec::new();

    let clean = content.strip_prefix('\u{feff}').unwrap_or(content);

    for (idx, raw_line) in clean.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section == "sites" {
                saw_sites_section = true;
            } else if section == "screenshotprompts" {
                saw_prompts_section = true;
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();

        match section.as_str() {
            "panel" => match key.to_ascii_lowercase().as_str() {
                "url" => {
                    if !val.is_empty() {
                        cfg.fallback_url = val.to_string();
                    }
                }
                "height" => {
                    if let Some(d) = parse_dimension(val) {
                        cfg.height = d;
                    }
                }
                "width" => {
                    if let Some(d) = parse_dimension(val) {
                        cfg.width = d;
                    }
                }
                "posx" => {
                    if let Some(p) = parse_horizontal_pos(val) {
                        cfg.pos_x = p;
                        saw_pos_x = true;
                    }
                }
                "align" => {
                    if !saw_pos_x {
                        if let Some(p) = parse_horizontal_pos(val) {
                            cfg.pos_x = p;
                        }
                    }
                }
                "titlebarcropdip" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.titlebar_crop_dip = n.clamp(0, 120);
                    }
                }
                "tabbarheightdip" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.tab_bar_height_dip = n.clamp(0, 80);
                    }
                }
                _ => {}
            },
            "sites" => {
                if let Some(entry) = parse_site_entry(val) {
                    let order = key.parse::<i32>().ok();
                    raw_sites.push((order, idx, entry));
                }
            }
            "screenshotprompts" => {
                if let Some((label, rest)) = val.split_once('|') {
                    let label = label.trim();
                    if !label.is_empty() {
                        let (prompt_raw, target_site, new_chat) = split_prompt_meta(rest);
                        raw_prompts.push((
                            key.parse::<i32>().ok(),
                            idx,
                            ScreenshotPrompt {
                                label: label.to_string(),
                                prompt: unescape_prompt_value(prompt_raw),
                                target_site,
                                new_chat,
                            },
                        ));
                    }
                }
            }
            "sitezoom" => {
                if let Some((pct_str, url)) = val.split_once('|') {
                    let url = url.trim();
                    if !url.is_empty() {
                        if let Ok(pct) = pct_str.trim().parse::<u16>() {
                            if (50..=200).contains(&pct) && pct != 100 {
                                raw_zooms.push((url.to_string(), pct));
                            }
                        }
                    }
                }
            }
            "trigger" => match key.to_ascii_lowercase().as_str() {
                "hotzonepx" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.hot_zone_px = n.clamp(1, 50);
                    }
                }
                "hotzonestartpct" => {
                    if let Ok(n) = val.trim_end_matches('%').trim().parse::<f32>() {
                        if n.is_finite() {
                            cfg.hot_zone_start_pct = n.clamp(0.0, 99.0);
                        }
                    }
                }
                "hotzoneendpct" => {
                    if let Ok(n) = val.trim_end_matches('%').trim().parse::<f32>() {
                        if n.is_finite() {
                            cfg.hot_zone_end_pct = n.clamp(1.0, 100.0);
                        }
                    }
                }
                "showdelayms" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.show_delay_ms = n.clamp(0, 5000);
                    }
                }
                "hidedelayms" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.hide_delay_ms = n.clamp(0, 5000);
                    }
                }
                "animdurationms" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.anim_duration_ms = n.clamp(0, 1000);
                    }
                }
                "animstyle" => match val.trim().to_ascii_lowercase().as_str() {
                    "pop" | "c2" => cfg.anim_style = AnimStyle::Pop,
                    "slide" | "c1" => cfg.anim_style = AnimStyle::Slide,
                    "reveal" | "c3" => cfg.anim_style = AnimStyle::Reveal,
                    _ => {}
                },
                "bottomtolerancepx" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.bottom_tolerance_px = n.clamp(0, 80);
                    }
                }
                _ => {}
            },
            "behavior" => match key.to_ascii_lowercase().as_str() {
                "pauseonfullscreen" => {
                    cfg.pause_on_fullscreen = parse_bool(val, cfg.pause_on_fullscreen)
                }
                "togglehotkey" => {
                    if val.is_empty() || val.eq_ignore_ascii_case("none") {
                        cfg.toggle_hotkey = None;
                    } else if let Some(hk) = parse_hotkey(val) {
                        cfg.toggle_hotkey = Some(hk);
                    }
                }
                "screenshothotkey" => cfg.screenshot_hotkey = parse_hotkey(val),
                "screenshottargetsite" => cfg.screenshot_target_site = val.trim().to_string(),
                "promptautosend" => {
                    cfg.prompt_auto_send = parse_bool(val, cfg.prompt_auto_send);
                }
                "promptnewchat" => {
                    cfg.prompt_new_chat = parse_bool(val, cfg.prompt_new_chat);
                }
                "keepopenwhenfocused" => {
                    cfg.keep_open_when_focused = parse_bool(val, cfg.keep_open_when_focused);
                }
                "preloaddefaultsite" => {
                    cfg.preload_default_site = parse_bool(val, cfg.preload_default_site);
                }
                "autofocusonshow" => {
                    cfg.auto_focus_on_show = parse_bool(val, cfg.auto_focus_on_show);
                }
                "edgepath" => cfg.edge_path = val.to_string(),
                "edgeprofile" => cfg.edge_profile = val.to_string(),
                "hosttype" => {
                    cfg.host_type = if val.trim().eq_ignore_ascii_case("edge") {
                        HostType::Edge
                    } else {
                        HostType::WebView2
                    };
                }
                "externallinkmode" => {
                    cfg.external_link_mode = if val.trim().eq_ignore_ascii_case("browser") {
                        ExternalLinkMode::Browser
                    } else {
                        ExternalLinkMode::Popup
                    };
                }
                "maxpreloadsites" => {
                    if let Ok(n) = val.parse::<usize>() {
                        cfg.max_preload_sites = n.min(64);
                    }
                }
                "portable" => cfg.portable = parse_bool(val, cfg.portable),
                "userdatadir" => cfg.user_data_dir = val.to_string(),
                "downloaddir" => cfg.download_dir = val.to_string(),
                _ => {}
            },
            "appearance" if key.eq_ignore_ascii_case("theme") => {
                let v = val.trim();
                if v.eq_ignore_ascii_case("light") {
                    cfg.theme_pref = ThemePref::Light;
                    cfg.theme = Theme::Light;
                } else if v.eq_ignore_ascii_case("dark") {
                    cfg.theme_pref = ThemePref::Dark;
                    cfg.theme = Theme::Dark;
                } else if v.eq_ignore_ascii_case("system")
                    || v.eq_ignore_ascii_case("auto")
                    || v.eq_ignore_ascii_case("follow")
                {
                    cfg.theme_pref = ThemePref::System;
                    cfg.theme = cfg.theme_pref.resolve();
                }
            }
            "appearance" if key.eq_ignore_ascii_case("opacitypct") => {
                if let Ok(pct) = val.trim().parse::<u8>() {
                    cfg.opacity_pct = pct.clamp(30, 100);
                }
            }
            _ => {}
        }
    }

    if cfg.hot_zone_end_pct <= cfg.hot_zone_start_pct {
        cfg.hot_zone_end_pct = (cfg.hot_zone_start_pct + 1.0).min(100.0);
    }

    if saw_sites_section {
        if raw_sites.is_empty() {
            cfg.sites = vec![SiteEntry {
                name: infer_site_name(&cfg.fallback_url),
                url: cfg.fallback_url.clone(),
                hotkey: None,
                auto_focus: true,
            }];
        } else {
            raw_sites.sort_by_key(|(num, line_idx, _)| (num.unwrap_or(i32::MAX), *line_idx));
            cfg.sites = raw_sites.into_iter().map(|(_, _, entry)| entry).collect();
        }
    }
    if saw_prompts_section {
        raw_prompts.sort_by_key(|(num, line_idx, _)| (num.unwrap_or(i32::MAX), *line_idx));
        cfg.screenshot_prompts = raw_prompts.into_iter().map(|(_, _, prompt)| prompt).collect();
    }
    for (url, pct) in raw_zooms {
        cfg.site_zoom.insert(url, pct);
    }

    cfg
}

fn parse_horizontal_pos(val: &str) -> Option<HorizontalPos> {
    let s = val.trim();
    if s.is_empty() {
        return None;
    }
    match s.to_ascii_lowercase().as_str() {
        "left" => return Some(HorizontalPos::Left),
        "center" | "centre" => return Some(HorizontalPos::Center),
        "right" => return Some(HorizontalPos::Right),
        _ => {}
    }
    if let Some(pct_str) = s.strip_suffix('%') {
        let pct = pct_str.trim().parse::<f32>().ok()?;
        if !pct.is_finite() {
            return None;
        }
        return Some(HorizontalPos::Percent(pct.clamp(0.0, 100.0)));
    }
    let px = s
        .strip_suffix("px")
        .unwrap_or(s)
        .trim()
        .parse::<i32>()
        .ok()?;
    Some(HorizontalPos::Pixels(px))
}

pub fn format_horizontal_pos(pos: HorizontalPos) -> String {
    match pos {
        HorizontalPos::Left => "Left".to_string(),
        HorizontalPos::Center => "Center".to_string(),
        HorizontalPos::Right => "Right".to_string(),
        HorizontalPos::Percent(p) => {
            let rounded = (p * 10.0).round() / 10.0;
            if (rounded - rounded.round()).abs() < 0.05 {
                format!("{}%", rounded.round() as i32)
            } else {
                format!("{rounded:.1}%")
            }
        }
        HorizontalPos::Pixels(px) => format!("{px}px"),
    }
}

pub fn format_dimension(dim: Dimension) -> String {
    match dim {
        Dimension::Full => "Full".to_string(),
        Dimension::Percent(p) => {
            if p >= 99.5 {
                "Full".to_string()
            } else {
                format!("{}%", p.round() as i32)
            }
        }
        Dimension::Pixels(px) => px.to_string(),
    }
}

#[cfg(test)]
pub fn format_theme(theme: Theme) -> &'static str {
    match theme {
        Theme::Light => "light",
        Theme::Dark => "dark",
    }
}

pub fn format_theme_pref(pref: ThemePref) -> &'static str {
    match pref {
        ThemePref::Light => "light",
        ThemePref::Dark => "dark",
        ThemePref::System => "system",
    }
}

pub fn format_external_link_mode(mode: ExternalLinkMode) -> &'static str {
    match mode {
        ExternalLinkMode::Popup => "popup",
        ExternalLinkMode::Browser => "browser",
    }
}

pub fn format_pct_value(pct: f32) -> String {
    let rounded = (pct * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{}", rounded.round() as i32)
    } else {
        format!("{rounded:.1}")
    }
}

pub fn normalize_hot_zone(start_pct: f32, end_pct: f32, hot_zone_px: i32) -> (f32, f32, i32) {
    let px = hot_zone_px.clamp(1, 50);
    let mut start = ((start_pct * 2.0).round() / 2.0).clamp(0.0, 98.0);
    let mut end = ((end_pct * 2.0).round() / 2.0).clamp(2.0, 100.0);
    if end - start < 2.0 {
        end = (start + 2.0).min(100.0);
        start = (end - 2.0).max(0.0);
    }
    (start, end, px)
}

fn update_ini_key_in_text(
    raw: &str,
    target_section: &str,
    target_key: &str,
    new_value: &str,
) -> String {
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let has_bom = raw.starts_with('\u{feff}');
    let had_trailing_newline = clean.ends_with('\n');
    let safe_val = strip_newlines(new_value);

    let mut lines: Vec<String> = clean.lines().map(|l| l.to_string()).collect();
    let mut current_section = String::new();
    let mut section_header_idx: Option<usize> = None;
    let mut section_last_item_idx: Option<usize> = None;
    let mut last_match: Option<(usize, String)> = None;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            if current_section.eq_ignore_ascii_case(target_section) {
                section_header_idx = Some(idx);
            }
            continue;
        }
        if current_section.eq_ignore_ascii_case(target_section) {
            section_last_item_idx = Some(idx);
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim().eq_ignore_ascii_case(target_key) {
                    last_match = Some((idx, k.trim().to_string()));
                }
            }
        }
    }

    if let Some((idx, key_name)) = last_match {
        lines[idx] = format!("{key_name}={safe_val}");
    } else {
        let new_line = format!("{target_key}={safe_val}");
        if let Some(insert_after) = section_last_item_idx.or(section_header_idx) {
            lines.insert(insert_after + 1, new_line);
        } else {
            lines.push(format!("[{target_section}]"));
            lines.push(new_line);
        }
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{feff}');
    }
    out.push_str(&lines.join(eol));
    if had_trailing_newline {
        out.push_str(eol);
    }
    out
}

pub fn update_ini_key(
    path: &Path,
    target_section: &str,
    target_key: &str,
    new_value: &str,
) -> bool {
    let Some(raw) = read_ini_for_update(path) else {
        return false;
    };
    let out = update_ini_key_in_text(&raw, target_section, target_key, new_value);
    atomic_write_string(path, &out).is_ok()
}

pub fn normalize_site_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.chars().any(char::is_whitespace) || s.contains('|') {
        return None;
    }
    if let Some((scheme, rest)) = s.split_once("://") {
        if rest.is_empty() {
            return None;
        }
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            Some(s.to_string())
        } else {
            None
        }
    } else {
        let authority = s.split(['/', '?', '#']).next().unwrap_or(s);
        if let Some((before_colon, after_colon)) = authority.split_once(':') {
            let is_ipv6 = authority.starts_with('[');
            let is_port = !before_colon.is_empty()
                && !after_colon.is_empty()
                && after_colon.chars().all(|c| c.is_ascii_digit());
            if !is_ipv6 && !is_port {
                return None;
            }
        }
        Some(format!("https://{s}"))
    }
}

fn save_ini_sites_in_text(raw: &str, sites: &[SiteEntry]) -> String {
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let has_bom = raw.starts_with('\u{feff}');
    let had_trailing_newline = clean.ends_with('\n');

    let old_lines: Vec<String> = clean.lines().map(|l| l.to_string()).collect();
    let mut new_lines: Vec<String> = Vec::with_capacity(old_lines.len() + sites.len() + 2);
    let mut current_section = String::new();
    let mut saw_sites = false;
    let mut wrote_sites = false;

    let append_site_lines = |dst: &mut Vec<String>| {
        for (idx, site) in sites.iter().enumerate() {
            let name = sanitize_pipe_field(&site.name);
            let url = sanitize_pipe_field(&site.url);
            match (&site.hotkey, site.auto_focus) {
                (Some(hk), true) => {
                    dst.push(format!("{}={}|{}|{}", idx + 1, name, url, hk.display));
                }
                (None, true) => {
                    dst.push(format!("{}={}|{}", idx + 1, name, url));
                }
                (Some(hk), false) => {
                    dst.push(format!(
                        "{}={}|{}|{}|nofocus",
                        idx + 1,
                        name,
                        url,
                        hk.display
                    ));
                }
                (None, false) => {
                    dst.push(format!("{}={}|{}||nofocus", idx + 1, name, url));
                }
            }
        }
    };

    for line in old_lines {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if current_section.eq_ignore_ascii_case("sites") && !wrote_sites {
                append_site_lines(&mut new_lines);
                wrote_sites = true;
            }
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            if current_section == "sites" {
                saw_sites = true;
            }
            new_lines.push(line);
            continue;
        }

        if current_section == "sites" {
            if (trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#'))
                && !wrote_sites
            {
                // Keep leading comments under [Sites] before site items are written.
                new_lines.push(line);
            }
            continue;
        }

        new_lines.push(line);
    }

    if saw_sites && !wrote_sites {
        append_site_lines(&mut new_lines);
    } else if !saw_sites {
        if !new_lines.last().is_some_and(|l| l.is_empty()) {
            new_lines.push(String::new());
        }
        new_lines.push("[Sites]".to_string());
        append_site_lines(&mut new_lines);
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{feff}');
    }
    out.push_str(&new_lines.join(eol));
    if had_trailing_newline {
        out.push_str(eol);
    }
    out
}

pub fn save_ini_sites(path: &Path, sites: &[SiteEntry]) -> bool {
    let Some(raw) = read_ini_for_update(path) else {
        return false;
    };
    let out = save_ini_sites_in_text(&raw, sites);
    atomic_write_string(path, &out).is_ok()
}

pub fn escape_prompt_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\r' => {}
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '|' => out.push_str("\\|"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn unescape_prompt_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some('|') => out.push('|'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_prompt_new_chat_tag(raw: &str) -> Option<PromptNewChatMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "new" | "newchat" | "1" | "true" => Some(PromptNewChatMode::NewChat),
        "current" | "keep" | "same" | "0" | "false" => Some(PromptNewChatMode::CurrentChat),
        "default" | "follow" => Some(PromptNewChatMode::FollowDefault),
        _ => None,
    }
}

fn find_last_unescaped_tag(s: &str) -> Option<(usize, u8)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut found: Option<(usize, u8)> = None;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'|' && i + 1 < bytes.len() && (bytes[i + 1] == b'@' || bytes[i + 1] == b'#')
        {
            found = Some((i, bytes[i + 1]));
            i += 2;
            continue;
        }
        i += 1;
    }
    found
}

fn split_prompt_meta(rest: &str) -> (&str, Option<String>, PromptNewChatMode) {
    let mut cur = rest;
    let mut target_site: Option<String> = None;
    let mut new_chat = PromptNewChatMode::FollowDefault;
    let mut saw_site = false;
    let mut saw_new_chat = false;

    for _ in 0..2 {
        let Some((pos, sigil)) = find_last_unescaped_tag(cur) else {
            break;
        };
        let payload = cur[pos + 2..].trim();
        match sigil {
            b'#' if !saw_new_chat => {
                if let Some(mode) = parse_prompt_new_chat_tag(payload) {
                    new_chat = mode;
                    saw_new_chat = true;
                    cur = &cur[..pos];
                } else {
                    break;
                }
            }
            b'@' if !saw_site => {
                if !payload.is_empty() {
                    target_site = Some(payload.to_string());
                }
                saw_site = true;
                cur = &cur[..pos];
            }
            _ => break,
        }
    }
    (cur, target_site, new_chat)
}

fn save_ini_screenshot_prompts_in_text(raw: &str, prompts: &[ScreenshotPrompt]) -> String {
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let has_bom = raw.starts_with('\u{feff}');
    let had_trailing_newline = clean.ends_with('\n');

    let old_lines: Vec<String> = clean.lines().map(|l| l.to_string()).collect();
    let mut new_lines: Vec<String> = Vec::with_capacity(old_lines.len() + prompts.len() + 2);
    let mut current_section = String::new();
    let mut saw_prompts = false;
    let mut wrote_prompts = false;

    let append_prompt_lines = |dst: &mut Vec<String>| {
        for (idx, item) in prompts.iter().enumerate() {
            let label = sanitize_pipe_field(&item.label);
            let escaped = escape_prompt_value(&item.prompt);
            let mut line = format!("{}={}|{}", idx + 1, label, escaped);
            if let Some(site) = item
                .target_site
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let clean_site = sanitize_pipe_field(site);
                line.push_str("|@");
                line.push_str(&clean_site);
            }
            match item.new_chat {
                PromptNewChatMode::FollowDefault => {}
                PromptNewChatMode::NewChat => line.push_str("|#new"),
                PromptNewChatMode::CurrentChat => line.push_str("|#current"),
            }
            dst.push(line);
        }
    };

    for line in old_lines {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if current_section == "screenshotprompts" && !wrote_prompts {
                append_prompt_lines(&mut new_lines);
                wrote_prompts = true;
            }
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            if current_section == "screenshotprompts" {
                saw_prompts = true;
            }
            new_lines.push(line);
            continue;
        }

        if current_section == "screenshotprompts" {
            if (trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#'))
                && !wrote_prompts
            {
                new_lines.push(line);
            }
            continue;
        }

        new_lines.push(line);
    }

    if saw_prompts && !wrote_prompts {
        append_prompt_lines(&mut new_lines);
    } else if !saw_prompts {
        if !new_lines.last().is_some_and(|l| l.is_empty()) {
            new_lines.push(String::new());
        }
        new_lines.push("[ScreenshotPrompts]".to_string());
        append_prompt_lines(&mut new_lines);
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{feff}');
    }
    out.push_str(&new_lines.join(eol));
    if had_trailing_newline {
        out.push_str(eol);
    }
    out
}

pub fn save_ini_screenshot_prompts(path: &Path, prompts: &[ScreenshotPrompt]) -> bool {
    let Some(raw) = read_ini_for_update(path) else {
        return false;
    };
    let out = save_ini_screenshot_prompts_in_text(&raw, prompts);
    atomic_write_string(path, &out).is_ok()
}

/// 将多组键值与站点/提示词变更在内存中一次合并并原子落盘，避免设置保存时多次截断写盘。
pub fn save_settings_batch(
    path: &Path,
    updates: &[(&str, &str, String)],
    sites: Option<&[SiteEntry]>,
    prompts: Option<&[ScreenshotPrompt]>,
) -> bool {
    let Some(mut text) = read_ini_for_update(path) else {
        return false;
    };
    for (section, key, val) in updates {
        text = update_ini_key_in_text(&text, section, key, val);
    }
    if let Some(prompts) = prompts {
        text = save_ini_screenshot_prompts_in_text(&text, prompts);
    }
    if let Some(sites) = sites {
        text = save_ini_sites_in_text(&text, sites);
    }
    atomic_write_string(path, &text).is_ok()
}

pub fn save_ini_site_zoom(
    path: &Path,
    zooms: &std::collections::HashMap<String, u16>,
) -> bool {
    let Some(raw) = read_ini_for_update(path) else {
        return false;
    };
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let has_bom = raw.starts_with('\u{feff}');
    let had_trailing_newline = clean.ends_with('\n');

    let old_lines: Vec<String> = clean.lines().map(|l| l.to_string()).collect();
    let mut new_lines: Vec<String> = Vec::with_capacity(old_lines.len() + zooms.len() + 2);
    let mut current_section = String::new();
    let mut saw_zoom = false;
    let mut wrote_zoom = false;

    let mut items: Vec<(&String, &u16)> = zooms
        .iter()
        .filter(|(url, pct)| !url.trim().is_empty() && (50..=200).contains(*pct) && **pct != 100)
        .collect();
    items.sort_by(|a, b| a.0.cmp(b.0));
    let append_zoom_lines = |dst: &mut Vec<String>| {
        for (idx, (url, pct)) in items.iter().enumerate() {
            let safe_url = strip_newlines(url);
            dst.push(format!("{}={}|{}", idx + 1, pct, safe_url));
        }
    };

    for line in old_lines {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if current_section == "sitezoom" && !wrote_zoom {
                append_zoom_lines(&mut new_lines);
                wrote_zoom = true;
            }
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            if current_section == "sitezoom" {
                saw_zoom = true;
            }
            new_lines.push(line);
            continue;
        }

        if current_section == "sitezoom" {
            if (trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#'))
                && !wrote_zoom
            {
                new_lines.push(line);
            }
            continue;
        }

        new_lines.push(line);
    }

    if saw_zoom && !wrote_zoom {
        append_zoom_lines(&mut new_lines);
    } else if !saw_zoom && !items.is_empty() {
        if !new_lines.last().is_some_and(|l| l.is_empty()) {
            new_lines.push(String::new());
        }
        new_lines.push("[SiteZoom]".to_string());
        append_zoom_lines(&mut new_lines);
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{feff}');
    }
    out.push_str(&new_lines.join(eol));
    if had_trailing_newline {
        out.push_str(eol);
    }
    atomic_write_string(path, &out).is_ok()
}

fn parse_bool(val: &str, default: bool) -> bool {
    match val.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}

pub fn parse_dimension(val: &str) -> Option<Dimension> {
    let s = val.trim();
    if s.is_empty() {
        return None;
    }
    if s.eq_ignore_ascii_case("full") {
        return Some(Dimension::Full);
    }
    if let Some(pct_str) = s.strip_suffix('%') {
        let pct = pct_str.trim().parse::<f32>().ok()?;
        if pct > 0.0 && pct <= 100.0 {
            return Some(Dimension::Percent(pct));
        }
        return None;
    }
    let px = s
        .strip_suffix("px")
        .unwrap_or(s)
        .trim()
        .parse::<i32>()
        .ok()?;
    if px > 0 {
        Some(Dimension::Pixels(px))
    } else {
        None
    }
}

pub fn resolve_dimension(dim: Dimension, total_px: i32, default_pct: f32) -> i32 {
    let px = match dim {
        Dimension::Full => total_px,
        Dimension::Percent(p) => ((total_px as f32) * (p / 100.0)).round() as i32,
        Dimension::Pixels(px) => px,
    };
    let fallback = ((total_px as f32) * (default_pct / 100.0)).round() as i32;
    if px <= 0 {
        fallback.clamp(240, total_px)
    } else {
        px.clamp(240, total_px)
    }
}

fn is_no_focus_flag(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "nofocus" | "false" | "0" | "focus=0"
    )
}

fn parse_site_entry(val: &str) -> Option<SiteEntry> {
    let s = val.trim();
    if s.is_empty() {
        return None;
    }
    if let Some((name, rest)) = s.split_once('|') {
        let (url, hotkey, auto_focus) = if let Some((u, after_url)) = rest.split_once('|') {
            if let Some((hk_str, flags_str)) = after_url.split_once('|') {
                let hk_trimmed = hk_str.trim();
                let hotkey = if hk_trimmed.is_empty() {
                    None
                } else {
                    parse_hotkey(hk_trimmed)
                };
                let auto_focus = !is_no_focus_flag(flags_str);
                (u.trim(), hotkey, auto_focus)
            } else {
                let third = after_url.trim();
                if is_no_focus_flag(third) {
                    (u.trim(), None, false)
                } else {
                    let hotkey = if third.is_empty() {
                        None
                    } else {
                        parse_hotkey(third)
                    };
                    (u.trim(), hotkey, true)
                }
            }
        } else {
            (rest.trim(), None, true)
        };
        if url.is_empty() {
            return None;
        }
        let name = name.trim();
        let display = if name.is_empty() {
            infer_site_name(url)
        } else {
            name.to_string()
        };
        Some(SiteEntry {
            name: display,
            url: url.to_string(),
            hotkey,
            auto_focus,
        })
    } else {
        Some(SiteEntry {
            name: infer_site_name(s),
            url: s.to_string(),
            hotkey: None,
            auto_focus: true,
        })
    }
}

pub fn infer_site_name(url: &str) -> String {
    let no_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host = no_scheme.split('/').next().unwrap_or(no_scheme);
    let clean_host = host.strip_prefix("www.").unwrap_or(host);
    clean_host
        .split('.')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Web")
        .to_string()
}

pub fn parse_hotkey(spec: &str) -> Option<HotkeySpec> {
    let raw = spec.trim();
    if raw.is_empty() {
        return None;
    }

    let mut modifiers = MOD_NOREPEAT;
    let mut mod_labels: Vec<&'static str> = Vec::new();
    let key_part: String;

    if raw.contains('+') && !raw.starts_with('+') {
        let parts: Vec<&str> = raw
            .split('+')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return None;
        }
        key_part = parts.last()?.to_string();
        for &m in &parts[..parts.len() - 1] {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => {
                    if modifiers & MOD_CONTROL == 0 {
                        modifiers |= MOD_CONTROL;
                        mod_labels.push("Ctrl");
                    }
                }
                "alt" => {
                    if modifiers & MOD_ALT == 0 {
                        modifiers |= MOD_ALT;
                        mod_labels.push("Alt");
                    }
                }
                "shift" => {
                    if modifiers & MOD_SHIFT == 0 {
                        modifiers |= MOD_SHIFT;
                        mod_labels.push("Shift");
                    }
                }
                "win" | "super" | "lwin" | "rwin" => {
                    if modifiers & MOD_WIN == 0 {
                        modifiers |= MOD_WIN;
                        mod_labels.push("Win");
                    }
                }
                _ => return None,
            }
        }
    } else {
        let mut rest = raw;
        while let Some(first) = rest.chars().next() {
            match first {
                '^' => {
                    if modifiers & MOD_CONTROL == 0 {
                        modifiers |= MOD_CONTROL;
                        mod_labels.push("Ctrl");
                    }
                    rest = &rest[1..];
                }
                '!' => {
                    if modifiers & MOD_ALT == 0 {
                        modifiers |= MOD_ALT;
                        mod_labels.push("Alt");
                    }
                    rest = &rest[1..];
                }
                '+' => {
                    if modifiers & MOD_SHIFT == 0 {
                        modifiers |= MOD_SHIFT;
                        mod_labels.push("Shift");
                    }
                    rest = &rest[1..];
                }
                '#' => {
                    if modifiers & MOD_WIN == 0 {
                        modifiers |= MOD_WIN;
                        mod_labels.push("Win");
                    }
                    rest = &rest[1..];
                }
                _ => break,
            }
        }
        key_part = rest.trim().to_string();
    }

    let (vk, key_label) = parse_vk(&key_part)?;
    let display = if mod_labels.is_empty() {
        key_label
    } else {
        format!("{}+{}", mod_labels.join("+"), key_label)
    };

    Some(HotkeySpec {
        modifiers,
        vk,
        display,
    })
}

fn parse_vk(key: &str) -> Option<(u32, String)> {
    let upper = key.trim().to_ascii_uppercase();
    match upper.as_str() {
        "SPACE" => Some((VK_SPACE as u32, "Space".to_string())),
        "TAB" => Some((VK_TAB as u32, "Tab".to_string())),
        "ENTER" | "RETURN" => Some((VK_RETURN as u32, "Enter".to_string())),
        "ESC" | "ESCAPE" => Some((VK_ESCAPE as u32, "Esc".to_string())),
        "`" | "BACKQUOTE" | "GRAVE" | "OEM3" => Some((VK_OEM_3 as u32, "`".to_string())),
        _ => {
            if let Some(num_str) = upper.strip_prefix('F') {
                if let Ok(n) = num_str.parse::<u32>() {
                    if (1..=12).contains(&n) {
                        return Some((VK_F1 as u32 + (n - 1), format!("F{n}")));
                    }
                }
            }
            let bytes = upper.as_bytes();
            if bytes.len() == 1 && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit()) {
                return Some((bytes[0] as u32, upper));
            }
            None
        }
    }
}

fn vk_label(vk: u32) -> Option<String> {
    // Exact inverse of parse_vk, so a captured hotkey can be parsed back from
    // its display string without drift.
    let label = match vk {
        v if v == VK_SPACE as u32 => "Space".to_string(),
        v if v == VK_TAB as u32 => "Tab".to_string(),
        v if v == VK_RETURN as u32 => "Enter".to_string(),
        v if v == VK_ESCAPE as u32 => "Esc".to_string(),
        v if v == VK_OEM_3 as u32 => "`".to_string(),
        v if (VK_F1 as u32..=VK_F1 as u32 + 11).contains(&v) => {
            format!("F{}", v - VK_F1 as u32 + 1)
        }
        v if (u32::from(b'A')..=u32::from(b'Z')).contains(&v) => char::from_u32(v)?.to_string(),
        v if (u32::from(b'0')..=u32::from(b'9')).contains(&v) => char::from_u32(v)?.to_string(),
        _ => return None,
    };
    Some(label)
}

pub fn hotkey_from_vk(modifiers: u32, vk: u32) -> Option<HotkeySpec> {
    let key_label = vk_label(vk)?;
    let mut flags = MOD_NOREPEAT;
    let mut labels: Vec<&'static str> = Vec::new();
    for (bit, label) in [
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
        (MOD_WIN, "Win"),
    ] {
        if modifiers & bit != 0 {
            flags |= bit;
            labels.push(label);
        }
    }
    let display = if labels.is_empty() {
        key_label
    } else {
        format!("{}+{key_label}", labels.join("+"))
    };
    Some(HotkeySpec {
        modifiers: flags,
        vk,
        display,
    })
}

/// Rejects combinations that either cannot be registered as a global hotkey or
/// would steal everyday typing / shell shortcuts.
pub fn is_valid_global_hotkey(modifiers: u32, vk: u32) -> bool {
    const MODIFIER_KEYS: [u32; 5] = [
        VK_CONTROL as u32,
        VK_MENU as u32,
        VK_SHIFT as u32,
        VK_LWIN as u32,
        VK_RWIN as u32,
    ];
    if MODIFIER_KEYS.contains(&vk) || vk_label(vk).is_none() {
        return false;
    }

    let ctrl = modifiers & MOD_CONTROL != 0;
    let alt = modifiers & MOD_ALT != 0;
    let shift = modifiers & MOD_SHIFT != 0;
    let win = modifiers & MOD_WIN != 0;
    let function_key = (VK_F1 as u32..=VK_F1 as u32 + 11).contains(&vk);

    // Bare letters/digits/Space would fire while typing.
    if !ctrl && !alt && !win && !function_key {
        return false;
    }
    // System-reserved combinations.
    if alt && !ctrl && !shift && !win && vk == VK_F4 as u32 {
        return false;
    }
    if ctrl && alt && vk == VK_DELETE as u32 {
        return false;
    }
    if win && !ctrl && !alt && !shift && vk == u32::from(b'L') {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_ini_cleanly() {
        let cfg = parse_ini(DEFAULT_CONFIG_INI);
        assert_eq!(cfg.sites.len(), 3);
        assert_eq!(cfg.sites[0].name, "Muse");
        assert_eq!(cfg.sites[1].name, "ChatGPT");
        assert_eq!(cfg.sites[2].name, "Gemini");
        assert_eq!(cfg.height, Dimension::Percent(72.0));
        assert_eq!(cfg.width, Dimension::Percent(60.0));
        assert_eq!(cfg.pos_x, HorizontalPos::Center);
        assert_eq!(cfg.titlebar_crop_dip, 36);
        assert_eq!(cfg.tab_bar_height_dip, 40);
        assert_eq!(cfg.theme, Theme::Light);
        assert_eq!(cfg.hot_zone_px, 2);
        assert_eq!(cfg.hot_zone_start_pct, 20.0);
        assert_eq!(cfg.hot_zone_end_pct, 80.0);
        assert_eq!(cfg.show_delay_ms, 200);
        assert_eq!(cfg.hide_delay_ms, 120);
        assert_eq!(cfg.anim_duration_ms, 160);
        assert_eq!(cfg.anim_style, AnimStyle::Pop);
        assert!(cfg.pause_on_fullscreen);
        assert!(!cfg.keep_open_when_focused);
        assert!(cfg.preload_default_site);
        assert!(cfg.auto_focus_on_show);
    }

    #[test]
    fn parses_ahk_and_standard_hotkeys() {
        let hk1 = parse_hotkey("^!Space").expect("AHK hotkey");
        let hk2 = parse_hotkey("Ctrl+Alt+Space").expect("Standard hotkey");
        assert_eq!(hk1.modifiers, hk2.modifiers);
        assert_eq!(hk1.vk, hk2.vk);
        assert_eq!(hk1.display, "Ctrl+Alt+Space");

        let hk3 = parse_hotkey("Win+Shift+F2").expect("F2 hotkey");
        assert_eq!(hk3.vk, VK_F1 as u32 + 1);
        assert_eq!(hk3.display, "Win+Shift+F2");
    }

    #[test]
    fn hotkey_from_vk_roundtrips_through_parse_hotkey() {
        let cases = [
            (MOD_CONTROL | MOD_ALT, VK_SPACE as u32),
            (MOD_CONTROL | MOD_SHIFT, VK_F1 as u32),
            (MOD_ALT, VK_OEM_3 as u32),
            (MOD_WIN, u32::from(b'Q')),
            (0, VK_F1 as u32 + 8),
        ];
        for (modifiers, vk) in cases {
            let hk = hotkey_from_vk(modifiers, vk).expect("captured hotkey");
            assert_eq!(hk.modifiers, modifiers | MOD_NOREPEAT);
            let parsed = parse_hotkey(&hk.display).expect("display should parse back");
            assert_eq!(parsed.vk, hk.vk);
            assert_eq!(parsed.modifiers, hk.modifiers);
        }
        assert_eq!(
            hotkey_from_vk(MOD_CONTROL | MOD_ALT, VK_SPACE as u32)
                .expect("Ctrl+Alt+Space")
                .display,
            "Ctrl+Alt+Space"
        );
    }

    #[test]
    fn rejects_unusable_or_reserved_global_hotkeys() {
        assert!(!is_valid_global_hotkey(0, u32::from(b'A')));
        assert!(!is_valid_global_hotkey(0, VK_SPACE as u32));
        assert!(!is_valid_global_hotkey(MOD_CONTROL, VK_CONTROL as u32));
        assert!(!is_valid_global_hotkey(0, VK_LWIN as u32));
        assert!(!is_valid_global_hotkey(MOD_ALT, VK_F4 as u32));
        assert!(!is_valid_global_hotkey(
            MOD_CONTROL | MOD_ALT,
            VK_DELETE as u32
        ));
        assert!(!is_valid_global_hotkey(MOD_WIN, u32::from(b'L')));

        assert!(is_valid_global_hotkey(
            MOD_CONTROL | MOD_ALT,
            VK_SPACE as u32
        ));
        assert!(is_valid_global_hotkey(
            MOD_CONTROL | MOD_SHIFT,
            VK_F1 as u32
        ));
        assert!(is_valid_global_hotkey(0, VK_F1 as u32 + 8));
        assert!(is_valid_global_hotkey(MOD_WIN, u32::from(b'Q')));
        assert!(is_valid_global_hotkey(MOD_ALT, VK_OEM_3 as u32));
    }

    #[test]
    fn falls_back_to_panel_url_when_sites_empty() {
        let ini =
            "\u{feff}[Panel]\nUrl=https://claude.ai\nHeight=700\nWidth=80%\n[Sites]\n; empty\n";
        let cfg = parse_ini(ini);
        assert_eq!(cfg.height, Dimension::Pixels(700));
        assert_eq!(cfg.width, Dimension::Percent(80.0));
        assert_eq!(cfg.sites.len(), 1);
        assert_eq!(cfg.sites[0].url, "https://claude.ai");
        assert_eq!(cfg.sites[0].name, "claude");
    }

    #[test]
    fn clamps_out_of_range_values() {
        let ini = "[Trigger]\nHotZonePx=0\nHotZoneStartPct=80%\nHotZoneEndPct=50%\nShowDelayMs=99999\nHideDelayMs=50000\nAnimDurationMs=9999\n";
        let cfg = parse_ini(ini);
        assert_eq!(cfg.hot_zone_px, 1);
        assert_eq!(cfg.hot_zone_start_pct, 80.0);
        assert_eq!(cfg.hot_zone_end_pct, 81.0);
        assert_eq!(cfg.show_delay_ms, 5000);
        assert_eq!(cfg.hide_delay_ms, 5000);
        assert_eq!(cfg.anim_duration_ms, 1000);
    }

    #[test]
    fn updates_ini_key_in_place_preserving_comments() {
        let dir = std::env::temp_dir().join("tophover_cfg_test.ini");
        let sample = "; header comment\r\n[Panel]\r\nWidth=Full\r\n; keep me\r\nHeight=55%\r\n\r\n[Sites]\r\n1=Muse|https://muse.ai\r\n";
        fs::write(&dir, sample).unwrap();

        assert!(update_ini_key(&dir, "Panel", "Width", "70%"));
        assert!(update_ini_key(&dir, "Panel", "PosX", "68%"));

        let updated = fs::read_to_string(&dir).unwrap();
        let _ = fs::remove_file(&dir);
        assert!(updated.contains("; header comment"));
        assert!(updated.contains("; keep me"));
        assert!(updated.contains("Width=70%"));
        assert!(updated.contains("PosX=68%"));
        assert!(updated.contains("1=Muse|https://muse.ai"));

        let legacy = parse_ini("[Panel]\nAlign=Center\n");
        assert_eq!(legacy.pos_x, HorizontalPos::Center);
        let explicit = parse_ini("[Panel]\nAlign=Center\nPosX=68%\n");
        assert_eq!(explicit.pos_x, HorizontalPos::Percent(68.0));
    }

    #[test]
    fn migrates_legacy_default_hide_timing() {
        let path =
            std::env::temp_dir().join(format!("tophover_cfg_migration_{}.ini", std::process::id()));
        let sample = "[Trigger]\nHideDelayMs=300\nAnimDurationMs=220\n\n[Behavior]\nEdgePath=\n";
        fs::write(&path, sample).unwrap();

        let cfg = load_or_create_config(&path);
        let saved = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);

        assert_eq!(cfg.hide_delay_ms, 120);
        assert_eq!(cfg.anim_duration_ms, 160);
        assert!(saved.contains("HideDelayMs=120"));
        assert!(saved.contains("AnimDurationMs=160"));
    }

    #[test]
    fn preserves_custom_hide_timing() {
        let path = std::env::temp_dir().join(format!(
            "tophover_cfg_custom_timing_{}.ini",
            std::process::id()
        ));
        let sample = "[Trigger]\nHideDelayMs=450\nAnimDurationMs=220\n";
        fs::write(&path, sample).unwrap();

        let cfg = load_or_create_config(&path);
        let saved = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);

        assert_eq!(cfg.hide_delay_ms, 450);
        assert_eq!(cfg.anim_duration_ms, 220);
        assert!(saved.contains("HideDelayMs=450"));
        assert!(saved.contains("AnimDurationMs=220"));
    }

    #[test]
    fn parses_anim_styles() {
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=Pop\n").anim_style,
            AnimStyle::Pop
        );
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=c2\n").anim_style,
            AnimStyle::Pop
        );
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=Slide\n").anim_style,
            AnimStyle::Slide
        );
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=C1\n").anim_style,
            AnimStyle::Slide
        );
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=Reveal\n").anim_style,
            AnimStyle::Reveal
        );
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=c3\n").anim_style,
            AnimStyle::Reveal
        );
        assert_eq!(
            parse_ini("[Trigger]\nAnimStyle=unknown\n").anim_style,
            AnimStyle::Pop
        );
    }

    #[test]
    fn normalizes_site_urls() {
        assert_eq!(normalize_site_url("  "), None);
        assert_eq!(normalize_site_url("https://a b.com"), None);
        assert_eq!(
            normalize_site_url("chatgpt.com"),
            Some("https://chatgpt.com".to_string())
        );
        assert_eq!(
            normalize_site_url("  http://localhost:3000/chat  "),
            Some("http://localhost:3000/chat".to_string())
        );
        assert_eq!(
            normalize_site_url("https://muse.ai"),
            Some("https://muse.ai".to_string())
        );
    }

    #[test]
    fn saves_ini_sites_preserving_comments_and_other_sections() {
        let dir = std::env::temp_dir().join("tophover_sites_test.ini");
        let sample = "; top comment\r\n[Panel]\r\nWidth=24%\r\n\r\n[Sites]\r\n; keep comment\r\n1=Muse|https://muse.ai\r\n2=ChatGPT|https://chatgpt.com\r\n\r\n[Trigger]\r\nShowDelayMs=200\r\n";
        fs::write(&dir, sample).unwrap();

        let reordered = vec![
            SiteEntry {
                name: "ChatGPT".to_string(),
                url: "https://chatgpt.com".to_string(),
                hotkey: None,
                auto_focus: true,
            },
            SiteEntry {
                name: "Claude".to_string(),
                url: "https://claude.ai".to_string(),
                hotkey: None,
                auto_focus: true,
            },
            SiteEntry {
                name: "Muse".to_string(),
                url: "https://muse.ai".to_string(),
                hotkey: None,
                auto_focus: true,
            },
        ];
        assert!(save_ini_sites(&dir, &reordered));

        let saved = fs::read_to_string(&dir).unwrap();
        let _ = fs::remove_file(&dir);
        assert!(saved.contains("; top comment"));
        assert!(saved.contains("; keep comment"));
        assert!(saved.contains("Width=24%"));
        assert!(saved.contains("ShowDelayMs=200"));

        let reparsed = parse_ini(&saved);
        assert_eq!(reparsed.sites, reordered);
    }

    #[test]
    fn normalizes_and_formats_hot_zone_values() {
        assert_eq!(normalize_hot_zone(74.8, 100.2, 80), (75.0, 100.0, 50));
        assert_eq!(normalize_hot_zone(-5.0, 1.0, 0), (0.0, 2.0, 1));
        assert_eq!(normalize_hot_zone(99.5, 100.0, 10), (98.0, 100.0, 10));
        assert_eq!(normalize_hot_zone(50.3, 50.4, 6), (50.5, 52.5, 6));

        assert_eq!(format_pct_value(75.0), "75");
        assert_eq!(format_pct_value(75.5), "75.5");
        assert_eq!(format_pct_value(99.96), "100");

        let dir = std::env::temp_dir().join("tophover_hotzone_test.ini");
        let sample = "; top\r\n[Trigger]\r\n; keep\r\nHotZonePx=2\r\nHotZoneStartPct=75\r\nHotZoneEndPct=100\r\nShowDelayMs=200\r\n";
        fs::write(&dir, sample).unwrap();
        assert!(update_ini_key(&dir, "Trigger", "HotZoneStartPct", "62.5"));
        assert!(update_ini_key(&dir, "Trigger", "HotZoneEndPct", "90"));
        assert!(update_ini_key(&dir, "Trigger", "HotZonePx", "8"));
        let saved = fs::read_to_string(&dir).unwrap();
        let _ = fs::remove_file(&dir);
        assert!(saved.contains("; keep"));
        assert!(saved.contains("HotZoneStartPct=62.5"));
        assert!(saved.contains("HotZoneEndPct=90"));
        assert!(saved.contains("HotZonePx=8"));
        let cfg = parse_ini(&saved);
        assert_eq!(cfg.hot_zone_start_pct, 62.5);
        assert_eq!(cfg.hot_zone_end_pct, 90.0);
        assert_eq!(cfg.hot_zone_px, 8);
    }

    #[test]
    fn parses_appearance_theme() {
        let light = parse_ini("[Appearance]\nTheme=light\n");
        assert_eq!(light.theme_pref, ThemePref::Light);
        assert_eq!(light.theme, Theme::Light);

        let dark = parse_ini("[appearance]\ntheme = DARK\n");
        assert_eq!(dark.theme_pref, ThemePref::Dark);
        assert_eq!(dark.theme, Theme::Dark);

        let sys = parse_ini("[Appearance]\nTheme=system\n");
        assert_eq!(sys.theme_pref, ThemePref::System);
        assert_eq!(sys.theme, detect_windows_theme());

        let auto_alias = parse_ini("[Appearance]\nTheme=auto\n");
        assert_eq!(auto_alias.theme_pref, ThemePref::System);

        assert_eq!(
            parse_ini("[Appearance]\nTheme=unknown\n").theme,
            Theme::Light
        );
        assert_eq!(format_theme(Theme::Light), "light");
        assert_eq!(format_theme(Theme::Dark), "dark");
        assert_eq!(format_theme_pref(ThemePref::Light), "light");
        assert_eq!(format_theme_pref(ThemePref::Dark), "dark");
        assert_eq!(format_theme_pref(ThemePref::System), "system");
    }

    #[test]
    fn screenshot_prompts_target_site_roundtrip_and_compat() {
        // 旧格式（含未转义竖线）向下兼容
        let legacy = "[ScreenshotPrompts]\n1=整理|把 A | B 整理成表格\n2=讲解|详细讲解\n";
        let cfg = parse_ini(legacy);
        assert_eq!(cfg.screenshot_prompts.len(), 2);
        assert_eq!(cfg.screenshot_prompts[0].label, "整理");
        assert_eq!(cfg.screenshot_prompts[0].prompt, "把 A | B 整理成表格");
        assert_eq!(cfg.screenshot_prompts[0].target_site, None);

        // 带目标站点绑定、新会话模式与转义字符往返读写
        let dir = std::env::temp_dir().join("tophover_prompts_target_test.ini");
        fs::write(&dir, "[ScreenshotPrompts]\n").unwrap();
        let prompts = vec![
            ScreenshotPrompt {
                label: "整理".to_string(),
                prompt: "第一行\n含 | 和 |@符号 与 |#new".to_string(),
                target_site: Some("DeepSeek".to_string()),
                new_chat: PromptNewChatMode::NewChat,
            },
            ScreenshotPrompt {
                label: "追问".to_string(),
                prompt: "继续解释".to_string(),
                target_site: None,
                new_chat: PromptNewChatMode::CurrentChat,
            },
            ScreenshotPrompt {
                label: "翻译".to_string(),
                prompt: "翻译成中文".to_string(),
                target_site: None,
                new_chat: PromptNewChatMode::FollowDefault,
            },
        ];
        assert!(save_ini_screenshot_prompts(&dir, &prompts));
        let saved = fs::read_to_string(&dir).unwrap();
        let _ = fs::remove_file(&dir);
        assert!(saved.contains("|@DeepSeek|#new"));
        assert!(saved.contains("|#current"));
        let reparsed = parse_ini(&saved);
        assert_eq!(reparsed.screenshot_prompts, prompts);
    }

    #[test]
    fn parses_prompt_auto_send_and_new_chat_behavior() {
        let def = Config::default();
        assert!(!def.prompt_auto_send);
        assert!(!def.prompt_new_chat);
        let enabled = parse_ini("[Behavior]\nPromptAutoSend=1\nPromptNewChat=1\n");
        assert!(enabled.prompt_auto_send);
        assert!(enabled.prompt_new_chat);
        let disabled = parse_ini("[Behavior]\nPromptAutoSend=0\nPromptNewChat=0\n");
        assert!(!disabled.prompt_auto_send);
        assert!(!disabled.prompt_new_chat);
        assert!(!PromptNewChatMode::FollowDefault.resolve(false));
        assert!(PromptNewChatMode::FollowDefault.resolve(true));
        assert!(PromptNewChatMode::NewChat.resolve(false));
        assert!(!PromptNewChatMode::CurrentChat.resolve(true));
    }

    #[test]
    fn validates_config_ini_and_sanitizes_batch_writes() {
        assert!(validate_config_ini("").is_err());
        assert!(validate_config_ini("[Window]\nWidth=50%\n").is_err());
        assert!(validate_config_ini("[Panel]\nWidth=60%\n").is_err());
        assert!(validate_config_ini("[Panel]\nUrl=https://example.com\n").is_ok());
        assert!(validate_config_ini("[Sites]\n1=Demo|https://example.com\n").is_ok());
        assert!(normalize_site_url("file:///C:/Windows/win.ini").is_none());
        assert!(normalize_site_url("javascript:alert(1)").is_none());
        assert_eq!(
            normalize_site_url("example.com/chat").as_deref(),
            Some("https://example.com/chat")
        );
        assert_eq!(
            normalize_site_url("localhost:3000/chat").as_deref(),
            Some("https://localhost:3000/chat")
        );

        let nan_cfg = parse_ini("[Trigger]\nHotZoneStartPct=NaN\nHotZoneEndPct=inf\n[Panel]\nPosX=NaN%\n");
        assert!(nan_cfg.hot_zone_start_pct.is_finite());
        assert!(nan_cfg.hot_zone_end_pct.is_finite());

        let path = std::env::temp_dir().join(format!("toppeek-batch-test-{}.ini", std::process::id()));
        let _ = fs::remove_file(&path);
        let sites = vec![SiteEntry {
            name: "Work | AI\nInject".to_string(),
            url: "https://example.com".to_string(),
            hotkey: None,
            auto_focus: false,
        }];
        let prompts = vec![ScreenshotPrompt {
            label: "中 | 英\n标签".to_string(),
            prompt: "请翻译\n内容".to_string(),
            target_site: Some("Work | AI".to_string()),
            new_chat: PromptNewChatMode::NewChat,
        }];
        assert!(save_settings_batch(
            &path,
            &[("Panel", "Width", "60%\n[Injected]\nX=1".to_string())],
            Some(&sites),
            Some(&prompts),
        ));
        let saved = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert!(!saved.lines().any(|l| l.trim().eq_ignore_ascii_case("[Injected]")));
        let parsed = parse_ini(&saved);
        assert_eq!(parsed.sites.len(), 1);
        assert_eq!(parsed.sites[0].url, "https://example.com");
        assert!(!parsed.sites[0].auto_focus);
        assert_eq!(parsed.screenshot_prompts.len(), 1);
        assert_eq!(parsed.screenshot_prompts[0].prompt, "请翻译\n内容");
    }
}

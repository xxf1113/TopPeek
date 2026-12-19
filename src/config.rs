use std::fs;
use std::path::{Path, PathBuf};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub vk: u32,
    pub display: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    Tabs,
    App,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub fallback_url: String,
    pub height: Dimension,
    pub width: Dimension,
    pub pos_x: HorizontalPos,
    pub titlebar_crop_dip: i32,
    pub tab_bar_height_dip: i32,
    pub theme: Theme,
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
    pub keep_open_when_focused: bool,
    pub preload_default_site: bool,
    pub preload_all_sites: bool,
    pub auto_focus_on_show: bool,
    pub edge_path: String,
    pub edge_profile: String,
    pub window_mode: WindowMode,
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
; 面板宽度：Full（全屏宽）或百分比（如 55%）或像素值；也可通过顶部控制条按钮或边缘拖拽实时调节
Width=55%
; 面板水平位置（当宽度小于 Full 时生效）：Center（水平居中，默认）/ Right（右上角）/ Left / 百分比（如 70%）
PosX=Center
; Edge App 顶部标题栏裁剪高度（逻辑像素 DIP，自动按显示器 DPI 缩放；设为 0 则保留标题栏）
TitleBarCropDip=36
; 顶部极简站点切换条高度（逻辑像素 DIP；设为 0 隐藏切换条）
TabBarHeightDip=40

[Appearance]
; 界面主题：light（Win11 浅色原生卡片风，默认）/ dark（深色风）
Theme=light

[Sites]
; 站点列表，格式：序号=显示名称|网址（切换时保持各自页面状态，复用 Edge 登录态）
; 注意：Muse 请按你实际使用的网址修改（例如 https://muse.chat 或其他地址）
1=Muse|https://muse.ai
2=ChatGPT|https://chatgpt.com
3=Gemini|https://gemini.google.com

[Trigger]
; 顶部热区高度（物理像素）
HotZonePx=2
; 顶部热区水平起始与结束百分比（默认 75~100 表示顶部最右侧 1/4 区域）
HotZoneStartPct=75
HotZoneEndPct=100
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
; 面板获得焦点时是否阻止自动收起：0=移开鼠标即自动收起（推荐，配合固定按钮使用），1=保持展开直到点击外部
KeepOpenWhenFocused=0
; 启动时自动预加载第一个站点：1=是，0=首次滑出时再打开
PreloadDefaultSite=1
; 启动时后台静默预加载全部站点（切换免等待；复用运行中的 Edge 时会短暂弹窗且增加内存）：1=是，0=仅按 PreloadDefaultSite
PreloadAllSites=0
; 面板滑出或切换站点时自动聚焦到网页输入框：1=是，0=否
AutoFocusOnShow=1
; Edge 可执行文件路径（留空则自动探测系统安装的 Edge）
EdgePath=
; Edge 配置文件目录名（留空使用 Edge 默认配置，如 Default 或 Profile 1）
EdgeProfile=
; 窗口托管模式：tabs（推荐，单窗口多标签，切换网址零弹窗且保留页面状态）/ app（每站点独立 Edge 应用窗口）
WindowMode=tabs
"#;

impl Default for Config {
    fn default() -> Self {
        Self {
            fallback_url: "https://chatgpt.com".to_string(),
            height: Dimension::Percent(72.0),
            width: Dimension::Percent(55.0),
            pos_x: HorizontalPos::Center,
            titlebar_crop_dip: 36,
            tab_bar_height_dip: 40,
            theme: Theme::Light,
            sites: vec![
                SiteEntry {
                    name: "Muse".to_string(),
                    url: "https://muse.ai".to_string(),
                },
                SiteEntry {
                    name: "ChatGPT".to_string(),
                    url: "https://chatgpt.com".to_string(),
                },
                SiteEntry {
                    name: "Gemini".to_string(),
                    url: "https://gemini.google.com".to_string(),
                },
            ],
            hot_zone_px: 2,
            hot_zone_start_pct: 75.0,
            hot_zone_end_pct: 100.0,
            show_delay_ms: 200,
            hide_delay_ms: DEFAULT_HIDE_DELAY_MS,
            anim_duration_ms: DEFAULT_ANIM_DURATION_MS,
            anim_style: AnimStyle::Pop,
            bottom_tolerance_px: 8,
            pause_on_fullscreen: true,
            toggle_hotkey: parse_hotkey("Ctrl+Alt+Space"),
            keep_open_when_focused: false,
            preload_default_site: true,
            preload_all_sites: false,
            auto_focus_on_show: true,
            edge_path: String::new(),
            edge_profile: String::new(),
            window_mode: WindowMode::Tabs,
        }
    }
}

pub fn config_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("config.ini");
        }
    }
    PathBuf::from("config.ini")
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
        Err(_) => {
            let _ = fs::write(path, DEFAULT_CONFIG_INI);
            parse_ini(DEFAULT_CONFIG_INI)
        }
    }
}

pub fn parse_ini(content: &str) -> Config {
    let mut cfg = Config::default();
    let mut section = String::new();
    let mut raw_sites: Vec<(Option<i32>, usize, SiteEntry)> = Vec::new();
    let mut saw_sites_section = false;
    let mut saw_pos_x = false;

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
                        cfg.tab_bar_height_dip = n.clamp(0, 64);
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
            "trigger" => match key.to_ascii_lowercase().as_str() {
                "hotzonepx" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.hot_zone_px = n.clamp(1, 50);
                    }
                }
                "hotzonestartpct" => {
                    if let Ok(n) = val.trim_end_matches('%').trim().parse::<f32>() {
                        cfg.hot_zone_start_pct = n.clamp(0.0, 99.0);
                    }
                }
                "hotzoneendpct" => {
                    if let Ok(n) = val.trim_end_matches('%').trim().parse::<f32>() {
                        cfg.hot_zone_end_pct = n.clamp(1.0, 100.0);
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
                "keepopenwhenfocused" => {
                    cfg.keep_open_when_focused = parse_bool(val, cfg.keep_open_when_focused);
                }
                "preloaddefaultsite" => {
                    cfg.preload_default_site = parse_bool(val, cfg.preload_default_site);
                }
                "preloadallsites" => {
                    cfg.preload_all_sites = parse_bool(val, cfg.preload_all_sites);
                }
                "autofocusonshow" => {
                    cfg.auto_focus_on_show = parse_bool(val, cfg.auto_focus_on_show);
                }
                "edgepath" => cfg.edge_path = val.to_string(),
                "edgeprofile" => cfg.edge_profile = val.to_string(),
                "windowmode" => cfg.window_mode = parse_window_mode(val),
                _ => {}
            },
            "appearance" if key.eq_ignore_ascii_case("theme") => {
                if val.trim().eq_ignore_ascii_case("light") {
                    cfg.theme = Theme::Light;
                } else if val.trim().eq_ignore_ascii_case("dark") {
                    cfg.theme = Theme::Dark;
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
            }];
        } else {
            raw_sites.sort_by_key(|(num, line_idx, _)| (num.unwrap_or(i32::MAX), *line_idx));
            cfg.sites = raw_sites.into_iter().map(|(_, _, entry)| entry).collect();
        }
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

pub fn parse_window_mode(s: &str) -> WindowMode {
    match s.trim().to_ascii_lowercase().as_str() {
        "app" | "multi" | "popup" | "separate" => WindowMode::App,
        _ => WindowMode::Tabs,
    }
}

pub fn format_theme(theme: Theme) -> &'static str {
    match theme {
        Theme::Light => "light",
        Theme::Dark => "dark",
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

pub fn update_ini_key(
    path: &Path,
    target_section: &str,
    target_key: &str,
    new_value: &str,
) -> bool {
    let raw = fs::read_to_string(path).unwrap_or_else(|_| DEFAULT_CONFIG_INI.to_string());
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let has_bom = raw.starts_with('\u{feff}');
    let had_trailing_newline = clean.ends_with('\n');

    let mut lines: Vec<String> = clean.lines().map(|l| l.to_string()).collect();
    let mut current_section = String::new();
    let mut section_header_idx: Option<usize> = None;
    let mut section_last_item_idx: Option<usize> = None;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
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
                    *line = format!("{}={}", k.trim(), new_value);
                    replaced = true;
                    break;
                }
            }
        }
    }

    if !replaced {
        let new_line = format!("{target_key}={new_value}");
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
    fs::write(path, out).is_ok()
}

pub fn normalize_site_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return None;
    }
    if let Some((scheme, rest)) = s.split_once("://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        if scheme.is_empty() || host.is_empty() {
            return None;
        }
        Some(s.to_string())
    } else {
        Some(format!("https://{s}"))
    }
}

pub fn sanitize_site_name(name: &str) -> String {
    name.chars()
        .filter(|&c| c != '\r' && c != '\n')
        .map(|c| if c == '|' { '/' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn save_ini_sites(path: &Path, sites: &[SiteEntry]) -> bool {
    let raw = fs::read_to_string(path).unwrap_or_else(|_| DEFAULT_CONFIG_INI.to_string());
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let has_bom = raw.starts_with('\u{feff}');
    let had_trailing_newline = clean.ends_with('\n');

    let old_lines: Vec<String> = clean.lines().map(|l| l.to_string()).collect();
    let mut new_lines: Vec<String> = Vec::with_capacity(old_lines.len() + sites.len() + 2);
    let mut current_section = String::new();
    let mut saw_sites = false;
    let mut wrote_sites = false;

    let append_site_lines = |dst: &mut Vec<String>| {
        for (idx, site) in sites.iter().enumerate() {
            let safe_name = sanitize_site_name(&site.name);
            let safe_name = if safe_name.is_empty() {
                infer_site_name(&site.url)
            } else {
                safe_name
            };
            dst.push(format!("{}={}|{}", idx + 1, safe_name, site.url));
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
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                // Keep leading comments under [Sites] before site items are written.
                if !wrote_sites {
                    new_lines.push(line);
                }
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
    fs::write(path, out).is_ok()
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

fn parse_site_entry(val: &str) -> Option<SiteEntry> {
    let s = val.trim();
    if s.is_empty() {
        return None;
    }
    if let Some((name, url)) = s.split_once('|') {
        let url = url.trim();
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
        })
    } else {
        Some(SiteEntry {
            name: infer_site_name(s),
            url: s.to_string(),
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
        assert_eq!(cfg.width, Dimension::Percent(55.0));
        assert_eq!(cfg.pos_x, HorizontalPos::Center);
        assert_eq!(cfg.titlebar_crop_dip, 36);
        assert_eq!(cfg.tab_bar_height_dip, 40);
        assert_eq!(cfg.theme, Theme::Light);
        assert_eq!(cfg.hot_zone_px, 2);
        assert_eq!(cfg.hot_zone_start_pct, 75.0);
        assert_eq!(cfg.hot_zone_end_pct, 100.0);
        assert_eq!(cfg.show_delay_ms, 200);
        assert_eq!(cfg.hide_delay_ms, 120);
        assert_eq!(cfg.anim_duration_ms, 160);
        assert_eq!(cfg.anim_style, AnimStyle::Pop);
        assert!(cfg.pause_on_fullscreen);
        assert!(!cfg.keep_open_when_focused);
        assert!(cfg.preload_default_site);
        assert!(!cfg.preload_all_sites);
        assert!(cfg.auto_focus_on_show);
        assert_eq!(cfg.window_mode, WindowMode::Tabs);
    }

    #[test]
    fn parses_window_mode_with_tabs_default() {
        assert_eq!(parse_ini("[Behavior]\n").window_mode, WindowMode::Tabs);
        assert_eq!(
            parse_ini("[Behavior]\nWindowMode=tabs\n").window_mode,
            WindowMode::Tabs
        );
        assert_eq!(
            parse_ini("[Behavior]\nWindowMode=app\n").window_mode,
            WindowMode::App
        );
        assert_eq!(
            parse_ini("[Behavior]\nWindowMode=MULTI\n").window_mode,
            WindowMode::App
        );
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
    fn parses_preload_all_sites_switch_with_default_off() {
        let cfg = parse_ini("[Behavior]\n");
        assert!(!cfg.preload_all_sites);
        assert!(cfg.preload_default_site);

        let cfg = parse_ini("[Behavior]\nPreloadAllSites=0\n");
        assert!(!cfg.preload_all_sites);
        assert!(cfg.preload_default_site);

        let cfg = parse_ini("[Behavior]\nPreloadAllSites=1\nPreloadDefaultSite=0\n");
        assert!(cfg.preload_all_sites);
        assert!(!cfg.preload_default_site);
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
        assert_eq!(normalize_site_url("https://"), None);
        assert_eq!(normalize_site_url("http:///path"), None);
        assert_eq!(normalize_site_url("://example.com"), None);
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
            },
            SiteEntry {
                name: "Claude".to_string(),
                url: "https://claude.ai".to_string(),
            },
            SiteEntry {
                name: "Muse".to_string(),
                url: "https://muse.ai".to_string(),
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
    fn sanitizes_delimiters_and_newlines_in_saved_site_names() {
        assert_eq!(sanitize_site_name("Foo|Bar\r\nBaz"), "Foo/BarBaz");
        let dir =
            std::env::temp_dir().join(format!("tophover_sanitize_{}.ini", std::process::id()));
        let sample = "[Sites]\r\n1=Old|https://old.example\r\n";
        fs::write(&dir, sample).unwrap();
        let sites = vec![SiteEntry {
            name: "AI|Chat\r\n2=Evil".to_string(),
            url: "https://chat.example".to_string(),
        }];
        assert!(save_ini_sites(&dir, &sites));
        let saved = fs::read_to_string(&dir).unwrap();
        let _ = fs::remove_file(&dir);
        let reparsed = parse_ini(&saved);
        assert_eq!(reparsed.sites.len(), 1);
        assert_eq!(reparsed.sites[0].name, "AI/Chat2=Evil");
        assert_eq!(reparsed.sites[0].url, "https://chat.example");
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
        assert_eq!(parse_ini("[Appearance]\nTheme=light\n").theme, Theme::Light);
        assert_eq!(parse_ini("[appearance]\ntheme = DARK\n").theme, Theme::Dark);
        assert_eq!(
            parse_ini("[Appearance]\nTheme=unknown\n").theme,
            Theme::Light
        );
        assert_eq!(format_theme(Theme::Light), "light");
        assert_eq!(format_theme(Theme::Dark), "dark");
    }
}

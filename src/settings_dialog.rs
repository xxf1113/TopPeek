use crate::config::{
    default_screenshot_prompts, format_dimension, format_horizontal_pos, format_pct_value,
    hotkey_from_vk, is_valid_global_hotkey, normalize_hot_zone, parse_hotkey, AnimStyle, Config,
    Dimension, ExternalLinkMode, HorizontalPos, HostType, HotkeySpec, PromptNewChatMode,
    ScreenshotPrompt, SiteEntry, Theme, ThemePref,
};
use crate::dav_sync;
use crate::focus::force_foreground_window;
use crate::hotzone_editor;
use crate::monitor::{MonitorInfo, PanelGeometry};
use crate::tabbar::to_wide;
use crate::userscript::install_user_script;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipDeletePen, GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawLines, GdipDrawPath,
    GdipFillEllipse, GdipFillPath, GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap,
    GdipSetSmoothingMode, GpBrush, GpGraphics, GpPath, GpPen, GpSolidFill, LineCapRound,
    LineJoinRound, PointF, SmoothingModeHighQuality, UnitPixel,
};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetMonitorInfoW, GetStockObject, GetTextExtentPoint32W, InvalidateRect, MonitorFromRect,
    RedrawWindow, ReleaseDC, RoundRect, SelectObject, SetBkColor, SetBkMode, SetTextColor,
    UpdateWindow, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CALCRECT, DT_CENTER,
    DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    FF_SWISS, FW_BOLD, FW_NORMAL, HBITMAP, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_SETMARGINS, EM_SETPASSWORDCHAR, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_FOCUS,
    ODS_SELECTED, ODT_LISTBOX, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus,
    TrackMouseEvent, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F4, VK_HOME, VK_LWIN, VK_MENU, VK_RETURN,
    VK_RWIN, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetCursorPos, GetDlgCtrlID, GetMessageW, GetParent, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, IsWindowVisible,
    KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW, SendMessageW, SetCursor,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW,
    ShowWindow, SystemParametersInfoW, TranslateMessage, BM_CLICK, BN_CLICKED, BS_OWNERDRAW,
    CBN_SELCHANGE, CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN,
    CB_RESETCONTENT, CB_SETCURSEL, CREATESTRUCTW, CS_DROPSHADOW, DLGC_WANTALLKEYS, EC_LEFTMARGIN, EC_RIGHTMARGIN, EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL,
    ES_AUTOVSCROLL, ES_MULTILINE, ES_NUMBER, ES_WANTRETURN, GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA,
    GWLP_WNDPROC, IDCANCEL, IDC_ARROW, IDC_HAND, IDC_SIZENS, IDOK, LB_ADDSTRING, LB_DELETESTRING,
    LB_GETCOUNT, LB_GETCURSEL, LB_GETITEMHEIGHT, LB_GETITEMRECT, LB_GETTOPINDEX, LB_INSERTSTRING,
    LB_RESETCONTENT, LB_SETCURSEL, LB_SETITEMHEIGHT, LB_SETTOPINDEX, LBN_DBLCLK, LBN_SELCHANGE,
    LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWFIXED, LWA_ALPHA, MSG,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CANCELMODE,
    WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLORDLG,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MEASUREITEM, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_NCDESTROY, WM_PAINT,
    WM_RBUTTONDOWN, WM_SETCURSOR, WM_SETFOCUS, WM_SETREDRAW, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_DLGMODALFRAME, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

/// 设置窗口返回的完整配置草稿（保存时由 main.rs 写回 config.ini 并热生效）。
#[allow(clippy::large_enum_variant)]
pub enum SettingsDialogOutcome {
    Saved(SettingsDialogResult),
    Imported,
}

pub struct SettingsDialogResult {
    pub theme_pref: ThemePref,
    pub theme: Theme,
    pub width: Dimension,
    pub height_pct: i32,
    pub pos_x: HorizontalPos,
    pub tab_bar_height_dip: i32,
    pub hot_zone_start_pct: f32,
    pub hot_zone_end_pct: f32,
    pub hot_zone_px: i32,
    pub show_delay_ms: u32,
    pub hide_delay_ms: u32,
    pub anim_style: AnimStyle,
    pub anim_duration_ms: u32,
    pub toggle_hotkey: Option<HotkeySpec>,
    pub screenshot_hotkey: Option<HotkeySpec>,
    pub screenshot_target_site: String,
    pub screenshot_prompts: Vec<ScreenshotPrompt>,
    pub prompt_auto_send: bool,
    pub prompt_new_chat: bool,
    pub sites: Vec<SiteEntry>,
    pub pause_on_fullscreen: bool,
    pub keep_open_when_focused: bool,
    pub auto_focus_on_show: bool,
    pub preload_default_site: bool,
    pub autostart: bool,
    pub max_preload_sites: usize,
    pub host_type: HostType,
    pub portable: bool,
    pub user_data_dir: String,
    pub download_dir: String,
    pub external_link_mode: ExternalLinkMode,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const PAGE_APPEARANCE: usize = 0;
const PAGE_SITES: usize = 1;
const PAGE_HOTKEYS: usize = 2;
const PAGE_ADVANCED: usize = 3;
const DAV_PAGE: usize = 4;

const NAV_TITLES: [&str; 5] = [
    "外观与触发",
    "站点管理",
    "快捷键与行为",
    "高级",
    "脚本同步",
];
const DAV_MINUTES: [u32; 5] = [0, 15, 30, 60, 120];
const TIMER_DAV_STATUS: usize = 1;
const TIMER_UI_ANIM: usize = 2;
const TIMER_SUBDLG_FADE: usize = 99;
const NAV_ANIM_MS: f32 = 180.0;
const SEG_ANIM_MS: f32 = 150.0;
const TOGGLE_ANIM_MS: f32 = 150.0;
const BTN_HOVER_MS: f32 = 90.0;
const PAGE_FADE_MS: f32 = 105.0;
const DLG_OPEN_MS: f32 = 180.0;
const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
const DROPDOWN_CLASS: &str = "TopPeekDropdown";
const HOTZONE_ANIM_MS: f32 = 200.0;
const SITE_FLASH_MS: f32 = 360.0;
const HOTKEY_PULSE_MS: f32 = 1200.0;
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
const PAGE_FADE_CLASS: &str = "TopPeekPageFadeOverlay";

const ID_RESTORE_DEFAULT: i32 = 301;
const ID_CLEAR_HOTKEY: i32 = 302;
const ID_OPEN_CONFIG_FILE: i32 = 303;
const ID_EDIT_HOTZONE: i32 = 304;
const ID_INSTALL_SCRIPT: i32 = 305;
const ID_OPEN_SCRIPTS: i32 = 306;
const ID_DAV_TEST: i32 = 307;
const ID_DAV_SYNC: i32 = 308;
const ID_DAV_REVIEW: i32 = 309;
const ID_DAV_MANAGE: i32 = 310;
const ID_BROWSE_DOWNLOAD_DIR: i32 = 311;
const ID_CHECK_UPDATE: i32 = 312;
const ID_RESTORE_SHOT_HOTKEY: i32 = 313;
const ID_CLEAR_SHOT_HOTKEY: i32 = 314;
const ID_MANAGE_SHOT_PROMPTS: i32 = 315;
const ID_MANAGE_SITE_HOTKEYS: i32 = 316;
const ID_PM_ADD: i32 = 320;
const ID_PM_DELETE: i32 = 321;
const ID_PM_UP: i32 = 322;
const ID_PM_DOWN: i32 = 323;
const ID_PM_RESTORE: i32 = 324;
const ID_PM_LIST: i32 = 325;
const ID_PM_NAME: i32 = 326;
const ID_PM_TARGET: i32 = 327;
const ID_PM_TEXT: i32 = 328;
const ID_PM_NEW_CHAT: i32 = 329;
const PM_WINDOW_CLASS: &str = "TopPeekPromptManager";
const ID_SH_CLEAR: i32 = 330;
const ID_SH_LIST: i32 = 331;
const SH_WINDOW_CLASS: &str = "TopPeekSiteHotkeysDialog";
const SH_BOX_CLASS: &str = "TopPeekSiteHotkeyBox";
const ID_SITE_LIST: i32 = 340;
const ID_SITE_ADD: i32 = 341;
const ID_EXPORT_CONFIG: i32 = 347;
const ID_IMPORT_CONFIG: i32 = 348;
const ID_DAV_BACKUP_CONFIG: i32 = 349;
const ID_DAV_RESTORE_CONFIG: i32 = 350;
const ID_DAV_TOGGLE_PW: i32 = 351;

const BOX_CLASS: &str = "TopHoverPanelHotkeyBox";
const NAV_CLASS: &str = "TopHoverPanelNavItem";
const SEG_CLASS: &str = "TopPeekSegmentedControl";
const HOTZONE_PREVIEW_CLASS: &str = "TopPeekHotzonePreview";
const WM_APP_SETTINGS_PAGE: u32 = WM_APP + 60;
const EM_SETCUEBANNER: u32 = 0x1501;

/// 自绘按钮的角色：Primary 实心高对比，Secondary 描边卡片按钮，Ghost 无边框文字按钮。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnIcon {
    Sync,
    Sliders,
    Install,
    Folder,
    Export,
    Import,
    Eye,
    EyeOff,
}

struct SectionCard {
    page: usize,
    title: String,
    rect: RECT,
    dividers: Vec<i32>,
}

struct CalloutBox {
    page: usize,
    rect: RECT,
    text: String,
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(uperiod: u32) -> u32;
    fn timeEndPeriod(uperiod: u32) -> u32;
}

struct StaticLabel {
    page: usize,
    rect: RECT,
    text: String,
    muted: bool,
    small: bool,
    vcenter: bool,
}

/// 检查 Windows 系统是否开启客户区动画（尊重“减少动画”无障碍偏好）。
fn system_animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut _,
            0,
        )
    };
    ok == 0 || enabled != 0
}

#[derive(Default)]
struct WindowFadeIn {
    start: Option<std::time::Instant>,
    target_x: i32,
    target_y: i32,
    offset_y: i32,
    high_res_timer: bool,
}

impl WindowFadeIn {
    fn release_high_res(&mut self) {
        if self.high_res_timer {
            self.high_res_timer = false;
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}

impl Drop for WindowFadeIn {
    fn drop(&mut self) {
        self.release_high_res();
    }
}

/// 准备窗口开场淡入：要求窗口在 `CreateWindowExW` 创建时已带 `WS_EX_LAYERED`（避免运行期切样式触发布局重算），
/// 并已禁用 `DWMWA_TRANSITIONS_FORCEDISABLED`；本函数负责设初始透明度 1、记录目标位置与临时开启 1ms 系统时钟。
unsafe fn prepare_window_fade_in(
    hwnd: HWND,
    target_x: i32,
    target_y: i32,
    dpi: u32,
    animations_enabled: bool,
) -> WindowFadeIn {
    if !animations_enabled || hwnd.is_null() {
        return WindowFadeIn {
            start: None,
            target_x,
            target_y,
            offset_y: 0,
            high_res_timer: false,
        };
    }
    let offset_y = scale(14, dpi);
    SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
    timeBeginPeriod(1);
    WindowFadeIn {
        start: Some(std::time::Instant::now()),
        target_x,
        target_y,
        offset_y,
        high_res_timer: true,
    }
}

/// 推进窗口开场淡入 + 上浮（180ms `ease_out_quart`）；返回 `true` 表示仍在播放动画。
unsafe fn step_window_fade_in(hwnd: HWND, fade: &mut WindowFadeIn) -> bool {
    let Some(start) = fade.start else {
        fade.release_high_res();
        return false;
    };
    let elapsed = start.elapsed().as_secs_f32() * 1000.0;
    let t = (elapsed / DLG_OPEN_MS).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - t).powi(4);
    let cur_y = fade.target_y + ((fade.offset_y as f32) * (1.0 - eased)).round() as i32;
    if t >= 1.0 {
        fade.start = None;
        fade.release_high_res();
        SetWindowPos(
            hwnd,
            null_mut(),
            fade.target_x,
            fade.target_y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex & (WS_EX_LAYERED as isize)) != 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        false
    } else {
        let alpha = (1.0 + 254.0 * eased).round().clamp(1.0, 255.0) as u8;
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        SetWindowPos(
            hwnd,
            null_mut(),
            fade.target_x,
            cur_y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        true
    }
}

struct OwnerButton {
    hwnd: HWND,
    kind: ButtonKind,
    icon: Option<BtnIcon>,
    hover_t: f32,
}

struct ToggleEntry {
    hwnd: HWND,
    checked: bool,
    subtitle: Option<String>,
    label_left: bool,
    hover: bool,
    anim_from: f32,
    anim_cur: f32,
    anim_start: Option<std::time::Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SegIcon {
    Sun,
    Moon,
    Monitor,
}

struct SegItem {
    label: String,
    icon: Option<SegIcon>,
}

struct SegControl {
    hwnd: HWND,
    items: Vec<SegItem>,
    selected: usize,
    hover: Option<usize>,
    anim_from: f32,
    anim_cur: f32,
    anim_start: Option<std::time::Instant>,
}

const fn colorref_to_argb(c: u32) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HotkeyTarget {
    Toggle,
    Screenshot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SiteCardAction {
    Edit,
    Top,
    Delete,
}

type SetWindowThemeFn = unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32;

/// 从 uxtheme.dll 动态取 SetWindowTheme；加载失败时静默跳过（深色适配是尽力而为）。
unsafe fn load_set_window_theme() -> Option<SetWindowThemeFn> {
    let lib = LoadLibraryW(to_wide("uxtheme.dll").as_ptr());
    if lib.is_null() {
        return None;
    }
    let proc = GetProcAddress(lib, c"SetWindowTheme".as_ptr() as *const u8)?;
    Some(std::mem::transmute::<
        unsafe extern "system" fn() -> isize,
        SetWindowThemeFn,
    >(proc))
}

fn color_channel(color: u32, shift: u32) -> u32 {
    (color >> shift) & 0xFF
}

/// 按 t 比例把 a 向 b 混合（COLORREF 的 BBGGRR 三通道）。
fn blend_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mut out = 0u32;
    for shift in [0u32, 8, 16] {
        let ca = color_channel(a, shift) as f32;
        let cb = color_channel(b, shift) as f32;
        let value = (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32;
        out |= value << shift;
    }
    out
}

#[derive(Clone, Copy)]
struct PageLayout {
    content_x: i32,
    content_w: i32,
    label_h: i32,
    ctrl_h: i32,
    btn_h: i32,
    y0: i32,
    unit_gap: i32,
}

struct SettingsState {
    dlg: HWND,
    bg_col: u32,
    card_col: u32,
    text_col: u32,
    muted_col: u32,
    error_col: u32,
    border_col: u32,
    accent_col: u32,
    hover_col: u32,
    sel_col: u32,
    dpi: u32,
    is_dark: bool,
    sidebar_w: i32,
    footer_h: i32,
    bg_brush: HBRUSH,
    card_brush: HBRUSH,
    input_brush: HBRUSH,
    font: HFONT,
    bold_font: HFONT,
    small_font: HFONT,
    title_font: HFONT,
    title_label: HWND,
    section_cards: Vec<SectionCard>,
    callout_boxes: Vec<CalloutBox>,
    static_labels: Vec<StaticLabel>,
    edits: Vec<(HWND, RECT, usize)>,
    buttons: Vec<OwnerButton>,
    button_hover: Option<HWND>,
    button_procs: Vec<(HWND, isize)>,
    toggles: Vec<ToggleEntry>,
    toggle_procs: Vec<(HWND, isize)>,
    segs: Vec<SegControl>,
    animations_enabled: bool,
    ui_anim_running: bool,
    ui_anim_last_tick: Option<std::time::Instant>,
    dlg_fade: WindowFadeIn,
    page_fade_hwnd: HWND,
    page_fade_bmp: HBITMAP,
    page_fade_w: i32,
    page_fade_h: i32,
    page_fade_start: Option<std::time::Instant>,
    set_window_theme: Option<SetWindowThemeFn>,
    mon: MonitorInfo,
    geom: PanelGeometry,
    cfg_path: PathBuf,
    // 布局（客户区坐标，创建时算好）
    client_w: i32,
    client_h: i32,
    card: RECT,
    bar_top: i32,
    // 页签
    page: usize,
    page_built: [bool; NAV_TITLES.len()],
    layout: PageLayout,
    initial_autostart: bool,
    nav_panel: HWND,
    nav_hover_idx: Option<usize>,
    nav_tracking_leave: bool,
    nav_anim_from_y: f32,
    nav_anim_to_y: f32,
    nav_anim_cur_y: f32,
    nav_anim_start: Option<std::time::Instant>,
    nav_anim_stretch: f32,
    controls: Vec<(HWND, usize)>,
    muted: Vec<HWND>,
    // 分页 1：外观与布局
    theme_seg: HWND,
    width_combo: HWND,
    width_items: Vec<Dimension>,
    height_edit: HWND,
    pos_seg: HWND,
    pos_combo: HWND,
    pos_items: Vec<HorizontalPos>,
    tabbar_edit: HWND,
    // 分页：站点管理
    site_list: HWND,
    site_list_old_proc: isize,
    site_drag_from: Option<usize>,
    site_drag_start_y: i32,
    site_drag_target: Option<usize>,
    site_drag_active: bool,
    site_hover_row: Option<usize>,
    site_hover_btn: Option<SiteCardAction>,
    site_tracking_leave: bool,
    site_flash_row: Option<usize>,
    site_flash_start: Option<std::time::Instant>,
    site_flash_t: f32,
    // 分页：触发与动画
    hotzone_summary: HWND,
    hotzone_preview_hover: bool,
    hotzone_anim_from: (f32, f32),
    hotzone_anim_cur: (f32, f32),
    hotzone_anim_start: Option<std::time::Instant>,
    show_delay_edit: HWND,
    hide_delay_edit: HWND,
    anim_style_combo: HWND,
    anim_duration_edit: HWND,
    // 分页 3：快捷键与行为
    hotkey_box: HWND,
    screenshot_hotkey_box: HWND,
    screenshot_target_combo: HWND,
    manage_prompts_btn: HWND,
    manage_site_hotkeys_btn: HWND,
    prompt_auto_send_cb: HWND,
    prompt_new_chat_cb: HWND,
    pause_cb: HWND,
    keep_open_cb: HWND,
    auto_focus_cb: HWND,
    preload_cb: HWND,
    autostart_cb: HWND,
    external_link_combo: HWND,
    // 分页 4：高级
    max_preload_edit: HWND,
    host_combo: HWND,
    portable_cb: HWND,
    user_data_dir_edit: HWND,
    download_dir_edit: HWND,
    // 分页 5：脚本同步
    dav_url: HWND,
    dav_username: HWND,
    dav_password: HWND,
    dav_pw_eye_btn: HWND,
    dav_pw_visible: bool,
    dav_minutes: HWND,
    dav_status: HWND,
    dav_dirty: bool,
    // 底部栏
    err_label: HWND,
    // 草稿
    cfg_snapshot: Option<Config>,
    hotkey_draft: Option<HotkeySpec>,
    screenshot_hotkey_draft: Option<HotkeySpec>,
    screenshot_target_draft: String,
    screenshot_prompts_draft: Vec<ScreenshotPrompt>,
    sites_draft: Vec<SiteEntry>,
    hot_zone: (f32, f32, i32),
    orig_height_pct: i32,
    recording_target: Option<HotkeyTarget>,
    recording_pulse_start: Option<std::time::Instant>,
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
    imported_config: bool,
    done: bool,
    result: Option<SettingsDialogResult>,
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

unsafe fn set_error(state: &SettingsState, text: &str) {
    SetWindowTextW(state.err_label, to_wide(text).as_ptr());
    InvalidateRect(state.err_label, null_mut(), 1);
}

unsafe fn ensure_ui_anim_timer(state: &mut SettingsState) {
    if !state.ui_anim_running && !state.dlg.is_null() {
        state.ui_anim_running = true;
        state.ui_anim_last_tick = Some(std::time::Instant::now());
        SetTimer(state.dlg, TIMER_UI_ANIM, 8, None);
    }
}

unsafe fn trigger_site_flash(state: &mut SettingsState, row: usize) {
    if !state.animations_enabled {
        state.site_flash_row = None;
        state.site_flash_start = None;
        state.site_flash_t = 0.0;
        return;
    }
    state.site_flash_row = Some(row);
    state.site_flash_start = Some(std::time::Instant::now());
    state.site_flash_t = 1.0;
    ensure_ui_anim_timer(state);
    if !state.site_list.is_null() {
        invalidate_site_row(state.site_list, Some(row));
    }
}

unsafe fn ensure_page_fade_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(PAGE_FADE_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(page_fade_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn page_fade_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const SettingsState;
            if !state_ptr.is_null() {
                let st = &*state_ptr;
                if !st.page_fade_bmp.is_null() && st.page_fade_w > 0 && st.page_fade_h > 0 {
                    let mem_dc = CreateCompatibleDC(hdc);
                    if !mem_dc.is_null() {
                        let old = SelectObject(mem_dc, st.page_fade_bmp);
                        BitBlt(hdc, 0, 0, st.page_fade_w, st.page_fade_h, mem_dc, 0, 0, SRCCOPY);
                        SelectObject(mem_dc, old);
                        DeleteDC(mem_dc);
                    }
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn stop_page_crossfade(state: &mut SettingsState) {
    state.page_fade_start = None;
    if !state.page_fade_hwnd.is_null() {
        ShowWindow(state.page_fade_hwnd, SW_HIDE);
    }
    if !state.page_fade_bmp.is_null() {
        DeleteObject(state.page_fade_bmp);
        state.page_fade_bmp = null_mut();
    }
    state.page_fade_w = 0;
    state.page_fade_h = 0;
}

unsafe fn start_page_crossfade(state_ptr: *mut SettingsState) {
    let state = &mut *state_ptr;
    if !state.animations_enabled || state.dlg.is_null() {
        return;
    }
    stop_page_crossfade(state);
    let pane_l = state.sidebar_w + 1;
    let pane_t = 0;
    let pane_w = (state.client_w - pane_l).max(0);
    let pane_h = state.card.bottom.max(0);
    if pane_w <= 4 || pane_h <= 4 {
        return;
    }
    let dlg_dc = GetDC(state.dlg);
    if dlg_dc.is_null() {
        return;
    }
    let mem_dc = CreateCompatibleDC(dlg_dc);
    let bmp = CreateCompatibleBitmap(dlg_dc, pane_w, pane_h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        ReleaseDC(state.dlg, dlg_dc);
        return;
    }
    let old = SelectObject(mem_dc, bmp);
    let ok = BitBlt(mem_dc, 0, 0, pane_w, pane_h, dlg_dc, pane_l, pane_t, SRCCOPY);
    SelectObject(mem_dc, old);
    DeleteDC(mem_dc);
    ReleaseDC(state.dlg, dlg_dc);
    if ok == 0 {
        DeleteObject(bmp);
        return;
    }

    ensure_page_fade_class();
    if state.page_fade_hwnd.is_null() {
        let hinst = GetModuleHandleW(null_mut());
        let overlay = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            to_wide(PAGE_FADE_CLASS).as_ptr(),
            null_mut(),
            WS_POPUP,
            0,
            0,
            pane_w,
            pane_h,
            state.dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if overlay.is_null() {
            DeleteObject(bmp);
            return;
        }
        SetWindowLongPtrW(overlay, GWLP_USERDATA, state_ptr as isize);
        state.page_fade_hwnd = overlay;
    }

    state.page_fade_bmp = bmp;
    state.page_fade_w = pane_w;
    state.page_fade_h = pane_h;
    state.page_fade_start = Some(std::time::Instant::now());

    let mut pt = POINT {
        x: pane_l,
        y: pane_t,
    };
    ClientToScreen(state.dlg, &mut pt);
    SetLayeredWindowAttributes(state.page_fade_hwnd, 0, 228, LWA_ALPHA);
    SetWindowPos(
        state.page_fade_hwnd,
        null_mut(),
        pt.x,
        pt.y,
        pane_w,
        pane_h,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    ShowWindow(state.page_fade_hwnd, SW_SHOWNOACTIVATE);
    InvalidateRect(state.page_fade_hwnd, null_mut(), 0);
    UpdateWindow(state.page_fade_hwnd);
    ensure_ui_anim_timer(state);
}

unsafe fn begin_recording(state: &mut SettingsState, target: HotkeyTarget) {
    state.recording_target = Some(target);
    state.recording_pulse_start = if state.animations_enabled {
        Some(std::time::Instant::now())
    } else {
        None
    };
    set_error(state, "");
    if state.animations_enabled {
        ensure_ui_anim_timer(state);
    }
    let hwnd = match target {
        HotkeyTarget::Toggle => state.hotkey_box,
        HotkeyTarget::Screenshot => state.screenshot_hotkey_box,
    };
    if !hwnd.is_null() {
        InvalidateRect(hwnd, null_mut(), 0);
    }
}

unsafe fn end_recording(state: &mut SettingsState) {
    state.recording_pulse_start = None;
    if let Some(target) = state.recording_target.take() {
        let hwnd = match target {
            HotkeyTarget::Toggle => state.hotkey_box,
            HotkeyTarget::Screenshot => state.screenshot_hotkey_box,
        };
        if !hwnd.is_null() {
            InvalidateRect(hwnd, null_mut(), 0);
        }
    }
}

unsafe fn get_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn read_int(hwnd: HWND, min: i32, max: i32, fallback: i32) -> i32 {
    match get_text(hwnd).trim().parse::<i32>() {
        Ok(v) => v.clamp(min, max),
        Err(_) => fallback.clamp(min, max),
    }
}

unsafe fn combo_index(hwnd: HWND) -> usize {
    let sel = SendMessageW(hwnd, CB_GETCURSEL, 0, 0);
    if sel < 0 {
        0
    } else {
        sel as usize
    }
}

unsafe fn combo_select(hwnd: HWND, idx: usize) {
    SendMessageW(hwnd, CB_SETCURSEL, idx, 0);
}

fn checkbox_checked(state: &SettingsState, hwnd: HWND) -> bool {
    state
        .toggles
        .iter()
        .find(|t| t.hwnd == hwnd)
        .is_some_and(|t| t.checked)
}

fn seg_selected(state: &SettingsState, hwnd: HWND) -> usize {
    state
        .segs
        .iter()
        .find(|s| s.hwnd == hwnd)
        .map(|s| s.selected)
        .unwrap_or(0)
}

unsafe fn set_edit_placeholder(hwnd: HWND, text: &str) {
    if !hwnd.is_null() {
        let wide = to_wide(text);
        SendMessageW(hwnd, EM_SETCUEBANNER, 1, wide.as_ptr() as LPARAM);
    }
}

unsafe fn measure_font_line_height(hwnd: HWND, font: HFONT, fallback: i32) -> i32 {
    let hdc = GetDC(hwnd);
    if hdc.is_null() {
        return fallback;
    }
    let old_font = SelectObject(hdc, font);
    let sample = to_wide("Ag中");
    let mut sz: SIZE = std::mem::zeroed();
    let ok = GetTextExtentPoint32W(hdc, sample.as_ptr(), (sample.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old_font);
    ReleaseDC(hwnd, hdc);
    if ok != 0 && sz.cy > 0 {
        sz.cy
    } else {
        fallback
    }
}

unsafe fn apply_font(ctrl: HWND, font: HFONT) {
    windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
        ctrl,
        windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
        font as usize,
        0,
    );
}

unsafe fn mk_static(parent: HWND, text: &str, x: i32, y: i32, w: i32, h: i32) -> HWND {
    let hinst = GetModuleHandleW(null_mut());
    CreateWindowExW(
        0,
        to_wide("STATIC").as_ptr(),
        to_wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE,
        x,
        y,
        w,
        h,
        parent,
        null_mut(),
        hinst,
        null_mut(),
    )
}

unsafe fn mk_edit(
    parent: HWND,
    text: &str,
    pos: (i32, i32, i32, i32),
    numeric: bool,
    dpi: u32,
) -> HWND {
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    let mut style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | (ES_AUTOHSCROLL as u32);
    if numeric {
        style |= ES_NUMBER as u32;
    }
    // EDIT 本体去掉老式边框并四边内缩 2px，外围由父窗口 WM_PAINT 画 1px 圆角边框。
    let hwnd = CreateWindowExW(
        0,
        to_wide("EDIT").as_ptr(),
        to_wide(text).as_ptr(),
        style,
        x + 2,
        y + 2,
        (w - 4).max(1),
        (h - 4).max(1),
        parent,
        null_mut(),
        hinst,
        null_mut(),
    );
    let margin = scale(8, dpi);
    SendMessageW(
        hwnd,
        EM_SETMARGINS,
        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
        ((margin << 16) | (margin & 0xFFFF)) as isize,
    );
    hwnd
}

fn add_static_label(
    state: &mut SettingsState,
    page: usize,
    text: &str,
    pos: (i32, i32, i32, i32),
    muted: bool,
    small: bool,
    vcenter: bool,
) {
    let (x, y, w, h) = pos;
    state.static_labels.push(StaticLabel {
        page,
        rect: RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        text: text.to_string(),
        muted,
        small,
        vcenter,
    });
}

struct DropdownData {
    owner: HWND,
    items: Vec<String>,
    selected: usize,
    hovered: bool,
    tracking: bool,
    open: bool,
    closed_at: Option<std::time::Instant>,
    dpi: u32,
    is_dark: bool,
    font: HFONT,
    small_font: HFONT,
    card_brush: HBRUSH,
    input_col: u32,
    text_col: u32,
    muted_col: u32,
    border_col: u32,
    accent_col: u32,
    hover_col: u32,
    sel_col: u32,
    state_ptr: *mut SettingsState,
    use_live_sites: bool,
    static_sites: Option<Vec<SiteEntry>>,
    sites_offset: usize,
    animations_enabled: bool,
}

unsafe fn ensure_dropdown_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(DROPDOWN_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(dropdown_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
    });
}

unsafe fn mk_dropdown(
    state: &mut SettingsState,
    pos: (i32, i32, i32, i32),
    items: &[&str],
    use_live_sites: bool,
) -> HWND {
    ensure_dropdown_class();
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    let data = Box::into_raw(Box::new(DropdownData {
        owner: state.dlg,
        items: items.iter().map(|s| (*s).to_string()).collect(),
        selected: 0,
        hovered: false,
        tracking: false,
        open: false,
        closed_at: None,
        dpi: state.dpi,
        is_dark: state.is_dark,
        font: state.font,
        small_font: state.small_font,
        card_brush: state.card_brush,
        input_col: state.card_col,
        text_col: state.text_col,
        muted_col: state.muted_col,
        border_col: state.border_col,
        accent_col: state.accent_col,
        hover_col: state.hover_col,
        sel_col: state.sel_col,
        state_ptr: state as *mut SettingsState,
        use_live_sites,
        static_sites: None,
        sites_offset: 0,
        animations_enabled: state.animations_enabled,
    }));
    let hwnd = CreateWindowExW(
        0,
        to_wide(DROPDOWN_CLASS).as_ptr(),
        null_mut(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        x,
        y,
        w,
        h,
        state.dlg,
        null_mut(),
        hinst,
        data as *const _,
    );
    if hwnd.is_null() {
        drop(Box::from_raw(data));
    }
    hwnd
}

#[allow(clippy::too_many_arguments)]
unsafe fn mk_subdlg_dropdown(
    owner: HWND,
    pos: (i32, i32, i32, i32),
    id: i32,
    items: &[&str],
    dpi: u32,
    font: HFONT,
    small_font: HFONT,
    card_brush: HBRUSH,
    pal: SubDlgPalette,
    sites: Option<Vec<SiteEntry>>,
    sites_offset: usize,
    animations_enabled: bool,
) -> HWND {
    ensure_dropdown_class();
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    let p = crate::ui_theme::ui_palette(if pal.is_dark { Theme::Dark } else { Theme::Light });
    let data = Box::into_raw(Box::new(DropdownData {
        owner,
        items: items.iter().map(|s| (*s).to_string()).collect(),
        selected: 0,
        hovered: false,
        tracking: false,
        open: false,
        closed_at: None,
        dpi,
        is_dark: pal.is_dark,
        font,
        small_font,
        card_brush,
        input_col: pal.input_bg,
        text_col: pal.text,
        muted_col: pal.muted,
        border_col: pal.border,
        accent_col: pal.accent,
        hover_col: pal.hover,
        sel_col: p.selected,
        state_ptr: null_mut(),
        use_live_sites: false,
        static_sites: sites,
        sites_offset,
        animations_enabled,
    }));
    let hwnd = CreateWindowExW(
        0,
        to_wide(DROPDOWN_CLASS).as_ptr(),
        null_mut(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        x,
        y,
        w,
        h,
        owner,
        id as isize as HWND,
        hinst,
        data as *const _,
    );
    if hwnd.is_null() {
        drop(Box::from_raw(data));
    }
    hwnd
}

unsafe fn dropdown_notify_change(hwnd: HWND, owner: HWND) {
    let ctrl_id = GetDlgCtrlID(hwnd) as usize;
    let wp = ((CBN_SELCHANGE as usize) << 16) | (ctrl_id & 0xFFFF);
    SendMessageW(owner, WM_COMMAND, wp, hwnd as LPARAM);
}

unsafe fn dropdown_open_popup(hwnd: HWND, ptr: *mut DropdownData) {
    let (sites, theme, owner, offset, animations) = {
        let data = &mut *ptr;
        if data.open || data.items.is_empty() {
            return;
        }
        let sites = if data.use_live_sites && !data.state_ptr.is_null() {
            Some((*data.state_ptr).sites_draft.clone())
        } else {
            data.static_sites.clone()
        };
        let theme = ComboPopupTheme {
            is_dark: data.is_dark,
            dpi: data.dpi,
            font: data.font,
            small_font: data.small_font,
            card_brush: data.card_brush,
            text_col: data.text_col,
            muted_col: data.muted_col,
            border_col: data.border_col,
            accent_col: data.accent_col,
            hover_col: data.hover_col,
            sel_col: data.sel_col,
        };
        let owner = data.owner;
        let offset = data.sites_offset;
        let animations = data.animations_enabled;
        data.open = true;
        (sites, theme, owner, offset, animations)
    };
    // 必须在弹出嵌套模态窗口前释放对 DropdownData 的可变借用，避免重入别名 UB 及销毁后的 UAF。
    InvalidateRect(hwnd, null_mut(), 0);
    UpdateWindow(hwnd);

    let (chosen, clicked_anchor) =
        show_combo_popup_standalone(owner, hwnd, sites, offset, theme, animations);

    if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) == 0 {
        return;
    }
    let live_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownData;
    if live_ptr.is_null() {
        return;
    }
    let notify = {
        let data = &mut *live_ptr;
        data.open = false;
        data.closed_at = if clicked_anchor {
            Some(std::time::Instant::now())
        } else {
            None
        };
        if let Some(new_idx) = chosen {
            if new_idx < data.items.len() && data.selected != new_idx {
                data.selected = new_idx;
                true
            } else {
                false
            }
        } else {
            false
        }
    };
    if notify {
        dropdown_notify_change(hwnd, owner);
    }
    if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) != 0 {
        InvalidateRect(hwnd, null_mut(), 0);
        UpdateWindow(hwnd);
    }
}

unsafe fn paint_dropdown(hdc: HDC, hwnd: HWND, data: &DropdownData) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, data.card_brush);

    let opened = data.open;
    let focused = GetFocus() == hwnd || opened;
    let hovered = data.hovered;
    let dpi = data.dpi;
    let fill_col = if hovered || opened {
        blend_color(data.input_col, data.hover_col, 0.5)
    } else {
        data.input_col
    };
    let border_col = if focused {
        data.accent_col
    } else if hovered {
        blend_color(data.border_col, data.text_col, 0.22)
    } else {
        data.border_col
    };

    let sel = data.selected;
    let site_opt: Option<&SiteEntry> = if sel >= data.sites_offset {
        let sidx = sel - data.sites_offset;
        if data.use_live_sites && !data.state_ptr.is_null() {
            let st = &*data.state_ptr;
            st.sites_draft.get(sidx)
        } else {
            data.static_sites.as_ref().and_then(|v| v.get(sidx))
        }
    } else {
        None
    };

    let mut dropdown_initial: Option<(RECT, char)> = None;
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            add_round_rect_path(
                path,
                0.5,
                0.5,
                (w - 1).max(1) as f32,
                (h - 1).max(1) as f32,
                scale(6, dpi) as f32,
            );
            let mut fill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(fill_col), &mut fill) == 0 && !fill.is_null() {
                GdipFillPath(g, fill as *mut GpBrush, path);
                GdipDeleteBrush(fill as *mut GpBrush);
            }
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(colorref_to_argb(border_col), 1.0, UnitPixel, &mut pen) == 0
                && !pen.is_null()
            {
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
        if let Some(site) = site_opt {
            let icon_sz = scale(16, dpi);
            let ix = scale(9, dpi);
            let iy = (h - icon_sz) / 2;
            let irc = RECT {
                left: ix,
                top: iy,
                right: ix + icon_sz,
                bottom: iy + icon_sz,
            };
            if let Some(ch) = crate::tab_switcher::draw_site_icon_badge_gp(g, site, &irc) {
                dropdown_initial = Some((irc, ch));
            }
        }
        let pen_w = 1.3 * (dpi as f32 / 96.0);
        let mut apen: *mut GpPen = null_mut();
        if GdipCreatePen1(
            colorref_to_argb(if opened {
                data.accent_col
            } else {
                data.muted_col
            }),
            pen_w,
            UnitPixel,
            &mut apen,
        ) == 0
            && !apen.is_null()
        {
            GdipSetPenStartCap(apen, LineCapRound);
            GdipSetPenEndCap(apen, LineCapRound);
            GdipSetPenLineJoin(apen, LineJoinRound);
            let cx = (w - scale(12, dpi)) as f32;
            let cy = (h as f32) * 0.5;
            let aw = 3.6 * (dpi as f32 / 96.0);
            let ah = 2.0 * (dpi as f32 / 96.0);
            let pts = if opened {
                [
                    PointF {
                        X: cx - aw,
                        Y: cy + ah,
                    },
                    PointF {
                        X: cx,
                        Y: cy - ah,
                    },
                    PointF {
                        X: cx + aw,
                        Y: cy + ah,
                    },
                ]
            } else {
                [
                    PointF {
                        X: cx - aw,
                        Y: cy - ah,
                    },
                    PointF {
                        X: cx,
                        Y: cy + ah,
                    },
                    PointF {
                        X: cx + aw,
                        Y: cy - ah,
                    },
                ]
            };
            GdipDrawLines(g, apen, pts.as_ptr(), pts.len() as i32);
            GdipDeletePen(apen);
        }
        GdipDeleteGraphics(g);
    }

    if let Some((irc, ch)) = dropdown_initial {
        crate::tab_switcher::draw_site_initial_text(mem_dc, &irc, ch, data.small_font);
    }
    let label = data.items.get(sel).map(String::as_str).unwrap_or("");
    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_f = SelectObject(mem_dc, data.font);
    SetTextColor(mem_dc, data.text_col);
    let mut wide = to_wide(label);
    let text_left = if site_opt.is_some() {
        scale(31, dpi)
    } else {
        scale(10, dpi)
    };
    let mut trc = RECT {
        left: text_left,
        top: 0,
        right: (w - scale(24, dpi)).max(text_left),
        bottom: h,
    };
    DrawTextW(
        mem_dc,
        wide.as_mut_ptr(),
        -1,
        &mut trc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(mem_dc, old_f);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe extern "system" fn dropdown_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DropdownData;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(ptr));
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let data = &mut *ptr;
    match msg {
        WM_GETDLGCODE => 0x0001, // DLGC_WANTARROWS：允许上下方向键在 IsDialogMessageW 内切换选项
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_MOUSEMOVE => {
            if !data.tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                data.tracking = true;
            }
            if !data.hovered {
                data.hovered = true;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            data.tracking = false;
            if data.hovered {
                data.hovered = false;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let skip = {
                if let Some(at) = data.closed_at.take() {
                    at.elapsed().as_millis() < 220
                } else {
                    false
                }
            };
            let _ = data;
            SetFocus(hwnd);
            if skip {
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }
            dropdown_open_popup(hwnd, ptr);
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let alt_down = (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
            if vk == VK_SPACE || vk == VK_F4 || (alt_down && (vk == VK_DOWN || vk == VK_UP)) {
                let _ = data;
                dropdown_open_popup(hwnd, ptr);
                return 0;
            }
            let notify_owner = if !data.items.is_empty() {
                let prev = data.selected;
                if vk == VK_DOWN && data.selected + 1 < data.items.len() {
                    data.selected += 1;
                } else if vk == VK_UP && data.selected > 0 {
                    data.selected -= 1;
                } else if vk == VK_HOME {
                    data.selected = 0;
                } else if vk == VK_END {
                    data.selected = data.items.len() - 1;
                }
                if data.selected != prev {
                    Some(data.owner)
                } else {
                    None
                }
            } else {
                None
            };
            let _ = data;
            if let Some(owner) = notify_owner {
                InvalidateRect(hwnd, null_mut(), 0);
                dropdown_notify_change(hwnd, owner);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if !data.items.is_empty() {
                let delta = ((wparam >> 16) as i16) as i32;
                let prev = data.selected;
                if delta < 0 && data.selected + 1 < data.items.len() {
                    data.selected += 1;
                } else if delta > 0 && data.selected > 0 {
                    data.selected -= 1;
                }
                if data.selected != prev {
                    InvalidateRect(hwnd, null_mut(), 0);
                    dropdown_notify_change(hwnd, data.owner);
                }
            }
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_dropdown(hdc, hwnd, data);
            EndPaint(hwnd, &ps);
            0
        }
        CB_GETCOUNT => data.items.len() as LRESULT,
        CB_GETCURSEL => {
            if data.items.is_empty() {
                -1
            } else {
                data.selected.min(data.items.len() - 1) as LRESULT
            }
        }
        CB_SETCURSEL => {
            if data.items.is_empty() {
                return -1;
            }
            let idx = wparam.min(data.items.len() - 1);
            data.selected = idx;
            InvalidateRect(hwnd, null_mut(), 0);
            idx as LRESULT
        }
        CB_RESETCONTENT => {
            data.items.clear();
            data.selected = 0;
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        CB_ADDSTRING => {
            let src = lparam as *const u16;
            if src.is_null() {
                return -1;
            }
            let mut len = 0usize;
            while *src.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(src, len));
            data.items.push(s);
            (data.items.len() - 1) as LRESULT
        }
        CB_GETLBTEXTLEN => match data.items.get(wparam) {
            Some(s) => s.encode_utf16().count() as LRESULT,
            None => -1,
        },
        CB_GETLBTEXT => {
            let dst = lparam as *mut u16;
            if dst.is_null() {
                return -1;
            }
            match data.items.get(wparam) {
                Some(s) => {
                    let mut n = 0usize;
                    for u in s.encode_utf16() {
                        *dst.add(n) = u;
                        n += 1;
                    }
                    *dst.add(n) = 0;
                    n as LRESULT
                }
                None => -1,
            }
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn mk_check(
    state: &mut SettingsState,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    checked: bool,
) -> HWND {
    mk_toggle(state, text, None, false, (x, y, w, h), checked)
}

unsafe fn mk_toggle(
    state: &mut SettingsState,
    text: &str,
    subtitle: Option<&str>,
    label_left: bool,
    pos: (i32, i32, i32, i32),
    checked: bool,
) -> HWND {
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    let hwnd = CreateWindowExW(
        0,
        to_wide("BUTTON").as_ptr(),
        to_wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
        x,
        y,
        w,
        h,
        state.dlg,
        null_mut(),
        hinst,
        null_mut(),
    );
    if !hwnd.is_null() {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as *mut SettingsState as isize);
        let old = SetWindowLongPtrW(
            hwnd,
            GWLP_WNDPROC,
            toggle_subclass_proc as *const () as isize,
        );
        state.toggle_procs.push((hwnd, old));
        let init_v = if checked { 1.0 } else { 0.0 };
        state.toggles.push(ToggleEntry {
            hwnd,
            checked,
            subtitle: subtitle.map(str::to_owned),
            label_left,
            hover: false,
            anim_from: init_v,
            anim_cur: init_v,
            anim_start: None,
        });
    }
    hwnd
}

unsafe extern "system" fn toggle_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        WM_MOUSEMOVE => {
            if let Some(entry) = state.toggles.iter_mut().find(|t| t.hwnd == hwnd) {
                if !entry.hover {
                    entry.hover = true;
                    let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                    tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                    tme.dwFlags = TME_LEAVE;
                    tme.hwndTrack = hwnd;
                    TrackMouseEvent(&mut tme);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
        }
        WM_MOUSELEAVE => {
            if let Some(entry) = state.toggles.iter_mut().find(|t| t.hwnd == hwnd) {
                if entry.hover {
                    entry.hover = false;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
        }
        _ => {}
    }
    let old = state
        .toggle_procs
        .iter()
        .find(|(h, _)| *h == hwnd)
        .map(|(_, p)| *p);
    match old {
        Some(p) => {
            let proc = std::mem::transmute::<isize, WNDPROC>(p);
            CallWindowProcW(proc, hwnd, msg, wparam, lparam)
        }
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_toggle_switch(state: &SettingsState, dis: &DRAWITEMSTRUCT, entry_idx: usize) {
    let entry = &state.toggles[entry_idx];
    let rc = dis.rcItem;
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(dis.hDC);
    let bmp = CreateCompatibleBitmap(dis.hDC, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, state.card_brush);

    let dpi = state.dpi;
    let track_w = scale(36, dpi);
    let track_h = scale(20, dpi);
    let track_x = if entry.label_left {
        w - track_w
    } else {
        0
    };
    let track_y = (h - track_h) / 2;
    let t = entry.anim_cur.clamp(0.0, 1.0);
    let on_bg = if entry.hover {
        if state.is_dark {
            blend_color(state.accent_col, rgb(255, 255, 255), 0.18)
        } else {
            rgb(55, 55, 55)
        }
    } else {
        state.accent_col
    };
    let off_bg = if entry.hover {
        blend_color(state.border_col, state.muted_col, 0.25)
    } else {
        state.border_col
    };
    let track_bg = blend_color(off_bg, on_bg, t);

    let thumb_d = scale(16, dpi);
    let inset = scale(2, dpi);
    let travel_sin = if entry.anim_start.is_some() {
        (t * std::f32::consts::PI).sin().max(0.0)
    } else {
        0.0
    };
    let thumb_w = thumb_d as f32 + (scale(4, dpi) as f32) * travel_sin;
    let thumb_h = (thumb_d as f32 - (scale(1, dpi) as f32) * 0.5 * travel_sin).max(4.0);
    let avail_travel = ((track_w - inset * 2) as f32 - thumb_w).max(0.0);
    let thumb_x = (track_x + inset) as f32 + avail_travel * t;
    let thumb_y = track_y as f32 + ((track_h as f32) - thumb_h) * 0.5;
    let thumb_col = if state.is_dark {
        blend_color(rgb(218, 222, 230), rgb(22, 23, 26), t)
    } else {
        rgb(255, 255, 255)
    };

    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            add_round_rect_path(
                path,
                track_x as f32,
                track_y as f32,
                track_w as f32,
                track_h as f32,
                (track_h as f32) * 0.5,
            );
            let mut tf: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(track_bg), &mut tf) == 0 && !tf.is_null() {
                GdipFillPath(g, tf as *mut GpBrush, path);
                GdipDeleteBrush(tf as *mut GpBrush);
            }
            GdipDeletePath(path);
        }
        let mut kpath: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut kpath) == 0 && !kpath.is_null() {
            add_round_rect_path(kpath, thumb_x, thumb_y, thumb_w, thumb_h, thumb_h * 0.5);
            let mut kf: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(thumb_col), &mut kf) == 0 && !kf.is_null() {
                GdipFillPath(g, kf as *mut GpBrush, kpath);
                GdipDeleteBrush(kf as *mut GpBrush);
            }
            GdipDeletePath(kpath);
        }
        if (dis.itemState & ODS_FOCUS) != 0 {
            let mut fpath: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut fpath) == 0 && !fpath.is_null() {
                add_round_rect_path(
                    fpath,
                    (track_x - 2).max(0) as f32,
                    (track_y - 2).max(0) as f32,
                    (track_w + 4).min(w) as f32,
                    (track_h + 4).min(h) as f32,
                    (track_h as f32) * 0.5 + 2.0,
                );
                let mut fpen: *mut GpPen = null_mut();
                if GdipCreatePen1(
                    colorref_to_argb(blend_color(state.accent_col, state.card_col, 0.45)),
                    1.0,
                    UnitPixel,
                    &mut fpen,
                ) == 0
                    && !fpen.is_null()
                {
                    GdipDrawPath(g, fpen, fpath);
                    GdipDeletePen(fpen);
                }
                GdipDeletePath(fpath);
            }
        }
        GdipDeleteGraphics(g);
    }

    let text = get_text(entry.hwnd);
    SetBkMode(mem_dc, TRANSPARENT as i32);
    if entry.label_left {
        let text_right = (track_x - scale(12, dpi)).max(0);
        if let Some(sub) = entry.subtitle.as_deref() {
            let top_h = scale(20, dpi);
            let sub_h = scale(17, dpi);
            let block_y = (h - top_h - sub_h - scale(1, dpi)) / 2;
            let mut trc = RECT {
                left: 0,
                top: block_y,
                right: text_right,
                bottom: block_y + top_h,
            };
            let old_f = SelectObject(mem_dc, state.font);
            SetTextColor(mem_dc, state.text_col);
            let mut tw = to_wide(&text);
            DrawTextW(
                mem_dc,
                tw.as_mut_ptr(),
                -1,
                &mut trc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            let mut src = RECT {
                left: 0,
                top: block_y + top_h + scale(1, dpi),
                right: text_right,
                bottom: block_y + top_h + scale(1, dpi) + sub_h,
            };
            SelectObject(mem_dc, state.small_font);
            SetTextColor(mem_dc, state.muted_col);
            let mut sw = to_wide(sub);
            DrawTextW(
                mem_dc,
                sw.as_mut_ptr(),
                -1,
                &mut src,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(mem_dc, old_f);
        } else {
            let mut trc = RECT {
                left: 0,
                top: 0,
                right: text_right,
                bottom: h,
            };
            let old_f = SelectObject(mem_dc, state.font);
            SetTextColor(mem_dc, state.text_col);
            let mut tw = to_wide(&text);
            DrawTextW(
                mem_dc,
                tw.as_mut_ptr(),
                -1,
                &mut trc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(mem_dc, old_f);
        }
    } else {
        let mut trc = RECT {
            left: track_x + track_w + scale(10, dpi),
            top: 0,
            right: w,
            bottom: h,
        };
        let old_f = SelectObject(mem_dc, state.font);
        SetTextColor(mem_dc, state.text_col);
        let mut tw = to_wide(&text);
        DrawTextW(
            mem_dc,
            tw.as_mut_ptr(),
            -1,
            &mut trc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(mem_dc, old_f);
    }

    BitBlt(dis.hDC, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe fn mk_hotzone_preview(
    state: &mut SettingsState,
    pos: (i32, i32, i32, i32),
) -> HWND {
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    let hwnd = CreateWindowExW(
        0,
        to_wide(HOTZONE_PREVIEW_CLASS).as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        x,
        y,
        w,
        h,
        state.dlg,
        null_mut(),
        hinst,
        null_mut(),
    );
    if !hwnd.is_null() {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as *mut SettingsState as isize);
    }
    hwnd
}

unsafe extern "system" fn hotzone_preview_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_MOUSEMOVE => {
            if !state.hotzone_preview_hover {
                state.hotzone_preview_hover = true;
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            if state.hotzone_preview_hover {
                state.hotzone_preview_hover = false;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let dlg = state.dlg;
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                dlg,
                WM_COMMAND,
                ID_EDIT_HOTZONE as usize,
                0,
            );
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_hotzone_preview(hdc, hwnd, state);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_hotzone_preview(hdc: HDC, hwnd: HWND, state: &SettingsState) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, state.card_brush);

    let dpi = state.dpi;
    let hovered = state.hotzone_preview_hover;
    let (start_pct, end_pct, px_h) = state.hot_zone;
    let (anim_s, anim_e) = state.hotzone_anim_cur;

    let accent_blue = if state.is_dark {
        rgb(104, 158, 255)
    } else {
        rgb(52, 110, 230)
    };
    let bg_col = if hovered {
        if state.is_dark {
            rgb(35, 46, 66)
        } else {
            rgb(239, 244, 255)
        }
    } else {
        blend_color(
            state.card_col,
            state.hover_col,
            if state.is_dark { 0.85 } else { 0.65 },
        )
    };
    let border_col = if hovered {
        if state.is_dark {
            rgb(96, 146, 240)
        } else {
            rgb(122, 165, 245)
        }
    } else {
        state.border_col
    };
    let track_bg = if state.is_dark {
        rgb(56, 61, 74)
    } else {
        rgb(218, 223, 232)
    };

    let pad_l = scale(10, dpi);
    let track_w = scale(58, dpi);
    let track_h = scale(7, dpi).max(5);
    let track_x = pad_l as f32;
    let track_y = ((h - track_h) as f32) * 0.5;

    // 阶段 1：纯 GDI+ 绘制圆角外胶囊与顶部热区微缩示意条
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 外框胶囊
        let mut outer_p: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut outer_p) == 0 && !outer_p.is_null() {
            add_round_rect_path(
                outer_p,
                0.5,
                0.5,
                (w - 1).max(1) as f32,
                (h - 1).max(1) as f32,
                scale(7, dpi) as f32,
            );
            let mut fill_b: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(bg_col), &mut fill_b) == 0
                && !fill_b.is_null()
            {
                GdipFillPath(g, fill_b as *mut GpBrush, outer_p);
                GdipDeleteBrush(fill_b as *mut GpBrush);
            }
            let mut border_p: *mut GpPen = null_mut();
            if GdipCreatePen1(colorref_to_argb(border_col), 1.0, UnitPixel, &mut border_p) == 0
                && !border_p.is_null()
            {
                GdipDrawPath(g, border_p, outer_p);
                GdipDeletePen(border_p);
            }
            GdipDeletePath(outer_p);
        }

        // 屏幕顶边微缩轨道
        let track_r = track_h as f32 * 0.5;
        let mut trk_p: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut trk_p) == 0 && !trk_p.is_null() {
            add_round_rect_path(trk_p, track_x, track_y, track_w as f32, track_h as f32, track_r);
            let mut tfill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(track_bg), &mut tfill) == 0
                && !tfill.is_null()
            {
                GdipFillPath(g, tfill as *mut GpBrush, trk_p);
                GdipDeleteBrush(tfill as *mut GpBrush);
            }
            GdipDeletePath(trk_p);
        }

        // 当前热区高亮段（随 hotzone_anim_cur 平滑滑移）
        let s_frac = (anim_s / 100.0).clamp(0.0, 1.0);
        let e_frac = (anim_e / 100.0).clamp(s_frac, 1.0);
        let min_seg = scale(6, dpi) as f32;
        let raw_w = (e_frac - s_frac) * track_w as f32;
        let seg_w = raw_w.max(min_seg).min(track_w as f32);
        let max_x = track_x + track_w as f32 - seg_w;
        let seg_x = (track_x + s_frac * track_w as f32).clamp(track_x, max_x.max(track_x));
        let mut seg_p: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut seg_p) == 0 && !seg_p.is_null() {
            add_round_rect_path(seg_p, seg_x, track_y, seg_w, track_h as f32, track_r);
            let mut sfill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(accent_blue), &mut sfill) == 0
                && !sfill.is_null()
            {
                GdipFillPath(g, sfill as *mut GpBrush, seg_p);
                GdipDeleteBrush(sfill as *mut GpBrush);
            }
            GdipDeletePath(seg_p);
        }

        GdipDeleteGraphics(g);
    }

    // 阶段 2：纯 GDI 绘制范围与高度文案（精确垂直居中，杜绝混绘）
    let range_text = format!(
        "{}%–{}%",
        format_pct_value(start_pct),
        format_pct_value(end_pct)
    );
    let height_text = format!("· {}px", px_h);
    let text_x = pad_l + track_w + scale(10, dpi);
    let text_r = w - scale(8, dpi);

    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, state.font);
    SetTextColor(mem_dc, if hovered { accent_blue } else { state.text_col });
    let mut range_w = to_wide(&range_text);
    let mut r_sz: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(
        mem_dc,
        range_w.as_ptr(),
        (range_w.len() - 1) as i32,
        &mut r_sz,
    );
    let mut range_rc = RECT {
        left: text_x,
        top: 0,
        right: (text_x + r_sz.cx + scale(2, dpi)).min(text_r),
        bottom: h,
    };
    DrawTextW(
        mem_dc,
        range_w.as_mut_ptr(),
        -1,
        &mut range_rc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let sub_x = range_rc.right + scale(4, dpi);
    if sub_x < text_r {
        SelectObject(mem_dc, state.small_font);
        SetTextColor(mem_dc, state.muted_col);
        let mut h_w = to_wide(&height_text);
        let mut h_rc = RECT {
            left: sub_x,
            top: 0,
            right: text_r,
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            h_w.as_mut_ptr(),
            -1,
            &mut h_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    SelectObject(mem_dc, old_font);
    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe fn mk_seg(
    state: &mut SettingsState,
    pos: (i32, i32, i32, i32),
    items: Vec<SegItem>,
    selected: usize,
) -> HWND {
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    let hwnd = CreateWindowExW(
        0,
        to_wide(SEG_CLASS).as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        x,
        y,
        w,
        h,
        state.dlg,
        null_mut(),
        hinst,
        null_mut(),
    );
    if !hwnd.is_null() {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as *mut SettingsState as isize);
        let sel = selected.min(items.len().saturating_sub(1));
        state.segs.push(SegControl {
            hwnd,
            items,
            selected: sel,
            hover: None,
            anim_from: sel as f32,
            anim_cur: sel as f32,
            anim_start: None,
        });
    }
    hwnd
}

unsafe extern "system" fn seg_control_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    let Some(idx) = state.segs.iter().position(|s| s.hwnd == hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    let hit_segment = |x: i32, w: i32, count: usize, dpi: u32| -> Option<usize> {
        if count == 0 {
            return None;
        }
        let pad = scale(3, dpi);
        let inner_w = (w - pad * 2).max(1);
        let rel = (x - pad).clamp(0, inner_w - 1);
        Some(((rel as usize) * count / inner_w as usize).min(count - 1))
    };
    match msg {
        WM_GETDLGCODE => 0x0001, // DLGC_WANTARROWS
        WM_ERASEBKGND => 1,
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let seg = &mut state.segs[idx];
            if !seg.items.is_empty() {
                let next = if vk == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LEFT {
                    Some(seg.selected.saturating_sub(1))
                } else if vk == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RIGHT {
                    Some((seg.selected + 1).min(seg.items.len() - 1))
                } else if vk == VK_SPACE {
                    Some((seg.selected + 1) % seg.items.len())
                } else {
                    None
                };
                if let Some(hit) = next {
                    if seg.selected != hit {
                        seg.selected = hit;
                        if state.animations_enabled {
                            seg.anim_from = seg.anim_cur;
                            seg.anim_start = Some(std::time::Instant::now());
                            SetTimer(hwnd, 1, 10, None);
                        } else {
                            seg.anim_from = hit as f32;
                            seg.anim_cur = hit as f32;
                            seg.anim_start = None;
                        }
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                    return 0;
                }
            }
            0
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_MOUSEMOVE => {
            let x = (lparam as i16) as i32;
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let seg = &mut state.segs[idx];
            let new_hover = hit_segment(x, rc.right - rc.left, seg.items.len(), state.dpi);
            if seg.hover != new_hover {
                let first = seg.hover.is_none();
                seg.hover = new_hover;
                if first {
                    let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                    tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                    tme.dwFlags = TME_LEAVE;
                    tme.hwndTrack = hwnd;
                    TrackMouseEvent(&mut tme);
                }
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let seg = &mut state.segs[idx];
            if seg.hover.take().is_some() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam as i16) as i32;
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let seg = &mut state.segs[idx];
            if let Some(hit) = hit_segment(x, rc.right - rc.left, seg.items.len(), state.dpi) {
                if seg.selected != hit {
                    seg.selected = hit;
                    if state.animations_enabled {
                        seg.anim_from = seg.anim_cur;
                        seg.anim_start = Some(std::time::Instant::now());
                        SetTimer(hwnd, 1, 10, None);
                    } else {
                        seg.anim_from = hit as f32;
                        seg.anim_cur = hit as f32;
                        seg.anim_start = None;
                    }
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            SetFocus(hwnd);
            0
        }
        WM_TIMER if wparam == 1 => {
            let seg = &mut state.segs[idx];
            let target = seg.selected as f32;
            let done = match seg.anim_start {
                Some(start) => {
                    let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                    let t = (elapsed / SEG_ANIM_MS).clamp(0.0, 1.0);
                    let eased = 1.0 - (1.0 - t).powi(3);
                    seg.anim_cur = seg.anim_from + (target - seg.anim_from) * eased;
                    t >= 1.0
                }
                None => true,
            };
            if done {
                seg.anim_cur = target;
                seg.anim_start = None;
                KillTimer(hwnd, 1);
            }
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_seg_control(hdc, hwnd, state, &state.segs[idx]);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn draw_seg_icon(
    g: *mut GpGraphics,
    icon: SegIcon,
    x: f32,
    y: f32,
    size: f32,
    dpi: u32,
    colorref: u32,
) {
    let pen_w = 1.25 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(colorref), pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let u = size / 14.0;
    let px = |vx: f32| x + vx * u;
    let py = |vy: f32| y + vy * u;
    match icon {
        SegIcon::Sun => {
            GdipDrawEllipse(g, pen, px(4.4), py(4.4), 5.2 * u, 5.2 * u);
            for (x1, y1, x2, y2) in [
                (7.0, 1.4, 7.0, 2.7),
                (7.0, 11.3, 7.0, 12.6),
                (1.4, 7.0, 2.7, 7.0),
                (11.3, 7.0, 12.6, 7.0),
                (3.0, 3.0, 3.9, 3.9),
                (10.1, 10.1, 11.0, 11.0),
                (11.0, 3.0, 10.1, 3.9),
                (3.9, 10.1, 3.0, 11.0),
            ] {
                GdipDrawLine(g, pen, px(x1), py(y1), px(x2), py(y2));
            }
        }
        SegIcon::Moon => {
            GdipDrawArc(g, pen, px(2.0), py(2.0), 10.0 * u, 10.0 * u, 30.0, 255.0);
            GdipDrawArc(g, pen, px(4.8), py(1.3), 7.2 * u, 7.6 * u, 60.0, 215.0);
        }
        SegIcon::Monitor => {
            let mut p: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p) == 0 && !p.is_null() {
                add_round_rect_path(p, px(1.6), py(2.2), 10.8 * u, 7.2 * u, 1.4 * u);
                GdipDrawPath(g, pen, p);
                GdipDeletePath(p);
            }
            GdipDrawLine(g, pen, px(7.0), py(9.4), px(7.0), py(11.8));
            GdipDrawLine(g, pen, px(4.4), py(11.8), px(9.6), py(11.8));
        }
    }
    GdipDeletePen(pen);
}

unsafe fn paint_seg_control(hdc: HDC, hwnd: HWND, state: &SettingsState, seg: &SegControl) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, state.card_brush);

    let dpi = state.dpi;
    let pad = scale(3, dpi);
    let count = seg.items.len().max(1);
    let inner_w = (w - pad * 2).max(1) as f32;
    let seg_w = inner_w / count as f32;
    let active_bg = if state.is_dark {
        blend_color(state.card_col, rgb(255, 255, 255), 0.10)
    } else {
        state.card_col
    };

    // 阶段 0：预测量每段文字宽度与颜色（避免在 GpGraphics 存活期调用 GDI）
    let icon_sz = scale(13, dpi) as f32;
    let icon_gap = scale(5, dpi) as f32;
    let mut seg_metrics: Vec<(Vec<u16>, i32, u32, bool)> = Vec::with_capacity(seg.items.len());
    for (i, item) in seg.items.iter().enumerate() {
        let is_sel = i == seg.selected;
        let is_hov = seg.hover == Some(i);
        let fg = if is_sel {
            state.text_col
        } else if is_hov {
            blend_color(state.muted_col, state.text_col, 0.55)
        } else {
            state.muted_col
        };
        let old_f = SelectObject(mem_dc, if is_sel { state.bold_font } else { state.font });
        let wide = to_wide(&item.label);
        let mut sz: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(mem_dc, wide.as_ptr(), (wide.len() - 1) as i32, &mut sz);
        SelectObject(mem_dc, old_f);
        seg_metrics.push((wide, sz.cx, fg, is_sel));
    }

    // 阶段 1：纯 GDI+（轨道、滑动选中胶囊、微图标）
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 外槽圆角轨道（8 DIP）
        let mut outer_p: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut outer_p) == 0 && !outer_p.is_null() {
            add_round_rect_path(outer_p, 0.0, 0.0, w as f32, h as f32, scale(8, dpi) as f32);
            let mut ofill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(state.hover_col), &mut ofill) == 0
                && !ofill.is_null()
            {
                GdipFillPath(g, ofill as *mut GpBrush, outer_p);
                GdipDeleteBrush(ofill as *mut GpBrush);
            }
            GdipDeletePath(outer_p);
        }

        // 选中段圆角胶囊（6 DIP，随 anim_cur 水平滑动）
        let sx = pad as f32 + seg.anim_cur * seg_w;
        let sy = pad as f32;
        let sh = (h - pad * 2).max(1) as f32;
        let mut sel_p: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut sel_p) == 0 && !sel_p.is_null() {
            add_round_rect_path(sel_p, sx, sy, seg_w, sh, scale(6, dpi) as f32);
            let mut sfill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(active_bg), &mut sfill) == 0 && !sfill.is_null()
            {
                GdipFillPath(g, sfill as *mut GpBrush, sel_p);
                GdipDeleteBrush(sfill as *mut GpBrush);
            }
            let mut spen: *mut GpPen = null_mut();
            if GdipCreatePen1(colorref_to_argb(state.border_col), 1.0, UnitPixel, &mut spen) == 0
                && !spen.is_null()
            {
                GdipDrawPath(g, spen, sel_p);
                GdipDeletePen(spen);
            }
            GdipDeletePath(sel_p);
        }

        for (i, item) in seg.items.iter().enumerate() {
            if let Some(icon) = item.icon {
                let (_, text_w, fg, _) = &seg_metrics[i];
                let x0 = pad as f32 + i as f32 * seg_w;
                let total_w = icon_sz + icon_gap + *text_w as f32;
                let start_x = x0 + (seg_w - total_w) * 0.5;
                let icon_y = (h as f32 - icon_sz) * 0.5;
                draw_seg_icon(g, icon, start_x, icon_y, icon_sz, dpi, *fg);
            }
        }
        GdipDeleteGraphics(g);
    }

    // 阶段 2：纯 GDI 绘制分段文字
    SetBkMode(mem_dc, TRANSPARENT as i32);
    for (i, item) in seg.items.iter().enumerate() {
        let (wide, text_w, fg, is_sel) = &mut seg_metrics[i];
        let old_f = SelectObject(mem_dc, if *is_sel { state.bold_font } else { state.font });
        SetTextColor(mem_dc, *fg);
        let x0 = pad as f32 + i as f32 * seg_w;
        if item.icon.is_some() {
            let total_w = icon_sz + icon_gap + *text_w as f32;
            let start_x = x0 + (seg_w - total_w) * 0.5;
            let mut trc = RECT {
                left: (start_x + icon_sz + icon_gap).round() as i32,
                top: 0,
                right: (x0 + seg_w).round() as i32,
                bottom: h,
            };
            DrawTextW(
                mem_dc,
                wide.as_mut_ptr(),
                -1,
                &mut trc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            let mut trc = RECT {
                left: x0.round() as i32,
                top: 0,
                right: (x0 + seg_w).round() as i32,
                bottom: h,
            };
            DrawTextW(
                mem_dc,
                wide.as_mut_ptr(),
                -1,
                &mut trc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        SelectObject(mem_dc, old_f);
    }

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

const COMBO_POPUP_CLASS: &str = "TopPeekComboPopup";
const TIMER_COMBO_POPUP_ANIM: usize = 1;
const COMBO_POPUP_ANIM_MS: f32 = 140.0;

struct ComboPopupState {
    items: Vec<String>,
    sites: Option<Vec<SiteEntry>>,
    sites_offset: usize,
    selected: usize,
    hover: Option<usize>,
    scroll_top: usize,
    max_visible: usize,
    item_h: i32,
    pad_x: i32,
    pad_y: i32,
    dpi: u32,
    font: HFONT,
    small_font: HFONT,
    card_brush: HBRUSH,
    text_col: u32,
    muted_col: u32,
    border_col: u32,
    accent_col: u32,
    hover_col: u32,
    sel_col: u32,
    popup_x: i32,
    target_y: i32,
    popup_w: i32,
    target_h: i32,
    start_h: i32,
    open_upward: bool,
    anim_start: Option<std::time::Instant>,
    tracking_leave: bool,
    chosen: Option<usize>,
    done: bool,
}

unsafe fn ensure_combo_popup_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(COMBO_POPUP_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(combo_popup_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
    });
}

unsafe fn combo_popup_hit_test(st: &ComboPopupState, y: i32) -> Option<usize> {
    if y < st.pad_y {
        return None;
    }
    let rel = (y - st.pad_y) / st.item_h.max(1);
    if rel < 0 || (rel as usize) >= st.max_visible {
        return None;
    }
    let idx = st.scroll_top + rel as usize;
    if idx < st.items.len() {
        Some(idx)
    } else {
        None
    }
}

unsafe fn paint_combo_popup(hdc: HDC, hwnd: HWND, st: &ComboPopupState) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let full = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &full, st.card_brush);

    let dpi = st.dpi;
    let scrollable = st.items.len() > st.max_visible;
    let sb_reserve = if scrollable { scale(8, dpi) } else { 0 };
    let row_l = st.pad_x;
    let row_r = (w - st.pad_x - sb_reserve).max(row_l + 1);
    let radius = scale(6, dpi) as f32;
    let icon_sz = scale(16, dpi);
    let has_sites = st.sites.is_some();
    let check_w = scale(24, dpi);

    // 阶段 1：纯 GDI+（行背景、站点图标、选中对勾、滚动条、细边框）
    let mut popup_initials: Vec<(RECT, char)> = Vec::new();
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        for vis in 0..st.max_visible {
            let idx = st.scroll_top + vis;
            if idx >= st.items.len() {
                break;
            }
            let top = st.pad_y + (vis as i32) * st.item_h;
            let bot = top + st.item_h;
            if top >= h {
                break;
            }
            let is_hover = st.hover == Some(idx);
            let is_sel = st.selected == idx;
            if is_hover || is_sel {
                let bg = if is_hover && is_sel {
                    blend_color(st.sel_col, st.hover_col, 0.35)
                } else if is_hover {
                    st.hover_col
                } else {
                    st.sel_col
                };
                let mut path: *mut GpPath = null_mut();
                if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                    add_round_rect_path(
                        path,
                        row_l as f32,
                        (top + 1) as f32,
                        (row_r - row_l).max(1) as f32,
                        (st.item_h - 2).max(1) as f32,
                        radius,
                    );
                    let mut fill: *mut GpSolidFill = null_mut();
                    if GdipCreateSolidFill(colorref_to_argb(bg), &mut fill) == 0 && !fill.is_null()
                    {
                        GdipFillPath(g, fill as *mut GpBrush, path);
                        GdipDeleteBrush(fill as *mut GpBrush);
                    }
                    GdipDeletePath(path);
                }
            }
            if let Some(sites) = &st.sites {
                if idx >= st.sites_offset {
                    if let Some(site) = sites.get(idx - st.sites_offset) {
                        let ix = row_l + scale(8, dpi);
                        let iy = top + (st.item_h - icon_sz) / 2;
                        let irc = RECT {
                            left: ix,
                            top: iy,
                            right: ix + icon_sz,
                            bottom: iy + icon_sz,
                        };
                        if let Some(ch) =
                            crate::tab_switcher::draw_site_icon_badge_gp(g, site, &irc)
                        {
                            popup_initials.push((irc, ch));
                        }
                    }
                }
            }
            if is_sel {
                let u = dpi as f32 / 96.0;
                let mut pen: *mut GpPen = null_mut();
                if GdipCreatePen1(
                    colorref_to_argb(st.accent_col),
                    (1.5 * u).max(1.3),
                    UnitPixel,
                    &mut pen,
                ) == 0
                    && !pen.is_null()
                {
                    GdipSetPenStartCap(pen, LineCapRound);
                    GdipSetPenEndCap(pen, LineCapRound);
                    GdipSetPenLineJoin(pen, LineJoinRound);
                    let cx = (row_r - scale(13, dpi)) as f32;
                    let cy = (top + bot) as f32 * 0.5;
                    let pts = [
                        PointF {
                            X: cx - 3.8 * u,
                            Y: cy + 0.2 * u,
                        },
                        PointF {
                            X: cx - 1.0 * u,
                            Y: cy + 3.0 * u,
                        },
                        PointF {
                            X: cx + 4.2 * u,
                            Y: cy - 3.0 * u,
                        },
                    ];
                    GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
                    GdipDeletePen(pen);
                }
            }
        }
        if scrollable && h > st.pad_y * 2 + 8 {
            let track_h = (h - st.pad_y * 2) as f32;
            let thumb_h = ((st.max_visible as f32 / st.items.len() as f32) * track_h)
                .max(scale(18, dpi) as f32)
                .min(track_h);
            let max_scroll = (st.items.len() - st.max_visible).max(1) as f32;
            let thumb_y = st.pad_y as f32 + (st.scroll_top as f32 / max_scroll) * (track_h - thumb_h);
            let thumb_w = scale(3, dpi).max(2) as f32;
            let thumb_x = (w - scale(5, dpi)) as f32;
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                add_round_rect_path(path, thumb_x, thumb_y, thumb_w, thumb_h, thumb_w * 0.5);
                let thumb_col = blend_color(st.border_col, st.muted_col, 0.45);
                let mut fill: *mut GpSolidFill = null_mut();
                if GdipCreateSolidFill(colorref_to_argb(thumb_col), &mut fill) == 0
                    && !fill.is_null()
                {
                    GdipFillPath(g, fill as *mut GpBrush, path);
                    GdipDeleteBrush(fill as *mut GpBrush);
                }
                GdipDeletePath(path);
            }
        }
        GdipDeleteGraphics(g);
    }

    // 阶段 2：纯 GDI 绘制行文本与站点首字母（确保不在 GpGraphics 存活期调用 GDI）
    for (irc, ch) in popup_initials {
        crate::tab_switcher::draw_site_initial_text(mem_dc, &irc, ch, st.small_font);
    }
    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_f = SelectObject(mem_dc, st.font);
    SetTextColor(mem_dc, st.text_col);
    let text_l = if has_sites {
        row_l + scale(31, dpi)
    } else {
        row_l + scale(10, dpi)
    };
    let text_r = (row_r - check_w).max(text_l + 4);
    for vis in 0..st.max_visible {
        let idx = st.scroll_top + vis;
        if idx >= st.items.len() {
            break;
        }
        let top = st.pad_y + (vis as i32) * st.item_h;
        if top >= h {
            break;
        }
        let item_has_icon = has_sites && idx >= st.sites_offset;
        let row_text_l = if item_has_icon {
            text_l
        } else {
            row_l + scale(10, dpi)
        };
        let mut wide = to_wide(&st.items[idx]);
        let mut trc = RECT {
            left: row_text_l,
            top,
            right: text_r,
            bottom: top + st.item_h,
        };
        DrawTextW(
            mem_dc,
            wide.as_mut_ptr(),
            -1,
            &mut trc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    SelectObject(mem_dc, old_f);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe extern "system" fn combo_popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ComboPopupState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_TIMER if wparam == TIMER_COMBO_POPUP_ANIM => {
            let Some(start) = st.anim_start else {
                KillTimer(hwnd, TIMER_COMBO_POPUP_ANIM);
                return 0;
            };
            let t = (start.elapsed().as_secs_f32() * 1000.0 / COMBO_POPUP_ANIM_MS).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let cur_h = (st.start_h as f32 + (st.target_h - st.start_h) as f32 * eased)
                .round()
                .clamp(1.0, st.target_h as f32) as i32;
            let slide = ((1.0 - eased) * scale(7, st.dpi) as f32).round() as i32;
            let cur_y = if st.open_upward {
                (st.target_y + st.target_h) - cur_h + slide
            } else {
                st.target_y - slide
            };
            let alpha = (24.0 + 231.0 * eased).round().clamp(24.0, 255.0) as u8;
            SetWindowPos(
                hwnd,
                null_mut(),
                st.popup_x,
                cur_y,
                st.popup_w,
                cur_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            InvalidateRect(hwnd, null_mut(), 0);
            if t >= 1.0 {
                st.anim_start = None;
                KillTimer(hwnd, TIMER_COMBO_POPUP_ANIM);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    st.popup_x,
                    st.target_y,
                    st.popup_w,
                    st.target_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            if !st.tracking_leave {
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
                st.tracking_leave = true;
            }
            let y = ((lparam >> 16) as i16) as i32;
            let hit = combo_popup_hit_test(st, y);
            if hit != st.hover {
                st.hover = hit;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            st.tracking_leave = false;
            if st.hover.is_some() {
                st.hover = None;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if st.items.len() > st.max_visible {
                let delta = ((wparam >> 16) as i16) as i32;
                let max_scroll = st.items.len() - st.max_visible;
                let next = if delta > 0 {
                    st.scroll_top.saturating_sub(1)
                } else {
                    (st.scroll_top + 1).min(max_scroll)
                };
                if next != st.scroll_top {
                    st.scroll_top = next;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let y = ((lparam >> 16) as i16) as i32;
            if let Some(idx) = combo_popup_hit_test(st, y) {
                st.chosen = Some(idx);
            }
            st.done = true;
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let cur = st.hover.unwrap_or(st.selected);
            match vk {
                VK_ESCAPE => {
                    st.done = true;
                }
                VK_RETURN | VK_SPACE => {
                    st.chosen = Some(cur);
                    st.done = true;
                }
                VK_UP | VK_DOWN | VK_HOME | VK_END if !st.items.is_empty() => {
                    let next = match vk {
                        VK_UP => cur.saturating_sub(1),
                        VK_DOWN => (cur + 1).min(st.items.len() - 1),
                        VK_HOME => 0,
                        VK_END => st.items.len() - 1,
                        _ => cur,
                    };
                    st.hover = Some(next);
                    if next < st.scroll_top {
                        st.scroll_top = next;
                    } else if next >= st.scroll_top + st.max_visible {
                        st.scroll_top = next + 1 - st.max_visible;
                    }
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                _ => {}
            }
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) as u32 == WA_INACTIVE {
                st.done = true;
            }
            0
        }
        WM_CANCELMODE | WM_CLOSE => {
            st.done = true;
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_combo_popup(hdc, hwnd, st);
            EndPaint(hwnd, &ps);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_COMBO_POPUP_ANIM);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct ComboPopupTheme {
    is_dark: bool,
    dpi: u32,
    font: HFONT,
    small_font: HFONT,
    card_brush: HBRUSH,
    text_col: u32,
    muted_col: u32,
    border_col: u32,
    accent_col: u32,
    hover_col: u32,
    sel_col: u32,
}

unsafe fn show_combo_popup_standalone(
    owner: HWND,
    combo: HWND,
    sites: Option<Vec<SiteEntry>>,
    sites_offset: usize,
    theme: ComboPopupTheme,
    animations_enabled: bool,
) -> (Option<usize>, bool) {
    let count = SendMessageW(combo, CB_GETCOUNT, 0, 0);
    if count <= 0 {
        return (None, false);
    }
    let mut items = Vec::with_capacity(count as usize);
    for i in 0..count {
        let len = SendMessageW(combo, CB_GETLBTEXTLEN, i as usize, 0);
        if len > 0 {
            let mut buf = vec![0u16; len as usize + 1];
            let n = SendMessageW(combo, CB_GETLBTEXT, i as usize, buf.as_mut_ptr() as LPARAM);
            items.push(String::from_utf16_lossy(&buf[..n.max(0) as usize]));
        } else {
            items.push(String::new());
        }
    }
    let selected = SendMessageW(combo, CB_GETCURSEL, 0, 0)
        .max(0)
        .min(count - 1) as usize;

    let mut anchor: RECT = std::mem::zeroed();
    if GetWindowRect(combo, &mut anchor) == 0 {
        return (None, false);
    }
    let dpi = theme.dpi;
    let item_h = scale(32, dpi);
    let pad_x = scale(5, dpi);
    let pad_y = scale(5, dpi);
    let gap = scale(4, dpi);
    let max_visible = items.len().clamp(1, 8);
    let target_h = pad_y * 2 + (max_visible as i32) * item_h;
    let anchor_w = (anchor.right - anchor.left).max(scale(80, dpi));

    let mut desired_w = anchor_w;
    let hdc = GetDC(combo);
    if !hdc.is_null() {
        let old_f = SelectObject(hdc, theme.font);
        let extra = pad_x * 2
            + if sites.is_some() {
                scale(31, dpi)
            } else {
                scale(10, dpi)
            }
            + scale(28, dpi)
            + if items.len() > max_visible {
                scale(10, dpi)
            } else {
                0
            };
        for item in &items {
            let wide = to_wide(item);
            let mut sz = SIZE { cx: 0, cy: 0 };
            if GetTextExtentPoint32W(hdc, wide.as_ptr(), (wide.len() - 1) as i32, &mut sz) != 0 {
                desired_w = desired_w.max(sz.cx + extra);
            }
        }
        SelectObject(hdc, old_f);
        ReleaseDC(combo, hdc);
    }
    let popup_w = desired_w.min(anchor_w + scale(72, dpi));

    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let hmon = MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST);
    if !hmon.is_null() {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            work = mi.rcWork;
        }
    }
    let popup_w = popup_w.min((work.right - work.left - scale(16, dpi)).max(anchor_w));
    let mut popup_x = anchor.left;
    if popup_x + popup_w > work.right - scale(8, dpi) {
        popup_x = (work.right - scale(8, dpi) - popup_w).max(work.left + scale(8, dpi));
    }
    let open_upward = anchor.bottom + gap + target_h > work.bottom - scale(8, dpi)
        && anchor.top - gap - target_h >= work.top + scale(8, dpi);
    let target_y = if open_upward {
        anchor.top - gap - target_h
    } else {
        (anchor.bottom + gap).min((work.bottom - scale(8, dpi) - target_h).max(work.top + scale(8, dpi)))
    };

    let scroll_top = if items.len() > max_visible && selected >= max_visible {
        (selected + 1 - max_visible).min(items.len() - max_visible)
    } else {
        0
    };
    let start_h = if animations_enabled {
        ((target_h as f32) * 0.58)
            .round()
            .max((item_h + pad_y * 2) as f32)
            .min(target_h as f32) as i32
    } else {
        target_h
    };
    let slide = if animations_enabled { scale(7, dpi) } else { 0 };
    let init_y = if open_upward {
        (target_y + target_h) - start_h + slide
    } else {
        target_y - slide
    };

    ensure_combo_popup_class();
    let popup_state = Box::new(ComboPopupState {
        items,
        sites,
        sites_offset,
        selected,
        hover: Some(selected),
        scroll_top,
        max_visible,
        item_h,
        pad_x,
        pad_y,
        dpi,
        font: theme.font,
        small_font: theme.small_font,
        card_brush: theme.card_brush,
        text_col: theme.text_col,
        muted_col: theme.muted_col,
        border_col: theme.border_col,
        accent_col: theme.accent_col,
        hover_col: theme.hover_col,
        sel_col: theme.sel_col,
        popup_x,
        target_y,
        popup_w,
        target_h,
        start_h,
        open_upward,
        anim_start: if animations_enabled {
            Some(std::time::Instant::now())
        } else {
            None
        },
        tracking_leave: false,
        chosen: None,
        done: false,
    });
    let popup_ptr: *mut ComboPopupState = Box::into_raw(popup_state);
    let hinst = GetModuleHandleW(null_mut());
    let popup = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        to_wide(COMBO_POPUP_CLASS).as_ptr(),
        null_mut(),
        WS_POPUP,
        popup_x,
        init_y,
        popup_w,
        start_h,
        owner,
        null_mut(),
        hinst,
        popup_ptr as *const _,
    );
    if popup.is_null() {
        drop(Box::from_raw(popup_ptr));
        return (None, false);
    }

    let dark: i32 = i32::from(theme.is_dark);
    let _ = DwmSetWindowAttribute(
        popup,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark as *const _ as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner: u32 = DWMWCP_ROUND as u32;
    let _ = DwmSetWindowAttribute(
        popup,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner as *const _ as *const _,
        std::mem::size_of::<u32>() as u32,
    );
    let border = theme.border_col;
    let _ = DwmSetWindowAttribute(
        popup,
        DWMWA_BORDER_COLOR as u32,
        &border as *const _ as *const _,
        std::mem::size_of::<u32>() as u32,
    );

    if animations_enabled {
        SetLayeredWindowAttributes(popup, 0, 24, LWA_ALPHA);
        ShowWindow(popup, SW_SHOW);
        SetTimer(popup, TIMER_COMBO_POPUP_ANIM, 10, None);
    } else {
        SetLayeredWindowAttributes(popup, 0, 255, LWA_ALPHA);
        ShowWindow(popup, SW_SHOW);
    }

    let mut msg: MSG = std::mem::zeroed();
    loop {
        if (*popup_ptr).done {
            break;
        }
        let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
        if ret <= 0 {
            if ret == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    DestroyWindow(popup);
    let popup_state = Box::from_raw(popup_ptr);
    let chosen = popup_state.chosen;

    let clicked_anchor = if chosen.is_none() {
        let mut cur_pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cur_pt) != 0
            && cur_pt.x >= anchor.left
            && cur_pt.x <= anchor.right
            && cur_pt.y >= anchor.top
            && cur_pt.y <= anchor.bottom
    } else {
        false
    };
    (chosen, clicked_anchor)
}

unsafe fn mk_button(parent: HWND, text: &str, pos: (i32, i32, i32, i32), id: i32) -> HWND {
    let (x, y, w, h) = pos;
    let hinst = GetModuleHandleW(null_mut());
    // 全部按钮走 BS_OWNERDRAW，由父窗口 WM_DRAWITEM 画圆角现代按钮样式。
    let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32);
    CreateWindowExW(
        0,
        to_wide("BUTTON").as_ptr(),
        to_wide(text).as_ptr(),
        style,
        x,
        y,
        w,
        h,
        parent,
        id as isize as HWND,
        hinst,
        null_mut(),
    )
}

/// 深色主题下给原生控件换主题（尽力而为；加载不到 uxtheme 时静默忽略）。
unsafe fn theme_control(state: &SettingsState, hwnd: HWND, class: &str) {
    if let Some(set) = state.set_window_theme {
        if !hwnd.is_null() {
            let class = to_wide(class);
            set(hwnd, class.as_ptr(), null_mut());
        }
    }
}

unsafe fn register_control(
    state: &mut SettingsState,
    ctrl: HWND,
    page: usize,
    small: bool,
    muted: bool,
) -> HWND {
    if !ctrl.is_null() {
        apply_font(ctrl, if small { state.small_font } else { state.font });
        state.controls.push((ctrl, page));
        if muted {
            state.muted.push(ctrl);
        }
    }
    ctrl
}

/// 登记一个圆角边框输入框：`pos` 是外框矩形，并按当前字体高度精确垂直居中 EDIT 子窗口。
unsafe fn register_edit(
    state: &mut SettingsState,
    hwnd: HWND,
    pos: (i32, i32, i32, i32),
    page: usize,
) {
    let (x, y, w, h) = pos;
    if !hwnd.is_null() {
        let line_h = measure_font_line_height(hwnd, state.font, (h - 6).max(12));
        let inner_h = (line_h + scale(2, state.dpi)).clamp(12, (h - 4).max(12));
        let inner_y = y + (h - inner_h) / 2;
        SetWindowPos(
            hwnd,
            null_mut(),
            x + 2,
            inner_y,
            (w - 4).max(1),
            inner_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        state.edits.push((
            hwnd,
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            page,
        ));
    }
}

/// 把按钮登记为自绘（注入子类化以跟踪 hover）并记录它的角色。
unsafe fn register_button(state: &mut SettingsState, hwnd: HWND, kind: ButtonKind) {
    register_button_icon(state, hwnd, kind, None);
}

unsafe fn register_button_icon(
    state: &mut SettingsState,
    hwnd: HWND,
    kind: ButtonKind,
    icon: Option<BtnIcon>,
) {
    if hwnd.is_null() {
        return;
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as *mut SettingsState as isize);
    let old = SetWindowLongPtrW(
        hwnd,
        GWLP_WNDPROC,
        button_subclass_proc as *const () as isize,
    );
    state.button_procs.push((hwnd, old));
    state.buttons.push(OwnerButton {
        hwnd,
        kind,
        icon,
        hover_t: 0.0,
    });
}

unsafe extern "system" fn button_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_MOUSEMOVE => {
            if state.button_hover != Some(hwnd) {
                state.button_hover = Some(hwnd);
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
                if state.animations_enabled {
                    ensure_ui_anim_timer(state);
                } else {
                    for b in &mut state.buttons {
                        let want = if b.hwnd == hwnd { 1.0 } else { 0.0 };
                        if (b.hover_t - want).abs() > 0.001 {
                            b.hover_t = want;
                            InvalidateRect(b.hwnd, null_mut(), 0);
                        }
                    }
                }
            }
        }
        WM_MOUSELEAVE if state.button_hover == Some(hwnd) => {
            state.button_hover = None;
            if state.animations_enabled {
                ensure_ui_anim_timer(state);
            } else if let Some(b) = state.buttons.iter_mut().find(|b| b.hwnd == hwnd) {
                b.hover_t = 0.0;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        _ => {}
    }
    let old = state
        .button_procs
        .iter()
        .find(|(h, _)| *h == hwnd)
        .map(|(_, p)| *p);
    match old {
        Some(p) => {
            let proc = std::mem::transmute::<isize, WNDPROC>(p);
            CallWindowProcW(proc, hwnd, msg, wparam, lparam)
        }
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn dav_draft(state: &SettingsState) -> (dav_sync::Settings, String) {
    let config = dav_sync::Settings {
        url: get_text(state.dav_url).trim().to_owned(),
        username: get_text(state.dav_username).trim().to_owned(),
        minutes: DAV_MINUTES[combo_index(state.dav_minutes)],
    };
    (config, get_text(state.dav_password))
}

unsafe fn refresh_dav_status(label: HWND) {
    let status = dav_sync::status();
    if get_text(label) != status {
        SetWindowTextW(label, to_wide(&status).as_ptr());
    }
}

unsafe fn switch_page(state_ptr: *mut SettingsState, page: usize) {
    let page = page.min(NAV_TITLES.len() - 1);
    let dlg = (*state_ptr).dlg;
    let was_visible = !dlg.is_null() && IsWindowVisible(dlg) != 0;
    let page_changed = (*state_ptr).page != page;
    if was_visible && page_changed {
        start_page_crossfade(state_ptr);
    }
    if was_visible {
        SendMessageW(dlg, WM_SETREDRAW, 0, 0);
    }
    ensure_page_built(state_ptr, page);

    let state = &mut *state_ptr;
    if state.recording_target.is_some() {
        end_recording(state);
    }
    if page_changed {
        set_error(state, "");
        if page == DAV_PAGE {
            refresh_dav_status(state.dav_status);
            SetTimer(dlg, TIMER_DAV_STATUS, 1000, None);
        } else if state.page == DAV_PAGE {
            KillTimer(dlg, TIMER_DAV_STATUS);
        }
    }
    let (_, _, stride) = nav_item_metrics(state.dpi);
    let target_y = (page as i32 * stride) as f32;
    if was_visible && page_changed && state.animations_enabled {
        state.nav_anim_from_y = state.nav_anim_cur_y;
        state.nav_anim_to_y = target_y;
        state.nav_anim_start = Some(std::time::Instant::now());
        state.nav_anim_stretch = 0.0;
        ensure_ui_anim_timer(state);
    } else if !was_visible || !state.animations_enabled {
        state.nav_anim_from_y = target_y;
        state.nav_anim_to_y = target_y;
        state.nav_anim_cur_y = target_y;
        state.nav_anim_start = None;
        state.nav_anim_stretch = 0.0;
    }
    state.page = page;
    if !state.title_label.is_null() {
        SetWindowTextW(state.title_label, to_wide(NAV_TITLES[page]).as_ptr());
    }
    for &(ctrl, ctrl_page) in &state.controls {
        let should_show = ctrl_page == page;
        let is_shown = (GetWindowLongPtrW(ctrl, GWL_STYLE) as u32 & WS_VISIBLE) != 0;
        if is_shown != should_show {
            ShowWindow(ctrl, if should_show { SW_SHOW } else { SW_HIDE });
        }
    }
    if !state.nav_panel.is_null() {
        InvalidateRect(state.nav_panel, null_mut(), 0);
    }
    if was_visible {
        SendMessageW(dlg, WM_SETREDRAW, 1, 0);
        RedrawWindow(
            dlg,
            std::ptr::null(),
            null_mut(),
            RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    } else if !dlg.is_null() {
        InvalidateRect(dlg, null_mut(), 0);
    }
}

/// 按需创建某个分页的控件；已创建或页号越界时直接返回。
unsafe fn site_list_item_from_point(hwnd: HWND, x: i32, y: i32) -> Option<usize> {
    const LB_ITEMFROMPOINT: u32 = 0x01A9;
    let packed = ((y & 0xFFFF) << 16) | (x & 0xFFFF);
    let ret = SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, packed as LPARAM) as u32;
    let idx = (ret & 0xFFFF) as usize;
    let outside = (ret >> 16) != 0;
    if outside {
        None
    } else {
        Some(idx)
    }
}

fn site_card_metrics(dpi: u32) -> (i32, i32, i32) {
    let card_h = scale(54, dpi);
    let gap = scale(6, dpi);
    (card_h + gap, card_h, gap)
}

fn site_card_rect(rc_item: &RECT, dpi: u32) -> RECT {
    let (_, card_h, _) = site_card_metrics(dpi);
    RECT {
        left: rc_item.left + 1,
        top: rc_item.top + 1,
        right: (rc_item.right - 2).max(rc_item.left + 2),
        bottom: (rc_item.top + card_h).max(rc_item.top + 2),
    }
}

fn site_card_action_rects(rc_item: &RECT, dpi: u32) -> (RECT, RECT, RECT) {
    let card = site_card_rect(rc_item, dpi);
    let btn_sz = scale(26, dpi);
    let btn_gap = scale(6, dpi);
    let right_pad = scale(10, dpi);
    let btn_y = card.top + ((card.bottom - card.top) - btn_sz) / 2;
    let del_x = card.right - right_pad - btn_sz;
    let top_x = del_x - btn_gap - btn_sz;
    let edit_x = top_x - btn_gap - btn_sz;
    let mk = |x: i32| RECT {
        left: x,
        top: btn_y,
        right: x + btn_sz,
        bottom: btn_y + btn_sz,
    };
    (mk(edit_x), mk(top_x), mk(del_x))
}

fn pt_in_rect(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn site_card_hit_action(rc_item: &RECT, x: i32, y: i32, dpi: u32) -> Option<SiteCardAction> {
    let (edit_rc, top_rc, del_rc) = site_card_action_rects(rc_item, dpi);
    if pt_in_rect(&edit_rc, x, y) {
        Some(SiteCardAction::Edit)
    } else if pt_in_rect(&top_rc, x, y) {
        Some(SiteCardAction::Top)
    } else if pt_in_rect(&del_rc, x, y) {
        Some(SiteCardAction::Delete)
    } else {
        None
    }
}

fn display_site_url(url: &str) -> String {
    let s = url.trim();
    let lower = s.to_ascii_lowercase();
    let stripped = if lower.starts_with("https://") {
        &s[8..]
    } else if lower.starts_with("http://") {
        &s[7..]
    } else {
        s
    };
    stripped.strip_suffix('/').unwrap_or(stripped).to_string()
}

unsafe fn invalidate_site_row(hwnd: HWND, row: Option<usize>) {
    let Some(idx) = row else {
        return;
    };
    let mut rc: RECT = std::mem::zeroed();
    if SendMessageW(hwnd, LB_GETITEMRECT, idx, &mut rc as *mut RECT as LPARAM) >= 0 {
        InvalidateRect(hwnd, &rc, 0);
    }
}

unsafe fn draw_card_action_icon(
    g: *mut GpGraphics,
    action: SiteCardAction,
    rc: &RECT,
    dpi: u32,
    colorref: u32,
) {
    let pen_w = 1.25 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(colorref), pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let icon_sz = scale(13, dpi) as f32;
    let ox = rc.left as f32 + ((rc.right - rc.left) as f32 - icon_sz) * 0.5;
    let oy = rc.top as f32 + ((rc.bottom - rc.top) as f32 - icon_sz) * 0.5;
    let u = icon_sz / 14.0;
    let px = |vx: f32| ox + vx * u;
    let py = |vy: f32| oy + vy * u;
    match action {
        SiteCardAction::Edit => {
            let body = [
                PointF { X: px(9.8), Y: py(2.1) },
                PointF { X: px(11.9), Y: py(4.2) },
                PointF { X: px(4.6), Y: py(11.5) },
                PointF { X: px(2.0), Y: py(12.0) },
                PointF { X: px(2.5), Y: py(9.4) },
                PointF { X: px(9.8), Y: py(2.1) },
            ];
            GdipDrawLines(g, pen, body.as_ptr(), body.len() as i32);
            GdipDrawLine(g, pen, px(8.4), py(3.5), px(10.5), py(5.6));
        }
        SiteCardAction::Top => {
            GdipDrawLine(g, pen, px(3.0), py(2.6), px(11.0), py(2.6));
            GdipDrawLine(g, pen, px(7.0), py(11.8), px(7.0), py(5.2));
            let arrow = [
                PointF { X: px(3.8), Y: py(8.0) },
                PointF { X: px(7.0), Y: py(4.8) },
                PointF { X: px(10.2), Y: py(8.0) },
            ];
            GdipDrawLines(g, pen, arrow.as_ptr(), arrow.len() as i32);
        }
        SiteCardAction::Delete => {
            GdipDrawLine(g, pen, px(2.4), py(3.8), px(11.6), py(3.8));
            GdipDrawLine(g, pen, px(5.1), py(3.8), px(5.1), py(2.2));
            GdipDrawLine(g, pen, px(5.1), py(2.2), px(8.9), py(2.2));
            GdipDrawLine(g, pen, px(8.9), py(2.2), px(8.9), py(3.8));
            let bin = [
                PointF { X: px(3.6), Y: py(3.8) },
                PointF { X: px(4.2), Y: py(11.8) },
                PointF { X: px(9.8), Y: py(11.8) },
                PointF { X: px(10.4), Y: py(3.8) },
            ];
            GdipDrawLines(g, pen, bin.as_ptr(), bin.len() as i32);
            GdipDrawLine(g, pen, px(5.9), py(6.0), px(5.9), py(9.7));
            GdipDrawLine(g, pen, px(8.1), py(6.0), px(8.1), py(9.7));
        }
    }
    GdipDeletePen(pen);
}

unsafe fn paint_site_card_item(state: &SettingsState, dis: &DRAWITEMSTRUCT) {
    let idx = dis.itemID as usize;
    let rc = dis.rcItem;
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let target_dc = dis.hDC;

    let mem_dc = CreateCompatibleDC(target_dc);
    let bmp = CreateCompatibleBitmap(target_dc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local_rc, state.card_brush);

    if let Some(site) = state.sites_draft.get(idx) {
        let dpi = state.dpi;
        let selected = (dis.itemState & ODS_SELECTED) != 0;
        let hovered = state.site_hover_row == Some(idx);
        let is_drag_src = state.site_drag_active && state.site_drag_from == Some(idx);
        let flash_t = if state.site_flash_row == Some(idx) {
            state.site_flash_t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let card = site_card_rect(&local_rc, dpi);
        let card_r = scale(8, dpi) as f32;

        let flash_bg = if state.is_dark {
            rgb(40, 60, 96)
        } else {
            rgb(228, 239, 255)
        };
        let flash_border = if state.is_dark {
            rgb(104, 158, 255)
        } else {
            rgb(64, 122, 235)
        };
        let base_bg = if is_drag_src {
            blend_color(state.card_col, state.bg_col, 0.65)
        } else if selected {
            blend_color(state.card_col, state.sel_col, if state.is_dark { 0.45 } else { 0.55 })
        } else if hovered {
            blend_color(state.card_col, state.hover_col, if state.is_dark { 0.55 } else { 0.65 })
        } else {
            state.card_col
        };
        let card_bg = if flash_t > 0.001 {
            blend_color(base_bg, flash_bg, flash_t * 0.85)
        } else {
            base_bg
        };
        let base_border = if is_drag_src {
            blend_color(state.border_col, state.muted_col, 0.25)
        } else if selected {
            state.accent_col
        } else {
            state.border_col
        };
        let border_col = if flash_t > 0.001 {
            blend_color(base_border, flash_border, flash_t)
        } else {
            base_border
        };
        let border_w = if selected || flash_t > 0.05 {
            1.25 * (dpi as f32 / 96.0)
        } else {
            1.0
        };

        let (edit_rc, top_rc, del_rc) = site_card_action_rects(&local_rc, dpi);
        let text_left_min = card.left + scale(120, dpi);
        // 阶段 0：预测量胶囊文字宽度（避免在 GpGraphics 存活期调用 GDI GetTextExtentPoint32W）
        let pre_hk: Option<(Vec<u16>, i32)> = site.hotkey.as_ref().map(|hk| {
            let hk_w = to_wide(&hk.display);
            let mut sz: SIZE = std::mem::zeroed();
            let old_f = SelectObject(mem_dc, state.small_font);
            GetTextExtentPoint32W(mem_dc, hk_w.as_ptr(), (hk_w.len() - 1) as i32, &mut sz);
            SelectObject(mem_dc, old_f);
            (hk_w, sz.cx + scale(14, dpi))
        });
        let pre_nofocus: Option<(Vec<u16>, i32)> = (!site.auto_focus).then(|| {
            let badge_w = to_wide("不聚焦");
            let mut sz: SIZE = std::mem::zeroed();
            let old_f = SelectObject(mem_dc, state.small_font);
            GetTextExtentPoint32W(
                mem_dc,
                badge_w.as_ptr(),
                (badge_w.len() - 1) as i32,
                &mut sz,
            );
            SelectObject(mem_dc, old_f);
            (badge_w, sz.cx + scale(12, dpi))
        });

        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeHighQuality);

            // 卡片底色与圆角描边
            let cw = (card.right - card.left) as f32;
            let ch = (card.bottom - card.top) as f32;
            let mut card_path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut card_path) == 0 && !card_path.is_null() {
                add_round_rect_path(card_path, card.left as f32, card.top as f32, cw, ch, card_r);
                let mut bg_fill: *mut GpSolidFill = null_mut();
                if GdipCreateSolidFill(colorref_to_argb(card_bg), &mut bg_fill) == 0
                    && !bg_fill.is_null()
                {
                    GdipFillPath(g, bg_fill as *mut GpBrush, card_path);
                    GdipDeleteBrush(bg_fill as *mut GpBrush);
                }
                let mut bpen: *mut GpPen = null_mut();
                if GdipCreatePen1(colorref_to_argb(border_col), border_w, UnitPixel, &mut bpen) == 0
                    && !bpen.is_null()
                {
                    GdipDrawPath(g, bpen, card_path);
                    GdipDeletePen(bpen);
                }
                GdipDeletePath(card_path);
            }

            // 左侧 6 点拖拽把手（2×3）
            let dot_col = blend_color(state.muted_col, card_bg, 0.35);
            let mut dot_fill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(dot_col), &mut dot_fill) == 0
                && !dot_fill.is_null()
            {
                let dot_d = (2.3 * (dpi as f32 / 96.0)).max(2.0);
                let col_gap = 4.6 * (dpi as f32 / 96.0);
                let row_gap = 5.0 * (dpi as f32 / 96.0);
                let gx0 = card.left as f32 + scale(12, dpi) as f32 - col_gap * 0.5 - dot_d * 0.5;
                let gy_mid = card.top as f32 + ch * 0.5;
                for r in [-1.0f32, 0.0, 1.0] {
                    for c in [0.0f32, 1.0] {
                        let dx = gx0 + c * col_gap;
                        let dy = gy_mid + r * row_gap - dot_d * 0.5;
                        GdipFillEllipse(g, dot_fill as *mut GpBrush, dx, dy, dot_d, dot_d);
                    }
                }
                GdipDeleteBrush(dot_fill as *mut GpBrush);
            }

            let mut card_initial: Option<(RECT, char)> = None;
            // 站点真实图标 / 自定义 Favicon / 彩色首字母徽章（22×22 DIP）
            let icon_sz = scale(22, dpi);
            let icon_x = card.left + scale(28, dpi);
            let icon_y = card.top + (card.bottom - card.top - icon_sz) / 2;
            let icon_rc = RECT {
                left: icon_x,
                top: icon_y,
                right: icon_x + icon_sz,
                bottom: icon_y + icon_sz,
            };
            if let Some(ch) = crate::tab_switcher::draw_site_icon_badge_gp(g, site, &icon_rc) {
                card_initial = Some((icon_rc, ch));
            }

            // 右侧 3 个行内操作按钮
            let can_top = idx > 0;
            let can_del = state.sites_draft.len() > 1;
            let btn_r = scale(6, dpi) as f32;
            for (action, brc, enabled) in [
                (SiteCardAction::Edit, edit_rc, true),
                (SiteCardAction::Top, top_rc, can_top),
                (SiteCardAction::Delete, del_rc, can_del),
            ] {
                let btn_hover = enabled && hovered && state.site_hover_btn == Some(action);
                if btn_hover {
                    let (hbg, hborder) = if action == SiteCardAction::Delete {
                        (
                            blend_color(
                                card_bg,
                                state.error_col,
                                if state.is_dark { 0.22 } else { 0.12 },
                            ),
                            state.error_col,
                        )
                    } else {
                        (state.hover_col, state.border_col)
                    };
                    let mut bp: *mut GpPath = null_mut();
                    if GdipCreatePath(FillModeAlternate, &mut bp) == 0 && !bp.is_null() {
                        add_round_rect_path(
                            bp,
                            brc.left as f32,
                            brc.top as f32,
                            (brc.right - brc.left) as f32,
                            (brc.bottom - brc.top) as f32,
                            btn_r,
                        );
                        let mut bf: *mut GpSolidFill = null_mut();
                        if GdipCreateSolidFill(colorref_to_argb(hbg), &mut bf) == 0
                            && !bf.is_null()
                        {
                            GdipFillPath(g, bf as *mut GpBrush, bp);
                            GdipDeleteBrush(bf as *mut GpBrush);
                        }
                        let mut bpen: *mut GpPen = null_mut();
                        if GdipCreatePen1(colorref_to_argb(hborder), 1.0, UnitPixel, &mut bpen) == 0
                            && !bpen.is_null()
                        {
                            GdipDrawPath(g, bpen, bp);
                            GdipDeletePen(bpen);
                        }
                        GdipDeletePath(bp);
                    }
                }
                let icon_col = if !enabled {
                    blend_color(state.muted_col, card_bg, 0.6)
                } else if btn_hover && action == SiteCardAction::Delete {
                    state.error_col
                } else if btn_hover {
                    state.text_col
                } else {
                    state.muted_col
                };
                draw_card_action_icon(g, action, &brc, dpi, icon_col);
            }

            // 快捷键胶囊 kbd 与「不聚焦」徽章：先仅用 GDI+ 画底色和边框，释放 GpGraphics 后再用 GDI DrawTextW 画文字
            let mut text_right = edit_rc.left - scale(10, dpi);
            let mut pill_anchor_right = edit_rc.left - scale(8, dpi);
            let mut hk_draw: Option<(RECT, Vec<u16>)> = None;
            let mut nofocus_draw: Option<(RECT, Vec<u16>)> = None;
            if let Some((hk_w, pill_w)) = pre_hk {
                let pill_h = scale(22, dpi);
                let pill_right = pill_anchor_right;
                let pill_left = pill_right - pill_w;
                let pill_top = card.top + (card.bottom - card.top - pill_h) / 2;
                if pill_left > text_left_min {
                    let mut kp: *mut GpPath = null_mut();
                    if GdipCreatePath(FillModeAlternate, &mut kp) == 0 && !kp.is_null() {
                        add_round_rect_path(
                            kp,
                            pill_left as f32,
                            pill_top as f32,
                            pill_w as f32,
                            pill_h as f32,
                            scale(5, dpi) as f32,
                        );
                        let mut kf: *mut GpSolidFill = null_mut();
                        if GdipCreateSolidFill(colorref_to_argb(state.hover_col), &mut kf) == 0
                            && !kf.is_null()
                        {
                            GdipFillPath(g, kf as *mut GpBrush, kp);
                            GdipDeleteBrush(kf as *mut GpBrush);
                        }
                        let mut kpen: *mut GpPen = null_mut();
                        if GdipCreatePen1(
                            colorref_to_argb(state.border_col),
                            1.0,
                            UnitPixel,
                            &mut kpen,
                        ) == 0
                            && !kpen.is_null()
                        {
                            GdipDrawPath(g, kpen, kp);
                            GdipDeletePen(kpen);
                        }
                        GdipDeletePath(kp);
                    }
                    hk_draw = Some((
                        RECT {
                            left: pill_left,
                            top: pill_top,
                            right: pill_right,
                            bottom: pill_top + pill_h,
                        },
                        hk_w,
                    ));
                    pill_anchor_right = pill_left - scale(6, dpi);
                    text_right = pill_left - scale(10, dpi);
                }
            }

            if let Some((badge_w, pill_w)) = pre_nofocus {
                let pill_h = scale(22, dpi);
                let pill_right = pill_anchor_right;
                let pill_left = pill_right - pill_w;
                let pill_top = card.top + (card.bottom - card.top - pill_h) / 2;
                if pill_left > text_left_min {
                    let mut bp: *mut GpPath = null_mut();
                    if GdipCreatePath(FillModeAlternate, &mut bp) == 0 && !bp.is_null() {
                        add_round_rect_path(
                            bp,
                            pill_left as f32,
                            pill_top as f32,
                            pill_w as f32,
                            pill_h as f32,
                            scale(5, dpi) as f32,
                        );
                        let mut bf: *mut GpSolidFill = null_mut();
                        if GdipCreateSolidFill(colorref_to_argb(state.hover_col), &mut bf) == 0
                            && !bf.is_null()
                        {
                            GdipFillPath(g, bf as *mut GpBrush, bp);
                            GdipDeleteBrush(bf as *mut GpBrush);
                        }
                        let mut bpen: *mut GpPen = null_mut();
                        if GdipCreatePen1(
                            colorref_to_argb(state.border_col),
                            1.0,
                            UnitPixel,
                            &mut bpen,
                        ) == 0
                            && !bpen.is_null()
                        {
                            GdipDrawPath(g, bpen, bp);
                            GdipDeletePen(bpen);
                        }
                        GdipDeletePath(bp);
                    }
                    nofocus_draw = Some((
                        RECT {
                            left: pill_left,
                            top: pill_top,
                            right: pill_right,
                            bottom: pill_top + pill_h,
                        },
                        badge_w,
                    ));
                    text_right = pill_left - scale(10, dpi);
                }
            }

            GdipDeleteGraphics(g);

            // 统一在释放 GpGraphics 后使用原生 GDI 绘制文字，避免 GDI+/GDI 混绘未定义行为
            if let Some((irc, ch)) = card_initial {
                crate::tab_switcher::draw_site_initial_text(mem_dc, &irc, ch, state.small_font);
            }
            if hk_draw.is_some() || nofocus_draw.is_some() {
                SetBkMode(mem_dc, TRANSPARENT as i32);
                let old_font = SelectObject(mem_dc, state.small_font);
                if let Some((mut krc, mut hk_mut)) = hk_draw {
                    SetTextColor(mem_dc, state.text_col);
                    DrawTextW(
                        mem_dc,
                        hk_mut.as_mut_ptr(),
                        -1,
                        &mut krc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
                if let Some((mut brc, mut bm)) = nofocus_draw {
                    SetTextColor(mem_dc, state.muted_col);
                    DrawTextW(
                        mem_dc,
                        bm.as_mut_ptr(),
                        -1,
                        &mut brc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
                SelectObject(mem_dc, old_font);
            }

            // 双行文本：上行站点名，下行精简 URL
            let text_left = card.left + scale(60, dpi);
            if text_right > text_left {
                SetBkMode(mem_dc, TRANSPARENT as i32);
                let top_line_y = card.top + scale(8, dpi);
                let name_h = scale(20, dpi);
                let url_h = scale(17, dpi);
                let mut name_rc = RECT {
                    left: text_left,
                    top: top_line_y,
                    right: text_right,
                    bottom: top_line_y + name_h,
                };
                let mut name_w = to_wide(&site.name);
                let old_font = SelectObject(mem_dc, state.bold_font);
                SetTextColor(mem_dc, state.text_col);
                DrawTextW(
                    mem_dc,
                    name_w.as_mut_ptr(),
                    -1,
                    &mut name_rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );

                let url_text = display_site_url(&site.url);
                let mut url_rc = RECT {
                    left: text_left,
                    top: top_line_y + name_h + scale(1, dpi),
                    right: text_right,
                    bottom: top_line_y + name_h + scale(1, dpi) + url_h,
                };
                let mut url_w = to_wide(&url_text);
                SelectObject(mem_dc, state.small_font);
                SetTextColor(mem_dc, state.muted_col);
                DrawTextW(
                    mem_dc,
                    url_w.as_mut_ptr(),
                    -1,
                    &mut url_rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                SelectObject(mem_dc, old_font);
            }
        }
    }

    BitBlt(target_dc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe fn site_list_draw_drop_indicator(hwnd: HWND, state: &SettingsState) {
    if !state.site_drag_active {
        return;
    }
    let (Some(from), Some(slot)) = (state.site_drag_from, state.site_drag_target) else {
        return;
    };
    if slot == from || slot == from + 1 {
        return;
    }
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let (item_h, _, gap) = site_card_metrics(state.dpi);
    let top_idx = SendMessageW(hwnd, LB_GETTOPINDEX, 0, 0).max(0) as isize;
    let raw_y = ((slot as isize - top_idx) * item_h as isize) as i32;
    let dot_d = scale(6, state.dpi).max(5) as f32;
    let y = (raw_y - gap / 2).clamp(
        (dot_d * 0.5).ceil() as i32,
        (rc.bottom - (dot_d * 0.5).ceil() as i32).max(2),
    ) as f32;
    let hdc = GetDC(hwnd);
    if hdc.is_null() {
        return;
    }
    let line_col = if state.is_dark {
        rgb(104, 158, 255)
    } else {
        rgb(52, 110, 230)
    };
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        let x1 = (rc.left + scale(6, state.dpi)) as f32;
        let x2 = (rc.right - scale(6, state.dpi)).max(rc.left + scale(12, state.dpi)) as f32;
        let pen_w = (2.2 * (state.dpi as f32 / 96.0)).max(2.0);
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(colorref_to_argb(line_col), pen_w, UnitPixel, &mut pen) == 0
            && !pen.is_null()
        {
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipDrawLine(g, pen, x1 + dot_d * 0.5, y, x2 - dot_d * 0.5, y);
            GdipDeletePen(pen);
        }
        let mut fill: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(colorref_to_argb(line_col), &mut fill) == 0 && !fill.is_null() {
            GdipFillEllipse(g, fill as *mut GpBrush, x1, y - dot_d * 0.5, dot_d, dot_d);
            GdipFillEllipse(
                g,
                fill as *mut GpBrush,
                x2 - dot_d,
                y - dot_d * 0.5,
                dot_d,
                dot_d,
            );
            GdipDeleteBrush(fill as *mut GpBrush);
        }
        GdipDeleteGraphics(g);
    }
    ReleaseDC(hwnd, hdc);
}

unsafe extern "system" fn site_list_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const MK_LBUTTON: usize = 0x0001;
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let old_proc = (*state_ptr).site_list_old_proc;
    let call_old = |m: u32, wp: WPARAM, lp: LPARAM| -> LRESULT {
        if old_proc != 0 {
            let proc = std::mem::transmute::<isize, WNDPROC>(old_proc);
            CallWindowProcW(proc, hwnd, m, wp, lp)
        } else {
            DefWindowProcW(hwnd, m, wp, lp)
        }
    };

    match msg {
        WM_GETDLGCODE if (*state_ptr).site_drag_active => DLGC_WANTALLKEYS as LRESULT,
        WM_LBUTTONDBLCLK => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let len = (*state_ptr).sites_draft.len();
            let dpi = (*state_ptr).dpi;
            {
                let state = &mut *state_ptr;
                state.site_drag_from = None;
                state.site_drag_target = None;
                state.site_drag_active = false;
            }
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            if let Some(idx) = site_list_item_from_point(hwnd, x, y).filter(|&i| i < len) {
                let mut item_rc: RECT = std::mem::zeroed();
                if SendMessageW(hwnd, LB_GETITEMRECT, idx, &mut item_rc as *mut RECT as LPARAM) >= 0
                    && site_card_hit_action(&item_rc, x, y, dpi).is_some()
                {
                    return 0;
                }
            }
            call_old(msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let len = (*state_ptr).sites_draft.len();
            let dpi = (*state_ptr).dpi;
            let hit = site_list_item_from_point(hwnd, x, y).filter(|&i| i < len);
            if let Some(idx) = hit {
                let mut item_rc: RECT = std::mem::zeroed();
                if SendMessageW(hwnd, LB_GETITEMRECT, idx, &mut item_rc as *mut RECT as LPARAM) >= 0 {
                    if let Some(action) = site_card_hit_action(&item_rc, x, y, dpi) {
                        {
                            let state = &mut *state_ptr;
                            state.site_drag_from = None;
                            state.site_drag_target = None;
                            state.site_drag_active = false;
                        }
                        if GetCapture() == hwnd {
                            ReleaseCapture();
                        }
                        SetFocus(hwnd);
                        SendMessageW(hwnd, LB_SETCURSEL, idx, 0);
                        match action {
                            SiteCardAction::Edit => {
                                let dlg = GetParent(hwnd);
                                handle_site_dialog_action(dlg, state_ptr, Some(idx));
                            }
                            SiteCardAction::Top => {
                                if idx > 0 {
                                    {
                                        let state = &mut *state_ptr;
                                        let item = state.sites_draft.remove(idx);
                                        state.sites_draft.insert(0, item);
                                    }
                                    refresh_sites_list(state_ptr, Some(0));
                                    sync_screenshot_target_combo(state_ptr, None);
                                    trigger_site_flash(&mut *state_ptr, 0);
                                }
                            }
                            SiteCardAction::Delete => {
                                if len > 1 {
                                    let next_sel = {
                                        let state = &mut *state_ptr;
                                        state.sites_draft.remove(idx);
                                        idx.min(state.sites_draft.len() - 1)
                                    };
                                    refresh_sites_list(state_ptr, Some(next_sel));
                                    sync_screenshot_target_combo(state_ptr, None);
                                }
                            }
                        }
                        return 0;
                    }
                }
            }
            if len > 1 {
                if let Some(idx) = hit {
                    SetFocus(hwnd);
                    SendMessageW(hwnd, LB_SETCURSEL, idx, 0);
                    {
                        let state = &mut *state_ptr;
                        state.site_drag_from = Some(idx);
                        state.site_drag_start_y = y;
                        state.site_drag_target = None;
                        state.site_drag_active = false;
                    }
                    if GetCapture() != hwnd {
                        SetCapture(hwnd);
                    }
                    return 0;
                }
            }
            {
                let state = &mut *state_ptr;
                state.site_drag_from = None;
                state.site_drag_target = None;
                state.site_drag_active = false;
            }
            call_old(msg, wparam, lparam)
        }
        WM_SETCURSOR => {
            let state = &*state_ptr;
            if state.site_drag_active {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                return 1;
            }
            if let (Some(row), Some(btn)) = (state.site_hover_row, state.site_hover_btn) {
                let enabled = match btn {
                    SiteCardAction::Edit => true,
                    SiteCardAction::Top => row > 0,
                    SiteCardAction::Delete => state.sites_draft.len() > 1,
                };
                if enabled {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            1
        }
        WM_MOUSEMOVE => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let state = &mut *state_ptr;
            if state.site_drag_from.is_some() && (wparam & MK_LBUTTON) != 0 {
                if !state.site_drag_active && (y - state.site_drag_start_y).abs() >= scale(5, state.dpi)
                {
                    state.site_drag_active = true;
                    if GetCapture() != hwnd {
                        SetCapture(hwnd);
                    }
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                }
                if state.site_drag_active {
                    let count = SendMessageW(hwnd, LB_GETCOUNT, 0, 0).max(0) as usize;
                    let item_h = SendMessageW(hwnd, LB_GETITEMHEIGHT, 0, 0).max(1) as i32;
                    let mut rc: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut rc);
                    let mut top_idx = SendMessageW(hwnd, LB_GETTOPINDEX, 0, 0).max(0) as usize;
                    if y < 0 && top_idx > 0 {
                        top_idx -= 1;
                        SendMessageW(hwnd, LB_SETTOPINDEX, top_idx, 0);
                    } else if y > rc.bottom && count > 0 {
                        let visible_rows = (rc.bottom / item_h).max(1) as usize;
                        if top_idx + visible_rows < count {
                            top_idx += 1;
                            SendMessageW(hwnd, LB_SETTOPINDEX, top_idx, 0);
                        }
                    }
                    let rel_y = y.clamp(0, rc.bottom.max(0));
                    let slot = (top_idx + ((rel_y + item_h / 2) / item_h) as usize).min(count);
                    if state.site_drag_target != Some(slot) {
                        state.site_drag_target = Some(slot);
                        InvalidateRect(hwnd, null_mut(), 1);
                        UpdateWindow(hwnd);
                    }
                    return 0;
                }
            }
            if !state.site_tracking_leave {
                state.site_tracking_leave = true;
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
            }
            let len = state.sites_draft.len();
            let new_row = site_list_item_from_point(hwnd, x, y).filter(|&i| i < len);
            let new_btn = if let Some(idx) = new_row {
                let mut item_rc: RECT = std::mem::zeroed();
                if SendMessageW(hwnd, LB_GETITEMRECT, idx, &mut item_rc as *mut RECT as LPARAM) >= 0 {
                    site_card_hit_action(&item_rc, x, y, state.dpi)
                } else {
                    None
                }
            } else {
                None
            };
            let old_row = state.site_hover_row;
            let old_btn = state.site_hover_btn;
            if old_row != new_row || old_btn != new_btn {
                state.site_hover_row = new_row;
                state.site_hover_btn = new_btn;
                invalidate_site_row(hwnd, old_row);
                if new_row != old_row {
                    invalidate_site_row(hwnd, new_row);
                }
            }
            call_old(msg, wparam, lparam)
        }
        WM_MOUSELEAVE => {
            let old_row = {
                let state = &mut *state_ptr;
                state.site_tracking_leave = false;
                state.site_hover_btn = None;
                state.site_hover_row.take()
            };
            invalidate_site_row(hwnd, old_row);
            0
        }
        WM_LBUTTONUP => {
            let (had_drag_candidate, was_active, from, slot) = {
                let state = &mut *state_ptr;
                let had_drag_candidate = state.site_drag_from.is_some() || state.site_drag_active;
                let was_active = state.site_drag_active;
                let from = state.site_drag_from.take();
                let slot = state.site_drag_target.take();
                state.site_drag_active = false;
                (had_drag_candidate, was_active, from, slot)
            };
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            if was_active {
                let moved = match (from, slot) {
                    (Some(from), Some(slot)) if slot != from && slot != from + 1 => {
                        let state = &mut *state_ptr;
                        if from < state.sites_draft.len() {
                            let item = state.sites_draft.remove(from);
                            let dst = if slot > from { slot - 1 } else { slot };
                            let dst = dst.min(state.sites_draft.len());
                            state.sites_draft.insert(dst, item);
                            Some(dst)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(dst) = moved {
                    refresh_sites_list(state_ptr, Some(dst));
                    sync_screenshot_target_combo(state_ptr, None);
                    trigger_site_flash(&mut *state_ptr, dst);
                } else {
                    InvalidateRect(hwnd, null_mut(), 1);
                }
                return 0;
            }
            if had_drag_candidate {
                return 0;
            }
            call_old(msg, wparam, lparam)
        }
        WM_KEYDOWN if wparam as u32 == VK_ESCAPE as u32 && (*state_ptr).site_drag_active => {
            {
                let state = &mut *state_ptr;
                state.site_drag_from = None;
                state.site_drag_target = None;
                state.site_drag_active = false;
            }
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            InvalidateRect(hwnd, null_mut(), 1);
            0
        }
        WM_KEYDOWN if wparam as u32 == VK_RETURN as u32 && !(*state_ptr).site_drag_active => {
            let cur = SendMessageW(hwnd, LB_GETCURSEL, 0, 0);
            if cur >= 0 && (cur as usize) < (*state_ptr).sites_draft.len() {
                handle_site_dialog_action(GetParent(hwnd), state_ptr, Some(cur as usize));
            }
            0
        }
        WM_KEYDOWN if wparam as u32 == VK_DELETE as u32 && !(*state_ptr).site_drag_active => {
            let cur = SendMessageW(hwnd, LB_GETCURSEL, 0, 0);
            let len = (*state_ptr).sites_draft.len();
            if len > 1 && cur >= 0 && (cur as usize) < len {
                let idx = cur as usize;
                let next_sel = {
                    let state = &mut *state_ptr;
                    state.sites_draft.remove(idx);
                    idx.min(state.sites_draft.len() - 1)
                };
                refresh_sites_list(state_ptr, Some(next_sel));
                sync_screenshot_target_combo(state_ptr, None);
            }
            0
        }
        WM_CAPTURECHANGED => {
            if (lparam as HWND) == hwnd {
                return 0;
            }
            let was_active = {
                let state = &mut *state_ptr;
                let was_active = state.site_drag_active;
                state.site_drag_from = None;
                state.site_drag_target = None;
                state.site_drag_active = false;
                was_active
            };
            if was_active {
                InvalidateRect(hwnd, null_mut(), 1);
            }
            call_old(msg, wparam, lparam)
        }
        WM_CANCELMODE | WM_RBUTTONDOWN => {
            let was_active = {
                let state = &mut *state_ptr;
                let was_active = state.site_drag_active;
                state.site_drag_from = None;
                state.site_drag_target = None;
                state.site_drag_active = false;
                was_active
            };
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            if was_active {
                InvalidateRect(hwnd, null_mut(), 1);
            }
            call_old(msg, wparam, lparam)
        }
        WM_PAINT => {
            let res = call_old(msg, wparam, lparam);
            site_list_draw_drop_indicator(hwnd, &*state_ptr);
            res
        }
        _ => call_old(msg, wparam, lparam),
    }
}

unsafe fn refresh_sites_list(state_ptr: *mut SettingsState, select_idx: Option<usize>) {
    let state = &mut *state_ptr;
    if state.site_list.is_null() {
        return;
    }
    state.site_hover_row = None;
    state.site_hover_btn = None;
    SendMessageW(state.site_list, LB_RESETCONTENT, 0, 0);
    for site in &state.sites_draft {
        let wide = to_wide(&site.name);
        SendMessageW(
            state.site_list,
            LB_ADDSTRING,
            0,
            wide.as_ptr() as LPARAM,
        );
    }
    if !state.sites_draft.is_empty() {
        let target = select_idx
            .unwrap_or(0)
            .min(state.sites_draft.len() - 1);
        SendMessageW(state.site_list, LB_SETCURSEL, target, 0);
    }
    InvalidateRect(state.site_list, null_mut(), 1);
}

unsafe fn sync_screenshot_target_combo(
    state_ptr: *mut SettingsState,
    renamed: Option<(&str, &str)>,
) {
    let state = &mut *state_ptr;
    if let Some((old_name, new_name)) = renamed {
        if state.screenshot_target_draft == old_name {
            state.screenshot_target_draft = new_name.to_string();
        }
        for prompt in &mut state.screenshot_prompts_draft {
            if prompt.target_site.as_deref() == Some(old_name) {
                prompt.target_site = Some(new_name.to_string());
            }
        }
    }
    if !state.page_built[PAGE_HOTKEYS] || state.screenshot_target_combo.is_null() {
        return;
    }
    let combo = state.screenshot_target_combo;
    let cur_sel = combo_index(combo);
    let mut keep_name = {
        let len = SendMessageW(combo, CB_GETLBTEXTLEN, cur_sel, 0);
        if len >= 0 {
            let mut buf = vec![0u16; len as usize + 1];
            let n = SendMessageW(combo, CB_GETLBTEXT, cur_sel, buf.as_mut_ptr() as LPARAM);
            if n >= 0 {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                state.screenshot_target_draft.clone()
            }
        } else {
            state.screenshot_target_draft.clone()
        }
    };
    if let Some((old_name, new_name)) = renamed {
        if keep_name == old_name {
            keep_name = new_name.to_string();
        }
    }
    SendMessageW(combo, CB_RESETCONTENT, 0, 0);
    for site in &state.sites_draft {
        let wide = to_wide(&site.name);
        SendMessageW(combo, CB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
    }
    let new_sel = state
        .sites_draft
        .iter()
        .position(|s| s.name == keep_name)
        .unwrap_or(0);
    combo_select(combo, new_sel);
}

fn collect_taken_hotkeys(state: &SettingsState, exclude_idx: Option<usize>) -> Vec<(String, HotkeySpec)> {
    let mut taken = Vec::new();
    if let Some(hk) = state.hotkey_draft.clone() {
        taken.push(("显隐面板".to_string(), hk));
    }
    if let Some(hk) = state.screenshot_hotkey_draft.clone() {
        taken.push(("截图发送".to_string(), hk));
    }
    for (idx, site) in state.sites_draft.iter().enumerate() {
        if Some(idx) == exclude_idx {
            continue;
        }
        if let Some(hk) = site.hotkey.clone() {
            taken.push((site.name.clone(), hk));
        }
    }
    taken
}

unsafe fn handle_site_dialog_action(
    hwnd: HWND,
    state_ptr: *mut SettingsState,
    edit_idx: Option<usize>,
) {
    let (title, initial_url, initial_name, initial_hotkey, initial_auto_focus, taken, dpi, theme) = {
        let state = &mut *state_ptr;
        end_recording(state);
        let theme = if state.is_dark {
            Theme::Dark
        } else {
            Theme::Light
        };
        let (title, url, name, hk, af) = match edit_idx {
            Some(idx) => {
                let Some(site) = state.sites_draft.get(idx) else {
                    return;
                };
                (
                    "编辑网址",
                    site.url.clone(),
                    site.name.clone(),
                    site.hotkey.clone(),
                    site.auto_focus,
                )
            }
            None => ("新增网址", String::new(), String::new(), None, true),
        };
        (
            title,
            url,
            name,
            hk,
            af,
            collect_taken_hotkeys(state, edit_idx),
            state.dpi,
            theme,
        )
    };
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let pop_w = scale(390, dpi);
    let pop_h = scale(304, dpi);
    let anchor_x = wr.left + ((wr.right - wr.left) - pop_w) / 2;
    let anchor_y = wr.top + ((wr.bottom - wr.top) - pop_h) / 2;
    let validate_ptr = (*state_ptr).validate.as_mut() as *mut dyn FnMut(&HotkeySpec) -> bool;
    let validator = move |hk: &HotkeySpec| unsafe { (*validate_ptr)(hk) };

    EnableWindow(hwnd, 0);
    let edited = crate::dialog::show_site_dialog(
        title,
        &initial_url,
        &initial_name,
        initial_hotkey.as_ref(),
        initial_auto_focus,
        &taken,
        Box::new(validator),
        anchor_x,
        anchor_y,
        dpi,
        theme,
    );
    EnableWindow(hwnd, 1);

    if let Some(res) = edited {
        let (target_sel, renamed) = {
            let state = &mut *state_ptr;
            match edit_idx {
                Some(idx) if idx < state.sites_draft.len() => {
                    let old_name = state.sites_draft[idx].name.clone();
                    let new_name = res.name.clone();
                    state.sites_draft[idx] = SiteEntry {
                        name: res.name,
                        url: res.url,
                        hotkey: res.hotkey,
                        auto_focus: res.auto_focus,
                    };
                    let renamed = (old_name != new_name).then_some((old_name, new_name));
                    (Some(idx), renamed)
                }
                _ => {
                    state.sites_draft.push(SiteEntry {
                        name: res.name,
                        url: res.url,
                        hotkey: res.hotkey,
                        auto_focus: res.auto_focus,
                    });
                    (Some(state.sites_draft.len() - 1), None)
                }
            }
        };
        refresh_sites_list(state_ptr, target_sel);
        if let Some((old_name, new_name)) = renamed.as_ref() {
            sync_screenshot_target_combo(state_ptr, Some((old_name.as_str(), new_name.as_str())));
        } else {
            sync_screenshot_target_combo(state_ptr, None);
        }
    }
    force_foreground_window(hwnd);
}

unsafe fn ensure_page_built(state_ptr: *mut SettingsState, page: usize) {
    if page >= NAV_TITLES.len() || (*state_ptr).page_built[page] {
        return;
    }
    let Some(cfg) = (*state_ptr).cfg_snapshot.clone() else {
        return;
    };
    let PageLayout {
        content_x,
        content_w,
        label_h,
        ctrl_h,
        btn_h,
        y0,
        unit_gap,
    } = (*state_ptr).layout;
    let dpi = (*state_ptr).dpi;
    let dlg = (*state_ptr).dlg;
    let hinst = GetModuleHandleW(null_mut());
    let box_class = to_wide(BOX_CLASS);
    let hot_zone = (*state_ptr).hot_zone;
    let orig_height_pct = (*state_ptr).orig_height_pct;
    let initial_autostart = (*state_ptr).initial_autostart;
    let st = &mut *state_ptr;
    if page == PAGE_APPEARANCE {
        // ---------- 分页：外观与触发（合并原外观布局 + 触发动画） ----------
        let p1 = PAGE_APPEARANCE;
        let pad_x = scale(14, dpi);
        let row = scale(40, dpi);
        let card_gap = scale(28, dpi);
        let inner_l = content_x + pad_x;
        let inner_r = content_x + content_w - pad_x;
        let seg_h = scale(28, dpi);
        let lbl_w = scale(88, dpi);
        let compact_w = scale(58, dpi);
        let ms_w = scale(22, dpi);
        let unit_sp = scale(6, dpi);
        let hint_gap = scale(12, dpi);

        // 卡片 1：外观与布局（4 行：主题 / 面板尺寸 / 水平位置 / 顶栏高度）
        let c1_top = st.card.top + scale(82, dpi);
        let c1_bot = c1_top + row * 4;
        st.section_cards.push(SectionCard {
            page: p1,
            title: "外观与布局".to_string(),
            rect: RECT {
                left: content_x,
                top: c1_top,
                right: content_x + content_w,
                bottom: c1_bot,
            },
            dividers: vec![c1_top + row, c1_top + row * 2, c1_top + row * 3],
        });

        // Row 0: 主题
        let r0 = c1_top;
        add_static_label(
            st,
            p1,
            "主题",
            (inner_l, r0 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );
        let theme_seg_w = scale(252, dpi);
        let theme_seg = mk_seg(
            st,
            (
                inner_r - theme_seg_w,
                r0 + (row - seg_h) / 2,
                theme_seg_w,
                seg_h,
            ),
            vec![
                SegItem {
                    label: "浅色".to_string(),
                    icon: Some(SegIcon::Sun),
                },
                SegItem {
                    label: "深色".to_string(),
                    icon: Some(SegIcon::Moon),
                },
                SegItem {
                    label: "跟随系统".to_string(),
                    icon: Some(SegIcon::Monitor),
                },
            ],
            match cfg.theme_pref {
                ThemePref::Light => 0,
                ThemePref::Dark => 1,
                ThemePref::System => 2,
            },
        );
        register_control(st, theme_seg, p1, false, false);
        st.theme_seg = theme_seg;

        // Row 1: 面板尺寸（宽度下拉 + 高度输入）
        let r1 = c1_top + row;
        add_static_label(
            st,
            p1,
            "面板尺寸",
            (inner_l, r1 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );

        let pct_w = scale(16, dpi);
        let h_edit_w = scale(54, dpi);
        let short_lbl_w = scale(16, dpi);
        let pair_gap = scale(16, dpi);
        let sub_gap = scale(6, dpi);

        let pct_x = inner_r - pct_w;
        let h_edit_x = pct_x - unit_sp - h_edit_w;
        let h_tag_x = h_edit_x - sub_gap - short_lbl_w;

        let width_combo_w = scale(124, dpi);
        let w_combo_x = h_tag_x - pair_gap - width_combo_w;
        let w_tag_x = w_combo_x - sub_gap - short_lbl_w;

        add_static_label(
            st,
            p1,
            "宽",
            (w_tag_x, r1 + (row - label_h) / 2, short_lbl_w, label_h),
            true,
            true,
            true,
        );

        let mut width_items: Vec<Dimension> = Vec::new();
        let mut width_labels: Vec<String> = Vec::new();
        for (pct, label) in [
            (24, "24%"),
            (35, "35%"),
            (50, "50%"),
            (55, "55%"),
            (60, "60%"),
            (75, "75%"),
            (100, "100% (全屏)"),
        ] {
            width_items.push(if pct >= 100 {
                Dimension::Full
            } else {
                Dimension::Percent(pct as f32)
            });
            width_labels.push(label.to_string());
        }
        let mut width_sel = width_items.iter().position(|&d| d == cfg.width);
        if width_sel.is_none() {
            let label = match cfg.width {
                Dimension::Pixels(px) => format!("{px} px（当前）"),
                other => format!("{}（当前）", format_dimension(other)),
            };
            width_items.push(cfg.width);
            width_labels.push(label);
            width_sel = Some(width_items.len() - 1);
        }
        let width_label_refs: Vec<&str> = width_labels.iter().map(|s| s.as_str()).collect();
        let width_combo = mk_dropdown(
            st,
            (w_combo_x, r1 + (row - ctrl_h) / 2, width_combo_w, ctrl_h),
            &width_label_refs,
            false,
        );
        combo_select(width_combo, width_sel.unwrap_or(0));
        register_control(st, width_combo, p1, false, false);
        st.width_combo = width_combo;
        st.width_items = width_items;

        add_static_label(
            st,
            p1,
            "高",
            (h_tag_x, r1 + (row - label_h) / 2, short_lbl_w, label_h),
            true,
            true,
            true,
        );
        let height_pos = (h_edit_x, r1 + (row - ctrl_h) / 2, h_edit_w, ctrl_h);
        let height_edit = mk_edit(dlg, &orig_height_pct.to_string(), height_pos, true, dpi);
        register_edit(st, height_edit, height_pos, p1);
        register_control(st, height_edit, p1, false, false);
        st.height_edit = height_edit;
        add_static_label(
            st,
            p1,
            "%",
            (pct_x, r1 + (row - label_h) / 2, pct_w, label_h),
            true,
            true,
            true,
        );

        // Row 2: 水平位置（预设走分段胶囊；自定义非预设值回退圆角下拉框不丢配置）
        let r2 = c1_top + row * 2;
        add_static_label(
            st,
            p1,
            "水平位置",
            (inner_l, r2 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );
        let preset_pos = [
            HorizontalPos::Left,
            HorizontalPos::Center,
            HorizontalPos::Right,
        ];
        if let Some(sel) = preset_pos.iter().position(|&p| p == cfg.pos_x) {
            let pos_seg_w = scale(204, dpi);
            let pos_seg = mk_seg(
                st,
                (
                    inner_r - pos_seg_w,
                    r2 + (row - seg_h) / 2,
                    pos_seg_w,
                    seg_h,
                ),
                vec![
                    SegItem {
                        label: "居左".to_string(),
                        icon: None,
                    },
                    SegItem {
                        label: "居中".to_string(),
                        icon: None,
                    },
                    SegItem {
                        label: "居右".to_string(),
                        icon: None,
                    },
                ],
                sel,
            );
            register_control(st, pos_seg, p1, false, false);
            st.pos_seg = pos_seg;
            st.pos_items = preset_pos.to_vec();
        } else {
            let mut pos_items = preset_pos.to_vec();
            let mut pos_labels = vec!["居左".to_string(), "居中".to_string(), "居右".to_string()];
            pos_items.push(cfg.pos_x);
            pos_labels.push(format!("当前（{}）", format_horizontal_pos(cfg.pos_x)));
            let pos_label_refs: Vec<&str> = pos_labels.iter().map(|s| s.as_str()).collect();
            let pos_combo_w = scale(180, dpi);
            let pos_combo = mk_dropdown(
                st,
                (inner_r - pos_combo_w, r2 + (row - ctrl_h) / 2, pos_combo_w, ctrl_h),
                &pos_label_refs,
                false,
            );
            combo_select(pos_combo, pos_items.len() - 1);
            register_control(st, pos_combo, p1, false, false);
            st.pos_combo = pos_combo;
            st.pos_items = pos_items;
        }

        // Row 3: 顶栏高度
        let r3 = c1_top + row * 3;
        add_static_label(
            st,
            p1,
            "顶栏高度",
            (inner_l, r3 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );
        let hint_w = scale(86, dpi);
        let unit_w = scale(26, dpi);
        let tb_edit_x = inner_r - hint_w - hint_gap - unit_w - unit_sp - compact_w;
        let tabbar_pos = (tb_edit_x, r3 + (row - ctrl_h) / 2, compact_w, ctrl_h);
        let tabbar_edit = mk_edit(
            dlg,
            &cfg.tab_bar_height_dip.to_string(),
            tabbar_pos,
            true,
            dpi,
        );
        register_edit(st, tabbar_edit, tabbar_pos, p1);
        register_control(st, tabbar_edit, p1, false, false);
        st.tabbar_edit = tabbar_edit;
        add_static_label(
            st,
            p1,
            "DIP",
            (tb_edit_x + compact_w + unit_sp, r3 + (row - label_h) / 2, unit_w, label_h),
            true,
            true,
            true,
        );
        add_static_label(
            st,
            p1,
            "0 = 隐藏顶栏",
            (inner_r - hint_w, r3 + (row - label_h) / 2, hint_w, label_h),
            true,
            true,
            true,
        );

        // 卡片 2：顶部悬停触发（2 行：触发热区 / 触发与收起延迟）
        let c2_top = c1_bot + card_gap;
        let c2_bot = c2_top + row * 2;
        st.section_cards.push(SectionCard {
            page: p1,
            title: "顶部悬停触发".to_string(),
            rect: RECT {
                left: content_x,
                top: c2_top,
                right: content_x + content_w,
                bottom: c2_bot,
            },
            dividers: vec![c2_top + row],
        });

        // Row 0: 触发热区 + 微缩可视化预览胶囊 + 调节热区按钮
        let t0 = c2_top;
        add_static_label(
            st,
            p1,
            "触发热区",
            (inner_l, t0 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );
        let zone_btn_w = scale(96, dpi);
        let zone_btn = mk_button(
            dlg,
            "调节热区",
            (inner_r - zone_btn_w, t0 + (row - btn_h) / 2, zone_btn_w, btn_h),
            ID_EDIT_HOTZONE,
        );
        register_control(st, zone_btn, p1, false, false);
        register_button_icon(st, zone_btn, ButtonKind::Secondary, Some(BtnIcon::Sliders));

        let pill_gap = scale(8, dpi);
        let pill_w = scale(226, dpi).min(inner_r - zone_btn_w - pill_gap - (inner_l + lbl_w));
        let pill_x = inner_r - zone_btn_w - pill_gap - pill_w;
        let zone_preview = mk_hotzone_preview(
            st,
            (pill_x, t0 + (row - btn_h) / 2, pill_w, btn_h),
        );
        register_control(st, zone_preview, p1, false, false);
        st.hotzone_summary = zone_preview;
        let _ = hot_zone;

        // Row 1: 悬停延迟（弹出 + 收起并排）
        let t1 = c2_top + row;
        add_static_label(
            st,
            p1,
            "悬停延迟",
            (inner_l, t1 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );

        let tag_w = scale(30, dpi);
        let hd_ms_x = inner_r - ms_w;
        let hd_edit_x = hd_ms_x - unit_sp - compact_w;
        let hd_tag_x = hd_edit_x - sub_gap - tag_w;

        let sd_ms_x = hd_tag_x - pair_gap - ms_w;
        let sd_edit_x = sd_ms_x - unit_sp - compact_w;
        let sd_tag_x = sd_edit_x - sub_gap - tag_w;

        add_static_label(
            st,
            p1,
            "触发",
            (sd_tag_x, t1 + (row - label_h) / 2, tag_w, label_h),
            true,
            true,
            true,
        );
        let sd_pos = (sd_edit_x, t1 + (row - ctrl_h) / 2, compact_w, ctrl_h);
        let show_delay_edit = mk_edit(dlg, &cfg.show_delay_ms.to_string(), sd_pos, true, dpi);
        register_edit(st, show_delay_edit, sd_pos, p1);
        register_control(st, show_delay_edit, p1, false, false);
        st.show_delay_edit = show_delay_edit;
        add_static_label(
            st,
            p1,
            "ms",
            (sd_ms_x, t1 + (row - label_h) / 2, ms_w, label_h),
            true,
            true,
            true,
        );

        add_static_label(
            st,
            p1,
            "收起",
            (hd_tag_x, t1 + (row - label_h) / 2, tag_w, label_h),
            true,
            true,
            true,
        );
        let hd_pos = (hd_edit_x, t1 + (row - ctrl_h) / 2, compact_w, ctrl_h);
        let hide_delay_edit = mk_edit(dlg, &cfg.hide_delay_ms.to_string(), hd_pos, true, dpi);
        register_edit(st, hide_delay_edit, hd_pos, p1);
        register_control(st, hide_delay_edit, p1, false, false);
        st.hide_delay_edit = hide_delay_edit;
        add_static_label(
            st,
            p1,
            "ms",
            (hd_ms_x, t1 + (row - label_h) / 2, ms_w, label_h),
            true,
            true,
            true,
        );

        // 卡片 3：展开与收起动画（2 行：动画风格 / 动画时长）
        let c3_top = c2_bot + card_gap;
        let c3_bot = c3_top + row * 2;
        st.section_cards.push(SectionCard {
            page: p1,
            title: "展开与收起动画".to_string(),
            rect: RECT {
                left: content_x,
                top: c3_top,
                right: content_x + content_w,
                bottom: c3_bot,
            },
            dividers: vec![c3_top + row],
        });

        // Row 0: 动画风格
        let a0 = c3_top;
        add_static_label(
            st,
            p1,
            "动画风格",
            (inner_l, a0 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );
        let anim_combo_w = scale(204, dpi);
        let anim_combo = mk_dropdown(
            st,
            (inner_r - anim_combo_w, a0 + (row - ctrl_h) / 2, anim_combo_w, ctrl_h),
            &["Pop (轻滑淡入)", "Slide (滑动淡入)", "Reveal (卷帘展开)"],
            false,
        );
        combo_select(
            anim_combo,
            match cfg.anim_style {
                AnimStyle::Pop => 0,
                AnimStyle::Slide => 1,
                AnimStyle::Reveal => 2,
            },
        );
        register_control(st, anim_combo, p1, false, false);
        st.anim_style_combo = anim_combo;

        // Row 1: 动画时长
        let a1 = c3_top + row;
        add_static_label(
            st,
            p1,
            "动画时长",
            (inner_l, a1 + (row - label_h) / 2, lbl_w, label_h),
            false,
            false,
            true,
        );
        let anim_hint_w = scale(76, dpi);
        let ad_edit_x = inner_r - anim_hint_w - hint_gap - ms_w - unit_sp - compact_w;
        let ad_pos = (ad_edit_x, a1 + (row - ctrl_h) / 2, compact_w, ctrl_h);
        let anim_duration_edit =
            mk_edit(dlg, &cfg.anim_duration_ms.to_string(), ad_pos, true, dpi);
        register_edit(st, anim_duration_edit, ad_pos, p1);
        register_control(st, anim_duration_edit, p1, false, false);
        st.anim_duration_edit = anim_duration_edit;
        add_static_label(
            st,
            p1,
            "ms",
            (ad_edit_x + compact_w + unit_sp, a1 + (row - label_h) / 2, ms_w, label_h),
            true,
            true,
            true,
        );
        add_static_label(
            st,
            p1,
            "0 = 无动画",
            (inner_r - anim_hint_w, a1 + (row - label_h) / 2, anim_hint_w, label_h),
            true,
            true,
            true,
        );
    }
    if page == PAGE_SITES {
        // ---------- 分页：站点管理 ----------
        let p_sites = PAGE_SITES;
        let add_w = scale(96, dpi);
        let add_h = scale(30, dpi);
        let add_btn = mk_button(
            dlg,
            "+ 新增站点",
            (
                content_x + content_w - add_w,
                st.card.top + scale(16, dpi),
                add_w,
                add_h,
            ),
            ID_SITE_ADD,
        );
        register_control(st, add_btn, p_sites, false, false);
        register_button(st, add_btn, ButtonKind::Primary);

        let hint = mk_static(
            dlg,
            "拖动卡片调整顶栏顺序，双击或点击右侧图标快速管理（顶栏也支持右键与拖动）。",
            content_x,
            y0,
            content_w,
            label_h,
        );
        register_control(st, hint, p_sites, true, true);

        let list_y = y0 + scale(26, dpi);
        let list_bottom = st.card.bottom - scale(14, dpi);
        let list_h = (list_bottom - list_y).max(scale(120, dpi));
        let (item_h, _, _) = site_card_metrics(dpi);
        let site_list = CreateWindowExW(
            0,
            to_wide("LISTBOX").as_ptr(),
            null_mut(),
            WS_CHILD
                | WS_TABSTOP
                | WS_VSCROLL
                | (LBS_NOTIFY as u32)
                | (LBS_NOINTEGRALHEIGHT as u32)
                | (LBS_OWNERDRAWFIXED as u32)
                | (LBS_HASSTRINGS as u32),
            content_x,
            list_y,
            content_w,
            list_h,
            dlg,
            ID_SITE_LIST as isize as HWND,
            hinst,
            null_mut(),
        );
        register_control(st, site_list, p_sites, false, false);
        theme_control(st, site_list, "DarkMode_Explorer");
        if !site_list.is_null() {
            SendMessageW(site_list, LB_SETITEMHEIGHT, 0, item_h as LPARAM);
            SetWindowLongPtrW(site_list, GWLP_USERDATA, state_ptr as isize);
            let old = SetWindowLongPtrW(
                site_list,
                GWLP_WNDPROC,
                site_list_subclass_proc as *const () as isize,
            );
            st.site_list_old_proc = old;
        }
        st.site_list = site_list;

        refresh_sites_list(state_ptr, Some(0));
    }
    if page == PAGE_HOTKEYS {
        // ---------- 分页：快捷键与行为 ----------
        let p3 = PAGE_HOTKEYS;
        let hk_label = mk_static(
            dlg,
            "全局显隐热键",
            content_x,
            y0,
            content_w,
            label_h,
        );
        register_control(st, hk_label, p3, false, false);
        let box_h = scale(28, dpi);
        let restore_w = scale(86, dpi);
        let clear_w = scale(64, dpi);
        let gap = scale(6, dpi);
        let box_w = content_w - restore_w - clear_w - gap * 2;
        let box_y = y0 + scale(22, dpi);
        let hotkey_box = CreateWindowExW(
            0,
            box_class.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            content_x,
            box_y,
            box_w,
            box_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !hotkey_box.is_null() {
            SetWindowLongPtrW(hotkey_box, GWLP_USERDATA, state_ptr as isize);
        }
        register_control(st, hotkey_box, p3, false, false);
        st.hotkey_box = hotkey_box;
        let restore_btn = mk_button(
            dlg,
            "恢复默认",
            (
                content_x + box_w + gap,
                box_y + scale(1, dpi),
                restore_w,
                btn_h,
            ),
            ID_RESTORE_DEFAULT,
        );
        register_control(st, restore_btn, p3, false, false);
        register_button(st, restore_btn, ButtonKind::Secondary);
        let clear_btn = mk_button(
            dlg,
            "清除",
            (
                content_x + box_w + gap * 2 + restore_w,
                box_y + scale(1, dpi),
                clear_w,
                btn_h,
            ),
            ID_CLEAR_HOTKEY,
        );
        register_control(st, clear_btn, p3, false, false);
        register_button(st, clear_btn, ButtonKind::Secondary);

        let shot_label = mk_static(
            dlg,
            "截图发送热键",
            content_x,
            y0 + scale(58, dpi),
            content_w,
            label_h,
        );
        register_control(st, shot_label, p3, false, false);
        let shot_box_y = y0 + scale(80, dpi);
        let screenshot_hotkey_box = CreateWindowExW(
            0,
            box_class.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            content_x,
            shot_box_y,
            box_w,
            box_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !screenshot_hotkey_box.is_null() {
            SetWindowLongPtrW(screenshot_hotkey_box, GWLP_USERDATA, state_ptr as isize);
        }
        register_control(st, screenshot_hotkey_box, p3, false, false);
        st.screenshot_hotkey_box = screenshot_hotkey_box;
        let shot_restore_btn = mk_button(
            dlg,
            "恢复默认",
            (
                content_x + box_w + gap,
                shot_box_y + scale(1, dpi),
                restore_w,
                btn_h,
            ),
            ID_RESTORE_SHOT_HOTKEY,
        );
        register_control(st, shot_restore_btn, p3, false, false);
        register_button(st, shot_restore_btn, ButtonKind::Secondary);
        let shot_clear_btn = mk_button(
            dlg,
            "清除",
            (
                content_x + box_w + gap * 2 + restore_w,
                shot_box_y + scale(1, dpi),
                clear_w,
                btn_h,
            ),
            ID_CLEAR_SHOT_HOTKEY,
        );
        register_control(st, shot_clear_btn, p3, false, false);
        register_button(st, shot_clear_btn, ButtonKind::Secondary);

        let hk_hint = mk_static(
            dlg,
            "支持 Ctrl / Alt / Shift / Win，单独 F1–F12 也可。",
            content_x,
            y0 + scale(114, dpi),
            content_w,
            label_h,
        );
        register_control(st, hk_hint, p3, true, true);

        let target_label_w = scale(90, dpi);
        let target_label = mk_static(
            dlg,
            "截图目标站点",
            content_x,
            y0 + scale(143, dpi),
            target_label_w,
            label_h,
        );
        register_control(st, target_label, p3, false, false);
        let target_names: Vec<String> = st.sites_draft.iter().map(|s| s.name.clone()).collect();
        let target_items: Vec<&str> = target_names.iter().map(String::as_str).collect();
        let btn_gap = scale(6, dpi);
        let prompts_btn_w = scale(96, dpi);
        let site_hk_btn_w = scale(96, dpi);
        let combo_x = content_x + target_label_w;
        let combo_w =
            (content_w - target_label_w - prompts_btn_w - site_hk_btn_w - btn_gap * 2)
                .max(scale(110, dpi));
        let screenshot_target_combo = mk_dropdown(
            st,
            (combo_x, y0 + scale(140, dpi), combo_w, btn_h),
            &target_items,
            true,
        );
        let selected_target = st
            .sites_draft
            .iter()
            .position(|s| s.name == st.screenshot_target_draft)
            .unwrap_or(0);
        combo_select(screenshot_target_combo, selected_target);
        register_control(st, screenshot_target_combo, p3, false, false);
        st.screenshot_target_combo = screenshot_target_combo;
        let manage_prompts_x = combo_x + combo_w + btn_gap;
        let manage_prompts_btn = mk_button(
            dlg,
            "快捷提示词...",
            (manage_prompts_x, y0 + scale(140, dpi), prompts_btn_w, btn_h),
            ID_MANAGE_SHOT_PROMPTS,
        );
        register_control(st, manage_prompts_btn, p3, false, false);
        register_button(st, manage_prompts_btn, ButtonKind::Secondary);
        st.manage_prompts_btn = manage_prompts_btn;
        let manage_site_hotkeys_btn = mk_button(
            dlg,
            "站点快捷键...",
            (
                manage_prompts_x + prompts_btn_w + btn_gap,
                y0 + scale(140, dpi),
                site_hk_btn_w,
                btn_h,
            ),
            ID_MANAGE_SITE_HOTKEYS,
        );
        register_control(st, manage_site_hotkeys_btn, p3, false, false);
        register_button(st, manage_site_hotkeys_btn, ButtonKind::Secondary);
        st.manage_site_hotkeys_btn = manage_site_hotkeys_btn;

        let cb_x = content_x;
        let cb_w = content_w;
        let cb_h = scale(22, dpi);
        let cb_y0 = y0 + scale(172, dpi);
        let checkboxes = [
            ("点击快捷提示词后自动回车发送", cfg.prompt_auto_send),
            ("截图/划词发送前默认新开空白会话", cfg.prompt_new_chat),
            ("全屏应用时暂停顶部触发", cfg.pause_on_fullscreen),
            ("面板获得焦点时阻止自动收起", cfg.keep_open_when_focused),
            ("弹出或切站时自动聚焦网页输入框", cfg.auto_focus_on_show),
            ("启动时自动预加载默认站点", cfg.preload_default_site),
            ("开机时自动启动 TopPeek", initial_autostart),
        ];
        let mut cb_hwnds: [HWND; 7] = [null_mut(); 7];
        for (i, (text, checked)) in checkboxes.iter().enumerate() {
            let cb = mk_check(
                st,
                text,
                cb_x,
                cb_y0 + (i as i32) * scale(26, dpi),
                cb_w,
                cb_h,
                *checked,
            );
            register_control(st, cb, p3, false, false);
            cb_hwnds[i] = cb;
        }
        st.prompt_auto_send_cb = cb_hwnds[0];
        st.prompt_new_chat_cb = cb_hwnds[1];
        st.pause_cb = cb_hwnds[2];
        st.keep_open_cb = cb_hwnds[3];
        st.auto_focus_cb = cb_hwnds[4];
        st.preload_cb = cb_hwnds[5];
        st.autostart_cb = cb_hwnds[6];

        let ext_y = cb_y0 + 7 * scale(26, dpi) + scale(6, dpi);
        let ext_lbl_w = scale(96, dpi);
        let ext_label = mk_static(
            dlg,
            "外链打开方式",
            content_x,
            ext_y + scale(3, dpi),
            ext_lbl_w,
            label_h,
        );
        register_control(st, ext_label, p3, false, false);
        let ext_combo_x = content_x + ext_lbl_w + scale(4, dpi);
        let ext_combo_w = (content_w - ext_lbl_w - scale(4, dpi)).max(scale(160, dpi));
        let external_link_combo = mk_dropdown(
            st,
            (ext_combo_x, ext_y, ext_combo_w, ctrl_h),
            &["面板内弹窗打开（默认）", "默认浏览器打开（保留登录弹窗）"],
            false,
        );
        combo_select(
            external_link_combo,
            usize::from(cfg.external_link_mode == ExternalLinkMode::Browser),
        );
        register_control(st, external_link_combo, p3, false, false);
        st.external_link_combo = external_link_combo;
        let ext_hint = mk_static(
            dlg,
            "按住 Ctrl 点击任意链接可强制用默认浏览器打开",
            content_x,
            ext_y + ctrl_h + scale(4, dpi),
            content_w,
            scale(18, dpi),
        );
        register_control(st, ext_hint, p3, true, true);
    }
    if page == PAGE_ADVANCED {
        // ---------- 分页：高级 ----------
        let p4 = PAGE_ADVANCED;
        let pad_x = scale(14, dpi);
        let inner_l = content_x + pad_x;
        let inner_r = content_x + content_w - pad_x;
        let lbl_w = scale(118, dpi);
        let fx = inner_l + lbl_w;
        let fw = inner_r - fx;
        let row = scale(38, dpi);
        let compact_w = scale(72, dpi);
        let card_gap = scale(28, dpi);

        // 卡片 1：性能与引擎
        let c1_top = st.card.top + scale(84, dpi);
        let c1_bot = c1_top + row * 2;
        st.section_cards.push(SectionCard {
            page: p4,
            title: "性能与引擎".to_string(),
            rect: RECT {
                left: content_x,
                top: c1_top,
                right: content_x + content_w,
                bottom: c1_bot,
            },
            dividers: vec![c1_top + row],
        });

        let preload_lbl = mk_static(
            dlg,
            "预加载站点上限",
            inner_l,
            c1_top + (row - label_h) / 2,
            lbl_w,
            label_h,
        );
        register_control(st, preload_lbl, p4, false, false);
        let preload_pos = (fx, c1_top + (row - ctrl_h) / 2, compact_w, ctrl_h);
        let max_preload_edit =
            mk_edit(dlg, &cfg.max_preload_sites.to_string(), preload_pos, true, dpi);
        register_edit(st, max_preload_edit, preload_pos, p4);
        register_control(st, max_preload_edit, p4, false, false);
        st.max_preload_edit = max_preload_edit;
        let preload_hint = mk_static(
            dlg,
            "0 = 不限",
            fx + compact_w + unit_gap,
            c1_top + (row - label_h) / 2,
            fw - compact_w - unit_gap,
            label_h,
        );
        register_control(st, preload_hint, p4, true, true);

        let host_y = c1_top + row;
        let host_lbl = mk_static(
            dlg,
            "宿主引擎",
            inner_l,
            host_y + (row - label_h) / 2,
            lbl_w,
            label_h,
        );
        register_control(st, host_lbl, p4, false, false);
        let host_combo_w = scale(172, dpi);
        let host_combo = mk_dropdown(
            st,
            (fx, host_y + (row - ctrl_h) / 2, host_combo_w, ctrl_h),
            &["WebView2 (默认)", "Edge (旧版回退)"],
            false,
        );
        combo_select(host_combo, usize::from(cfg.host_type == HostType::Edge));
        register_control(st, host_combo, p4, false, false);
        st.host_combo = host_combo;
        let host_hint = mk_static(
            dlg,
            "重启后生效",
            fx + host_combo_w + unit_gap,
            host_y + (row - label_h) / 2,
            (inner_r - (fx + host_combo_w + unit_gap)).max(scale(56, dpi)),
            label_h,
        );
        register_control(st, host_hint, p4, true, true);

        // 卡片 2：数据与存储
        let c2_top = c1_bot + card_gap;
        let port_row_h = scale(46, dpi);
        let c2_bot = c2_top + port_row_h + row * 2;
        st.section_cards.push(SectionCard {
            page: p4,
            title: "数据与存储".to_string(),
            rect: RECT {
                left: content_x,
                top: c2_top,
                right: content_x + content_w,
                bottom: c2_bot,
            },
            dividers: vec![c2_top + port_row_h, c2_top + port_row_h + row],
        });

        let portable_cb = mk_toggle(
            st,
            "便携模式",
            Some("数据保存到 EXE 同目录，重启后生效"),
            true,
            (inner_l, c2_top + scale(4, dpi), inner_r - inner_l, port_row_h - scale(8, dpi)),
            cfg.portable,
        );
        register_control(st, portable_cb, p4, false, false);
        st.portable_cb = portable_cb;

        let udd_y = c2_top + port_row_h;
        let udd_lbl = mk_static(
            dlg,
            "自定义数据目录",
            inner_l,
            udd_y + (row - label_h) / 2,
            lbl_w,
            label_h,
        );
        register_control(st, udd_lbl, p4, false, false);
        let udd_pos = (fx, udd_y + (row - ctrl_h) / 2, fw, ctrl_h);
        let user_data_dir_edit = mk_edit(dlg, &cfg.user_data_dir, udd_pos, false, dpi);
        register_control(st, user_data_dir_edit, p4, false, false);
        register_edit(st, user_data_dir_edit, udd_pos, p4);
        set_edit_placeholder(user_data_dir_edit, "留空使用默认目录，重启后生效");
        st.user_data_dir_edit = user_data_dir_edit;

        let dl_y = udd_y + row;
        let dl_lbl = mk_static(
            dlg,
            "下载目录",
            inner_l,
            dl_y + (row - label_h) / 2,
            lbl_w,
            label_h,
        );
        register_control(st, dl_lbl, p4, false, false);
        let browse_w = scale(72, dpi);
        let dl_pos = (fx, dl_y + (row - ctrl_h) / 2, fw - browse_w - unit_gap, ctrl_h);
        let download_edit = mk_edit(dlg, &cfg.download_dir, dl_pos, false, dpi);
        register_control(st, download_edit, p4, false, false);
        register_edit(st, download_edit, dl_pos, p4);
        set_edit_placeholder(download_edit, "留空使用系统下载目录（即时生效）");
        st.download_dir_edit = download_edit;
        let browse = mk_button(
            dlg,
            "浏览…",
            (inner_r - browse_w, dl_y + (row - btn_h) / 2, browse_w, btn_h),
            ID_BROWSE_DOWNLOAD_DIR,
        );
        register_control(st, browse, p4, false, false);
        register_button(st, browse, ButtonKind::Secondary);

        // 卡片 3：扩展与备份
        let c3_top = c2_bot + card_gap;
        let ext_row_h = scale(42, dpi);
        let backup_row_h = scale(90, dpi);
        let c3_bot = c3_top + ext_row_h + backup_row_h;
        st.section_cards.push(SectionCard {
            page: p4,
            title: "扩展与备份".to_string(),
            rect: RECT {
                left: content_x,
                top: c3_top,
                right: content_x + content_w,
                bottom: c3_bot,
            },
            dividers: vec![c3_top + ext_row_h],
        });

        let script_lbl = mk_static(
            dlg,
            "油猴脚本",
            inner_l,
            c3_top + (ext_row_h - label_h) / 2,
            lbl_w,
            label_h,
        );
        register_control(st, script_lbl, p4, false, false);
        let btn2_gap = scale(8, dpi);
        let pair_w = ((fw - btn2_gap) / 2).min(scale(136, dpi));
        let script_btn_y = c3_top + (ext_row_h - btn_h) / 2;
        for (id, text, x, icon) in [
            (ID_INSTALL_SCRIPT, "安装脚本…", fx, BtnIcon::Install),
            (
                ID_OPEN_SCRIPTS,
                "打开目录",
                fx + pair_w + btn2_gap,
                BtnIcon::Folder,
            ),
        ] {
            let btn = mk_button(dlg, text, (x, script_btn_y, pair_w, btn_h), id);
            register_control(st, btn, p4, false, false);
            register_button_icon(st, btn, ButtonKind::Secondary, Some(icon));
        }

        let bk_top = c3_top + ext_row_h;
        let bk_lbl = mk_static(
            dlg,
            "配置备份",
            inner_l,
            bk_top + scale(12, dpi),
            lbl_w,
            label_h,
        );
        register_control(st, bk_lbl, p4, false, false);
        let bk_r1_y = bk_top + scale(9, dpi);
        let bk_r2_y = bk_r1_y + btn_h + scale(6, dpi);
        for (id, text, x, icon) in [
            (ID_EXPORT_CONFIG, "导出配置…", fx, Some(BtnIcon::Export)),
            (
                ID_IMPORT_CONFIG,
                "导入配置…",
                fx + pair_w + btn2_gap,
                Some(BtnIcon::Import),
            ),
        ] {
            let btn = mk_button(dlg, text, (x, bk_r1_y, pair_w, btn_h), id);
            register_control(st, btn, p4, false, false);
            register_button_icon(st, btn, ButtonKind::Secondary, icon);
        }
        for (id, text, x) in [
            (ID_DAV_BACKUP_CONFIG, "WebDAV 备份", fx),
            (
                ID_DAV_RESTORE_CONFIG,
                "WebDAV 恢复",
                fx + pair_w + btn2_gap,
            ),
        ] {
            let btn = mk_button(dlg, text, (x, bk_r2_y, pair_w, btn_h), id);
            register_control(st, btn, p4, false, false);
            register_button(st, btn, ButtonKind::Secondary);
        }
        let backup_hint = mk_static(
            dlg,
            "自动带日期时间戳 · 恢复时自动选择最新备份",
            fx,
            bk_r2_y + btn_h + scale(4, dpi),
            fw,
            scale(16, dpi),
        );
        register_control(st, backup_hint, p4, true, true);
    }
    if page == DAV_PAGE {
        // ---------- 分页：脚本同步 ----------
        let dav = dav_sync::settings();
        let pad_x = scale(14, dpi);
        let inner_l = content_x + pad_x;
        let inner_r = content_x + content_w - pad_x;
        let dav_lbl_w = scale(86, dpi);
        let dav_x = inner_l + dav_lbl_w;
        let dav_w = inner_r - dav_x;

        // 卡片 1：WebDAV 连接配置
        let c1_top = st.card.top + scale(88, dpi);
        let c1_bot = c1_top + scale(164, dpi);
        st.section_cards.push(SectionCard {
            page: DAV_PAGE,
            title: "WebDAV 连接配置".to_string(),
            rect: RECT {
                left: content_x,
                top: c1_top,
                right: content_x + content_w,
                bottom: c1_bot,
            },
            dividers: Vec::new(),
        });

        let url_y = c1_top + scale(12, dpi);
        let url_lbl = mk_static(
            dlg,
            "WebDAV 地址",
            inner_l,
            url_y + (ctrl_h - label_h) / 2,
            dav_lbl_w,
            label_h,
        );
        register_control(st, url_lbl, DAV_PAGE, false, false);
        let url_pos = (dav_x, url_y, dav_w, ctrl_h);
        let url = mk_edit(dlg, &dav.url, url_pos, false, dpi);
        register_edit(st, url, url_pos, DAV_PAGE);
        register_control(st, url, DAV_PAGE, false, false);
        let url_hint = mk_static(
            dlg,
            "示例：https://dav.jianguoyun.com/dav/Tampermonkey",
            dav_x,
            url_y + ctrl_h + scale(4, dpi),
            dav_w,
            scale(16, dpi),
        );
        register_control(st, url_hint, DAV_PAGE, true, true);

        let user_y = c1_top + scale(68, dpi);
        let user_lbl = mk_static(
            dlg,
            "用户名",
            inner_l,
            user_y + (ctrl_h - label_h) / 2,
            dav_lbl_w,
            label_h,
        );
        register_control(st, user_lbl, DAV_PAGE, false, false);
        let user_pos = (dav_x, user_y, dav_w, ctrl_h);
        let username = mk_edit(dlg, &dav.username, user_pos, false, dpi);
        register_edit(st, username, user_pos, DAV_PAGE);
        register_control(st, username, DAV_PAGE, false, false);

        let pw_y = c1_top + scale(108, dpi);
        let pw_lbl = mk_static(
            dlg,
            "应用密码",
            inner_l,
            pw_y + (ctrl_h - label_h) / 2,
            dav_lbl_w,
            label_h,
        );
        register_control(st, pw_lbl, DAV_PAGE, false, false);
        let eye_w = scale(28, dpi);
        let pw_pos = (dav_x, pw_y, dav_w - eye_w - scale(6, dpi), ctrl_h);
        let password = mk_edit(dlg, "", pw_pos, false, dpi);
        register_edit(st, password, pw_pos, DAV_PAGE);
        register_control(st, password, DAV_PAGE, false, false);
        SendMessageW(password, EM_SETPASSWORDCHAR, '●' as usize, 0);
        let eye_btn = mk_button(
            dlg,
            "",
            (inner_r - eye_w, pw_y, eye_w, ctrl_h),
            ID_DAV_TOGGLE_PW,
        );
        register_control(st, eye_btn, DAV_PAGE, false, false);
        register_button_icon(st, eye_btn, ButtonKind::Secondary, Some(BtnIcon::Eye));
        st.dav_pw_eye_btn = eye_btn;
        st.dav_pw_visible = false;
        let pw_hint = mk_static(
            dlg,
            "留空保留原密码 · 安全存放在 Windows 凭据管理器",
            dav_x,
            pw_y + ctrl_h + scale(4, dpi),
            dav_w,
            scale(16, dpi),
        );
        register_control(st, pw_hint, DAV_PAGE, true, true);

        st.dav_url = url;
        st.dav_username = username;
        st.dav_password = password;

        // 卡片 2：同步与管理
        let c2_top = c1_bot + scale(34, dpi);
        let div_y = c2_top + scale(48, dpi);
        let c2_bot = c2_top + scale(126, dpi);
        st.section_cards.push(SectionCard {
            page: DAV_PAGE,
            title: "同步与管理".to_string(),
            rect: RECT {
                left: content_x,
                top: c2_top,
                right: content_x + content_w,
                bottom: c2_bot,
            },
            dividers: vec![div_y],
        });

        let sync_lbl = mk_static(
            dlg,
            "自动同步",
            inner_l,
            c2_top + (scale(48, dpi) - label_h) / 2,
            dav_lbl_w,
            label_h,
        );
        register_control(st, sync_lbl, DAV_PAGE, false, false);
        let interval_w = scale(132, dpi);
        let interval = mk_dropdown(
            st,
            (dav_x, c2_top + (scale(48, dpi) - ctrl_h) / 2, interval_w, ctrl_h),
            &[
                "关闭",
                "每 15 分钟",
                "每 30 分钟",
                "每 60 分钟",
                "每 120 分钟",
            ],
            false,
        );
        let selected = DAV_MINUTES
            .iter()
            .position(|&m| m == dav.minutes)
            .unwrap_or(0);
        combo_select(interval, selected);
        register_control(st, interval, DAV_PAGE, false, false);
        st.dav_minutes = interval;
        let clear_hint = mk_static(
            dlg,
            "清空地址并保存可移除凭据",
            dav_x + interval_w + unit_gap,
            c2_top + (scale(48, dpi) - label_h) / 2,
            (inner_r - (dav_x + interval_w + unit_gap)).max(scale(80, dpi)),
            label_h,
        );
        register_control(st, clear_hint, DAV_PAGE, true, true);

        let action_gap = scale(8, dpi);
        let action_w = ((inner_r - inner_l) - 3 * action_gap) / 4;
        let action_y = div_y + scale(11, dpi);
        let action_h = scale(30, dpi);
        for (i, (id, text, kind, icon)) in [
            (ID_DAV_SYNC, "立即同步", ButtonKind::Primary, Some(BtnIcon::Sync)),
            (ID_DAV_TEST, "测试连接", ButtonKind::Secondary, None),
            (ID_DAV_REVIEW, "查看待确认", ButtonKind::Secondary, None),
            (ID_DAV_MANAGE, "管理已同步", ButtonKind::Secondary, None),
        ]
        .into_iter()
        .enumerate()
        {
            let x = inner_l + i as i32 * (action_w + action_gap);
            let btn = mk_button(dlg, text, (x, action_y, action_w, action_h), id);
            register_control(st, btn, DAV_PAGE, false, false);
            register_button_icon(st, btn, kind, icon);
        }
        let status = mk_static(
            dlg,
            "",
            inner_l,
            action_y + action_h + scale(8, dpi),
            inner_r - inner_l,
            scale(20, dpi),
        );
        st.dav_status = register_control(st, status, DAV_PAGE, true, true);

        // 底部 CalloutBox 提示栏
        let callout_top = c2_bot + scale(16, dpi);
        st.callout_boxes.push(CalloutBox {
            page: DAV_PAGE,
            rect: RECT {
                left: content_x,
                top: callout_top,
                right: content_x + content_w,
                bottom: callout_top + scale(54, dpi),
            },
            text: "优先读取 .user.js，否则读取最新篡改猴 ZIP；新增和更新需确认（仅 WebView2 支持，变更后请重启）。".to_string(),
        });
    }
    st.page_built[page] = true;
}

#[allow(clippy::too_many_arguments)]
pub fn show_settings_dialog(
    cfg: &Config,
    initial_autostart: bool,
    mon: &MonitorInfo,
    geom: &PanelGeometry,
    cfg_path: &Path,
    anchor_x: i32,
    anchor_y: i32,
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
) -> Option<SettingsDialogOutcome> {
    unsafe {
        let dpi = mon.dpi;
        let dark_mode = if cfg.theme == Theme::Dark { 1i32 } else { 0i32 };
        let (
            bg_col,
            card_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            hover_col,
            sel_col,
        ) = {
            let p = crate::ui_theme::ui_palette(cfg.theme);
            (
                p.bg,
                p.surface,
                p.surface,
                p.text,
                p.muted,
                p.danger,
                p.border,
                p.accent,
                p.hover,
                p.selected,
            )
        };

        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelSettingsDialog");
        let nav_class = to_wide(NAV_CLASS);
        static SETTINGS_CLASSES: std::sync::Once = std::sync::Once::new();
        SETTINGS_CLASSES.call_once(|| {
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(settings_dialog_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);

            let box_class = to_wide(BOX_CLASS);
            let mut bwc: WNDCLASSEXW = std::mem::zeroed();
            bwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            bwc.lpfnWndProc = Some(hotkey_box_proc);
            bwc.hInstance = hinst;
            bwc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            bwc.lpszClassName = box_class.as_ptr();
            RegisterClassExW(&bwc);

            let mut nwc: WNDCLASSEXW = std::mem::zeroed();
            nwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            nwc.lpfnWndProc = Some(nav_panel_proc);
            nwc.hInstance = hinst;
            nwc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
            nwc.lpszClassName = nav_class.as_ptr();
            RegisterClassExW(&nwc);

            let seg_class = to_wide(SEG_CLASS);
            let mut swc: WNDCLASSEXW = std::mem::zeroed();
            swc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            swc.lpfnWndProc = Some(seg_control_proc);
            swc.hInstance = hinst;
            swc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
            swc.lpszClassName = seg_class.as_ptr();
            RegisterClassExW(&swc);

            let hz_class = to_wide(HOTZONE_PREVIEW_CLASS);
            let mut hwc: WNDCLASSEXW = std::mem::zeroed();
            hwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            hwc.lpfnWndProc = Some(hotzone_preview_proc);
            hwc.hInstance = hinst;
            hwc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
            hwc.lpszClassName = hz_class.as_ptr();
            RegisterClassExW(&hwc);
        });

        let font = create_dialog_font(dpi, 14, FW_NORMAL as i32);
        let bold_font = create_dialog_font(dpi, 14, FW_BOLD as i32);
        let small_font = create_dialog_font(dpi, 12, FW_NORMAL as i32);
        let title_font = create_dialog_font(dpi, 20, FW_BOLD as i32);
        let set_window_theme = if dark_mode == 1 {
            static SET_THEME: std::sync::OnceLock<Option<SetWindowThemeFn>> =
                std::sync::OnceLock::new();
            *SET_THEME.get_or_init(|| load_set_window_theme())
        } else {
            None
        };
        let bg_brush = CreateSolidBrush(bg_col);
        let card_brush = CreateSolidBrush(card_col);
        let input_brush = CreateSolidBrush(input_bg_col);

        let orig_height_pct = match cfg.height {
            Dimension::Percent(p) => p.round() as i32,
            _ => ((geom.vis_h as f32 / mon.height() as f32) * 100.0).round() as i32,
        }
        .clamp(30, 100);
        let hot_zone = (
            cfg.hot_zone_start_pct,
            cfg.hot_zone_end_pct,
            cfg.hot_zone_px,
        );

        let state = Box::new(SettingsState {
            dlg: null_mut(),
            bg_col,
            card_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            hover_col,
            sel_col,
            dpi,
            is_dark: dark_mode == 1,
            sidebar_w: scale(176, dpi),
            footer_h: scale(56, dpi),
            bg_brush,
            card_brush,
            input_brush,
            font,
            bold_font,
            small_font,
            title_font,
            title_label: null_mut(),
            section_cards: Vec::new(),
            callout_boxes: Vec::new(),
            static_labels: Vec::new(),
            edits: Vec::new(),
            buttons: Vec::new(),
            button_hover: None,
            button_procs: Vec::new(),
            toggles: Vec::new(),
            toggle_procs: Vec::new(),
            segs: Vec::new(),
            animations_enabled: system_animations_enabled(),
            ui_anim_running: false,
            ui_anim_last_tick: None,
            dlg_fade: WindowFadeIn::default(),
            page_fade_hwnd: null_mut(),
            page_fade_bmp: null_mut(),
            page_fade_w: 0,
            page_fade_h: 0,
            page_fade_start: None,
            set_window_theme,
            mon: *mon,
            geom: *geom,
            cfg_path: cfg_path.to_path_buf(),
            client_w: 0,
            client_h: 0,
            card: std::mem::zeroed(),
            bar_top: 0,
            page: 0,
            page_built: [false; NAV_TITLES.len()],
            layout: PageLayout {
                content_x: 0,
                content_w: 0,
                label_h: 0,
                ctrl_h: 0,
                btn_h: 0,
                y0: 0,
                unit_gap: 0,
            },
            initial_autostart,
            nav_panel: null_mut(),
            nav_hover_idx: None,
            nav_tracking_leave: false,
            nav_anim_from_y: 0.0,
            nav_anim_to_y: 0.0,
            nav_anim_cur_y: 0.0,
            nav_anim_start: None,
            nav_anim_stretch: 0.0,
            controls: Vec::new(),
            muted: Vec::new(),
            theme_seg: null_mut(),
            width_combo: null_mut(),
            width_items: Vec::new(),
            height_edit: null_mut(),
            pos_seg: null_mut(),
            pos_combo: null_mut(),
            pos_items: Vec::new(),
            tabbar_edit: null_mut(),
            site_list: null_mut(),
            site_list_old_proc: 0,
            site_drag_from: None,
            site_drag_start_y: 0,
            site_drag_target: None,
            site_drag_active: false,
            site_hover_row: None,
            site_hover_btn: None,
            site_tracking_leave: false,
            site_flash_row: None,
            site_flash_start: None,
            site_flash_t: 0.0,
            hotzone_summary: null_mut(),
            hotzone_preview_hover: false,
            hotzone_anim_from: (hot_zone.0, hot_zone.1),
            hotzone_anim_cur: (hot_zone.0, hot_zone.1),
            hotzone_anim_start: None,
            show_delay_edit: null_mut(),
            hide_delay_edit: null_mut(),
            anim_style_combo: null_mut(),
            anim_duration_edit: null_mut(),
            hotkey_box: null_mut(),
            screenshot_hotkey_box: null_mut(),
            screenshot_target_combo: null_mut(),
            manage_prompts_btn: null_mut(),
            manage_site_hotkeys_btn: null_mut(),
            prompt_auto_send_cb: null_mut(),
            prompt_new_chat_cb: null_mut(),
            pause_cb: null_mut(),
            keep_open_cb: null_mut(),
            auto_focus_cb: null_mut(),
            preload_cb: null_mut(),
            autostart_cb: null_mut(),
            external_link_combo: null_mut(),
            max_preload_edit: null_mut(),
            host_combo: null_mut(),
            portable_cb: null_mut(),
            user_data_dir_edit: null_mut(),
            download_dir_edit: null_mut(),
            dav_url: null_mut(),
            dav_username: null_mut(),
            dav_password: null_mut(),
            dav_pw_eye_btn: null_mut(),
            dav_pw_visible: false,
            dav_minutes: null_mut(),
            dav_status: null_mut(),
            dav_dirty: false,
            err_label: null_mut(),
            cfg_snapshot: Some(cfg.clone()),
            hotkey_draft: cfg.toggle_hotkey.clone(),
            screenshot_hotkey_draft: cfg.screenshot_hotkey.clone(),
            screenshot_target_draft: cfg.screenshot_target_site.clone(),
            screenshot_prompts_draft: cfg.screenshot_prompts.clone(),
            sites_draft: cfg.sites.clone(),
            hot_zone,
            orig_height_pct,
            recording_target: None,
            recording_pulse_start: None,
            validate,
            imported_config: false,
            done: false,
            result: None,
        });
        let state_ptr = Box::into_raw(state);

        // 先建隐藏窗口（启用动画时出生即带 WS_EX_LAYERED，避免后续切换样式与 SWP_FRAMECHANGED 抖动）。
        let want_cw = scale(700, dpi);
        let want_ch = scale(580, dpi);
        let dlg_anim = (*state_ptr).animations_enabled;
        let dlg_ex = WS_EX_TOPMOST
            | WS_EX_DLGMODALFRAME
            | if dlg_anim { WS_EX_LAYERED } else { 0 };
        let dlg = CreateWindowExW(
            dlg_ex,
            class_name.as_ptr(),
            to_wide("设置").as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            0,
            0,
            want_cw,
            want_ch,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *mut _,
        );
        if dlg.is_null() {
            DeleteObject(font);
            DeleteObject(bold_font);
            DeleteObject(small_font);
            DeleteObject(title_font);
            DeleteObject(bg_brush);
            DeleteObject(card_brush);
            DeleteObject(input_brush);
            drop(Box::from_raw(state_ptr));
            return None;
        }
        (*state_ptr).dlg = dlg;

        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_mode as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let corner_pref: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_pref as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let border_bgr: u32 = if dark_mode == 0 {
            0x00E6_DED8
        } else {
            0x0042_3630
        };
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_BORDER_COLOR as u32,
            &border_bgr as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        if dlg_anim {
            let dis: i32 = 1;
            let _ = DwmSetWindowAttribute(
                dlg,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &dis as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }

        let mut wr: RECT = std::mem::zeroed();
        let mut cr: RECT = std::mem::zeroed();
        GetWindowRect(dlg, &mut wr);
        GetClientRect(dlg, &mut cr);
        let frame_w = (wr.right - wr.left) - (cr.right - cr.left);
        let frame_h = (wr.bottom - wr.top) - (cr.bottom - cr.top);
        let outer_w = want_cw + frame_w;
        let outer_h = want_ch + frame_h;
        let x = anchor_x.clamp(
            mon.work_left + 8,
            (mon.work_right - outer_w - 8).max(mon.work_left),
        );
        let y = anchor_y.clamp(
            mon.work_top + 8,
            (mon.work_bottom - outer_h - 8).max(mon.work_top),
        );
        let start_y = if dlg_anim { y + scale(14, dpi) } else { y };
        SetWindowPos(
            dlg,
            null_mut(),
            x,
            start_y,
            outer_w,
            outer_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );

        GetClientRect(dlg, &mut cr);
        let cw = cr.right - cr.left;
        let ch = cr.bottom - cr.top;
        let sidebar_w = scale(176, dpi);
        let footer_h = scale(56, dpi);
        let card = RECT {
            left: sidebar_w,
            top: 0,
            right: cw,
            bottom: ch - footer_h,
        };
        let bar_top = card.bottom;
        {
            let st = &mut *state_ptr;
            st.client_w = cw;
            st.client_h = ch;
            st.sidebar_w = sidebar_w;
            st.footer_h = footer_h;
            st.card = card;
            st.bar_top = bar_top;
        }

        let content_x = card.left + scale(28, dpi);
        let content_w = (card.right - card.left) - scale(56, dpi);
        let label_h = scale(22, dpi);
        let ctrl_h = scale(26, dpi);
        let btn_h = scale(28, dpi);
        // 右侧画布顶部留出大标题（17 DIP Semibold）与 1px 极细横线的位置。
        let y0 = card.top + scale(68, dpi);
        let unit_gap = scale(8, dpi);

        let st = &mut *state_ptr;
        st.layout = PageLayout {
            content_x,
            content_w,
            label_h,
            ctrl_h,
            btn_h,
            y0,
            unit_gap,
        };

        // ---------- 左侧导航（单块双缓冲画布 + 滑动选中胶囊） ----------
        let nav_x = scale(10, dpi);
        let nav_y = scale(72, dpi);
        let nav_w = sidebar_w - scale(20, dpi);
        let (nav_item_h, nav_gap, _) = nav_item_metrics(dpi);
        let nav_count = NAV_TITLES.len() as i32;
        let nav_h = nav_item_h * nav_count + nav_gap * (nav_count - 1);
        let nav_panel = CreateWindowExW(
            0,
            nav_class.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            nav_x,
            nav_y,
            nav_w,
            nav_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !nav_panel.is_null() {
            SetWindowLongPtrW(nav_panel, GWLP_USERDATA, state_ptr as isize);
            st.nav_panel = nav_panel;
        }

        // 右侧画布顶部：当前页签大标题（17 DIP Semibold），切换页签时更新文本。
        let title_label = mk_static(
            dlg,
            NAV_TITLES[0],
            content_x,
            card.top + scale(18, dpi),
            content_w,
            scale(28, dpi),
        );
        if !title_label.is_null() {
            apply_font(title_label, st.title_font);
            st.title_label = title_label;
        }

        // 错误提示放在右侧画布底部、footer 分割线上方。
        let err_label = mk_static(
            dlg,
            "",
            content_x,
            card.bottom - scale(24, dpi),
            content_w,
            scale(20, dpi),
        );
        apply_font(err_label, st.small_font);
        st.err_label = err_label;

        // ---------- 底部操作栏（对齐右侧画布） ----------
        let bar_btn_h = scale(30, dpi);
        let btn_y = bar_top + (footer_h - bar_btn_h) / 2;
        let footer_pad_x = scale(24, dpi);
        let open_cfg_w = scale(108, dpi);
        let check_update_w = scale(78, dpi);
        let open_cfg_btn = mk_button(
            dlg,
            "打开 config.ini",
            (card.left + footer_pad_x, btn_y, open_cfg_w, bar_btn_h),
            ID_OPEN_CONFIG_FILE,
        );
        apply_font(open_cfg_btn, st.font);
        register_button(st, open_cfg_btn, ButtonKind::Ghost);
        let check_update_btn = mk_button(
            dlg,
            "检查更新",
            (
                card.left + footer_pad_x + open_cfg_w + scale(4, dpi),
                btn_y,
                check_update_w,
                bar_btn_h,
            ),
            ID_CHECK_UPDATE,
        );
        apply_font(check_update_btn, st.font);
        register_button(st, check_update_btn, ButtonKind::Ghost);

        let save_w = scale(80, dpi);
        let cancel_w = scale(72, dpi);
        let save_x = card.right - footer_pad_x - save_w;
        let cancel_x = save_x - scale(8, dpi) - cancel_w;
        let cancel_btn = mk_button(
            dlg,
            "取消",
            (cancel_x, btn_y, cancel_w, bar_btn_h),
            IDCANCEL,
        );
        apply_font(cancel_btn, st.font);
        register_button(st, cancel_btn, ButtonKind::Ghost);
        let ok_btn = mk_button(
            dlg,
            "保存",
            (save_x, btn_y, save_w, bar_btn_h),
            IDOK,
        );
        apply_font(ok_btn, st.font);
        register_button(st, ok_btn, ButtonKind::Primary);
        // 底部按钮始终可见（不随分页隐藏），不放进 controls。

        ensure_page_built(state_ptr, PAGE_APPEARANCE);
        switch_page(state_ptr, PAGE_APPEARANCE);

        {
            let st = &mut *state_ptr;
            st.dlg_fade = prepare_window_fade_in(dlg, x, y, dpi, st.animations_enabled);
        }
        ShowWindow(dlg, SW_SHOW);
        UpdateWindow(dlg);
        force_foreground_window(dlg);
        {
            let st = &mut *state_ptr;
            if st.dlg_fade.start.is_some() {
                st.dlg_fade.start = Some(std::time::Instant::now());
                ensure_ui_anim_timer(st);
            }
        }
        SetFocus((*state_ptr).theme_seg);

        let mut msg: MSG = std::mem::zeroed();
        if !(*state_ptr).done {
            loop {
                let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
                if ret <= 0 {
                    if ret == 0 {
                        PostQuitMessage(msg.wParam as i32);
                    }
                    break;
                }
                // While recording, route keyboard messages straight to the
                // capture box. IsDialogMessageW would otherwise treat Alt
                // combinations as menu input and swallow WM_SYSKEYDOWN.
                let state = &*state_ptr;
                let recording = state.recording_target;
                let recording_box = match recording {
                    Some(HotkeyTarget::Toggle) => state.hotkey_box,
                    Some(HotkeyTarget::Screenshot) => state.screenshot_hotkey_box,
                    None => null_mut(),
                };
                let enter = recording.is_none()
                    && msg.message == WM_KEYDOWN
                    && msg.wParam as u32 == VK_RETURN as u32;
                let key_message = matches!(
                    msg.message,
                    WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR | WM_CHAR
                );
                if recording.is_some()
                    && key_message
                    && !recording_box.is_null()
                    && GetFocus() == recording_box
                {
                    SendMessageW(recording_box, msg.message, msg.wParam, msg.lParam);
                } else if enter && msg.hwnd == state.site_list {
                    SendMessageW(msg.hwnd, WM_KEYDOWN, msg.wParam, msg.lParam);
                } else if enter && state.buttons.iter().any(|b| b.hwnd == msg.hwnd) {
                    // BS_OWNERDRAW 不提供默认按钮行为，回车应激活当前按钮而非一律保存。
                    SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
                } else if enter && state.edits.iter().any(|&(h, _, _)| h == msg.hwnd) {
                    SendMessageW(dlg, WM_COMMAND, IDOK as usize, 0);
                } else if IsDialogMessageW(dlg, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if (*state_ptr).done {
                    break;
                }
            }
        }

        let imported = (*state_ptr).imported_config;
        let result = (*state_ptr).result.take();
        {
            let st = &mut *state_ptr;
            stop_page_crossfade(st);
            if !st.page_fade_hwnd.is_null() {
                DestroyWindow(st.page_fade_hwnd);
                st.page_fade_hwnd = null_mut();
            }
        }
        DestroyWindow(dlg);
        DeleteObject(font);
        DeleteObject(bold_font);
        DeleteObject(small_font);
        DeleteObject(title_font);
        DeleteObject(bg_brush);
        DeleteObject(card_brush);
        DeleteObject(input_brush);
        drop(Box::from_raw(state_ptr));
        if imported {
            Some(SettingsDialogOutcome::Imported)
        } else {
            result.map(SettingsDialogOutcome::Saved)
        }
    }
}

unsafe fn add_round_rect_path(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let d = (r * 2.0).min(w).min(h);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
}

fn nav_item_metrics(dpi: u32) -> (i32, i32, i32) {
    let item_h = scale(34, dpi);
    let gap = scale(4, dpi);
    (item_h, gap, item_h + gap)
}

unsafe fn draw_nav_icon_g(
    g: *mut GpGraphics,
    page: usize,
    x: f32,
    y: f32,
    size: f32,
    dpi: u32,
    colorref: u32,
) {
    let pen_w = 1.35 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(colorref), pen_w, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipSetPenLineJoin(pen, LineJoinRound);
        let u = size / 14.0;
        let px = |vx: f32| x + vx * u;
        let py = |vy: f32| y + vy * u;
        match page {
            PAGE_APPEARANCE => {
                let mut path: *mut GpPath = null_mut();
                if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                    add_round_rect_path(path, px(1.5), py(2.0), 11.0 * u, 10.0 * u, 2.0 * u);
                    GdipDrawPath(g, pen, path);
                    GdipDeletePath(path);
                }
                GdipDrawLine(g, pen, px(5.2), py(2.2), px(5.2), py(11.8));
            }
            PAGE_SITES => {
                GdipDrawEllipse(g, pen, px(1.5), py(1.5), 11.0 * u, 11.0 * u);
                GdipDrawLine(g, pen, px(1.7), py(7.0), px(12.3), py(7.0));
                GdipDrawEllipse(g, pen, px(4.6), py(1.5), 4.8 * u, 11.0 * u);
            }
            PAGE_HOTKEYS => {
                let mut path: *mut GpPath = null_mut();
                if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                    add_round_rect_path(path, px(1.2), py(3.0), 11.6 * u, 8.0 * u, 1.8 * u);
                    GdipDrawPath(g, pen, path);
                    GdipDeletePath(path);
                }
                GdipDrawLine(g, pen, px(3.7), py(5.8), px(4.5), py(5.8));
                GdipDrawLine(g, pen, px(6.6), py(5.8), px(7.4), py(5.8));
                GdipDrawLine(g, pen, px(9.5), py(5.8), px(10.3), py(5.8));
                GdipDrawLine(g, pen, px(4.2), py(8.5), px(9.8), py(8.5));
            }
            PAGE_ADVANCED => {
                GdipDrawLine(g, pen, px(1.8), py(4.5), px(7.2), py(4.5));
                GdipDrawLine(g, pen, px(10.6), py(4.5), px(12.2), py(4.5));
                GdipDrawEllipse(g, pen, px(7.2), py(2.8), 3.4 * u, 3.4 * u);
                GdipDrawLine(g, pen, px(1.8), py(9.5), px(3.4), py(9.5));
                GdipDrawLine(g, pen, px(6.8), py(9.5), px(12.2), py(9.5));
                GdipDrawEllipse(g, pen, px(3.4), py(7.8), 3.4 * u, 3.4 * u);
            }
            DAV_PAGE => {
                GdipDrawArc(g, pen, px(2.0), py(2.0), 10.0 * u, 10.0 * u, 210.0, 125.0);
                GdipDrawLine(g, pen, px(10.2), py(2.8), px(11.6), py(4.4));
                GdipDrawLine(g, pen, px(9.6), py(4.6), px(11.6), py(4.4));
                GdipDrawArc(g, pen, px(2.0), py(2.0), 10.0 * u, 10.0 * u, 30.0, 125.0);
                GdipDrawLine(g, pen, px(3.8), py(11.2), px(2.4), py(9.6));
                GdipDrawLine(g, pen, px(4.4), py(9.4), px(2.4), py(9.6));
            }
            _ => {}
        }
        GdipDeletePen(pen);
    }
}

unsafe fn paint_nav_panel(hdc: HDC, hwnd: HWND, state: &SettingsState) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, state.bg_brush);

    let dpi = state.dpi;
    let (item_h, _, stride) = nav_item_metrics(dpi);
    let item_hf = item_h as f32;
    let pill_r = scale(8, dpi) as f32;
    let cur_y = state.nav_anim_cur_y;
    let icon_sz = scale(14, dpi) as f32;
    let icon_x = scale(12, dpi) as f32;

    // 纯 GDI+ 阶段：悬停胶囊 + 滑动选中胶囊 + 强调竖条 + 6 个图标
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 1. 悬停项圆角底（非当前选中项）
        if let Some(hov) = state.nav_hover_idx {
            if hov != state.page && hov < NAV_TITLES.len() {
                let hy = (hov as i32 * stride) as f32;
                let mut hp: *mut GpPath = null_mut();
                if GdipCreatePath(FillModeAlternate, &mut hp) == 0 && !hp.is_null() {
                    add_round_rect_path(hp, 0.0, hy, w as f32, item_hf, pill_r);
                    let mut hfill: *mut GpSolidFill = null_mut();
                    if GdipCreateSolidFill(colorref_to_argb(state.hover_col), &mut hfill) == 0
                        && !hfill.is_null()
                    {
                        GdipFillPath(g, hfill as *mut GpBrush, hp);
                        GdipDeleteBrush(hfill as *mut GpBrush);
                    }
                    GdipDeletePath(hp);
                }
            }
        }

        // 2. 滑动中的选中胶囊
        let mut sp: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut sp) == 0 && !sp.is_null() {
            add_round_rect_path(sp, 0.0, cur_y, w as f32, item_hf, pill_r);
            let mut sfill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(state.sel_col), &mut sfill) == 0
                && !sfill.is_null()
            {
                GdipFillPath(g, sfill as *mut GpBrush, sp);
                GdipDeleteBrush(sfill as *mut GpBrush);
            }
            GdipDeletePath(sp);
        }

        // 3. 左侧圆角强调竖条（滑动中段动态微拉伸）
        let bar_w = scale(3, dpi).max(2) as f32;
        let bar_h = (scale(16, dpi) as f32 + scale(5, dpi) as f32 * state.nav_anim_stretch)
            .min(item_hf - scale(4, dpi) as f32);
        let bar_x = scale(3, dpi) as f32;
        let bar_y = cur_y + (item_hf - bar_h) * 0.5;
        let mut bp: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut bp) == 0 && !bp.is_null() {
            add_round_rect_path(bp, bar_x, bar_y, bar_w, bar_h, bar_w * 0.5);
            let mut bfill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(state.accent_col), &mut bfill) == 0
                && !bfill.is_null()
            {
                GdipFillPath(g, bfill as *mut GpBrush, bp);
                GdipDeleteBrush(bfill as *mut GpBrush);
            }
            GdipDeletePath(bp);
        }

        // 4. 6 个导航图标（随胶囊重叠度平滑插值颜色）
        for i in 0..NAV_TITLES.len() {
            let item_y = (i as i32 * stride) as f32;
            let active_weight = (1.0 - (cur_y - item_y).abs() / item_hf).clamp(0.0, 1.0);
            let icon_col = blend_color(state.muted_col, state.text_col, active_weight);
            let icon_y = item_y + (item_hf - icon_sz) * 0.5;
            draw_nav_icon_g(g, i, icon_x, icon_y, icon_sz, dpi, icon_col);
        }

        GdipDeleteGraphics(g);
    }

    // 纯 GDI 阶段：绘制 6 个导航标题
    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, state.font);
    let text_left = scale(34, dpi);
    let text_right = (w - scale(8, dpi)).max(text_left);
    for (i, title) in NAV_TITLES.iter().enumerate() {
        let item_top = i as i32 * stride;
        let item_y = item_top as f32;
        let active_weight = (1.0 - (cur_y - item_y).abs() / item_hf).clamp(0.0, 1.0);
        let base_inactive = blend_color(state.text_col, state.muted_col, 0.35);
        let text_col = blend_color(base_inactive, state.text_col, active_weight);
        SelectObject(
            mem_dc,
            if i == state.page {
                state.bold_font
            } else {
                state.font
            },
        );
        SetTextColor(mem_dc, text_col);
        let mut wide = to_wide(title);
        let mut trc = RECT {
            left: text_left,
            top: item_top,
            right: text_right,
            bottom: item_top + item_h,
        };
        DrawTextW(
            mem_dc,
            wide.as_mut_ptr(),
            -1,
            &mut trc,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX,
        );
    }
    SelectObject(mem_dc, old_font);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe fn nav_hit_test(y: i32, dpi: u32) -> Option<usize> {
    if y < 0 {
        return None;
    }
    let (item_h, _, stride) = nav_item_metrics(dpi);
    let idx = (y / stride) as usize;
    if idx < NAV_TITLES.len() && (y % stride) < item_h {
        Some(idx)
    } else {
        None
    }
}

unsafe extern "system" fn nav_panel_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_nav_panel(hdc, hwnd, state);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            if !state.nav_tracking_leave {
                state.nav_tracking_leave = true;
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
            }
            let y = ((lparam >> 16) as i16) as i32;
            let hit = nav_hit_test(y, state.dpi);
            if state.nav_hover_idx != hit {
                state.nav_hover_idx = hit;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            state.nav_tracking_leave = false;
            if state.nav_hover_idx.take().is_some() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let y = ((lparam >> 16) as i16) as i32;
            if let Some(idx) = nav_hit_test(y, state.dpi) {
                let parent = GetParent(hwnd);
                if !parent.is_null() {
                    SendMessageW(parent, WM_APP_SETTINGS_PAGE, idx, 0);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn hotkey_box_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    let target = if hwnd == state.hotkey_box {
        HotkeyTarget::Toggle
    } else if hwnd == state.screenshot_hotkey_box {
        HotkeyTarget::Screenshot
    } else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_hotkey_box(hdc, hwnd, state, target);
            EndPaint(hwnd, &ps);
            0
        }
        WM_GETDLGCODE => {
            if state.recording_target == Some(target) {
                DLGC_WANTALLKEYS as LRESULT
            } else {
                0
            }
        }
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            begin_recording(state, target);
            0
        }
        WM_SETFOCUS => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_KILLFOCUS => {
            if state.recording_target == Some(target) {
                end_recording(state);
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if state.recording_target != Some(target) {
                let vk = wparam as u32;
                if vk == VK_SPACE as u32 || vk == VK_RETURN as u32 {
                    begin_recording(state, target);
                    return 0;
                }
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let vk = wparam as u32;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let alt = GetKeyState(VK_MENU as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let win = GetKeyState(VK_LWIN as i32) < 0 || GetKeyState(VK_RWIN as i32) < 0;
            let mut modifiers = 0;
            if ctrl {
                modifiers |= MOD_CONTROL;
            }
            if alt {
                modifiers |= MOD_ALT;
            }
            if shift {
                modifiers |= MOD_SHIFT;
            }
            if win {
                modifiers |= MOD_WIN;
            }

            if vk == VK_ESCAPE as u32 && modifiers == 0 {
                end_recording(state);
                return 0;
            }
            if (vk == VK_BACK as u32 || vk == VK_DELETE as u32) && modifiers == 0 {
                match target {
                    HotkeyTarget::Toggle => state.hotkey_draft = None,
                    HotkeyTarget::Screenshot => state.screenshot_hotkey_draft = None,
                }
                end_recording(state);
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }

            let modifier_keys = [
                VK_CONTROL as u32,
                VK_MENU as u32,
                VK_SHIFT as u32,
                VK_LWIN as u32,
                VK_RWIN as u32,
            ];
            if modifier_keys.contains(&vk) {
                return 0;
            }

            match hotkey_from_vk(modifiers, vk) {
                Some(hk) if is_valid_global_hotkey(modifiers, vk) => {
                    match target {
                        HotkeyTarget::Toggle => state.hotkey_draft = Some(hk),
                        HotkeyTarget::Screenshot => state.screenshot_hotkey_draft = Some(hk),
                    }
                    end_recording(state);
                }
                Some(_) => {
                    set_error(state, "该组合不可用（需 Ctrl/Alt/Win 或功能键）");
                }
                None => {
                    set_error(state, "不支持的按键，请换组合");
                }
            }
            0
        }
        WM_SYSCHAR | WM_CHAR => {
            if state.recording_target.is_some() {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if state.recording_target.is_some() {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_hotkey_box(
    hdc: HDC,
    hwnd: HWND,
    state: &SettingsState,
    target: HotkeyTarget,
) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, state.card_brush);

    let dpi = state.dpi;
    let active = state.recording_target == Some(target);
    let focused = GetFocus() == hwnd;
    let pulse = if active {
        if let Some(start) = state.recording_pulse_start {
            let phase = (start.elapsed().as_secs_f32() * 1000.0 / HOTKEY_PULSE_MS)
                * std::f32::consts::TAU;
            0.5 - 0.5 * phase.cos()
        } else {
            1.0
        }
    } else {
        0.0
    };
    let pulse_blue = if state.is_dark {
        rgb(104, 158, 255)
    } else {
        rgb(52, 110, 230)
    };
    let fill_col = if active {
        if state.is_dark {
            blend_color(state.card_col, rgb(34, 48, 74), 0.55 + 0.35 * pulse)
        } else {
            blend_color(state.card_col, rgb(235, 243, 255), 0.55 + 0.45 * pulse)
        }
    } else {
        state.card_col
    };
    let border_col = if active {
        blend_color(state.border_col, pulse_blue, 0.55 + 0.45 * pulse)
    } else if focused {
        state.accent_col
    } else {
        state.border_col
    };
    let border_w = if active {
        (1.35 * (dpi as f32 / 96.0)).max(1.2)
    } else {
        1.0
    };

    // 阶段 1：纯 GDI+ 圆角框与录制态呼吸圆点
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            add_round_rect_path(
                path,
                0.5,
                0.5,
                (w - 1).max(1) as f32,
                (h - 1).max(1) as f32,
                scale(6, dpi) as f32,
            );
            let mut fb: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(fill_col), &mut fb) == 0 && !fb.is_null() {
                GdipFillPath(g, fb as *mut GpBrush, path);
                GdipDeleteBrush(fb as *mut GpBrush);
            }
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(colorref_to_argb(border_col), border_w, UnitPixel, &mut pen) == 0
                && !pen.is_null()
            {
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
        if active {
            let dot_d = scale(7, dpi) as f32;
            let halo_d = dot_d + (scale(5, dpi) as f32) * (0.4 + 0.6 * pulse);
            let cx = scale(14, dpi) as f32;
            let cy = (h as f32) * 0.5;
            let halo_col = blend_color(fill_col, pulse_blue, 0.16 + 0.24 * pulse);
            let mut hb: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(halo_col), &mut hb) == 0 && !hb.is_null() {
                GdipFillEllipse(
                    g,
                    hb as *mut GpBrush,
                    cx - halo_d * 0.5,
                    cy - halo_d * 0.5,
                    halo_d,
                    halo_d,
                );
                GdipDeleteBrush(hb as *mut GpBrush);
            }
            let dot_col = blend_color(pulse_blue, rgb(255, 255, 255), 0.15 * pulse);
            let mut db: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(dot_col), &mut db) == 0 && !db.is_null() {
                GdipFillEllipse(
                    g,
                    db as *mut GpBrush,
                    cx - dot_d * 0.5,
                    cy - dot_d * 0.5,
                    dot_d,
                    dot_d,
                );
                GdipDeleteBrush(db as *mut GpBrush);
            }
        }
        GdipDeleteGraphics(g);
    }

    // 阶段 2：纯 GDI 文案
    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, state.font);
    let draft = match target {
        HotkeyTarget::Toggle => &state.hotkey_draft,
        HotkeyTarget::Screenshot => &state.screenshot_hotkey_draft,
    };
    let (text, color) = if active {
        ("请按下组合键...".to_string(), pulse_blue)
    } else if let Some(hk) = draft {
        (hk.display.clone(), state.text_col)
    } else {
        ("未设置（已禁用）".to_string(), state.muted_col)
    };
    SetTextColor(mem_dc, color);
    let mut wide = to_wide(&text);
    let left_pad = if active {
        scale(25, dpi)
    } else {
        scale(10, dpi)
    };
    let mut text_rect = RECT {
        left: left_pad,
        top: 0,
        right: (w - scale(8, dpi)).max(left_pad + 4),
        bottom: h,
    };
    DrawTextW(
        mem_dc,
        wide.as_mut_ptr(),
        -1,
        &mut text_rect,
        DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(mem_dc, old_font);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

/// 读取全部控件生成草稿（校验通过后调用）。
unsafe fn collect_result(state: &SettingsState, cfg: &Config) -> SettingsDialogResult {
    // 分页是懒创建的：未创建过的分页没有可靠控件值，直接沿用原配置，
    // 避免把“未打开的页”误读成默认值并覆盖用户设置。
    let page0_built = state.page_built[PAGE_APPEARANCE];
    let page2_built = state.page_built[PAGE_HOTKEYS];
    let page3_built = state.page_built[PAGE_ADVANCED];

    let theme_pref = if page0_built && !state.theme_seg.is_null() {
        match seg_selected(state, state.theme_seg) {
            1 => ThemePref::Dark,
            2 => ThemePref::System,
            _ => ThemePref::Light,
        }
    } else {
        cfg.theme_pref
    };
    let theme = theme_pref.resolve();
    let width = if page0_built {
        state
            .width_items
            .get(combo_index(state.width_combo))
            .copied()
            .unwrap_or(cfg.width)
    } else {
        cfg.width
    };
    let height_pct = if page0_built {
        read_int(state.height_edit, 30, 100, state.orig_height_pct)
    } else {
        state.orig_height_pct
    };
    let pos_x = if page0_built {
        let idx = if !state.pos_seg.is_null() {
            seg_selected(state, state.pos_seg)
        } else {
            combo_index(state.pos_combo)
        };
        state.pos_items.get(idx).copied().unwrap_or(cfg.pos_x)
    } else {
        cfg.pos_x
    };
    let tab_bar_height_dip = if page0_built {
        read_int(state.tabbar_edit, 0, 80, cfg.tab_bar_height_dip)
    } else {
        cfg.tab_bar_height_dip
    };

    let show_delay_ms = if page0_built {
        read_int(state.show_delay_edit, 0, 2000, cfg.show_delay_ms as i32) as u32
    } else {
        cfg.show_delay_ms
    };
    let hide_delay_ms = if page0_built {
        read_int(state.hide_delay_edit, 0, 2000, cfg.hide_delay_ms as i32) as u32
    } else {
        cfg.hide_delay_ms
    };
    let anim_style = if page0_built {
        match combo_index(state.anim_style_combo) {
            1 => AnimStyle::Slide,
            2 => AnimStyle::Reveal,
            _ => AnimStyle::Pop,
        }
    } else {
        cfg.anim_style
    };
    let anim_duration_ms = if page0_built {
        read_int(
            state.anim_duration_edit,
            0,
            600,
            cfg.anim_duration_ms as i32,
        ) as u32
    } else {
        cfg.anim_duration_ms
    };

    let max_preload_sites = if page3_built {
        read_int(state.max_preload_edit, 0, 64, cfg.max_preload_sites as i32) as usize
    } else {
        cfg.max_preload_sites
    };
    let host_type = if page3_built {
        if combo_index(state.host_combo) == 1 {
            HostType::Edge
        } else {
            HostType::WebView2
        }
    } else {
        cfg.host_type
    };
    let user_data_dir = if page3_built {
        get_text(state.user_data_dir_edit).trim().to_string()
    } else {
        cfg.user_data_dir.clone()
    };

    SettingsDialogResult {
        theme_pref,
        theme,
        width,
        height_pct,
        pos_x,
        tab_bar_height_dip,
        hot_zone_start_pct: state.hot_zone.0,
        hot_zone_end_pct: state.hot_zone.1,
        hot_zone_px: state.hot_zone.2,
        show_delay_ms,
        hide_delay_ms,
        anim_style,
        anim_duration_ms,
        toggle_hotkey: state.hotkey_draft.clone(),
        screenshot_hotkey: state.screenshot_hotkey_draft.clone(),
        screenshot_target_site: if page2_built {
            state
                .sites_draft
                .get(combo_index(state.screenshot_target_combo))
                .map(|s| s.name.clone())
                .unwrap_or_default()
        } else {
            state.screenshot_target_draft.clone()
        },
        screenshot_prompts: state.screenshot_prompts_draft.clone(),
        prompt_auto_send: if page2_built {
            checkbox_checked(state, state.prompt_auto_send_cb)
        } else {
            cfg.prompt_auto_send
        },
        prompt_new_chat: if page2_built {
            checkbox_checked(state, state.prompt_new_chat_cb)
        } else {
            cfg.prompt_new_chat
        },
        sites: state.sites_draft.clone(),
        // 复选框按创建顺序存放在 controls 里不便反查，这里直接读取 state 中保存的句柄。
        pause_on_fullscreen: if page2_built {
            checkbox_checked(state, state.pause_cb)
        } else {
            cfg.pause_on_fullscreen
        },
        keep_open_when_focused: if page2_built {
            checkbox_checked(state, state.keep_open_cb)
        } else {
            cfg.keep_open_when_focused
        },
        auto_focus_on_show: if page2_built {
            checkbox_checked(state, state.auto_focus_cb)
        } else {
            cfg.auto_focus_on_show
        },
        preload_default_site: if page2_built {
            checkbox_checked(state, state.preload_cb)
        } else {
            cfg.preload_default_site
        },
        autostart: if page2_built {
            checkbox_checked(state, state.autostart_cb)
        } else {
            state.initial_autostart
        },
        max_preload_sites,
        host_type,
        portable: if page3_built {
            checkbox_checked(state, state.portable_cb)
        } else {
            cfg.portable
        },
        user_data_dir,
        download_dir: if page3_built {
            get_text(state.download_dir_edit).trim().to_owned()
        } else {
            cfg.download_dir.clone()
        },
        external_link_mode: if page2_built {
            match combo_index(state.external_link_combo) {
                1 => ExternalLinkMode::Browser,
                _ => ExternalLinkMode::Popup,
            }
        } else {
            cfg.external_link_mode
        },
    }
}

unsafe fn draw_btn_icon(
    g: *mut GpGraphics,
    icon: BtnIcon,
    x: f32,
    y: f32,
    size: f32,
    dpi: u32,
    colorref: u32,
) {
    let pen_w = 1.25 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(colorref), pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let u = size / 14.0;
    let px = |vx: f32| x + vx * u;
    let py = |vy: f32| y + vy * u;
    match icon {
        BtnIcon::Sync => {
            GdipDrawArc(g, pen, px(2.0), py(2.0), 10.0 * u, 10.0 * u, 210.0, 125.0);
            GdipDrawLine(g, pen, px(10.2), py(2.8), px(11.6), py(4.4));
            GdipDrawLine(g, pen, px(9.6), py(4.6), px(11.6), py(4.4));
            GdipDrawArc(g, pen, px(2.0), py(2.0), 10.0 * u, 10.0 * u, 30.0, 125.0);
            GdipDrawLine(g, pen, px(3.8), py(11.2), px(2.4), py(9.6));
            GdipDrawLine(g, pen, px(4.4), py(9.4), px(2.4), py(9.6));
        }
        BtnIcon::Sliders => {
            GdipDrawLine(g, pen, px(1.8), py(4.5), px(7.2), py(4.5));
            GdipDrawLine(g, pen, px(10.6), py(4.5), px(12.2), py(4.5));
            GdipDrawEllipse(g, pen, px(7.2), py(2.8), 3.4 * u, 3.4 * u);
            GdipDrawLine(g, pen, px(1.8), py(9.5), px(3.4), py(9.5));
            GdipDrawLine(g, pen, px(6.8), py(9.5), px(12.2), py(9.5));
            GdipDrawEllipse(g, pen, px(3.4), py(7.8), 3.4 * u, 3.4 * u);
        }
        BtnIcon::Install => {
            GdipDrawLine(g, pen, px(7.0), py(2.0), px(7.0), py(8.8));
            let arrow = [
                PointF { X: px(4.2), Y: py(6.2) },
                PointF { X: px(7.0), Y: py(9.0) },
                PointF { X: px(9.8), Y: py(6.2) },
            ];
            GdipDrawLines(g, pen, arrow.as_ptr(), arrow.len() as i32);
            let tray = [
                PointF { X: px(2.2), Y: py(9.6) },
                PointF { X: px(2.2), Y: py(12.0) },
                PointF { X: px(11.8), Y: py(12.0) },
                PointF { X: px(11.8), Y: py(9.6) },
            ];
            GdipDrawLines(g, pen, tray.as_ptr(), tray.len() as i32);
        }
        BtnIcon::Folder => {
            let pts = [
                PointF { X: px(1.8), Y: py(3.2) },
                PointF { X: px(5.6), Y: py(3.2) },
                PointF { X: px(6.8), Y: py(4.8) },
                PointF { X: px(12.2), Y: py(4.8) },
                PointF { X: px(12.2), Y: py(11.6) },
                PointF { X: px(1.8), Y: py(11.6) },
                PointF { X: px(1.8), Y: py(3.2) },
            ];
            GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
        }
        BtnIcon::Export => {
            GdipDrawLine(g, pen, px(7.0), py(9.2), px(7.0), py(2.2));
            let arrow = [
                PointF { X: px(4.3), Y: py(4.8) },
                PointF { X: px(7.0), Y: py(2.0) },
                PointF { X: px(9.7), Y: py(4.8) },
            ];
            GdipDrawLines(g, pen, arrow.as_ptr(), arrow.len() as i32);
            let tray = [
                PointF { X: px(2.2), Y: py(9.6) },
                PointF { X: px(2.2), Y: py(12.0) },
                PointF { X: px(11.8), Y: py(12.0) },
                PointF { X: px(11.8), Y: py(9.6) },
            ];
            GdipDrawLines(g, pen, tray.as_ptr(), tray.len() as i32);
        }
        BtnIcon::Import => {
            GdipDrawLine(g, pen, px(7.0), py(2.0), px(7.0), py(8.8));
            let arrow = [
                PointF { X: px(4.3), Y: py(6.2) },
                PointF { X: px(7.0), Y: py(9.0) },
                PointF { X: px(9.7), Y: py(6.2) },
            ];
            GdipDrawLines(g, pen, arrow.as_ptr(), arrow.len() as i32);
            let tray = [
                PointF { X: px(2.2), Y: py(9.6) },
                PointF { X: px(2.2), Y: py(12.0) },
                PointF { X: px(11.8), Y: py(12.0) },
                PointF { X: px(11.8), Y: py(9.6) },
            ];
            GdipDrawLines(g, pen, tray.as_ptr(), tray.len() as i32);
        }
        BtnIcon::Eye | BtnIcon::EyeOff => {
            GdipDrawArc(g, pen, px(1.2), py(2.8), 11.6 * u, 9.6 * u, 200.0, 140.0);
            GdipDrawArc(g, pen, px(1.2), py(1.6), 11.6 * u, 9.6 * u, 20.0, 140.0);
            GdipDrawEllipse(g, pen, px(5.2), py(5.2), 3.6 * u, 3.6 * u);
            if icon == BtnIcon::EyeOff {
                GdipDrawLine(g, pen, px(2.4), py(11.8), px(11.6), py(2.2));
            }
        }
    }
    GdipDeletePen(pen);
}

/// 自绘按钮：双缓冲 GDI+ 抗锯齿圆角（6 DIP），支持 90ms 悬停色淡变与按下 1px 微沉手感。
unsafe fn paint_owner_button(state: &SettingsState, dis: &DRAWITEMSTRUCT) {
    let rc = dis.rcItem;
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(dis.hDC);
    let bmp = CreateCompatibleBitmap(dis.hDC, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local, state.card_brush);

    let pressed = (dis.itemState & ODS_SELECTED) != 0;
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let focused = (dis.itemState & ODS_FOCUS) != 0;
    let (kind, icon, hover_t) = state
        .buttons
        .iter()
        .find(|b| b.hwnd == dis.hwndItem)
        .map(|b| (b.kind, b.icon, b.hover_t.clamp(0.0, 1.0)))
        .unwrap_or((ButtonKind::Secondary, None, 0.0));
    let white = rgb(255, 255, 255);
    let (bg, fg, border): (u32, u32, Option<u32>) = match kind {
        ButtonKind::Primary => {
            let fg = if state.is_dark {
                rgb(20, 21, 24)
            } else {
                white
            };
            let base = if disabled {
                blend_color(state.accent_col, state.card_col, 0.55)
            } else if pressed {
                if state.is_dark {
                    blend_color(state.accent_col, rgb(0, 0, 0), 0.14)
                } else {
                    rgb(15, 15, 15)
                }
            } else {
                let hov = if state.is_dark {
                    blend_color(state.accent_col, white, 0.25)
                } else {
                    rgb(55, 55, 55)
                };
                blend_color(state.accent_col, hov, hover_t)
            };
            (base, fg, None)
        }
        ButtonKind::Secondary => {
            if disabled {
                (
                    blend_color(state.card_col, state.bg_col, 0.5),
                    state.muted_col,
                    Some(state.border_col),
                )
            } else if pressed {
                (
                    state.sel_col,
                    state.text_col,
                    Some(blend_color(state.border_col, state.muted_col, 0.35)),
                )
            } else {
                let hov_border = blend_color(state.border_col, state.muted_col, 0.28);
                (
                    blend_color(state.card_col, state.hover_col, hover_t),
                    state.text_col,
                    Some(blend_color(state.border_col, hov_border, hover_t)),
                )
            }
        }
        ButtonKind::Ghost => {
            let is_cancel = GetDlgCtrlID(dis.hwndItem) == IDCANCEL;
            let fg = if disabled {
                blend_color(state.muted_col, state.card_col, 0.45)
            } else if is_cancel || pressed {
                state.text_col
            } else {
                blend_color(state.muted_col, state.text_col, hover_t)
            };
            let bg = if pressed {
                state.sel_col
            } else {
                blend_color(state.card_col, state.hover_col, hover_t)
            };
            (bg, fg, None)
        }
    };

    let stroke_col = if focused && kind != ButtonKind::Primary {
        Some(state.accent_col)
    } else {
        border
    };
    let text = get_text(dis.hwndItem);
    let press_dy = if pressed && !disabled { 1 } else { 0 };
    let dpi = state.dpi;
    let radius = scale(6, dpi) as f32;
    let bw = w as f32;
    let bh = h as f32;

    // 先测量文本宽度以便在 GDI+ 阶段确定图标坐标（避免 GpGraphics 存活期调 GDI）
    let mut wide = to_wide(&text);
    let mut text_sz = SIZE { cx: 0, cy: 0 };
    if icon.is_some() && !text.is_empty() {
        let old_f = SelectObject(mem_dc, state.font);
        GetTextExtentPoint32W(mem_dc, wide.as_ptr(), (wide.len() - 1) as i32, &mut text_sz);
        SelectObject(mem_dc, old_f);
    }

    let mut text_left_override: Option<i32> = None;

    // 阶段 1：纯 GDI+ 抗锯齿圆角背景、描边与矢量图标
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            add_round_rect_path(
                path,
                0.5,
                0.5,
                (w - 1).max(1) as f32,
                (h - 1).max(1) as f32,
                radius,
            );
            let mut fill_b: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(bg), &mut fill_b) == 0 && !fill_b.is_null() {
                GdipFillPath(g, fill_b as *mut GpBrush, path);
                GdipDeleteBrush(fill_b as *mut GpBrush);
            }
            if let Some(border_col) = stroke_col {
                let mut pen: *mut GpPen = null_mut();
                if GdipCreatePen1(colorref_to_argb(border_col), 1.0, UnitPixel, &mut pen) == 0
                    && !pen.is_null()
                {
                    GdipDrawPath(g, pen, path);
                    GdipDeletePen(pen);
                }
            }
            GdipDeletePath(path);
        }
        if let Some(ic) = icon {
            let icon_sz = if text.is_empty() {
                scale(14, dpi) as f32
            } else {
                scale(13, dpi) as f32
            };
            let icon_y = (bh - icon_sz) * 0.5 + press_dy as f32;
            if text.is_empty() {
                let icon_x = (bw - icon_sz) * 0.5;
                draw_btn_icon(g, ic, icon_x, icon_y, icon_sz, dpi, fg);
            } else {
                let gap = scale(5, dpi) as f32;
                let total_w = icon_sz + gap + text_sz.cx as f32;
                let start_x = (bw - total_w) * 0.5;
                draw_btn_icon(g, ic, start_x, icon_y, icon_sz, dpi, fg);
                text_left_override = Some((start_x + icon_sz + gap).round() as i32);
            }
        }
        GdipDeleteGraphics(g);
    }

    // 阶段 2：纯 GDI 文案
    if !text.is_empty() {
        SetBkMode(mem_dc, TRANSPARENT as i32);
        let old_font = SelectObject(mem_dc, state.font);
        SetTextColor(mem_dc, fg);
        if let Some(left_x) = text_left_override {
            let mut text_rect = RECT {
                left: left_x,
                top: press_dy,
                right: w - scale(4, dpi),
                bottom: h + press_dy,
            };
            DrawTextW(
                mem_dc,
                wide.as_mut_ptr(),
                -1,
                &mut text_rect,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
        } else {
            let mut text_rect = RECT {
                left: scale(6, dpi),
                top: press_dy,
                right: w - scale(6, dpi),
                bottom: h + press_dy,
            };
            DrawTextW(
                mem_dc,
                wide.as_mut_ptr(),
                -1,
                &mut text_rect,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
        }
        SelectObject(mem_dc, old_font);
    }

    BitBlt(dis.hDC, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

/// 「可视化调节...」：先拷出 mon / geom / hot_zone 并结束对 state 的 &mut 借用，
/// 禁用设置窗口后调用热区编辑器（它有自己的嵌套消息循环）；返回后重新从 state_ptr
/// 取可变引用更新草稿与摘要文本，彻底避免嵌套循环中的重入别名。
unsafe fn handle_edit_hotzone(hwnd: HWND, state_ptr: *mut SettingsState) {
    let (mon, geom, cur, theme) = {
        let state = &mut *state_ptr;
        end_recording(state);
        let theme = if state.is_dark {
            Theme::Dark
        } else {
            Theme::Light
        };
        (state.mon, state.geom, state.hot_zone, theme)
    };
    EnableWindow(hwnd, 0);
    let edited = hotzone_editor::show_hotzone_editor(&mon, &geom, cur.0, cur.1, cur.2, theme);
    EnableWindow(hwnd, 1);
    if let Some(res) = edited {
        let (s, e, px) = normalize_hot_zone(res.start_pct, res.end_pct, res.hot_zone_px);
        let state = &mut *state_ptr;
        let (old_s, old_e) = state.hotzone_anim_cur;
        state.hot_zone = (s, e, px);
        if state.animations_enabled && ((s - old_s).abs() > 0.1 || (e - old_e).abs() > 0.1) {
            state.hotzone_anim_from = (old_s, old_e);
            state.hotzone_anim_start = Some(std::time::Instant::now());
            ensure_ui_anim_timer(state);
        } else {
            state.hotzone_anim_from = (s, e);
            state.hotzone_anim_cur = (s, e);
            state.hotzone_anim_start = None;
        }
        if !state.hotzone_summary.is_null() {
            InvalidateRect(state.hotzone_summary, null_mut(), 0);
        }
    }
    force_foreground_window(hwnd);
}

pub(crate) fn local_timestamp_compact() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct LocalSystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    extern "system" {
        fn GetLocalTime(st: *mut LocalSystemTime);
    }
    let mut st = LocalSystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        st.year, st.month, st.day, st.hour, st.minute, st.second
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeTone {
    Success,
    Warning,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModernBtn {
    CloseX,
    Copy,
    Cancel,
    Confirm,
}

const MODERN_DIALOG_CLASS: &str = "TopPeekModernDialog";
const TIMER_MODERN_DIALOG_FADE: usize = 1;
const MODERN_DIALOG_FADE_MS: f32 = 110.0;

struct ModernDialogSpec<'a> {
    tone: NoticeTone,
    title: &'a str,
    body: &'a str,
    detail: Option<&'a str>,
    copy_label: Option<&'a str>,
    confirm_label: &'a str,
    cancel_label: Option<&'a str>,
    is_dark: bool,
    dpi: u32,
}

struct ModernDialogState {
    tone: NoticeTone,
    title: String,
    body: String,
    detail: Option<String>,
    copy_label: Option<String>,
    copied: bool,
    confirm_label: String,
    cancel_label: Option<String>,
    is_dark: bool,
    dpi: u32,
    card_col: u32,
    detail_col: u32,
    text_col: u32,
    muted_col: u32,
    border_col: u32,
    accent_col: u32,
    hover_col: u32,
    card_brush: HBRUSH,
    footer_brush: HBRUSH,
    font: HFONT,
    bold_font: HFONT,
    small_font: HFONT,
    header_rect: RECT,
    body_rect: RECT,
    detail_rect: Option<RECT>,
    footer_y: i32,
    close_x_rect: RECT,
    copy_rect: Option<RECT>,
    cancel_rect: Option<RECT>,
    confirm_rect: RECT,
    hover: Option<ModernBtn>,
    tracking_leave: bool,
    fade_start: Option<std::time::Instant>,
    confirmed: bool,
    done: bool,
}

unsafe fn ensure_modern_dialog_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(MODERN_DIALOG_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(modern_dialog_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
    });
}

fn pt_in_rect_md(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn modern_dialog_hit(st: &ModernDialogState, x: i32, y: i32) -> Option<ModernBtn> {
    if pt_in_rect_md(&st.confirm_rect, x, y) {
        return Some(ModernBtn::Confirm);
    }
    if let Some(rc) = &st.cancel_rect {
        if pt_in_rect_md(rc, x, y) {
            return Some(ModernBtn::Cancel);
        }
    }
    if let Some(rc) = &st.copy_rect {
        if pt_in_rect_md(rc, x, y) {
            return Some(ModernBtn::Copy);
        }
    }
    if pt_in_rect_md(&st.close_x_rect, x, y) {
        return Some(ModernBtn::CloseX);
    }
    None
}

unsafe fn paint_modern_dialog(hdc: HDC, hwnd: HWND, st: &ModernDialogState) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let top_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: st.footer_y,
    };
    let bot_rc = RECT {
        left: 0,
        top: st.footer_y,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &top_rc, st.card_brush);
    FillRect(mem_dc, &bot_rc, st.footer_brush);
    let sep_brush = CreateSolidBrush(st.border_col);
    let sep_rc = RECT {
        left: 0,
        top: st.footer_y,
        right: w,
        bottom: st.footer_y + 1,
    };
    FillRect(mem_dc, &sep_rc, sep_brush);
    DeleteObject(sep_brush);

    let dpi = st.dpi;
    let u = dpi as f32 / 96.0;
    let (badge_bg, badge_fg) = match (st.tone, st.is_dark) {
        (NoticeTone::Success, false) => (rgb(230, 247, 236), rgb(22, 163, 74)),
        (NoticeTone::Success, true) => (rgb(22, 54, 38), rgb(74, 222, 128)),
        (NoticeTone::Warning, false) => (rgb(254, 243, 224), rgb(217, 119, 6)),
        (NoticeTone::Warning, true) => (rgb(62, 44, 18), rgb(251, 191, 36)),
        (NoticeTone::Error, false) => (rgb(254, 236, 236), rgb(212, 76, 71)),
        (NoticeTone::Error, true) => (rgb(64, 28, 30), rgb(248, 113, 113)),
    };

    // 阶段 1：纯 GDI+（状态圆章、URL/路径圆角卡片、关闭按钮、底部圆角按钮）
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 左侧 36 DIP 圆形状态图标徽章
        let badge_d = scale(36, dpi) as f32;
        let bx = scale(22, dpi) as f32;
        let by = scale(20, dpi) as f32;
        let mut bfill: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(colorref_to_argb(badge_bg), &mut bfill) == 0 && !bfill.is_null() {
            GdipFillEllipse(g, bfill as *mut GpBrush, bx, by, badge_d, badge_d);
            GdipDeleteBrush(bfill as *mut GpBrush);
        }
        let mut ipen: *mut GpPen = null_mut();
        if GdipCreatePen1(
            colorref_to_argb(badge_fg),
            (2.0 * u).max(1.6),
            UnitPixel,
            &mut ipen,
        ) == 0
            && !ipen.is_null()
        {
            GdipSetPenStartCap(ipen, LineCapRound);
            GdipSetPenEndCap(ipen, LineCapRound);
            GdipSetPenLineJoin(ipen, LineJoinRound);
            let cx = bx + badge_d * 0.5;
            let cy = by + badge_d * 0.5;
            match st.tone {
                NoticeTone::Success => {
                    let pts = [
                        PointF {
                            X: cx - 5.5 * u,
                            Y: cy + 0.5 * u,
                        },
                        PointF {
                            X: cx - 1.5 * u,
                            Y: cy + 4.5 * u,
                        },
                        PointF {
                            X: cx + 6.0 * u,
                            Y: cy - 4.2 * u,
                        },
                    ];
                    GdipDrawLines(g, ipen, pts.as_ptr(), pts.len() as i32);
                }
                NoticeTone::Warning => {
                    GdipDrawLine(g, ipen, cx, cy - 5.5 * u, cx, cy + 1.2 * u);
                    GdipDrawLine(g, ipen, cx, cy + 4.6 * u, cx, cy + 5.0 * u);
                }
                NoticeTone::Error => {
                    let half = 4.6 * u;
                    GdipDrawLine(g, ipen, cx - half, cy - half, cx + half, cy + half);
                    GdipDrawLine(g, ipen, cx + half, cy - half, cx - half, cy + half);
                }
            }
            GdipDeletePen(ipen);
        }

        // 右上角柔和 × 关闭按钮
        let cr = &st.close_x_rect;
        if st.hover == Some(ModernBtn::CloseX) {
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                add_round_rect_path(
                    path,
                    cr.left as f32,
                    cr.top as f32,
                    (cr.right - cr.left) as f32,
                    (cr.bottom - cr.top) as f32,
                    scale(6, dpi) as f32,
                );
                let mut f: *mut GpSolidFill = null_mut();
                if GdipCreateSolidFill(colorref_to_argb(st.hover_col), &mut f) == 0 && !f.is_null() {
                    GdipFillPath(g, f as *mut GpBrush, path);
                    GdipDeleteBrush(f as *mut GpBrush);
                }
                GdipDeletePath(path);
            }
        }
        let mut xpen: *mut GpPen = null_mut();
        let xcol = if st.hover == Some(ModernBtn::CloseX) {
            st.text_col
        } else {
            st.muted_col
        };
        if GdipCreatePen1(colorref_to_argb(xcol), (1.35 * u).max(1.2), UnitPixel, &mut xpen) == 0
            && !xpen.is_null()
        {
            GdipSetPenStartCap(xpen, LineCapRound);
            GdipSetPenEndCap(xpen, LineCapRound);
            let cx = (cr.left + cr.right) as f32 * 0.5;
            let cy = (cr.top + cr.bottom) as f32 * 0.5;
            let half = 4.2 * u;
            GdipDrawLine(g, xpen, cx - half, cy - half, cx + half, cy + half);
            GdipDrawLine(g, xpen, cx + half, cy - half, cx - half, cy + half);
            GdipDeletePen(xpen);
        }

        // URL / 文件路径圆角卡片
        if let Some(dr) = &st.detail_rect {
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                add_round_rect_path(
                    path,
                    dr.left as f32 + 0.5,
                    dr.top as f32 + 0.5,
                    (dr.right - dr.left - 1).max(1) as f32,
                    (dr.bottom - dr.top - 1).max(1) as f32,
                    scale(8, dpi) as f32,
                );
                let mut f: *mut GpSolidFill = null_mut();
                if GdipCreateSolidFill(colorref_to_argb(st.detail_col), &mut f) == 0 && !f.is_null()
                {
                    GdipFillPath(g, f as *mut GpBrush, path);
                    GdipDeleteBrush(f as *mut GpBrush);
                }
                let mut pen: *mut GpPen = null_mut();
                if GdipCreatePen1(colorref_to_argb(st.border_col), 1.0, UnitPixel, &mut pen) == 0
                    && !pen.is_null()
                {
                    GdipDrawPath(g, pen, path);
                    GdipDeletePen(pen);
                }
                GdipDeletePath(path);
            }
        }

        // 辅助绘制圆角按钮背景
        let draw_btn_box = |g: *mut GpGraphics,
                            rc: &RECT,
                            fill: u32,
                            border: Option<u32>| {
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                add_round_rect_path(
                    path,
                    rc.left as f32 + 0.5,
                    rc.top as f32 + 0.5,
                    (rc.right - rc.left - 1).max(1) as f32,
                    (rc.bottom - rc.top - 1).max(1) as f32,
                    scale(7, dpi) as f32,
                );
                let mut f: *mut GpSolidFill = null_mut();
                if GdipCreateSolidFill(colorref_to_argb(fill), &mut f) == 0 && !f.is_null() {
                    GdipFillPath(g, f as *mut GpBrush, path);
                    GdipDeleteBrush(f as *mut GpBrush);
                }
                if let Some(bcol) = border {
                    let mut pen: *mut GpPen = null_mut();
                    if GdipCreatePen1(colorref_to_argb(bcol), 1.0, UnitPixel, &mut pen) == 0
                        && !pen.is_null()
                    {
                        GdipDrawPath(g, pen, path);
                        GdipDeletePen(pen);
                    }
                }
                GdipDeletePath(path);
            }
        };

        if let Some(rc) = &st.copy_rect {
            let (bg, bd) = if st.copied {
                if st.is_dark {
                    (rgb(22, 54, 38), rgb(52, 130, 82))
                } else {
                    (rgb(232, 248, 238), rgb(134, 212, 162))
                }
            } else if st.hover == Some(ModernBtn::Copy) {
                (st.hover_col, blend_color(st.border_col, st.text_col, 0.2))
            } else {
                (st.card_col, st.border_col)
            };
            draw_btn_box(g, rc, bg, Some(bd));
        }

        if let Some(rc) = &st.cancel_rect {
            let bg = if st.hover == Some(ModernBtn::Cancel) {
                st.hover_col
            } else {
                st.card_col
            };
            draw_btn_box(g, rc, bg, Some(st.border_col));
        }

        let confirm_bg = if st.hover == Some(ModernBtn::Confirm) {
            if st.is_dark {
                rgb(255, 255, 255)
            } else {
                rgb(52, 52, 52)
            }
        } else {
            st.accent_col
        };
        draw_btn_box(g, &st.confirm_rect, confirm_bg, None);

        GdipDeleteGraphics(g);
    }

    // 阶段 2：纯 GDI 绘制全部文字
    SetBkMode(mem_dc, TRANSPARENT as i32);

    let old_f = SelectObject(mem_dc, st.bold_font);
    SetTextColor(mem_dc, st.text_col);
    let mut title_w = to_wide(&st.title);
    let mut trc = st.header_rect;
    DrawTextW(
        mem_dc,
        title_w.as_mut_ptr(),
        -1,
        &mut trc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    SelectObject(mem_dc, st.font);
    SetTextColor(mem_dc, st.muted_col);
    let mut body_w = to_wide(&st.body);
    let mut brc = st.body_rect;
    DrawTextW(
        mem_dc,
        body_w.as_mut_ptr(),
        -1,
        &mut brc,
        DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
    );

    if let (Some(detail), Some(dr)) = (&st.detail, &st.detail_rect) {
        SelectObject(mem_dc, st.small_font);
        SetTextColor(mem_dc, st.text_col);
        let pad_h = scale(12, dpi);
        let pad_v = scale(9, dpi);
        let mut drc = RECT {
            left: dr.left + pad_h,
            top: dr.top + pad_v,
            right: dr.right - pad_h,
            bottom: dr.bottom - pad_v,
        };
        let mut detail_w = to_wide(detail);
        DrawTextW(
            mem_dc,
            detail_w.as_mut_ptr(),
            -1,
            &mut drc,
            DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
    }

    SelectObject(mem_dc, st.font);
    if let (Some(rc), Some(label)) = (&st.copy_rect, &st.copy_label) {
        let txt = if st.copied { "已复制 ✓" } else { label.as_str() };
        SetTextColor(
            mem_dc,
            if st.copied {
                if st.is_dark {
                    rgb(74, 222, 128)
                } else {
                    rgb(22, 163, 74)
                }
            } else {
                st.text_col
            },
        );
        let mut wtxt = to_wide(txt);
        let mut r = *rc;
        DrawTextW(
            mem_dc,
            wtxt.as_mut_ptr(),
            -1,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    if let (Some(rc), Some(label)) = (&st.cancel_rect, &st.cancel_label) {
        SetTextColor(mem_dc, st.text_col);
        let mut wtxt = to_wide(label);
        let mut r = *rc;
        DrawTextW(
            mem_dc,
            wtxt.as_mut_ptr(),
            -1,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    let confirm_fg = if st.is_dark {
        rgb(20, 21, 24)
    } else {
        rgb(255, 255, 255)
    };
    SetTextColor(mem_dc, confirm_fg);
    let mut ctxt = to_wide(&st.confirm_label);
    let mut crc = st.confirm_rect;
    DrawTextW(
        mem_dc,
        ctxt.as_mut_ptr(),
        -1,
        &mut crc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    SelectObject(mem_dc, old_f);
    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe extern "system" fn modern_dialog_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ModernDialogState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            let cur = if st.hover.is_some() { IDC_HAND } else { IDC_ARROW };
            SetCursor(LoadCursorW(null_mut(), cur));
            1
        }
        WM_TIMER if wparam == TIMER_MODERN_DIALOG_FADE => {
            let Some(start) = st.fade_start else {
                KillTimer(hwnd, TIMER_MODERN_DIALOG_FADE);
                return 0;
            };
            let t = (start.elapsed().as_secs_f32() * 1000.0 / MODERN_DIALOG_FADE_MS).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let alpha = (36.0 + 219.0 * eased).round().clamp(36.0, 255.0) as u8;
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            if t >= 1.0 {
                st.fade_start = None;
                KillTimer(hwnd, TIMER_MODERN_DIALOG_FADE);
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }
            0
        }
        WM_MOUSEMOVE => {
            if !st.tracking_leave {
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
                st.tracking_leave = true;
            }
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let hit = modern_dialog_hit(st, x, y);
            if hit != st.hover {
                st.hover = hit;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            st.tracking_leave = false;
            if st.hover.is_some() {
                st.hover = None;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            match modern_dialog_hit(st, x, y) {
                Some(ModernBtn::Confirm) => {
                    st.confirmed = true;
                    st.done = true;
                }
                Some(ModernBtn::Cancel) | Some(ModernBtn::CloseX) => {
                    st.confirmed = false;
                    st.done = true;
                }
                Some(ModernBtn::Copy) => {
                    if let Some(detail) = &st.detail {
                        if crate::selection::write_text_to_clipboard(detail) {
                            st.copied = true;
                            InvalidateRect(hwnd, null_mut(), 0);
                        }
                    }
                }
                None => {}
            }
            0
        }
        WM_KEYDOWN => {
            match wparam as u16 {
                VK_ESCAPE => {
                    st.confirmed = false;
                    st.done = true;
                }
                VK_RETURN => {
                    st.confirmed = true;
                    st.done = true;
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            st.confirmed = false;
            st.done = true;
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_modern_dialog(hdc, hwnd, st);
            EndPaint(hwnd, &ps);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_MODERN_DIALOG_FADE);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_modern_dialog(owner: HWND, spec: ModernDialogSpec<'_>) -> bool {
    ensure_modern_dialog_class();
    let dpi = spec.dpi.max(96);
    let is_dark = spec.is_dark;
    let p = crate::ui_theme::ui_palette(if is_dark { Theme::Dark } else { Theme::Light });
    let card_col = p.surface;
    let footer_col = p.bg;
    let hover_col = p.hover;
    let detail_col = if is_dark {
        blend_color(p.surface, p.bg, 0.55)
    } else {
        p.bg
    };
    let text_col = p.text;
    let muted_col = p.muted;
    let border_col = p.border;
    let accent_col = p.accent;

    let font = create_dialog_font(dpi, 13, FW_NORMAL as i32);
    let bold_font = create_dialog_font(dpi, 15, FW_BOLD as i32);
    let small_font = create_dialog_font(dpi, 12, FW_NORMAL as i32);
    let card_brush = CreateSolidBrush(card_col);
    let footer_brush = CreateSolidBrush(footer_col);

    let dlg_w = scale(452, dpi);
    let pad_x = scale(22, dpi);
    let text_x = pad_x + scale(48, dpi);
    let close_sz = scale(26, dpi);
    let close_x_rect = RECT {
        left: dlg_w - scale(14, dpi) - close_sz,
        top: scale(14, dpi),
        right: dlg_w - scale(14, dpi),
        bottom: scale(14, dpi) + close_sz,
    };
    let header_rect = RECT {
        left: text_x,
        top: scale(20, dpi),
        right: close_x_rect.left - scale(8, dpi),
        bottom: scale(44, dpi),
    };

    let body_w = (dlg_w - text_x - pad_x).max(scale(200, dpi));
    let mut body_h = scale(22, dpi);
    let mut detail_box_h = 0i32;
    let hdc = GetDC(null_mut());
    if !hdc.is_null() {
        let old_f = SelectObject(hdc, font);
        let mut mr = RECT {
            left: 0,
            top: 0,
            right: body_w,
            bottom: 0,
        };
        let mut bw = to_wide(spec.body);
        DrawTextW(
            hdc,
            bw.as_mut_ptr(),
            -1,
            &mut mr,
            DT_CALCRECT | DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
        body_h = (mr.bottom - mr.top).max(scale(20, dpi)).min(scale(260, dpi));

        if let Some(detail) = spec.detail {
            SelectObject(hdc, small_font);
            let inner_w = (dlg_w - pad_x * 2 - scale(24, dpi)).max(scale(200, dpi));
            let mut dr = RECT {
                left: 0,
                top: 0,
                right: inner_w,
                bottom: 0,
            };
            let mut dw = to_wide(detail);
            DrawTextW(
                hdc,
                dw.as_mut_ptr(),
                -1,
                &mut dr,
                DT_CALCRECT | DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
            );
            detail_box_h = ((dr.bottom - dr.top) + scale(18, dpi))
                .max(scale(36, dpi))
                .min(scale(140, dpi));
        }
        SelectObject(hdc, old_f);
        ReleaseDC(null_mut(), hdc);
    }

    let body_top = header_rect.bottom + scale(4, dpi);
    let body_rect = RECT {
        left: text_x,
        top: body_top,
        right: dlg_w - pad_x,
        bottom: body_top + body_h,
    };

    let mut cur_y = body_rect.bottom.max(scale(56, dpi));
    let detail_rect = if detail_box_h > 0 {
        let top = cur_y + scale(14, dpi);
        let rc = RECT {
            left: pad_x,
            top,
            right: dlg_w - pad_x,
            bottom: top + detail_box_h,
        };
        cur_y = rc.bottom;
        Some(rc)
    } else {
        None
    };

    let footer_y = cur_y + scale(20, dpi);
    let footer_h = scale(54, dpi);
    let dlg_h = footer_y + footer_h;

    let btn_h = scale(32, dpi);
    let btn_y = footer_y + (footer_h - btn_h) / 2;
    let confirm_w = if spec.confirm_label.chars().count() >= 4 {
        scale(96, dpi)
    } else {
        scale(80, dpi)
    };
    let confirm_rect = RECT {
        left: dlg_w - pad_x - confirm_w,
        top: btn_y,
        right: dlg_w - pad_x,
        bottom: btn_y + btn_h,
    };
    let cancel_rect = spec.cancel_label.map(|_| {
        let cw = scale(76, dpi);
        RECT {
            left: confirm_rect.left - scale(8, dpi) - cw,
            top: btn_y,
            right: confirm_rect.left - scale(8, dpi),
            bottom: btn_y + btn_h,
        }
    });
    let copy_rect = if spec.detail.is_some() && spec.copy_label.is_some() {
        let cpw = scale(92, dpi);
        Some(RECT {
            left: pad_x,
            top: btn_y,
            right: pad_x + cpw,
            bottom: btn_y + btn_h,
        })
    } else {
        None
    };

    let mut owner_rc = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    if !owner.is_null() {
        let _ = GetWindowRect(owner, &mut owner_rc);
    }
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let hmon = MonitorFromRect(&owner_rc, MONITOR_DEFAULTTONEAREST);
    if !hmon.is_null() {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            work = mi.rcWork;
        }
    }
    let cx = (owner_rc.left + owner_rc.right) / 2;
    let cy = (owner_rc.top + owner_rc.bottom) / 2;
    let x = (cx - dlg_w / 2).clamp(work.left + 8, (work.right - dlg_w - 8).max(work.left + 8));
    let y = (cy - dlg_h / 2).clamp(work.top + 8, (work.bottom - dlg_h - 8).max(work.top + 8));

    let state = Box::new(ModernDialogState {
        tone: spec.tone,
        title: spec.title.to_string(),
        body: spec.body.to_string(),
        detail: spec.detail.map(str::to_owned),
        copy_label: spec.copy_label.map(str::to_owned),
        copied: false,
        confirm_label: spec.confirm_label.to_string(),
        cancel_label: spec.cancel_label.map(str::to_owned),
        is_dark,
        dpi,
        card_col,
        detail_col,
        text_col,
        muted_col,
        border_col,
        accent_col,
        hover_col,
        card_brush,
        footer_brush,
        font,
        bold_font,
        small_font,
        header_rect,
        body_rect,
        detail_rect,
        footer_y,
        close_x_rect,
        copy_rect,
        cancel_rect,
        confirm_rect,
        hover: None,
        tracking_leave: false,
        fade_start: Some(std::time::Instant::now()),
        confirmed: false,
        done: false,
    });
    let state_ptr: *mut ModernDialogState = Box::into_raw(state);
    let hinst = GetModuleHandleW(null_mut());
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        to_wide(MODERN_DIALOG_CLASS).as_ptr(),
        to_wide(spec.title).as_ptr(),
        WS_POPUP,
        x,
        y,
        dlg_w,
        dlg_h,
        owner,
        null_mut(),
        hinst,
        state_ptr as *const _,
    );
    if hwnd.is_null() {
        drop(Box::from_raw(state_ptr));
        DeleteObject(card_brush);
        DeleteObject(footer_brush);
        DeleteObject(font);
        DeleteObject(bold_font);
        DeleteObject(small_font);
        return false;
    }

    let dark: i32 = if is_dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark as *const _ as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner: u32 = DWMWCP_ROUND as u32;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner as *const _ as *const _,
        std::mem::size_of::<u32>() as u32,
    );
    let border = border_col;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR as u32,
        &border as *const _ as *const _,
        std::mem::size_of::<u32>() as u32,
    );

    let animations_enabled = system_animations_enabled();
    if !owner.is_null() {
        EnableWindow(owner, 0);
    }
    if animations_enabled {
        SetLayeredWindowAttributes(hwnd, 0, 36, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        force_foreground_window(hwnd);
        SetTimer(hwnd, TIMER_MODERN_DIALOG_FADE, 10, None);
    } else {
        (*state_ptr).fade_start = None;
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        force_foreground_window(hwnd);
    }

    let mut msg: MSG = std::mem::zeroed();
    loop {
        if (*state_ptr).done {
            break;
        }
        let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
        if ret <= 0 {
            if ret == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    DestroyWindow(hwnd);
    let state = Box::from_raw(state_ptr);
    let confirmed = state.confirmed;
    if !owner.is_null() {
        EnableWindow(owner, 1);
        force_foreground_window(owner);
    }
    DeleteObject(card_brush);
    DeleteObject(footer_brush);
    DeleteObject(font);
    DeleteObject(bold_font);
    DeleteObject(small_font);
    confirmed
}

fn format_byte_size_label(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB（{} 字节）", bytes as f64 / (1024.0 * 1024.0), bytes)
    } else if bytes >= 1024 {
        format!("{:.1} KB（{} 字节）", bytes as f64 / 1024.0, bytes)
    } else {
        format!("{} 字节", bytes)
    }
}

fn parse_dav_backup_success(msg: &str) -> Option<(String, Option<String>)> {
    let mut lines = msg.lines().map(str::trim).filter(|l| !l.is_empty());
    let _first = lines.next()?;
    let url = lines.next()?;
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let size_label = lines.next().and_then(|s| {
        let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        digits.parse::<usize>().ok().map(format_byte_size_label)
    });
    Some((url.to_string(), size_label))
}

unsafe fn apply_config_import(
    hwnd: HWND,
    state_ptr: *mut SettingsState,
    text: &str,
    confirm_msg: &str,
    detail: Option<&str>,
    title: &str,
) {
    let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
    if let Err(err) = crate::config::validate_config_ini(text) {
        show_modern_dialog(
            hwnd,
            ModernDialogSpec {
                tone: NoticeTone::Error,
                title,
                body: &format!("备份文件校验失败：{err}"),
                detail: None,
                copy_label: None,
                confirm_label: "知道了",
                cancel_label: None,
                is_dark,
                dpi,
            },
        );
        return;
    }
    let confirmed = show_modern_dialog(
        hwnd,
        ModernDialogSpec {
            tone: NoticeTone::Warning,
            title,
            body: confirm_msg,
            detail,
            copy_label: None,
            confirm_label: "确认覆盖",
            cancel_label: Some("取消"),
            is_dark,
            dpi,
        },
    );
    if !confirmed {
        return;
    }
    let cfg_path = (*state_ptr).cfg_path.clone();
    if cfg_path.exists() {
        let _ = std::fs::copy(&cfg_path, cfg_path.with_extension("ini.bak"));
    }
    if let Err(e) = crate::config::atomic_write_string(&cfg_path, text) {
        show_modern_dialog(
            hwnd,
            ModernDialogSpec {
                tone: NoticeTone::Error,
                title,
                body: &format!("写入配置文件失败：{e}"),
                detail: None,
                copy_label: None,
                confirm_label: "知道了",
                cancel_label: None,
                is_dark,
                dpi,
            },
        );
        return;
    }
    let state = &mut *state_ptr;
    state.imported_config = true;
    state.done = true;
}

unsafe fn handle_export_config(hwnd: HWND, cfg_path: &Path, is_dark: bool, dpi: u32) {
    let mut path = vec![0u16; 32768];
    let default_name = to_wide(&format!(
        "TopPeek-config-backup-{}.ini",
        local_timestamp_compact()
    ));
    path[..default_name.len()].copy_from_slice(&default_name);
    let filter = to_wide("配置文件 (*.ini)\0*.ini\0所有文件 (*.*)\0*.*\0");
    let title = to_wide("导出配置备份");
    let def_ext = to_wide("ini");
    let mut picker = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrDefExt: def_ext.as_ptr(),
        Flags: OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..std::mem::zeroed()
    };
    EnableWindow(hwnd, 0);
    let picked = GetSaveFileNameW(&mut picker) != 0;
    EnableWindow(hwnd, 1);
    if !picked {
        let code = CommDlgExtendedError();
        if code != 0 {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "导出配置备份",
                    body: &format!("无法打开保存窗口（错误码 {code:#x}）。"),
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
        } else {
            force_foreground_window(hwnd);
        }
        return;
    }
    let len = path.iter().position(|&ch| ch == 0).unwrap_or(path.len());
    let dest = PathBuf::from(OsString::from_wide(&path[..len]));
    match std::fs::copy(cfg_path, &dest) {
        Ok(bytes) => {
            let dest_str = dest.display().to_string();
            let body = format!(
                "本地配置备份已保存（{}）。",
                format_byte_size_label(bytes as usize)
            );
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Success,
                    title: "导出配置成功",
                    body: &body,
                    detail: Some(&dest_str),
                    copy_label: Some("复制路径"),
                    confirm_label: "完成",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
        }
        Err(e) => {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "导出配置失败",
                    body: &format!("无法写入备份文件：{e}"),
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
        }
    }
}

unsafe fn handle_import_config(hwnd: HWND, state_ptr: *mut SettingsState) {
    let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
    let mut path = vec![0u16; 32768];
    let filter = to_wide("配置文件 (*.ini)\0*.ini\0所有文件 (*.*)\0*.*\0");
    let title = to_wide("导入配置备份");
    let mut picker = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..std::mem::zeroed()
    };
    EnableWindow(hwnd, 0);
    let picked = GetOpenFileNameW(&mut picker) != 0;
    EnableWindow(hwnd, 1);
    if !picked {
        let code = CommDlgExtendedError();
        if code != 0 {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "导入配置备份",
                    body: &format!("无法打开文件选择窗口（错误码 {code:#x}）。"),
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
        } else {
            force_foreground_window(hwnd);
        }
        return;
    }
    let len = path.iter().position(|&ch| ch == 0).unwrap_or(path.len());
    let src = PathBuf::from(OsString::from_wide(&path[..len]));
    let meta = match std::fs::metadata(&src) {
        Ok(m) => m,
        Err(e) => {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "导入配置备份",
                    body: &format!("无法读取备份文件信息：{e}"),
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
            return;
        }
    };
    if meta.len() > 2 * 1024 * 1024 {
        show_modern_dialog(
            hwnd,
            ModernDialogSpec {
                tone: NoticeTone::Error,
                title: "导入配置备份",
                body: "配置文件超过 2 MB 大小限制，已取消导入。",
                detail: None,
                copy_label: None,
                confirm_label: "知道了",
                cancel_label: None,
                is_dark,
                dpi,
            },
        );
        return;
    }
    let text = match std::fs::read_to_string(&src) {
        Ok(t) => t,
        Err(e) => {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "导入配置备份",
                    body: &format!("配置文件必须为 UTF-8 编码：{e}"),
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
            return;
        }
    };
    let src_display = src.display().to_string();
    apply_config_import(
        hwnd,
        state_ptr,
        &text,
        "确定用所选备份覆盖当前配置吗？原配置将自动备份为 config.ini.bak，导入后将关闭设置窗口并立即重载生效。",
        Some(&src_display),
        "导入配置备份",
    );
}

unsafe fn run_on_worker_pumping<T: Send + 'static>(
    hwnd: HWND,
    job: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    if std::thread::Builder::new()
        .name("dav-config-io".into())
        .spawn(move || {
            let _ = tx.send(job());
        })
        .is_err()
    {
        return None;
    }
    let mut msg: MSG = std::mem::zeroed();
    loop {
        match rx.try_recv() {
            Ok(val) => return Some(val),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        while windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
            &mut msg,
            null_mut(),
            0,
            0,
            windows_sys::Win32::UI::WindowsAndMessaging::PM_REMOVE,
        ) != 0
        {
            if msg.message == windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT {
                PostQuitMessage(msg.wParam as i32);
                return None;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) == 0 {
            return None;
        }
        windows_sys::Win32::System::Threading::Sleep(15);
    }
}

unsafe fn handle_dav_backup_config(hwnd: HWND, cfg_path: &Path, is_dark: bool, dpi: u32) {
    let cfg_path_owned = cfg_path.to_path_buf();
    EnableWindow(hwnd, 0);
    let res = run_on_worker_pumping(hwnd, move || dav_sync::backup_config(&cfg_path_owned));
    if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) == 0 {
        return;
    }
    EnableWindow(hwnd, 1);
    let Some(res) = res else {
        return;
    };
    match res {
        Ok(ok) => {
            if let Some((url, size_opt)) = parse_dav_backup_success(&ok) {
                let body = match size_opt {
                    Some(sz) => format!("配置已上传至云端（{sz}），可随时在「高级」页一键恢复。"),
                    None => "配置已安全上传至云端，可随时在「高级」页一键恢复。".to_string(),
                };
                show_modern_dialog(
                    hwnd,
                    ModernDialogSpec {
                        tone: NoticeTone::Success,
                        title: "WebDAV 备份成功",
                        body: &body,
                        detail: Some(&url),
                        copy_label: Some("复制链接"),
                        confirm_label: "完成",
                        cancel_label: None,
                        is_dark,
                        dpi,
                    },
                );
            } else {
                show_modern_dialog(
                    hwnd,
                    ModernDialogSpec {
                        tone: NoticeTone::Success,
                        title: "WebDAV 备份成功",
                        body: &ok,
                        detail: None,
                        copy_label: None,
                        confirm_label: "完成",
                        cancel_label: None,
                        is_dark,
                        dpi,
                    },
                );
            }
        }
        Err(err) => {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "WebDAV 备份失败",
                    body: &err,
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
        }
    }
}

unsafe fn handle_dav_restore_config(hwnd: HWND, state_ptr: *mut SettingsState) {
    let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
    EnableWindow(hwnd, 0);
    let res = run_on_worker_pumping(hwnd, dav_sync::download_config_backup);
    if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) == 0 {
        return;
    }
    EnableWindow(hwnd, 1);
    let Some(res) = res else {
        return;
    };
    let (text, remote_url) = match res {
        Ok(pair) => pair,
        Err(err) => {
            show_modern_dialog(
                hwnd,
                ModernDialogSpec {
                    tone: NoticeTone::Error,
                    title: "WebDAV 恢复失败",
                    body: &err,
                    detail: None,
                    copy_label: None,
                    confirm_label: "知道了",
                    cancel_label: None,
                    is_dark,
                    dpi,
                },
            );
            return;
        }
    };
    apply_config_import(
        hwnd,
        state_ptr,
        &text,
        "已从 WebDAV 获取最新备份，确定覆盖当前配置吗？原配置将自动备份为 config.ini.bak，恢复后将关闭设置窗口并立即重载生效。",
        Some(&remote_url),
        "WebDAV 恢复配置",
    );
}

unsafe fn open_script_directory(hwnd: HWND, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("无法创建脚本目录 {}：{e}", dir.display()))?;
    let result = ShellExecuteW(
        hwnd,
        to_wide("open").as_ptr(),
        to_wide(&dir.to_string_lossy()).as_ptr(),
        null_mut(),
        null_mut(),
        SW_SHOWNORMAL,
    );
    if result as isize <= 32 {
        return Err(format!("无法打开脚本目录：{}", dir.display()));
    }
    Ok(())
}

/// 文件选择和确认窗口会运行嵌套消息循环，不持有 SettingsState 的引用。
unsafe fn install_script_dialog(
    hwnd: HWND,
    dir: &Path,
    is_dark: bool,
    dpi: u32,
) -> Result<(), String> {
    let mut path = vec![0u16; 32768];
    let filter = to_wide("油猴脚本 (*.user.js)\0*.user.js\0");
    let title = to_wide("安装油猴脚本");
    let mut picker = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..std::mem::zeroed()
    };
    if GetOpenFileNameW(&mut picker) == 0 {
        return match CommDlgExtendedError() {
            0 => Ok(()), // 用户取消
            code => Err(format!("无法打开文件选择窗口（错误码 {code:#x}）。")),
        };
    }
    let len = path.iter().position(|&ch| ch == 0).unwrap_or(path.len());
    let source = PathBuf::from(OsString::from_wide(&path[..len]));
    let installed = install_user_script(&source, dir, |script, replacing| {
        let action = if replacing {
            "替换已有的同名脚本"
        } else {
            "安装此脚本"
        };
        let body = format!(
            "是否{action}？脚本可读取和修改匹配页面的内容，请仅安装可信来源（仅支持 WebView2）。"
        );
        let detail = format!(
            "名称：{} ({})\n文件：{}\n匹配：{}",
            script.name,
            script.version,
            script.file_name,
            script.matches.join("，")
        );
        show_modern_dialog(
            hwnd,
            ModernDialogSpec {
                tone: NoticeTone::Warning,
                title: "安装油猴脚本",
                body: &body,
                detail: Some(&detail),
                copy_label: None,
                confirm_label: "确认安装",
                cancel_label: Some("取消"),
                is_dark,
                dpi,
            },
        )
    })?;
    if let Some(dest) = installed {
        let dest_str = dest.display().to_string();
        show_modern_dialog(
            hwnd,
            ModernDialogSpec {
                tone: NoticeTone::Success,
                title: "油猴脚本已安装",
                body: "请从系统托盘重启 TopPeek 后打开匹配网站生效。如当前使用 Edge 模式，请先在「高级」页切换为 WebView2。",
                detail: Some(&dest_str),
                copy_label: Some("复制路径"),
                confirm_label: "完成",
                cancel_label: None,
                is_dark,
                dpi,
            },
        );
    }
    Ok(())
}

unsafe fn pick_download_dir(
    hwnd: HWND,
    initial_dir: Option<&Path>,
) -> windows::core::Result<Option<String>> {
    use windows::core::{w, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND as ComHwnd};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
        FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetOptions(
        dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
    )?;
    dialog.SetTitle(w!("选择下载目录"))?;
    if let Some(path) = initial_dir.filter(|path| path.is_dir()) {
        let path = to_wide(&path.to_string_lossy());
        if let Ok(item) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(path.as_ptr()), None)
        {
            let _ = dialog.SetFolder(&item);
        }
    }
    match dialog.Show(ComHwnd(hwnd)) {
        Err(err) if err.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
        result => result?,
    }
    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    Ok(Some(crate::webview_host::take_pwstr(path)).filter(|path| !path.is_empty()))
}

#[derive(Clone, Copy)]
struct SubDlgPalette {
    is_dark: bool,
    sidebar_bg: u32,
    card_bg: u32,
    input_bg: u32,
    text: u32,
    muted: u32,
    error: u32,
    border: u32,
    accent: u32,
    hover: u32,
}

fn subdlg_palette(dark_mode: bool) -> SubDlgPalette {
    let p = crate::ui_theme::ui_palette(if dark_mode { Theme::Dark } else { Theme::Light });
    SubDlgPalette {
        is_dark: dark_mode,
        sidebar_bg: p.bg,
        card_bg: p.surface,
        input_bg: if dark_mode { rgb(34, 37, 43) } else { p.surface },
        text: p.text,
        muted: p.muted,
        error: p.danger,
        border: p.border,
        accent: p.accent,
        hover: p.hover,
    }
}

struct SubDlgHoverTag {
    old_proc: isize,
    hovered: bool,
    tracking: bool,
}

unsafe fn subdlg_draw_round_box(
    g: *mut GpGraphics,
    rc: &RECT,
    radius: f32,
    fill: Option<u32>,
    border: Option<u32>,
) {
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return;
    }
    add_round_rect_path(
        path,
        rc.left as f32 + 0.5,
        rc.top as f32 + 0.5,
        (w - 1.0).max(1.0),
        (h - 1.0).max(1.0),
        radius,
    );
    if let Some(col) = fill {
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(colorref_to_argb(col), &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(g, brush as *mut GpBrush, path);
            GdipDeleteBrush(brush as *mut GpBrush);
        }
    }
    if let Some(col) = border {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(colorref_to_argb(col), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe extern "system" fn subdlg_hover_btn_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tag_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SubDlgHoverTag;
    if tag_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let tag = &mut *tag_ptr;
    let old_proc = tag.old_proc;
    match msg {
        WM_MOUSEMOVE => {
            if !tag.tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                tag.tracking = true;
            }
            if !tag.hovered {
                tag.hovered = true;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        WM_MOUSELEAVE => {
            tag.tracking = false;
            if tag.hovered {
                tag.hovered = false;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        _ => {}
    }
    let orig: WNDPROC = std::mem::transmute(old_proc);
    CallWindowProcW(orig, hwnd, msg, wparam, lparam)
}

unsafe fn subdlg_attach_hover(tags: &mut Vec<*mut SubDlgHoverTag>, hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let old_proc = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
    let tag = Box::into_raw(Box::new(SubDlgHoverTag {
        old_proc,
        hovered: false,
        tracking: false,
    }));
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, tag as isize);
    SetWindowLongPtrW(
        hwnd,
        GWLP_WNDPROC,
        subdlg_hover_btn_proc as *const () as isize,
    );
    tags.push(tag);
}

unsafe fn subdlg_btn_hovered(hwnd: HWND) -> bool {
    let tag_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const SubDlgHoverTag;
    !tag_ptr.is_null() && (*tag_ptr).hovered
}

#[allow(clippy::too_many_arguments)]
unsafe fn subdlg_paint_button(
    pal: SubDlgPalette,
    outer_bg_brush: HBRUSH,
    font: HFONT,
    dpi: u32,
    dis: &DRAWITEMSTRUCT,
    is_primary: bool,
    is_danger: bool,
    on_sidebar: bool,
) {
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    if mem_dc.is_null() {
        return;
    }
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if bmp.is_null() {
        DeleteDC(mem_dc);
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local_rc, outer_bg_brush);

    let hovered = subdlg_btn_hovered(dis.hwndItem);
    let pressed = (dis.itemState & ODS_SELECTED) != 0;
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let radius = scale(6, dpi) as f32;

    let (fill, border, fg) = if is_primary {
        let bg = if pal.is_dark {
            if pressed {
                rgb(218, 222, 228)
            } else if hovered {
                rgb(255, 255, 255)
            } else {
                pal.accent
            }
        } else if pressed {
            rgb(48, 48, 48)
        } else if hovered {
            rgb(52, 52, 52)
        } else {
            pal.accent
        };
        let fg = if pal.is_dark {
            rgb(20, 21, 24)
        } else {
            rgb(255, 255, 255)
        };
        (bg, None, fg)
    } else if is_danger && (hovered || pressed) && !disabled {
        let bg = if pal.is_dark {
            rgb(64, 30, 32)
        } else {
            rgb(253, 236, 236)
        };
        (bg, Some(pal.error), pal.error)
    } else {
        let _ = on_sidebar;
        let bg = if pressed || hovered {
            pal.hover
        } else {
            pal.card_bg
        };
        let fg = if disabled { pal.muted } else { pal.text };
        (bg, Some(pal.border), fg)
    };

    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        subdlg_draw_round_box(g, &local_rc, radius, Some(fill), border);
        GdipDeleteGraphics(g);
    }

    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, font);
    SetTextColor(mem_dc, fg);
    let text = get_text(dis.hwndItem);
    let mut wide = to_wide(&text);
    let mut text_rc = local_rc;
    DrawTextW(
        mem_dc,
        wide.as_mut_ptr(),
        -1,
        &mut text_rc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(mem_dc, old_font);

    BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

#[allow(clippy::too_many_arguments)]
unsafe fn subdlg_paint_list_card(
    pal: SubDlgPalette,
    sidebar_brush: HBRUSH,
    font: HFONT,
    bold_font: HFONT,
    small_font: HFONT,
    dpi: u32,
    dis: &DRAWITEMSTRUCT,
    title: &str,
    badge: Option<(&str, bool)>,
) {
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    if mem_dc.is_null() {
        return;
    }
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if bmp.is_null() {
        DeleteDC(mem_dc);
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local_rc, sidebar_brush);

    let selected = (dis.itemState & ODS_SELECTED) != 0;
    let gap = scale(4, dpi);
    let card_rc = RECT {
        left: scale(2, dpi),
        top: scale(1, dpi),
        right: (w - scale(2, dpi)).max(scale(4, dpi)),
        bottom: (h - gap).max(scale(16, dpi)),
    };
    let card_h = card_rc.bottom - card_rc.top;
    let radius = scale(7, dpi) as f32;

    // 预测量右侧徽章宽度（在 GDI+ 之前）
    let badge_layout = badge.map(|(btext, is_pill)| {
        let old_f = SelectObject(mem_dc, small_font);
        let wide_b = to_wide(btext);
        let mut sz: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(
            mem_dc,
            wide_b.as_ptr(),
            (wide_b.len().saturating_sub(1)) as i32,
            &mut sz,
        );
        SelectObject(mem_dc, old_f);
        let max_bw = ((card_rc.right - card_rc.left) / 2).max(scale(40, dpi));
        let pad_x = if is_pill { scale(7, dpi) } else { scale(2, dpi) };
        let bw = (sz.cx + pad_x * 2).min(max_bw);
        let bh = scale(20, dpi).min((card_h - scale(8, dpi)).max(scale(16, dpi)));
        let by = card_rc.top + (card_h - bh) / 2;
        let bx = card_rc.right - scale(8, dpi) - bw;
        (
            RECT {
                left: bx,
                top: by,
                right: bx + bw,
                bottom: by + bh,
            },
            btext.to_string(),
            is_pill,
        )
    });

    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
        if selected {
            subdlg_draw_round_box(g, &card_rc, radius, Some(pal.card_bg), Some(pal.border));
            // 左侧 3 DIP 强调圆角竖条
            let bar_w = scale(3, dpi).max(2);
            let bar_h = (card_h - scale(14, dpi)).max(scale(12, dpi));
            let bar_y = card_rc.top + (card_h - bar_h) / 2;
            let bar_rc = RECT {
                left: card_rc.left + scale(4, dpi),
                top: bar_y,
                right: card_rc.left + scale(4, dpi) + bar_w,
                bottom: bar_y + bar_h,
            };
            subdlg_draw_round_box(g, &bar_rc, bar_w as f32 / 2.0, Some(pal.accent), None);
        } else {
            subdlg_draw_round_box(
                g,
                &card_rc,
                radius,
                Some(blend_color(pal.sidebar_bg, pal.card_bg, 0.35)),
                None,
            );
        }
        if let Some((brc, _, true)) = &badge_layout {
            let pill_bg = if selected {
                pal.hover
            } else {
                blend_color(pal.sidebar_bg, pal.border, 0.45)
            };
            subdlg_draw_round_box(
                g,
                brc,
                scale(5, dpi) as f32,
                Some(pill_bg),
                Some(pal.border),
            );
        }
        GdipDeleteGraphics(g);
    }

    SetBkMode(mem_dc, TRANSPARENT as i32);
    let text_left = card_rc.left + scale(12, dpi);
    let text_right = badge_layout
        .as_ref()
        .map(|(brc, _, _)| brc.left - scale(6, dpi))
        .unwrap_or(card_rc.right - scale(8, dpi));
    if text_right > text_left {
        let old_f = SelectObject(mem_dc, if selected { bold_font } else { font });
        SetTextColor(mem_dc, if selected { pal.text } else { blend_color(pal.text, pal.muted, 0.25) });
        let mut wide_t = to_wide(title);
        let mut trc = RECT {
            left: text_left,
            top: card_rc.top,
            right: text_right,
            bottom: card_rc.bottom,
        };
        DrawTextW(
            mem_dc,
            wide_t.as_mut_ptr(),
            -1,
            &mut trc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(mem_dc, old_f);
    }

    if let Some((brc, btext, is_pill)) = badge_layout {
        let old_f = SelectObject(mem_dc, small_font);
        SetTextColor(mem_dc, if is_pill { pal.text } else { pal.muted });
        let mut wide_b = to_wide(&btext);
        let mut brc_mut = brc;
        DrawTextW(
            mem_dc,
            wide_b.as_mut_ptr(),
            -1,
            &mut brc_mut,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(mem_dc, old_f);
    }

    BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

struct PromptManagerState {
    pal: SubDlgPalette,
    dpi: u32,
    sidebar_w: i32,
    footer_div_y: i32,
    list_item_h: i32,
    name_box: RECT,
    text_box: RECT,
    sidebar_brush: HBRUSH,
    card_brush: HBRUSH,
    input_brush: HBRUSH,
    font: HFONT,
    bold_font: HFONT,
    small_font: HFONT,
    list: HWND,
    name_edit: HWND,
    target_combo: HWND,
    new_chat_combo: HWND,
    text_edit: HWND,
    site_names: Vec<String>,
    prompts: Vec<ScreenshotPrompt>,
    selected: Option<usize>,
    syncing: bool,
    btn_tags: Vec<*mut SubDlgHoverTag>,
    labels: Vec<(RECT, &'static str)>,
    fade: WindowFadeIn,
    done: bool,
    result: Option<Vec<ScreenshotPrompt>>,
}

fn pm_item_badge_text(item: &ScreenshotPrompt) -> Option<String> {
    let site = item
        .target_site
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (site, item.new_chat) {
        (Some(s), PromptNewChatMode::FollowDefault) => Some(s.to_string()),
        (Some(s), PromptNewChatMode::NewChat) => Some(format!("{s} · 新")),
        (Some(s), PromptNewChatMode::CurrentChat) => Some(format!("{s} · 续")),
        (None, PromptNewChatMode::FollowDefault) => None,
        (None, PromptNewChatMode::NewChat) => Some("新会话".to_string()),
        (None, PromptNewChatMode::CurrentChat) => Some("当前会话".to_string()),
    }
}

fn pm_list_item_text(item: &ScreenshotPrompt) -> String {
    let label = item.label.trim();
    let base = if label.is_empty() {
        "（未命名）"
    } else {
        label
    };
    if let Some(badge) = pm_item_badge_text(item) {
        format!("{base}  [{badge}]")
    } else {
        base.to_string()
    }
}

unsafe fn pm_set_multiline(hwnd: HWND, text: &str) {
    let normalized = text
        .replace("\r\n", "\n")
        .replace('\r', "")
        .replace('\n', "\r\n");
    SetWindowTextW(hwnd, to_wide(&normalized).as_ptr());
}

unsafe fn pm_get_multiline(hwnd: HWND) -> String {
    get_text(hwnd).replace("\r\n", "\n").replace('\r', "\n")
}

unsafe fn pm_refresh_list(state: &PromptManagerState) {
    SendMessageW(state.list, LB_RESETCONTENT, 0, 0);
    for item in &state.prompts {
        let shown = pm_list_item_text(item);
        let wide_label = to_wide(&shown);
        SendMessageW(state.list, LB_ADDSTRING, 0, wide_label.as_ptr() as LPARAM);
    }
    if let Some(idx) = state.selected {
        if idx < state.prompts.len() {
            SendMessageW(state.list, LB_SETCURSEL, idx, 0);
        }
    }
    InvalidateRect(state.list, null_mut(), 1);
}

unsafe fn pm_load_selected(state: &mut PromptManagerState) {
    state.syncing = true;
    if let Some(item) = state.selected.and_then(|idx| state.prompts.get(idx)) {
        SetWindowTextW(state.name_edit, to_wide(&item.label).as_ptr());
        pm_set_multiline(state.text_edit, &item.prompt);
        let sel = item
            .target_site
            .as_deref()
            .and_then(|name| state.site_names.iter().position(|s| s == name))
            .map(|idx| idx + 1)
            .unwrap_or(0);
        combo_select(state.target_combo, sel);
        let nc_sel = match item.new_chat {
            PromptNewChatMode::FollowDefault => 0,
            PromptNewChatMode::NewChat => 1,
            PromptNewChatMode::CurrentChat => 2,
        };
        combo_select(state.new_chat_combo, nc_sel);
    } else {
        SetWindowTextW(state.name_edit, to_wide("").as_ptr());
        SetWindowTextW(state.text_edit, to_wide("").as_ptr());
        combo_select(state.target_combo, 0);
        combo_select(state.new_chat_combo, 0);
    }
    InvalidateRect(state.target_combo, null_mut(), 0);
    InvalidateRect(state.new_chat_combo, null_mut(), 0);
    state.syncing = false;
}

unsafe fn pm_refresh_list_row(state: &mut PromptManagerState, idx: usize) {
    if idx >= state.prompts.len() || state.list.is_null() {
        return;
    }
    let shown = pm_list_item_text(&state.prompts[idx]);
    let wide_label = to_wide(&shown);
    let prev = state.syncing;
    state.syncing = true;
    SendMessageW(state.list, LB_DELETESTRING, idx, 0);
    SendMessageW(
        state.list,
        LB_INSERTSTRING,
        idx,
        wide_label.as_ptr() as LPARAM,
    );
    SendMessageW(state.list, LB_SETCURSEL, idx, 0);
    state.syncing = prev;
    InvalidateRect(state.list, null_mut(), 0);
}

unsafe fn pm_sync_name(state: &mut PromptManagerState) {
    if state.syncing || state.name_edit.is_null() {
        return;
    }
    let Some(idx) = state.selected else {
        return;
    };
    if idx >= state.prompts.len() {
        return;
    }
    state.prompts[idx].label = get_text(state.name_edit);
    pm_refresh_list_row(state, idx);
}

unsafe fn pm_sync_prompt(state: &mut PromptManagerState) {
    if state.syncing || state.text_edit.is_null() {
        return;
    }
    let Some(idx) = state.selected else {
        return;
    };
    if idx >= state.prompts.len() {
        return;
    }
    state.prompts[idx].prompt = pm_get_multiline(state.text_edit);
}

unsafe fn pm_sync_target(state: &mut PromptManagerState) {
    if state.syncing || state.target_combo.is_null() {
        return;
    }
    let Some(idx) = state.selected else {
        return;
    };
    if idx >= state.prompts.len() {
        return;
    }
    let combo_sel = combo_index(state.target_combo);
    state.prompts[idx].target_site = if combo_sel == 0 {
        None
    } else {
        state.site_names.get(combo_sel - 1).cloned()
    };
    InvalidateRect(state.target_combo, null_mut(), 0);
    pm_refresh_list_row(state, idx);
}

unsafe fn pm_sync_new_chat(state: &mut PromptManagerState) {
    if state.syncing || state.new_chat_combo.is_null() {
        return;
    }
    let Some(idx) = state.selected else {
        return;
    };
    if idx >= state.prompts.len() {
        return;
    }
    state.prompts[idx].new_chat = match combo_index(state.new_chat_combo) {
        1 => PromptNewChatMode::NewChat,
        2 => PromptNewChatMode::CurrentChat,
        _ => PromptNewChatMode::FollowDefault,
    };
    InvalidateRect(state.new_chat_combo, null_mut(), 0);
    pm_refresh_list_row(state, idx);
}

unsafe fn pm_sync_current(state: &mut PromptManagerState) {
    if state.syncing
        || state.name_edit.is_null()
        || state.text_edit.is_null()
        || state.target_combo.is_null()
        || state.new_chat_combo.is_null()
    {
        return;
    }
    let Some(idx) = state.selected else {
        return;
    };
    if idx >= state.prompts.len() {
        return;
    }
    state.prompts[idx].label = get_text(state.name_edit);
    state.prompts[idx].prompt = pm_get_multiline(state.text_edit);
    let combo_sel = combo_index(state.target_combo);
    state.prompts[idx].target_site = if combo_sel == 0 {
        None
    } else {
        state.site_names.get(combo_sel - 1).cloned()
    };
    state.prompts[idx].new_chat = match combo_index(state.new_chat_combo) {
        1 => PromptNewChatMode::NewChat,
        2 => PromptNewChatMode::CurrentChat,
        _ => PromptNewChatMode::FollowDefault,
    };
    pm_refresh_list_row(state, idx);
}

#[allow(clippy::too_many_arguments)]
unsafe fn pm_mk_button(
    parent: HWND,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: i32,
    font: HFONT,
    tags: &mut Vec<*mut SubDlgHoverTag>,
) -> HWND {
    let hinst = GetModuleHandleW(null_mut());
    let hwnd = CreateWindowExW(
        0,
        to_wide("BUTTON").as_ptr(),
        to_wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
        x,
        y,
        w,
        h,
        parent,
        id as isize as HWND,
        hinst,
        null_mut(),
    );
    if !hwnd.is_null() {
        apply_font(hwnd, font);
        subdlg_attach_hover(tags, hwnd);
    }
    hwnd
}

unsafe extern "system" fn prompt_manager_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptManagerState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_TIMER if wparam == TIMER_SUBDLG_FADE => {
            if !step_window_fade_in(hwnd, &mut state.fade) {
                KillTimer(hwnd, TIMER_SUBDLG_FADE);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_MEASUREITEM => {
            let mis = &mut *(lparam as *mut MEASUREITEMSTRUCT);
            if mis.CtlID == ID_PM_LIST as u32 {
                mis.itemHeight = state.list_item_h.max(24) as u32;
                return 1;
            }
            0
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            if dis.CtlType == ODT_LISTBOX || dis.CtlID == ID_PM_LIST as u32 {
                let idx = dis.itemID as usize;
                if let Some(item) = state.prompts.get(idx) {
                    let title = if item.label.trim().is_empty() {
                        "（未命名）"
                    } else {
                        item.label.trim()
                    };
                    let badge_owned = pm_item_badge_text(item);
                    let badge = badge_owned.as_deref().map(|s| (s, true));
                    subdlg_paint_list_card(
                        state.pal,
                        state.sidebar_brush,
                        state.font,
                        state.bold_font,
                        state.small_font,
                        state.dpi,
                        dis,
                        title,
                        badge,
                    );
                }
                return 1;
            }
            let id = dis.CtlID as i32;
            let on_sidebar = matches!(id, ID_PM_ADD | ID_PM_DELETE | ID_PM_UP | ID_PM_DOWN);
            let outer_brush = if on_sidebar {
                state.sidebar_brush
            } else {
                state.card_brush
            };
            let btn_font = if on_sidebar {
                state.small_font
            } else {
                state.font
            };
            subdlg_paint_button(
                state.pal,
                outer_brush,
                btn_font,
                state.dpi,
                dis,
                id == IDOK,
                id == ID_PM_DELETE,
                on_sidebar,
            );
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let side_rc = RECT {
                left: 0,
                top: 0,
                right: state.sidebar_w,
                bottom: state.footer_div_y,
            };
            let right_rc = RECT {
                left: state.sidebar_w,
                top: 0,
                right: rc.right,
                bottom: state.footer_div_y,
            };
            let foot_rc = RECT {
                left: 0,
                top: state.footer_div_y,
                right: rc.right,
                bottom: rc.bottom,
            };
            FillRect(hdc, &side_rc, state.sidebar_brush);
            FillRect(hdc, &right_rc, state.card_brush);
            FillRect(hdc, &foot_rc, state.card_brush);

            let focused = GetFocus();
            let radius = scale(6, state.dpi) as f32;
            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeHighQuality);
                for (box_rc, edit_hwnd) in [
                    (state.name_box, state.name_edit),
                    (state.text_box, state.text_edit),
                ] {
                    let bcol = if focused == edit_hwnd {
                        state.pal.accent
                    } else {
                        state.pal.border
                    };
                    subdlg_draw_round_box(
                        g,
                        &box_rc,
                        radius,
                        Some(state.pal.input_bg),
                        Some(bcol),
                    );
                }
                let mut pen: *mut GpPen = null_mut();
                if GdipCreatePen1(
                    colorref_to_argb(state.pal.border),
                    1.0,
                    UnitPixel,
                    &mut pen,
                ) == 0
                    && !pen.is_null()
                {
                    let sx = state.sidebar_w as f32 + 0.5;
                    let fy = state.footer_div_y as f32 + 0.5;
                    GdipDrawLine(g, pen, sx, 0.0, sx, fy);
                    GdipDrawLine(g, pen, 0.0, fy, rc.right as f32, fy);
                    GdipDeletePen(pen);
                }
                GdipDeleteGraphics(g);
            }
            if !state.labels.is_empty() {
                SetBkMode(hdc, TRANSPARENT as i32);
                let old_f = SelectObject(hdc, state.small_font);
                SetTextColor(hdc, state.pal.muted);
                for &(lrc, text) in &state.labels {
                    let mut trc = lrc;
                    let mut wide = to_wide(text);
                    DrawTextW(
                        hdc,
                        wide.as_mut_ptr(),
                        -1,
                        &mut trc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
                SelectObject(hdc, old_f);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.card_bg);
            SetTextColor(hdc, state.pal.muted);
            state.card_brush as LRESULT
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.input_bg);
            SetTextColor(hdc, state.pal.text);
            state.input_brush as LRESULT
        }
        WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            if ctrl == state.list {
                SetBkColor(hdc, state.pal.sidebar_bg);
                SetTextColor(hdc, state.pal.text);
                state.sidebar_brush as LRESULT
            } else {
                SetBkColor(hdc, state.pal.input_bg);
                SetTextColor(hdc, state.pal.text);
                state.input_brush as LRESULT
            }
        }
        WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.card_bg);
            SetTextColor(hdc, state.pal.text);
            state.card_brush as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            let notify = ((wparam >> 16) & 0xFFFF) as u32;
            let ctrl = lparam as HWND;
            if (notify == EN_SETFOCUS || notify == EN_KILLFOCUS)
                && (ctrl == state.name_edit || ctrl == state.text_edit)
            {
                let box_rc = if ctrl == state.name_edit {
                    state.name_box
                } else {
                    state.text_box
                };
                InvalidateRect(hwnd, &box_rc, 0);
                return 0;
            }
            if state.syncing {
                return 0;
            }
            if notify == EN_CHANGE && ctrl == state.name_edit {
                pm_sync_name(state);
                return 0;
            }
            if notify == EN_CHANGE && ctrl == state.text_edit {
                pm_sync_prompt(state);
                return 0;
            }
            if notify == CBN_SELCHANGE && ctrl == state.target_combo {
                pm_sync_target(state);
                return 0;
            }
            if notify == CBN_SELCHANGE && ctrl == state.new_chat_combo {
                pm_sync_new_chat(state);
                return 0;
            }
            if notify == LBN_SELCHANGE && ctrl == state.list {
                let cur = SendMessageW(state.list, LB_GETCURSEL, 0, 0);
                state.selected = if cur >= 0 && (cur as usize) < state.prompts.len() {
                    Some(cur as usize)
                } else {
                    None
                };
                pm_load_selected(state);
                return 0;
            }
            match id {
                ID_PM_ADD => {
                    pm_sync_current(state);
                    state.prompts.push(ScreenshotPrompt {
                        label: "新提示词".to_string(),
                        prompt: String::new(),
                        target_site: None,
                        new_chat: PromptNewChatMode::FollowDefault,
                    });
                    state.selected = Some(state.prompts.len() - 1);
                    pm_refresh_list(state);
                    pm_load_selected(state);
                    SetFocus(state.name_edit);
                }
                ID_PM_DELETE => {
                    pm_sync_current(state);
                    if let Some(idx) = state.selected {
                        if idx < state.prompts.len() {
                            state.prompts.remove(idx);
                            state.selected = if state.prompts.is_empty() {
                                None
                            } else {
                                Some(idx.min(state.prompts.len() - 1))
                            };
                            pm_refresh_list(state);
                            pm_load_selected(state);
                        }
                    }
                }
                ID_PM_UP => {
                    pm_sync_current(state);
                    if let Some(idx) = state.selected {
                        if idx > 0 && idx < state.prompts.len() {
                            state.prompts.swap(idx - 1, idx);
                            state.selected = Some(idx - 1);
                            pm_refresh_list(state);
                            pm_load_selected(state);
                        }
                    }
                }
                ID_PM_DOWN => {
                    pm_sync_current(state);
                    if let Some(idx) = state.selected {
                        if idx + 1 < state.prompts.len() {
                            state.prompts.swap(idx, idx + 1);
                            state.selected = Some(idx + 1);
                            pm_refresh_list(state);
                            pm_load_selected(state);
                        }
                    }
                }
                ID_PM_RESTORE => {
                    state.prompts = default_screenshot_prompts();
                    state.selected = if state.prompts.is_empty() {
                        None
                    } else {
                        Some(0)
                    };
                    pm_refresh_list(state);
                    pm_load_selected(state);
                }
                IDOK => {
                    pm_sync_current(state);
                    if let Some(bad_idx) = state.prompts.iter().position(|item| {
                        item.label.trim().is_empty() || item.prompt.trim().is_empty()
                    }) {
                        state.selected = Some(bad_idx);
                        SendMessageW(state.list, LB_SETCURSEL, bad_idx, 0);
                        pm_load_selected(state);
                        let bad = &state.prompts[bad_idx];
                        let msg = if bad.label.trim().is_empty() {
                            format!("第 {} 项的按钮名称不能为空。", bad_idx + 1)
                        } else {
                            format!(
                                "第 {} 项「{}」的提示词内容不能为空。",
                                bad_idx + 1,
                                bad.label.trim()
                            )
                        };
                        show_modern_dialog(
                            hwnd,
                            ModernDialogSpec {
                                tone: NoticeTone::Warning,
                                title: "快捷提示词",
                                body: &msg,
                                detail: None,
                                copy_label: None,
                                confirm_label: "知道了",
                                cancel_label: None,
                                is_dark: state.pal.is_dark,
                                dpi: state.dpi,
                            },
                        );
                        return 0;
                    }
                    let cleaned = state
                        .prompts
                        .iter()
                        .map(|item| ScreenshotPrompt {
                            label: item.label.trim().to_string(),
                            prompt: item.prompt.trim().to_string(),
                            target_site: item
                                .target_site
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string()),
                            new_chat: item.new_chat,
                        })
                        .collect::<Vec<_>>();
                    state.result = Some(cleaned);
                    state.done = true;
                    DestroyWindow(hwnd);
                }
                IDCANCEL => {
                    state.result = None;
                    state.done = true;
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            state.result = None;
            state.done = true;
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            state.done = true;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_prompt_manager_dialog(
    owner: HWND,
    initial: &[ScreenshotPrompt],
    sites: &[SiteEntry],
    dark_mode: bool,
    dpi: u32,
) -> Option<Vec<ScreenshotPrompt>> {
    let site_names: Vec<String> = sites.iter().map(|s| s.name.clone()).collect();
    let animations_enabled = system_animations_enabled();
    let pal = subdlg_palette(dark_mode);
    let sidebar_brush = CreateSolidBrush(pal.sidebar_bg);
    let card_brush = CreateSolidBrush(pal.card_bg);
    let input_brush = CreateSolidBrush(pal.input_bg);
    let font = create_dialog_font(dpi, 14, FW_NORMAL as i32);
    let bold_font = create_dialog_font(dpi, 14, FW_BOLD as i32);
    let small_font = create_dialog_font(dpi, 12, FW_NORMAL as i32);
    let theme_fn = if dark_mode {
        static PM_THEME: std::sync::OnceLock<Option<SetWindowThemeFn>> =
            std::sync::OnceLock::new();
        *PM_THEME.get_or_init(|| load_set_window_theme())
    } else {
        None
    };
    let list_item_h = scale(42, dpi);
    let state = Box::new(PromptManagerState {
        pal,
        dpi,
        sidebar_w: 0,
        footer_div_y: 0,
        list_item_h,
        name_box: std::mem::zeroed(),
        text_box: std::mem::zeroed(),
        sidebar_brush,
        card_brush,
        input_brush,
        font,
        bold_font,
        small_font,
        list: null_mut(),
        name_edit: null_mut(),
        target_combo: null_mut(),
        new_chat_combo: null_mut(),
        text_edit: null_mut(),
        site_names,
        prompts: initial.to_vec(),
        selected: if initial.is_empty() { None } else { Some(0) },
        syncing: true,
        btn_tags: Vec::new(),
        labels: Vec::new(),
        fade: WindowFadeIn::default(),
        done: false,
        result: None,
    });
    let state_ptr = Box::into_raw(state);
    let hinst = GetModuleHandleW(null_mut());
    let class_name = to_wide(PM_WINDOW_CLASS);
    static PM_CLASS_ONCE: std::sync::Once = std::sync::Once::new();
    PM_CLASS_ONCE.call_once(|| {
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(prompt_manager_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);
    });

    let want_cw = scale(600, dpi);
    let want_ch = scale(476, dpi);
    let pm_ex = WS_EX_TOPMOST
        | WS_EX_DLGMODALFRAME
        | if animations_enabled { WS_EX_LAYERED } else { 0 };
    let hwnd = CreateWindowExW(
        pm_ex,
        class_name.as_ptr(),
        to_wide("快捷提示词").as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        0,
        0,
        want_cw,
        want_ch,
        owner,
        null_mut(),
        hinst,
        state_ptr as *const _,
    );
    if hwnd.is_null() {
        DeleteObject(font);
        DeleteObject(bold_font);
        DeleteObject(small_font);
        DeleteObject(sidebar_brush);
        DeleteObject(card_brush);
        DeleteObject(input_brush);
        drop(Box::from_raw(state_ptr));
        return None;
    }

    let dark_flag: i32 = i32::from(dark_mode);
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark_flag as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner_pref: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner_pref as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let border_bgr: u32 = pal.border;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR as u32,
        &border_bgr as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );
    if animations_enabled {
        let dis: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &dis as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }

    let mut wr: RECT = std::mem::zeroed();
    let mut cr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    GetClientRect(hwnd, &mut cr);
    let outer_w = want_cw + ((wr.right - wr.left) - (cr.right - cr.left));
    let outer_h = want_ch + ((wr.bottom - wr.top) - (cr.bottom - cr.top));
    let mut owner_rc: RECT = std::mem::zeroed();
    GetWindowRect(owner, &mut owner_rc);
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - outer_w) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - outer_h) / 2;
    let start_y = if animations_enabled {
        y + scale(14, dpi)
    } else {
        y
    };
    SetWindowPos(
        hwnd,
        null_mut(),
        x,
        start_y,
        outer_w,
        outer_h,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    GetClientRect(hwnd, &mut cr);
    let cw = cr.right.max(1);
    let ch = cr.bottom.max(1);

    let sidebar_w = scale(218, dpi);
    let footer_h = scale(54, dpi);
    let footer_div_y = ch - footer_h;
    let side_pad = scale(12, dpi);
    let right_pad = scale(20, dpi);
    let right_x = sidebar_w + right_pad;
    let right_w = (cw - right_x - right_pad).max(scale(140, dpi));

    let small_h = scale(28, dpi);
    let small_gap = scale(6, dpi);
    let list_w = sidebar_w - side_pad * 2;
    let list_top = scale(14, dpi);
    let list_bottom = footer_div_y - scale(14, dpi) - small_h * 2 - small_gap - scale(8, dpi);
    let list_h = (list_bottom - list_top).max(scale(100, dpi));

    let label_h = scale(18, dpi);
    let box_h = scale(32, dpi);
    let name_label_y = scale(16, dpi);
    let name_box_y = name_label_y + label_h + scale(5, dpi);
    let target_label_y = name_box_y + box_h + scale(14, dpi);
    let target_combo_y = target_label_y + label_h + scale(5, dpi);
    let prompt_label_y = target_combo_y + box_h + scale(14, dpi);
    let prompt_box_y = prompt_label_y + label_h + scale(5, dpi);
    let prompt_box_h = (footer_div_y - scale(16, dpi) - prompt_box_y).max(scale(90, dpi));

    let st = &mut *state_ptr;
    st.sidebar_w = sidebar_w;
    st.footer_div_y = footer_div_y;
    st.name_box = RECT {
        left: right_x,
        top: name_box_y,
        right: right_x + right_w,
        bottom: name_box_y + box_h,
    };
    st.text_box = RECT {
        left: right_x,
        top: prompt_box_y,
        right: right_x + right_w,
        bottom: prompt_box_y + prompt_box_h,
    };

    let col_gap = scale(10, dpi);
    let col_w = ((right_w - col_gap) / 2).max(scale(80, dpi));
    let right_col_x = right_x + col_w + col_gap;
    let right_col_w = (right_w - col_w - col_gap).max(scale(80, dpi));
    st.labels.push((
        RECT {
            left: right_x,
            top: name_label_y,
            right: right_x + right_w,
            bottom: name_label_y + label_h,
        },
        "按钮名称",
    ));
    st.labels.push((
        RECT {
            left: right_x,
            top: target_label_y,
            right: right_x + col_w,
            bottom: target_label_y + label_h,
        },
        "目标站点（可选）",
    ));
    st.labels.push((
        RECT {
            left: right_col_x,
            top: target_label_y,
            right: right_col_x + right_col_w,
            bottom: target_label_y + label_h,
        },
        "会话方式",
    ));
    st.labels.push((
        RECT {
            left: right_x,
            top: prompt_label_y,
            right: right_x + right_w,
            bottom: prompt_label_y + label_h,
        },
        "提示词内容",
    ));

    let list = CreateWindowExW(
        0,
        to_wide("LISTBOX").as_ptr(),
        null_mut(),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | (LBS_NOTIFY as u32)
            | (LBS_NOINTEGRALHEIGHT as u32)
            | (LBS_OWNERDRAWFIXED as u32)
            | (LBS_HASSTRINGS as u32),
        side_pad,
        list_top,
        list_w,
        list_h,
        hwnd,
        ID_PM_LIST as isize as HWND,
        hinst,
        null_mut(),
    );
    if !list.is_null() {
        apply_font(list, st.font);
        SendMessageW(list, LB_SETITEMHEIGHT, 0, st.list_item_h as LPARAM);
        if let Some(set) = theme_fn {
            let class = to_wide("DarkMode_Explorer");
            set(list, class.as_ptr(), null_mut());
        }
    }
    st.list = list;

    let inner_inset = scale(3, dpi);
    let single_h = scale(20, dpi).min(box_h - scale(6, dpi));
    let single_dy = (box_h - single_h) / 2;
    let name_edit = CreateWindowExW(
        0,
        to_wide("EDIT").as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
        st.name_box.left + inner_inset,
        st.name_box.top + single_dy,
        (right_w - inner_inset * 2).max(20),
        single_h,
        hwnd,
        ID_PM_NAME as isize as HWND,
        hinst,
        null_mut(),
    );
    apply_font(name_edit, st.font);
    let margin_px = scale(7, dpi) as usize;
    SendMessageW(
        name_edit,
        EM_SETMARGINS,
        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
        ((margin_px << 16) | margin_px) as LPARAM,
    );
    st.name_edit = name_edit;

    let mut combo_items: Vec<&str> = Vec::with_capacity(st.site_names.len() + 1);
    combo_items.push("跟随默认站点");
    for name in &st.site_names {
        combo_items.push(name.as_str());
    }
    let target_combo = mk_subdlg_dropdown(
        hwnd,
        (right_x, target_combo_y, col_w, box_h),
        ID_PM_TARGET,
        &combo_items,
        dpi,
        st.font,
        st.small_font,
        st.card_brush,
        pal,
        Some(sites.to_vec()),
        1,
        animations_enabled,
    );
    st.target_combo = target_combo;

    let new_chat_items = ["跟随默认", "始终新开会话", "始终当前会话"];
    let new_chat_combo = mk_subdlg_dropdown(
        hwnd,
        (right_col_x, target_combo_y, right_col_w, box_h),
        ID_PM_NEW_CHAT,
        &new_chat_items,
        dpi,
        st.font,
        st.small_font,
        st.card_brush,
        pal,
        None,
        0,
        animations_enabled,
    );
    st.new_chat_combo = new_chat_combo;

    let text_inset = scale(6, dpi);
    let prompt_edit = CreateWindowExW(
        0,
        to_wide("EDIT").as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | (ES_MULTILINE as u32)
            | (ES_AUTOVSCROLL as u32)
            | (ES_WANTRETURN as u32),
        st.text_box.left + text_inset,
        st.text_box.top + text_inset,
        (right_w - text_inset * 2).max(40),
        (prompt_box_h - text_inset * 2).max(40),
        hwnd,
        ID_PM_TEXT as isize as HWND,
        hinst,
        null_mut(),
    );
    apply_font(prompt_edit, st.font);
    if let Some(set) = theme_fn {
        let class = to_wide("DarkMode_Explorer");
        set(prompt_edit, class.as_ptr(), null_mut());
    }
    st.text_edit = prompt_edit;

    let small_gap_x = scale(6, dpi);
    let btn_w = ((list_w - small_gap_x) / 2).max(scale(48, dpi));
    let row1_y = list_top + list_h + scale(10, dpi);
    let row2_y = row1_y + small_h + small_gap;
    let add_btn = pm_mk_button(
        hwnd,
        "+ 新增",
        side_pad,
        row1_y,
        btn_w,
        small_h,
        ID_PM_ADD,
        st.small_font,
        &mut st.btn_tags,
    );
    let del_btn = pm_mk_button(
        hwnd,
        "删除",
        side_pad + btn_w + small_gap_x,
        row1_y,
        btn_w,
        small_h,
        ID_PM_DELETE,
        st.small_font,
        &mut st.btn_tags,
    );
    let up_btn = pm_mk_button(
        hwnd,
        "上移",
        side_pad,
        row2_y,
        btn_w,
        small_h,
        ID_PM_UP,
        st.small_font,
        &mut st.btn_tags,
    );
    let down_btn = pm_mk_button(
        hwnd,
        "下移",
        side_pad + btn_w + small_gap_x,
        row2_y,
        btn_w,
        small_h,
        ID_PM_DOWN,
        st.small_font,
        &mut st.btn_tags,
    );

    let bottom_h = scale(32, dpi);
    let bottom_y = footer_div_y + (footer_h - bottom_h) / 2;
    let restore_btn = pm_mk_button(
        hwnd,
        "恢复默认",
        right_pad,
        bottom_y,
        scale(88, dpi),
        bottom_h,
        ID_PM_RESTORE,
        st.font,
        &mut st.btn_tags,
    );
    let bottom_btn_w = scale(84, dpi);
    let cancel_x = cw - right_pad - bottom_btn_w;
    let ok_x = cancel_x - scale(8, dpi) - bottom_btn_w;
    let ok_btn = pm_mk_button(
        hwnd,
        "确定",
        ok_x,
        bottom_y,
        bottom_btn_w,
        bottom_h,
        IDOK,
        st.font,
        &mut st.btn_tags,
    );
    let cancel_btn = pm_mk_button(
        hwnd,
        "取消",
        cancel_x,
        bottom_y,
        bottom_btn_w,
        bottom_h,
        IDCANCEL,
        st.font,
        &mut st.btn_tags,
    );

    pm_refresh_list(st);
    pm_load_selected(st);
    st.syncing = false;
    st.fade = prepare_window_fade_in(hwnd, x, y, dpi, animations_enabled);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    force_foreground_window(hwnd);
    if st.fade.start.is_some() {
        st.fade.start = Some(std::time::Instant::now());
        SetTimer(hwnd, TIMER_SUBDLG_FADE, 8, None);
    }
    if !initial.is_empty() {
        SetFocus(name_edit);
    } else if !add_btn.is_null() {
        SetFocus(add_btn);
    }

    let mut msg: MSG = std::mem::zeroed();
    loop {
        if (*state_ptr).done {
            break;
        }
        let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
        if ret <= 0 {
            if ret == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        let text_edit_hwnd = (*state_ptr).text_edit;
        let multiline_enter = msg.message == WM_KEYDOWN
            && msg.wParam as u32 == VK_RETURN as u32
            && msg.hwnd == text_edit_hwnd;
        if multiline_enter {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        } else if msg.message == WM_KEYDOWN && msg.wParam as u32 == VK_ESCAPE as u32 {
            SendMessageW(hwnd, WM_COMMAND, IDCANCEL as usize, 0);
        } else if IsDialogMessageW(hwnd, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let result = (*state_ptr).result.take();
    DestroyWindow(hwnd);
    let state = Box::from_raw(state_ptr);
    for tag in state.btn_tags {
        if !tag.is_null() {
            drop(Box::from_raw(tag));
        }
    }
    DeleteObject(state.font);
    DeleteObject(state.bold_font);
    DeleteObject(state.small_font);
    DeleteObject(state.sidebar_brush);
    DeleteObject(state.card_brush);
    DeleteObject(state.input_brush);
    let _ = (del_btn, up_btn, down_btn, restore_btn, ok_btn, cancel_btn);
    result
}

struct SiteHotkeysState {
    pal: SubDlgPalette,
    dpi: u32,
    sidebar_w: i32,
    footer_div_y: i32,
    list_item_h: i32,
    callout_rc: RECT,
    sidebar_brush: HBRUSH,
    card_brush: HBRUSH,
    input_brush: HBRUSH,
    font: HFONT,
    bold_font: HFONT,
    small_font: HFONT,
    list: HWND,
    site_label: HWND,
    hotkey_box: HWND,
    err_label: HWND,
    site_names: Vec<String>,
    hotkeys: Vec<Option<HotkeySpec>>,
    selected: Option<usize>,
    recording: bool,
    pulse_start: Option<std::time::Instant>,
    animations_enabled: bool,
    fade: WindowFadeIn,
    toggle_hotkey: Option<HotkeySpec>,
    screenshot_hotkey: Option<HotkeySpec>,
    btn_tags: Vec<*mut SubDlgHoverTag>,
    done: bool,
    result: Option<Vec<Option<HotkeySpec>>>,
}

fn sh_item_label(name: &str, hk: Option<&HotkeySpec>) -> String {
    match hk {
        Some(h) => format!("{name}  ·  {}", h.display),
        None => format!("{name}  ·  未设置"),
    }
}

unsafe fn sh_set_error(state: &SiteHotkeysState, text: &str) {
    SetWindowTextW(state.err_label, to_wide(text).as_ptr());
    InvalidateRect(state.err_label, null_mut(), 1);
}

unsafe fn sh_refresh_list(state: &SiteHotkeysState) {
    SendMessageW(state.list, LB_RESETCONTENT, 0, 0);
    for (idx, name) in state.site_names.iter().enumerate() {
        let label = sh_item_label(name, state.hotkeys.get(idx).and_then(|h| h.as_ref()));
        let wide = to_wide(&label);
        SendMessageW(state.list, LB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
    }
    if let Some(idx) = state.selected {
        if idx < state.site_names.len() {
            SendMessageW(state.list, LB_SETCURSEL, idx, 0);
        }
    }
    InvalidateRect(state.list, null_mut(), 1);
}

unsafe fn sh_update_list_row(state: &SiteHotkeysState, idx: usize) {
    if idx >= state.site_names.len() {
        return;
    }
    let label = sh_item_label(
        &state.site_names[idx],
        state.hotkeys.get(idx).and_then(|h| h.as_ref()),
    );
    let wide = to_wide(&label);
    SendMessageW(state.list, LB_DELETESTRING, idx, 0);
    SendMessageW(state.list, LB_INSERTSTRING, idx, wide.as_ptr() as LPARAM);
    SendMessageW(state.list, LB_SETCURSEL, idx, 0);
    InvalidateRect(state.list, null_mut(), 0);
}

unsafe fn sh_load_selected(state: &mut SiteHotkeysState) {
    state.recording = false;
    state.pulse_start = None;
    if !state.hotkey_box.is_null() {
        KillTimer(state.hotkey_box, 1);
    }
    if let Some(idx) = state.selected {
        if let Some(name) = state.site_names.get(idx) {
            SetWindowTextW(state.site_label, to_wide(name).as_ptr());
        }
    } else {
        SetWindowTextW(state.site_label, to_wide("未选择站点").as_ptr());
    }
    InvalidateRect(state.site_label, null_mut(), 1);
    if !state.hotkey_box.is_null() {
        InvalidateRect(state.hotkey_box, null_mut(), 0);
    }
}

unsafe extern "system" fn sh_hotkey_box_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SiteHotkeysState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            if state.recording && state.pulse_start.is_some() {
                InvalidateRect(hwnd, null_mut(), 0);
            } else {
                KillTimer(hwnd, 1);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            let mem_dc = CreateCompatibleDC(hdc);
            if !mem_dc.is_null() {
                let bmp = CreateCompatibleBitmap(hdc, w, h);
                if !bmp.is_null() {
                    let old_bmp = SelectObject(mem_dc, bmp);
                    let local_rc = RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: h,
                    };
                    FillRect(mem_dc, &local_rc, state.card_brush);

                    let focused = GetFocus() == hwnd;
                    let pulse = if state.recording {
                        if let Some(start) = state.pulse_start {
                            let phase = (start.elapsed().as_secs_f32() * 1000.0 / HOTKEY_PULSE_MS)
                                * std::f32::consts::TAU;
                            0.5 - 0.5 * phase.cos()
                        } else {
                            1.0
                        }
                    } else {
                        0.0
                    };
                    let pulse_blue = if state.pal.is_dark {
                        rgb(104, 158, 255)
                    } else {
                        rgb(52, 110, 230)
                    };
                    let fill = if state.recording {
                        if state.pal.is_dark {
                            blend_color(state.pal.input_bg, rgb(34, 48, 74), 0.55 + 0.35 * pulse)
                        } else {
                            blend_color(state.pal.input_bg, rgb(235, 243, 255), 0.55 + 0.45 * pulse)
                        }
                    } else {
                        state.pal.input_bg
                    };
                    let border = if state.recording {
                        blend_color(state.pal.border, pulse_blue, 0.55 + 0.45 * pulse)
                    } else if focused {
                        state.pal.accent
                    } else {
                        state.pal.border
                    };
                    let radius = scale(6, state.dpi) as f32;
                    let mut g: *mut GpGraphics = null_mut();
                    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
                        GdipSetSmoothingMode(g, SmoothingModeHighQuality);
                        subdlg_draw_round_box(g, &local_rc, radius, Some(fill), Some(border));
                        if state.recording {
                            let dot_d = scale(7, state.dpi) as f32;
                            let halo_d = dot_d + (scale(5, state.dpi) as f32) * (0.4 + 0.6 * pulse);
                            let cx = scale(14, state.dpi) as f32;
                            let cy = (h as f32) * 0.5;
                            let halo_col = blend_color(fill, pulse_blue, 0.16 + 0.24 * pulse);
                            let mut hb: *mut GpSolidFill = null_mut();
                            if GdipCreateSolidFill(colorref_to_argb(halo_col), &mut hb) == 0
                                && !hb.is_null()
                            {
                                GdipFillEllipse(
                                    g,
                                    hb as *mut GpBrush,
                                    cx - halo_d * 0.5,
                                    cy - halo_d * 0.5,
                                    halo_d,
                                    halo_d,
                                );
                                GdipDeleteBrush(hb as *mut GpBrush);
                            }
                            let dot_col = blend_color(pulse_blue, rgb(255, 255, 255), 0.15 * pulse);
                            let mut db: *mut GpSolidFill = null_mut();
                            if GdipCreateSolidFill(colorref_to_argb(dot_col), &mut db) == 0
                                && !db.is_null()
                            {
                                GdipFillEllipse(
                                    g,
                                    db as *mut GpBrush,
                                    cx - dot_d * 0.5,
                                    cy - dot_d * 0.5,
                                    dot_d,
                                    dot_d,
                                );
                                GdipDeleteBrush(db as *mut GpBrush);
                            }
                        }
                        GdipDeleteGraphics(g);
                    }

                    SetBkMode(mem_dc, TRANSPARENT as i32);
                    let old_font = SelectObject(mem_dc, state.font);
                    let cur_hk = state
                        .selected
                        .and_then(|idx| state.hotkeys.get(idx))
                        .and_then(|h| h.as_ref());
                    let (text, color) = if state.recording {
                        ("请按下组合键...".to_string(), pulse_blue)
                    } else if let Some(hk) = cur_hk {
                        (hk.display.clone(), state.pal.text)
                    } else {
                        ("未设置（点击录制）".to_string(), state.pal.muted)
                    };
                    SetTextColor(mem_dc, color);
                    let mut wide = to_wide(&text);
                    let left_pad = if state.recording {
                        scale(25, state.dpi)
                    } else {
                        scale(10, state.dpi)
                    };
                    let mut text_rect = RECT {
                        left: left_pad,
                        top: 0,
                        right: (w - scale(10, state.dpi)).max(left_pad + 4),
                        bottom: h,
                    };
                    DrawTextW(
                        mem_dc,
                        wide.as_mut_ptr(),
                        -1,
                        &mut text_rect,
                        DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                    SelectObject(mem_dc, old_font);

                    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                    SelectObject(mem_dc, old_bmp);
                    DeleteObject(bmp);
                }
                DeleteDC(mem_dc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_GETDLGCODE => {
            if state.recording {
                DLGC_WANTALLKEYS as LRESULT
            } else {
                0
            }
        }
        WM_LBUTTONDOWN => {
            if state.selected.is_none() {
                return 0;
            }
            SetFocus(hwnd);
            state.recording = true;
            if state.animations_enabled {
                state.pulse_start = Some(std::time::Instant::now());
                SetTimer(hwnd, 1, 16, None);
            }
            sh_set_error(state, "");
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_SETFOCUS => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_KILLFOCUS => {
            if state.recording {
                state.recording = false;
                state.pulse_start = None;
                KillTimer(hwnd, 1);
            }
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !state.recording {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let Some(idx) = state.selected else {
                state.recording = false;
                return 0;
            };
            let vk = wparam as u32;
            let mut modifiers = 0;
            if GetKeyState(VK_CONTROL as i32) < 0 {
                modifiers |= MOD_CONTROL;
            }
            if GetKeyState(VK_MENU as i32) < 0 {
                modifiers |= MOD_ALT;
            }
            if GetKeyState(VK_SHIFT as i32) < 0 {
                modifiers |= MOD_SHIFT;
            }
            if GetKeyState(VK_LWIN as i32) < 0 || GetKeyState(VK_RWIN as i32) < 0 {
                modifiers |= MOD_WIN;
            }
            if vk == VK_ESCAPE as u32 && modifiers == 0 {
                state.recording = false;
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }
            if (vk == VK_BACK as u32 || vk == VK_DELETE as u32) && modifiers == 0 {
                if idx < state.hotkeys.len() {
                    state.hotkeys[idx] = None;
                    sh_update_list_row(state, idx);
                }
                state.recording = false;
                sh_set_error(state, "");
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }
            let modifier_keys = [
                VK_CONTROL as u32,
                VK_MENU as u32,
                VK_SHIFT as u32,
                VK_LWIN as u32,
                VK_RWIN as u32,
            ];
            if modifier_keys.contains(&vk) {
                return 0;
            }
            match hotkey_from_vk(modifiers, vk) {
                Some(hk) if is_valid_global_hotkey(modifiers, vk) => {
                    if idx < state.hotkeys.len() {
                        state.hotkeys[idx] = Some(hk);
                        sh_update_list_row(state, idx);
                    }
                    state.recording = false;
                    sh_set_error(state, "");
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                Some(_) => {
                    sh_set_error(state, "该组合不可用（需 Ctrl/Alt/Win 或功能键）");
                }
                None => {
                    sh_set_error(state, "不支持的按键，请换组合");
                }
            }
            0
        }
        WM_SYSCHAR | WM_CHAR | WM_KEYUP | WM_SYSKEYUP => {
            if state.recording {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn site_hotkeys_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SiteHotkeysState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_TIMER if wparam == TIMER_SUBDLG_FADE => {
            if !step_window_fade_in(hwnd, &mut state.fade) {
                KillTimer(hwnd, TIMER_SUBDLG_FADE);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_MEASUREITEM => {
            let mis = &mut *(lparam as *mut MEASUREITEMSTRUCT);
            if mis.CtlID == ID_SH_LIST as u32 {
                mis.itemHeight = state.list_item_h.max(24) as u32;
                return 1;
            }
            0
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            if dis.CtlType == ODT_LISTBOX || dis.CtlID == ID_SH_LIST as u32 {
                let idx = dis.itemID as usize;
                if let Some(name) = state.site_names.get(idx) {
                    let badge = match state.hotkeys.get(idx).and_then(|h| h.as_ref()) {
                        Some(hk) => Some((hk.display.as_str(), true)),
                        None => Some(("未设置", false)),
                    };
                    subdlg_paint_list_card(
                        state.pal,
                        state.sidebar_brush,
                        state.font,
                        state.bold_font,
                        state.small_font,
                        state.dpi,
                        dis,
                        name,
                        badge,
                    );
                }
                return 1;
            }
            let id = dis.CtlID as i32;
            subdlg_paint_button(
                state.pal,
                state.card_brush,
                state.font,
                state.dpi,
                dis,
                id == IDOK,
                false,
                false,
            );
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let side_rc = RECT {
                left: 0,
                top: 0,
                right: state.sidebar_w,
                bottom: state.footer_div_y,
            };
            let right_rc = RECT {
                left: state.sidebar_w,
                top: 0,
                right: rc.right,
                bottom: state.footer_div_y,
            };
            let foot_rc = RECT {
                left: 0,
                top: state.footer_div_y,
                right: rc.right,
                bottom: rc.bottom,
            };
            FillRect(hdc, &side_rc, state.sidebar_brush);
            FillRect(hdc, &right_rc, state.card_brush);
            FillRect(hdc, &foot_rc, state.card_brush);

            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeHighQuality);
                if state.callout_rc.right > state.callout_rc.left {
                    subdlg_draw_round_box(
                        g,
                        &state.callout_rc,
                        scale(8, state.dpi) as f32,
                        Some(state.pal.hover),
                        None,
                    );
                }
                let mut pen: *mut GpPen = null_mut();
                if GdipCreatePen1(
                    colorref_to_argb(state.pal.border),
                    1.0,
                    UnitPixel,
                    &mut pen,
                ) == 0
                    && !pen.is_null()
                {
                    let sx = state.sidebar_w as f32 + 0.5;
                    let fy = state.footer_div_y as f32 + 0.5;
                    GdipDrawLine(g, pen, sx, 0.0, sx, fy);
                    GdipDrawLine(g, pen, 0.0, fy, rc.right as f32, fy);
                    GdipDeletePen(pen);
                }
                GdipDeleteGraphics(g);
            }

            if state.callout_rc.right > state.callout_rc.left {
                SetBkMode(hdc, TRANSPARENT as i32);
                let old_f = SelectObject(hdc, state.small_font);
                SetTextColor(hdc, state.pal.muted);
                let pad_x = scale(12, state.dpi);
                let pad_y = scale(10, state.dpi);
                let mut trc = RECT {
                    left: state.callout_rc.left + pad_x,
                    top: state.callout_rc.top + pad_y,
                    right: state.callout_rc.right - pad_x,
                    bottom: state.callout_rc.bottom - pad_y,
                };
                let mut hint = to_wide(
                    "按下快捷键直接打开对应标签页，已在当前标签页时再按一次收起面板。\nEsc 退出录制，Backspace / Delete 清除。",
                );
                DrawTextW(
                    hdc,
                    hint.as_mut_ptr(),
                    -1,
                    &mut trc,
                    DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                );
                SelectObject(hdc, old_f);
            }

            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            SetBkColor(hdc, state.pal.card_bg);
            SetTextColor(
                hdc,
                if ctrl == state.err_label {
                    state.pal.error
                } else if ctrl == state.site_label {
                    state.pal.text
                } else {
                    state.pal.muted
                },
            );
            state.card_brush as LRESULT
        }
        WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.sidebar_bg);
            SetTextColor(hdc, state.pal.text);
            state.sidebar_brush as LRESULT
        }
        WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.card_bg);
            SetTextColor(hdc, state.pal.text);
            state.card_brush as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            let notify = ((wparam >> 16) & 0xFFFF) as u32;
            let ctrl = lparam as HWND;
            if notify == LBN_SELCHANGE && ctrl == state.list {
                let cur = SendMessageW(state.list, LB_GETCURSEL, 0, 0);
                state.selected = if cur >= 0 && (cur as usize) < state.site_names.len() {
                    Some(cur as usize)
                } else {
                    None
                };
                sh_set_error(state, "");
                sh_load_selected(state);
                return 0;
            }
            match id {
                ID_SH_CLEAR => {
                    if let Some(idx) = state.selected {
                        if idx < state.hotkeys.len() {
                            state.hotkeys[idx] = None;
                            sh_update_list_row(state, idx);
                        }
                    }
                    state.recording = false;
                    sh_set_error(state, "");
                    InvalidateRect(state.hotkey_box, null_mut(), 0);
                }
                IDOK => {
                    for i in 0..state.hotkeys.len() {
                        let Some(hk) = state.hotkeys[i].as_ref() else {
                            continue;
                        };
                        if let Some(t) = state.toggle_hotkey.as_ref() {
                            if t.modifiers == hk.modifiers && t.vk == hk.vk {
                                state.selected = Some(i);
                                SendMessageW(state.list, LB_SETCURSEL, i, 0);
                                sh_load_selected(state);
                                sh_set_error(
                                    state,
                                    &format!("「{}」的热键与全局显隐热键冲突", state.site_names[i]),
                                );
                                SetFocus(state.hotkey_box);
                                return 0;
                            }
                        }
                        if let Some(s) = state.screenshot_hotkey.as_ref() {
                            if s.modifiers == hk.modifiers && s.vk == hk.vk {
                                state.selected = Some(i);
                                SendMessageW(state.list, LB_SETCURSEL, i, 0);
                                sh_load_selected(state);
                                sh_set_error(
                                    state,
                                    &format!("「{}」的热键与截图发送热键冲突", state.site_names[i]),
                                );
                                SetFocus(state.hotkey_box);
                                return 0;
                            }
                        }
                        for j in (i + 1)..state.hotkeys.len() {
                            if let Some(other) = state.hotkeys[j].as_ref() {
                                if other.modifiers == hk.modifiers && other.vk == hk.vk {
                                    state.selected = Some(j);
                                    SendMessageW(state.list, LB_SETCURSEL, j, 0);
                                    sh_load_selected(state);
                                    sh_set_error(
                                        state,
                                        &format!(
                                            "「{}」与「{}」的热键重复",
                                            state.site_names[i], state.site_names[j]
                                        ),
                                    );
                                    SetFocus(state.hotkey_box);
                                    return 0;
                                }
                            }
                        }
                    }
                    state.result = Some(state.hotkeys.clone());
                    state.done = true;
                    DestroyWindow(hwnd);
                }
                IDCANCEL => {
                    state.result = None;
                    state.done = true;
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            state.result = None;
            state.done = true;
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            state.done = true;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_site_hotkeys_dialog(
    owner: HWND,
    site_names: &[String],
    initial_hotkeys: &[Option<HotkeySpec>],
    toggle_hotkey: Option<&HotkeySpec>,
    screenshot_hotkey: Option<&HotkeySpec>,
    dark_mode: bool,
    dpi: u32,
) -> Option<Vec<Option<HotkeySpec>>> {
    let pal = subdlg_palette(dark_mode);
    let sidebar_brush = CreateSolidBrush(pal.sidebar_bg);
    let card_brush = CreateSolidBrush(pal.card_bg);
    let input_brush = CreateSolidBrush(pal.input_bg);
    let font = create_dialog_font(dpi, 14, FW_NORMAL as i32);
    let bold_font = create_dialog_font(dpi, 16, FW_BOLD as i32);
    let small_font = create_dialog_font(dpi, 12, FW_NORMAL as i32);
    let theme_fn = if dark_mode {
        static SH_THEME: std::sync::OnceLock<Option<SetWindowThemeFn>> =
            std::sync::OnceLock::new();
        *SH_THEME.get_or_init(|| load_set_window_theme())
    } else {
        None
    };
    let animations_enabled = system_animations_enabled();
    let mut hotkeys = initial_hotkeys.to_vec();
    hotkeys.resize(site_names.len(), None);
    let list_item_h = scale(42, dpi);
    let state = Box::new(SiteHotkeysState {
        pal,
        dpi,
        sidebar_w: 0,
        footer_div_y: 0,
        list_item_h,
        callout_rc: std::mem::zeroed(),
        sidebar_brush,
        card_brush,
        input_brush,
        font,
        bold_font,
        small_font,
        list: null_mut(),
        site_label: null_mut(),
        hotkey_box: null_mut(),
        err_label: null_mut(),
        site_names: site_names.to_vec(),
        hotkeys,
        selected: if site_names.is_empty() {
            None
        } else {
            Some(0)
        },
        recording: false,
        pulse_start: None,
        animations_enabled,
        fade: WindowFadeIn::default(),
        toggle_hotkey: toggle_hotkey.cloned(),
        screenshot_hotkey: screenshot_hotkey.cloned(),
        btn_tags: Vec::new(),
        done: false,
        result: None,
    });
    let state_ptr = Box::into_raw(state);
    let hinst = GetModuleHandleW(null_mut());
    let class_name = to_wide(SH_WINDOW_CLASS);
    let box_cls = to_wide(SH_BOX_CLASS);
    static SH_CLASSES_ONCE: std::sync::Once = std::sync::Once::new();
    SH_CLASSES_ONCE.call_once(|| {
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(site_hotkeys_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);

        let mut bwc: WNDCLASSEXW = std::mem::zeroed();
        bwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        bwc.lpfnWndProc = Some(sh_hotkey_box_proc);
        bwc.hInstance = hinst;
        bwc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
        bwc.lpszClassName = box_cls.as_ptr();
        RegisterClassExW(&bwc);
    });

    let want_cw = scale(572, dpi);
    let want_ch = scale(366, dpi);
    let sh_ex = WS_EX_TOPMOST
        | WS_EX_DLGMODALFRAME
        | if animations_enabled { WS_EX_LAYERED } else { 0 };
    let hwnd = CreateWindowExW(
        sh_ex,
        class_name.as_ptr(),
        to_wide("站点直达快捷键").as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        0,
        0,
        want_cw,
        want_ch,
        owner,
        null_mut(),
        hinst,
        state_ptr as *const _,
    );
    if hwnd.is_null() {
        DeleteObject(font);
        DeleteObject(bold_font);
        DeleteObject(small_font);
        DeleteObject(sidebar_brush);
        DeleteObject(card_brush);
        DeleteObject(input_brush);
        drop(Box::from_raw(state_ptr));
        return None;
    }

    let dark_flag: i32 = i32::from(dark_mode);
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark_flag as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner_pref: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner_pref as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let border_bgr: u32 = pal.border;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR as u32,
        &border_bgr as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );
    if animations_enabled {
        let dis: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &dis as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }

    let mut wr: RECT = std::mem::zeroed();
    let mut cr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    GetClientRect(hwnd, &mut cr);
    let outer_w = want_cw + ((wr.right - wr.left) - (cr.right - cr.left));
    let outer_h = want_ch + ((wr.bottom - wr.top) - (cr.bottom - cr.top));
    let mut owner_rc: RECT = std::mem::zeroed();
    GetWindowRect(owner, &mut owner_rc);
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - outer_w) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - outer_h) / 2;
    let start_y = if animations_enabled {
        y + scale(14, dpi)
    } else {
        y
    };
    SetWindowPos(
        hwnd,
        null_mut(),
        x,
        start_y,
        outer_w,
        outer_h,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    GetClientRect(hwnd, &mut cr);
    let cw = cr.right.max(1);
    let ch = cr.bottom.max(1);

    let sidebar_w = scale(242, dpi);
    let footer_h = scale(54, dpi);
    let footer_div_y = ch - footer_h;
    let side_pad = scale(12, dpi);
    let right_pad = scale(20, dpi);
    let list_w = sidebar_w - side_pad * 2;
    let list_h = (footer_div_y - scale(28, dpi)).max(scale(120, dpi));
    let right_x = sidebar_w + right_pad;
    let right_w = (cw - right_x - right_pad).max(scale(140, dpi));
    let box_h = scale(32, dpi);
    let clear_w = scale(62, dpi);
    let gap = scale(8, dpi);

    let st = &mut *state_ptr;
    st.sidebar_w = sidebar_w;
    st.footer_div_y = footer_div_y;

    let list = CreateWindowExW(
        0,
        to_wide("LISTBOX").as_ptr(),
        null_mut(),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | (LBS_NOTIFY as u32)
            | (LBS_NOINTEGRALHEIGHT as u32)
            | (LBS_OWNERDRAWFIXED as u32)
            | (LBS_HASSTRINGS as u32),
        side_pad,
        scale(14, dpi),
        list_w,
        list_h,
        hwnd,
        ID_SH_LIST as isize as HWND,
        hinst,
        null_mut(),
    );
    if !list.is_null() {
        apply_font(list, st.font);
        SendMessageW(list, LB_SETITEMHEIGHT, 0, st.list_item_h as LPARAM);
        if let Some(set) = theme_fn {
            let class = to_wide("DarkMode_Explorer");
            set(list, class.as_ptr(), null_mut());
        }
    }
    st.list = list;

    let site_label = mk_static(hwnd, "", right_x, scale(18, dpi), right_w, scale(24, dpi));
    apply_font(site_label, st.bold_font);
    st.site_label = site_label;

    let hk_lbl = mk_static(
        hwnd,
        "直达快捷键",
        right_x,
        scale(52, dpi),
        right_w,
        scale(18, dpi),
    );
    apply_font(hk_lbl, st.small_font);

    let box_y = scale(75, dpi);
    let box_w = (right_w - clear_w - gap).max(scale(100, dpi));
    let hotkey_box = CreateWindowExW(
        0,
        box_cls.as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        right_x,
        box_y,
        box_w,
        box_h,
        hwnd,
        null_mut(),
        hinst,
        null_mut(),
    );
    if !hotkey_box.is_null() {
        SetWindowLongPtrW(hotkey_box, GWLP_USERDATA, state_ptr as isize);
        apply_font(hotkey_box, st.font);
    }
    st.hotkey_box = hotkey_box;

    let clear_btn = pm_mk_button(
        hwnd,
        "清除",
        right_x + box_w + gap,
        box_y,
        clear_w,
        box_h,
        ID_SH_CLEAR,
        st.font,
        &mut st.btn_tags,
    );

    let callout_top = box_y + box_h + scale(18, dpi);
    let callout_h = scale(82, dpi);
    st.callout_rc = RECT {
        left: right_x,
        top: callout_top,
        right: right_x + right_w,
        bottom: (callout_top + callout_h).min(footer_div_y - scale(40, dpi)),
    };

    let err_label = mk_static(
        hwnd,
        "",
        right_x,
        footer_div_y - scale(32, dpi),
        right_w,
        scale(22, dpi),
    );
    apply_font(err_label, st.small_font);
    st.err_label = err_label;

    let bottom_h = scale(32, dpi);
    let bottom_y = footer_div_y + (footer_h - bottom_h) / 2;
    let bottom_btn_w = scale(84, dpi);
    let cancel_x = cw - right_pad - bottom_btn_w;
    let ok_x = cancel_x - scale(8, dpi) - bottom_btn_w;
    let ok_btn = pm_mk_button(
        hwnd,
        "确定",
        ok_x,
        bottom_y,
        bottom_btn_w,
        bottom_h,
        IDOK,
        st.font,
        &mut st.btn_tags,
    );
    let cancel_btn = pm_mk_button(
        hwnd,
        "取消",
        cancel_x,
        bottom_y,
        bottom_btn_w,
        bottom_h,
        IDCANCEL,
        st.font,
        &mut st.btn_tags,
    );

    sh_refresh_list(st);
    sh_load_selected(st);
    st.fade = prepare_window_fade_in(hwnd, x, y, dpi, animations_enabled);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    force_foreground_window(hwnd);
    if st.fade.start.is_some() {
        st.fade.start = Some(std::time::Instant::now());
        SetTimer(hwnd, TIMER_SUBDLG_FADE, 8, None);
    }
    if !hotkey_box.is_null() {
        SetFocus(hotkey_box);
    }

    let mut msg: MSG = std::mem::zeroed();
    loop {
        if (*state_ptr).done {
            break;
        }
        let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
        if ret <= 0 {
            if ret == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        let recording = (*state_ptr).recording;
        let hk_box = (*state_ptr).hotkey_box;
        let key_msg = matches!(
            msg.message,
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR | WM_CHAR
        );
        if recording && key_msg && !hk_box.is_null() && GetFocus() == hk_box {
            SendMessageW(hk_box, msg.message, msg.wParam, msg.lParam);
        } else if !recording
            && msg.message == WM_KEYDOWN
            && msg.wParam as u32 == VK_ESCAPE as u32
        {
            SendMessageW(hwnd, WM_COMMAND, IDCANCEL as usize, 0);
        } else if IsDialogMessageW(hwnd, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let result = (*state_ptr).result.take();
    DestroyWindow(hwnd);
    let state = Box::from_raw(state_ptr);
    for tag in state.btn_tags {
        if !tag.is_null() {
            drop(Box::from_raw(tag));
        }
    }
    DeleteObject(state.font);
    DeleteObject(state.bold_font);
    DeleteObject(state.small_font);
    DeleteObject(state.sidebar_brush);
    DeleteObject(state.card_brush);
    DeleteObject(state.input_brush);
    let _ = (clear_btn, ok_btn, cancel_btn);
    result
}

unsafe extern "system" fn settings_dialog_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    // 在创建 &mut SettingsState 之前处理会弹出模态窗口的命令。
    if msg == WM_COMMAND {
        let id = (wparam & 0xFFFF) as i32;
        let notify = ((wparam >> 16) & 0xFFFF) as u32;
        if id == ID_SITE_ADD {
            handle_site_dialog_action(hwnd, state_ptr, None);
            return 0;
        }
        if id == ID_SITE_LIST && notify == LBN_DBLCLK {
            let sel = {
                let state = &*state_ptr;
                if state.site_list.is_null() {
                    None
                } else {
                    let cur = SendMessageW(state.site_list, LB_GETCURSEL, 0, 0);
                    (cur >= 0 && (cur as usize) < state.sites_draft.len()).then_some(cur as usize)
                }
            };
            if let Some(idx) = sel {
                handle_site_dialog_action(hwnd, state_ptr, Some(idx));
            }
            return 0;
        }
        if id == ID_EDIT_HOTZONE {
            handle_edit_hotzone(hwnd, state_ptr);
            return 0;
        }
        if id == ID_MANAGE_SHOT_PROMPTS {
            let (initial, sites, dark_mode, dpi) = {
                let state = &mut *state_ptr;
                end_recording(state);
                (
                    state.screenshot_prompts_draft.clone(),
                    state.sites_draft.clone(),
                    state.is_dark,
                    state.dpi,
                )
            };
            EnableWindow(hwnd, 0);
            let updated = show_prompt_manager_dialog(hwnd, &initial, &sites, dark_mode, dpi);
            EnableWindow(hwnd, 1);
            if let Some(items) = updated {
                (*state_ptr).screenshot_prompts_draft = items;
            }
            force_foreground_window(hwnd);
            return 0;
        }
        if id == ID_MANAGE_SITE_HOTKEYS {
            let (site_names, initial_hotkeys, toggle_hk, shot_hk, dark_mode, dpi) = {
                let state = &mut *state_ptr;
                end_recording(state);
                let names = state
                    .sites_draft
                    .iter()
                    .map(|s| s.name.clone())
                    .collect::<Vec<_>>();
                let hks = state
                    .sites_draft
                    .iter()
                    .map(|s| s.hotkey.clone())
                    .collect::<Vec<_>>();
                (
                    names,
                    hks,
                    state.hotkey_draft.clone(),
                    state.screenshot_hotkey_draft.clone(),
                    state.is_dark,
                    state.dpi,
                )
            };
            EnableWindow(hwnd, 0);
            let updated = show_site_hotkeys_dialog(
                hwnd,
                &site_names,
                &initial_hotkeys,
                toggle_hk.as_ref(),
                shot_hk.as_ref(),
                dark_mode,
                dpi,
            );
            EnableWindow(hwnd, 1);
            if let Some(items) = updated {
                let sel = {
                    let state = &mut *state_ptr;
                    for (site, new_hk) in state.sites_draft.iter_mut().zip(items) {
                        site.hotkey = new_hk;
                    }
                    if state.page_built[PAGE_SITES] && !state.site_list.is_null() {
                        let cur = SendMessageW(state.site_list, LB_GETCURSEL, 0, 0);
                        Some((cur >= 0).then_some(cur as usize))
                    } else {
                        None
                    }
                };
                if let Some(keep) = sel {
                    refresh_sites_list(state_ptr, keep);
                }
            }
            force_foreground_window(hwnd);
            return 0;
        }
        if id == ID_BROWSE_DOWNLOAD_DIR {
            let edit = (*state_ptr).download_dir_edit;
            let current = get_text(edit);
            let initial =
                crate::webview_host::resolve_download_dir((*state_ptr).cfg_path.parent(), &current);
            let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
            match pick_download_dir(hwnd, initial.as_deref()) {
                Ok(Some(path)) => {
                    SetWindowTextW(edit, to_wide(&path).as_ptr());
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                Ok(None) => {}
                Err(err) => {
                    show_modern_dialog(
                        hwnd,
                        ModernDialogSpec {
                            tone: NoticeTone::Error,
                            title: "选择下载目录",
                            body: &format!("无法打开文件夹选择窗口：{err}"),
                            detail: None,
                            copy_label: None,
                            confirm_label: "知道了",
                            cancel_label: None,
                            is_dark,
                            dpi,
                        },
                    );
                }
            }
            return 0;
        }
        if matches!(id, ID_DAV_REVIEW | ID_DAV_MANAGE) {
            if id == ID_DAV_REVIEW {
                dav_sync::review(hwnd);
            } else {
                dav_sync::manage(hwnd);
            }
            refresh_dav_status((*state_ptr).dav_status);
            return 0;
        }
        if id == ID_EXPORT_CONFIG {
            let cfg_path = (*state_ptr).cfg_path.clone();
            let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
            handle_export_config(hwnd, &cfg_path, is_dark, dpi);
            return 0;
        }
        if id == ID_IMPORT_CONFIG {
            handle_import_config(hwnd, state_ptr);
            return 0;
        }
        if id == ID_DAV_BACKUP_CONFIG {
            let cfg_path = (*state_ptr).cfg_path.clone();
            let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
            handle_dav_backup_config(hwnd, &cfg_path, is_dark, dpi);
            return 0;
        }
        if id == ID_DAV_RESTORE_CONFIG {
            handle_dav_restore_config(hwnd, state_ptr);
            return 0;
        }
        if matches!(id, ID_INSTALL_SCRIPT | ID_OPEN_SCRIPTS) {
            let dir = (*state_ptr).cfg_path.with_file_name("scripts");
            let (is_dark, dpi) = ((*state_ptr).is_dark, (*state_ptr).dpi);
            let result = if id == ID_INSTALL_SCRIPT {
                install_script_dialog(hwnd, &dir, is_dark, dpi)
            } else {
                open_script_directory(hwnd, &dir)
            };
            if let Err(message) = result {
                show_modern_dialog(
                    hwnd,
                    ModernDialogSpec {
                        tone: NoticeTone::Error,
                        title: "油猴脚本",
                        body: &message,
                        detail: None,
                        copy_label: None,
                        confirm_label: "知道了",
                        cancel_label: None,
                        is_dark,
                        dpi,
                    },
                );
            }
            return 0;
        }
    }
    if msg == WM_APP_SETTINGS_PAGE {
        switch_page(state_ptr, wparam);
        return 0;
    }

    let state = &mut *state_ptr;

    match msg {
        WM_TIMER if wparam == TIMER_DAV_STATUS && state.page == DAV_PAGE => {
            refresh_dav_status(state.dav_status);
            0
        }
        WM_TIMER if wparam == TIMER_UI_ANIM => {
            let now = std::time::Instant::now();
            let dt_ms = state
                .ui_anim_last_tick
                .map(|prev| (now.duration_since(prev).as_secs_f32() * 1000.0).clamp(1.0, 50.0))
                .unwrap_or(16.0);
            state.ui_anim_last_tick = Some(now);
            let mut any_active = false;

            // 1) 主窗口开场淡入 + 上浮
            if step_window_fade_in(hwnd, &mut state.dlg_fade) {
                any_active = true;
            }

            // 2) 侧边栏选中胶囊平滑滑动 + 强调竖条中段微拉伸
            if let Some(start) = state.nav_anim_start {
                let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                let t = (elapsed / NAV_ANIM_MS).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                state.nav_anim_cur_y = state.nav_anim_from_y
                    + (state.nav_anim_to_y - state.nav_anim_from_y) * eased;
                state.nav_anim_stretch = (t * std::f32::consts::PI).sin().max(0.0);
                if t >= 1.0 {
                    state.nav_anim_cur_y = state.nav_anim_to_y;
                    state.nav_anim_stretch = 0.0;
                    state.nav_anim_start = None;
                } else {
                    any_active = true;
                }
                if !state.nav_panel.is_null() {
                    InvalidateRect(state.nav_panel, null_mut(), 0);
                }
            }

            // 3) 右侧切页交叉淡出遮罩
            if let Some(start) = state.page_fade_start {
                let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                let t = (elapsed / PAGE_FADE_MS).clamp(0.0, 1.0);
                if t >= 1.0 || state.page_fade_hwnd.is_null() {
                    stop_page_crossfade(state);
                } else {
                    let eased = 1.0 - (1.0 - t).powi(3);
                    let alpha = ((1.0 - eased) * 228.0).round().clamp(0.0, 255.0) as u8;
                    SetLayeredWindowAttributes(state.page_fade_hwnd, 0, alpha, LWA_ALPHA);
                    any_active = true;
                }
            }

            // 4) 所有胶囊开关弹性滑动
            for entry in &mut state.toggles {
                if let Some(start) = entry.anim_start {
                    let target = if entry.checked { 1.0 } else { 0.0 };
                    let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                    let t = (elapsed / TOGGLE_ANIM_MS).clamp(0.0, 1.0);
                    let eased = 1.0 - (1.0 - t).powi(3);
                    entry.anim_cur = entry.anim_from + (target - entry.anim_from) * eased;
                    if t >= 1.0 {
                        entry.anim_cur = target;
                        entry.anim_start = None;
                    } else {
                        any_active = true;
                    }
                    InvalidateRect(entry.hwnd, null_mut(), 0);
                }
            }

            // 5) 按钮悬停颜色 90ms 平滑淡变
            let step_hover = dt_ms / BTN_HOVER_MS;
            for b in &mut state.buttons {
                let want = if state.button_hover == Some(b.hwnd) {
                    1.0
                } else {
                    0.0
                };
                if (b.hover_t - want).abs() > 0.001 {
                    if b.hover_t < want {
                        b.hover_t = (b.hover_t + step_hover).min(1.0);
                    } else {
                        b.hover_t = (b.hover_t - step_hover).max(0.0);
                    }
                    if (b.hover_t - want).abs() > 0.001 {
                        any_active = true;
                    }
                    if IsWindowVisible(b.hwnd) != 0 {
                        InvalidateRect(b.hwnd, null_mut(), 0);
                    }
                }
            }

            // 6) 快捷键录制态呼吸脉冲
            if let Some(target) = state.recording_target {
                if state.recording_pulse_start.is_some() {
                    let box_hwnd = match target {
                        HotkeyTarget::Toggle => state.hotkey_box,
                        HotkeyTarget::Screenshot => state.screenshot_hotkey_box,
                    };
                    if !box_hwnd.is_null() && IsWindowVisible(box_hwnd) != 0 {
                        InvalidateRect(box_hwnd, null_mut(), 0);
                        any_active = true;
                    }
                }
            }

            // 7) 站点卡片落位/置顶高亮闪回
            if let Some(start) = state.site_flash_start {
                let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                let t = (elapsed / SITE_FLASH_MS).clamp(0.0, 1.0);
                let row = state.site_flash_row;
                if t >= 1.0 {
                    state.site_flash_start = None;
                    state.site_flash_row = None;
                    state.site_flash_t = 0.0;
                } else {
                    state.site_flash_t = (1.0 - t).powi(2);
                    any_active = true;
                }
                if !state.site_list.is_null() {
                    invalidate_site_row(state.site_list, row);
                }
            }

            // 8) 触发热区微缩蓝条平滑滑移
            if let Some(start) = state.hotzone_anim_start {
                let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                let t = (elapsed / HOTZONE_ANIM_MS).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                let (fs, fe) = state.hotzone_anim_from;
                let (ts, te, _) = state.hot_zone;
                state.hotzone_anim_cur = (fs + (ts - fs) * eased, fe + (te - fe) * eased);
                if t >= 1.0 {
                    state.hotzone_anim_cur = (ts, te);
                    state.hotzone_anim_start = None;
                } else {
                    any_active = true;
                }
                if !state.hotzone_summary.is_null() && IsWindowVisible(state.hotzone_summary) != 0 {
                    InvalidateRect(state.hotzone_summary, null_mut(), 0);
                }
            }

            if !any_active {
                state.ui_anim_running = false;
                state.ui_anim_last_tick = None;
                KillTimer(hwnd, TIMER_UI_ANIM);
            }
            0
        }
        WM_MOVE => {
            if state.page_fade_start.is_some() {
                stop_page_crossfade(state);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let screen_hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let pw = (rc.right - rc.left).max(1);
            let ph = (rc.bottom - rc.top).max(1);
            let mem_dc = CreateCompatibleDC(screen_hdc);
            let mem_bmp = if !mem_dc.is_null() {
                CreateCompatibleBitmap(screen_hdc, pw, ph)
            } else {
                null_mut()
            };
            let use_buf = !mem_dc.is_null() && !mem_bmp.is_null();
            let old_mem_bmp = if use_buf {
                SelectObject(mem_dc, mem_bmp)
            } else {
                null_mut()
            };
            let hdc = if use_buf { mem_dc } else { screen_hdc };

            // 双栏满铺背景：左侧暖纸白/深炭侧栏，右侧纯白/炭黑画布直通到底部栏。
            let sidebar_rc = RECT {
                left: 0,
                top: 0,
                right: state.sidebar_w,
                bottom: rc.bottom,
            };
            let canvas_rc = RECT {
                left: state.sidebar_w,
                top: 0,
                right: rc.right,
                bottom: rc.bottom,
            };
            FillRect(hdc, &sidebar_rc, state.bg_brush);
            FillRect(hdc, &canvas_rc, state.card_brush);

            // 左侧栏品牌头。
            SetBkMode(hdc, TRANSPARENT as i32);
            SelectObject(hdc, state.bold_font);
            SetTextColor(hdc, state.text_col);
            let mut brand_w = to_wide("TopPeek");
            let mut brand_rc = RECT {
                left: scale(18, state.dpi),
                top: scale(18, state.dpi),
                right: state.sidebar_w - scale(12, state.dpi),
                bottom: scale(38, state.dpi),
            };
            DrawTextW(
                hdc,
                brand_w.as_mut_ptr(),
                -1,
                &mut brand_rc,
                DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(hdc, state.small_font);
            SetTextColor(hdc, state.muted_col);
            let mut ver_w = to_wide(&format!("设置 · v{}", env!("CARGO_PKG_VERSION")));
            let mut ver_rc = RECT {
                left: scale(18, state.dpi),
                top: scale(38, state.dpi),
                right: state.sidebar_w - scale(12, state.dpi),
                bottom: scale(58, state.dpi),
            };
            DrawTextW(
                hdc,
                ver_w.as_mut_ptr(),
                -1,
                &mut ver_rc,
                DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            );

            // 3 处 1px 极细分割线：侧栏竖线、页标题下横线、footer 上方通宽横线。
            let border_brush = CreateSolidBrush(state.border_col);
            let sidebar_line = RECT {
                left: state.sidebar_w,
                top: 0,
                right: state.sidebar_w + 1,
                bottom: rc.bottom,
            };
            FillRect(hdc, &sidebar_line, border_brush);

            let content_left = state.card.left + scale(28, state.dpi);
            let content_right = state.card.right - scale(28, state.dpi);
            let title_line_y = state.card.top + scale(54, state.dpi);
            let title_line = RECT {
                left: content_left,
                top: title_line_y,
                right: content_right,
                bottom: title_line_y + 1,
            };
            FillRect(hdc, &title_line, border_brush);

            let footer_line = RECT {
                left: state.sidebar_w,
                top: state.card.bottom,
                right: rc.right,
                bottom: state.card.bottom + 1,
            };
            FillRect(hdc, &footer_line, border_brush);
            DeleteObject(border_brush);

            // 声明式分组圆角卡片（SectionCard）与底部提示栏（CalloutBox）：
            // 严格拆分阶段 1（纯 GDI+ 卡片与图标）→ GdipDeleteGraphics → 阶段 2（纯 GDI 标题、分割线、文案与静态标签）。
            let card_r = scale(8, state.dpi) as f32;
            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeHighQuality);
                for card in &state.section_cards {
                    if card.page != state.page {
                        continue;
                    }
                    let mut cp: *mut GpPath = null_mut();
                    if GdipCreatePath(FillModeAlternate, &mut cp) == 0 && !cp.is_null() {
                        add_round_rect_path(
                            cp,
                            card.rect.left as f32 + 0.5,
                            card.rect.top as f32 + 0.5,
                            (card.rect.right - card.rect.left - 1).max(1) as f32,
                            (card.rect.bottom - card.rect.top - 1).max(1) as f32,
                            card_r,
                        );
                        let mut cfill: *mut GpSolidFill = null_mut();
                        if GdipCreateSolidFill(colorref_to_argb(state.card_col), &mut cfill) == 0
                            && !cfill.is_null()
                        {
                            GdipFillPath(g, cfill as *mut GpBrush, cp);
                            GdipDeleteBrush(cfill as *mut GpBrush);
                        }
                        let mut cpen: *mut GpPen = null_mut();
                        if GdipCreatePen1(
                            colorref_to_argb(state.border_col),
                            1.0,
                            UnitPixel,
                            &mut cpen,
                        ) == 0
                            && !cpen.is_null()
                        {
                            GdipDrawPath(g, cpen, cp);
                            GdipDeletePen(cpen);
                        }
                        GdipDeletePath(cp);
                    }
                }
                for box_item in &state.callout_boxes {
                    if box_item.page != state.page {
                        continue;
                    }
                    let br = &box_item.rect;
                    let mut bp: *mut GpPath = null_mut();
                    if GdipCreatePath(FillModeAlternate, &mut bp) == 0 && !bp.is_null() {
                        add_round_rect_path(
                            bp,
                            br.left as f32,
                            br.top as f32,
                            (br.right - br.left).max(1) as f32,
                            (br.bottom - br.top).max(1) as f32,
                            card_r,
                        );
                        let mut bfill: *mut GpSolidFill = null_mut();
                        if GdipCreateSolidFill(colorref_to_argb(state.hover_col), &mut bfill) == 0
                            && !bfill.is_null()
                        {
                            GdipFillPath(g, bfill as *mut GpBrush, bp);
                            GdipDeleteBrush(bfill as *mut GpBrush);
                        }
                        GdipDeletePath(bp);
                    }
                    // 左侧 14 DIP 圆形 `i` 线框图标
                    let icon_d = scale(14, state.dpi) as f32;
                    let ix = (br.left + scale(12, state.dpi)) as f32;
                    let iy = br.top as f32 + ((br.bottom - br.top) as f32 - icon_d) * 0.5;
                    let pen_w = 1.2 * (state.dpi as f32 / 96.0);
                    let mut ipen: *mut GpPen = null_mut();
                    if GdipCreatePen1(
                        colorref_to_argb(state.muted_col),
                        pen_w,
                        UnitPixel,
                        &mut ipen,
                    ) == 0
                        && !ipen.is_null()
                    {
                        GdipSetPenStartCap(ipen, LineCapRound);
                        GdipSetPenEndCap(ipen, LineCapRound);
                        GdipDrawEllipse(g, ipen, ix, iy, icon_d, icon_d);
                        let cx = ix + icon_d * 0.5;
                        GdipDrawLine(
                            g,
                            ipen,
                            cx,
                            iy + icon_d * 0.44,
                            cx,
                            iy + icon_d * 0.74,
                        );
                        GdipDrawLine(
                            g,
                            ipen,
                            cx,
                            iy + icon_d * 0.27,
                            cx,
                            iy + icon_d * 0.30,
                        );
                        GdipDeletePen(ipen);
                    }
                }
                GdipDeleteGraphics(g);
            }

            // 阶段 2：纯 GDI（分组标题、卡片内部分割线、CalloutBox 文案、静态标签）
            let div_col = blend_color(state.card_col, state.border_col, 0.55);
            let div_brush = CreateSolidBrush(div_col);
            let inset_x = scale(14, state.dpi);
            SetBkMode(hdc, TRANSPARENT as i32);
            let old_paint_font = SelectObject(hdc, state.small_font);
            for card in &state.section_cards {
                if card.page != state.page {
                    continue;
                }
                SelectObject(hdc, state.small_font);
                SetTextColor(hdc, state.muted_col);
                let mut t_rc = RECT {
                    left: card.rect.left + scale(2, state.dpi),
                    top: card.rect.top - scale(20, state.dpi),
                    right: card.rect.right,
                    bottom: card.rect.top - scale(2, state.dpi),
                };
                let mut tw = to_wide(&card.title);
                DrawTextW(
                    hdc,
                    tw.as_mut_ptr(),
                    -1,
                    &mut t_rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                for &dy in &card.dividers {
                    let sep = RECT {
                        left: card.rect.left + inset_x,
                        top: dy,
                        right: card.rect.right - inset_x,
                        bottom: dy + 1,
                    };
                    FillRect(hdc, &sep, div_brush);
                }
            }
            DeleteObject(div_brush);

            for box_item in &state.callout_boxes {
                if box_item.page != state.page {
                    continue;
                }
                let br = &box_item.rect;
                SelectObject(hdc, state.small_font);
                SetTextColor(hdc, state.muted_col);
                let mut trc = RECT {
                    left: br.left + scale(34, state.dpi),
                    top: br.top + scale(8, state.dpi),
                    right: br.right - scale(12, state.dpi),
                    bottom: br.bottom - scale(8, state.dpi),
                };
                let mut bw = to_wide(&box_item.text);
                DrawTextW(
                    hdc,
                    bw.as_mut_ptr(),
                    -1,
                    &mut trc,
                    DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                );
            }

            // 批量绘制当前页只读静态标签（替代十余个 STATIC 子窗口，大幅缩短开窗耗时）。
            for lbl in &state.static_labels {
                if lbl.page != state.page {
                    continue;
                }
                SelectObject(
                    hdc,
                    if lbl.small {
                        state.small_font
                    } else {
                        state.font
                    },
                );
                SetTextColor(
                    hdc,
                    if lbl.muted {
                        state.muted_col
                    } else {
                        state.text_col
                    },
                );
                let mut lrc = lbl.rect;
                let mut wide = to_wide(&lbl.text);
                let flags = if lbl.vcenter {
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
                } else {
                    DT_LEFT | DT_SINGLELINE | DT_NOPREFIX
                };
                DrawTextW(hdc, wide.as_mut_ptr(), -1, &mut lrc, flags);
            }
            SelectObject(hdc, old_paint_font);

            // 当前页可见 EDIT 的 1px 圆角边框（6 DIP 圆角）：默认 border_col，聚焦时 accent_col。
            let edit_radius = scale(12, state.dpi);
            for &(edit_hwnd, ref outer, page) in &state.edits {
                if page != state.page || IsWindowVisible(edit_hwnd) == 0 {
                    continue;
                }
                let focused = GetFocus() == edit_hwnd;
                let edit_pen = CreatePen(
                    PS_SOLID,
                    1,
                    if focused {
                        state.accent_col
                    } else {
                        state.border_col
                    },
                );
                let old_edit_pen = SelectObject(hdc, edit_pen);
                let old_edit_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
                RoundRect(
                    hdc,
                    outer.left,
                    outer.top,
                    outer.right,
                    outer.bottom,
                    edit_radius,
                    edit_radius,
                );
                SelectObject(hdc, old_edit_brush);
                SelectObject(hdc, old_edit_pen);
                DeleteObject(edit_pen);
            }
            if use_buf {
                let bx = ps.rcPaint.left.clamp(0, pw);
                let by = ps.rcPaint.top.clamp(0, ph);
                let bw = (ps.rcPaint.right.clamp(0, pw) - bx).max(0);
                let bh = (ps.rcPaint.bottom.clamp(0, ph) - by).max(0);
                if bw > 0 && bh > 0 {
                    BitBlt(screen_hdc, bx, by, bw, bh, mem_dc, bx, by, SRCCOPY);
                }
                SelectObject(mem_dc, old_mem_bmp);
                DeleteObject(mem_bmp);
                DeleteDC(mem_dc);
            } else if !mem_dc.is_null() {
                DeleteDC(mem_dc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORDLG => state.card_brush as LRESULT,
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            SetBkColor(hdc, state.card_col);
            SetTextColor(
                hdc,
                if ctrl == state.err_label {
                    state.error_col
                } else if state.muted.contains(&ctrl) {
                    state.muted_col
                } else {
                    state.text_col
                },
            );
            state.card_brush as LRESULT
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            if msg == WM_CTLCOLORLISTBOX && ctrl == state.site_list {
                SetBkColor(hdc, state.card_col);
                SetTextColor(hdc, state.text_col);
                return state.card_brush as LRESULT;
            }
            SetBkColor(hdc, state.card_col);
            SetTextColor(hdc, state.text_col);
            state.input_brush as LRESULT
        }
        WM_MEASUREITEM => {
            let mis = &mut *(lparam as *mut MEASUREITEMSTRUCT);
            if mis.CtlID == ID_SITE_LIST as u32 {
                let (item_h, _, _) = site_card_metrics(state.dpi);
                mis.itemHeight = item_h as u32;
                return 1;
            }
            0
        }
        WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.card_col);
            SetTextColor(hdc, state.text_col);
            state.card_brush as LRESULT
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            if dis.CtlType == ODT_LISTBOX || dis.CtlID == ID_SITE_LIST as u32 {
                paint_site_card_item(state, dis);
            } else if let Some(idx) = state.toggles.iter().position(|t| t.hwnd == dis.hwndItem) {
                paint_toggle_switch(state, dis, idx);
            } else {
                paint_owner_button(state, dis);
            }
            1
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            let notify = ((wparam >> 16) & 0xFFFF) as u32;
            let ctrl = lparam as HWND;
            if notify == EN_SETFOCUS || notify == EN_KILLFOCUS {
                // 输入框聚焦 / 失焦：仅局部重绘对应外框区域，避免重绘整个设置窗口。
                if let Some(&(_, outer, _)) = state.edits.iter().find(|&&(h, _, _)| h == ctrl) {
                    let dirty = RECT {
                        left: outer.left - 2,
                        top: outer.top - 2,
                        right: outer.right + 2,
                        bottom: outer.bottom + 2,
                    };
                    InvalidateRect(hwnd, &dirty, 0);
                } else {
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                return 0;
            }
            if notify == BN_CLICKED {
                if let Some(idx) = state.toggles.iter().position(|t| t.hwnd == ctrl) {
                    let animations = state.animations_enabled;
                    let entry = &mut state.toggles[idx];
                    entry.checked = !entry.checked;
                    if animations {
                        entry.anim_from = entry.anim_cur;
                        entry.anim_start = Some(std::time::Instant::now());
                        ensure_ui_anim_timer(state);
                    } else {
                        let v = if entry.checked { 1.0 } else { 0.0 };
                        entry.anim_from = v;
                        entry.anim_cur = v;
                        entry.anim_start = None;
                    }
                    InvalidateRect(ctrl, null_mut(), 0);
                    return 0;
                }
            }
            if id == ID_DAV_TOGGLE_PW {
                state.dav_pw_visible = !state.dav_pw_visible;
                let ch = if state.dav_pw_visible { 0 } else { '●' as usize };
                SendMessageW(state.dav_password, EM_SETPASSWORDCHAR, ch, 0);
                InvalidateRect(state.dav_password, null_mut(), 1);
                if let Some(btn) = state
                    .buttons
                    .iter_mut()
                    .find(|b| b.hwnd == state.dav_pw_eye_btn)
                {
                    btn.icon = Some(if state.dav_pw_visible {
                        BtnIcon::EyeOff
                    } else {
                        BtnIcon::Eye
                    });
                }
                InvalidateRect(state.dav_pw_eye_btn, null_mut(), 0);
                return 0;
            }
            if id == ID_SITE_LIST && notify == LBN_SELCHANGE {
                return 0;
            }
            if notify == CBN_SELCHANGE && ctrl == state.screenshot_target_combo {
                if let Some(site) = state.sites_draft.get(combo_index(ctrl)) {
                    state.screenshot_target_draft = site.name.clone();
                }
                return 0;
            }
            if state.page == DAV_PAGE
                && ((notify == EN_CHANGE
                    && [state.dav_url, state.dav_username, state.dav_password].contains(&ctrl))
                    || (notify == CBN_SELCHANGE && ctrl == state.dav_minutes))
            {
                state.dav_dirty = true;
                set_error(state, "");
                return 0;
            }
            if matches!(id, ID_DAV_TEST | ID_DAV_SYNC) {
                let (config, password) = dav_draft(state);
                match dav_sync::start(config, password, id == ID_DAV_TEST) {
                    Ok(()) => {
                        set_error(state, "");
                        refresh_dav_status(state.dav_status);
                    }
                    Err(message) => set_error(state, &message),
                }
                return 0;
            }
            if id == IDOK {
                let mut used_hotkeys: Vec<(String, HotkeySpec, bool)> = Vec::new();
                if let Some(hk) = state.hotkey_draft.clone() {
                    used_hotkeys.push(("全局显隐热键".to_string(), hk, false));
                }
                if let Some(hk) = state.screenshot_hotkey_draft.clone() {
                    if used_hotkeys
                        .iter()
                        .any(|(_, u, _)| u.modifiers == hk.modifiers && u.vk == hk.vk)
                    {
                        switch_page(state_ptr, PAGE_HOTKEYS);
                        set_error(state, "全局显隐热键与截图发送热键不能相同");
                        SetFocus(state.screenshot_hotkey_box);
                        return 0;
                    }
                    used_hotkeys.push(("截图发送热键".to_string(), hk, false));
                }
                for site in &state.sites_draft {
                    if let Some(hk) = site.hotkey.clone() {
                        let name = site.name.as_str();
                        if let Some((owner_name, _, _)) = used_hotkeys
                            .iter()
                            .find(|(_, u, _)| u.modifiers == hk.modifiers && u.vk == hk.vk)
                        {
                            switch_page(state_ptr, PAGE_HOTKEYS);
                            set_error(
                                state,
                                &format!("「{name}」的热键与「{owner_name}」冲突"),
                            );
                            SetFocus(state.manage_site_hotkeys_btn);
                            return 0;
                        }
                        used_hotkeys.push((name.to_string(), hk, true));
                    }
                }
                for (label, hk, is_site) in used_hotkeys {
                    if !(state.validate)(&hk) {
                        // 先切回热键页再写错误，否则提示会被切页时的 set_error("") 清掉。
                        switch_page(state_ptr, PAGE_HOTKEYS);
                        set_error(
                            state,
                            &format!("「{label}」热键已被其他程序占用，请更换组合"),
                        );
                        if !is_site && label == "全局显隐热键" {
                            SetFocus(state.hotkey_box);
                        } else if !is_site {
                            SetFocus(state.screenshot_hotkey_box);
                        } else {
                            SetFocus(state.manage_site_hotkeys_btn);
                        }
                        return 0;
                    }
                }
                if state.dav_dirty {
                    let (config, password) = dav_draft(state);
                    if let Err(message) = dav_sync::save(config, password) {
                        switch_page(state_ptr, DAV_PAGE);
                        set_error(state, &message);
                        return 0;
                    }
                }
                let cfg_ref = state.cfg_snapshot.as_ref().unwrap();
                state.result = Some(collect_result(state, cfg_ref));
                state.done = true;
                return 0;
            }
            if id == IDCANCEL {
                state.result = None;
                state.done = true;
                return 0;
            }
            if id == ID_OPEN_CONFIG_FILE {
                let path_wide = to_wide(&state.cfg_path.to_string_lossy());
                let op = to_wide("open");
                ShellExecuteW(
                    hwnd,
                    op.as_ptr(),
                    path_wide.as_ptr(),
                    null_mut(),
                    null_mut(),
                    SW_SHOWNORMAL,
                );
                return 0;
            }
            if id == ID_CHECK_UPDATE {
                crate::updater::check_for_updates_async();
                return 0;
            }
            if id == ID_RESTORE_DEFAULT {
                state.hotkey_draft = parse_hotkey("Ctrl+Alt+Space");
                end_recording(state);
                set_error(state, "");
                InvalidateRect(state.hotkey_box, null_mut(), 0);
                return 0;
            }
            if id == ID_CLEAR_HOTKEY {
                state.hotkey_draft = None;
                end_recording(state);
                set_error(state, "");
                InvalidateRect(state.hotkey_box, null_mut(), 0);
                return 0;
            }
            if id == ID_RESTORE_SHOT_HOTKEY {
                state.screenshot_hotkey_draft = parse_hotkey("Ctrl+Alt+A");
                end_recording(state);
                set_error(state, "");
                InvalidateRect(state.screenshot_hotkey_box, null_mut(), 0);
                return 0;
            }
            if id == ID_CLEAR_SHOT_HOTKEY {
                state.screenshot_hotkey_draft = None;
                end_recording(state);
                set_error(state, "");
                InvalidateRect(state.screenshot_hotkey_box, null_mut(), 0);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            stop_page_crossfade(state);
            KillTimer(hwnd, TIMER_UI_ANIM);
            state.ui_anim_running = false;
            state.result = None;
            state.done = true;
            0
        }
        WM_DESTROY => {
            stop_page_crossfade(state);
            KillTimer(hwnd, TIMER_UI_ANIM);
            state.ui_anim_running = false;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_dialog_font(dpi: u32, size_dip: i32, weight: i32) -> HFONT {
    const CLEARTYPE_NATURAL_QUALITY: u32 = 6;
    let height = -scale(size_dip, dpi);
    let face = to_wide("Microsoft YaHei UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_NATURAL_QUALITY,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}

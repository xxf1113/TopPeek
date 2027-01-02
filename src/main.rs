#![windows_subsystem = "windows"]

mod animator;
mod config;
mod context_menu;
mod dav_client;
mod dav_sync;
mod dialog;
mod edge;
mod focus;
mod hotzone_editor;
mod monitor;
mod screenshot;
mod selection;
mod settings_dialog;
mod tab_switcher;
mod tabbar;
mod tray;
mod ui_theme;
mod updater;
mod userscript;
mod webview_host;

use crate::webview_host::{
    PanelHost, WM_APP_HOST_DPI, WM_APP_HOST_ENV_FAILED, WM_APP_HOST_ESC, WM_APP_HOST_FAVICON,
    WM_APP_HOST_LOADING, WM_APP_HOST_SCREENSHOT_FALLBACK, WM_APP_HOST_TAB,
    WM_APP_HOST_TEXT_FALLBACK, WM_APP_HOST_ZOOM,
};
use selection::SelectionCardOutcome;
use animator::{
    animation_frame, animation_progress, capture_screen_rect, slide_distance, wake_threshold,
    AnimProxy, SiteSnapshot,
};
use config::{
    config_path, detect_windows_theme, format_dimension, format_external_link_mode,
    format_horizontal_pos, format_pct_value, format_theme_pref, load_or_create_config,
    normalize_hot_zone, save_ini_screenshot_prompts, save_ini_site_zoom, save_ini_sites,
    update_ini_key, AnimStyle, Config, Dimension, HorizontalPos, HostType, HotkeySpec, SiteEntry,
    Theme, ThemePref,
};
use edge::{
    activate_edge_window, apply_edge_window_theme, close_edge_window, find_edge_exe,
    hide_edge_window, is_owned_by_edge, is_valid_window, is_window_above, is_window_showing,
    measure_frame_insets, move_panel_pair_fast, position_edge_window, read_edge_visible_rect,
    refresh_edge_window, resize_edge_no_zorder, set_edge_topmost, show_edge_notopmost,
    spawn_and_capture_app_window, wait_vsync, FrameInsets,
};
use monitor::{
    compute_geometry, ease_out_cubic, is_fullscreen_active, is_in_hot_zone, is_in_panel_area,
    primary_monitor, MonitorInfo, PanelGeometry,
};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::Instant;
use tab_switcher::{TabSwitcher, WM_SWITCHER_PICK};
use tabbar::{
    to_wide, TabBar, WM_TAB_ADJUST_OPACITY, WM_TAB_ADJUST_WIDTH, WM_TAB_BEGIN_DRAG,
    WM_TAB_BEGIN_REORDER, WM_TAB_CONTEXT_MENU, WM_TAB_HIDE_NOW, WM_TAB_NARROW,
    WM_TAB_OPEN_SETTINGS, WM_TAB_OVERFLOW_MENU, WM_TAB_REFRESH, WM_TAB_SWITCH_SITE,
    WM_TAB_TOGGLE_PIN, WM_TAB_WIDEN,
};
use tray::{
    TrayIcon, ID_EDIT_HOTZONE, ID_EXIT, ID_OPEN_CONFIG, ID_PAUSE, ID_PIN, ID_POS_CENTER,
    ID_POS_LEFT, ID_POS_RIGHT, ID_REFRESH, ID_RELOAD_CONFIG, ID_RESTART, ID_SETTINGS, ID_SITE_BASE,
    ID_TOGGLE, ID_TOGGLE_THEME, ID_WIDTH_100, ID_WIDTH_24, ID_WIDTH_35, ID_WIDTH_50, ID_WIDTH_60,
    ID_WIDTH_75, WM_APP_TRAY,
};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, GlobalFree, ERROR_ALREADY_EXISTS, HWND, LPARAM,
    LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, Sleep};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX,
};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LBUTTON,
    VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, KillTimer, PeekMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer, SetWindowLongPtrW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, CREATESTRUCTW,
    EVENT_SYSTEM_FOREGROUND, GWLP_USERDATA, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    PM_REMOVE, SW_SHOWNORMAL, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONUP,
    WM_QUIT, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW,
};

const TIMER_POLL: usize = 1;
const TIMER_PRELOAD: usize = 3;
const TIMER_TAB_HOLD: usize = 4;
const TIMER_DAV: usize = 5;

const POLL_INTERVAL_MS: u32 = 50;
const TAB_HOLD_DELAY_MS: u32 = 120;
const FOCUS_STABLE_MS: u128 = 300;
const WEBVIEW_SWITCH_HOLD_MS: u64 = 32;
const WEBVIEW_SWITCH_FADE_MS: u64 = 95;
const WEBVIEW_SWITCH_NO_ANIM_HOLD_MS: u64 = 38;
const HOTKEY_ID: i32 = 1;
const SCREENSHOT_HOTKEY_ID: i32 = 2;
const SITE_HOTKEY_ID_BASE: i32 = 100;
const WM_APP_FOREGROUND_CHANGED: u32 = WM_APP + 35;
const WM_APP_TAB_HOLD_DOWN: u32 = WM_APP + 31;
const WM_APP_TAB_HOLD_UP: u32 = WM_APP + 32;
const WM_APP_SWITCHER_NAV: u32 = WM_APP + 33;
const WM_APP_SWITCHER_CANCEL: u32 = WM_APP + 34;
const WM_ENDSESSION: u32 = 0x0016;
const WM_POWERBROADCAST: u32 = 0x0218;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WM_SETTINGCHANGE: u32 = 0x001A;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;
const WTS_CONSOLE_CONNECT: usize = 0x1;
const WTS_CONSOLE_DISCONNECT: usize = 0x2;
const WTS_REMOTE_CONNECT: usize = 0x3;
const WTS_REMOTE_DISCONNECT: usize = 0x4;
const WTS_SESSION_LOGON: usize = 0x5;
const WTS_SESSION_LOGOFF: usize = 0x6;
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;
const PBT_APMSUSPEND: usize = 0x4;
const PBT_APMRESUMESUSPEND: usize = 0x7;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;

static CONTROLLER_HWND: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_EDGE_HWND: AtomicIsize = AtomicIsize::new(0);
static TABBAR_HWND: AtomicIsize = AtomicIsize::new(0);
static ENABLE_TAB_CYCLE: AtomicBool = AtomicBool::new(false);
static SWALLOWED_TAB_DOWN: AtomicBool = AtomicBool::new(false);
static SWALLOWED_ESC_DOWN: AtomicBool = AtomicBool::new(false);
static TAB_IS_HELD: AtomicBool = AtomicBool::new(false);
static TAB_FORWARD: AtomicBool = AtomicBool::new(true);
static TAB_SWITCHER_OPEN: AtomicBool = AtomicBool::new(false);
static TAB_HOLD_DONE: AtomicBool = AtomicBool::new(false);
static RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

fn copy_text_to_clipboard(hwnd: HWND, text: &str) -> bool {
    const CF_UNICODETEXT: u32 = 13;
    let wide = to_wide(text);
    let bytes = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(hmem);
        EmptyClipboard();
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            GlobalFree(hmem);
        }
        CloseClipboard();
        ok
    }
}

fn is_left_mouse_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
}

fn focus_loss_timeout_reached(since: Option<Instant>, now: Instant, delay_ms: u32) -> bool {
    since.is_some_and(|started| now.duration_since(started).as_millis() >= delay_ms as u128)
}

fn register_session_notification(hwnd: HWND) -> bool {
    type WtsRegisterSessionNotificationFn = unsafe extern "system" fn(HWND, u32) -> i32;
    unsafe {
        let lib = LoadLibraryW(to_wide("wtsapi32.dll").as_ptr());
        if lib.is_null() {
            return false;
        }
        let mut ok = false;
        if let Some(proc) = GetProcAddress(lib, c"WTSRegisterSessionNotification".as_ptr() as *const u8) {
            let register = std::mem::transmute::<unsafe extern "system" fn() -> isize, WtsRegisterSessionNotificationFn>(proc);
            ok = register(hwnd, NOTIFY_FOR_THIS_SESSION) != 0;
        }
        FreeLibrary(lib);
        ok
    }
}

fn unregister_session_notification(hwnd: HWND) {
    type WtsUnRegisterSessionNotificationFn = unsafe extern "system" fn(HWND) -> i32;
    unsafe {
        let lib = LoadLibraryW(to_wide("wtsapi32.dll").as_ptr());
        if lib.is_null() {
            return;
        }
        if let Some(proc) = GetProcAddress(lib, c"WTSUnRegisterSessionNotification".as_ptr() as *const u8) {
            let unregister = std::mem::transmute::<unsafe extern "system" fn() -> isize, WtsUnRegisterSessionNotificationFn>(proc);
            let _ = unregister(hwnd);
        }
        FreeLibrary(lib);
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && id_object == 0 && !hwnd.is_null() {
        let ctrl = CONTROLLER_HWND.load(Ordering::Relaxed);
        if ctrl != 0 {
            PostMessageW(ctrl as HWND, WM_APP_FOREGROUND_CHANGED, hwnd as usize, 0);
        }
    }
}

unsafe extern "system" fn keyboard_hook_proc(
    n_code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if n_code >= 0 && lparam != 0 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        let msg = wparam as u32;
        if (kb.flags & LLKHF_INJECTED) == 0 {
            if kb.vkCode == VK_TAB as u32 {
                if msg == WM_KEYUP && SWALLOWED_TAB_DOWN.swap(false, Ordering::Relaxed) {
                    let held = TAB_IS_HELD.swap(false, Ordering::Relaxed);
                    let done = TAB_HOLD_DONE.swap(false, Ordering::Relaxed);
                    if held && !done {
                        let ctrl = CONTROLLER_HWND.load(Ordering::Relaxed);
                        if ctrl != 0 {
                            PostMessageW(
                                ctrl as HWND,
                                WM_APP_TAB_HOLD_UP,
                                usize::from(TAB_FORWARD.load(Ordering::Relaxed)),
                                0,
                            );
                        }
                    }
                    return 1;
                }
                if msg == WM_KEYDOWN && SWALLOWED_TAB_DOWN.load(Ordering::Relaxed) {
                    return 1;
                }
                if msg == WM_KEYDOWN && ENABLE_TAB_CYCLE.load(Ordering::Relaxed) {
                    let active_edge = ACTIVE_EDGE_HWND.load(Ordering::Relaxed) as HWND;
                    if !active_edge.is_null() {
                        let alt_down = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
                        let win_down = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0
                            || (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
                        if !alt_down && !win_down {
                            let fg = GetForegroundWindow();
                            let fg_on_panel = !fg.is_null()
                                && (webview_host::is_panel_foreground(fg, active_edge)
                                    || is_owned_by_edge(fg, active_edge));
                            let tb_hwnd = TABBAR_HWND.load(Ordering::Relaxed);
                            let mut pt: POINT = std::mem::zeroed();
                            let over_tabbar = tb_hwnd != 0
                                && GetCursorPos(&mut pt) != 0
                                && WindowFromPoint(pt) == (tb_hwnd as HWND);

                            if fg_on_panel || over_tabbar {
                                let ctrl = CONTROLLER_HWND.load(Ordering::Relaxed);
                                if ctrl != 0 && !TAB_IS_HELD.swap(true, Ordering::Relaxed) {
                                    let shift_down =
                                        (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
                                    let forward = !shift_down;
                                    TAB_FORWARD.store(forward, Ordering::Relaxed);
                                    TAB_HOLD_DONE.store(false, Ordering::Relaxed);
                                    SWALLOWED_TAB_DOWN.store(true, Ordering::Relaxed);
                                    PostMessageW(
                                        ctrl as HWND,
                                        WM_APP_TAB_HOLD_DOWN,
                                        usize::from(forward),
                                        0,
                                    );
                                }
                                if ctrl != 0 {
                                    return 1;
                                }
                            }
                        }
                    }
                }
            } else if TAB_SWITCHER_OPEN.load(Ordering::Relaxed) {
                let action = match kb.vkCode {
                    code if code == VK_LEFT as u32
                        || code == VK_RIGHT as u32
                        || code == VK_UP as u32
                        || code == VK_DOWN as u32 =>
                    {
                        Some((WM_APP_SWITCHER_NAV, kb.vkCode as usize, false))
                    }
                    code if (0x31..=0x39).contains(&code) => {
                        Some((WM_SWITCHER_PICK, (code - 0x31) as usize, true))
                    }
                    code if code == VK_RETURN as u32 => Some((WM_APP_TAB_HOLD_UP, 1, true)),
                    code if code == VK_ESCAPE as u32 => Some((WM_APP_SWITCHER_CANCEL, 0, true)),
                    _ => None,
                };
                if let Some((message, value, finishes_hold)) = action {
                    if msg == WM_KEYDOWN {
                        if finishes_hold {
                            TAB_HOLD_DONE.store(true, Ordering::Relaxed);
                        }
                        let ctrl = CONTROLLER_HWND.load(Ordering::Relaxed);
                        if ctrl != 0 {
                            PostMessageW(ctrl as HWND, message, value, 0);
                        }
                    }
                    if msg == WM_KEYDOWN || msg == WM_KEYUP {
                        return 1;
                    }
                }
            } else if kb.vkCode == VK_ESCAPE as u32 {
                if msg == WM_KEYDOWN {
                    let active_edge = ACTIVE_EDGE_HWND.load(Ordering::Relaxed) as HWND;
                    if !active_edge.is_null() {
                        let ctrl_down = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
                        let alt_down = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
                        let shift_down = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
                        let win_down = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0
                            || (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
                        if !ctrl_down && !alt_down && !shift_down && !win_down {
                            let fg = GetForegroundWindow();
                            let fg_is_panel = !fg.is_null()
                                && (webview_host::is_panel_foreground(fg, active_edge)
                                    || fg == active_edge);
                            let tb_hwnd = TABBAR_HWND.load(Ordering::Relaxed);
                            let mut pt: POINT = std::mem::zeroed();
                            let over_tabbar = tb_hwnd != 0
                                && GetCursorPos(&mut pt) != 0
                                && WindowFromPoint(pt) == (tb_hwnd as HWND);

                            if fg_is_panel || over_tabbar {
                                let ctrl = CONTROLLER_HWND.load(Ordering::Relaxed);
                                if ctrl != 0 {
                                    SWALLOWED_ESC_DOWN.store(true, Ordering::Relaxed);
                                    PostMessageW(ctrl as HWND, WM_TAB_HIDE_NOW, 0, 0);
                                    return 1;
                                }
                            }
                        }
                    }
                } else if msg == WM_KEYUP && SWALLOWED_ESC_DOWN.swap(false, Ordering::Relaxed) {
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(null_mut(), n_code, wparam, lparam)
}

#[derive(Clone, Copy)]
struct ActiveDrag {
    mode: u8,
    start_cursor_x: i32,
    start_x: i32,
    start_w: i32,
    last_x: i32,
    last_w: i32,
}

#[derive(Clone, Copy)]
struct TabReorderDrag {
    current_idx: usize,
    start_cursor_x: i32,
    moved: bool,
    changed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum PanelState {
    Hidden,
    Showing {
        start: Instant,
        from_progress: f32,
        from_y: i32,
        activate_on_finish: bool,
        use_proxy: bool,
        edge_woken: bool,
    },
    Shown,
    Switching {
        start: Instant,
        duration_ms: u32,
    },
    Hiding {
        start: Instant,
        from_progress: f32,
        from_y: i32,
        use_proxy: bool,
    },
}

struct WidthResizeAnim {
    start: Instant,
    duration_ms: u32,
    fade_ms: u32,
    from_x: i32,
    from_w: i32,
    to_x: i32,
    to_w: i32,
    last_x: i32,
    last_w: i32,
    canvas_x: i32,
    canvas_w: i32,
    snap_screen_x: i32,
    proxy_active: bool,
    reached_target: bool,
}

fn ease_out_quart(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

impl WidthResizeAnim {
    fn sample(&self, now: Instant) -> (f32, i32, i32) {
        let elapsed = now.duration_since(self.start).as_secs_f32() * 1000.0;
        let t = (elapsed / self.duration_ms.max(1) as f32).clamp(0.0, 1.0);
        let eased = ease_out_quart(t);
        let x = (self.from_x as f32 + (self.to_x - self.from_x) as f32 * eased).round() as i32;
        let w = (self.from_w as f32 + (self.to_w - self.from_w) as f32 * eased).round() as i32;
        (t, x, w)
    }
}

struct AppState {
    controller_hwnd: HWND,
    cfg_path: PathBuf,
    cfg: Config,
    edge_exe: Option<PathBuf>,
    site_hwnds: Vec<Option<HWND>>,
    site_snapshots: Vec<Option<SiteSnapshot>>,
    site_urls: Vec<String>,
    insets: Option<FrameInsets>,
    active_site: usize,
    pinned: bool,
    paused: bool,
    panel_state: PanelState,
    current_top_y: i32,
    anim_progress: f32,
    hot_since: Option<Instant>,
    away_since: Option<Instant>,
    edge_focused_since: Option<Instant>,
    focus_lost_since: Option<Instant>,
    focus_acquired_since_show: bool,
    hot_rearm_required: bool,
    shown_at: Option<Instant>,
    cursor_entered_panel: bool,
    hold_until_cursor_enter: bool,
    mon: MonitorInfo,
    geom: PanelGeometry,
    tab_bar: Option<TabBar>,
    tab_switcher: Option<TabSwitcher>,
    anim_proxy: Option<AnimProxy>,
    tray: Option<TrayIcon>,
    fg_hook: HWINEVENTHOOK,
    kb_hook: HHOOK,
    active_drag: Option<ActiveDrag>,
    tab_reorder: Option<TabReorderDrag>,
    width_anim: Option<WidthResizeAnim>,
    modal_open: bool,
    external_resize_dirty: bool,
    hotkey_registered: bool,
    screenshot_hotkey_registered: bool,
    session_notif_registered: bool,
    site_hotkey_ids: Vec<i32>,
    screenshot_active: bool,
    spawning: bool,
    /// WebView2 宿主（HostType=webview2 时启用；None 表示旧 Edge 窗口逻辑）
    host: Option<PanelHost>,
}

impl AppState {
    fn new(controller_hwnd: HWND, cfg_path: PathBuf, cfg: Config) -> Self {
        let mon = primary_monitor();
        let geom = compute_geometry(&mon, &cfg);
        let edge_exe = find_edge_exe(&cfg.edge_path);
        let site_urls: Vec<String> = cfg.sites.iter().map(|s| s.url.clone()).collect();
        let site_hwnds = vec![None; site_urls.len()];
        let site_snapshots = (0..site_urls.len()).map(|_| None).collect();

        Self {
            controller_hwnd,
            cfg_path,
            cfg,
            edge_exe,
            site_hwnds,
            site_snapshots,
            site_urls,
            insets: None,
            active_site: 0,
            pinned: false,
            paused: false,
            panel_state: PanelState::Hidden,
            current_top_y: mon.top - geom.vis_h,
            anim_progress: 0.0,
            hot_since: None,
            away_since: None,
            edge_focused_since: None,
            focus_lost_since: None,
            focus_acquired_since_show: false,
            hot_rearm_required: false,
            shown_at: None,
            cursor_entered_panel: false,
            hold_until_cursor_enter: false,
            mon,
            geom,
            tab_bar: None,
            tab_switcher: None,
            anim_proxy: None,
            tray: None,
            fg_hook: null_mut(),
            kb_hook: null_mut(),
            active_drag: None,
            tab_reorder: None,
            width_anim: None,
            modal_open: false,
            external_resize_dirty: false,
            hotkey_registered: false,
            screenshot_hotkey_registered: false,
            session_notif_registered: false,
            site_hotkey_ids: Vec::new(),
            screenshot_active: false,
            spawning: false,
            host: None,
        }
    }

    fn webview_mode(&self) -> bool {
        self.cfg.host_type == HostType::WebView2 && self.host.is_some()
    }

    fn is_panel_fg(&self, fg: HWND, panel_hwnd: HWND) -> bool {
        if self.webview_mode() {
            webview_host::is_panel_foreground(fg, panel_hwnd)
        } else {
            is_owned_by_edge(fg, panel_hwnd)
        }
    }

    fn active_panel_hwnd(&self) -> Option<HWND> {
        if self.webview_mode() {
            self.host.as_ref().map(|h| h.hwnd())
        } else {
            self.site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
        }
    }

    fn ensure_web_host(&mut self) -> bool {
        if self.host.is_some() {
            return true;
        }
        let exe_dir = self.cfg_path.parent().map(|p| p.to_path_buf());
        match PanelHost::create(
            self.controller_hwnd,
            &self.cfg,
            &self.mon,
            exe_dir.as_deref(),
        ) {
            Some(host) => {
                trace("WebView2: 宿主面板已创建");
                self.host = Some(host);
                self.sync_web_sites();
                true
            }
            None => {
                trace("WebView2: 宿主窗口创建失败，回退旧 Edge 宿主");
                false
            }
        }
    }

    fn sync_web_sites(&mut self) {
        let Some(host) = &mut self.host else {
            return;
        };
        host.sync_sites(&self.cfg.sites, self.cfg.max_preload_sites);
        if self.active_site < self.cfg.sites.len() {
            host.set_active(self.active_site);
        }
    }

    /// 关闭 WebView2 宿主并改回旧版 Edge 宿主（环境缺失/创建失败时回退）。
    fn fallback_to_edge_host(&mut self) {
        self.host.take();
        self.tab_bar.take();
        self.cfg.host_type = HostType::Edge;
        self.edge_exe = find_edge_exe(&self.cfg.edge_path);
        self.site_urls = self.cfg.sites.iter().map(|s| s.url.clone()).collect();
        self.site_hwnds = vec![None; self.site_urls.len()];
        self.site_snapshots = (0..self.site_urls.len()).map(|_| None).collect();
        self.current_top_y = self.mon.top - self.geom.vis_h;
        self.anim_progress = 0.0;
        self.panel_state = PanelState::Hidden;
        self.hot_since = None;
        self.away_since = None;
        self.tab_bar = TabBar::create(
            self.controller_hwnd,
            &self.cfg.sites,
            self.mon.dpi,
            self.cfg.theme,
        );
        if let Some(tb) = &mut self.tab_bar {
            TABBAR_HWND.store(tb.hwnd() as isize, Ordering::Relaxed);
            tb.set_site_zooms(&self.cfg.site_zoom);
            tb.update_data(
                &self.cfg.sites,
                self.active_site,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
        } else {
            TABBAR_HWND.store(0, Ordering::Relaxed);
        }
    }

    fn visible_tabbar_hwnd(&self) -> Option<HWND> {
        self.tab_bar
            .as_ref()
            .filter(|_| self.geom.tab_bar_h > 0)
            .map(|tb| tb.hwnd())
    }

    fn close_tab_switcher(&mut self) {
        if let Some(switcher) = &self.tab_switcher {
            switcher.hide();
        }
        TAB_SWITCHER_OPEN.store(false, Ordering::Relaxed);
        TAB_HOLD_DONE.store(true, Ordering::Relaxed);
        unsafe {
            KillTimer(self.controller_hwnd, TIMER_TAB_HOLD);
        }
    }

    fn reset_tab_hold(&mut self) {
        self.close_tab_switcher();
        TAB_IS_HELD.store(false, Ordering::Relaxed);
        TAB_HOLD_DONE.store(false, Ordering::Relaxed);
    }

    fn install_keyboard_hook(&mut self, edge_hwnd: HWND, enable_tab_cycle: bool) {
        let tab_down = unsafe { (GetAsyncKeyState(VK_TAB as i32) as u16 & 0x8000) != 0 };
        if !tab_down {
            SWALLOWED_TAB_DOWN.store(false, Ordering::Relaxed);
            TAB_IS_HELD.store(false, Ordering::Relaxed);
            TAB_HOLD_DONE.store(false, Ordering::Relaxed);
        }
        ACTIVE_EDGE_HWND.store(edge_hwnd as isize, Ordering::Relaxed);
        ENABLE_TAB_CYCLE.store(enable_tab_cycle, Ordering::Relaxed);
        if self.kb_hook.is_null() {
            unsafe {
                self.kb_hook =
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), null_mut(), 0);
            }
        }
    }

    fn uninstall_keyboard_hook(&mut self) {
        ACTIVE_EDGE_HWND.store(0, Ordering::Relaxed);
        ENABLE_TAB_CYCLE.store(false, Ordering::Relaxed);
        self.reset_tab_hold();
        SWALLOWED_ESC_DOWN.store(false, Ordering::Relaxed);
        if !self.kb_hook.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.kb_hook);
            }
            self.kb_hook = null_mut();
        }
    }

    fn sync_keyboard_hook(&mut self) {
        if matches!(self.panel_state, PanelState::Shown) && !self.modal_open {
            if let Some(panel_hwnd) = self.active_panel_hwnd() {
                self.install_keyboard_hook(panel_hwnd, self.cfg.sites.len() > 1);
                return;
            }
        }
        self.uninstall_keyboard_hook();
    }

    fn is_animating(&self) -> bool {
        matches!(
            self.panel_state,
            PanelState::Showing { .. } | PanelState::Switching { .. } | PanelState::Hiding { .. }
        ) || self.width_anim.is_some()
    }

    fn current_insets(&self) -> FrameInsets {
        self.insets
            .unwrap_or_else(|| FrameInsets::default_for_dpi(self.mon.dpi))
    }

    fn managed_hwnds(&self) -> Vec<HWND> {
        let mut list: Vec<HWND> = self.site_hwnds.iter().flatten().copied().collect();
        list.push(self.controller_hwnd);
        if let Some(tb) = &self.tab_bar {
            list.push(tb.hwnd());
        }
        if let Some(proxy) = &self.anim_proxy {
            list.push(proxy.hwnd());
        }
        if let Some(host) = &self.host {
            list.push(host.hwnd());
        }
        list
    }

    fn managed_edge_hwnds(&self) -> Vec<HWND> {
        self.site_hwnds.iter().flatten().copied().collect()
    }

    /// 重新注册全局显隐热键；返回 false 表示配置了热键但注册失败（已被其他程序占用）。
    fn register_configured_hotkey(&mut self) -> bool {
        unsafe {
            if self.hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, HOTKEY_ID);
                self.hotkey_registered = false;
            }
            if let Some(hk) = &self.cfg.toggle_hotkey {
                if RegisterHotKey(self.controller_hwnd, HOTKEY_ID, hk.modifiers, hk.vk) != 0 {
                    self.hotkey_registered = true;
                    return true;
                }
                return false;
            }
            true
        }
    }

    fn register_screenshot_hotkey(&mut self) -> bool {
        unsafe {
            if self.screenshot_hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, SCREENSHOT_HOTKEY_ID);
                self.screenshot_hotkey_registered = false;
            }
            if let Some(hk) = &self.cfg.screenshot_hotkey {
                if RegisterHotKey(
                    self.controller_hwnd,
                    SCREENSHOT_HOTKEY_ID,
                    hk.modifiers,
                    hk.vk,
                ) != 0
                {
                    self.screenshot_hotkey_registered = true;
                    return true;
                }
                return false;
            }
            true
        }
    }

    fn unregister_site_hotkeys(&mut self) {
        unsafe {
            for id in self.site_hotkey_ids.drain(..) {
                UnregisterHotKey(self.controller_hwnd, id);
            }
        }
    }

    fn register_site_hotkeys(&mut self) -> Vec<String> {
        self.unregister_site_hotkeys();
        let mut failed = Vec::new();
        for (idx, site) in self.cfg.sites.iter().enumerate() {
            let Some(hk) = &site.hotkey else {
                continue;
            };
            let id = SITE_HOTKEY_ID_BASE + idx as i32;
            let ok = unsafe {
                RegisterHotKey(self.controller_hwnd, id, hk.modifiers, hk.vk) != 0
            };
            if ok {
                self.site_hotkey_ids.push(id);
            } else {
                failed.push(format!("{} ({})", site.name, hk.display));
            }
        }
        failed
    }

    fn unregister_all_hotkeys(&mut self) {
        unsafe {
            if self.hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, HOTKEY_ID);
                self.hotkey_registered = false;
            }
            if self.screenshot_hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, SCREENSHOT_HOTKEY_ID);
                self.screenshot_hotkey_registered = false;
            }
        }
        self.unregister_site_hotkeys();
    }

    fn restore_all_hotkeys(&mut self) {
        if !self.hotkey_registered && !self.register_configured_hotkey() {
            if let Some(tray) = &self.tray {
                tray.show_balloon("TopPeek", "全局显隐热键注册失败（可能被其他程序占用）。");
            }
        }
        if !self.screenshot_hotkey_registered && !self.register_screenshot_hotkey() {
            if let Some(tray) = &self.tray {
                tray.show_balloon("TopPeek", "截图发送热键注册失败（可能被其他程序占用）。");
            }
        }
        let failed = self.register_site_hotkeys();
        if !failed.is_empty() {
            if let Some(tray) = &self.tray {
                tray.show_balloon(
                    "TopPeek",
                    &format!("站点快捷键注册失败（可能被其他程序占用）：{}", failed.join("、")),
                );
            }
        }
    }

    fn collect_taken_hotkeys(&self, exclude_site: Option<usize>) -> Vec<(String, HotkeySpec)> {
        let mut taken = Vec::new();
        if let Some(hk) = &self.cfg.toggle_hotkey {
            taken.push(("全局显隐热键".to_string(), hk.clone()));
        }
        if let Some(hk) = &self.cfg.screenshot_hotkey {
            taken.push(("截图发送热键".to_string(), hk.clone()));
        }
        for (idx, site) in self.cfg.sites.iter().enumerate() {
            if exclude_site == Some(idx) {
                continue;
            }
            if let Some(hk) = &site.hotkey {
                taken.push((site.name.clone(), hk.clone()));
            }
        }
        taken
    }

    fn cancel_width_anim(&mut self) {
        if let Some(anim) = self.width_anim.take() {
            if anim.proxy_active {
                if let Some(proxy) = &mut self.anim_proxy {
                    proxy.stop();
                }
            }
        }
    }

    fn width_overlay_bg_bgr(&self) -> u32 {
        match self.cfg.theme {
            Theme::Light => 0x00FF_FFFF,
            Theme::Dark => 0x0025_201E,
        }
    }

    fn open_settings_dialog(&mut self) {
        if self.modal_open || self.spawning {
            return;
        }
        self.cancel_width_anim();
        self.close_tab_switcher();
        self.reset_tab_hold();
        self.modal_open = true;
        self.hot_since = None;
        self.away_since = None;
        self.uninstall_keyboard_hook();

        // Release the current hotkeys so pressing them while recording cannot
        // toggle the panel, and so the probe can register candidates.
        self.unregister_all_hotkeys();

        let dpi = self.mon.dpi;
        let win_w = ((620.0 * dpi as f64) / 96.0).round() as i32;
        let win_h = ((508.0 * dpi as f64) / 96.0).round() as i32;
        let (anchor_x, anchor_y) = if matches!(self.panel_state, PanelState::Shown) {
            (
                self.geom.vis_x + self.geom.vis_w / 2 - win_w / 2,
                self.mon.top + ((56.0 * dpi as f64) / 96.0).round() as i32,
            )
        } else {
            let work_h = self.mon.work_bottom - self.mon.work_top;
            (
                (self.mon.work_left + self.mon.work_right) / 2 - win_w / 2,
                self.mon.work_top + ((work_h - win_h) / 2).max(0),
            )
        };

        let controller = self.controller_hwnd;
        let validate = move |hk: &HotkeySpec| unsafe {
            if RegisterHotKey(controller, HOTKEY_ID, hk.modifiers, hk.vk) != 0 {
                UnregisterHotKey(controller, HOTKEY_ID);
                true
            } else {
                false
            }
        };
        let old_hotkey = self.cfg.toggle_hotkey.clone();
        let old_screenshot_hotkey = self.cfg.screenshot_hotkey.clone();
        let old_theme = self.cfg.theme;
        let old_width = self.cfg.width;
        let old_height = self.cfg.height;
        let old_pos_x = self.cfg.pos_x;
        let old_tab_bar = self.cfg.tab_bar_height_dip;
        let old_max_preload = self.cfg.max_preload_sites;
        let old_host_type = self.cfg.host_type;
        let old_portable = self.cfg.portable;
        let old_user_data_dir = self.cfg.user_data_dir.clone();
        let old_download_dir = self.cfg.download_dir.clone();
        let old_autostart = config::is_autostart_enabled();

        let result = settings_dialog::show_settings_dialog(
            &self.cfg,
            old_autostart,
            &self.mon,
            &self.geom,
            &self.cfg_path,
            anchor_x,
            anchor_y,
            Box::new(validate),
        );

        match result {
            Some(settings_dialog::SettingsDialogOutcome::Imported) => {
                self.reload_config();
                if let Some(tray) = &self.tray {
                    tray.show_balloon(
                        "TopPeek",
                        "已导入配置备份并重载生效（宿主或数据目录变更需重启后生效）。",
                    );
                }
            }
            Some(settings_dialog::SettingsDialogOutcome::Saved(res)) => {
            // ---- 写回 config.ini（节名/键名与 config.rs 解析保持一致） ----
            update_ini_key(
                &self.cfg_path,
                "Appearance",
                "Theme",
                format_theme_pref(res.theme_pref),
            );
            update_ini_key(
                &self.cfg_path,
                "Panel",
                "Width",
                &format_dimension(res.width),
            );
            update_ini_key(
                &self.cfg_path,
                "Panel",
                "Height",
                &format!("{}%", res.height_pct),
            );
            update_ini_key(
                &self.cfg_path,
                "Panel",
                "PosX",
                &format_horizontal_pos(res.pos_x),
            );
            update_ini_key(
                &self.cfg_path,
                "Panel",
                "TabBarHeightDip",
                &res.tab_bar_height_dip.to_string(),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "HotZoneStartPct",
                &format_pct_value(res.hot_zone_start_pct),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "HotZoneEndPct",
                &format_pct_value(res.hot_zone_end_pct),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "HotZonePx",
                &res.hot_zone_px.to_string(),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "ShowDelayMs",
                &res.show_delay_ms.to_string(),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "HideDelayMs",
                &res.hide_delay_ms.to_string(),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "AnimStyle",
                match res.anim_style {
                    AnimStyle::Pop => "Pop",
                    AnimStyle::Slide => "Slide",
                    AnimStyle::Reveal => "Reveal",
                },
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "AnimDurationMs",
                &res.anim_duration_ms.to_string(),
            );
            let raw_hotkey = res
                .toggle_hotkey
                .as_ref()
                .map(|hk| hk.display.clone())
                .unwrap_or_default();
            update_ini_key(&self.cfg_path, "Behavior", "ToggleHotkey", &raw_hotkey);
            let raw_shot_hotkey = res
                .screenshot_hotkey
                .as_ref()
                .map(|hk| hk.display.clone())
                .unwrap_or_default();
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "ScreenshotHotkey",
                &raw_shot_hotkey,
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "ScreenshotTargetSite",
                res.screenshot_target_site.trim(),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "PromptAutoSend",
                bool_ini(res.prompt_auto_send),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "PromptNewChat",
                bool_ini(res.prompt_new_chat),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "PauseOnFullscreen",
                bool_ini(res.pause_on_fullscreen),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "KeepOpenWhenFocused",
                bool_ini(res.keep_open_when_focused),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "AutoFocusOnShow",
                bool_ini(res.auto_focus_on_show),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "PreloadDefaultSite",
                bool_ini(res.preload_default_site),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "MaxPreloadSites",
                &res.max_preload_sites.to_string(),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "HostType",
                match res.host_type {
                    HostType::WebView2 => "webview2",
                    HostType::Edge => "edge",
                },
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "Portable",
                bool_ini(res.portable),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "UserDataDir",
                res.user_data_dir.trim(),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "DownloadDir",
                res.download_dir.trim(),
            );
            update_ini_key(
                &self.cfg_path,
                "Behavior",
                "ExternalLinkMode",
                format_external_link_mode(res.external_link_mode),
            );

            // ---- 更新运行态配置 ----
            self.cfg.theme_pref = res.theme_pref;
            self.cfg.theme = res.theme;
            self.cfg.width = res.width;
            self.cfg.height = Dimension::Percent(res.height_pct as f32);
            self.cfg.pos_x = res.pos_x;
            self.cfg.tab_bar_height_dip = res.tab_bar_height_dip;
            self.cfg.hot_zone_start_pct = res.hot_zone_start_pct;
            self.cfg.hot_zone_end_pct = res.hot_zone_end_pct;
            self.cfg.hot_zone_px = res.hot_zone_px;
            self.cfg.show_delay_ms = res.show_delay_ms;
            self.cfg.hide_delay_ms = res.hide_delay_ms;
            self.cfg.anim_style = res.anim_style;
            self.cfg.anim_duration_ms = res.anim_duration_ms;
            self.cfg.prompt_auto_send = res.prompt_auto_send;
            self.cfg.prompt_new_chat = res.prompt_new_chat;
            self.cfg.pause_on_fullscreen = res.pause_on_fullscreen;
            self.cfg.keep_open_when_focused = res.keep_open_when_focused;
            self.cfg.auto_focus_on_show = res.auto_focus_on_show;
            self.cfg.preload_default_site = res.preload_default_site;
            self.cfg.max_preload_sites = res.max_preload_sites;
            self.cfg.portable = res.portable;
            self.cfg.user_data_dir = res.user_data_dir.trim().to_string();
            self.cfg.download_dir = res.download_dir;
            self.cfg.external_link_mode = res.external_link_mode;
            if let Some(host) = &self.host {
                host.set_external_link_mode(res.external_link_mode);
            }
            // host_type 仅在重启后生效：运行态不中途切换引擎，避免面板状态错乱。

            // ---- 热键：重新注册，失败回退旧热键并提示 ----
            if res.toggle_hotkey != old_hotkey {
                self.cfg.toggle_hotkey = res.toggle_hotkey.clone();
            }
            if !self.register_configured_hotkey() {
                self.cfg.toggle_hotkey = old_hotkey.clone();
                let raw_old = old_hotkey
                    .as_ref()
                    .map(|hk| hk.display.clone())
                    .unwrap_or_default();
                update_ini_key(&self.cfg_path, "Behavior", "ToggleHotkey", &raw_old);
                let _ = self.register_configured_hotkey();
                if let Some(tray) = &self.tray {
                    tray.show_balloon(
                        "TopPeek",
                        "全局热键注册失败（可能被其他程序占用），已恢复原热键。",
                    );
                }
            }
            self.cfg.screenshot_hotkey = res.screenshot_hotkey.clone();
            self.cfg.screenshot_target_site = res.screenshot_target_site.trim().to_string();
            self.cfg.screenshot_prompts = res.screenshot_prompts.clone();
            let _ = save_ini_screenshot_prompts(&self.cfg_path, &self.cfg.screenshot_prompts);
            if !self.register_screenshot_hotkey() {
                self.cfg.screenshot_hotkey = old_screenshot_hotkey.clone();
                let raw_old_shot = old_screenshot_hotkey
                    .as_ref()
                    .map(|hk| hk.display.clone())
                    .unwrap_or_default();
                update_ini_key(
                    &self.cfg_path,
                    "Behavior",
                    "ScreenshotHotkey",
                    &raw_old_shot,
                );
                let _ = self.register_screenshot_hotkey();
                if let Some(tray) = &self.tray {
                    tray.show_balloon(
                        "TopPeek",
                        "截图发送热键注册失败（可能被其他程序占用），已恢复原热键。",
                    );
                }
            }

            if !res.sites.is_empty() && res.sites != self.cfg.sites {
                let old_active_url = self.cfg.sites.get(self.active_site).map(|s| s.url.clone());
                let old_urls = self.site_urls.clone();
                let old_hwnds = std::mem::take(&mut self.site_hwnds);
                let mut old_snaps = std::mem::take(&mut self.site_snapshots);
                let new_len = res.sites.len();

                self.cfg.sites = res.sites;
                save_ini_sites(&self.cfg_path, &self.cfg.sites);

                self.active_site = old_active_url
                    .as_deref()
                    .and_then(|u| self.cfg.sites.iter().position(|s| s.url == u))
                    .unwrap_or_else(|| self.active_site.min(new_len - 1));
                self.site_urls = self.cfg.sites.iter().map(|s| s.url.clone()).collect();

                if self.webview_mode() {
                    self.site_hwnds = vec![None; new_len];
                    self.site_snapshots = (0..new_len).map(|_| None).collect();
                    self.sync_web_sites();
                    if let Some(host) = &mut self.host {
                        host.set_active(self.active_site);
                    }
                    self.sync_muted_badges();
                } else {
                    let mut pool: Vec<(String, Option<HWND>, Option<SiteSnapshot>)> = old_hwnds
                        .into_iter()
                        .enumerate()
                        .map(|(i, h)| {
                            let u = old_urls.get(i).cloned().unwrap_or_default();
                            let s = old_snaps.get_mut(i).and_then(Option::take);
                            (u, h, s)
                        })
                        .collect();
                    let mut new_hwnds = Vec::with_capacity(new_len);
                    let mut new_snaps = Vec::with_capacity(new_len);
                    for site in &self.cfg.sites {
                        if let Some(pos) = pool.iter().position(|(u, _, _)| u == &site.url) {
                            let (_, h, s) = pool.remove(pos);
                            new_hwnds.push(h);
                            new_snaps.push(s);
                        } else {
                            new_hwnds.push(None);
                            new_snaps.push(None);
                        }
                    }
                    for (_, leftover_hwnd, _) in pool {
                        if let Some(hwnd) = leftover_hwnd {
                            close_edge_window(hwnd);
                        }
                    }
                    self.site_hwnds = new_hwnds;
                    self.site_snapshots = new_snaps;
                }

                if let Some(tb) = &mut self.tab_bar {
                    tb.update_data(
                        &self.cfg.sites,
                        self.active_site,
                        self.pinned,
                        self.mon.dpi,
                        self.cfg.theme,
                    );
                }
            }

            // ---- 主题 ----
            if res.theme != old_theme {
                self.apply_theme_runtime();
            }

            // ---- 布局：宽/高/位置/顶栏高度 ----
            if res.width != old_width
                || self.cfg.height != old_height
                || res.pos_x != old_pos_x
                || res.tab_bar_height_dip != old_tab_bar
            {
                self.apply_layout_live();
            }

            // ---- 预加载上限：WebView2 下按新上限重新规划 ----
            if res.max_preload_sites != old_max_preload && self.webview_mode() {
                self.sync_web_sites();
            }

            if self.cfg.download_dir != old_download_dir && self.webview_mode() {
                if let Some(host) = &self.host {
                    host.set_download_dir(&self.cfg.download_dir);
                }
            }

            if res.autostart != old_autostart {
                if let Err(e) = config::set_autostart(res.autostart) {
                    if let Some(tray) = &self.tray {
                        tray.show_balloon("TopPeek", &format!("设置开机自启动失败：{e}"));
                    }
                }
            }

            // ---- 宿主 / 数据目录：重启后生效，这里只提示 ----
            let restart_needed = res.host_type != old_host_type
                || res.portable != old_portable
                || self.cfg.user_data_dir != old_user_data_dir;
                if restart_needed {
                    if let Some(tray) = &self.tray {
                        tray.show_balloon("TopPeek", "宿主/数据目录修改将在重启 TopPeek 后生效。");
                    }
                }
            }
            None => {}
        }

        // 取消或保存后统一恢复/补回所有全局热键注册（总热键 + 截图热键 + 站点热键）。
        self.restore_all_hotkeys();
        self.modal_open = false;
        self.hot_since = None;
        self.away_since = None;
        if matches!(self.panel_state, PanelState::Shown) {
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
        }
        self.sync_keyboard_hook();
        // 对话框关闭后（无论保存或取消）把前台焦点交回面板。
        if self.webview_mode() && matches!(self.panel_state, PanelState::Shown) {
            self.activate_web_panel(false);
        }
    }

    fn ensure_site_window(&mut self, index: usize) -> Option<HWND> {
        if index >= self.site_hwnds.len() {
            return None;
        }
        if let Some(hwnd) = self.site_hwnds[index] {
            if is_valid_window(hwnd) {
                return Some(hwnd);
            }
            self.site_hwnds[index] = None;
        }

        if self.spawning {
            return None;
        }
        let exe = self.edge_exe.as_ref()?.clone();
        let url = self.cfg.sites.get(index)?.url.clone();
        let profile = self.cfg.edge_profile.clone();
        let already = self.managed_edge_hwnds();

        self.spawning = true;
        let insets = self.current_insets();
        let init_w = self.geom.vis_w + insets.left + insets.right;
        let init_h = self.geom.web_h + insets.top + self.geom.titlebar_crop_px + insets.bottom;
        let captured = spawn_and_capture_app_window(
            &exe,
            &url,
            &profile,
            init_w,
            init_h,
            &already,
            self.cfg.theme,
        );
        self.spawning = false;

        if let Some(hwnd) = captured {
            // Pre-size while hidden so Chromium lays out at the exact panel dimensions.
            position_edge_window(
                hwnd,
                &self.geom,
                self.mon.top - self.geom.vis_h,
                insets,
                false,
                false,
                None,
            );
            self.site_hwnds[index] = Some(hwnd);
        }
        captured
    }

    fn refresh_monitor_geometry(&mut self) {
        self.mon = primary_monitor();
        self.geom = compute_geometry(&self.mon, &self.cfg);
    }

    fn capture_active_snapshot(&mut self) {
        if !matches!(self.panel_state, PanelState::Shown)
            || self.active_site >= self.site_snapshots.len()
        {
            return;
        }
        if let Some(snap) = capture_screen_rect(
            self.geom.vis_x,
            self.mon.top,
            self.geom.vis_w,
            self.geom.vis_h,
        ) {
            self.site_snapshots[self.active_site] = Some(snap);
        }
    }

    fn wake_real_panel_behind_proxy(&mut self, hwnd: HWND, activate: bool) {
        let proxy_hwnd = self.anim_proxy.as_ref().map(|p| p.hwnd());
        if let Some(proxy_h) = proxy_hwnd {
            if let Some(tb) = &mut self.tab_bar {
                tb.update_data(
                    &self.cfg.sites,
                    self.active_site,
                    self.pinned,
                    self.mon.dpi,
                    self.cfg.theme,
                );
                tb.position_behind(proxy_h, &self.geom, self.mon.top);
            }
        }
        let insert_after = self.visible_tabbar_hwnd().or(proxy_hwnd);
        let mut insets = self.current_insets();
        if activate {
            show_edge_notopmost(hwnd, &self.geom, self.mon.top, insets, true);
            if self.insets.is_none() {
                if let Some(measured) = measure_frame_insets(hwnd) {
                    self.insets = Some(measured);
                    insets = measured;
                    show_edge_notopmost(hwnd, &self.geom, self.mon.top, insets, false);
                }
            }
            self.focus_shown_edge(hwnd);
        } else {
            position_edge_window(
                hwnd,
                &self.geom,
                self.mon.top,
                insets,
                false,
                true,
                insert_after,
            );
            if self.insets.is_none() {
                if let Some(measured) = measure_frame_insets(hwnd) {
                    self.insets = Some(measured);
                    insets = measured;
                    position_edge_window(
                        hwnd,
                        &self.geom,
                        self.mon.top,
                        insets,
                        false,
                        false,
                        insert_after,
                    );
                }
            }
        }
    }

    fn should_auto_focus_site(&self, idx: usize) -> bool {
        self.cfg.auto_focus_on_show && self.cfg.sites.get(idx).is_none_or(|s| s.auto_focus)
    }

    fn should_auto_focus_active_site(&self) -> bool {
        self.should_auto_focus_site(self.active_site)
    }

    fn activate_web_panel(&mut self, activate: bool) {
        let Some(hwnd) = self.host.as_ref().map(|h| h.hwnd()) else {
            return;
        };
        if activate {
            if !focus::force_foreground_window(hwnd) {
                set_edge_topmost(hwnd, true);
            }
            if self.should_auto_focus_active_site() {
                if let Some(host) = &mut self.host {
                    host.focus_active_input();
                }
            } else if let Some(host) = &mut self.host {
                host.blur_active_input();
            }
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
        } else {
            set_edge_topmost(hwnd, true);
        }
    }

    fn start_slide_in_webview(&mut self, activate_on_finish: bool, explicit_open: bool) {
        self.hold_until_cursor_enter = explicit_open;
        if let Some(proxy) = &mut self.anim_proxy {
            if proxy.is_active() {
                proxy.stop();
            }
        }
        if matches!(self.panel_state, PanelState::Hidden) {
            self.focus_acquired_since_show = false;
            self.edge_focused_since = None;
        }
        self.hot_rearm_required = false;
        self.focus_lost_since = None;
        let reversing = matches!(self.panel_state, PanelState::Hiding { .. });
        if !reversing {
            self.refresh_monitor_geometry();
        }
        let idx = self.active_site.min(self.cfg.sites.len() - 1);
        self.active_site = idx;
        self.hot_since = None;
        self.away_since = None;

        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                idx,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
            tb.position(&self.geom, self.mon.top, true);
        }
        self.sync_web_sites();

        // 反向弹出（Hiding 中途打断）继承当前进度，不要从 0 重来；首次弹出从 0 开始。
        let from_progress = if reversing { self.anim_progress } else { 0.0 };
        let style = self.cfg.anim_style;
        let geom = self.geom;
        let mon_top = self.mon.top;
        let duration_ms = self.cfg.anim_duration_ms;
        let Some(host) = &mut self.host else {
            return;
        };

        if duration_ms == 0 {
            let frame = animation_frame(style, &geom, mon_top, 1.0);
            host.set_anim_frame(&geom, frame);
            host.set_visible(true);
            self.current_top_y = frame.y;
            self.anim_progress = 1.0;
            self.mark_shown_cursor_state();
            self.panel_state = PanelState::Shown;
            self.activate_web_panel(activate_on_finish);
            self.sync_keyboard_hook();
            return;
        }

        // 先把窗口摆到起始帧（首次弹出 alpha = 0），再显示窗口：消除第一帧不透明闪现。
        let start_frame = animation_frame(style, &geom, mon_top, from_progress);
        host.set_anim_frame(&geom, start_frame);
        host.set_visible(true);

        self.current_top_y = start_frame.y;
        self.anim_progress = from_progress;
        self.panel_state = PanelState::Showing {
            start: Instant::now(),
            from_progress,
            from_y: start_frame.y,
            activate_on_finish,
            use_proxy: false,
            edge_woken: true,
        };
    }

    fn start_slide_out_webview(&mut self) {
        self.hold_until_cursor_enter = false;
        self.cancel_width_anim();
        if let Some(proxy) = &mut self.anim_proxy {
            if proxy.is_active() {
                proxy.stop();
            }
        }
        self.reset_tab_hold();
        if matches!(
            self.panel_state,
            PanelState::Hidden | PanelState::Hiding { .. }
        ) {
            return;
        }
        self.hot_since = None;
        self.away_since = None;
        self.edge_focused_since = None;
        self.focus_lost_since = None;
        self.uninstall_keyboard_hook();
        if self.cfg.anim_duration_ms == 0
            || !matches!(
                self.panel_state,
                PanelState::Shown | PanelState::Showing { .. }
            )
        {
            if let Some(host) = &mut self.host {
                host.set_visible(false);
            }
            self.finish_hide_cleanup();
            return;
        }
        self.panel_state = PanelState::Hiding {
            start: Instant::now(),
            from_progress: self.anim_progress,
            from_y: self.current_top_y,
            use_proxy: false,
        };
    }

    fn step_webview_animation(&mut self) {
        match self.panel_state {
            PanelState::Showing {
                start,
                from_progress,
                activate_on_finish,
                ..
            } => {
                let dur = (self.cfg.anim_duration_ms as f32).max(1.0);
                let raw_t = (start.elapsed().as_secs_f32() * 1000.0 / dur).clamp(0.0, 1.0);
                let done = raw_t >= 1.0;
                let progress = if done {
                    1.0
                } else {
                    animation_progress(from_progress, 1.0, raw_t)
                };
                let frame =
                    animation_frame(self.cfg.anim_style, &self.geom, self.mon.top, progress);
                if let Some(host) = &mut self.host {
                    host.set_anim_frame(&self.geom, frame);
                }
                self.current_top_y = frame.y;
                self.anim_progress = progress;
                if done {
                    self.mark_shown_cursor_state();
                    self.panel_state = PanelState::Shown;
                    self.away_since = None;
                    self.activate_web_panel(activate_on_finish);
                    self.sync_keyboard_hook();
                }
            }
            PanelState::Hiding {
                start,
                from_progress,
                ..
            } => {
                let dur = (self.cfg.anim_duration_ms as f32).max(1.0);
                let raw_t = (start.elapsed().as_secs_f32() * 1000.0 / dur).clamp(0.0, 1.0);
                let done = raw_t >= 1.0;
                // 与弹出对称：从当前进度平滑回到 0（淡出 + 轻微上移；Reveal 则卷帘收起）。
                let progress = if done {
                    0.0
                } else {
                    animation_progress(from_progress, 0.0, raw_t)
                };
                let frame =
                    animation_frame(self.cfg.anim_style, &self.geom, self.mon.top, progress);
                if let Some(host) = &mut self.host {
                    host.set_anim_frame(&self.geom, frame);
                }
                self.current_top_y = frame.y;
                self.anim_progress = progress;
                if done {
                    if let Some(host) = &mut self.host {
                        host.set_visible(false);
                    }
                    self.finish_hide_cleanup();
                }
            }
            PanelState::Switching { start, duration_ms } => {
                let elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
                if elapsed_ms >= duration_ms as f32 {
                    if let Some(proxy) = &mut self.anim_proxy {
                        proxy.stop();
                    }
                    self.mark_shown_cursor_state();
                    self.panel_state = PanelState::Shown;
                    self.away_since = None;
                    self.activate_web_panel(true);
                    self.sync_keyboard_hook();
                } else if self.cfg.anim_duration_ms > 0
                    && elapsed_ms > WEBVIEW_SWITCH_HOLD_MS as f32
                {
                    let t = ((elapsed_ms - WEBVIEW_SWITCH_HOLD_MS as f32)
                        / WEBVIEW_SWITCH_FADE_MS as f32)
                        .clamp(0.0, 1.0);
                    let alpha = (255.0 * (1.0 - ease_out_cubic(t)))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    if let Some(proxy) = &mut self.anim_proxy {
                        proxy.set_overlay_alpha(alpha);
                    }
                }
            }
            PanelState::Hidden | PanelState::Shown => {}
        }
    }

    fn start_slide_in(&mut self, activate_on_finish: bool, explicit_open: bool) {
        self.hold_until_cursor_enter = explicit_open;
        if self.cfg.sites.is_empty() {
            return;
        }
        if self.cfg.host_type == HostType::WebView2 && self.ensure_web_host() {
            self.start_slide_in_webview(activate_on_finish, explicit_open);
            return;
        }
        if matches!(self.panel_state, PanelState::Hidden) {
            self.focus_acquired_since_show = false;
            self.edge_focused_since = None;
        }
        self.hot_rearm_required = false;
        self.focus_lost_since = None;
        let reversing_proxy = matches!(
            self.panel_state,
            PanelState::Hiding {
                use_proxy: true,
                ..
            }
        );
        if reversing_proxy && self.anim_proxy.as_ref().is_some_and(|p| p.is_active()) {
            self.hot_since = None;
            self.away_since = None;
            self.panel_state = PanelState::Showing {
                start: Instant::now(),
                from_progress: self.anim_progress,
                from_y: self.current_top_y,
                activate_on_finish,
                use_proxy: true,
                edge_woken: false,
            };
            return;
        }

        let reversing = matches!(self.panel_state, PanelState::Hiding { .. });
        if !reversing {
            self.refresh_monitor_geometry();
        }
        let idx = self.active_site.min(self.cfg.sites.len() - 1);
        self.active_site = idx;

        let Some(hwnd) = self.ensure_site_window(idx) else {
            return;
        };

        self.hot_since = None;
        self.away_since = None;

        if self.cfg.anim_duration_ms == 0 {
            if let Some(tb) = &mut self.tab_bar {
                tb.update_data(
                    &self.cfg.sites,
                    idx,
                    self.pinned,
                    self.mon.dpi,
                    self.cfg.theme,
                );
                tb.position(&self.geom, self.mon.top, true);
            }
            let tb_hwnd = self.visible_tabbar_hwnd();
            let mut insets = self.current_insets();
            position_edge_window(hwnd, &self.geom, self.mon.top, insets, false, true, tb_hwnd);
            if self.insets.is_none() {
                if let Some(measured) = measure_frame_insets(hwnd) {
                    self.insets = Some(measured);
                    insets = measured;
                    position_edge_window(
                        hwnd,
                        &self.geom,
                        self.mon.top,
                        insets,
                        false,
                        false,
                        tb_hwnd,
                    );
                }
            }
            if activate_on_finish {
                self.activate_and_focus(hwnd);
            }
            self.current_top_y = self.mon.top;
            self.anim_progress = 1.0;
            self.mark_shown_cursor_state();
            self.panel_state = PanelState::Shown;
            self.sync_keyboard_hook();
            return;
        }

        let has_valid_snap = !reversing
            && self
                .site_snapshots
                .get(idx)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| {
                    (s.w - self.geom.vis_w).abs() <= 8 && (s.h - self.geom.vis_h).abs() <= 8
                });

        if has_valid_snap {
            if let (Some(snap), Some(proxy)) = (
                self.site_snapshots.get(idx).and_then(|s| s.as_ref()),
                &mut self.anim_proxy,
            ) {
                if proxy.begin(snap, &self.geom) {
                    proxy.render_frame(self.cfg.anim_style, &self.geom, self.mon.top, 0.0);
                    self.anim_progress = 0.0;
                    self.current_top_y = self.mon.top;
                    self.panel_state = PanelState::Showing {
                        start: Instant::now(),
                        from_progress: 0.0,
                        from_y: self.mon.top,
                        activate_on_finish,
                        use_proxy: true,
                        edge_woken: false,
                    };
                    return;
                }
            }
        }

        // First reveal (no cached snapshot yet) or window resized while hidden:
        // start partially on-screen so Chromium stays unoccluded and paints immediately.
        let drop_px = slide_distance(self.cfg.anim_style, self.mon.dpi);
        let start_y = if reversing {
            self.current_top_y
        } else {
            self.mon.top - drop_px
        };

        if !reversing {
            if let Some(tb) = &mut self.tab_bar {
                tb.update_data(
                    &self.cfg.sites,
                    idx,
                    self.pinned,
                    self.mon.dpi,
                    self.cfg.theme,
                );
                tb.position(&self.geom, start_y, true);
            }
            let tb_hwnd = self.visible_tabbar_hwnd();
            let mut insets = self.current_insets();
            if activate_on_finish {
                show_edge_notopmost(hwnd, &self.geom, start_y, insets, true);
                if self.insets.is_none() {
                    if let Some(measured) = measure_frame_insets(hwnd) {
                        self.insets = Some(measured);
                        insets = measured;
                        show_edge_notopmost(hwnd, &self.geom, start_y, insets, false);
                    }
                }
                self.focus_shown_edge(hwnd);
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
            } else {
                position_edge_window(hwnd, &self.geom, start_y, insets, false, true, tb_hwnd);
                if self.insets.is_none() {
                    if let Some(measured) = measure_frame_insets(hwnd) {
                        self.insets = Some(measured);
                        insets = measured;
                        position_edge_window(
                            hwnd, &self.geom, start_y, insets, false, false, tb_hwnd,
                        );
                    }
                }
            }
            self.current_top_y = start_y;
            wait_vsync();
        }

        self.panel_state = PanelState::Showing {
            start: Instant::now(),
            from_progress: 0.0,
            from_y: start_y,
            activate_on_finish,
            use_proxy: false,
            edge_woken: true,
        };
    }

    fn start_slide_out(&mut self) {
        self.hold_until_cursor_enter = false;
        self.cancel_width_anim();
        if self.webview_mode() {
            self.start_slide_out_webview();
            return;
        }
        self.reset_tab_hold();
        if matches!(
            self.panel_state,
            PanelState::Hidden | PanelState::Hiding { .. }
        ) {
            return;
        }
        self.hot_since = None;
        self.away_since = None;
        self.edge_focused_since = None;
        self.focus_lost_since = None;
        self.uninstall_keyboard_hook();

        if self.cfg.anim_duration_ms == 0 {
            if let Some(proxy) = &mut self.anim_proxy {
                proxy.stop();
            }
            if let Some(hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                hide_edge_window(hwnd);
            }
            self.finish_hide_cleanup();
            return;
        }

        if matches!(self.panel_state, PanelState::Switching { .. })
            && self.anim_proxy.as_ref().is_some_and(|p| p.is_active())
        {
            if let Some(tb) = &self.tab_bar {
                tb.hide();
            }
            if let Some(hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                hide_edge_window(hwnd);
            }
            self.anim_progress = 1.0;
            self.panel_state = PanelState::Hiding {
                start: Instant::now(),
                from_progress: 1.0,
                from_y: self.mon.top,
                use_proxy: true,
            };
            return;
        }

        if let PanelState::Showing {
            use_proxy: true,
            edge_woken,
            ..
        } = self.panel_state
        {
            if self.anim_proxy.as_ref().is_some_and(|p| p.is_active()) {
                if edge_woken {
                    if let Some(tb) = &self.tab_bar {
                        tb.hide();
                    }
                    if let Some(hwnd) = self
                        .site_hwnds
                        .get(self.active_site)
                        .and_then(|&h| h)
                        .filter(|&h| is_valid_window(h))
                    {
                        hide_edge_window(hwnd);
                    }
                }
                self.panel_state = PanelState::Hiding {
                    start: Instant::now(),
                    from_progress: self.anim_progress,
                    from_y: self.current_top_y,
                    use_proxy: true,
                };
                return;
            }
        }

        let use_proxy = if matches!(self.panel_state, PanelState::Shown) {
            self.capture_active_snapshot();
            let active_hwnd = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h));
            let snap_opt = self
                .site_snapshots
                .get(self.active_site)
                .and_then(|s| s.as_ref());
            if let (Some(hwnd), Some(snap), Some(proxy)) =
                (active_hwnd, snap_opt, &mut self.anim_proxy)
            {
                if proxy.begin(snap, &self.geom) {
                    proxy.render_frame(self.cfg.anim_style, &self.geom, self.mon.top, 1.0);
                    wait_vsync();
                    if let Some(tb) = &self.tab_bar {
                        tb.hide();
                    }
                    hide_edge_window(hwnd);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        if use_proxy {
            self.anim_progress = 1.0;
        }
        self.panel_state = PanelState::Hiding {
            start: Instant::now(),
            from_progress: if use_proxy { 1.0 } else { self.anim_progress },
            from_y: self.current_top_y,
            use_proxy,
        };
    }

    fn start_slide_out_from_focus_loss(&mut self) {
        self.hot_rearm_required = true;
        self.start_slide_out();
    }

    fn toggle_panel(&mut self) {
        match self.panel_state {
            PanelState::Hidden | PanelState::Hiding { .. } => self.start_slide_in(true, true),
            PanelState::Shown | PanelState::Showing { .. } | PanelState::Switching { .. } => {
                self.start_slide_out()
            }
        }
    }

    fn toggle_or_switch_site_by_hotkey(&mut self, idx: usize) {
        if idx >= self.cfg.sites.len() || self.modal_open || self.spawning {
            return;
        }
        match self.panel_state {
            PanelState::Shown | PanelState::Showing { .. } | PanelState::Switching { .. } => {
                if self.active_site == idx {
                    self.start_slide_out();
                } else {
                    self.switch_site(idx, false);
                }
            }
            PanelState::Hidden | PanelState::Hiding { .. } => {
                self.switch_site(idx, true);
            }
        }
    }

    fn step_animation(&mut self) {
        if self.webview_mode() {
            self.step_webview_animation();
            return;
        }
        let insets = self.current_insets();
        let active_hwnd = self.site_hwnds.get(self.active_site).and_then(|&h| h);
        let tb_hwnd = self.visible_tabbar_hwnd();

        match self.panel_state {
            PanelState::Showing {
                start,
                from_progress,
                from_y,
                activate_on_finish,
                use_proxy,
                edge_woken,
            } => {
                let Some(hwnd) = active_hwnd.filter(|&h| is_valid_window(h)) else {
                    self.finish_hide_cleanup();
                    return;
                };
                if use_proxy {
                    let dur = ((self.cfg.anim_duration_ms as f32)
                        * (1.0 - from_progress).max(0.25))
                    .max(60.0);
                    let raw_t = (start.elapsed().as_secs_f32() * 1000.0 / dur).clamp(0.0, 1.0);
                    let p = animation_progress(from_progress, 1.0, raw_t);
                    self.anim_progress = p;
                    let style = self.cfg.anim_style;
                    if let Some(proxy) = &mut self.anim_proxy {
                        proxy.render_frame(style, &self.geom, self.mon.top, p);
                    }
                    if !edge_woken && (p >= wake_threshold(style) || raw_t >= 1.0) {
                        self.wake_real_panel_behind_proxy(hwnd, activate_on_finish);
                        if let PanelState::Showing {
                            edge_woken: ref mut ew,
                            ..
                        } = self.panel_state
                        {
                            *ew = true;
                        }
                    }
                    if raw_t >= 1.0 {
                        let proxy_hwnd = self.anim_proxy.as_ref().map(|p| p.hwnd());
                        if let Some(proxy_h) = proxy_hwnd {
                            if let Some(tb) = &mut self.tab_bar {
                                tb.position_behind(proxy_h, &self.geom, self.mon.top);
                            }
                        }
                        if !activate_on_finish {
                            position_edge_window(
                                hwnd,
                                &self.geom,
                                self.mon.top,
                                self.current_insets(),
                                false,
                                false,
                                tb_hwnd.or(proxy_hwnd),
                            );
                        }
                        wait_vsync();
                        if let Some(proxy) = &mut self.anim_proxy {
                            proxy.stop();
                        }
                        if activate_on_finish {
                            if unsafe { GetForegroundWindow() } != hwnd {
                                self.activate_and_focus(hwnd);
                            } else {
                                if self.should_auto_focus_active_site() {
                                    focus::focus_webpage_input_async(
                                        hwnd,
                                        self.mon.top + self.geom.tab_bar_h,
                                    );
                                }
                                if let Some(tb) = &self.tab_bar {
                                    tb.bring_to_top();
                                }
                            }
                        } else if let Some(tb) = &self.tab_bar {
                            tb.bring_to_top();
                        }
                        self.current_top_y = self.mon.top;
                        self.anim_progress = 1.0;
                        self.mark_shown_cursor_state();
                        self.panel_state = PanelState::Shown;
                        self.away_since = None;
                        self.sync_keyboard_hook();
                    }
                } else {
                    let duration = (self.cfg.anim_duration_ms as f32).max(1.0);
                    let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                    let t = (elapsed / duration).clamp(0.0, 1.0);
                    let eased = ease_out_cubic(t);
                    let top_y = from_y + (((self.mon.top - from_y) as f32) * eased).round() as i32;

                    let is_done = t >= 1.0;
                    let target_y = if is_done { self.mon.top } else { top_y };
                    move_panel_pair_fast(hwnd, tb_hwnd, &self.geom, target_y, insets);
                    self.current_top_y = target_y;
                    self.anim_progress = t;

                    if is_done {
                        if activate_on_finish {
                            if unsafe { GetForegroundWindow() } != hwnd {
                                self.activate_and_focus(hwnd);
                            } else {
                                if self.should_auto_focus_active_site() {
                                    focus::focus_webpage_input_async(
                                        hwnd,
                                        self.mon.top + self.geom.tab_bar_h,
                                    );
                                }
                                if let Some(tb) = &self.tab_bar {
                                    tb.bring_to_top();
                                }
                            }
                        }
                        self.mark_shown_cursor_state();
                        self.panel_state = PanelState::Shown;
                        self.away_since = None;
                        self.sync_keyboard_hook();
                    }
                }
            }
            PanelState::Hiding {
                start,
                from_progress,
                from_y,
                use_proxy,
            } => {
                if use_proxy {
                    let dur = ((self.cfg.anim_duration_ms as f32) * 0.85 * from_progress.max(0.25))
                        .max(60.0);
                    let raw_t = (start.elapsed().as_secs_f32() * 1000.0 / dur).clamp(0.0, 1.0);
                    let p = animation_progress(from_progress, 0.0, raw_t);
                    self.anim_progress = p;
                    let style = self.cfg.anim_style;
                    if let Some(proxy) = &mut self.anim_proxy {
                        proxy.render_frame(style, &self.geom, self.mon.top, p);
                    }
                    if raw_t >= 1.0 {
                        if let Some(proxy) = &mut self.anim_proxy {
                            proxy.stop();
                        }
                        if let Some(hwnd) = active_hwnd.filter(|&h| is_valid_window(h)) {
                            hide_edge_window(hwnd);
                        }
                        self.finish_hide_cleanup();
                    }
                } else {
                    let duration = ((self.cfg.anim_duration_ms as f32) * 0.85).max(80.0);
                    let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                    let t = (elapsed / duration).clamp(0.0, 1.0);
                    let eased = ease_out_cubic(t);
                    let offscreen_y = self.mon.top - self.geom.vis_h - 80;
                    let top_y = from_y + (((offscreen_y - from_y) as f32) * eased).round() as i32;

                    let is_done = t >= 1.0;
                    let target_y = if is_done { offscreen_y } else { top_y };
                    if let Some(hwnd) = active_hwnd.filter(|&h| is_valid_window(h)) {
                        move_panel_pair_fast(hwnd, tb_hwnd, &self.geom, target_y, insets);
                        if is_done {
                            hide_edge_window(hwnd);
                        }
                    }
                    self.current_top_y = target_y;
                    self.anim_progress = 1.0 - t;

                    if is_done {
                        self.finish_hide_cleanup();
                    }
                }
            }
            PanelState::Switching { start, duration_ms } => {
                let Some(hwnd) = active_hwnd.filter(|&h| is_valid_window(h)) else {
                    self.finish_hide_cleanup();
                    return;
                };
                if start.elapsed().as_millis() < duration_ms as u128 {
                    if let Some(proxy) = &self.anim_proxy {
                        proxy.bring_to_top();
                    }
                } else {
                    let proxy_hwnd = self.anim_proxy.as_ref().map(|p| p.hwnd());
                    if let Some(proxy_h) = proxy_hwnd {
                        if let Some(tb) = &mut self.tab_bar {
                            tb.position_behind(proxy_h, &self.geom, self.mon.top);
                        }
                    }
                    wait_vsync();
                    if let Some(proxy) = &mut self.anim_proxy {
                        proxy.stop();
                    }
                    if unsafe { GetForegroundWindow() } != hwnd {
                        self.activate_and_focus(hwnd);
                    } else {
                        if self.should_auto_focus_active_site() {
                            focus::focus_webpage_input_async(
                                hwnd,
                                self.mon.top + self.geom.tab_bar_h,
                            );
                        }
                        if let Some(tb) = &self.tab_bar {
                            tb.bring_to_top();
                        }
                    }
                    self.current_top_y = self.mon.top;
                    self.anim_progress = 1.0;
                    self.mark_shown_cursor_state();
                    self.panel_state = PanelState::Shown;
                    self.away_since = None;
                    self.sync_keyboard_hook();
                }
            }
            PanelState::Hidden | PanelState::Shown => {}
        }
    }

    fn mark_shown_cursor_state(&mut self) {
        self.shown_at = Some(Instant::now());
        let mut pt: POINT = unsafe { std::mem::zeroed() };
        self.cursor_entered_panel = unsafe { GetCursorPos(&mut pt) != 0 }
            && is_in_panel_area(pt, &self.geom, self.cfg.bottom_tolerance_px);
        if self.cursor_entered_panel {
            self.hold_until_cursor_enter = false;
        }
    }

    fn activate_and_focus(&self, hwnd: HWND) {
        set_edge_topmost(hwnd, false);
        self.focus_shown_edge(hwnd);
        if let Some(tb) = &self.tab_bar {
            tb.bring_to_top();
        }
    }

    fn focus_shown_edge(&self, hwnd: HWND) {
        if self.should_auto_focus_active_site() {
            if !focus::force_foreground_window(hwnd) {
                set_edge_topmost(hwnd, true);
            }
            focus::focus_webpage_input_async(hwnd, self.mon.top + self.geom.tab_bar_h);
        } else {
            activate_edge_window(hwnd);
            let fg = unsafe { GetForegroundWindow() };
            if fg.is_null() || !is_owned_by_edge(fg, hwnd) {
                set_edge_topmost(hwnd, true);
            }
        }
    }

    fn hide_panel_immediately(&mut self) {
        if self.webview_mode() {
            if let Some(host) = &mut self.host {
                host.set_visible(false);
            }
            self.finish_hide_cleanup();
            return;
        }
        if let Some(hwnd) = self
            .site_hwnds
            .get(self.active_site)
            .and_then(|&h| h)
            .filter(|&h| is_valid_window(h))
        {
            hide_edge_window(hwnd);
        }
        self.finish_hide_cleanup();
    }

    fn trigger_screenshot_to_ai(&mut self) {
        if self.modal_open || self.spawning || self.screenshot_active {
            return;
        }
        self.screenshot_active = true;
        self.close_tab_switcher();
        self.reset_tab_hold();
        let site_names: Vec<String> = self
            .cfg
            .sites
            .iter()
            .map(|site| site.name.clone())
            .collect();
        let target_name = self.cfg.screenshot_target_site.trim();
        let default_target_idx = if target_name.is_empty() {
            0
        } else {
            self.cfg
                .sites
                .iter()
                .position(|site| site.name == target_name)
                .unwrap_or(0)
        };
        if let Some(selected_text) = selection::capture_selected_text() {
            let outcome = selection::show_selection_card(
                self.cfg.theme,
                &selected_text,
                &self.cfg.screenshot_prompts,
                &self.cfg.sites,
                &site_names,
                default_target_idx,
                self.cfg.prompt_new_chat,
                self.mon.dpi,
            );
            match outcome {
                SelectionCardOutcome::Send {
                    prompt,
                    target_site_idx,
                    from_quick_prompt,
                    new_chat,
                } => {
                    let target_idx = target_site_idx
                        .filter(|&i| i < self.cfg.sites.len())
                        .unwrap_or(default_target_idx);
                    let payload = format!("{}\n\n{}", prompt.trim(), selected_text.trim());
                    let auto_submit = !from_quick_prompt || self.cfg.prompt_auto_send;
                    if self.cfg.sites.is_empty() || !self.webview_mode() {
                        let copied = selection::write_text_to_clipboard(&payload);
                        if let Some(tray) = &self.tray {
                            tray.show_balloon(
                                "TopPeek",
                                if copied {
                                    "已复制选中文字与指令，请按 Ctrl+V 粘贴"
                                } else {
                                    "复制选中文字与指令到剪贴板失败，请重试"
                                },
                            );
                        }
                        self.screenshot_active = false;
                        return;
                    }
                    self.switch_site(target_idx, true);
                    if let Some(host) = &mut self.host {
                        host.send_text_to_site(target_idx, payload, auto_submit, new_chat);
                    }
                    self.screenshot_active = false;
                    return;
                }
                SelectionCardOutcome::Cancel => {
                    self.screenshot_active = false;
                    return;
                }
                SelectionCardOutcome::SwitchToScreenshot => {}
            }
        }
        if matches!(self.panel_state, PanelState::Shown) || self.is_animating() {
            self.hide_panel_immediately();
            unsafe {
                Sleep(60);
            }
        }
        let shot = screenshot::capture_region_interactive(
            self.cfg.theme,
            &self.cfg.screenshot_prompts,
            &self.cfg.sites,
            &site_names,
            default_target_idx,
            self.cfg.prompt_new_chat,
            self.mon.dpi,
        );
        self.screenshot_active = false;
        let Some(shot) = shot else {
            return;
        };
        crate::trace(&format!("Screenshot: 已截取 {}×{}", shot.width, shot.height));
        if shot.copy_only {
            let copied = screenshot::write_dib_to_clipboard(&shot.dib_bytes);
            if copied {
                crate::trace("Screenshot: 已仅复制到剪贴板");
                if let Some(tray) = &self.tray {
                    tray.show_balloon("TopPeek", "已将截图复制到剪贴板");
                }
            } else {
                crate::trace("Screenshot: 复制到剪贴板失败");
                if let Some(tray) = &self.tray {
                    tray.show_balloon("TopPeek", "复制截图到剪贴板失败，请重试");
                }
            }
            return;
        }
        let target_idx = shot
            .target_site_idx
            .filter(|&i| i < self.cfg.sites.len())
            .unwrap_or(default_target_idx);
        if self.cfg.sites.is_empty() {
            screenshot::write_dib_to_clipboard(&shot.dib_bytes);
            if let Some(tray) = &self.tray {
                tray.show_balloon(
                    "TopPeek",
                    "未找到截图目标站点，截图已复制到剪贴板，请按 Ctrl+V 粘贴",
                );
            }
            return;
        }
        self.switch_site(target_idx, true);
        if self.webview_mode() {
            if let Some(host) = &mut self.host {
                let auto_submit = shot.prompt.is_some() && self.cfg.prompt_auto_send;
                host.paste_screenshot_to_site(
                    target_idx,
                    shot.png_bytes,
                    shot.dib_bytes,
                    shot.prompt,
                    auto_submit,
                    shot.new_chat,
                );
            }
        } else {
            screenshot::write_dib_to_clipboard(&shot.dib_bytes);
            if let Some(tray) = &self.tray {
                let body = if let Some(prompt) = &shot.prompt {
                    let preview: String = prompt.chars().take(80).collect();
                    format!("截图已复制到剪贴板，请按 Ctrl+V 粘贴；提示词：{preview}")
                } else {
                    "截图已复制到剪贴板，请按 Ctrl+V 粘贴到输入框".to_string()
                };
                tray.show_balloon("TopPeek", &body);
            }
        }
    }

    fn apply_layout_live(&mut self) {
        self.cancel_width_anim();
        self.close_tab_switcher();
        if let Some(proxy) = &mut self.anim_proxy {
            if proxy.is_active() {
                proxy.stop();
            }
        }
        self.refresh_monitor_geometry();
        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                self.active_site,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
        }
        if matches!(self.panel_state, PanelState::Shown) {
            if let Some(tb) = &mut self.tab_bar {
                tb.position(&self.geom, self.mon.top, false);
            }
            if self.webview_mode() {
                if let Some(host) = &mut self.host {
                    host.set_geometry(&self.geom, self.mon.top);
                }
                return;
            }
            let tb_hwnd = self.visible_tabbar_hwnd();
            if let Some(hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                let insets = self.current_insets();
                let fg = unsafe { GetForegroundWindow() };
                if !fg.is_null() && is_owned_by_edge(fg, hwnd) {
                    show_edge_notopmost(hwnd, &self.geom, self.mon.top, insets, false);
                } else {
                    position_edge_window(
                        hwnd,
                        &self.geom,
                        self.mon.top,
                        insets,
                        false,
                        false,
                        tb_hwnd,
                    );
                }
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
            }
        }
    }

    fn current_visual_x_w(&self) -> (i32, i32) {
        if let Some(anim) = &self.width_anim {
            let (_, x, w) = anim.sample(Instant::now());
            (x, w)
        } else {
            (self.geom.vis_x, self.geom.vis_w)
        }
    }

    fn step_width_animation(&mut self) {
        let now = Instant::now();
        let Some((duration_ms, fade_ms, last_x, last_w, proxy_active, reached_target, elapsed_ms)) =
            self.width_anim.as_ref().map(|a| {
                (
                    a.duration_ms,
                    a.fade_ms,
                    a.last_x,
                    a.last_w,
                    a.proxy_active,
                    a.reached_target,
                    now.duration_since(a.start).as_secs_f32() * 1000.0,
                )
            })
        else {
            return;
        };
        if !matches!(self.panel_state, PanelState::Shown) {
            self.cancel_width_anim();
            return;
        }

        let fade_start = duration_ms as f32 * 0.55;
        let total_ms = duration_ms as f32 + fade_ms as f32;
        let alpha = if elapsed_ms <= fade_start {
            255u8
        } else {
            let fade_t = ((elapsed_ms - fade_start) / (total_ms - fade_start).max(1.0))
                .clamp(0.0, 1.0);
            ((1.0 - ease_out_cubic(fade_t)) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        };

        let web_y = self.mon.top + self.geom.tab_bar_h;
        let web_h = (self.geom.vis_h - self.geom.tab_bar_h - 2).max(1);
        let final_geom = self.geom;

        if elapsed_ms < duration_ms as f32 {
            let Some((_, cur_x, cur_w)) = self.width_anim.as_ref().map(|a| a.sample(now)) else {
                return;
            };
            let geom_changed = cur_x != last_x || cur_w != last_w;
            if geom_changed {
                if let Some(anim) = &mut self.width_anim {
                    anim.last_x = cur_x;
                    anim.last_w = cur_w;
                }
                let mut frame_geom = final_geom;
                frame_geom.vis_x = cur_x;
                frame_geom.vis_w = cur_w;
                if self.webview_mode() {
                    if let Some(host) = &mut self.host {
                        host.set_anim_width(cur_x, self.mon.top, cur_w, frame_geom.vis_h, false);
                    }
                } else if let Some(hwnd) = self
                    .site_hwnds
                    .get(self.active_site)
                    .and_then(|&h| h)
                    .filter(|&h| is_valid_window(h))
                {
                    let insets = self.current_insets();
                    resize_edge_no_zorder(hwnd, &frame_geom, self.mon.top, insets);
                }
                if let Some(tb) = &mut self.tab_bar {
                    tb.position_anim(&frame_geom, self.mon.top);
                }
            }
            if proxy_active {
                if let Some(proxy) = &mut self.anim_proxy {
                    proxy.update_width_overlay(
                        cur_x + 2,
                        web_y,
                        (cur_w - 4).max(1),
                        web_h,
                        alpha,
                        geom_changed,
                    );
                }
            }
            return;
        }

        let mut snapped_now = false;
        if !reached_target {
            snapped_now = final_geom.vis_x != last_x || final_geom.vis_w != last_w;
            if let Some(anim) = &mut self.width_anim {
                anim.reached_target = true;
                anim.last_x = final_geom.vis_x;
                anim.last_w = final_geom.vis_w;
            }
            if self.webview_mode() {
                if let Some(host) = &mut self.host {
                    host.set_anim_width(
                        final_geom.vis_x,
                        self.mon.top,
                        final_geom.vis_w,
                        final_geom.vis_h,
                        true,
                    );
                }
            } else if let Some(hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                let insets = self.current_insets();
                resize_edge_no_zorder(hwnd, &final_geom, self.mon.top, insets);
            }
            if let Some(tb) = &mut self.tab_bar {
                tb.position(&final_geom, self.mon.top, false);
                tb.paint_now();
            }
        }

        if proxy_active && elapsed_ms < total_ms {
            if let Some(proxy) = &mut self.anim_proxy {
                proxy.update_width_overlay(
                    final_geom.vis_x + 2,
                    web_y,
                    (final_geom.vis_w - 4).max(1),
                    web_h,
                    alpha,
                    snapped_now,
                );
            }
            return;
        }

        if proxy_active {
            if let Some(proxy) = &mut self.anim_proxy {
                proxy.stop();
            }
        }
        self.width_anim = None;
    }

    fn set_width_pct(&mut self, pct: i32, persist: bool) {
        let clamped = pct.clamp(16, 100);
        let (from_x, from_w) = self.current_visual_x_w();
        let existing_proxy = self
            .width_anim
            .as_ref()
            .filter(|a| a.proxy_active)
            .map(|a| (a.snap_screen_x, a.canvas_x, a.canvas_w));
        self.cfg.width = if clamped >= 100 {
            Dimension::Full
        } else {
            Dimension::Percent(clamped as f32)
        };
        if persist {
            let val = format_dimension(self.cfg.width);
            update_ini_key(&self.cfg_path, "Panel", "Width", &val);
        }
        if matches!(self.panel_state, PanelState::Shown) && self.cfg.anim_duration_ms > 0 {
            self.close_tab_switcher();
            self.refresh_monitor_geometry();
            self.away_since = None;
            if let Some(tb) = &mut self.tab_bar {
                tb.show_status_hint(&format!("宽度 {}%", self.geom.width_pct));
            }
            if from_x != self.geom.vis_x || from_w != self.geom.vis_w {
                let cover_x = from_x.min(self.geom.vis_x) + 2;
                let cover_r = (from_x + from_w).max(self.geom.vis_x + self.geom.vis_w) - 2;
                let cover_w = (cover_r - cover_x).max(1);
                let mut canvas_x = cover_x;
                let mut canvas_w = cover_w;
                let mut snap_screen_x = from_x + 2;
                let mut proxy_active = false;
                if self.webview_mode() {
                    let web_y = self.mon.top + self.geom.tab_bar_h;
                    let web_h = (self.geom.vis_h - self.geom.tab_bar_h - 2).max(1);
                    let bg_bgr = self.width_overlay_bg_bgr();
                    if let Some((existing_snap_x, old_cx, old_cw)) = existing_proxy {
                        snap_screen_x = existing_snap_x;
                        let old_cr = old_cx + old_cw;
                        if cover_x < old_cx || cover_r > old_cr {
                            let new_cx = cover_x.min(old_cx);
                            let new_cr = cover_r.max(old_cr);
                            let new_cw = (new_cr - new_cx).max(1);
                            if let Some(proxy) = &mut self.anim_proxy {
                                proxy_active = proxy.rebuild_width_canvas(
                                    new_cx,
                                    new_cw,
                                    web_h,
                                    snap_screen_x,
                                    bg_bgr,
                                );
                            }
                            canvas_x = new_cx;
                            canvas_w = new_cw;
                        } else {
                            canvas_x = old_cx;
                            canvas_w = old_cw;
                            proxy_active = true;
                        }
                    } else if let Some(snap) =
                        capture_screen_rect(from_x + 2, web_y, (from_w - 4).max(1), web_h)
                    {
                        if let Some(proxy) = &mut self.anim_proxy {
                            proxy_active = proxy.begin_width_overlay(
                                &snap,
                                cover_x,
                                cover_w,
                                from_x + 2,
                                web_y,
                                (from_w - 4).max(1),
                                web_h,
                                snap_screen_x,
                                bg_bgr,
                            );
                        }
                    }
                    if let Some(host) = &mut self.host {
                        host.prepare_width_target(
                            self.geom.vis_w,
                            self.geom.vis_h,
                            self.geom.tab_bar_h,
                        );
                    }
                } else if let Some(proxy) = &mut self.anim_proxy {
                    if proxy.is_active() {
                        proxy.stop();
                    }
                }
                self.width_anim = Some(WidthResizeAnim {
                    start: Instant::now(),
                    duration_ms: self.cfg.anim_duration_ms.clamp(150, 180),
                    fade_ms: 35,
                    from_x,
                    from_w,
                    to_x: self.geom.vis_x,
                    to_w: self.geom.vis_w,
                    last_x: from_x,
                    last_w: from_w,
                    canvas_x,
                    canvas_w,
                    snap_screen_x,
                    proxy_active,
                    reached_target: false,
                });
                self.step_width_animation();
            } else {
                self.cancel_width_anim();
            }
        } else {
            self.apply_layout_live();
        }
    }

    fn adjust_width_by_pct(&mut self, delta: i32) {
        let cur = self.geom.width_pct;
        let next = (cur + delta).clamp(16, 100);
        self.set_width_pct(next, true);
    }

    fn apply_drag_x_w(&mut self, new_x: i32, new_w: i32, commit: bool) {
        self.close_tab_switcher();
        let mon_w = self.mon.width().max(400);
        let min_w = ((mon_w as f32) * 0.16).round().max(360.0) as i32;
        let w = new_w.clamp(min_w.min(mon_w), mon_w);
        let x = new_x.clamp(self.mon.left, (self.mon.right - w).max(self.mon.left));

        if commit {
            self.cfg.width = if w >= mon_w - 8 {
                Dimension::Full
            } else {
                let pct = ((w as f32 / mon_w as f32) * 100.0)
                    .round()
                    .clamp(16.0, 100.0);
                Dimension::Percent(pct)
            };

            let snap_px = 14;
            let right_x = self.mon.right - w;
            let center_x = self.mon.left + (mon_w - w) / 2;
            self.cfg.pos_x = if (x - right_x).abs() <= snap_px {
                HorizontalPos::Right
            } else if (x - self.mon.left).abs() <= snap_px {
                HorizontalPos::Left
            } else if (x - center_x).abs() <= snap_px {
                HorizontalPos::Center
            } else {
                let pct = ((x - self.mon.left) as f32 / mon_w as f32) * 100.0;
                HorizontalPos::Percent(pct.clamp(0.0, 100.0))
            };

            self.apply_layout_live();
            let w_val = format_dimension(self.cfg.width);
            let p_val = format_horizontal_pos(self.cfg.pos_x);
            update_ini_key(&self.cfg_path, "Panel", "Width", &w_val);
            update_ini_key(&self.cfg_path, "Panel", "PosX", &p_val);
        } else {
            self.cfg.width = if w >= mon_w - 6 {
                Dimension::Full
            } else {
                Dimension::Pixels(w)
            };
            self.cfg.pos_x = HorizontalPos::Pixels(x - self.mon.left);

            let width_changed = w != self.geom.vis_w;
            self.geom.vis_x = x;
            self.geom.vis_w = w;
            self.geom.width_pct = ((w as f32 / mon_w as f32) * 100.0)
                .round()
                .clamp(1.0, 100.0) as i32;

            if matches!(self.panel_state, PanelState::Shown) {
                if self.webview_mode() {
                    if let Some(host) = &mut self.host {
                        host.set_geometry_live(&self.geom, self.mon.top);
                    }
                    if let Some(tb) = &mut self.tab_bar {
                        tb.position(&self.geom, self.mon.top, true);
                    }
                } else if let Some(edge_hwnd) = self
                    .site_hwnds
                    .get(self.active_site)
                    .and_then(|&h| h)
                    .filter(|&h| is_valid_window(h))
                {
                    let insets = self.current_insets();
                    if !width_changed {
                        move_panel_pair_fast(
                            edge_hwnd,
                            self.visible_tabbar_hwnd(),
                            &self.geom,
                            self.mon.top,
                            insets,
                        );
                    } else {
                        resize_edge_no_zorder(edge_hwnd, &self.geom, self.mon.top, insets);
                        if self.geom.tab_bar_h > 0 {
                            if let Some(tb) = &mut self.tab_bar {
                                tb.position_no_zorder(&self.geom, self.mon.top);
                            }
                        }
                    }
                }
            }
        }
    }

    fn begin_tab_drag(&mut self, mode: u8) {
        if !matches!(self.panel_state, PanelState::Shown) || !is_left_mouse_down() {
            return;
        }
        self.cancel_width_anim();
        let mut pt: POINT = unsafe { std::mem::zeroed() };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return;
        }
        if let Some(tb) = &self.tab_bar {
            tb.bring_to_top();
        }
        self.active_drag = Some(ActiveDrag {
            mode,
            start_cursor_x: pt.x,
            start_x: self.geom.vis_x,
            start_w: self.geom.vis_w,
            last_x: self.geom.vis_x,
            last_w: self.geom.vis_w,
        });
        self.away_since = None;
        self.focus_lost_since = None;
    }

    fn step_drag(&mut self) {
        let Some(mut drag) = self.active_drag else {
            return;
        };
        if !is_left_mouse_down() {
            self.active_drag = None;
            self.away_since = None;
            self.focus_lost_since = None;
            self.apply_drag_x_w(drag.last_x, drag.last_w, true);
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
            return;
        }

        let mut pt: POINT = unsafe { std::mem::zeroed() };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return;
        }

        let mon_w = self.mon.width().max(400);
        let min_w = ((mon_w as f32) * 0.16).round().max(360.0) as i32;
        let min_w = min_w.min(mon_w);

        let (nx, nw) = match drag.mode {
            // Move horizontally while keeping width fixed
            0 => {
                let raw_x = drag.start_x + (pt.x - drag.start_cursor_x);
                let clamped_x = raw_x.clamp(
                    self.mon.left,
                    (self.mon.right - drag.start_w).max(self.mon.left),
                );
                (clamped_x, drag.start_w)
            }
            // Resize left edge (right edge fixed)
            1 => {
                let right = drag.start_x + drag.start_w;
                let max_w = (right - self.mon.left).max(min_w);
                let new_w = (drag.start_w - (pt.x - drag.start_cursor_x)).clamp(min_w, max_w);
                (right - new_w, new_w)
            }
            // Resize right edge (left edge fixed)
            _ => {
                let max_w = (self.mon.right - drag.start_x).max(min_w);
                let new_w = (drag.start_w + (pt.x - drag.start_cursor_x)).clamp(min_w, max_w);
                (drag.start_x, new_w)
            }
        };

        if nx != drag.last_x || nw != drag.last_w {
            drag.last_x = nx;
            drag.last_w = nw;
            self.active_drag = Some(drag);
            self.apply_drag_x_w(nx, nw, false);
        }
    }

    fn set_pos_x(&mut self, pos: HorizontalPos) {
        self.cfg.pos_x = pos;
        self.apply_layout_live();
        let val = format_horizontal_pos(pos);
        update_ini_key(&self.cfg_path, "Panel", "PosX", &val);
    }

    fn finish_hide_cleanup(&mut self) {
        if self.webview_mode() {
            if let Some(host) = &mut self.host {
                host.set_visible(false);
            }
        }
        self.uninstall_keyboard_hook();
        if let Some(proxy) = &mut self.anim_proxy {
            proxy.stop();
        }
        if let Some(tb) = &self.tab_bar {
            tb.hide();
        }
        self.current_top_y = self.mon.top - self.geom.vis_h;
        self.anim_progress = 0.0;
        self.panel_state = PanelState::Hidden;
        self.hot_since = None;
        self.away_since = None;
        self.edge_focused_since = None;
        self.focus_lost_since = None;
        self.focus_acquired_since_show = false;
        self.shown_at = None;
        self.cursor_entered_panel = false;
        self.hold_until_cursor_enter = false;
        self.active_drag = None;
        self.tab_reorder = None;
        self.cancel_width_anim();
        if let Some(tb) = &mut self.tab_bar {
            tb.set_dragging_site(None);
        }
        self.external_resize_dirty = false;
    }

    fn move_site_item(&mut self, from: usize, to: usize) {
        if from == to || from >= self.cfg.sites.len() || to >= self.cfg.sites.len() {
            return;
        }
        let site = self.cfg.sites.remove(from);
        self.cfg.sites.insert(to, site);

        if from < self.site_hwnds.len() && to <= self.site_hwnds.len() {
            let hwnd = self.site_hwnds.remove(from);
            self.site_hwnds.insert(to, hwnd);
        }
        if from < self.site_snapshots.len() && to <= self.site_snapshots.len() {
            let snap = self.site_snapshots.remove(from);
            self.site_snapshots.insert(to, snap);
        }
        if from < self.site_urls.len() && to <= self.site_urls.len() {
            let url = self.site_urls.remove(from);
            self.site_urls.insert(to, url);
        }

        if self.active_site == from {
            self.active_site = to;
        } else if from < self.active_site && self.active_site <= to {
            self.active_site -= 1;
        } else if to <= self.active_site && self.active_site < from {
            self.active_site += 1;
        }
    }

    fn begin_tab_reorder(&mut self, idx: usize) {
        if !matches!(
            self.panel_state,
            PanelState::Shown | PanelState::Switching { .. }
        ) || self.modal_open
            || idx >= self.cfg.sites.len()
            || !is_left_mouse_down()
        {
            return;
        }
        let mut pt: POINT = unsafe { std::mem::zeroed() };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return;
        }
        self.tab_reorder = Some(TabReorderDrag {
            current_idx: idx,
            start_cursor_x: pt.x,
            moved: false,
            changed: false,
        });
        self.away_since = None;
        self.focus_lost_since = None;
    }

    fn step_tab_reorder(&mut self) {
        let Some(mut reorder) = self.tab_reorder else {
            return;
        };
        if !is_left_mouse_down() {
            self.tab_reorder = None;
            self.away_since = None;
            self.focus_lost_since = None;
            if let Some(tb) = &mut self.tab_bar {
                tb.set_dragging_site(None);
            }
            if !reorder.moved {
                self.switch_site(reorder.current_idx, false);
            } else if reorder.changed {
                save_ini_sites(&self.cfg_path, &self.cfg.sites);
                let _ = self.register_site_hotkeys();
                if self.webview_mode() {
                    self.sync_web_sites();
                    if let Some(host) = &mut self.host {
                        host.set_active(self.active_site);
                    }
                    self.sync_muted_badges();
                }
            }
            return;
        }

        let mut pt: POINT = unsafe { std::mem::zeroed() };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return;
        }

        let thresh = ((6.0 * self.mon.dpi as f64) / 96.0).round().max(4.0) as i32;
        if !reorder.moved && (pt.x - reorder.start_cursor_x).abs() >= thresh {
            reorder.moved = true;
            self.tab_reorder = Some(reorder);
            if let Some(tb) = &mut self.tab_bar {
                tb.set_dragging_site(Some(reorder.current_idx));
            }
        }

        if reorder.moved && self.cfg.sites.len() > 1 {
            let local_x = pt.x - self.geom.vis_x;
            let target = self
                .tab_bar
                .as_ref()
                .map(|tb| tb.reorder_target_index(reorder.current_idx, local_x))
                .unwrap_or(reorder.current_idx);
            if target != reorder.current_idx && target < self.cfg.sites.len() {
                self.move_site_item(reorder.current_idx, target);
                reorder.current_idx = target;
                reorder.changed = true;
                self.tab_reorder = Some(reorder);
                if self.webview_mode() {
                    self.sync_web_sites();
                    if let Some(host) = &mut self.host {
                        host.set_active(self.active_site);
                    }
                    self.sync_muted_badges();
                }
                if let Some(tb) = &mut self.tab_bar {
                    tb.set_dragging_site(Some(target));
                    tb.update_data(
                        &self.cfg.sites,
                        self.active_site,
                        self.pinned,
                        self.mon.dpi,
                        self.cfg.theme,
                    );
                    tb.paint_now();
                }
            }
        }
    }

    fn show_tabbar_context_menu(&mut self, site_idx: Option<usize>) {
        if !matches!(self.panel_state, PanelState::Shown) || self.modal_open || self.spawning {
            return;
        }
        self.close_tab_switcher();
        let valid_site_idx = site_idx.filter(|&i| i < self.cfg.sites.len());
        self.modal_open = true;
        self.away_since = None;
        self.uninstall_keyboard_hook();

        let mut pt: POINT = unsafe { std::mem::zeroed() };
        unsafe {
            GetCursorPos(&mut pt);
        }

        // 菜单 owner：WebView2 模式下必须挂到 TOPMOST 的面板窗口上，
        // 否则弹出菜单会被网页子 HWND 遮住（顶栏右键看不到菜单）。
        let menu_owner = if self.webview_mode() {
            self.host
                .as_ref()
                .map(|h| h.hwnd())
                .unwrap_or(self.controller_hwnd)
        } else {
            self.controller_hwnd
        };
        const SCRIPT_MENU_BASE: usize = 4000;
        let script_menus = self
            .host
            .as_ref()
            .map(|h| h.active_script_menus())
            .unwrap_or_default()
            .into_iter()
            .take(64)
            .collect::<Vec<_>>();

        let cmd = {
            use context_menu::{MenuIcon, MenuItem, QuickAction};

            let mut quick_actions = Vec::new();
            let mut items: Vec<MenuItem> = Vec::new();

            if let Some(idx) = valid_site_idx {
                let webview = self.webview_mode();
                let is_muted = self
                    .host
                    .as_ref()
                    .map(|h| h.site_is_muted(idx))
                    .unwrap_or(false);
                quick_actions.push(QuickAction {
                    id: 5,
                    icon: MenuIcon::ExternalLink,
                    label: "浏览器".to_string(),
                    enabled: true,
                    active: false,
                });
                quick_actions.push(QuickAction {
                    id: 6,
                    icon: MenuIcon::Copy,
                    label: "复制".to_string(),
                    enabled: true,
                    active: false,
                });
                quick_actions.push(QuickAction {
                    id: 7,
                    icon: MenuIcon::Home,
                    label: "首页".to_string(),
                    enabled: webview,
                    active: false,
                });
                quick_actions.push(QuickAction {
                    id: 8,
                    icon: if is_muted {
                        MenuIcon::Unmute
                    } else {
                        MenuIcon::Mute
                    },
                    label: if is_muted {
                        "取消静音".to_string()
                    } else {
                        "静音".to_string()
                    },
                    enabled: webview,
                    active: is_muted,
                });
            }

            items.push(MenuItem::Action {
                id: 1,
                icon: Some(MenuIcon::Plus),
                label: "新增网址...".to_string(),
                badge: None,
                enabled: true,
                danger: false,
                checked: false,
            });

            if let Some(idx) = valid_site_idx {
                let site = &self.cfg.sites[idx];
                items.push(MenuItem::Action {
                    id: 2,
                    icon: Some(MenuIcon::Edit),
                    label: format!("编辑「{}」...", site.name),
                    badge: None,
                    enabled: true,
                    danger: false,
                    checked: false,
                });
                items.push(MenuItem::Action {
                    id: 3,
                    icon: Some(MenuIcon::Trash),
                    label: format!("删除「{}」", site.name),
                    badge: None,
                    enabled: self.cfg.sites.len() > 1,
                    danger: true,
                    checked: false,
                });
                if self.webview_mode()
                    && self
                        .host
                        .as_ref()
                        .is_some_and(|h| h.site_zoom_pct(idx) != 100)
                {
                    items.push(MenuItem::Action {
                        id: 9,
                        icon: Some(MenuIcon::ZoomReset),
                        label: "重置缩放 (100%)".to_string(),
                        badge: None,
                        enabled: true,
                        danger: false,
                        checked: false,
                    });
                }
            }

            items.push(MenuItem::Separator);
            items.push(MenuItem::Action {
                id: 4,
                icon: Some(MenuIcon::Target),
                label: "调节触发区域...".to_string(),
                badge: None,
                enabled: true,
                danger: false,
                checked: false,
            });

            let pos_short = match self.cfg.pos_x {
                HorizontalPos::Left => "居左",
                HorizontalPos::Center => "居中",
                HorizontalPos::Right => "居右",
                _ => "自定义",
            };
            let layout_badge = format!("{}% · {}", self.geom.width_pct, pos_short);
            let mut layout_sub: Vec<MenuItem> = Vec::new();
            for (id, label, pct) in [
                (ID_WIDTH_24, "窄卡片 (24%)", 24),
                (ID_WIDTH_35, "较窄 (35%)", 35),
                (ID_WIDTH_50, "半屏 (50%)", 50),
                (ID_WIDTH_60, "适中 (60%)", 60),
                (ID_WIDTH_75, "较宽 (75%)", 75),
                (ID_WIDTH_100, "全屏宽 (100%)", 100),
            ] {
                layout_sub.push(MenuItem::Action {
                    id,
                    icon: None,
                    label: label.to_string(),
                    badge: None,
                    enabled: true,
                    danger: false,
                    checked: self.geom.width_pct == pct,
                });
            }
            layout_sub.push(MenuItem::Separator);
            for (id, label, pos) in [
                (ID_POS_RIGHT, "贴靠右上角", HorizontalPos::Right),
                (ID_POS_CENTER, "水平居中", HorizontalPos::Center),
                (ID_POS_LEFT, "贴靠左上角", HorizontalPos::Left),
            ] {
                layout_sub.push(MenuItem::Action {
                    id,
                    icon: None,
                    label: label.to_string(),
                    badge: None,
                    enabled: true,
                    danger: false,
                    checked: self.cfg.pos_x == pos,
                });
            }
            items.push(MenuItem::Submenu {
                icon: Some(MenuIcon::Layout),
                label: "面板宽度与位置".to_string(),
                badge: Some(layout_badge),
                items: layout_sub,
            });

            if !script_menus.is_empty() {
                let sub_items = script_menus
                    .iter()
                    .enumerate()
                    .map(|(i, item)| MenuItem::Action {
                        id: SCRIPT_MENU_BASE + i,
                        icon: None,
                        label: format!("{} · {}", item.script, item.caption)
                            .chars()
                            .take(80)
                            .collect::<String>(),
                        badge: None,
                        enabled: true,
                        danger: false,
                        checked: false,
                    })
                    .collect();
                items.push(MenuItem::Submenu {
                    icon: Some(MenuIcon::Bolt),
                    label: "油猴脚本菜单".to_string(),
                    badge: None,
                    items: sub_items,
                });
            }

            context_menu::show_context_menu(
                menu_owner,
                pt.x,
                pt.y,
                quick_actions,
                items,
                self.mon.dpi,
                self.cfg.theme,
            )
            .unwrap_or(0)
        };

        let anchor_x = pt.x - 40;
        let anchor_y = self.mon.top + self.geom.tab_bar_h + 8;

        let mut opened_external = false;
        match cmd {
            5 => {
                if let Some(idx) = valid_site_idx {
                    opened_external = self.open_site_in_default_browser(idx);
                }
            }
            6 => {
                if let Some(idx) = valid_site_idx {
                    if let Some(url) = self.resolve_site_http_url(idx) {
                        if copy_text_to_clipboard(self.controller_hwnd, &url) {
                            if let Some(tb) = &mut self.tab_bar {
                                tb.show_status_hint("已复制链接");
                            }
                        }
                    }
                }
            }
            7 => {
                if let Some(idx) = valid_site_idx {
                    if let Some(host) = &self.host {
                        let _ = host.navigate_site_home(idx);
                    }
                }
            }
            8 => {
                if let Some(idx) = valid_site_idx {
                    let toggled = self
                        .host
                        .as_ref()
                        .and_then(|h| h.toggle_site_mute(idx));
                    if toggled.is_some() {
                        self.sync_muted_badges();
                    }
                }
            }
            9 => {
                if let Some(idx) = valid_site_idx {
                    if let Some(host) = &self.host {
                        host.reset_site_zoom(idx);
                    }
                    if let Some(site) = self.cfg.sites.get(idx) {
                        self.cfg.site_zoom.remove(&site.url);
                        let _ = save_ini_site_zoom(&self.cfg_path, &self.cfg.site_zoom);
                    }
                    if let Some(tb) = &mut self.tab_bar {
                        tb.set_site_zooms(&self.cfg.site_zoom);
                        tb.show_status_hint("缩放 100%");
                    }
                }
            }
            1 => {
                self.unregister_all_hotkeys();
                let taken = self.collect_taken_hotkeys(None);
                let controller = self.controller_hwnd;
                let validate = move |hk: &HotkeySpec| unsafe {
                    if RegisterHotKey(controller, HOTKEY_ID, hk.modifiers, hk.vk) != 0 {
                        UnregisterHotKey(controller, HOTKEY_ID);
                        true
                    } else {
                        false
                    }
                };
                if let Some(res) = dialog::show_site_dialog(
                    "新增网址",
                    "",
                    "",
                    None,
                    true,
                    &taken,
                    Box::new(validate),
                    anchor_x,
                    anchor_y,
                    self.mon.dpi,
                    self.cfg.theme,
                ) {
                    let new_idx = self.cfg.sites.len();
                    self.cfg.sites.push(SiteEntry {
                        name: res.name,
                        url: res.url.clone(),
                        hotkey: res.hotkey,
                        auto_focus: res.auto_focus,
                    });
                    self.site_urls.push(res.url);
                    self.site_hwnds.push(None);
                    self.site_snapshots.push(None);
                    save_ini_sites(&self.cfg_path, &self.cfg.sites);
                    if let Some(tb) = &mut self.tab_bar {
                        tb.update_data(
                            &self.cfg.sites,
                            self.active_site,
                            self.pinned,
                            self.mon.dpi,
                            self.cfg.theme,
                        );
                    }
                    self.restore_all_hotkeys();
                    self.switch_site(new_idx, false);
                } else {
                    self.restore_all_hotkeys();
                }
            }
            2 => {
                if let Some(idx) = valid_site_idx {
                    let cur_name = self.cfg.sites[idx].name.clone();
                    let cur_url = self.cfg.sites[idx].url.clone();
                    let cur_hotkey = self.cfg.sites[idx].hotkey.clone();
                    let cur_auto_focus = self.cfg.sites[idx].auto_focus;
                    self.unregister_all_hotkeys();
                    let taken = self.collect_taken_hotkeys(Some(idx));
                    let controller = self.controller_hwnd;
                    let validate = move |hk: &HotkeySpec| unsafe {
                        if RegisterHotKey(controller, HOTKEY_ID, hk.modifiers, hk.vk) != 0 {
                            UnregisterHotKey(controller, HOTKEY_ID);
                            true
                        } else {
                            false
                        }
                    };
                    if let Some(res) = dialog::show_site_dialog(
                        "编辑网址",
                        &cur_url,
                        &cur_name,
                        cur_hotkey.as_ref(),
                        cur_auto_focus,
                        &taken,
                        Box::new(validate),
                        anchor_x,
                        anchor_y,
                        self.mon.dpi,
                        self.cfg.theme,
                    ) {
                        let url_changed = res.url != cur_url;
                        let name_changed = res.name != cur_name;
                        self.cfg.sites[idx].name = res.name.clone();
                        self.cfg.sites[idx].url = res.url.clone();
                        self.cfg.sites[idx].hotkey = res.hotkey;
                        self.cfg.sites[idx].auto_focus = res.auto_focus;
                        if idx < self.site_urls.len() {
                            self.site_urls[idx] = res.url;
                        }
                        if name_changed {
                            if self.cfg.screenshot_target_site == cur_name {
                                self.cfg.screenshot_target_site = res.name.clone();
                                let _ = update_ini_key(
                                    &self.cfg_path,
                                    "Behavior",
                                    "ScreenshotTargetSite",
                                    &self.cfg.screenshot_target_site,
                                );
                            }
                            let mut prompts_changed = false;
                            for prompt in &mut self.cfg.screenshot_prompts {
                                if prompt.target_site.as_deref() == Some(cur_name.as_str()) {
                                    prompt.target_site = Some(res.name.clone());
                                    prompts_changed = true;
                                }
                            }
                            if prompts_changed {
                                let _ = save_ini_screenshot_prompts(
                                    &self.cfg_path,
                                    &self.cfg.screenshot_prompts,
                                );
                            }
                        }
                        if url_changed && !self.webview_mode() {
                            if let Some(old_h) = self.site_hwnds[idx].take() {
                                close_edge_window(old_h);
                            }
                            self.site_snapshots[idx] = None;
                        }
                        save_ini_sites(&self.cfg_path, &self.cfg.sites);
                        if let Some(tb) = &mut self.tab_bar {
                            tb.update_data(
                                &self.cfg.sites,
                                self.active_site,
                                self.pinned,
                                self.mon.dpi,
                                self.cfg.theme,
                            );
                        }
                        self.restore_all_hotkeys();
                        if url_changed {
                            if self.webview_mode() {
                                // WebView2：按 URL 差量同步宿主会话，旧 controller 由 sync_sites 回收。
                                self.sync_web_sites();
                                if idx == self.active_site {
                                    if let Some(host) = &mut self.host {
                                        host.set_active(idx);
                                    }
                                }
                                self.sync_muted_badges();
                            } else if idx == self.active_site {
                                if let Some(new_hwnd) = self.ensure_site_window(idx) {
                                    let insets = self.current_insets();
                                    show_edge_notopmost(
                                        new_hwnd,
                                        &self.geom,
                                        self.mon.top,
                                        insets,
                                        true,
                                    );
                                    self.activate_and_focus(new_hwnd);
                                } else {
                                    self.finish_hide_cleanup();
                                }
                            }
                        }
                    } else {
                        self.restore_all_hotkeys();
                    }
                }
            }
            3 => {
                if let Some(idx) = valid_site_idx {
                    if self.cfg.sites.len() > 1 {
                        let deleting_active = idx == self.active_site;
                        let removed_hwnd = self.site_hwnds.remove(idx);
                        if !self.webview_mode() {
                            if let Some(h) = removed_hwnd {
                                close_edge_window(h);
                            }
                        }
                        self.site_snapshots.remove(idx);
                        self.site_urls.remove(idx);
                        self.cfg.sites.remove(idx);

                        if idx < self.active_site {
                            self.active_site -= 1;
                        } else if self.active_site >= self.cfg.sites.len() {
                            self.active_site = self.cfg.sites.len() - 1;
                        }
                        save_ini_sites(&self.cfg_path, &self.cfg.sites);
                        let _ = self.register_site_hotkeys();
                        if let Some(tb) = &mut self.tab_bar {
                            tb.update_data(
                                &self.cfg.sites,
                                self.active_site,
                                self.pinned,
                                self.mon.dpi,
                                self.cfg.theme,
                            );
                        }
                        if self.webview_mode() {
                            self.sync_web_sites();
                            if let Some(host) = &mut self.host {
                                host.set_active(self.active_site);
                            }
                            self.sync_muted_badges();
                        } else if deleting_active {
                            if let Some(new_hwnd) = self.ensure_site_window(self.active_site) {
                                let insets = self.current_insets();
                                show_edge_notopmost(
                                    new_hwnd,
                                    &self.geom,
                                    self.mon.top,
                                    insets,
                                    true,
                                );
                                self.activate_and_focus(new_hwnd);
                            } else {
                                self.finish_hide_cleanup();
                            }
                        }
                    }
                }
            }
            4 => {
                self.apply_hotzone_editor_inner();
            }
            ID_WIDTH_24 => self.set_width_pct(24, true),
            ID_WIDTH_35 => self.set_width_pct(35, true),
            ID_WIDTH_50 => self.set_width_pct(50, true),
            ID_WIDTH_60 => self.set_width_pct(60, true),
            ID_WIDTH_75 => self.set_width_pct(75, true),
            ID_WIDTH_100 => self.set_width_pct(100, true),
            ID_POS_RIGHT => self.set_pos_x(HorizontalPos::Right),
            ID_POS_CENTER => self.set_pos_x(HorizontalPos::Center),
            ID_POS_LEFT => self.set_pos_x(HorizontalPos::Left),
            id if id >= SCRIPT_MENU_BASE && id < SCRIPT_MENU_BASE + script_menus.len() => {
                let menu_id = script_menus[id - SCRIPT_MENU_BASE].id;
                if let Some(host) = &self.host {
                    host.invoke_script_menu(menu_id);
                }
                self.activate_web_panel(true);
            }
            _ => {}
        }

        self.modal_open = false;
        self.away_since = None;
        if !opened_external {
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
        }
        self.sync_keyboard_hook();
        // 菜单关闭后把前台焦点交回面板，避免右键取消后快捷键/页面失焦。
        if !opened_external && self.webview_mode() && matches!(self.panel_state, PanelState::Shown) {
            self.activate_web_panel(false);
        }
    }

    fn show_tabbar_overflow_menu(&mut self, from_idx: usize) {
        if self.modal_open || from_idx >= self.cfg.sites.len() {
            return;
        }
        self.modal_open = true;
        self.close_tab_switcher();
        self.reset_tab_hold();
        self.sync_keyboard_hook();

        let (px, py) = self
            .tab_bar
            .as_ref()
            .and_then(|tb| tb.overflow_button_screen_pos())
            .unwrap_or_else(|| {
                let mut pt: POINT = unsafe { std::mem::zeroed() };
                unsafe {
                    GetCursorPos(&mut pt);
                }
                (pt.x, pt.y)
            });
        let menu_owner = self
            .tab_bar
            .as_ref()
            .map(|tb| tb.hwnd())
            .unwrap_or(self.controller_hwnd);

        let items: Vec<context_menu::MenuItem> = (from_idx..self.cfg.sites.len())
            .map(|idx| {
                let site = &self.cfg.sites[idx];
                context_menu::MenuItem::Action {
                    id: idx + 1,
                    icon: None,
                    label: site.name.clone(),
                    badge: site.hotkey.as_ref().map(|h| h.display.clone()),
                    enabled: true,
                    danger: false,
                    checked: idx == self.active_site,
                }
            })
            .collect();

        let picked = context_menu::show_context_menu(
            menu_owner,
            px,
            py,
            Vec::new(),
            items,
            self.mon.dpi,
            self.cfg.theme,
        );

        self.modal_open = false;
        self.away_since = None;
        if let Some(tb) = &self.tab_bar {
            tb.bring_to_top();
        }
        self.sync_keyboard_hook();

        if let Some(id) = picked {
            let idx = id.saturating_sub(1);
            if idx < self.cfg.sites.len() {
                self.switch_site(idx, false);
            }
        } else if self.webview_mode() && matches!(self.panel_state, PanelState::Shown) {
            self.activate_web_panel(false);
        }
    }

    fn apply_hotzone_editor_inner(&mut self) {
        self.refresh_monitor_geometry();
        if let Some(res) = hotzone_editor::show_hotzone_editor(
            &self.mon,
            &self.geom,
            self.cfg.hot_zone_start_pct,
            self.cfg.hot_zone_end_pct,
            self.cfg.hot_zone_px,
            self.cfg.theme,
        ) {
            let (s, e, px) = normalize_hot_zone(res.start_pct, res.end_pct, res.hot_zone_px);
            self.cfg.hot_zone_start_pct = s;
            self.cfg.hot_zone_end_pct = e;
            self.cfg.hot_zone_px = px;
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "HotZoneStartPct",
                &format_pct_value(s),
            );
            update_ini_key(
                &self.cfg_path,
                "Trigger",
                "HotZoneEndPct",
                &format_pct_value(e),
            );
            update_ini_key(&self.cfg_path, "Trigger", "HotZonePx", &px.to_string());
        }
    }

    fn open_hotzone_editor(&mut self) {
        if self.modal_open || self.spawning {
            return;
        }
        self.close_tab_switcher();
        self.modal_open = true;
        self.hot_since = None;
        self.away_since = None;
        self.uninstall_keyboard_hook();

        self.apply_hotzone_editor_inner();

        self.modal_open = false;
        self.hot_since = None;
        self.away_since = None;
        if matches!(self.panel_state, PanelState::Shown) {
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
        }
        self.sync_keyboard_hook();
    }

    fn open_tab_switcher(&mut self, forward: bool) {
        if !TAB_IS_HELD.load(Ordering::Relaxed)
            || !matches!(
                self.panel_state,
                PanelState::Shown | PanelState::Switching { .. }
            )
            || self.modal_open
            || self.cfg.sites.len() <= 1
        {
            self.reset_tab_hold();
            return;
        }
        if matches!(self.panel_state, PanelState::Switching { .. }) {
            if let Some(proxy) = &mut self.anim_proxy {
                if proxy.is_active() {
                    proxy.stop();
                }
            }
            self.panel_state = PanelState::Shown;
        }
        self.cancel_width_anim();

        let len = self.cfg.sites.len();
        let selected = if forward {
            (self.active_site + 1) % len
        } else {
            (self.active_site + len - 1) % len
        };
        let Some(switcher) = &mut self.tab_switcher else {
            self.reset_tab_hold();
            return;
        };
        switcher.show(
            &self.cfg.sites,
            selected,
            &self.geom,
            self.mon.top,
            self.cfg.theme,
        );
        TAB_HOLD_DONE.store(false, Ordering::Relaxed);
        TAB_SWITCHER_OPEN.store(true, Ordering::Relaxed);
    }

    fn cancel_tab_switcher(&mut self) {
        self.close_tab_switcher();
    }

    fn confirm_tab_switcher(&mut self) {
        let selected = self
            .tab_switcher
            .as_ref()
            .filter(|switcher| switcher.is_visible())
            .map(TabSwitcher::selected_index);
        self.close_tab_switcher();
        if let Some(index) = selected {
            self.switch_site(index, false);
        }
    }

    fn confirm_tab_switcher_index(&mut self, index: usize) {
        if !TAB_SWITCHER_OPEN.load(Ordering::Relaxed) || index >= self.cfg.sites.len() {
            return;
        }
        self.close_tab_switcher();
        self.switch_site(index, false);
    }

    fn move_tab_switcher_selection(&mut self, key: usize) {
        if !TAB_SWITCHER_OPEN.load(Ordering::Relaxed) {
            return;
        }
        let (dx, dy) = match key as u32 {
            code if code == VK_LEFT as u32 => (-1, 0),
            code if code == VK_RIGHT as u32 => (1, 0),
            code if code == VK_UP as u32 => (0, -1),
            code if code == VK_DOWN as u32 => (0, 1),
            _ => return,
        };
        if let Some(switcher) = &mut self.tab_switcher {
            switcher.move_selection(dx, dy);
        }
    }

    fn finish_tab_hold(&mut self, forward: bool) {
        unsafe {
            KillTimer(self.controller_hwnd, TIMER_TAB_HOLD);
        }
        if TAB_SWITCHER_OPEN.load(Ordering::Relaxed) {
            self.confirm_tab_switcher();
        } else {
            self.close_tab_switcher();
            self.cycle_site(forward);
        }
    }

    fn cycle_site(&mut self, forward: bool) {
        if !matches!(
            self.panel_state,
            PanelState::Shown | PanelState::Switching { .. }
        ) || self.spawning
            || self.cfg.sites.len() <= 1
        {
            return;
        }
        let len = self.cfg.sites.len();
        let next = if forward {
            (self.active_site + 1) % len
        } else {
            (self.active_site + len - 1) % len
        };
        self.switch_site(next, false);
    }

    fn switch_site(&mut self, idx: usize, show_if_hidden: bool) {
        if idx >= self.cfg.sites.len() {
            return;
        }
        self.cancel_width_anim();
        if idx == self.active_site {
            if show_if_hidden
                && matches!(
                    self.panel_state,
                    PanelState::Hidden | PanelState::Hiding { .. }
                )
            {
                self.start_slide_in(true, true);
            }
            return;
        }

        if self.webview_mode() {
            self.switch_site_webview(idx, show_if_hidden);
            return;
        }

        let was_shown = matches!(self.panel_state, PanelState::Shown);
        let was_switching = matches!(self.panel_state, PanelState::Switching { .. });
        let old_idx = self.active_site;
        if was_shown {
            self.capture_active_snapshot();
        }
        let old_hwnd = self.site_hwnds.get(old_idx).and_then(|&h| h);
        self.active_site = idx;

        if matches!(
            self.panel_state,
            PanelState::Shown | PanelState::Showing { .. } | PanelState::Switching { .. }
        ) {
            if let Some(tb) = &mut self.tab_bar {
                tb.update_data(
                    &self.cfg.sites,
                    idx,
                    self.pinned,
                    self.mon.dpi,
                    self.cfg.theme,
                );
                if was_shown {
                    tb.paint_now();
                }
            }

            let has_target_snap = self
                .site_snapshots
                .get(idx)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| {
                    (s.w - self.geom.vis_w).abs() <= 8 && (s.h - self.geom.vis_h).abs() <= 8
                });
            let body_idx = if has_target_snap { idx } else { old_idx };
            let has_body_snap = self
                .site_snapshots
                .get(body_idx)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| {
                    (s.w - self.geom.vis_w).abs() <= 8 && (s.h - self.geom.vis_h).abs() <= 8
                });

            let mut proxy_started = false;
            if (was_shown || was_switching) && has_body_snap && self.anim_proxy.is_some() {
                let fresh_tab = if self.geom.tab_bar_h > 0 {
                    self.tab_bar.as_ref().and_then(|tb| tb.render_snapshot())
                } else {
                    None
                };
                if let (Some(body_snap), Some(proxy)) = (
                    self.site_snapshots.get(body_idx).and_then(|s| s.as_ref()),
                    &mut self.anim_proxy,
                ) {
                    proxy_started =
                        proxy.begin_switch(body_snap, fresh_tab, &self.geom, self.mon.top);
                }
            } else if let Some(proxy) = &mut self.anim_proxy {
                proxy.stop();
            }

            if proxy_started {
                wait_vsync();
            }

            if let Some(h) = old_hwnd.filter(|&h| is_valid_window(h)) {
                hide_edge_window(h);
            }
            self.refresh_monitor_geometry();
            let needs_spawn = self
                .site_hwnds
                .get(idx)
                .and_then(|&h| h)
                .is_none_or(|h| !is_valid_window(h));
            if needs_spawn {
                self.uninstall_keyboard_hook();
            }
            if let Some(new_hwnd) = self.ensure_site_window(idx) {
                let insets = self.current_insets();
                let proxy_active = self.anim_proxy.as_ref().is_some_and(|p| p.is_active());
                if proxy_active {
                    let proxy_hwnd = self.anim_proxy.as_ref().map(|p| p.hwnd());
                    if let Some(proxy_h) = proxy_hwnd {
                        if let Some(tb) = &mut self.tab_bar {
                            tb.position_behind(proxy_h, &self.geom, self.mon.top);
                        }
                    }
                    show_edge_notopmost(new_hwnd, &self.geom, self.mon.top, insets, true);
                    self.focus_shown_edge(new_hwnd);
                    self.current_top_y = self.mon.top;
                    self.anim_progress = 1.0;
                    self.panel_state = PanelState::Switching {
                        start: Instant::now(),
                        duration_ms: if has_target_snap { 140 } else { 70 },
                    };
                } else {
                    if let Some(tb) = &mut self.tab_bar {
                        tb.update_data(
                            &self.cfg.sites,
                            idx,
                            self.pinned,
                            self.mon.dpi,
                            self.cfg.theme,
                        );
                        tb.position(&self.geom, self.mon.top, true);
                        tb.bring_to_top();
                    }
                    show_edge_notopmost(new_hwnd, &self.geom, self.mon.top, insets, true);
                    self.focus_shown_edge(new_hwnd);
                    if let Some(tb) = &self.tab_bar {
                        tb.bring_to_top();
                    }
                    if self.should_auto_focus_active_site() {
                        focus::focus_webpage_input_async(
                            new_hwnd,
                            self.mon.top + self.geom.tab_bar_h,
                        );
                    }
                    self.current_top_y = self.mon.top;
                    self.mark_shown_cursor_state();
                    self.panel_state = PanelState::Shown;
                    self.away_since = None;
                    self.sync_keyboard_hook();
                }
            } else {
                self.finish_hide_cleanup();
            }
        } else {
            if let Some(tb) = &mut self.tab_bar {
                tb.update_data(
                    &self.cfg.sites,
                    idx,
                    self.pinned,
                    self.mon.dpi,
                    self.cfg.theme,
                );
            }
            if show_if_hidden {
                self.start_slide_in(true, true);
            }
        }
    }

    fn switch_site_webview(&mut self, idx: usize, show_if_hidden: bool) {
        self.active_site = idx;
        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                idx,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
            let loading = self
                .host
                .as_ref()
                .is_some_and(|h| h.active_site_loading());
            tb.set_loading(loading);
            tb.paint_now();
        }
        let shown = matches!(
            self.panel_state,
            PanelState::Shown | PanelState::Showing { .. } | PanelState::Switching { .. }
        );
        if shown {
            let overlay_state = matches!(
                self.panel_state,
                PanelState::Shown | PanelState::Switching { .. }
            );
            let mut overlay_started = false;
            if overlay_state && self.anim_proxy.is_some() {
                let web_x = self.geom.vis_x;
                let web_y = self.mon.top + self.geom.tab_bar_h;
                let web_w = self.geom.vis_w;
                let web_h = self.geom.web_h;
                if let Some(snap) = capture_screen_rect(web_x, web_y, web_w, web_h) {
                    if let Some(proxy) = &mut self.anim_proxy {
                        overlay_started =
                            proxy.begin_rect_overlay(&snap, web_x, web_y, web_w, web_h);
                    }
                }
            }
            if !overlay_started {
                if let Some(proxy) = &mut self.anim_proxy {
                    if proxy.is_active() {
                        proxy.stop();
                    }
                }
            }
            // 先更新 active 再同步站点：目标站点可能不在预加载窗口内，需要立刻懒加载（避免白屏）。
            if let Some(host) = &mut self.host {
                host.set_active(idx);
            }
            self.sync_web_sites();
            if self.anim_proxy.as_ref().is_some_and(|p| p.is_active()) {
                let duration_ms = if self.cfg.anim_duration_ms == 0 {
                    WEBVIEW_SWITCH_NO_ANIM_HOLD_MS
                } else {
                    WEBVIEW_SWITCH_HOLD_MS + WEBVIEW_SWITCH_FADE_MS
                };
                self.panel_state = PanelState::Switching {
                    start: Instant::now(),
                    duration_ms: duration_ms as u32,
                };
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
                self.edge_focused_since = None;
                self.focus_lost_since = None;
                self.away_since = None;
            } else {
                if self.should_auto_focus_active_site() {
                    if let Some(host) = &mut self.host {
                        host.focus_active_input();
                    }
                } else if let Some(host) = &mut self.host {
                    host.blur_active_input();
                }
                self.edge_focused_since = None;
                self.focus_lost_since = None;
                self.away_since = None;
                self.mark_shown_cursor_state();
                self.sync_keyboard_hook();
            }
        } else {
            self.sync_web_sites();
            if show_if_hidden {
                self.start_slide_in(true, true);
            }
        }
    }

    fn refresh_current_site(&mut self) {
        if self.webview_mode() {
            if let Some(host) = &mut self.host {
                host.reload_active();
            }
            return;
        }
        if let Some(Some(hwnd)) = self.site_hwnds.get(self.active_site).copied() {
            if is_valid_window(hwnd) {
                refresh_edge_window(hwnd);
                return;
            }
            self.site_hwnds[self.active_site] = None;
        }
        self.ensure_site_window(self.active_site);
    }

    fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        self.away_since = None;
        self.focus_lost_since = None;
        if !self.pinned && matches!(self.panel_state, PanelState::Shown) {
            if let Some(hwnd) = self.active_panel_hwnd() {
                let fg = unsafe { GetForegroundWindow() };
                if fg.is_null() || !self.is_panel_fg(fg, hwnd) {
                    self.focus_lost_since = Some(Instant::now());
                }
            }
        }
        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                self.active_site,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
        }
        if matches!(self.panel_state, PanelState::Shown) {
            if let Some(panel_hwnd) = self.active_panel_hwnd() {
                let fg = unsafe { GetForegroundWindow() };
                let focused = !fg.is_null() && self.is_panel_fg(fg, panel_hwnd);
                set_edge_topmost(panel_hwnd, self.pinned && !focused);
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
            }
        }
    }

    fn toggle_theme(&mut self) {
        self.close_tab_switcher();
        self.cfg.theme_pref = match self.cfg.theme_pref {
            ThemePref::Light => ThemePref::Dark,
            ThemePref::Dark => ThemePref::System,
            ThemePref::System => ThemePref::Light,
        };
        self.cfg.theme = self.cfg.theme_pref.resolve();
        update_ini_key(
            &self.cfg_path,
            "Appearance",
            "Theme",
            format_theme_pref(self.cfg.theme_pref),
        );
        self.apply_theme_runtime();
        if let Some(tb) = &mut self.tab_bar {
            let hint = match self.cfg.theme_pref {
                ThemePref::Light => "主题：浅色",
                ThemePref::Dark => "主题：深色",
                ThemePref::System => "主题：跟随系统",
            };
            tb.show_status_hint(hint);
        }
    }

    fn sync_system_theme_if_needed(&mut self) {
        if self.cfg.theme_pref != ThemePref::System {
            return;
        }
        let resolved = detect_windows_theme();
        if resolved != self.cfg.theme {
            self.cfg.theme = resolved;
            self.apply_theme_runtime();
        }
    }

    /// 把 `self.cfg.theme` 同步到所有已存在的界面元素（顶栏、切站浮层、Edge 窗口、WebView2 宿主）。
    fn apply_theme_runtime(&mut self) {
        for slot in &mut self.site_snapshots {
            *slot = None;
        }
        for hwnd in self.site_hwnds.iter().flatten().copied() {
            apply_edge_window_theme(hwnd, self.cfg.theme);
        }
        if let Some(host) = &mut self.host {
            host.set_theme(self.cfg.theme);
        }
        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                self.active_site,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
            tb.paint_now();
        }
        if let Some(switcher) = &mut self.tab_switcher {
            switcher.set_theme(self.cfg.theme);
        }
    }

    fn reload_config(&mut self) {
        if self.cfg.host_type == HostType::WebView2 || self.webview_mode() {
            self.reload_config_webview();
            return;
        }
        self.close_tab_switcher();
        let new_cfg = load_or_create_config(&self.cfg_path);
        let new_urls: Vec<String> = new_cfg.sites.iter().map(|s| s.url.clone()).collect();
        let mut new_hwnds: Vec<Option<HWND>> = vec![None; new_urls.len()];
        let mut new_snapshots: Vec<Option<SiteSnapshot>> =
            (0..new_urls.len()).map(|_| None).collect();

        // Preserve still-valid Edge windows whose URL remained in config; close removed/changed ones.
        for (old_idx, old_url) in self.site_urls.iter().enumerate() {
            if let Some(hwnd) = self.site_hwnds.get(old_idx).and_then(|&h| h) {
                if let Some(new_idx) = new_urls
                    .iter()
                    .enumerate()
                    .find(|(ni, nu)| *nu == old_url && new_hwnds[*ni].is_none())
                    .map(|(ni, _)| ni)
                {
                    new_hwnds[new_idx] = Some(hwnd);
                    new_snapshots[new_idx] =
                        self.site_snapshots.get_mut(old_idx).and_then(|s| s.take());
                } else {
                    close_edge_window(hwnd);
                }
            }
        }

        self.cfg = new_cfg;
        self.edge_exe = find_edge_exe(&self.cfg.edge_path);
        self.site_urls = new_urls;
        self.site_hwnds = new_hwnds;
        self.site_snapshots = new_snapshots;
        if self.active_site >= self.site_hwnds.len() {
            self.active_site = 0;
        }

        self.refresh_monitor_geometry();
        self.register_configured_hotkey();
        let _ = self.register_screenshot_hotkey();
        let _ = self.register_site_hotkeys();
        if let Some(host) = &self.host {
            host.set_opacity(self.cfg.opacity_pct);
            host.set_external_link_mode(self.cfg.external_link_mode);
        }

        for hwnd in self.site_hwnds.iter().flatten().copied() {
            apply_edge_window_theme(hwnd, self.cfg.theme);
        }
        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                self.active_site,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
        }

        if matches!(self.panel_state, PanelState::Shown) {
            let needs_spawn = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .is_none_or(|h| !is_valid_window(h));
            if needs_spawn {
                self.uninstall_keyboard_hook();
            }
            if let Some(hwnd) = self.ensure_site_window(self.active_site) {
                let insets = self.current_insets();
                if let Some(tb) = &mut self.tab_bar {
                    tb.position(&self.geom, self.mon.top, true);
                    tb.bring_to_top();
                }
                let tb_hwnd = self.visible_tabbar_hwnd();
                let fg = unsafe { GetForegroundWindow() };
                if !fg.is_null() && is_owned_by_edge(fg, hwnd) {
                    show_edge_notopmost(hwnd, &self.geom, self.mon.top, insets, true);
                } else {
                    position_edge_window(
                        hwnd,
                        &self.geom,
                        self.mon.top,
                        insets,
                        false,
                        true,
                        tb_hwnd,
                    );
                }
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
                self.sync_keyboard_hook();
            } else {
                self.finish_hide_cleanup();
            }
        } else if self.cfg.preload_default_site && !self.site_hwnds.is_empty() {
            let _ = self.ensure_site_window(self.active_site);
        }
    }

    fn reload_config_webview(&mut self) {
        self.close_tab_switcher();
        let new_cfg = load_or_create_config(&self.cfg_path);
        let new_urls: Vec<String> = new_cfg.sites.iter().map(|s| s.url.clone()).collect();
        self.cfg = new_cfg;
        self.site_urls = new_urls;
        self.site_hwnds = vec![None; self.site_urls.len()];
        self.site_snapshots = (0..self.site_urls.len()).map(|_| None).collect();
        if self.active_site >= self.cfg.sites.len() {
            self.active_site = 0;
        }
        if self.cfg.host_type != HostType::WebView2 {
            // 配置改回 HostType=edge：立即切回旧宿主。
            self.register_configured_hotkey();
            let _ = self.register_screenshot_hotkey();
            let _ = self.register_site_hotkeys();
            self.fallback_to_edge_host();
            return;
        }
        self.refresh_monitor_geometry();
        self.register_configured_hotkey();
        let _ = self.register_screenshot_hotkey();
        let _ = self.register_site_hotkeys();
        self.sync_web_sites();
        if let Some(host) = &mut self.host {
            host.set_download_dir(&self.cfg.download_dir);
            host.set_opacity(self.cfg.opacity_pct);
            host.set_theme(self.cfg.theme);
            host.set_external_link_mode(self.cfg.external_link_mode);
        }
        let shown = matches!(self.panel_state, PanelState::Shown);
        if let Some(tb) = &mut self.tab_bar {
            tb.update_data(
                &self.cfg.sites,
                self.active_site,
                self.pinned,
                self.mon.dpi,
                self.cfg.theme,
            );
            tb.position(&self.geom, self.mon.top, shown);
        }
        if shown {
            if let Some(host) = &mut self.host {
                host.set_geometry(&self.geom, self.mon.top);
            }
            self.sync_keyboard_hook();
        }
    }

    fn poll(&mut self) {
        if let Some(host) = &self.host {
            host.poll_scripts();
        }
        if TAB_SWITCHER_OPEN.load(Ordering::Relaxed) {
            self.focus_lost_since = None;
            self.away_since = None;
            return;
        }
        let mut pt: POINT = unsafe { std::mem::zeroed() };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return;
        }

        match self.panel_state {
            PanelState::Hidden => {
                if self.paused || self.spawning || self.modal_open || self.screenshot_active {
                    self.hot_since = None;
                    return;
                }
                let in_hot_zone = is_in_hot_zone(
                    pt,
                    &self.mon,
                    self.cfg.hot_zone_px,
                    self.cfg.hot_zone_start_pct,
                    self.cfg.hot_zone_end_pct,
                );
                if self.hot_rearm_required {
                    if in_hot_zone {
                        self.hot_since = None;
                        return;
                    }
                    self.hot_rearm_required = false;
                }
                if in_hot_zone {
                    if self.cfg.pause_on_fullscreen {
                        let ignored = self.managed_hwnds();
                        if is_fullscreen_active(&self.mon, &ignored) {
                            self.hot_since = None;
                            return;
                        }
                    }
                    let now = Instant::now();
                    let since = *self.hot_since.get_or_insert(now);
                    if now.duration_since(since).as_millis() >= self.cfg.show_delay_ms as u128 {
                        self.start_slide_in(self.should_auto_focus_active_site(), false);
                    }
                } else {
                    self.hot_since = None;
                }
            }
            PanelState::Shown => {
                let active_hwnd = if self.webview_mode() {
                    self.host.as_ref().map(|h| h.hwnd())
                } else {
                    self.site_hwnds.get(self.active_site).and_then(|&h| h)
                };
                let Some(hwnd) = active_hwnd.filter(|&h| is_window_showing(h)) else {
                    if self.active_site < self.site_hwnds.len() {
                        if let Some(old) = self.site_hwnds[self.active_site] {
                            if !is_valid_window(old) {
                                self.site_hwnds[self.active_site] = None;
                            }
                        }
                    }
                    self.finish_hide_cleanup();
                    return;
                };

                let fg = unsafe { GetForegroundWindow() };
                let edge_focused = !fg.is_null() && self.is_panel_fg(fg, hwnd);
                if !edge_focused {
                    self.edge_focused_since = None;
                }
                if edge_focused {
                    let now = Instant::now();
                    let since = *self.edge_focused_since.get_or_insert(now);
                    // Electron custom-titlebar apps can briefly bounce focus back and forth
                    // while the panel is opening. Only a stable handoff enables focus-loss hide.
                    if !self.focus_acquired_since_show
                        && now.duration_since(since).as_millis() >= FOCUS_STABLE_MS
                    {
                        self.focus_acquired_since_show = true;
                        if !self.webview_mode() {
                            set_edge_topmost(hwnd, false);
                        }
                    }
                    self.focus_lost_since = None;
                } else if !self.modal_open
                    && self.active_drag.is_none()
                    && self.tab_reorder.is_none()
                    && !is_left_mouse_down()
                {
                    if self.cfg.pause_on_fullscreen
                        && is_fullscreen_active(&self.mon, &self.managed_hwnds())
                    {
                        self.hide_panel_immediately();
                        return;
                    }
                    if self.focus_acquired_since_show {
                        self.focus_lost_since.get_or_insert_with(Instant::now);
                    } else {
                        self.focus_lost_since = None;
                    }
                    if !self.pinned
                        && self.focus_acquired_since_show
                        && focus_loss_timeout_reached(
                            self.focus_lost_since,
                            Instant::now(),
                            self.cfg.hide_delay_ms,
                        )
                    {
                        self.start_slide_out_from_focus_loss();
                        return;
                    }
                }

                if !self.webview_mode() && !self.modal_open && self.geom.tab_bar_h > 0 {
                    if let Some(tb) = &self.tab_bar {
                        if !is_window_above(tb.hwnd(), hwnd) {
                            tb.bring_to_top();
                        }
                    }
                }

                // Live-sync TopBar & persist if user directly drags Edge's own window borders.
                if !self.webview_mode() && self.active_drag.is_none() && self.width_anim.is_none() {
                    if let Some((rx, _web_top, rw, rh)) = read_edge_visible_rect(
                        hwnd,
                        self.current_insets(),
                        self.geom.titlebar_crop_px,
                    ) {
                        let size_or_pos_changed = (rx - self.geom.vis_x).abs() > 2
                            || (rw - self.geom.vis_w).abs() > 2
                            || (rh - self.geom.web_h).abs() > 2;
                        if size_or_pos_changed && rw >= 300 && rh >= 160 {
                            let mon_w = self.mon.width().max(1);
                            self.geom.vis_x = rx;
                            self.geom.vis_w = rw;
                            self.geom.web_h = rh;
                            self.geom.vis_h = rh + self.geom.tab_bar_h;
                            self.geom.width_pct = ((rw as f32 / mon_w as f32) * 100.0)
                                .round()
                                .clamp(1.0, 100.0)
                                as i32;
                            if let Some(tb) = &mut self.tab_bar {
                                tb.position(&self.geom, self.mon.top, false);
                                tb.bring_to_top();
                            }
                            self.external_resize_dirty = true;
                        } else if self.external_resize_dirty && !is_left_mouse_down() {
                            self.external_resize_dirty = false;
                            let mon_h = self.mon.height().max(400);
                            let h_pct = (((self.geom.vis_h as f32) / (mon_h as f32)) * 100.0)
                                .round()
                                .clamp(20.0, 100.0);
                            self.cfg.height = if h_pct >= 99.0 {
                                Dimension::Full
                            } else {
                                Dimension::Percent(h_pct)
                            };
                            let h_val = format_dimension(self.cfg.height);
                            update_ini_key(&self.cfg_path, "Panel", "Height", &h_val);
                            self.apply_drag_x_w(self.geom.vis_x, self.geom.vis_w, true);
                        }
                    }
                }

                if self.host.as_ref().is_some_and(|h| h.popup_active()) {
                    self.away_since = None;
                    return;
                }

                if self.pinned
                    || self.modal_open
                    || self.active_drag.is_some()
                    || self.tab_reorder.is_some()
                    || self.width_anim.is_some()
                    || is_left_mouse_down()
                {
                    self.away_since = None;
                    return;
                }

                if is_in_panel_area(pt, &self.geom, self.cfg.bottom_tolerance_px) {
                    self.cursor_entered_panel = true;
                    self.hold_until_cursor_enter = false;
                    self.away_since = None;
                    return;
                }

                if self.hold_until_cursor_enter && !self.cursor_entered_panel {
                    if !edge_focused
                        && self.should_auto_focus_active_site()
                        && self
                            .shown_at
                            .is_some_and(|t| t.elapsed().as_millis() >= 1200)
                    {
                        self.hold_until_cursor_enter = false;
                    } else {
                        self.away_since = None;
                        return;
                    }
                }

                // When centered & narrower than screen, give grace if cursor stays in the
                // top-right trigger zone or is moving horizontally toward the centered panel.
                if !self.cursor_entered_panel {
                    let in_top_trigger_band = is_in_hot_zone(
                        pt,
                        &self.mon,
                        (self.cfg.hot_zone_px + 14).max(16),
                        self.cfg.hot_zone_start_pct,
                        self.cfg.hot_zone_end_pct,
                    );
                    let in_horizontal_transit = pt.y
                        < self.geom.vis_y + self.geom.vis_h + self.cfg.bottom_tolerance_px
                        && self
                            .shown_at
                            .is_some_and(|t| t.elapsed().as_millis() < 1200);
                    if in_top_trigger_band || in_horizontal_transit {
                        self.away_since = None;
                        return;
                    }
                }

                if !fg.is_null() {
                    let is_owned_popup = if self.webview_mode() {
                        webview_host::is_owned_popup_foreground(fg, hwnd)
                    } else {
                        fg != hwnd && self.is_panel_fg(fg, hwnd)
                    };
                    let keep_focused =
                        self.cfg.keep_open_when_focused && self.is_panel_fg(fg, hwnd);
                    if is_owned_popup || keep_focused {
                        self.away_since = None;
                        return;
                    }
                }

                let now = Instant::now();
                let since = *self.away_since.get_or_insert(now);
                if now.duration_since(since).as_millis() >= self.cfg.hide_delay_ms as u128 {
                    self.start_slide_out();
                }
            }
            PanelState::Showing { .. }
            | PanelState::Switching { .. }
            | PanelState::Hiding { .. } => {}
        }
    }

    fn sync_muted_badges(&mut self) {
        if let (Some(host), Some(tb)) = (&self.host, &mut self.tab_bar) {
            tb.set_muted_sites(&host.muted_flags());
        }
    }

    fn resolve_site_http_url(&self, idx: usize) -> Option<String> {
        let live = if self.webview_mode() {
            self.host.as_ref().and_then(|h| h.site_current_url(idx))
        } else {
            None
        };
        let url = live
            .or_else(|| self.cfg.sites.get(idx).map(|s| s.url.trim().to_string()))
            .unwrap_or_default();
        let bytes = url.as_bytes();
        let is_http = (bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"http://"))
            || (bytes.len() > 8 && bytes[..8].eq_ignore_ascii_case(b"https://"));
        if is_http {
            Some(url)
        } else {
            crate::trace(&format!("顶栏右键: 跳过无效站点 URL #{idx}: {url}"));
            None
        }
    }

    fn open_site_in_default_browser(&self, idx: usize) -> bool {
        let Some(url) = self.resolve_site_http_url(idx) else {
            return false;
        };
        unsafe {
            ShellExecuteW(
                null_mut(),
                to_wide("open").as_ptr(),
                to_wide(&url).as_ptr(),
                null_mut(),
                null_mut(),
                SW_SHOWNORMAL,
            );
        }
        crate::trace(&format!(
            "顶栏右键: 在默认浏览器打开站点 #{idx} -> {url}"
        ));
        true
    }

    fn open_config_in_editor(&self) {
        let wide_open = to_wide("open");
        let wide_path = to_wide(&self.cfg_path.to_string_lossy());
        unsafe {
            ShellExecuteW(
                self.controller_hwnd,
                wide_open.as_ptr(),
                wide_path.as_ptr(),
                null_mut(),
                null_mut(),
                SW_SHOWNORMAL,
            );
        }
    }

    fn ensure_tray_icon(&mut self, force_recreate: bool) {
        if self.controller_hwnd.is_null() {
            return;
        }
        if let Some(tray) = &mut self.tray {
            if force_recreate {
                tray.recreate();
            } else {
                tray.ensure_alive();
            }
        } else {
            self.tray = TrayIcon::create(self.controller_hwnd);
        }
    }

    fn reset_for_session_change(&mut self, refresh_monitor: bool) {
        if refresh_monitor {
            self.ensure_tray_icon(false);
        }
        if self.modal_open || self.screenshot_active {
            if refresh_monitor {
                self.refresh_monitor_geometry();
            }
            return;
        }
        self.close_tab_switcher();
        self.reset_tab_hold();
        self.cancel_width_anim();
        if let Some(host) = &self.host {
            host.close_all_popups();
        }
        TAB_SWITCHER_OPEN.store(false, Ordering::Relaxed);
        TAB_IS_HELD.store(false, Ordering::Relaxed);
        SWALLOWED_TAB_DOWN.store(false, Ordering::Relaxed);
        self.active_drag = None;
        self.tab_reorder = None;
        self.hold_until_cursor_enter = false;
        self.cursor_entered_panel = false;
        self.focus_acquired_since_show = false;
        self.edge_focused_since = None;
        self.focus_lost_since = None;
        self.away_since = None;
        self.hot_since = None;
        self.hot_rearm_required = false;
        if !self.pinned && !matches!(self.panel_state, PanelState::Hidden) {
            self.hide_panel_immediately();
        }
        if refresh_monitor {
            self.refresh_monitor_geometry();
        }
    }

    fn shutdown_cleanup(&mut self) {
        CONTROLLER_HWND.store(0, Ordering::Relaxed);
        TABBAR_HWND.store(0, Ordering::Relaxed);
        self.uninstall_keyboard_hook();
        unsafe {
            if !self.fg_hook.is_null() {
                UnhookWinEvent(self.fg_hook);
                self.fg_hook = null_mut();
            }
            if self.session_notif_registered && !self.controller_hwnd.is_null() {
                unregister_session_notification(self.controller_hwnd);
                self.session_notif_registered = false;
            }
            KillTimer(self.controller_hwnd, TIMER_POLL);
            KillTimer(self.controller_hwnd, TIMER_PRELOAD);
            KillTimer(self.controller_hwnd, TIMER_DAV);
            if self.hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, HOTKEY_ID);
                self.hotkey_registered = false;
            }
            if self.screenshot_hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, SCREENSHOT_HOTKEY_ID);
                self.screenshot_hotkey_registered = false;
            }
        }
        self.unregister_site_hotkeys();
        self.tray.take();
        self.anim_proxy.take();
        self.tab_switcher.take();
        self.site_snapshots.clear();
        self.host.take();
        self.tab_bar.take();
        for slot in &mut self.site_hwnds {
            if let Some(hwnd) = slot.take() {
                close_edge_window(hwnd);
            }
        }
    }
}

unsafe extern "system" fn controller_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        let state_ptr = cs.lpCreateParams as *mut AppState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        (*state_ptr).controller_hwnd = hwnd;
        return 0;
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    let taskbar_created = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created {
        state.ensure_tray_icon(true);
        return 0;
    }

    match msg {
        WM_TIMER => {
            match wparam {
                TIMER_POLL => state.poll(),
                TIMER_DAV => {
                    if state.tray.is_none() {
                        state.ensure_tray_icon(false);
                    }
                    if let Some(message) = dav_sync::tick() {
                        if let Some(tray) = &state.tray {
                            tray.show_balloon("TopPeek · 脚本同步", &message);
                        }
                    }
                }
                TIMER_PRELOAD => {
                    KillTimer(hwnd, TIMER_PRELOAD);
                    if state.cfg.preload_default_site && !state.cfg.sites.is_empty() {
                        if state.cfg.host_type == HostType::WebView2 {
                            if state.ensure_web_host() {
                                state.sync_web_sites();
                            }
                        } else {
                            let _ = state.ensure_site_window(state.active_site);
                        }
                    }
                }
                TIMER_TAB_HOLD => {
                    KillTimer(hwnd, TIMER_TAB_HOLD);
                    if TAB_IS_HELD.load(Ordering::Relaxed) {
                        state.open_tab_switcher(TAB_FORWARD.load(Ordering::Relaxed));
                    }
                }
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            match wparam as i32 {
                HOTKEY_ID => state.toggle_panel(),
                SCREENSHOT_HOTKEY_ID => state.trigger_screenshot_to_ai(),
                id if id >= SITE_HOTKEY_ID_BASE => {
                    state.toggle_or_switch_site_by_hotkey((id - SITE_HOTKEY_ID_BASE) as usize);
                }
                _ => {}
            }
            0
        }
        WM_APP_TRAY => {
            let mouse_msg = (lparam & 0xFFFF) as u32;
            if mouse_msg == WM_LBUTTONUP {
                state.toggle_panel();
            } else if mouse_msg == WM_RBUTTONUP && !state.modal_open {
                let prev_modal = state.modal_open;
                state.modal_open = true;
                let cmd = state.tray.as_ref().and_then(|tray| {
                    tray.show_context_menu(
                        &state.cfg,
                        state.active_site,
                        state.pinned,
                        state.paused,
                        state.geom.width_pct,
                        state.mon.dpi,
                    )
                });
                state.modal_open = prev_modal;
                state.away_since = None;
                if let Some(cmd_id) = cmd {
                    PostMessageW(hwnd, WM_COMMAND, cmd_id, 0);
                }
            }
            0
        }
        WM_COMMAND => {
            let cmd_id = wparam & 0xFFFF;
            match cmd_id {
                ID_TOGGLE => state.toggle_panel(),
                ID_REFRESH => state.refresh_current_site(),
                ID_PIN => state.toggle_pin(),
                ID_PAUSE => {
                    state.paused = !state.paused;
                    state.hot_since = None;
                }
                ID_SETTINGS => state.open_settings_dialog(),
                tray::ID_CHECK_UPDATE => updater::check_for_updates_async(),
                ID_EDIT_HOTZONE => state.open_hotzone_editor(),
                ID_TOGGLE_THEME => state.toggle_theme(),
                ID_OPEN_CONFIG => state.open_config_in_editor(),
                ID_RELOAD_CONFIG => state.reload_config(),
                ID_WIDTH_24 => state.set_width_pct(24, true),
                ID_WIDTH_35 => state.set_width_pct(35, true),
                ID_WIDTH_50 => state.set_width_pct(50, true),
                ID_WIDTH_60 => state.set_width_pct(60, true),
                ID_WIDTH_75 => state.set_width_pct(75, true),
                ID_WIDTH_100 => state.set_width_pct(100, true),
                ID_POS_RIGHT => state.set_pos_x(HorizontalPos::Right),
                ID_POS_CENTER => state.set_pos_x(HorizontalPos::Center),
                ID_POS_LEFT => state.set_pos_x(HorizontalPos::Left),
                ID_RESTART => {
                    RESTART_REQUESTED.store(true, Ordering::Relaxed);
                    DestroyWindow(hwnd);
                }
                ID_EXIT => {
                    DestroyWindow(hwnd);
                }
                id if id >= ID_SITE_BASE => {
                    let idx = id - ID_SITE_BASE;
                    state.switch_site(idx, true);
                }
                _ => {}
            }
            0
        }
        WM_TAB_SWITCH_SITE => {
            state.switch_site(wparam, false);
            0
        }
        WM_TAB_REFRESH => {
            state.refresh_current_site();
            0
        }
        WM_TAB_TOGGLE_PIN => {
            state.toggle_pin();
            0
        }
        WM_TAB_HIDE_NOW => {
            state.pinned = false;
            if let Some(tb) = &mut state.tab_bar {
                tb.update_data(
                    &state.cfg.sites,
                    state.active_site,
                    false,
                    state.mon.dpi,
                    state.cfg.theme,
                );
            }
            state.start_slide_out();
            0
        }
        WM_TAB_NARROW => {
            state.adjust_width_by_pct(-6);
            0
        }
        WM_TAB_WIDEN => {
            state.adjust_width_by_pct(6);
            0
        }
        WM_TAB_OPEN_SETTINGS => {
            state.open_settings_dialog();
            0
        }
        WM_TAB_BEGIN_DRAG => {
            state.begin_tab_drag(wparam as u8);
            0
        }
        WM_TAB_BEGIN_REORDER => {
            state.begin_tab_reorder(wparam);
            0
        }
        WM_TAB_CONTEXT_MENU => {
            let site_idx = if wparam == 0 { None } else { Some(wparam - 1) };
            state.show_tabbar_context_menu(site_idx);
            0
        }
        WM_TAB_OVERFLOW_MENU => {
            state.show_tabbar_overflow_menu(wparam);
            0
        }
        WM_TAB_ADJUST_WIDTH => {
            let step = wparam as isize as i32;
            state.adjust_width_by_pct(step);
            0
        }
        WM_TAB_ADJUST_OPACITY => {
            let step = wparam as isize as i32;
            let next = (state.cfg.opacity_pct as i32 + step).clamp(30, 100) as u8;
            if next != state.cfg.opacity_pct {
                state.cfg.opacity_pct = next;
                update_ini_key(
                    &state.cfg_path,
                    "Appearance",
                    "OpacityPct",
                    &next.to_string(),
                );
                if let Some(host) = &state.host {
                    host.set_opacity(next);
                }
            }
            if let Some(tb) = &mut state.tab_bar {
                tb.show_opacity_hint(next);
            }
            0
        }
        WM_APP_HOST_ENV_FAILED => {
            let detail = state
                .host
                .as_ref()
                .and_then(|h| h.env_failure_text())
                .unwrap_or_default();
            trace(&format!("WebView2: 环境不可用，回退旧 Edge 宿主: {detail}"));
            if let Some(tray) = &state.tray {
                tray.show_balloon(
                    "TopPeek",
                    "WebView2 运行时不可用或初始化失败，已回退到 Edge 模式。\n可安装 Microsoft Edge WebView2 Runtime 后重试，或在 config.ini 保留 HostType=edge。",
                );
            }
            if state.cfg.host_type == HostType::WebView2 {
                state.fallback_to_edge_host();
            }
            0
        }
        WM_APP_HOST_TAB => {
            state.cycle_site(true);
            0
        }
        WM_APP_HOST_ESC => {
            state.pinned = false;
            if let Some(tb) = &mut state.tab_bar {
                tb.update_data(
                    &state.cfg.sites,
                    state.active_site,
                    false,
                    state.mon.dpi,
                    state.cfg.theme,
                );
            }
            state.start_slide_out();
            0
        }
        WM_APP_HOST_DPI => {
            if matches!(state.panel_state, PanelState::Hidden) {
                state.refresh_monitor_geometry();
            } else {
                state.apply_layout_live();
            }
            0
        }
        WM_APP_HOST_FAVICON => {
            if let Some(tb) = &mut state.tab_bar {
                tb.update_data(
                    &state.cfg.sites,
                    state.active_site,
                    state.pinned,
                    state.mon.dpi,
                    state.cfg.theme,
                );
                tb.paint_now();
            }
            if let Some(switcher) = &state.tab_switcher {
                if switcher.is_visible() {
                    switcher.refresh();
                }
            }
            0
        }
        WM_APP_HOST_SCREENSHOT_FALLBACK => {
            if let Some(tray) = &state.tray {
                tray.show_balloon(
                    "TopPeek",
                    "未能自动注入图片，截图已复制到剪贴板，请按 Ctrl+V 粘贴",
                );
            }
            0
        }
        WM_APP_HOST_TEXT_FALLBACK => {
            if let Some(tray) = &state.tray {
                tray.show_balloon(
                    "TopPeek",
                    "未能自动发送到页面，文字已复制到剪贴板，请按 Ctrl+V 粘贴",
                );
            }
            0
        }
        WM_APP_HOST_ZOOM => {
            if let Some((url, pct)) = state.host.as_ref().and_then(|h| h.take_zoom_event()) {
                if pct == 100 {
                    state.cfg.site_zoom.remove(&url);
                } else {
                    state.cfg.site_zoom.insert(url, pct);
                }
                let _ = save_ini_site_zoom(&state.cfg_path, &state.cfg.site_zoom);
                if let Some(tb) = &mut state.tab_bar {
                    tb.set_site_zooms(&state.cfg.site_zoom);
                    tb.show_status_hint(&format!("缩放 {pct}%"));
                }
            }
            0
        }
        WM_APP_HOST_LOADING => {
            let loading = state
                .host
                .as_ref()
                .is_some_and(|h| h.active_site_loading());
            if let Some(tb) = &mut state.tab_bar {
                tb.set_loading(loading);
            }
            0
        }
        WM_APP_TAB_HOLD_DOWN => {
            TAB_FORWARD.store(wparam != 0, Ordering::Relaxed);
            if TAB_IS_HELD.load(Ordering::Relaxed) {
                SetTimer(hwnd, TIMER_TAB_HOLD, TAB_HOLD_DELAY_MS, None);
            }
            0
        }
        WM_APP_TAB_HOLD_UP => {
            state.finish_tab_hold(wparam != 0);
            0
        }
        WM_APP_SWITCHER_NAV => {
            state.move_tab_switcher_selection(wparam);
            0
        }
        WM_APP_SWITCHER_CANCEL => {
            state.cancel_tab_switcher();
            0
        }
        WM_SWITCHER_PICK => {
            state.confirm_tab_switcher_index(wparam);
            0
        }
        WM_APP_FOREGROUND_CHANGED => {
            if !state.modal_open
                && !TAB_SWITCHER_OPEN.load(Ordering::Relaxed)
                && !matches!(state.panel_state, PanelState::Hidden)
            {
                let fg_hwnd = wparam as HWND;
                if let Some(panel_hwnd) = state.active_panel_hwnd() {
                    if !fg_hwnd.is_null() && state.is_panel_fg(fg_hwnd, panel_hwnd) {
                        state.edge_focused_since.get_or_insert_with(Instant::now);
                        state.focus_lost_since = None;
                        if state.anim_proxy.as_ref().is_some_and(|p| p.is_active()) {
                            if let Some(proxy) = &state.anim_proxy {
                                proxy.bring_to_top();
                                let ph = proxy.hwnd();
                                if let Some(tb) = &mut state.tab_bar {
                                    tb.position_behind(ph, &state.geom, state.mon.top);
                                }
                            }
                        } else if let Some(tb) = &state.tab_bar {
                            tb.bring_to_top();
                        }
                    } else {
                        state.edge_focused_since = None;
                        if !fg_hwnd.is_null()
                            && state
                                .shown_at
                                .is_some_and(|t| t.elapsed().as_millis() >= 400)
                        {
                            state.hold_until_cursor_enter = false;
                        }
                        if state.cfg.pause_on_fullscreen
                            && is_fullscreen_active(&state.mon, &state.managed_hwnds())
                        {
                            state.hide_panel_immediately();
                        } else if !state.host.as_ref().is_some_and(|h| h.popup_active()) {
                            if !state.pinned
                                && state.focus_acquired_since_show
                                && state.active_drag.is_none()
                                && state.tab_reorder.is_none()
                                && !is_left_mouse_down()
                                && matches!(
                                    state.panel_state,
                                    PanelState::Shown
                                        | PanelState::Showing { .. }
                                        | PanelState::Switching { .. }
                                )
                            {
                                state.focus_lost_since.get_or_insert(Instant::now());
                            }
                            if state.pinned && matches!(state.panel_state, PanelState::Shown) {
                                set_edge_topmost(panel_hwnd, true);
                                if let Some(tb) = &state.tab_bar {
                                    tb.bring_to_top();
                                }
                            }
                        }
                    }
                }
            }
            0
        }
        WM_DISPLAYCHANGE => {
            state.close_tab_switcher();
            if matches!(state.panel_state, PanelState::Hidden) {
                state.refresh_monitor_geometry();
            } else {
                state.apply_layout_live();
            }
            0
        }
        WM_SETTINGCHANGE => {
            state.sync_system_theme_if_needed();
            0
        }
        WM_WTSSESSION_CHANGE => {
            match wparam {
                WTS_SESSION_LOCK | WTS_SESSION_LOGOFF | WTS_CONSOLE_DISCONNECT
                | WTS_REMOTE_DISCONNECT => state.reset_for_session_change(false),
                WTS_SESSION_UNLOCK | WTS_SESSION_LOGON | WTS_CONSOLE_CONNECT
                | WTS_REMOTE_CONNECT => state.reset_for_session_change(true),
                _ => {}
            }
            0
        }
        WM_POWERBROADCAST => {
            match wparam {
                PBT_APMSUSPEND => state.reset_for_session_change(false),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                    state.reset_for_session_change(true)
                }
                _ => {}
            }
            1
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                state.shutdown_cleanup();
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            state.shutdown_cleanup();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn focus_loss_waits_for_hide_delay() {
        let started = Instant::now();
        assert!(!focus_loss_timeout_reached(
            Some(started),
            started + Duration::from_millis(299),
            300
        ));
        assert!(focus_loss_timeout_reached(
            Some(started),
            started + Duration::from_millis(300),
            300
        ));
        assert!(!focus_loss_timeout_reached(
            None,
            started + Duration::from_millis(300),
            300
        ));
    }
}

fn main() {
    let com = init_com_apartment();
    unsafe {
        run_app();
    }
    if matches!(com, ComInit::Initialized) {
        // 与 init_com_apartment() 的 CoInitializeEx(Ok) 成对调用。
        unsafe { CoUninitialize() };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComInit {
    Initialized,
    AlreadyMta,
    Failed,
}

fn init_com_apartment() -> ComInit {
    // WebView2 与 shell 对话框都按 STA 使用；放在最开头，早于任何窗口/托盘调用。
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if hr.is_ok() {
            ComInit::Initialized
        } else if hr == RPC_E_CHANGED_MODE {
            trace("COM: 当前线程已以非 STA 模式初始化（RPC_E_CHANGED_MODE），跳过 CoInitializeEx");
            ComInit::AlreadyMta
        } else {
            trace(&format!(
                "COM: CoInitializeEx(APARTMENTTHREADED) 失败: 0x{:08X} {}",
                hr.0 as u32,
                windows::core::Error::from(hr).message()
            ));
            ComInit::Failed
        }
    }
}

/// 轻量日志：GUI 子系统没有控制台，写到 %LOCALAPPDATA%\\TopPeek\\TopPeek.log。
fn bool_ini(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}

fn trace(msg: &str) {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("TopPeek"));
    if let Some(dir) = dir {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("TopPeek.log"))
        {
            use std::io::Write;
            let _ = writeln!(file, "{msg}");
        }
    }
}

unsafe fn run_app() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_WIN95_CLASSES,
    };
    InitCommonControlsEx(&icc);

    let mut gdip_token: usize = 0;
    let gdip_input = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: 0,
        SuppressExternalCodecs: 0,
    };
    GdiplusStartup(&mut gdip_token, &gdip_input, null_mut());

    let mutex_name = to_wide("Local\\TopHoverPanel_SingleInstance_v1");
    let mutex = CreateMutexW(null_mut(), 0, mutex_name.as_ptr());
    if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
        CloseHandle(mutex);
        return;
    }

    let cfg_path = config_path();
    let cfg = load_or_create_config(&cfg_path);

    TASKBAR_CREATED_MSG.store(
        RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr()),
        Ordering::Relaxed,
    );

    let hinst = GetModuleHandleW(null_mut());
    let class_name = to_wide("TopHoverPanelController");

    let mut wc: WNDCLASSEXW = std::mem::zeroed();
    wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(controller_wnd_proc);
    wc.hInstance = hinst;
    wc.lpszClassName = class_name.as_ptr();
    RegisterClassExW(&wc);

    let state = Box::new(AppState::new(null_mut(), cfg_path, cfg));
    let state_ptr = Box::into_raw(state);

    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        to_wide("TopPeek").as_ptr(),
        0,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        hinst,
        state_ptr as *mut _,
    );

    if hwnd.is_null() {
        drop(Box::from_raw(state_ptr));
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
        return;
    }

    {
        CONTROLLER_HWND.store(hwnd as isize, Ordering::Relaxed);
        let state_ref = &mut *state_ptr;
        state_ref.tray = TrayIcon::create(hwnd);
        state_ref.anim_proxy = AnimProxy::create();
        let host_hwnd = if state_ref.cfg.host_type == HostType::WebView2 {
            if state_ref.ensure_web_host() {
                state_ref.host.as_ref().map(|h| h.hwnd())
            } else {
                // 宿主窗口创建失败：本次会话直接回退旧 Edge 宿主。
                state_ref.cfg.host_type = HostType::Edge;
                state_ref.edge_exe = find_edge_exe(&state_ref.cfg.edge_path);
                None
            }
        } else {
            None
        };
        state_ref.tab_bar = if let Some(host_hwnd) = host_hwnd {
            TabBar::create_child(
                host_hwnd,
                hwnd,
                &state_ref.cfg.sites,
                state_ref.mon.dpi,
                state_ref.cfg.theme,
            )
        } else {
            TabBar::create(
                hwnd,
                &state_ref.cfg.sites,
                state_ref.mon.dpi,
                state_ref.cfg.theme,
            )
        };
        state_ref.tab_switcher = TabSwitcher::create(hwnd);
        if let Some(tb) = &mut state_ref.tab_bar {
            TABBAR_HWND.store(tb.hwnd() as isize, Ordering::Relaxed);
            tb.set_site_zooms(&state_ref.cfg.site_zoom);
            tb.update_data(
                &state_ref.cfg.sites,
                0,
                false,
                state_ref.mon.dpi,
                state_ref.cfg.theme,
            );
        }
        state_ref.register_configured_hotkey();
        state_ref.session_notif_registered = register_session_notification(hwnd);
        let _ = state_ref.register_screenshot_hotkey();
        let _ = state_ref.register_site_hotkeys();
        state_ref.fg_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        SetTimer(hwnd, TIMER_POLL, POLL_INTERVAL_MS, None);
        SetTimer(hwnd, TIMER_DAV, 3000, None);
        if state_ref.cfg.preload_default_site && !state_ref.cfg.sites.is_empty() {
            SetTimer(hwnd, TIMER_PRELOAD, 150, None);
        }
    }

    let mut msg: MSG = std::mem::zeroed();
    'main_loop: loop {
        let state_ref = &mut *state_ptr;
        if state_ref.is_animating()
            || state_ref.active_drag.is_some()
            || state_ref.tab_reorder.is_some()
        {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'main_loop;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if state_ref.is_animating() {
                if !matches!(
                    state_ref.panel_state,
                    PanelState::Hidden | PanelState::Shown
                ) {
                    state_ref.step_animation();
                }
                if state_ref.width_anim.is_some() {
                    state_ref.step_width_animation();
                }
            }
            if state_ref.active_drag.is_some() {
                state_ref.step_drag();
            }
            if state_ref.tab_reorder.is_some() {
                state_ref.step_tab_reorder();
            }
            if state_ref.is_animating()
                || state_ref.active_drag.is_some()
                || state_ref.tab_reorder.is_some()
            {
                wait_vsync();
            }
        } else {
            let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
            if ret <= 0 {
                break 'main_loop;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    drop(Box::from_raw(state_ptr));
    if gdip_token != 0 {
        GdiplusShutdown(gdip_token);
    }
    if !mutex.is_null() {
        CloseHandle(mutex);
    }
    if RESTART_REQUESTED.load(Ordering::Relaxed) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }
}

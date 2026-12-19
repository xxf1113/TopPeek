#![windows_subsystem = "windows"]

mod animator;
mod config;
mod dialog;
mod edge;
mod focus;
mod hotzone_editor;
mod monitor;
mod settings_dialog;
mod tab_switcher;
mod tabbar;
mod tray;

use animator::{
    animation_progress, capture_screen_rect, slide_distance, wake_threshold, AnimProxy,
    SiteSnapshot,
};
use config::{
    config_path, format_dimension, format_horizontal_pos, format_pct_value, format_theme,
    load_or_create_config, normalize_hot_zone, save_ini_sites, update_ini_key, Config, Dimension,
    HorizontalPos, HotkeySpec, SiteEntry, Theme, WindowMode,
};
use edge::{
    activate_edge_window, apply_edge_window_theme, close_edge_window, find_edge_exe,
    hide_edge_window, is_edge_popup_window, is_owned_by_edge, is_valid_window, is_window_above,
    is_window_showing, measure_frame_insets, measure_tabs_crop, move_panel_pair_fast,
    position_edge_window, prepare_panel_window, read_edge_visible_rect, refresh_edge_window,
    resize_edge_no_zorder, restore_foreground_if_owned, set_edge_topmost, show_edge_notopmost,
    spawn_and_find_app_window, spawn_and_find_tabs_window, wait_vsync, ClipHost, FrameInsets,
};
use monitor::{
    compute_geometry, ease_out_cubic, is_fullscreen_active, is_in_hot_zone, is_in_panel_area,
    primary_monitor, MonitorInfo, PanelGeometry,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use tab_switcher::{TabSwitcher, WM_SWITCHER_PICK};
use tabbar::{
    to_wide, TabBar, WM_TAB_BEGIN_DRAG, WM_TAB_BEGIN_REORDER, WM_TAB_CONTEXT_MENU, WM_TAB_HIDE_NOW,
    WM_TAB_NARROW, WM_TAB_OPEN_SETTINGS, WM_TAB_REFRESH, WM_TAB_SWITCH_SITE, WM_TAB_TOGGLE_PIN,
    WM_TAB_WIDEN,
};
use tray::{
    append_width_pos_submenu, TrayIcon, ID_EDIT_HOTZONE, ID_EXIT, ID_OPEN_CONFIG, ID_PAUSE, ID_PIN,
    ID_POS_CENTER, ID_POS_LEFT, ID_POS_RIGHT, ID_REFRESH, ID_RELOAD_CONFIG, ID_SETTINGS,
    ID_SITE_BASE, ID_TOGGLE, ID_TOGGLE_THEME, ID_WIDTH_100, ID_WIDTH_24, ID_WIDTH_35, ID_WIDTH_50,
    ID_WIDTH_75, WM_APP_TRAY,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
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
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetWindowLongPtrW, KillTimer, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowsHookExW, TrackPopupMenu,
    TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, CREATESTRUCTW, EVENT_SYSTEM_FOREGROUND,
    GWLP_USERDATA, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    PM_REMOVE, SW_SHOWNORMAL, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN,
    WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONUP, WM_NULL, WM_QUIT,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW,
};

const TIMER_POLL: usize = 1;
const TIMER_PRELOAD: usize = 3;
const TIMER_TAB_HOLD: usize = 4;
const TIMER_PRELOAD_NEXT: usize = 5;

const POLL_INTERVAL_MS: u32 = 50;
const TAB_HOLD_DELAY_MS: u32 = 180;
const FOCUS_STABLE_MS: u128 = 300;
const HOTKEY_ID: i32 = 1;
const WM_APP_FOREGROUND_CHANGED: u32 = WM_APP + 30;
const WM_APP_TAB_HOLD_DOWN: u32 = WM_APP + 31;
const WM_APP_TAB_HOLD_UP: u32 = WM_APP + 32;
const WM_APP_SWITCHER_NAV: u32 = WM_APP + 33;
const WM_APP_SWITCHER_CANCEL: u32 = WM_APP + 34;
// 33 is taken by WM_APP_SWITCHER_NAV, so the spawn completion message uses 35.
const WM_APP_SPAWN_DONE: u32 = WM_APP + 35;
const WM_APP_TAB_SELECTED: u32 = WM_APP + 36;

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

fn is_left_mouse_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
}

fn focus_loss_timeout_reached(since: Option<Instant>, now: Instant, delay_ms: u32) -> bool {
    since.is_some_and(|started| now.duration_since(started).as_millis() >= delay_ms as u128)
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
                            let fg_on_panel = !fg.is_null() && is_owned_by_edge(fg, active_edge);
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
                            let fg_is_panel = !fg.is_null() && is_owned_by_edge(fg, active_edge);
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SpawnPriority {
    Interactive { show_panel: bool, activate: bool },
    Preload,
}

#[derive(Clone, Debug)]
struct SpawnJob {
    site_idx: usize,
    url: String,
    generation: u64,
    priority: SpawnPriority,
}

struct ActiveSpawn {
    request_id: usize,
    job: SpawnJob,
    prev_foreground: isize,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<isize>>>,
    handle: Option<JoinHandle<()>>,
}

fn merge_spawn_priority(a: SpawnPriority, b: SpawnPriority) -> SpawnPriority {
    match (a, b) {
        (
            SpawnPriority::Interactive {
                show_panel: a1,
                activate: a2,
            },
            SpawnPriority::Interactive {
                show_panel: b1,
                activate: b2,
            },
        ) => SpawnPriority::Interactive {
            show_panel: a1 || b1,
            activate: a2 || b2,
        },
        (SpawnPriority::Interactive { .. }, _) => a,
        (_, SpawnPriority::Interactive { .. }) => b,
        _ => SpawnPriority::Preload,
    }
}

/// Insert or upgrade a queued job. There is at most one job per site; an
/// interactive request takes the front of the queue, preloads line up at the back.
fn queue_spawn_job(queue: &mut VecDeque<SpawnJob>, job: SpawnJob, priority: SpawnPriority) {
    if let Some(pos) = queue.iter().position(|j| j.site_idx == job.site_idx) {
        let existing = queue.remove(pos).expect("position came from iter");
        let merged = SpawnJob {
            url: job.url,
            generation: job.generation,
            priority: merge_spawn_priority(existing.priority, priority),
            ..existing
        };
        if matches!(merged.priority, SpawnPriority::Interactive { .. }) {
            queue.push_front(merged);
        } else {
            queue.insert(pos, merged);
        }
        return;
    }
    match priority {
        SpawnPriority::Interactive { .. } => queue.push_front(job),
        SpawnPriority::Preload => queue.push_back(job),
    }
}

/// Pop the next job that is still valid: same site generation, unchanged URL and
/// no live window in its slot. Stale entries are discarded.
fn pop_runnable_spawn(
    queue: &mut VecDeque<SpawnJob>,
    generation: u64,
    urls: &[String],
    has_window: &[bool],
) -> Option<SpawnJob> {
    while let Some(job) = queue.pop_front() {
        if job.generation != generation {
            continue;
        }
        if urls.get(job.site_idx).map(String::as_str) != Some(job.url.as_str()) {
            continue;
        }
        if has_window.get(job.site_idx).copied().unwrap_or(false) {
            continue;
        }
        return Some(job);
    }
    None
}

struct AppState {
    controller_hwnd: HWND,
    cfg_path: PathBuf,
    cfg: Config,
    edge_exe: Option<PathBuf>,
    site_hwnds: Vec<Option<HWND>>,
    site_snapshots: Vec<Option<SiteSnapshot>>,
    site_urls: Vec<String>,
    edge_tab_indices: Vec<usize>,
    insets: Option<FrameInsets>,
    clip_host: Option<ClipHost>,
    tabs_crop: Option<FrameInsets>,
    tabs_fit_key: Option<(isize, i32, i32, FrameInsets)>,
    tabs_active_tab: Option<usize>,
    tabs_select_in_flight: bool,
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
    modal_open: bool,
    external_resize_dirty: bool,
    hotkey_registered: bool,
    active_spawn: Option<ActiveSpawn>,
    spawn_queue: VecDeque<SpawnJob>,
    next_spawn_id: usize,
    site_generation: u64,
    shutting_down: bool,
}

impl AppState {
    fn new(controller_hwnd: HWND, cfg_path: PathBuf, cfg: Config) -> Self {
        let mon = primary_monitor();
        let geom = compute_geometry(&mon, &cfg);
        let edge_exe = find_edge_exe(&cfg.edge_path);
        let site_urls: Vec<String> = cfg.sites.iter().map(|s| s.url.clone()).collect();
        let site_hwnds = vec![None; site_urls.len()];
        let site_snapshots = (0..site_urls.len()).map(|_| None).collect();
        let edge_tab_indices = (0..site_urls.len()).collect();

        Self {
            controller_hwnd,
            cfg_path,
            cfg,
            edge_exe,
            site_hwnds,
            site_snapshots,
            site_urls,
            edge_tab_indices,
            insets: None,
            clip_host: None,
            tabs_crop: None,
            tabs_fit_key: None,
            tabs_active_tab: None,
            tabs_select_in_flight: false,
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
            modal_open: false,
            external_resize_dirty: false,
            hotkey_registered: false,
            active_spawn: None,
            spawn_queue: VecDeque::new(),
            next_spawn_id: 1,
            site_generation: 0,
            shutting_down: false,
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
            if let Some(edge_hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                self.install_keyboard_hook(edge_hwnd, self.cfg.sites.len() > 1);
                return;
            }
        }
        self.uninstall_keyboard_hook();
    }

    fn is_animating(&self) -> bool {
        matches!(
            self.panel_state,
            PanelState::Showing { .. } | PanelState::Switching { .. } | PanelState::Hiding { .. }
        )
    }

    fn is_tabs_mode(&self) -> bool {
        self.cfg.window_mode == WindowMode::Tabs
    }

    fn edge_geom(&self) -> PanelGeometry {
        let mut g = self.geom;
        if self.is_tabs_mode() {
            g.titlebar_crop_px = 0;
        }
        g
    }

    fn current_insets(&self) -> FrameInsets {
        if self.is_tabs_mode() {
            FrameInsets::ZERO
        } else {
            self.insets
                .unwrap_or_else(|| FrameInsets::default_for_dpi(self.mon.dpi))
        }
    }

    fn current_tabs_crop(&self) -> FrameInsets {
        self.tabs_crop
            .unwrap_or_else(|| FrameInsets::default_tabs_for_dpi(self.mon.dpi))
    }

    fn shared_tabs_hwnd(&self) -> Option<HWND> {
        self.clip_host
            .as_ref()
            .filter(|ch| is_valid_window(ch.hwnd()) && is_valid_window(ch.child()))
            .map(|ch| ch.hwnd())
    }

    fn close_clip_host(&mut self) {
        if let Some(ch) = self.clip_host.take() {
            ch.detach_and_close();
        }
        self.tabs_crop = None;
        self.tabs_fit_key = None;
        self.tabs_active_tab = None;
        self.tabs_select_in_flight = false;
    }

    fn sync_tabs_region(&mut self, _hwnd: HWND, _visible_top_y: i32, _allow_reposition: bool) {
        if !self.is_tabs_mode() {
            return;
        }
        let Some(child) = self.clip_host.as_ref().map(|c| c.child()) else {
            return;
        };
        if !is_valid_window(child) {
            return;
        }
        if let Some(measured) = measure_tabs_crop(child) {
            if self.tabs_crop != Some(measured) {
                self.tabs_crop = Some(measured);
            }
        }
        let crop = self.current_tabs_crop();
        let key = (child as isize, self.geom.vis_w, self.geom.web_h, crop);
        if self.tabs_fit_key != Some(key) {
            if let Some(ch) = &self.clip_host {
                ch.fit_child(self.geom.vis_w, self.geom.web_h, crop);
                self.tabs_fit_key = Some(key);
            }
        }
    }

    fn ensure_active_tab_selected(&mut self, _hwnd: HWND, site_idx: usize) {
        if !self.is_tabs_mode() {
            return;
        }
        let Some(child) = self.clip_host.as_ref().map(|c| c.child()) else {
            return;
        };
        if !is_valid_window(child) {
            return;
        }
        let tab_idx = self
            .edge_tab_indices
            .get(site_idx)
            .copied()
            .unwrap_or(site_idx);
        if self.tabs_active_tab == Some(tab_idx) {
            return;
        }
        self.tabs_active_tab = Some(tab_idx);
        self.tabs_select_in_flight = true;
        let _ =
            focus::select_edge_tab_async(child, tab_idx, self.controller_hwnd, WM_APP_TAB_SELECTED);
    }

    fn managed_hwnds(&self) -> Vec<HWND> {
        let mut list = self.managed_edge_hwnds();
        list.push(self.controller_hwnd);
        if let Some(tb) = &self.tab_bar {
            list.push(tb.hwnd());
        }
        if let Some(proxy) = &self.anim_proxy {
            list.push(proxy.hwnd());
        }
        list
    }

    fn managed_edge_hwnds(&self) -> Vec<HWND> {
        let mut list: Vec<HWND> = Vec::new();
        if let Some(ch) = &self.clip_host {
            if is_valid_window(ch.hwnd()) {
                list.push(ch.hwnd());
            }
            if is_valid_window(ch.child()) {
                list.push(ch.child());
            }
        }
        for hwnd in self.site_hwnds.iter().flatten().copied() {
            if !list.contains(&hwnd) {
                list.push(hwnd);
            }
        }
        list
    }

    fn register_configured_hotkey(&mut self) {
        unsafe {
            if self.hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, HOTKEY_ID);
                self.hotkey_registered = false;
            }
            if let Some(hk) = &self.cfg.toggle_hotkey {
                if RegisterHotKey(self.controller_hwnd, HOTKEY_ID, hk.modifiers, hk.vk) != 0 {
                    self.hotkey_registered = true;
                }
            }
        }
    }

    fn open_settings_dialog(&mut self) {
        if self.modal_open {
            return;
        }
        self.close_tab_switcher();
        self.reset_tab_hold();
        self.modal_open = true;
        self.hot_since = None;
        self.away_since = None;
        self.uninstall_keyboard_hook();

        // Release the current hotkey so pressing it while recording cannot
        // toggle the panel, and so the probe can register candidates.
        unsafe {
            if self.hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, HOTKEY_ID);
                self.hotkey_registered = false;
            }
        }

        let dpi = self.mon.dpi;
        let half_w = ((215.0 * dpi as f64) / 96.0).round() as i32;
        let (anchor_x, anchor_y) = if matches!(self.panel_state, PanelState::Shown) {
            (
                self.geom.vis_x + self.geom.vis_w / 2 - half_w,
                self.mon.top + ((56.0 * dpi as f64) / 96.0).round() as i32,
            )
        } else {
            (
                (self.mon.work_left + self.mon.work_right) / 2 - half_w,
                self.mon.work_top + (self.mon.work_bottom - self.mon.work_top) / 4,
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
        let result = settings_dialog::show_settings_dialog(
            self.cfg.toggle_hotkey.as_ref(),
            self.cfg.preload_all_sites,
            anchor_x,
            anchor_y,
            dpi,
            self.cfg.theme,
            Box::new(validate),
        );

        if let Some(res) = result {
            let raw = res
                .toggle_hotkey
                .as_ref()
                .map(|hk| hk.display.clone())
                .unwrap_or_default();
            self.cfg.toggle_hotkey = res.toggle_hotkey;
            update_ini_key(&self.cfg_path, "Behavior", "ToggleHotkey", &raw);
            if res.preload_all_sites != self.cfg.preload_all_sites {
                self.cfg.preload_all_sites = res.preload_all_sites;
                let value = if res.preload_all_sites { "1" } else { "0" };
                update_ini_key(&self.cfg_path, "Behavior", "PreloadAllSites", value);
                if res.preload_all_sites {
                    self.enqueue_preload_all();
                } else {
                    self.spawn_queue
                        .retain(|job| !matches!(job.priority, SpawnPriority::Preload));
                }
            }
        }

        self.register_configured_hotkey();
        self.modal_open = false;
        self.hot_since = None;
        self.away_since = None;
        if matches!(self.panel_state, PanelState::Shown) {
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
        }
        self.sync_keyboard_hook();
        self.resume_spawn_queue();
    }

    fn ensure_site_window(&mut self, index: usize, priority: SpawnPriority) -> Option<HWND> {
        if index >= self.site_hwnds.len() {
            return None;
        }
        if self.is_tabs_mode() {
            if let Some(hwnd) = self.shared_tabs_hwnd() {
                self.site_hwnds.fill(Some(hwnd));
                return Some(hwnd);
            }
            self.site_hwnds.fill(None);
            self.tabs_active_tab = None;
            self.enqueue_spawn(0, priority);
            self.pump_spawn_queue();
            return None;
        }
        if let Some(hwnd) = self.site_hwnds[index] {
            if is_valid_window(hwnd) {
                return Some(hwnd);
            }
            self.site_hwnds[index] = None;
        }
        self.enqueue_spawn(index, priority);
        self.pump_spawn_queue();
        None
    }

    fn enqueue_spawn(&mut self, index: usize, priority: SpawnPriority) {
        if self.shutting_down || index >= self.cfg.sites.len() {
            return;
        }
        let target_idx = if self.is_tabs_mode() { 0 } else { index };
        let Some(url) = self.cfg.sites.get(target_idx).map(|s| s.url.clone()) else {
            return;
        };
        if self.is_tabs_mode() {
            if self.shared_tabs_hwnd().is_some() {
                return;
            }
        } else if self
            .site_hwnds
            .get(target_idx)
            .and_then(|&h| h)
            .is_some_and(is_valid_window)
        {
            return;
        }
        let generation = self.site_generation;
        if let Some(active) = &mut self.active_spawn {
            if active.job.site_idx == target_idx && active.job.generation == generation {
                active.job.priority = merge_spawn_priority(active.job.priority, priority);
                return;
            }
        }
        let job = SpawnJob {
            site_idx: target_idx,
            url,
            generation,
            priority,
        };
        queue_spawn_job(&mut self.spawn_queue, job, priority);
    }

    fn has_pending_interactive(&self, idx: usize) -> bool {
        let target_idx = if self.is_tabs_mode() { 0 } else { idx };
        let matches_job = |job: &SpawnJob| {
            job.site_idx == target_idx
                && job.generation == self.site_generation
                && matches!(job.priority, SpawnPriority::Interactive { .. })
        };
        self.active_spawn
            .as_ref()
            .is_some_and(|active| matches_job(&active.job))
            || self.spawn_queue.iter().any(matches_job)
    }

    fn enqueue_preload_all(&mut self) {
        if self.shutting_down || self.cfg.sites.is_empty() {
            return;
        }
        if self.is_tabs_mode() {
            self.enqueue_spawn(0, SpawnPriority::Preload);
            self.pump_spawn_queue();
            return;
        }
        let active = self.active_site.min(self.cfg.sites.len() - 1);
        // Warm the active site first, then walk the remaining sites in list order.
        self.enqueue_spawn(active, SpawnPriority::Preload);
        for idx in 0..self.cfg.sites.len() {
            if idx != active {
                self.enqueue_spawn(idx, SpawnPriority::Preload);
            }
        }
        self.pump_spawn_queue();
    }

    fn enqueue_startup_preload(&mut self) {
        if self.cfg.preload_all_sites {
            self.enqueue_preload_all();
        } else if self.cfg.preload_default_site && !self.cfg.sites.is_empty() {
            let active = self.active_site.min(self.cfg.sites.len() - 1);
            let _ = self.ensure_site_window(active, SpawnPriority::Preload);
        }
    }

    fn pump_spawn_queue(&mut self) {
        if self.active_spawn.is_some() || self.shutting_down || self.modal_open {
            return;
        }
        loop {
            let urls: Vec<String> = self.cfg.sites.iter().map(|s| s.url.clone()).collect();
            let has_window: Vec<bool> = self
                .site_hwnds
                .iter()
                .map(|slot| slot.is_some_and(is_valid_window))
                .collect();
            let Some(job) = pop_runnable_spawn(
                &mut self.spawn_queue,
                self.site_generation,
                &urls,
                &has_window,
            ) else {
                return;
            };
            let Some(exe) = self.edge_exe.clone() else {
                continue;
            };
            let profile = self.cfg.edge_profile.clone();
            let already: Vec<isize> = self
                .managed_edge_hwnds()
                .iter()
                .map(|&h| h as isize)
                .collect();
            let crop = if self.is_tabs_mode() {
                self.current_tabs_crop()
            } else {
                self.current_insets()
            };
            let egeom = self.edge_geom();
            let init_w = egeom.vis_w + crop.left + crop.right;
            let init_h = egeom.web_h + crop.top + egeom.titlebar_crop_px + crop.bottom;
            let request_id = self.next_spawn_id;
            self.next_spawn_id = self.next_spawn_id.wrapping_add(1);
            let is_preload = matches!(job.priority, SpawnPriority::Preload);
            let prev_foreground = if is_preload {
                unsafe { GetForegroundWindow() as isize }
            } else {
                0
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let result: Arc<Mutex<Option<isize>>> = Arc::new(Mutex::new(None));
            let worker_cancel = Arc::clone(&cancel);
            let worker_result = Arc::clone(&result);
            let controller_raw = self.controller_hwnd as isize;
            let url = job.url.clone();
            let tabs_mode = self.is_tabs_mode();
            let all_urls: Vec<String> = if tabs_mode {
                self.cfg.sites.iter().map(|s| s.url.clone()).collect()
            } else {
                Vec::new()
            };
            let handle = thread::spawn(move || {
                let found = if tabs_mode {
                    spawn_and_find_tabs_window(
                        &exe, &all_urls, &profile, init_w, init_h, &already, is_preload,
                    )
                } else {
                    spawn_and_find_app_window(
                        &exe, &url, &profile, init_w, init_h, &already, is_preload,
                    )
                };
                let raw = found.map(|h| h as isize).unwrap_or(0);
                if worker_cancel.load(Ordering::Relaxed) {
                    if raw != 0 {
                        close_edge_window(raw as HWND);
                    }
                    return;
                }
                if is_preload && raw != 0 && prev_foreground != 0 {
                    restore_foreground_if_owned(raw as HWND, prev_foreground as HWND);
                }
                if let Ok(mut slot) = worker_result.lock() {
                    *slot = Some(raw);
                }
                unsafe {
                    PostMessageW(controller_raw as HWND, WM_APP_SPAWN_DONE, request_id, raw);
                }
            });
            self.active_spawn = Some(ActiveSpawn {
                request_id,
                job,
                prev_foreground,
                cancel,
                result,
                handle: Some(handle),
            });
            return;
        }
    }

    fn advance_spawn_queue(&mut self) {
        if self.shutting_down || self.spawn_queue.is_empty() {
            return;
        }
        if let Some(front) = self.spawn_queue.front() {
            if matches!(front.priority, SpawnPriority::Interactive { .. }) {
                if self.modal_open {
                    unsafe {
                        SetTimer(self.controller_hwnd, TIMER_PRELOAD_NEXT, 120, None);
                    }
                } else {
                    self.pump_spawn_queue();
                }
            } else {
                unsafe {
                    SetTimer(self.controller_hwnd, TIMER_PRELOAD_NEXT, 300, None);
                }
            }
        }
    }

    fn resume_spawn_queue(&mut self) {
        if self.active_spawn.is_none() && !self.spawn_queue.is_empty() && !self.modal_open {
            self.pump_spawn_queue();
        }
    }

    fn handle_spawn_done(&mut self, request_id: usize, raw_hwnd: isize) {
        let matches_active = self
            .active_spawn
            .as_ref()
            .is_some_and(|a| a.request_id == request_id);
        if !matches_active {
            if raw_hwnd != 0 {
                close_edge_window(raw_hwnd as HWND);
            }
            return;
        }
        let Some(active) = self.active_spawn.take() else {
            return;
        };
        let hwnd = raw_hwnd as HWND;
        let job_valid = !self.shutting_down
            && active.job.generation == self.site_generation
            && self
                .cfg
                .sites
                .get(active.job.site_idx)
                .is_some_and(|s| s.url == active.job.url);
        if !job_valid || hwnd.is_null() {
            if !hwnd.is_null() {
                close_edge_window(hwnd);
            }
            if job_valid {
                if let SpawnPriority::Interactive { show_panel, .. } = active.job.priority {
                    if show_panel
                        && matches!(
                            self.panel_state,
                            PanelState::Hidden | PanelState::Hiding { .. }
                        )
                    {
                        self.finish_hide_cleanup();
                    }
                }
            }
            self.advance_spawn_queue();
            return;
        }

        let insets = self.current_insets();
        let egeom = self.edge_geom();
        let mut ready_hwnd = hwnd;
        if self.is_tabs_mode() {
            self.close_clip_host();
            let measured_crop = measure_tabs_crop(hwnd)
                .unwrap_or_else(|| FrameInsets::default_tabs_for_dpi(self.mon.dpi));
            self.tabs_crop = Some(measured_crop);
            if let Some(ch) = ClipHost::attach(
                hwnd,
                self.cfg.theme,
                egeom.vis_x,
                self.mon.top - egeom.vis_h + egeom.tab_bar_h,
                egeom.vis_w,
                egeom.web_h,
                measured_crop,
            ) {
                let host_hwnd = ch.hwnd();
                self.tabs_fit_key =
                    Some((ch.child() as isize, egeom.vis_w, egeom.web_h, measured_crop));
                self.clip_host = Some(ch);
                self.edge_tab_indices = (0..self.cfg.sites.len()).collect();
                self.tabs_active_tab = Some(0);
                self.site_hwnds.fill(Some(host_hwnd));
                self.ensure_active_tab_selected(host_hwnd, self.active_site);
                ready_hwnd = host_hwnd;
                position_edge_window(
                    host_hwnd,
                    &egeom,
                    self.mon.top - egeom.vis_h,
                    FrameInsets::ZERO,
                    false,
                    false,
                    None,
                );
            } else {
                close_edge_window(hwnd);
                self.advance_spawn_queue();
                return;
            }
        } else {
            prepare_panel_window(hwnd, self.cfg.theme);
            position_edge_window(
                hwnd,
                &egeom,
                self.mon.top - egeom.vis_h,
                insets,
                false,
                false,
                None,
            );
            if active.job.site_idx < self.site_hwnds.len() {
                self.site_hwnds[active.job.site_idx] = Some(hwnd);
            }
        }

        match active.job.priority {
            SpawnPriority::Preload => {
                if matches!(self.panel_state, PanelState::Hidden) {
                    restore_foreground_if_owned(ready_hwnd, active.prev_foreground as HWND);
                    if ready_hwnd != hwnd {
                        restore_foreground_if_owned(hwnd, active.prev_foreground as HWND);
                    }
                }
            }
            SpawnPriority::Interactive {
                show_panel,
                activate,
            } => {
                let ready_idx = if self.is_tabs_mode() {
                    self.active_site
                } else {
                    active.job.site_idx
                };
                self.on_interactive_window_ready(ready_idx, ready_hwnd, show_panel, activate);
            }
        }
        self.advance_spawn_queue();
    }

    fn on_interactive_window_ready(
        &mut self,
        idx: usize,
        hwnd: HWND,
        show_panel: bool,
        activate: bool,
    ) {
        if idx != self.active_site {
            return;
        }
        match self.panel_state {
            PanelState::Hidden | PanelState::Hiding { .. } => {
                if show_panel {
                    self.start_slide_in(activate);
                }
            }
            PanelState::Shown | PanelState::Showing { .. } | PanelState::Switching { .. } => {
                self.present_site_window(idx, hwnd);
            }
        }
    }

    fn present_site_window(&mut self, idx: usize, new_hwnd: HWND) {
        self.ensure_active_tab_selected(new_hwnd, idx);
        let insets = self.current_insets();
        let egeom = self.edge_geom();
        let has_target_snap = self
            .site_snapshots
            .get(idx)
            .and_then(|s| s.as_ref())
            .is_some_and(|s| {
                (s.w - self.geom.vis_w).abs() <= 8 && (s.h - self.geom.vis_h).abs() <= 8
            });
        let proxy_active = self.anim_proxy.as_ref().is_some_and(|p| p.is_active());
        if proxy_active {
            let proxy_hwnd = self.anim_proxy.as_ref().map(|p| p.hwnd());
            if let Some(proxy_h) = proxy_hwnd {
                if let Some(tb) = &mut self.tab_bar {
                    tb.position_behind(proxy_h, &self.geom, self.mon.top);
                }
            }
            show_edge_notopmost(new_hwnd, &egeom, self.mon.top, insets, true);
            self.sync_tabs_region(new_hwnd, self.mon.top, true);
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
            show_edge_notopmost(new_hwnd, &egeom, self.mon.top, insets, true);
            self.sync_tabs_region(new_hwnd, self.mon.top, true);
            self.focus_shown_edge(new_hwnd);
            if let Some(tb) = &self.tab_bar {
                tb.bring_to_top();
            }
            if self.cfg.auto_focus_on_show && !self.tabs_select_in_flight {
                focus::focus_webpage_input_async(new_hwnd, self.mon.top + self.geom.tab_bar_h);
            }
            self.current_top_y = self.mon.top;
            self.mark_shown_cursor_state();
            self.panel_state = PanelState::Shown;
            self.away_since = None;
            self.sync_keyboard_hook();
        }
    }

    fn refresh_monitor_geometry(&mut self) {
        let old_dpi = self.mon.dpi;
        self.mon = primary_monitor();
        self.geom = compute_geometry(&self.mon, &self.cfg);
        if self.mon.dpi != old_dpi {
            self.insets = None;
            self.tabs_crop = None;
            self.tabs_fit_key = None;
        }
    }

    fn capture_active_snapshot(&mut self) {
        if !matches!(self.panel_state, PanelState::Shown)
            || self.tabs_select_in_flight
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
        self.ensure_active_tab_selected(hwnd, self.active_site);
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
        let egeom = self.edge_geom();
        let mut insets = self.current_insets();
        if activate {
            show_edge_notopmost(hwnd, &egeom, self.mon.top, insets, true);
            if self.is_tabs_mode() {
                self.sync_tabs_region(hwnd, self.mon.top, true);
            } else if self.insets.is_none() {
                if let Some(measured) = measure_frame_insets(hwnd) {
                    self.insets = Some(measured);
                    insets = measured;
                    show_edge_notopmost(hwnd, &egeom, self.mon.top, insets, false);
                }
            }
            self.focus_shown_edge(hwnd);
        } else {
            position_edge_window(
                hwnd,
                &egeom,
                self.mon.top,
                insets,
                false,
                true,
                insert_after,
            );
            if self.is_tabs_mode() {
                self.sync_tabs_region(hwnd, self.mon.top, true);
            } else if self.insets.is_none() {
                if let Some(measured) = measure_frame_insets(hwnd) {
                    self.insets = Some(measured);
                    insets = measured;
                    position_edge_window(
                        hwnd,
                        &egeom,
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

    fn start_slide_in(&mut self, activate_on_finish: bool) {
        if self.cfg.sites.is_empty() {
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

        let Some(hwnd) = self.ensure_site_window(
            idx,
            SpawnPriority::Interactive {
                show_panel: true,
                activate: activate_on_finish,
            },
        ) else {
            return;
        };

        self.ensure_active_tab_selected(hwnd, idx);
        let egeom = self.edge_geom();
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
            position_edge_window(hwnd, &egeom, self.mon.top, insets, false, true, tb_hwnd);
            if self.is_tabs_mode() {
                self.sync_tabs_region(hwnd, self.mon.top, true);
            } else if self.insets.is_none() {
                if let Some(measured) = measure_frame_insets(hwnd) {
                    self.insets = Some(measured);
                    insets = measured;
                    position_edge_window(hwnd, &egeom, self.mon.top, insets, false, false, tb_hwnd);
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
                show_edge_notopmost(hwnd, &egeom, start_y, insets, true);
                if self.is_tabs_mode() {
                    self.sync_tabs_region(hwnd, start_y, true);
                } else if self.insets.is_none() {
                    if let Some(measured) = measure_frame_insets(hwnd) {
                        self.insets = Some(measured);
                        insets = measured;
                        show_edge_notopmost(hwnd, &egeom, start_y, insets, false);
                    }
                }
                self.focus_shown_edge(hwnd);
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
            } else {
                position_edge_window(hwnd, &egeom, start_y, insets, false, true, tb_hwnd);
                if self.is_tabs_mode() {
                    self.sync_tabs_region(hwnd, start_y, true);
                } else if self.insets.is_none() {
                    if let Some(measured) = measure_frame_insets(hwnd) {
                        self.insets = Some(measured);
                        insets = measured;
                        position_edge_window(hwnd, &egeom, start_y, insets, false, false, tb_hwnd);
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
        self.reset_tab_hold();
        focus::cancel_pending_webpage_focus();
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
            PanelState::Hidden | PanelState::Hiding { .. } => self.start_slide_in(true),
            PanelState::Shown | PanelState::Showing { .. } | PanelState::Switching { .. } => {
                self.start_slide_out()
            }
        }
    }

    fn step_animation(&mut self) {
        let insets = self.current_insets();
        let egeom = self.edge_geom();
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
                                &egeom,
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
                            let fg = unsafe { GetForegroundWindow() };
                            if fg.is_null() || !is_owned_by_edge(fg, hwnd) {
                                self.activate_and_focus(hwnd);
                            } else {
                                if self.cfg.auto_focus_on_show && !self.tabs_select_in_flight {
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
                    move_panel_pair_fast(hwnd, tb_hwnd, &egeom, target_y, insets);
                    self.current_top_y = target_y;
                    self.anim_progress = t;

                    if is_done {
                        if activate_on_finish {
                            let fg = unsafe { GetForegroundWindow() };
                            if fg.is_null() || !is_owned_by_edge(fg, hwnd) {
                                self.activate_and_focus(hwnd);
                            } else {
                                if self.cfg.auto_focus_on_show && !self.tabs_select_in_flight {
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
                        move_panel_pair_fast(hwnd, tb_hwnd, &egeom, target_y, insets);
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
                    let fg = unsafe { GetForegroundWindow() };
                    if fg.is_null() || !is_owned_by_edge(fg, hwnd) {
                        self.activate_and_focus(hwnd);
                    } else {
                        if self.cfg.auto_focus_on_show && !self.tabs_select_in_flight {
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
    }

    fn activate_and_focus(&self, hwnd: HWND) {
        set_edge_topmost(hwnd, false);
        self.focus_shown_edge(hwnd);
        if let Some(tb) = &self.tab_bar {
            tb.bring_to_top();
        }
    }

    fn focus_shown_edge(&self, hwnd: HWND) {
        if self.cfg.auto_focus_on_show {
            if !focus::force_foreground_window(hwnd) {
                set_edge_topmost(hwnd, true);
            }
            if !self.tabs_select_in_flight {
                focus::focus_webpage_input_async(hwnd, self.mon.top + self.geom.tab_bar_h);
            }
        } else {
            activate_edge_window(hwnd);
            let fg = unsafe { GetForegroundWindow() };
            if fg.is_null() || !is_owned_by_edge(fg, hwnd) {
                set_edge_topmost(hwnd, true);
            }
        }
    }

    fn hide_panel_immediately(&mut self) {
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

    fn apply_layout_live(&mut self) {
        self.close_tab_switcher();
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
            let tb_hwnd = self.visible_tabbar_hwnd();
            if let Some(hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                let insets = self.current_insets();
                let egeom = self.edge_geom();
                let fg = unsafe { GetForegroundWindow() };
                if !fg.is_null() && is_owned_by_edge(fg, hwnd) {
                    show_edge_notopmost(hwnd, &egeom, self.mon.top, insets, false);
                } else {
                    position_edge_window(hwnd, &egeom, self.mon.top, insets, false, false, tb_hwnd);
                }
                self.sync_tabs_region(hwnd, self.mon.top, true);
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
            }
        }
    }

    fn set_width_pct(&mut self, pct: i32, persist: bool) {
        let clamped = pct.clamp(16, 100);
        self.cfg.width = if clamped >= 100 {
            Dimension::Full
        } else {
            Dimension::Percent(clamped as f32)
        };
        self.apply_layout_live();
        if persist {
            let val = format_dimension(self.cfg.width);
            update_ini_key(&self.cfg_path, "Panel", "Width", &val);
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
                if let Some(edge_hwnd) = self
                    .site_hwnds
                    .get(self.active_site)
                    .and_then(|&h| h)
                    .filter(|&h| is_valid_window(h))
                {
                    let insets = self.current_insets();
                    let egeom = self.edge_geom();
                    if !width_changed {
                        move_panel_pair_fast(
                            edge_hwnd,
                            self.visible_tabbar_hwnd(),
                            &egeom,
                            self.mon.top,
                            insets,
                        );
                    } else {
                        resize_edge_no_zorder(edge_hwnd, &egeom, self.mon.top, insets);
                        self.sync_tabs_region(edge_hwnd, self.mon.top, false);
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
        focus::cancel_pending_webpage_focus();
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
        self.active_drag = None;
        self.tab_reorder = None;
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
        if from < self.edge_tab_indices.len() && to <= self.edge_tab_indices.len() {
            let tab_idx = self.edge_tab_indices.remove(from);
            self.edge_tab_indices.insert(to, tab_idx);
        }

        if self.active_site == from {
            self.active_site = to;
        } else if from < self.active_site && self.active_site <= to {
            self.active_site -= 1;
        } else if to <= self.active_site && self.active_site < from {
            self.active_site += 1;
        }
        if !self.is_tabs_mode() {
            // Queued/in-flight spawns refer to the old indices; retire them and let
            // the generation check close any window that still arrives.
            self.spawn_queue.clear();
            self.site_generation = self.site_generation.wrapping_add(1);
            if self.cfg.preload_all_sites {
                self.enqueue_preload_all();
            }
        }
    }

    fn begin_tab_reorder(&mut self, idx: usize) {
        if !matches!(
            self.panel_state,
            PanelState::Shown | PanelState::Switching { .. }
        ) || self.modal_open
            || idx >= self.cfg.sites.len()
        {
            return;
        }
        if !is_left_mouse_down() {
            // Fast click or trackpad tap released before WM_TAB_BEGIN_REORDER was dequeued.
            self.switch_site(idx, false);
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
        if !matches!(self.panel_state, PanelState::Shown) || self.modal_open {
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

        let cmd = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                self.modal_open = false;
                self.sync_keyboard_hook();
                return;
            }
            AppendMenuW(menu, MF_STRING, 1, to_wide("新增网址...").as_ptr());
            if let Some(idx) = valid_site_idx {
                let site = &self.cfg.sites[idx];
                AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
                AppendMenuW(
                    menu,
                    MF_STRING,
                    2,
                    to_wide(&format!("编辑「{}」...", site.name)).as_ptr(),
                );
                let del_flags = MF_STRING
                    | if self.cfg.sites.len() <= 1 {
                        MF_GRAYED
                    } else {
                        0
                    };
                AppendMenuW(
                    menu,
                    del_flags,
                    3,
                    to_wide(&format!("删除「{}」", site.name)).as_ptr(),
                );
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            AppendMenuW(menu, MF_STRING, 4, to_wide("调节触发区域...").as_ptr());
            append_width_pos_submenu(menu, &self.cfg, self.geom.width_pct);

            SetForegroundWindow(self.controller_hwnd);
            let selected = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                0,
                self.controller_hwnd,
                null_mut(),
            );
            PostMessageW(self.controller_hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            selected
        };

        let anchor_x = pt.x - 40;
        let anchor_y = self.mon.top + self.geom.tab_bar_h + 8;

        match cmd as usize {
            1 => {
                if let Some(res) = dialog::show_site_dialog(
                    "新增网址",
                    "",
                    "",
                    anchor_x,
                    anchor_y,
                    self.mon.dpi,
                    self.cfg.theme,
                ) {
                    let new_idx = self.cfg.sites.len();
                    self.cfg.sites.push(SiteEntry {
                        name: res.name,
                        url: res.url.clone(),
                    });
                    self.site_urls.push(res.url.clone());
                    self.site_snapshots.push(None);
                    if self.is_tabs_mode() {
                        if let Some((host_h, ch_child)) =
                            self.clip_host.as_ref().map(|c| (c.hwnd(), c.child()))
                        {
                            if let Some(new_tab_idx) =
                                focus::open_edge_tab_with_url(ch_child, &res.url)
                            {
                                self.site_hwnds.push(Some(host_h));
                                self.edge_tab_indices.push(new_tab_idx);
                                self.tabs_active_tab = Some(new_tab_idx);
                            } else {
                                self.close_clip_host();
                                self.site_hwnds = vec![None; self.cfg.sites.len()];
                                self.edge_tab_indices = (0..self.cfg.sites.len()).collect();
                                self.spawn_queue.clear();
                                self.site_generation = self.site_generation.wrapping_add(1);
                            }
                        } else {
                            self.site_hwnds.push(None);
                            self.edge_tab_indices.push(new_idx);
                            self.spawn_queue.clear();
                            self.site_generation = self.site_generation.wrapping_add(1);
                        }
                    } else {
                        self.site_hwnds.push(None);
                        self.edge_tab_indices.push(new_idx);
                        self.spawn_queue.clear();
                        self.site_generation = self.site_generation.wrapping_add(1);
                        if self.cfg.preload_all_sites {
                            self.enqueue_preload_all();
                        }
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
                    self.switch_site(new_idx, false);
                }
            }
            2 => {
                if let Some(idx) = valid_site_idx {
                    let cur_name = self.cfg.sites[idx].name.clone();
                    let cur_url = self.cfg.sites[idx].url.clone();
                    if let Some(res) = dialog::show_site_dialog(
                        "编辑网址",
                        &cur_url,
                        &cur_name,
                        anchor_x,
                        anchor_y,
                        self.mon.dpi,
                        self.cfg.theme,
                    ) {
                        let url_changed = res.url != cur_url;
                        self.cfg.sites[idx].name = res.name;
                        self.cfg.sites[idx].url = res.url.clone();
                        if idx < self.site_urls.len() {
                            self.site_urls[idx] = res.url.clone();
                        }
                        if url_changed {
                            self.site_snapshots[idx] = None;
                            if self.is_tabs_mode() {
                                if let Some(ch_child) = self.clip_host.as_ref().map(|c| c.child()) {
                                    let tab_idx =
                                        self.edge_tab_indices.get(idx).copied().unwrap_or(idx);
                                    if focus::select_edge_tab(ch_child, tab_idx)
                                        && focus::navigate_active_edge_tab(ch_child, &res.url)
                                    {
                                        self.tabs_active_tab = Some(tab_idx);
                                        if idx != self.active_site {
                                            self.ensure_active_tab_selected(
                                                ch_child,
                                                self.active_site,
                                            );
                                        }
                                    } else {
                                        self.close_clip_host();
                                        self.site_hwnds = vec![None; self.cfg.sites.len()];
                                        self.edge_tab_indices = (0..self.cfg.sites.len()).collect();
                                        self.spawn_queue.clear();
                                        self.site_generation = self.site_generation.wrapping_add(1);
                                    }
                                }
                            } else {
                                if let Some(old_h) = self.site_hwnds[idx].take() {
                                    close_edge_window(old_h);
                                }
                                self.spawn_queue.clear();
                                self.site_generation = self.site_generation.wrapping_add(1);
                                if self.cfg.preload_all_sites {
                                    self.enqueue_preload_all();
                                }
                            }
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
                        if url_changed && idx == self.active_site {
                            if let Some(new_hwnd) = self.ensure_site_window(
                                idx,
                                SpawnPriority::Interactive {
                                    show_panel: true,
                                    activate: true,
                                },
                            ) {
                                let insets = self.current_insets();
                                let egeom = self.edge_geom();
                                show_edge_notopmost(new_hwnd, &egeom, self.mon.top, insets, true);
                                self.sync_tabs_region(new_hwnd, self.mon.top, true);
                                self.activate_and_focus(new_hwnd);
                            } else {
                                self.finish_hide_cleanup();
                            }
                        }
                    }
                }
            }
            3 => {
                if let Some(idx) = valid_site_idx {
                    if self.cfg.sites.len() > 1 {
                        let deleting_active = idx == self.active_site;
                        if self.is_tabs_mode() {
                            let removed_tab =
                                self.edge_tab_indices.get(idx).copied().unwrap_or(idx);
                            let mut closed_ok = false;
                            if let Some(ch_child) = self.clip_host.as_ref().map(|c| c.child()) {
                                if focus::close_edge_tab(ch_child, removed_tab) {
                                    closed_ok = true;
                                    for t in &mut self.edge_tab_indices {
                                        if *t > removed_tab {
                                            *t -= 1;
                                        }
                                    }
                                    self.tabs_active_tab = None;
                                }
                            }
                            self.site_hwnds.remove(idx);
                            if idx < self.edge_tab_indices.len() {
                                self.edge_tab_indices.remove(idx);
                            }
                            if !closed_ok {
                                self.close_clip_host();
                                self.site_hwnds.fill(None);
                                self.edge_tab_indices = (0..self.site_hwnds.len()).collect();
                                self.spawn_queue.clear();
                                self.site_generation = self.site_generation.wrapping_add(1);
                            }
                        } else {
                            if let Some(h) = self.site_hwnds.remove(idx) {
                                close_edge_window(h);
                            }
                            if idx < self.edge_tab_indices.len() {
                                self.edge_tab_indices.remove(idx);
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
                        if !self.is_tabs_mode() {
                            self.spawn_queue.clear();
                            self.site_generation = self.site_generation.wrapping_add(1);
                            if self.cfg.preload_all_sites {
                                self.enqueue_preload_all();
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
                        if deleting_active {
                            if let Some(new_hwnd) = self.ensure_site_window(
                                self.active_site,
                                SpawnPriority::Interactive {
                                    show_panel: true,
                                    activate: true,
                                },
                            ) {
                                self.ensure_active_tab_selected(new_hwnd, self.active_site);
                                let insets = self.current_insets();
                                let egeom = self.edge_geom();
                                show_edge_notopmost(new_hwnd, &egeom, self.mon.top, insets, true);
                                self.sync_tabs_region(new_hwnd, self.mon.top, true);
                                self.activate_and_focus(new_hwnd);
                            } else {
                                self.finish_hide_cleanup();
                            }
                        } else if self.is_tabs_mode() {
                            if let Some(host_h) = self.shared_tabs_hwnd() {
                                self.ensure_active_tab_selected(host_h, self.active_site);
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
            ID_WIDTH_75 => self.set_width_pct(75, true),
            ID_WIDTH_100 => self.set_width_pct(100, true),
            ID_POS_RIGHT => self.set_pos_x(HorizontalPos::Right),
            ID_POS_CENTER => self.set_pos_x(HorizontalPos::Center),
            ID_POS_LEFT => self.set_pos_x(HorizontalPos::Left),
            _ => {}
        }

        self.modal_open = false;
        self.away_since = None;
        if let Some(tb) = &self.tab_bar {
            tb.bring_to_top();
        }
        self.sync_keyboard_hook();
        self.resume_spawn_queue();
    }

    fn apply_hotzone_editor_inner(&mut self) {
        self.refresh_monitor_geometry();
        if let Some(res) = hotzone_editor::show_hotzone_editor(
            &self.mon,
            &self.geom,
            self.cfg.hot_zone_start_pct,
            self.cfg.hot_zone_end_pct,
            self.cfg.hot_zone_px,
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
        if self.modal_open {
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
        self.resume_spawn_queue();
    }

    fn open_tab_switcher(&mut self, forward: bool) {
        if !TAB_IS_HELD.load(Ordering::Relaxed)
            || !matches!(self.panel_state, PanelState::Shown)
            || self.modal_open
            || self.cfg.sites.len() <= 1
        {
            self.reset_tab_hold();
            return;
        }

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
        ) || self.cfg.sites.len() <= 1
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
        if idx == self.active_site {
            if show_if_hidden
                && matches!(
                    self.panel_state,
                    PanelState::Hidden | PanelState::Hiding { .. }
                )
            {
                self.start_slide_in(true);
            }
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

            if !self.is_tabs_mode() {
                if let Some(h) = old_hwnd.filter(|&h| is_valid_window(h)) {
                    hide_edge_window(h);
                }
            }
            self.refresh_monitor_geometry();
            let needs_spawn = if self.is_tabs_mode() {
                self.shared_tabs_hwnd().is_none()
            } else {
                self.site_hwnds
                    .get(idx)
                    .and_then(|&h| h)
                    .is_none_or(|h| !is_valid_window(h))
            };
            if needs_spawn {
                self.uninstall_keyboard_hook();
            }
            if let Some(new_hwnd) = self.ensure_site_window(
                idx,
                SpawnPriority::Interactive {
                    show_panel: true,
                    activate: true,
                },
            ) {
                self.present_site_window(idx, new_hwnd);
            }
            // Otherwise the interactive job is queued/running; handle_spawn_done
            // calls present_site_window once the real window is ready.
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
                self.start_slide_in(true);
            }
        }
    }

    fn refresh_current_site(&mut self) {
        if self.is_tabs_mode() {
            if let Some(child) = self
                .clip_host
                .as_ref()
                .map(|c| c.child())
                .filter(|&h| is_valid_window(h))
            {
                focus::reload_edge_tab_async(child);
                return;
            }
        }
        if let Some(Some(hwnd)) = self.site_hwnds.get(self.active_site).copied() {
            if is_valid_window(hwnd) {
                refresh_edge_window(hwnd);
                return;
            }
            self.site_hwnds[self.active_site] = None;
        }
        let _ = self.ensure_site_window(
            self.active_site,
            SpawnPriority::Interactive {
                show_panel: true,
                activate: true,
            },
        );
    }

    fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        self.away_since = None;
        self.focus_lost_since = None;
        if !self.pinned && matches!(self.panel_state, PanelState::Shown) {
            if let Some(hwnd) = self.site_hwnds.get(self.active_site).and_then(|&h| h) {
                let fg = unsafe { GetForegroundWindow() };
                if fg.is_null() || !is_owned_by_edge(fg, hwnd) {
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
            if let Some(edge_hwnd) = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .filter(|&h| is_valid_window(h))
            {
                let fg = unsafe { GetForegroundWindow() };
                let focused = !fg.is_null() && is_owned_by_edge(fg, edge_hwnd);
                set_edge_topmost(edge_hwnd, self.pinned && !focused);
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
            }
        }
    }

    fn toggle_theme(&mut self) {
        self.close_tab_switcher();
        self.cfg.theme = match self.cfg.theme {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Light,
        };
        update_ini_key(
            &self.cfg_path,
            "Appearance",
            "Theme",
            format_theme(self.cfg.theme),
        );
        for slot in &mut self.site_snapshots {
            *slot = None;
        }
        if self.is_tabs_mode() {
            if let Some(ch) = &self.clip_host {
                ch.apply_theme(self.cfg.theme);
            }
        } else {
            for hwnd in self.managed_edge_hwnds() {
                apply_edge_window_theme(hwnd, self.cfg.theme);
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
            tb.paint_now();
        }
    }

    fn reload_config(&mut self) {
        self.close_tab_switcher();
        focus::cancel_pending_webpage_focus();
        if let Some(proxy) = &mut self.anim_proxy {
            proxy.stop();
        }
        self.active_drag = None;
        self.tab_reorder = None;
        if let Some(tb) = &mut self.tab_bar {
            tb.set_dragging_site(None);
        }
        let new_cfg = load_or_create_config(&self.cfg_path);
        let new_urls: Vec<String> = new_cfg.sites.iter().map(|s| s.url.clone()).collect();
        let mode_changed = new_cfg.window_mode != self.cfg.window_mode;
        let mut new_hwnds: Vec<Option<HWND>> = vec![None; new_urls.len()];
        let mut new_snapshots: Vec<Option<SiteSnapshot>> =
            (0..new_urls.len()).map(|_| None).collect();
        let mut new_tab_indices: Vec<usize> = (0..new_urls.len()).collect();

        if mode_changed {
            self.close_clip_host();
            for hwnd in self.managed_edge_hwnds() {
                close_edge_window(hwnd);
            }
        } else if new_cfg.window_mode == WindowMode::Tabs {
            if new_urls == self.site_urls {
                if let Some(tabs_h) = self.shared_tabs_hwnd() {
                    new_hwnds.fill(Some(tabs_h));
                    new_tab_indices = self.edge_tab_indices.clone();
                    for (i, slot) in new_snapshots.iter_mut().enumerate() {
                        *slot = self.site_snapshots.get_mut(i).and_then(|s| s.take());
                    }
                }
            } else {
                self.close_clip_host();
            }
        } else {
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
        }

        self.cfg = new_cfg;
        self.edge_exe = find_edge_exe(&self.cfg.edge_path);
        self.site_urls = new_urls;
        self.site_hwnds = new_hwnds;
        self.site_snapshots = new_snapshots;
        self.edge_tab_indices = new_tab_indices;
        if self.active_site >= self.site_hwnds.len() {
            self.active_site = 0;
        }
        self.spawn_queue.clear();
        self.site_generation = self.site_generation.wrapping_add(1);

        self.refresh_monitor_geometry();
        self.register_configured_hotkey();

        if self.is_tabs_mode() {
            if let Some(ch) = &self.clip_host {
                ch.apply_theme(self.cfg.theme);
            }
        } else {
            for hwnd in self.managed_edge_hwnds() {
                apply_edge_window_theme(hwnd, self.cfg.theme);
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
            let needs_spawn = self
                .site_hwnds
                .get(self.active_site)
                .and_then(|&h| h)
                .is_none_or(|h| !is_valid_window(h));
            if needs_spawn {
                self.uninstall_keyboard_hook();
            }
            if let Some(hwnd) = self.ensure_site_window(
                self.active_site,
                SpawnPriority::Interactive {
                    show_panel: true,
                    activate: true,
                },
            ) {
                self.ensure_active_tab_selected(hwnd, self.active_site);
                let insets = self.current_insets();
                let egeom = self.edge_geom();
                if let Some(tb) = &mut self.tab_bar {
                    tb.position(&self.geom, self.mon.top, true);
                    tb.bring_to_top();
                }
                let tb_hwnd = self.visible_tabbar_hwnd();
                let fg = unsafe { GetForegroundWindow() };
                if !fg.is_null() && is_owned_by_edge(fg, hwnd) {
                    show_edge_notopmost(hwnd, &egeom, self.mon.top, insets, true);
                } else {
                    position_edge_window(hwnd, &egeom, self.mon.top, insets, false, true, tb_hwnd);
                }
                self.sync_tabs_region(hwnd, self.mon.top, true);
                if let Some(tb) = &self.tab_bar {
                    tb.bring_to_top();
                }
                self.sync_keyboard_hook();
            } else {
                self.finish_hide_cleanup();
            }
        } else {
            self.enqueue_startup_preload();
        }
    }

    fn poll(&mut self) {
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
                if self.paused || self.modal_open {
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
                        self.start_slide_in(self.cfg.auto_focus_on_show);
                    }
                } else {
                    self.hot_since = None;
                }
            }
            PanelState::Shown => {
                let active_hwnd = self.site_hwnds.get(self.active_site).and_then(|&h| h);
                let Some(hwnd) = active_hwnd.filter(|&h| is_window_showing(h)) else {
                    if self.active_site < self.site_hwnds.len() {
                        if let Some(old) = self.site_hwnds[self.active_site] {
                            if !is_valid_window(old) {
                                self.site_hwnds[self.active_site] = None;
                            }
                        }
                    }
                    if self.has_pending_interactive(self.active_site) {
                        return;
                    }
                    self.finish_hide_cleanup();
                    return;
                };

                let fg = unsafe { GetForegroundWindow() };
                let edge_focused = !fg.is_null() && is_owned_by_edge(fg, hwnd);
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
                        set_edge_topmost(hwnd, false);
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

                if !self.modal_open && self.geom.tab_bar_h > 0 {
                    if let Some(tb) = &self.tab_bar {
                        if !is_window_above(tb.hwnd(), hwnd) {
                            tb.bring_to_top();
                        }
                    }
                }

                // Keep chrome crop region synced if user toggles bookmarks bar / vertical tabs.
                if self.is_tabs_mode() && self.active_drag.is_none() {
                    self.sync_tabs_region(hwnd, self.mon.top, true);
                }

                // Live-sync TopBar & persist if user directly drags Edge's own window borders.
                if self.active_drag.is_none() {
                    let egeom = self.edge_geom();
                    if let Some((rx, _web_top, rw, rh)) =
                        read_edge_visible_rect(hwnd, self.current_insets(), egeom.titlebar_crop_px)
                    {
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

                if self.pinned
                    || self.modal_open
                    || self.active_drag.is_some()
                    || self.tab_reorder.is_some()
                    || is_left_mouse_down()
                {
                    self.away_since = None;
                    return;
                }

                if is_in_panel_area(pt, &self.geom, self.cfg.bottom_tolerance_px) {
                    self.cursor_entered_panel = true;
                    self.away_since = None;
                    return;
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
                    let is_owned_popup = is_edge_popup_window(fg, hwnd);
                    let keep_focused =
                        self.cfg.keep_open_when_focused && is_owned_by_edge(fg, hwnd);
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

    fn shutdown_cleanup(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        self.spawn_queue.clear();
        unsafe {
            KillTimer(self.controller_hwnd, TIMER_PRELOAD_NEXT);
        }
        if let Some(active) = self.active_spawn.take() {
            active.cancel.store(true, Ordering::Relaxed);
            if let Some(handle) = active.handle {
                let _ = handle.join();
            }
            let late = active.result.lock().ok().and_then(|slot| *slot);
            if let Some(raw) = late {
                if raw != 0 {
                    close_edge_window(raw as HWND);
                }
            }
        }
        CONTROLLER_HWND.store(0, Ordering::Relaxed);
        TABBAR_HWND.store(0, Ordering::Relaxed);
        self.uninstall_keyboard_hook();
        unsafe {
            if !self.fg_hook.is_null() {
                UnhookWinEvent(self.fg_hook);
                self.fg_hook = null_mut();
            }
            KillTimer(self.controller_hwnd, TIMER_POLL);
            KillTimer(self.controller_hwnd, TIMER_PRELOAD);
            if self.hotkey_registered {
                UnregisterHotKey(self.controller_hwnd, HOTKEY_ID);
                self.hotkey_registered = false;
            }
        }
        self.tray.take();
        self.anim_proxy.take();
        self.tab_switcher.take();
        self.site_snapshots.clear();
        self.tab_bar.take();
        self.close_clip_host();
        for hwnd in self.managed_edge_hwnds() {
            close_edge_window(hwnd);
        }
        self.site_hwnds.fill(None);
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

    match msg {
        WM_TIMER => {
            match wparam {
                TIMER_POLL => state.poll(),
                TIMER_PRELOAD => {
                    KillTimer(hwnd, TIMER_PRELOAD);
                    state.enqueue_startup_preload();
                }
                TIMER_PRELOAD_NEXT => {
                    KillTimer(hwnd, TIMER_PRELOAD_NEXT);
                    state.pump_spawn_queue();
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
            if !state.modal_open && wparam as i32 == HOTKEY_ID {
                state.toggle_panel();
            }
            0
        }
        WM_APP_TRAY => {
            if state.modal_open {
                return 0;
            }
            let mouse_msg = (lparam & 0xFFFF) as u32;
            if mouse_msg == WM_LBUTTONUP {
                state.toggle_panel();
            } else if mouse_msg == WM_RBUTTONUP {
                state.close_tab_switcher();
                state.modal_open = true;
                state.away_since = None;
                state.hot_since = None;
                state.uninstall_keyboard_hook();
                if let Some(tray) = &state.tray {
                    tray.show_context_menu(
                        &state.cfg,
                        state.active_site,
                        state.pinned,
                        state.paused,
                        state.geom.width_pct,
                    );
                }
                state.modal_open = false;
                state.away_since = None;
                state.hot_since = None;
                state.sync_keyboard_hook();
                state.resume_spawn_queue();
            }
            0
        }
        WM_COMMAND => {
            if state.modal_open {
                return 0;
            }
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
                ID_EDIT_HOTZONE => state.open_hotzone_editor(),
                ID_TOGGLE_THEME => state.toggle_theme(),
                ID_OPEN_CONFIG => state.open_config_in_editor(),
                ID_RELOAD_CONFIG => state.reload_config(),
                ID_WIDTH_24 => state.set_width_pct(24, true),
                ID_WIDTH_35 => state.set_width_pct(35, true),
                ID_WIDTH_50 => state.set_width_pct(50, true),
                ID_WIDTH_75 => state.set_width_pct(75, true),
                ID_WIDTH_100 => state.set_width_pct(100, true),
                ID_POS_RIGHT => state.set_pos_x(HorizontalPos::Right),
                ID_POS_CENTER => state.set_pos_x(HorizontalPos::Center),
                ID_POS_LEFT => state.set_pos_x(HorizontalPos::Left),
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
            if !state.modal_open {
                state.switch_site(wparam, false);
            }
            0
        }
        WM_TAB_REFRESH => {
            if !state.modal_open {
                state.refresh_current_site();
            }
            0
        }
        WM_TAB_TOGGLE_PIN => {
            if !state.modal_open {
                state.toggle_pin();
            }
            0
        }
        WM_TAB_HIDE_NOW => {
            if !state.modal_open {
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
            }
            0
        }
        WM_TAB_NARROW => {
            if !state.modal_open {
                state.adjust_width_by_pct(-6);
            }
            0
        }
        WM_TAB_WIDEN => {
            if !state.modal_open {
                state.adjust_width_by_pct(6);
            }
            0
        }
        WM_TAB_OPEN_SETTINGS => {
            if !state.modal_open {
                state.open_settings_dialog();
            }
            0
        }
        WM_TAB_BEGIN_DRAG => {
            if !state.modal_open {
                state.begin_tab_drag(wparam as u8);
            }
            0
        }
        WM_TAB_BEGIN_REORDER => {
            if !state.modal_open {
                state.begin_tab_reorder(wparam);
            }
            0
        }
        WM_TAB_CONTEXT_MENU => {
            if !state.modal_open {
                let site_idx = if wparam == 0 { None } else { Some(wparam - 1) };
                state.show_tabbar_context_menu(site_idx);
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
        WM_APP_SPAWN_DONE => {
            state.handle_spawn_done(wparam, lparam);
            0
        }
        WM_APP_TAB_SELECTED => {
            state.tabs_select_in_flight = false;
            if lparam == 0 {
                state.tabs_active_tab = None;
            } else if state.cfg.auto_focus_on_show
                && matches!(
                    state.panel_state,
                    PanelState::Shown | PanelState::Switching { .. }
                )
            {
                if let Some(host_h) = state.shared_tabs_hwnd() {
                    focus::focus_webpage_input_async(host_h, state.mon.top + state.geom.tab_bar_h);
                }
            }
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
                if let Some(edge_hwnd) = state.site_hwnds.get(state.active_site).and_then(|&h| h) {
                    if !fg_hwnd.is_null() && is_owned_by_edge(fg_hwnd, edge_hwnd) {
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
                        if state.cfg.pause_on_fullscreen
                            && is_fullscreen_active(&state.mon, &state.managed_hwnds())
                        {
                            state.hide_panel_immediately();
                        } else {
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
                                set_edge_topmost(edge_hwnd, true);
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

    fn job(site_idx: usize, url: &str, generation: u64, priority: SpawnPriority) -> SpawnJob {
        SpawnJob {
            site_idx,
            url: url.to_string(),
            generation,
            priority,
        }
    }

    #[test]
    fn spawn_queue_dedupes_preload_and_puts_interactive_first() {
        let mut queue: VecDeque<SpawnJob> = VecDeque::new();
        let preload = SpawnPriority::Preload;
        queue_spawn_job(&mut queue, job(0, "https://a", 1, preload), preload);
        queue_spawn_job(&mut queue, job(1, "https://b", 1, preload), preload);
        queue_spawn_job(&mut queue, job(0, "https://a", 1, preload), preload);
        assert_eq!(queue.len(), 2);

        let interactive = SpawnPriority::Interactive {
            show_panel: true,
            activate: true,
        };
        queue_spawn_job(&mut queue, job(2, "https://c", 1, interactive), interactive);
        let order: Vec<usize> = queue.iter().map(|j| j.site_idx).collect();
        assert_eq!(order, vec![2, 0, 1]);
    }

    #[test]
    fn spawn_queue_upgrades_preload_in_place() {
        let mut queue: VecDeque<SpawnJob> = VecDeque::new();
        let preload = SpawnPriority::Preload;
        queue_spawn_job(&mut queue, job(0, "https://a", 1, preload), preload);
        queue_spawn_job(&mut queue, job(1, "https://b", 1, preload), preload);
        let interactive = SpawnPriority::Interactive {
            show_panel: true,
            activate: false,
        };
        queue_spawn_job(&mut queue, job(1, "https://b", 1, preload), interactive);
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.front().map(|j| j.site_idx), Some(1));
        assert_eq!(queue.front().map(|j| j.priority), Some(interactive));
    }

    #[test]
    fn spawn_queue_skips_stale_generation_entries_and_existing_windows() {
        let mut queue: VecDeque<SpawnJob> = VecDeque::new();
        let preload = SpawnPriority::Preload;
        queue_spawn_job(&mut queue, job(0, "https://a", 1, preload), preload);
        queue_spawn_job(&mut queue, job(1, "https://b", 2, preload), preload);
        queue_spawn_job(&mut queue, job(2, "https://c", 2, preload), preload);
        let urls = vec![
            "https://a".to_string(),
            "https://b".to_string(),
            "https://c".to_string(),
        ];
        let has_window = [false, false, true];
        let next = pop_runnable_spawn(&mut queue, 2, &urls, &has_window);
        assert_eq!(next.map(|j| j.site_idx), Some(1));
        assert!(pop_runnable_spawn(&mut queue, 2, &urls, &has_window).is_none());
    }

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

struct GdiplusGuard(usize);

impl Drop for GdiplusGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                GdiplusShutdown(self.0);
            }
        }
    }
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let mutex_name = to_wide("Local\\TopHoverPanel_SingleInstance_v1");
        let mutex = CreateMutexW(null_mut(), 0, mutex_name.as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            return;
        }

        let mut gdip_token: usize = 0;
        let gdip_input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        GdiplusStartup(&mut gdip_token, &gdip_input, null_mut());
        let _gdip_guard = GdiplusGuard(gdip_token);

        let cfg_path = config_path();
        let cfg = load_or_create_config(&cfg_path);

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
            state_ref.tab_bar = TabBar::create(
                hwnd,
                &state_ref.cfg.sites,
                state_ref.mon.dpi,
                state_ref.cfg.theme,
            );
            state_ref.tab_switcher = TabSwitcher::create(hwnd);
            if let Some(tb) = &mut state_ref.tab_bar {
                TABBAR_HWND.store(tb.hwnd() as isize, Ordering::Relaxed);
                tb.update_data(
                    &state_ref.cfg.sites,
                    0,
                    false,
                    state_ref.mon.dpi,
                    state_ref.cfg.theme,
                );
            }
            state_ref.register_configured_hotkey();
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
            if (state_ref.cfg.preload_all_sites || state_ref.cfg.preload_default_site)
                && !state_ref.cfg.sites.is_empty()
            {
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
                    state_ref.step_animation();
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

        // Ensure full cleanup runs even if WM_QUIT broke out of the loop without WM_DESTROY.
        (*state_ptr).shutdown_cleanup();
        drop(Box::from_raw(state_ptr));
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}

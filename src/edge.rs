use crate::config::Theme;
use crate::monitor::PanelGeometry;
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, MAX_PATH, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmFlush, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CLOAKED,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumChildWindows, EnumWindows, GetAncestor,
    GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW,
    RegisterClassExW, SetForegroundWindow, SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, GW_OWNER, HWND_NOTOPMOST, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, WM_CLOSE, WNDCLASSEXW, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FrameInsets {
    pub const ZERO: Self = Self {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };

    pub fn default_for_dpi(dpi: u32) -> Self {
        let side = ((7.0 * dpi as f64 / 96.0).round() as i32).max(4);
        Self {
            left: side,
            top: 0,
            right: side,
            bottom: side,
        }
    }

    pub fn default_tabs_for_dpi(dpi: u32) -> Self {
        let side = ((7.0 * dpi as f64 / 96.0).round() as i32).max(4);
        let top = ((92.0 * dpi as f64 / 96.0).round() as i32).max(64);
        Self {
            left: side,
            top,
            right: side,
            bottom: side,
        }
    }
}

pub fn find_edge_exe(custom_path: &str) -> Option<PathBuf> {
    let trimmed = custom_path.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    let mut candidates = Vec::new();
    if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(pf86).join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Microsoft\Edge\Application\msedge.exe"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

pub fn is_valid_window(hwnd: HWND) -> bool {
    !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 }
}

pub fn is_window_showing(hwnd: HWND) -> bool {
    is_valid_window(hwnd) && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

pub fn is_owned_by_edge(hwnd: HWND, root_edge: HWND) -> bool {
    if hwnd.is_null() || root_edge.is_null() {
        return false;
    }
    if hwnd == root_edge {
        return true;
    }
    unsafe {
        // Walk the owner chain so popups owned by a reparented Edge child
        // (context menus, <select> dropdowns, extension popups) resolve back
        // to ClipHost as well.
        let mut cur = hwnd;
        for _ in 0..8 {
            if cur.is_null() {
                return false;
            }
            if cur == root_edge || GetAncestor(cur, GA_ROOT) == root_edge {
                return true;
            }
            let owner = GetWindow(cur, GW_OWNER);
            if owner == cur {
                break;
            }
            cur = owner;
        }
        false
    }
}

/// Returns true only for a separate top-level popup window (e.g., context menu,
/// `<select>` dropdown, extension popup) owned by `root_edge` or one of its children.
/// Returns false for `root_edge` itself and for reparented child widgets such as
/// `Chrome_RenderWidgetHostHWND` inside `ClipHost`.
pub fn is_edge_popup_window(hwnd: HWND, root_edge: HWND) -> bool {
    if hwnd.is_null() || root_edge.is_null() || hwnd == root_edge {
        return false;
    }
    unsafe {
        if GetAncestor(hwnd, GA_ROOT) == root_edge {
            return false;
        }
        is_owned_by_edge(hwnd, root_edge)
    }
}

/// Immediately return foreground focus to `previous` if a newly hidden Edge app
/// window (or one of its owned popups) stole it.
pub fn restore_foreground_if_owned(hidden_edge: HWND, previous: HWND) {
    if hidden_edge.is_null() || previous.is_null() || !is_valid_window(previous) {
        return;
    }
    if is_owned_by_edge(previous, hidden_edge) {
        return;
    }
    let fg = unsafe { GetForegroundWindow() };
    if !fg.is_null() && is_owned_by_edge(fg, hidden_edge) {
        unsafe {
            SetForegroundWindow(previous);
        }
    }
}

unsafe extern "system" fn collect_edge_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let set = &mut *(lparam as *mut HashSet<isize>);
    if is_edge_top_window(hwnd) {
        set.insert(hwnd as isize);
    }
    1
}

unsafe fn is_edge_top_window(hwnd: HWND) -> bool {
    let mut class_buf = [0u16; 64];
    let len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
    if class_name != "Chrome_WidgetWin_1" {
        return false;
    }

    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return false;
    }

    let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc_handle.is_null() {
        return false;
    }

    let mut path_buf = [0u16; MAX_PATH as usize];
    let mut size = path_buf.len() as u32;
    let ok = QueryFullProcessImageNameW(proc_handle, 0, path_buf.as_mut_ptr(), &mut size);
    CloseHandle(proc_handle);
    if ok == 0 || size == 0 {
        return false;
    }

    let exe_path = String::from_utf16_lossy(&path_buf[..size as usize]);
    exe_path
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("msedge.exe"))
}

pub fn snapshot_edge_windows() -> HashSet<isize> {
    let mut set = HashSet::new();
    unsafe {
        EnumWindows(
            Some(collect_edge_window_proc),
            &mut set as *mut HashSet<isize> as LPARAM,
        );
    }
    set
}

fn app_window_args(
    url: &str,
    profile: &str,
    initial_w: i32,
    initial_h: i32,
    offscreen: bool,
) -> Vec<String> {
    let mut args = vec![
        format!("--app={url}"),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--no-session-restore".to_string(),
        "--disable-session-crashed-bubble".to_string(),
        format!(
            "--window-size={},{}",
            initial_w.max(320),
            initial_h.max(240)
        ),
    ];
    if offscreen {
        // Background preload: create the window far outside the visible desktop so
        // Chromium never paints a white window on screen before we hide it.
        args.push("--window-position=-32000,-32000".to_string());
    }

    let prof = profile.trim();
    if !prof.is_empty() {
        args.push(format!("--profile-directory={prof}"));
    }
    args
}

fn tabs_window_args(
    urls: &[String],
    profile: &str,
    initial_w: i32,
    initial_h: i32,
    offscreen: bool,
) -> Vec<String> {
    let mut args = vec![
        "--new-window".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--no-session-restore".to_string(),
        "--disable-session-crashed-bubble".to_string(),
        format!(
            "--window-size={},{}",
            initial_w.max(320),
            initial_h.max(240)
        ),
    ];
    if offscreen {
        args.push("--window-position=-32000,-32000".to_string());
    }
    let prof = profile.trim();
    if !prof.is_empty() {
        args.push(format!("--profile-directory={prof}"));
    }
    for url in urls {
        args.push(url.clone());
    }
    args
}

/// Work-thread half of the spawn pipeline: starts Edge and returns the raw window
/// handle as soon as the new window exists. It touches no `AppState`/UI state,
/// takes plain integer handles so it is `Send`, and leaves all window preparation
/// (`prepare_panel_window`, positioning) to the controller thread.
pub fn spawn_and_find_app_window(
    edge_exe: &Path,
    url: &str,
    profile: &str,
    initial_w: i32,
    initial_h: i32,
    already_managed: &[isize],
    offscreen: bool,
) -> Option<HWND> {
    let args = app_window_args(url, profile, initial_w, initial_h, offscreen);
    spawn_and_find_window_with_args(edge_exe, &args, already_managed)
}

/// Spawn a single Edge window hosting all configured site URLs as native tabs.
pub fn spawn_and_find_tabs_window(
    edge_exe: &Path,
    urls: &[String],
    profile: &str,
    initial_w: i32,
    initial_h: i32,
    already_managed: &[isize],
    offscreen: bool,
) -> Option<HWND> {
    let args = tabs_window_args(urls, profile, initial_w, initial_h, offscreen);
    spawn_and_find_window_with_args(edge_exe, &args, already_managed)
}

fn spawn_and_find_window_with_args(
    edge_exe: &Path,
    args: &[String],
    already_managed: &[isize],
) -> Option<HWND> {
    let before = snapshot_edge_windows();
    let managed_ids: HashSet<isize> = already_managed.iter().copied().collect();

    let mut cmd = Command::new(edge_exe);
    cmd.creation_flags(CREATE_NO_WINDOW).args(args);

    if cmd.spawn().is_err() {
        return None;
    }

    // Poll aggressively: Edge shows the window itself shortly after creating it,
    // so the gap between "visible" and our SW_HIDE below is the flash duration.
    for attempt in 0..1600 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(5));
        }
        let now = snapshot_edge_windows();
        for raw_hwnd in now {
            if before.contains(&raw_hwnd) || managed_ids.contains(&raw_hwnd) {
                continue;
            }
            let hwnd = raw_hwnd as HWND;
            unsafe {
                if IsWindowVisible(hwnd) == 0 {
                    continue;
                }
                if !GetWindow(hwnd, GW_OWNER).is_null() {
                    continue;
                }
                let mut cloaked: u32 = 0;
                if DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED as u32,
                    &mut cloaked as *mut u32 as *mut _,
                    std::mem::size_of::<u32>() as u32,
                ) == 0
                    && cloaked != 0
                {
                    continue;
                }
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
                if (style & WS_CAPTION) != WS_CAPTION || (style & WS_THICKFRAME) != WS_THICKFRAME {
                    continue;
                }
                let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW) != 0 {
                    continue;
                }
                let mut rc: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut rc) == 0 {
                    continue;
                }
                if (rc.right - rc.left) < 200 || (rc.bottom - rc.top) < 150 {
                    continue;
                }
            }
            // Edge does not always honour --window-position when an existing browser
            // process hosts the app window, so hide the instant we capture it; the
            // controller thread does the rest of the preparation.
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            return Some(hwnd);
        }
    }

    None
}

pub fn apply_edge_window_theme(hwnd: HWND, theme: Theme) {
    if !is_valid_window(hwnd) {
        return;
    }
    unsafe {
        let corner_pref: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_pref as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        // DWMWA_BORDER_COLOR uses Win32 COLORREF (0x00BBGGRR):
        // Light: #D8DEE6 -> 0x00E6DED8, Dark: #303642 -> 0x00423630
        let border_color: u32 = match theme {
            Theme::Light => 0x00E6_DED8,
            Theme::Dark => 0x0042_3630,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub fn prepare_panel_window(hwnd: HWND, theme: Theme) {
    unsafe {
        // The spawn worker already hid the window. Edge ignores --window-position
        // when reusing a browser process and may create the window maximized; clear
        // the maximize/minimize style bits while it is hidden so the following
        // SetWindowPos can give it the exact panel geometry without ever showing it.
        ShowWindow(hwnd, SW_HIDE);
        const WS_MAXIMIZE_BIT: isize = 0x0100_0000;
        const WS_MINIMIZE_BIT: isize = 0x2000_0000;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let restored_style = style & !(WS_MAXIMIZE_BIT | WS_MINIMIZE_BIT);
        if restored_style != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, restored_style);
        }

        let disable: u32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disable as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        apply_edge_window_theme(hwnd, theme);

        ShowWindow(hwnd, SW_HIDE);

        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex = (ex & !(WS_EX_APPWINDOW as isize)) | (WS_EX_TOOLWINDOW as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);

        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

pub fn measure_frame_insets(hwnd: HWND) -> Option<FrameInsets> {
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut wr) == 0 {
            return None;
        }
        let mut dr: RECT = std::mem::zeroed();
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut dr as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        );
        if hr != 0 || wr.right <= wr.left || dr.right <= dr.left {
            return None;
        }

        Some(FrameInsets {
            left: (dr.left - wr.left).clamp(0, 32),
            top: (dr.top - wr.top).clamp(0, 32),
            right: (wr.right - dr.right).clamp(0, 32),
            bottom: (wr.bottom - dr.bottom).clamp(0, 32),
        })
    }
}

struct RwhSearch {
    rect: Option<RECT>,
}

unsafe extern "system" fn find_visible_rwh_proc(child: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam as *mut RwhSearch);
    let mut class_buf = [0u16; 64];
    let len = GetClassNameW(child, class_buf.as_mut_ptr(), class_buf.len() as i32);
    if len <= 0 {
        return 1;
    }
    let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
    if class_name != "Chrome_RenderWidgetHostHWND" {
        return 1;
    }
    let style = GetWindowLongPtrW(child, GWL_STYLE) as u32;
    if (style & WS_VISIBLE) == 0 {
        return 1;
    }
    let mut cr: RECT = std::mem::zeroed();
    if GetWindowRect(child, &mut cr) == 0 {
        return 1;
    }
    if (cr.right - cr.left) >= 200 && (cr.bottom - cr.top) >= 150 {
        search.rect = Some(cr);
        return 0;
    }
    1
}

/// Measure exact chrome margins (vertical/horizontal tabs, title bar, address bar,
/// bookmarks bar, window borders) around the active `Chrome_RenderWidgetHostHWND`.
pub fn measure_tabs_crop(hwnd: HWND) -> Option<FrameInsets> {
    if !is_valid_window(hwnd) {
        return None;
    }
    unsafe {
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut wr) == 0 || wr.right <= wr.left || wr.bottom <= wr.top {
            return None;
        }
        let mut search = RwhSearch { rect: None };
        EnumChildWindows(
            hwnd,
            Some(find_visible_rwh_proc),
            &mut search as *mut RwhSearch as LPARAM,
        );
        let cr = search.rect?;
        let left = cr.left - wr.left;
        let top = cr.top - wr.top;
        let right = wr.right - cr.right;
        let bottom = wr.bottom - cr.bottom;
        if !(0..=480).contains(&left)
            || !(20..=360).contains(&top)
            || !(0..=64).contains(&right)
            || !(0..=64).contains(&bottom)
        {
            return None;
        }
        Some(FrameInsets {
            left,
            top,
            right,
            bottom,
        })
    }
}

/// Borderless popup container that reparents a single multi-tab Edge window as a
/// `WS_CHILD`. Windows 11 DWM always clips `WS_CHILD` DirectComposition visuals to
/// the parent's exact client rect, completely eliminating vertical/horizontal tab strips,
/// address bar, bookmarks bar, and themed side borders with zero overhang.
pub struct ClipHost {
    hwnd: HWND,
    child: HWND,
    orig_style: isize,
    orig_ex_style: isize,
}

unsafe extern "system" fn clip_host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn ensure_clip_host_class() -> Vec<u16> {
    let class_name: Vec<u16> = "TopHoverPanelClipHost\0".encode_utf16().collect();
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    REGISTERED.call_once(|| unsafe {
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(clip_host_wnd_proc);
        wc.hInstance = GetModuleHandleW(std::ptr::null());
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);
    });
    class_name
}

impl ClipHost {
    #[allow(clippy::too_many_arguments)]
    pub fn attach(
        edge_hwnd: HWND,
        theme: Theme,
        x: i32,
        y: i32,
        vis_w: i32,
        web_h: i32,
        crop: FrameInsets,
    ) -> Option<Self> {
        if !is_valid_window(edge_hwnd) {
            return None;
        }
        let class_name = ensure_clip_host_class();
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_POPUP | WS_CLIPCHILDREN,
                x,
                y,
                vis_w.max(100),
                web_h.max(100),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            return None;
        }

        unsafe {
            let disable: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                &disable as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            apply_edge_window_theme(hwnd, theme);

            // Clear maximize/minimize and prepare as WS_CHILD before reparenting.
            ShowWindow(edge_hwnd, SW_HIDE);
            let orig_style = GetWindowLongPtrW(edge_hwnd, GWL_STYLE);
            let orig_ex_style = GetWindowLongPtrW(edge_hwnd, GWL_EXSTYLE);
            const WS_MAXIMIZE_BIT: isize = 0x0100_0000;
            const WS_MINIMIZE_BIT: isize = 0x2000_0000;
            let child_style = (orig_style
                & !(WS_POPUP as isize
                    | WS_CAPTION as isize
                    | WS_THICKFRAME as isize
                    | WS_MAXIMIZE_BIT
                    | WS_MINIMIZE_BIT))
                | (WS_CHILD as isize)
                | (WS_VISIBLE as isize);
            SetParent(edge_hwnd, hwnd);
            SetWindowLongPtrW(edge_hwnd, GWL_STYLE, child_style);
            SetWindowLongPtrW(
                edge_hwnd,
                GWL_EXSTYLE,
                (orig_ex_style & !(WS_EX_APPWINDOW as isize)) | (WS_EX_TOOLWINDOW as isize),
            );
            let host = Self {
                hwnd,
                child: edge_hwnd,
                orig_style,
                orig_ex_style,
            };
            SetWindowPos(
                edge_hwnd,
                std::ptr::null_mut(),
                -crop.left,
                -crop.top,
                vis_w.max(100) + crop.left + crop.right,
                web_h.max(100) + crop.top + crop.bottom,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER,
            );
            Some(host)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn child(&self) -> HWND {
        self.child
    }

    pub fn fit_child(&self, vis_w: i32, web_h: i32, crop: FrameInsets) {
        if !is_valid_window(self.child) {
            return;
        }
        unsafe {
            SetWindowPos(
                self.child,
                std::ptr::null_mut(),
                -crop.left,
                -crop.top,
                vis_w.max(100) + crop.left + crop.right,
                web_h.max(100) + crop.top + crop.bottom,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    pub fn apply_theme(&self, theme: Theme) {
        apply_edge_window_theme(self.hwnd, theme);
    }

    /// Safely detach the Edge child window before destroying the host so Edge shuts down cleanly.
    pub fn detach_and_close(self) {
        unsafe {
            if is_valid_window(self.hwnd) {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            if is_valid_window(self.child) {
                ShowWindow(self.child, SW_HIDE);
                SetParent(self.child, std::ptr::null_mut());
                let hidden_orig = self.orig_style & !(WS_VISIBLE as isize | WS_CHILD as isize);
                SetWindowLongPtrW(self.child, GWL_STYLE, hidden_orig);
                SetWindowLongPtrW(self.child, GWL_EXSTYLE, self.orig_ex_style);
                PostMessageW(self.child, WM_CLOSE, 0, 0);
            }
            if is_valid_window(self.hwnd) {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

pub fn is_window_above(top_hwnd: HWND, bottom_hwnd: HWND) -> bool {
    if top_hwnd.is_null() || bottom_hwnd.is_null() {
        return false;
    }
    unsafe {
        let mut cur = GetWindow(bottom_hwnd, GW_HWNDPREV);
        for _ in 0..256 {
            if cur.is_null() {
                break;
            }
            if cur == top_hwnd {
                return true;
            }
            cur = GetWindow(cur, GW_HWNDPREV);
        }
    }
    false
}

pub fn read_edge_visible_rect(
    hwnd: HWND,
    insets: FrameInsets,
    titlebar_crop_px: i32,
) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut wr) == 0 {
            return None;
        }
        let vis_x = wr.left + insets.left;
        let web_top_y = wr.top + insets.top + titlebar_crop_px;
        let vis_w = (wr.right - wr.left) - insets.left - insets.right;
        let web_h = (wr.bottom - wr.top) - insets.top - titlebar_crop_px - insets.bottom;
        Some((vis_x, web_top_y, vis_w, web_h))
    }
}

pub fn position_edge_window(
    hwnd: HWND,
    geom: &PanelGeometry,
    visible_top_y: i32,
    insets: FrameInsets,
    activate: bool,
    make_visible: bool,
    below_hwnd: Option<HWND>,
) {
    let web_top_y = visible_top_y + geom.tab_bar_h;
    let win_x = geom.vis_x - insets.left;
    let win_y = web_top_y - insets.top - geom.titlebar_crop_px;
    let win_w = geom.vis_w + insets.left + insets.right;
    let win_h = geom.web_h + insets.top + geom.titlebar_crop_px + insets.bottom;

    let mut flags = 0u32;
    if !activate {
        flags |= SWP_NOACTIVATE;
    }
    if make_visible {
        flags |= SWP_SHOWWINDOW;
    }

    let insert_after = match below_hwnd {
        Some(tb) if is_window_showing(tb) => tb,
        _ => HWND_TOPMOST,
    };

    unsafe {
        if make_visible && (IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0) {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetWindowPos(hwnd, insert_after, win_x, win_y, win_w, win_h, flags);
    }
}

pub fn show_edge_notopmost(
    hwnd: HWND,
    geom: &PanelGeometry,
    visible_top_y: i32,
    insets: FrameInsets,
    make_visible: bool,
) {
    let web_top_y = visible_top_y + geom.tab_bar_h;
    let win_x = geom.vis_x - insets.left;
    let win_y = web_top_y - insets.top - geom.titlebar_crop_px;
    let win_w = geom.vis_w + insets.left + insets.right;
    let win_h = geom.web_h + insets.top + geom.titlebar_crop_px + insets.bottom;
    let mut flags = SWP_NOACTIVATE;
    if make_visible {
        flags |= SWP_SHOWWINDOW;
    }

    unsafe {
        if make_visible && (IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0) {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetWindowPos(hwnd, HWND_NOTOPMOST, win_x, win_y, win_w, win_h, flags);
    }
}

pub fn set_edge_topmost(hwnd: HWND, topmost: bool) {
    if !is_valid_window(hwnd) {
        return;
    }
    let insert_after = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

pub fn resize_edge_no_zorder(
    edge_hwnd: HWND,
    geom: &PanelGeometry,
    visible_top_y: i32,
    insets: FrameInsets,
) {
    let web_top_y = visible_top_y + geom.tab_bar_h;
    let win_x = geom.vis_x - insets.left;
    let win_y = web_top_y - insets.top - geom.titlebar_crop_px;
    let win_w = geom.vis_w + insets.left + insets.right;
    let win_h = geom.web_h + insets.top + geom.titlebar_crop_px + insets.bottom;
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;

    unsafe {
        SetWindowPos(
            edge_hwnd,
            std::ptr::null_mut(),
            win_x,
            win_y,
            win_w,
            win_h,
            flags,
        );
    }
}

pub fn move_panel_pair_fast(
    edge_hwnd: HWND,
    tabbar_hwnd: Option<HWND>,
    geom: &PanelGeometry,
    visible_top_y: i32,
    insets: FrameInsets,
) {
    let web_top_y = visible_top_y + geom.tab_bar_h;
    let win_x = geom.vis_x - insets.left;
    let win_y = web_top_y - insets.top - geom.titlebar_crop_px;
    let tab_y = visible_top_y;
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;

    unsafe {
        SetWindowPos(edge_hwnd, std::ptr::null_mut(), win_x, win_y, 0, 0, flags);
        if let Some(tb) = tabbar_hwnd {
            SetWindowPos(tb, std::ptr::null_mut(), geom.vis_x, tab_y, 0, 0, flags);
        }
    }
}

pub fn wait_vsync() {
    unsafe {
        if DwmFlush() != 0 {
            thread::sleep(Duration::from_millis(8));
        }
    }
}

pub fn activate_edge_window(hwnd: HWND) {
    if is_valid_window(hwnd) {
        unsafe {
            SetForegroundWindow(hwnd);
        }
    }
}

pub fn hide_edge_window(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

pub fn refresh_edge_window(hwnd: HWND) {
    if !is_valid_window(hwnd) {
        return;
    }
    unsafe {
        SetForegroundWindow(hwnd);
        let inputs = [
            key_input(VK_CONTROL, 0),
            key_input(b'R' as u16, 0),
            key_input(b'R' as u16, KEYEVENTF_KEYUP),
            key_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn key_input(vk: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn close_edge_window(hwnd: HWND) {
    if is_valid_window(hwnd) {
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_window_args_do_not_request_an_extra_normal_window() {
        let args = app_window_args("https://example.com", "", 480, 720, false);

        assert!(args.iter().any(|arg| arg == "--app=https://example.com"));
        assert!(args.iter().all(|arg| arg != "--new-window"));
        assert!(args.iter().any(|arg| arg == "--no-session-restore"));
        assert!(args
            .iter()
            .any(|arg| arg == "--disable-session-crashed-bubble"));
        assert!(args.iter().any(|arg| arg == "--window-size=480,720"));
        assert!(args
            .iter()
            .all(|arg| !arg.starts_with("--profile-directory=")));
        assert!(args
            .iter()
            .all(|arg| arg != "--window-position=-32000,-32000"));
    }

    #[test]
    fn app_window_args_keep_preload_windows_offscreen() {
        let args = app_window_args("https://example.com", "", 480, 720, true);
        assert!(args
            .iter()
            .any(|arg| arg == "--window-position=-32000,-32000"));
    }

    #[test]
    fn app_window_args_apply_profile_and_minimum_size() {
        let args = app_window_args("https://example.com", " Profile 1 ", 100, 120, false);

        assert!(args
            .iter()
            .any(|arg| arg == "--profile-directory=Profile 1"));
        assert!(args.iter().any(|arg| arg == "--window-size=320,240"));
    }

    #[test]
    fn tabs_window_args_open_all_sites_in_one_window() {
        let urls = vec![
            "https://a.example".to_string(),
            "https://b.example".to_string(),
        ];
        let args = tabs_window_args(&urls, "Default", 960, 720, true);
        assert!(args.iter().any(|arg| arg == "--new-window"));
        assert!(args.iter().all(|arg| !arg.starts_with("--app=")));
        assert!(args
            .iter()
            .any(|arg| arg == "--window-position=-32000,-32000"));
        assert!(args.iter().any(|arg| arg == "--profile-directory=Default"));
        assert_eq!(&args[args.len() - 2..], urls.as_slice());
    }
}

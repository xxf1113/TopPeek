use crate::config::{SiteEntry, Theme};
use crate::monitor::PanelGeometry;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode,
    SetTextColor, UpdateWindow, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_TOP, DT_VCENTER, HDC, HFONT, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromFile,
    GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDisposeImage, GdipDrawImageRectI, GdipDrawPath, GdipFillPath, GdipGetPixelOffsetMode,
    GdipSetInterpolationMode, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBitmap, GpBrush,
    GpGraphics, GpImage, GpPath, GpPen, GpSolidFill, InterpolationModeHighQualityBicubic,
    PixelOffsetModeDefault, PixelOffsetModeHalf, SmoothingModeAntiAlias, UnitPixel,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    IsWindowVisible, LoadCursorW, PostMessageW, RegisterClassExW, SetWindowLongPtrW, SetWindowPos,
    CREATESTRUCTW, GWLP_USERDATA, HTCLIENT, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_SWITCHER_PICK: u32 = WM_APP + 100;

const SITE_ICON_PIXEL_SIZE: i32 = 64;
const SITE_ICON_STRIDE: i32 = SITE_ICON_PIXEL_SIZE * 4;
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
const MUSE_ICON: &[u8] = include_bytes!("../assets/site-icons/muse.bgra");
const GEMINI_ICON: &[u8] = include_bytes!("../assets/site-icons/gemini.bgra");
const CHATGPT_ICON: &[u8] = include_bytes!("../assets/site-icons/chatgpt.bgra");
const DEEPSEEK_ICON: &[u8] = include_bytes!("../assets/site-icons/deepseek.bgra");
const TELEGRAM_ICON: &[u8] = include_bytes!("../assets/site-icons/telegram.bgra");
const TODOIST_ICON: &[u8] = include_bytes!("../assets/site-icons/todoist.bgra");
const LITEMONITOR_ICON: &[u8] = include_bytes!("../assets/site-icons/litemonitor.bgra");

#[derive(Clone, Copy)]
struct CachedFavicon {
    file_len: u64,
    modified_nanos: u128,
    bitmap_ptr: usize,
}

static CUSTOM_FAVICON_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedFavicon>>> = OnceLock::new();

unsafe fn dispose_cached_favicon(entry: CachedFavicon) {
    if entry.bitmap_ptr != 0 {
        GdipDisposeImage(entry.bitmap_ptr as *mut GpImage);
    }
}

/// 进程退出执行 `GdiplusShutdown` 前显式释放所有缓存的 `GpBitmap`。
pub(crate) unsafe fn clear_favicon_cache() {
    if let Some(cache) = CUSTOM_FAVICON_CACHE.get() {
        let mut map = match cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for (_, entry) in map.drain() {
            dispose_cached_favicon(entry);
        }
    }
}

const BADGE_COLORS: [u32; 8] = [
    argb(0xFF, 0xE0, 0x7A, 0x4F),
    argb(0xFF, 0x55, 0xA8, 0x8F),
    argb(0xFF, 0x54, 0x7D, 0xC8),
    argb(0xFF, 0x71, 0x8F, 0xC8),
    argb(0xFF, 0x45, 0x8B, 0xAF),
    argb(0xFF, 0x7B, 0x88, 0x99),
    argb(0xFF, 0x8A, 0x72, 0xBD),
    argb(0xFF, 0xC0, 0x73, 0x89),
];

const fn bgr(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

struct SwitcherPalette {
    background_bgr: u32,
    border_bgr: u32,
    tile_bg_argb: u32,
    tile_border_argb: u32,
    selected_bg_argb: u32,
    selected_border_argb: u32,
    text_bgr: u32,
    muted_bgr: u32,
}

const LIGHT_PALETTE: SwitcherPalette = SwitcherPalette {
    background_bgr: bgr(0xF3, 0xF5, 0xF8),
    border_bgr: bgr(0xD8, 0xDE, 0xE6),
    tile_bg_argb: argb(0xFF, 0xFF, 0xFF, 0xFF),
    tile_border_argb: argb(0xFF, 0xE5, 0xE8, 0xEE),
    selected_bg_argb: argb(0xFF, 0xE8, 0xF0, 0xFE),
    selected_border_argb: argb(0xFF, 0x1A, 0x73, 0xE8),
    text_bgr: bgr(0x1F, 0x23, 0x28),
    muted_bgr: bgr(0x75, 0x7B, 0x84),
};

const DARK_PALETTE: SwitcherPalette = SwitcherPalette {
    background_bgr: bgr(0x1E, 0x22, 0x2A),
    border_bgr: bgr(0x30, 0x36, 0x42),
    tile_bg_argb: argb(0xFF, 0x27, 0x2C, 0x35),
    tile_border_argb: argb(0xFF, 0x35, 0x3B, 0x46),
    selected_bg_argb: argb(0xFF, 0x28, 0x38, 0x52),
    selected_border_argb: argb(0xFF, 0x60, 0xA5, 0xFA),
    text_bgr: bgr(0xF3, 0xF5, 0xF8),
    muted_bgr: bgr(0x9C, 0xA3, 0xAF),
};

fn palette_for(theme: Theme) -> &'static SwitcherPalette {
    match theme {
        Theme::Light => &LIGHT_PALETTE,
        Theme::Dark => &DARK_PALETTE,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SwitcherLayout {
    cols: usize,
    rows: usize,
    width: i32,
    height: i32,
    tile_w: i32,
    tile_h: i32,
    padding: i32,
    gap: i32,
    dpi: u32,
}

impl SwitcherLayout {
    fn tile_rect(&self, index: usize) -> RECT {
        let col = (index % self.cols) as i32;
        let row = (index / self.cols) as i32;
        let left = self.padding + col * (self.tile_w + self.gap);
        let top = self.padding + row * (self.tile_h + self.gap);
        RECT {
            left,
            top,
            right: left + self.tile_w,
            bottom: top + self.tile_h,
        }
    }

    fn index_at(&self, point: POINT, site_count: usize) -> Option<usize> {
        (0..site_count).find(|&index| {
            let rect = self.tile_rect(index);
            point.x >= rect.left
                && point.x < rect.right
                && point.y >= rect.top
                && point.y < rect.bottom
        })
    }
}

fn compute_layout(site_count: usize, panel_width: i32, dpi: u32) -> SwitcherLayout {
    let count = site_count.max(1);
    let padding = scale(12, dpi).max(6);
    let gap = scale(8, dpi).max(4);
    let ideal_tile_w = scale(96, dpi).max(64);
    let available_w = (panel_width - scale(32, dpi)).max(scale(160, dpi));

    let mut cols = if count <= 2 { 2 } else { 3 };
    if cols == 3 {
        let three_col_width = (available_w - padding * 2 - gap * 2) / 3;
        if three_col_width < scale(72, dpi) {
            cols = 2;
        }
    }
    cols = cols.min(count).max(1);
    let rows = count.div_ceil(cols);
    let natural_w = padding * 2 + cols as i32 * ideal_tile_w + (cols as i32 - 1) * gap;
    let width = natural_w
        .min(available_w)
        .max(padding * 2 + gap + cols as i32 * scale(44, dpi));
    let tile_w = ((width - padding * 2 - (cols as i32 - 1) * gap) / cols as i32).max(1);
    let tile_h = scale(76, dpi).max(48);
    let height = padding * 2 + rows as i32 * tile_h + (rows as i32 - 1) * gap;

    SwitcherLayout {
        cols,
        rows,
        width,
        height,
        tile_w,
        tile_h,
        padding,
        gap,
        dpi,
    }
}

fn navigation_target(index: usize, dx: i32, dy: i32, site_count: usize, cols: usize) -> usize {
    if site_count == 0 {
        return 0;
    }
    let cols = cols.max(1);
    let rows = site_count.div_ceil(cols);
    let index = index.min(site_count - 1);
    let row = (index / cols) as i32;
    let col = (index % cols) as i32;
    let target_row = (row + dy).clamp(0, rows as i32 - 1);
    let target_col = (col + dx).clamp(0, cols as i32 - 1);
    let row_start = target_row as usize * cols;
    let row_len = (site_count - row_start).min(cols);
    row_start + (target_col as usize).min(row_len.saturating_sub(1))
}

pub(crate) fn site_initial(site: &SiteEntry) -> char {
    site.name
        .trim()
        .chars()
        .next()
        .or_else(|| site.url.trim().chars().next())
        .unwrap_or('?')
        .to_uppercase()
        .next()
        .unwrap_or('?')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SiteIcon {
    Muse,
    Gemini,
    ChatGpt,
    DeepSeek,
    Telegram,
    Todoist,
    LiteMonitor,
    Initial,
}

fn site_host(url: &str) -> String {
    let lower = url.trim().to_ascii_lowercase();
    let authority = lower
        .split_once("://")
        .map_or(lower.as_str(), |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    host.split(':').next().unwrap_or_default().to_string()
}

pub(crate) fn favicon_cache_path(url: &str) -> Option<PathBuf> {
    let host = site_host(url);
    if host.is_empty() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    host.hash(&mut hasher);
    let hash = hasher.finish();
    Some(
        crate::config::config_path()
            .with_file_name("favicons")
            .join(format!("{hash:016x}.png")),
    )
}

pub(crate) unsafe fn draw_custom_favicon(
    graphics: *mut GpGraphics,
    rect: &RECT,
    path: &Path,
) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let file_len = meta.len();
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let cache = CUSTOM_FAVICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = match cache.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(entry) = map.get(path) {
        if entry.file_len == file_len
            && entry.modified_nanos == modified_nanos
            && entry.bitmap_ptr != 0
        {
            let mut prev_offset = PixelOffsetModeDefault;
            let _ = GdipGetPixelOffsetMode(graphics, &mut prev_offset);
            GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
            GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
            GdipDrawImageRectI(
                graphics,
                entry.bitmap_ptr as *mut GpImage,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            );
            GdipSetPixelOffsetMode(graphics, prev_offset);
            return true;
        }
    }

    let mut bitmap: *mut GpBitmap = null_mut();
    let path_wide = to_wide(&path.to_string_lossy());
    if GdipCreateBitmapFromFile(path_wide.as_ptr(), &mut bitmap) != 0 || bitmap.is_null() {
        return false;
    }
    if let Some(old) = map.remove(path) {
        dispose_cached_favicon(old);
    }
    if map.len() >= 64 {
        for (_, old) in map.drain() {
            dispose_cached_favicon(old);
        }
    }
    map.insert(
        path.to_path_buf(),
        CachedFavicon {
            file_len,
            modified_nanos,
            bitmap_ptr: bitmap as usize,
        },
    );
    let mut prev_offset = PixelOffsetModeDefault;
    let _ = GdipGetPixelOffsetMode(graphics, &mut prev_offset);
    GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
    GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
    GdipDrawImageRectI(
        graphics,
        bitmap as *mut GpImage,
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    );
    GdipSetPixelOffsetMode(graphics, prev_offset);
    true
}

fn host_has_label(host: &str, label: &str) -> bool {
    host.split('.').any(|part| part == label)
}

pub(crate) fn site_icon(site: &SiteEntry) -> SiteIcon {
    let name = site.name.trim().to_ascii_lowercase();
    let host = site_host(&site.url);
    if name.contains("telegram") || host_has_label(&host, "telegram") || host == "t.me" {
        SiteIcon::Telegram
    } else if name.contains("gemini") || host_has_label(&host, "gemini") {
        SiteIcon::Gemini
    } else if name.contains("chatgpt")
        || host_has_label(&host, "chatgpt")
        || host_has_label(&host, "openai")
    {
        SiteIcon::ChatGpt
    } else if name.contains("deepseek") || host_has_label(&host, "deepseek") {
        SiteIcon::DeepSeek
    } else if name.contains("muse") || host_has_label(&host, "muse") {
        SiteIcon::Muse
    } else if name.contains("todoist") || host_has_label(&host, "todoist") {
        SiteIcon::Todoist
    } else if name.contains("litemonitor") || name.contains("lite monitor") {
        SiteIcon::LiteMonitor
    } else {
        SiteIcon::Initial
    }
}

pub(crate) fn badge_color(site: &SiteEntry) -> u32 {
    let mut hash = 0x811C_9DC5u32;
    for byte in site.name.as_bytes().iter().chain(site.url.as_bytes()) {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    BADGE_COLORS[hash as usize % BADGE_COLORS.len()]
}

fn badge_fill_color(site: &SiteEntry) -> u32 {
    if site_icon(site) == SiteIcon::Initial {
        badge_color(site)
    } else {
        argb(0xFF, 0xFF, 0xFF, 0xFF)
    }
}

fn site_icon_bytes(icon: SiteIcon) -> Option<&'static [u8]> {
    match icon {
        SiteIcon::Muse => Some(MUSE_ICON),
        SiteIcon::Gemini => Some(GEMINI_ICON),
        SiteIcon::ChatGpt => Some(CHATGPT_ICON),
        SiteIcon::DeepSeek => Some(DEEPSEEK_ICON),
        SiteIcon::Telegram => Some(TELEGRAM_ICON),
        SiteIcon::Todoist => Some(TODOIST_ICON),
        SiteIcon::LiteMonitor => Some(LITEMONITOR_ICON),
        SiteIcon::Initial => None,
    }
}

struct SwitcherState {
    controller_hwnd: HWND,
    sites: Vec<SiteEntry>,
    selected: usize,
    layout: SwitcherLayout,
    theme: Theme,
    tracking_leave: bool,
}

pub struct TabSwitcher {
    hwnd: HWND,
    state_ptr: *mut SwitcherState,
}

impl TabSwitcher {
    pub fn create(controller_hwnd: HWND) -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(null_mut());
            let class_name = to_wide("TopHoverPanelTabSwitcher");
            let mut window_class: WNDCLASSEXW = std::mem::zeroed();
            window_class.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            window_class.lpfnWndProc = Some(switcher_wnd_proc);
            window_class.hInstance = hinst;
            window_class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            window_class.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&window_class);

            let state = Box::new(SwitcherState {
                controller_hwnd,
                sites: Vec::new(),
                selected: 0,
                layout: compute_layout(0, 400, 96),
                theme: Theme::Light,
                tracking_leave: false,
            });
            let state_ptr = Box::into_raw(state);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                to_wide("TopHoverPanelSwitcher").as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                hinst,
                state_ptr as *mut _,
            );
            if hwnd.is_null() {
                drop(Box::from_raw(state_ptr));
                return None;
            }

            let corner_pref: i32 = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &corner_pref as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let disable_transitions: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                &disable_transitions as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            Some(Self { hwnd, state_ptr })
        }
    }

    pub fn show(
        &mut self,
        sites: &[SiteEntry],
        selected: usize,
        geom: &PanelGeometry,
        mon_top: i32,
        theme: Theme,
    ) {
        if sites.is_empty() {
            self.hide();
            return;
        }
        unsafe {
            let state = &mut *self.state_ptr;
            state.sites = sites.to_vec();
            state.selected = selected.min(sites.len() - 1);
            state.layout = compute_layout(sites.len(), geom.vis_w, geom.dpi);
            state.theme = theme;
            state.tracking_leave = false;

            let web_top = mon_top + geom.tab_bar_h;
            let web_h = (geom.vis_h - geom.tab_bar_h).max(1);
            let margin = scale(8, geom.dpi);
            let x = geom.vis_x + (geom.vis_w - state.layout.width) / 2;
            let y = web_top + (web_h - state.layout.height) / 2;
            let x = x.clamp(
                geom.vis_x + margin,
                (geom.vis_x + geom.vis_w - state.layout.width - margin).max(geom.vis_x + margin),
            );
            let y = y.clamp(
                web_top + margin,
                (web_top + web_h - state.layout.height - margin).max(web_top + margin),
            );

            let border_color = palette_for(theme).border_bgr;
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_BORDER_COLOR as u32,
                &border_color as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                state.layout.width,
                state.layout.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, null_mut(), 0);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn hide(&self) {
        unsafe {
            if !self.hwnd.is_null() {
                windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { !self.hwnd.is_null() && IsWindowVisible(self.hwnd) != 0 }
    }

    pub fn refresh(&self) {
        unsafe {
            if !self.hwnd.is_null() && IsWindowVisible(self.hwnd) != 0 {
                InvalidateRect(self.hwnd, null_mut(), 0);
                UpdateWindow(self.hwnd);
            }
        }
    }

    /// 主题切换后同步配色（下一次 show 也会带上新主题，这里保证已存在的窗口立即更新）。
    pub fn set_theme(&mut self, theme: Theme) {
        unsafe {
            let state = &mut *self.state_ptr;
            if state.theme != theme {
                state.theme = theme;
                let border_color = palette_for(theme).border_bgr;
                let _ = DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWA_BORDER_COLOR as u32,
                    &border_color as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
                if self.is_visible() {
                    InvalidateRect(self.hwnd, null_mut(), 0);
                }
            }
        }
    }

    pub fn move_selection(&mut self, dx: i32, dy: i32) {
        unsafe {
            let state = &mut *self.state_ptr;
            let next =
                navigation_target(state.selected, dx, dy, state.sites.len(), state.layout.cols);
            if next != state.selected {
                state.selected = next;
                InvalidateRect(self.hwnd, null_mut(), 0);
                UpdateWindow(self.hwnd);
            }
        }
    }

    pub fn selected_index(&self) -> usize {
        unsafe { (*self.state_ptr).selected }
    }
}

impl Drop for TabSwitcher {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            if !self.state_ptr.is_null() {
                drop(Box::from_raw(self.state_ptr));
                self.state_ptr = null_mut();
            }
        }
    }
}

unsafe extern "system" fn switcher_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let create = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        return 0;
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SwitcherState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_NCHITTEST => HTCLIENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                state.tracking_leave = true;
            }
            let point = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            if let Some(index) = state.layout.index_at(point, state.sites.len()) {
                if index != state.selected {
                    state.selected = index;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            0
        }
        WM_LBUTTONUP => {
            let point = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            if let Some(index) = state.layout.index_at(point, state.sites.len()) {
                PostMessageW(state.controller_hwnd, WM_SWITCHER_PICK, index, 0);
            }
            0
        }
        WM_PAINT => {
            paint_switcher(hwnd, state);
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_switcher(hwnd: HWND, state: &SwitcherState) {
    let mut paint: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut paint);
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut client);
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);

    let memory_dc = CreateCompatibleDC(dc);
    let bitmap = CreateCompatibleBitmap(dc, width, height);
    let old_bitmap = SelectObject(memory_dc, bitmap);
    paint_switcher_into_dc(memory_dc, width, height, state);
    BitBlt(dc, 0, 0, width, height, memory_dc, 0, 0, SRCCOPY);
    SelectObject(memory_dc, old_bitmap);
    DeleteObject(bitmap);
    DeleteDC(memory_dc);
    EndPaint(hwnd, &paint);
}

unsafe fn paint_switcher_into_dc(dc: HDC, width: i32, height: i32, state: &SwitcherState) {
    let palette = palette_for(state.theme);
    let background = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    let brush = CreateSolidBrush(palette.background_bgr);
    FillRect(dc, &background, brush);
    DeleteObject(brush);

    let mut graphics: *mut GpGraphics = null_mut();
    let mut custom_icon_drawn = vec![false; state.sites.len()];
    if GdipCreateFromHDC(dc, &mut graphics) == 0 && !graphics.is_null() {
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        let radius = (10.0 * state.layout.dpi as f32 / 96.0).max(5.0);
        for (index, site) in state.sites.iter().enumerate() {
            let tile = state.layout.tile_rect(index);
            let selected = index == state.selected;
            let fill = if selected {
                palette.selected_bg_argb
            } else {
                palette.tile_bg_argb
            };
            let border = if selected {
                palette.selected_border_argb
            } else {
                palette.tile_border_argb
            };
            draw_round_rect(
                graphics,
                &tile,
                radius,
                Some(fill),
                Some(border),
                if selected { 2.0 } else { 1.0 },
            );

            let badge_size = scale(28, state.layout.dpi);
            let badge_left = (tile.left + tile.right - badge_size) / 2;
            let badge_top = tile.top + scale(12, state.layout.dpi);
            let badge = RECT {
                left: badge_left,
                top: badge_top,
                right: badge_left + badge_size,
                bottom: badge_top + badge_size,
            };
            let icon = site_icon(site);
            let badge_radius = (8.0 * state.layout.dpi as f32 / 96.0).max(4.0);
            let custom_path = if icon == SiteIcon::Initial {
                favicon_cache_path(&site.url).filter(|p| p.is_file())
            } else {
                None
            };
            if let Some(path) = custom_path {
                draw_round_rect(
                    graphics,
                    &badge,
                    badge_radius,
                    Some(argb(0xFF, 0xFF, 0xFF, 0xFF)),
                    None,
                    1.0,
                );
                let inset = scale(2, state.layout.dpi);
                let icon_rect = RECT {
                    left: badge.left + inset,
                    top: badge.top + inset,
                    right: badge.right - inset,
                    bottom: badge.bottom - inset,
                };
                if draw_custom_favicon(graphics, &icon_rect, &path) {
                    custom_icon_drawn[index] = true;
                } else {
                    draw_round_rect(
                        graphics,
                        &badge,
                        badge_radius,
                        Some(badge_color(site)),
                        None,
                        1.0,
                    );
                }
            } else {
                draw_round_rect(
                    graphics,
                    &badge,
                    badge_radius,
                    Some(badge_fill_color(site)),
                    None,
                    1.0,
                );
                draw_site_icon(graphics, &badge, icon);
            }
        }
        GdipDeleteGraphics(graphics);
    }

    SetBkMode(dc, TRANSPARENT as i32);
    let name_font = create_switcher_font(12, state.layout.dpi, true);
    let badge_font = create_switcher_font(14, state.layout.dpi, true);
    let number_font = create_switcher_font(9, state.layout.dpi, false);

    for (index, site) in state.sites.iter().enumerate() {
        let tile = state.layout.tile_rect(index);
        let badge_size = scale(28, state.layout.dpi);
        let badge_left = (tile.left + tile.right - badge_size) / 2;
        let badge_top = tile.top + scale(12, state.layout.dpi);
        let mut badge_rect = RECT {
            left: badge_left,
            top: badge_top,
            right: badge_left + badge_size,
            bottom: badge_top + badge_size,
        };
        if site_icon(site) == SiteIcon::Initial
            && !custom_icon_drawn.get(index).copied().unwrap_or(false)
        {
            let old_font = SelectObject(dc, badge_font);
            SetTextColor(dc, 0x00FF_FFFF);
            let mut initial = to_wide(&site_initial(site).to_string());
            DrawTextW(
                dc,
                initial.as_mut_ptr(),
                -1,
                &mut badge_rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SelectObject(dc, old_font);
        }

        if index < 9 {
            let old_number_font = SelectObject(dc, number_font);
            SetTextColor(dc, palette.muted_bgr);
            let mut number_rect = RECT {
                left: tile.right - scale(25, state.layout.dpi),
                top: tile.top + scale(6, state.layout.dpi),
                right: tile.right - scale(8, state.layout.dpi),
                bottom: tile.top + scale(21, state.layout.dpi),
            };
            let mut number = to_wide(&(index + 1).to_string());
            DrawTextW(
                dc,
                number.as_mut_ptr(),
                -1,
                &mut number_rect,
                DT_RIGHT | DT_TOP | DT_SINGLELINE,
            );
            SelectObject(dc, old_number_font);
        }

        let old_name_font = SelectObject(dc, name_font);
        SetTextColor(dc, palette.text_bgr);
        let mut name_rect = RECT {
            left: tile.left + scale(7, state.layout.dpi),
            top: badge_top + badge_size + scale(5, state.layout.dpi),
            right: tile.right - scale(7, state.layout.dpi),
            bottom: tile.bottom - scale(6, state.layout.dpi),
        };
        let mut name = to_wide(&site.name);
        DrawTextW(
            dc,
            name.as_mut_ptr(),
            -1,
            &mut name_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, old_name_font);
    }

    DeleteObject(name_font);
    DeleteObject(badge_font);
    DeleteObject(number_font);
}

pub(crate) unsafe fn draw_site_icon(graphics: *mut GpGraphics, badge: &RECT, icon: SiteIcon) {
    let Some(bytes) = site_icon_bytes(icon) else {
        return;
    };
    let mut bitmap: *mut GpBitmap = null_mut();
    if GdipCreateBitmapFromScan0(
        SITE_ICON_PIXEL_SIZE,
        SITE_ICON_PIXEL_SIZE,
        SITE_ICON_STRIDE,
        PIXEL_FORMAT_32BPP_ARGB,
        bytes.as_ptr(),
        &mut bitmap,
    ) != 0
        || bitmap.is_null()
    {
        return;
    }
    GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
    GdipDrawImageRectI(
        graphics,
        bitmap as *mut GpImage,
        badge.left,
        badge.top,
        badge.right - badge.left,
        badge.bottom - badge.top,
    );
    GdipDisposeImage(bitmap as *mut GpImage);
}

/// 纯 GDI+ 阶段绘制站点图标或圆角首字母徽章底；若需在释放 `GpGraphics` 后绘制首字母文字，返回 `Some(char)`。
pub(crate) unsafe fn draw_site_icon_badge_gp(
    graphics: *mut GpGraphics,
    site: &SiteEntry,
    rect: &RECT,
) -> Option<char> {
    let icon = site_icon(site);
    if icon != SiteIcon::Initial {
        draw_site_icon(graphics, rect, icon);
        return None;
    }
    if let Some(path) = favicon_cache_path(&site.url) {
        if draw_custom_favicon(graphics, rect, &path) {
            return None;
        }
    }
    let w = (rect.right - rect.left).max(1) as f32;
    let h = (rect.bottom - rect.top).max(1) as f32;
    let r = (h * 0.28).max(2.0);
    let d = (r * 2.0).min(w).min(h);
    let x = rect.left as f32;
    let y = rect.top as f32;
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(badge_color(site), &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(graphics, brush as *mut GpBrush, path);
            GdipDeleteBrush(brush as *mut GpBrush);
        }
        GdipDeletePath(path);
    }
    Some(site_initial(site))
}

/// 纯 GDI 阶段绘制站点首字母（须在 `GdipDeleteGraphics` 之后调用，完整支持非 BMP UTF-16 字符）。
pub(crate) unsafe fn draw_site_initial_text(
    hdc: HDC,
    rect: &RECT,
    ch: char,
    badge_font: HFONT,
) {
    let mut buf = [0u16; 2];
    let units = ch.encode_utf16(&mut buf);
    let old_mode = SetBkMode(hdc, TRANSPARENT as i32);
    let old_color = SetTextColor(hdc, 0x00FF_FFFF);
    let old_font = SelectObject(hdc, badge_font);
    let mut text_rc = *rect;
    DrawTextW(
        hdc,
        units.as_ptr(),
        units.len() as i32,
        &mut text_rc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old_font);
    SetTextColor(hdc, old_color);
    SetBkMode(hdc, old_mode);
}

unsafe fn create_switcher_font(dip: i32, dpi: u32, bold: bool) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, dip, bold)
}

unsafe fn draw_round_rect(
    graphics: *mut GpGraphics,
    rect: &RECT,
    radius: f32,
    fill: Option<u32>,
    border: Option<u32>,
    border_width: f32,
) {
    let width = (rect.right - rect.left) as f32;
    let height = (rect.bottom - rect.top) as f32;
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let d = (radius * 2.0).clamp(1.0, width.min(height));
    let x = rect.left as f32;
    let y = rect.top as f32;
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return;
    }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + width - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + width - d, y + height - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + height - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);

    if let Some(color) = fill {
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(graphics, brush as *mut GpBrush, path);
            GdipDeleteBrush(brush as *mut GpBrush);
        }
    }
    if let Some(color) = border {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(color, border_width, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(graphics, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str, url: &str) -> SiteEntry {
        SiteEntry {
            name: name.to_string(),
            url: url.to_string(),
            hotkey: None,
            auto_focus: true,
        }
    }

    #[test]
    fn layout_adapts_columns_to_site_count_and_panel_width() {
        assert_eq!(compute_layout(2, 400, 96).cols, 2);
        assert_eq!(compute_layout(3, 400, 96).cols, 3);
        assert_eq!(compute_layout(6, 400, 96).cols, 3);
        assert_eq!(compute_layout(9, 400, 96).cols, 3);
        assert_eq!(compute_layout(12, 400, 96).cols, 3);
        assert_eq!(compute_layout(6, 220, 96).cols, 2);

        let layout = compute_layout(12, 400, 96);
        assert_eq!(layout.rows, 4);
        let last = layout.tile_rect(11);
        assert!(last.right <= layout.width);
        assert!(last.bottom <= layout.height);
        assert!(layout.tile_rect(0).left >= layout.padding);
    }

    #[test]
    fn navigation_clamps_in_incomplete_last_row() {
        assert_eq!(navigation_target(1, 0, 1, 5, 3), 4);
        assert_eq!(navigation_target(2, 0, 1, 5, 3), 4);
        assert_eq!(navigation_target(3, 1, 0, 5, 3), 4);
        assert_eq!(navigation_target(4, -1, 0, 5, 3), 3);
        assert_eq!(navigation_target(4, 0, -1, 5, 3), 1);
        assert_eq!(navigation_target(0, -1, -1, 5, 3), 0);
    }

    #[test]
    fn badge_colors_and_unicode_initials_are_stable() {
        let claude = site("Claude", "https://claude.ai");
        let chinese = site("中文站", "https://example.com");
        let claude_same = site("Claude", "https://claude.ai");
        assert_eq!(badge_color(&claude), badge_color(&claude_same));
        assert_eq!(site_initial(&claude), 'C');
        assert_eq!(site_initial(&chinese), '中');
        assert_eq!(site_initial(&site("", "")), '?');
    }

    #[test]
    fn site_icons_match_names_and_hosts_without_case_sensitivity() {
        assert_eq!(
            site_icon(&site("Telegram Web", "https://example.com")),
            SiteIcon::Telegram
        );
        assert_eq!(
            site_icon(&site("Workspace", "https://www.gemini.google.com/chat")),
            SiteIcon::Gemini
        );
        assert_eq!(
            site_icon(&site("Assistant", "https://chat.openai.com")),
            SiteIcon::ChatGpt
        );
        assert_eq!(
            site_icon(&site("DeepSeek", "https://deepseek.com")),
            SiteIcon::DeepSeek
        );
        assert_eq!(
            site_icon(&site("Studio", "https://muse.ai/projects")),
            SiteIcon::Muse
        );
        assert_eq!(
            site_icon(&site("Telegram", "https://t.me/example")),
            SiteIcon::Telegram
        );
        assert_eq!(
            site_icon(&site("Tasks", "https://app.todoist.com/app/today")),
            SiteIcon::Todoist
        );
        assert_eq!(
            site_icon(&site("Todoist", "http://localhost")),
            SiteIcon::Todoist
        );
        assert_eq!(
            site_icon(&site("Lite Monitor", "http://192.168.10.14:9180")),
            SiteIcon::LiteMonitor
        );
        assert_eq!(
            site_icon(&site("LiteMonitor", "http://localhost")),
            SiteIcon::LiteMonitor
        );
        assert_eq!(
            site_icon(&site("Unknown", "https://example.com")),
            SiteIcon::Initial
        );
    }

    #[test]
    fn embedded_site_icons_have_complete_argb_buffers() {
        for icon in [
            SiteIcon::Muse,
            SiteIcon::Gemini,
            SiteIcon::ChatGpt,
            SiteIcon::DeepSeek,
            SiteIcon::Telegram,
            SiteIcon::Todoist,
            SiteIcon::LiteMonitor,
        ] {
            assert_eq!(
                site_icon_bytes(icon).map(<[u8]>::len),
                Some((SITE_ICON_PIXEL_SIZE * SITE_ICON_STRIDE) as usize)
            );
        }
        assert!(site_icon_bytes(SiteIcon::Initial).is_none());
    }
}

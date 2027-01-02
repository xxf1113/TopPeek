use crate::animator::SiteSnapshot;
use crate::config::{SiteEntry, Theme};
use crate::monitor::PanelGeometry;
use crate::tab_switcher::{
    draw_custom_favicon, draw_site_icon, favicon_cache_path, site_icon, SiteIcon,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, InvalidateRect,
    LineTo, MoveToEx, ReleaseDC, SelectObject, SetBkMode, SetTextColor, UpdateWindow, DT_CALCRECT,
    DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC, HFONT, PAINTSTRUCT,
    PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipDeletePen, GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawLines, GdipDrawPath,
    GdipDrawPolygon, GdipFillPath, GdipFillPolygon, GdipSetPenEndCap, GdipSetPenLineJoin,
    GdipSetPenStartCap, GdipSetSmoothingMode, GpBrush, GpGraphics, GpPath, GpPen, GpSolidFill,
    LineCapRound, LineJoinRound, PointF, SmoothingModeAntiAlias, UnitPixel,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTM_NEWTOOLRECTW, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP,
    TTS_NOPREFIX, TTTOOLINFOW, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, IsWindowVisible,
    KillTimer, LoadCursorW, PostMessageW, RegisterClassExW, SendMessageW, SetCursor, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, CREATESTRUCTW, GWLP_USERDATA, HTCLIENT,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_SIZEWE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_CREATE, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_TAB_SWITCH_SITE: u32 = WM_APP + 20;
pub const WM_TAB_REFRESH: u32 = WM_APP + 21;
pub const WM_TAB_TOGGLE_PIN: u32 = WM_APP + 22;
pub const WM_TAB_HIDE_NOW: u32 = WM_APP + 23;
pub const WM_TAB_NARROW: u32 = WM_APP + 24;
pub const WM_TAB_WIDEN: u32 = WM_APP + 25;
pub const WM_TAB_OPEN_SETTINGS: u32 = WM_APP + 26;
pub const WM_TAB_BEGIN_DRAG: u32 = WM_APP + 27;
pub const WM_TAB_BEGIN_REORDER: u32 = WM_APP + 28;
pub const WM_TAB_CONTEXT_MENU: u32 = WM_APP + 29;
pub const WM_TAB_ADJUST_OPACITY: u32 = WM_APP + 30;
pub const WM_TAB_ADJUST_WIDTH: u32 = WM_APP + 36;
pub const WM_TAB_OVERFLOW_MENU: u32 = WM_APP + 37;
const MK_CONTROL_FLAG: usize = 0x0008;
const TIMER_OPACITY_HINT: usize = 1;
const TIMER_PILL_ANIM: usize = 2;
const TIMER_LOADING_ANIM: usize = 3;
const PILL_ANIM_DURATION_MS: f32 = 150.0;

const fn bgr(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

struct Palette {
    bg_bgr: u32,
    outer_border_bgr: u32,
    bottom_divider_bgr: u32,
    seg_bg_argb: u32,
    tab_active_bg_argb: u32,
    tab_active_border_argb: u32,
    tab_active_shadow_argb: u32,
    tab_hover_bg_argb: u32,
    tab_drag_border_argb: u32,
    tab_text_active_bgr: u32,
    tab_text_inactive_bgr: u32,
    icon_stroke_argb: u32,
    icon_stroke_hover_argb: u32,
    icon_hover_bg_argb: u32,
    pin_active_bg_argb: u32,
    pin_active_stroke_argb: u32,
    close_hover_bg_argb: u32,
    close_hover_stroke_argb: u32,
    group_divider_argb: u32,
    grip_idle_bgr: u32,
    grip_hover_bgr: u32,
}

const LIGHT_PALETTE: Palette = Palette {
    bg_bgr: bgr(0xF3, 0xF5, 0xF8),
    outer_border_bgr: bgr(0xD8, 0xDE, 0xE6),
    bottom_divider_bgr: bgr(0xE5, 0xE8, 0xEE),
    seg_bg_argb: argb(0xFF, 0xE6, 0xE9, 0xEF),
    tab_active_bg_argb: argb(0xFF, 0xFF, 0xFF, 0xFF),
    tab_active_border_argb: argb(0xFF, 0xDC, 0xE1, 0xE8),
    tab_active_shadow_argb: argb(0x16, 0x0F, 0x17, 0x2A),
    tab_hover_bg_argb: argb(0xFF, 0xEC, 0xEF, 0xF4),
    tab_drag_border_argb: argb(0xFF, 0x1A, 0x73, 0xE8),
    tab_text_active_bgr: bgr(0x1F, 0x23, 0x28),
    tab_text_inactive_bgr: bgr(0x5F, 0x63, 0x68),
    icon_stroke_argb: argb(0xFF, 0x5F, 0x65, 0x6D),
    icon_stroke_hover_argb: argb(0xFF, 0x1F, 0x23, 0x28),
    icon_hover_bg_argb: argb(0xFF, 0xE4, 0xE8, 0xEE),
    pin_active_bg_argb: argb(0xFF, 0xE8, 0xF0, 0xFE),
    pin_active_stroke_argb: argb(0xFF, 0x1A, 0x73, 0xE8),
    close_hover_bg_argb: argb(0xFF, 0xFD, 0xEC, 0xEC),
    close_hover_stroke_argb: argb(0xFF, 0xD9, 0x30, 0x25),
    group_divider_argb: argb(0xFF, 0xDD, 0xE1, 0xE8),
    grip_idle_bgr: bgr(0xCB, 0xD2, 0xDC),
    grip_hover_bgr: bgr(0x5F, 0x63, 0x68),
};

const DARK_PALETTE: Palette = Palette {
    bg_bgr: bgr(0x18, 0x1A, 0x1F),
    outer_border_bgr: bgr(0x30, 0x36, 0x42),
    bottom_divider_bgr: bgr(0x2A, 0x2F, 0x3A),
    seg_bg_argb: argb(0xFF, 0x21, 0x25, 0x2E),
    tab_active_bg_argb: argb(0xFF, 0x2D, 0x33, 0x40),
    tab_active_border_argb: argb(0xFF, 0x3E, 0x46, 0x56),
    tab_active_shadow_argb: argb(0x30, 0x00, 0x00, 0x00),
    tab_hover_bg_argb: argb(0xFF, 0x28, 0x2D, 0x38),
    tab_drag_border_argb: argb(0xFF, 0x60, 0xA5, 0xFA),
    tab_text_active_bgr: bgr(0xF8, 0xFA, 0xFC),
    tab_text_inactive_bgr: bgr(0x9C, 0xA3, 0xAF),
    icon_stroke_argb: argb(0xFF, 0x8E, 0x96, 0xA4),
    icon_stroke_hover_argb: argb(0xFF, 0xF8, 0xFA, 0xFC),
    icon_hover_bg_argb: argb(0xFF, 0x2D, 0x33, 0x3B),
    pin_active_bg_argb: argb(0xFF, 0x3B, 0x2F, 0x14),
    pin_active_stroke_argb: argb(0xFF, 0xF5, 0x9E, 0x0B),
    close_hover_bg_argb: argb(0xFF, 0x4B, 0x1D, 0x1D),
    close_hover_stroke_argb: argb(0xFF, 0xF8, 0x71, 0x71),
    group_divider_argb: argb(0xFF, 0x32, 0x39, 0x46),
    grip_idle_bgr: bgr(0x30, 0x36, 0x42),
    grip_hover_bgr: bgr(0xF8, 0xFA, 0xFC),
};

fn palette_for(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Light => &LIGHT_PALETTE,
        Theme::Dark => &DARK_PALETTE,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    Site(usize),
    Overflow,
    Narrow,
    Widen,
    Refresh,
    Pin,
    Hide,
    Settings,
    ResizeLeft,
    ResizeRight,
}

#[derive(Clone)]
enum TabIcon {
    Builtin(SiteIcon),
    Custom(PathBuf),
}

#[derive(Clone)]
struct ButtonRect {
    rect: RECT,
    icon: Option<TabIcon>,
    target: HitTarget,
}

struct TabBarState {
    controller_hwnd: HWND,
    tooltip_hwnd: HWND,
    tooltip_registered: bool,
    tooltip_site_count: usize,
    sites: Vec<SiteEntry>,
    active_index: usize,
    pinned: bool,
    theme: Theme,
    dpi: u32,
    hover: Option<HitTarget>,
    dragging_site: Option<usize>,
    tracking_leave: bool,
    seg_rect: Option<RECT>,
    divider_x: Option<i32>,
    buttons: Vec<ButtonRect>,
    width: i32,
    height: i32,
    status_hint: Option<String>,
    muted_sites: Vec<bool>,
    site_zooms: HashMap<String, u16>,
    overflow_from: Option<usize>,
    loading: bool,
    loading_phase: f32,
    loading_alpha: f32,
    loading_last_tick: Option<std::time::Instant>,
    pill_from_l: f32,
    pill_from_r: f32,
    pill_to_l: f32,
    pill_to_r: f32,
    pill_cur_l: f32,
    pill_cur_r: f32,
    pill_anim_start: Option<std::time::Instant>,
    pill_valid: bool,
}

pub struct TabBar {
    hwnd: HWND,
    state_ptr: *mut TabBarState,
    /// true = 作为 WebView2 宿主面板的 WS_CHILD 子窗口（原位布局，不再独立移动）
    is_child: bool,
}

impl TabBar {
    pub fn create(
        controller_hwnd: HWND,
        sites: &[SiteEntry],
        dpi: u32,
        theme: Theme,
    ) -> Option<Self> {
        Self::create_inner(null_mut(), controller_hwnd, sites, dpi, theme)
    }

    /// WebView2 宿主模式：顶栏提为宿主面板的独立 WS_CHILD 子窗口，避免被网页子 HWND 盖住。
    pub fn create_child(
        parent_hwnd: HWND,
        controller_hwnd: HWND,
        sites: &[SiteEntry],
        dpi: u32,
        theme: Theme,
    ) -> Option<Self> {
        Self::create_inner(parent_hwnd, controller_hwnd, sites, dpi, theme)
    }

    fn create_inner(
        child_parent: HWND,
        controller_hwnd: HWND,
        sites: &[SiteEntry],
        dpi: u32,
        theme: Theme,
    ) -> Option<Self> {
        let is_child = !child_parent.is_null();
        unsafe {
            let hinst = GetModuleHandleW(null_mut());
            let class_name = to_wide("TopHoverPanelTabBar");

            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(tabbar_wnd_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);

            let state = Box::new(TabBarState {
                controller_hwnd,
                tooltip_hwnd: null_mut(),
                tooltip_registered: false,
                tooltip_site_count: 0,
                sites: sites.to_vec(),
                active_index: 0,
                pinned: false,
                theme,
                dpi,
                hover: None,
                dragging_site: None,
                tracking_leave: false,
                seg_rect: None,
                divider_x: None,
                buttons: Vec::new(),
                width: 600,
                height: 40,
                status_hint: None,
                muted_sites: Vec::new(),
                site_zooms: HashMap::new(),
                overflow_from: None,
                loading: false,
                loading_phase: 0.0,
                loading_alpha: 0.0,
                loading_last_tick: None,
                pill_from_l: 0.0,
                pill_from_r: 0.0,
                pill_to_l: 0.0,
                pill_to_r: 0.0,
                pill_cur_l: 0.0,
                pill_cur_r: 0.0,
                pill_anim_start: None,
                pill_valid: false,
            });
            let state_ptr = Box::into_raw(state);

            let (ex_style, style, parent, y) = if is_child {
                (0, WS_CHILD | WS_CLIPSIBLINGS, child_parent, 0)
            } else {
                (
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    WS_POPUP,
                    null_mut(),
                    -200,
                )
            };
            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                to_wide("TopHoverPanelBar").as_ptr(),
                style,
                0,
                y,
                600,
                40,
                parent,
                null_mut(),
                hinst,
                state_ptr as *mut _,
            );

            if hwnd.is_null() {
                drop(Box::from_raw(state_ptr));
                return None;
            }

            if !is_child {
                let nc_policy: i32 = DWMNCRP_DISABLED;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_NCRENDERING_POLICY as u32,
                    &nc_policy as *const i32 as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
                let corner_pref: i32 = DWMWCP_DONOTROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    &corner_pref as *const i32 as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
            }

            let tt = CreateWindowExW(
                WS_EX_TOPMOST,
                to_wide("tooltips_class32").as_ptr(),
                null_mut(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                0,
                0,
                0,
                0,
                hwnd,
                null_mut(),
                hinst,
                null_mut(),
            );
            if !tt.is_null() {
                SetWindowPos(
                    tt,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                (*state_ptr).tooltip_hwnd = tt;
            }

            Some(Self {
                hwnd,
                state_ptr,
                is_child,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn update_data(
        &mut self,
        sites: &[SiteEntry],
        active_index: usize,
        pinned: bool,
        dpi: u32,
        theme: Theme,
    ) {
        unsafe {
            let state = &mut *self.state_ptr;
            let old_active = state.active_index;
            let old_site_count = state.sites.len();
            let old_span = if state.pill_valid {
                Some((state.pill_cur_l, state.pill_cur_r))
            } else {
                active_tab_span(state)
            };
            state.sites = sites.to_vec();
            state.active_index = active_index;
            state.pinned = pinned;
            state.dpi = dpi;
            state.theme = theme;
            recompute_layout(state);
            let new_span = active_tab_span(state);
            let visible = IsWindowVisible(self.hwnd) != 0;
            let moved = match (old_span, new_span) {
                (Some((ol, or)), Some((nl, nr))) => ol != nl || or != nr,
                _ => false,
            };
            if old_active != active_index
                && old_site_count == sites.len()
                && state.dragging_site.is_none()
                && visible
                && moved
            {
                let (ol, or) = old_span.unwrap();
                let (nl, nr) = new_span.unwrap();
                state.pill_from_l = ol;
                state.pill_from_r = or;
                state.pill_to_l = nl;
                state.pill_to_r = nr;
                state.pill_cur_l = ol;
                state.pill_cur_r = or;
                state.pill_valid = true;
                state.pill_anim_start = Some(std::time::Instant::now());
                SetTimer(self.hwnd, TIMER_PILL_ANIM, 10, None);
            } else {
                snap_pill_to_active(self.hwnd, state);
            }
            sync_tooltips(self.hwnd, state);
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }

    /// 子窗口模式：只更新尺寸与可见性，位置固定在宿主客户区 (0,0)。
    fn layout_child(&mut self, geom: &PanelGeometry, make_visible: bool) {
        if geom.tab_bar_h <= 0 || geom.vis_w <= 0 {
            self.hide();
            return;
        }
        unsafe {
            let state = &mut *self.state_ptr;
            let resized = state.width != geom.vis_w
                || state.height != geom.tab_bar_h
                || state.dpi != geom.dpi;
            state.width = geom.vis_w;
            state.height = geom.tab_bar_h;
            state.dpi = geom.dpi;
            if resized {
                recompute_layout(state);
                snap_pill_to_active(self.hwnd, state);
                sync_tooltips(self.hwnd, state);
            }
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
            if make_visible {
                flags |= SWP_SHOWWINDOW;
            }
            SetWindowPos(
                self.hwnd,
                null_mut(),
                0,
                0,
                geom.vis_w,
                geom.tab_bar_h,
                flags,
            );
            if resized {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
            if make_visible {
                UpdateWindow(self.hwnd);
            }
        }
    }

    /// 动画中间帧的轻量布局更新：跳过 Tooltip 消息轰炸并立即同步绘制。
    pub fn position_anim(&mut self, geom: &PanelGeometry, visible_top_y: i32) {
        if geom.tab_bar_h <= 0 || geom.vis_w <= 0 {
            return;
        }
        unsafe {
            let state = &mut *self.state_ptr;
            let resized = state.width != geom.vis_w
                || state.height != geom.tab_bar_h
                || state.dpi != geom.dpi;
            state.width = geom.vis_w;
            state.height = geom.tab_bar_h;
            state.dpi = geom.dpi;
            if resized {
                recompute_layout(state);
                snap_pill_to_active(self.hwnd, state);
            }
            if self.is_child {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    geom.vis_w,
                    geom.tab_bar_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            } else {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    geom.vis_x,
                    visible_top_y,
                    geom.vis_w,
                    geom.tab_bar_h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            if resized {
                InvalidateRect(self.hwnd, null_mut(), 0);
                self.paint_now();
            }
        }
    }

    pub fn position(&mut self, geom: &PanelGeometry, visible_top_y: i32, make_visible: bool) {
        if self.is_child {
            self.layout_child(geom, make_visible);
            return;
        }
        if geom.tab_bar_h <= 0 {
            self.hide();
            return;
        }
        unsafe {
            let state = &mut *self.state_ptr;
            let resized = state.width != geom.vis_w
                || state.height != geom.tab_bar_h
                || state.dpi != geom.dpi;
            state.width = geom.vis_w;
            state.height = geom.tab_bar_h;
            state.dpi = geom.dpi;
            if resized {
                recompute_layout(state);
                snap_pill_to_active(self.hwnd, state);
                sync_tooltips(self.hwnd, state);
            }

            let y = visible_top_y;
            let mut flags = SWP_NOACTIVATE;
            if make_visible {
                flags |= SWP_SHOWWINDOW;
            }
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                geom.vis_x,
                y,
                geom.vis_w,
                geom.tab_bar_h,
                flags,
            );
            if resized {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
            if make_visible {
                UpdateWindow(self.hwnd);
            }
        }
    }

    pub fn position_behind(
        &mut self,
        insert_after: HWND,
        geom: &PanelGeometry,
        visible_top_y: i32,
    ) {
        if self.is_child {
            self.layout_child(geom, true);
            return;
        }
        if geom.tab_bar_h <= 0 {
            self.hide();
            return;
        }
        unsafe {
            let state = &mut *self.state_ptr;
            let resized = state.width != geom.vis_w
                || state.height != geom.tab_bar_h
                || state.dpi != geom.dpi;
            state.width = geom.vis_w;
            state.height = geom.tab_bar_h;
            state.dpi = geom.dpi;
            if resized {
                recompute_layout(state);
                snap_pill_to_active(self.hwnd, state);
                sync_tooltips(self.hwnd, state);
            }

            SetWindowPos(
                self.hwnd,
                insert_after,
                geom.vis_x,
                visible_top_y,
                geom.vis_w,
                geom.tab_bar_h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if resized {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
            UpdateWindow(self.hwnd);
        }
    }

    pub fn position_no_zorder(&mut self, geom: &PanelGeometry, visible_top_y: i32) {
        if self.is_child {
            self.layout_child(geom, true);
            return;
        }
        if geom.tab_bar_h <= 0 {
            self.hide();
            return;
        }
        unsafe {
            let state = &mut *self.state_ptr;
            let resized = state.width != geom.vis_w
                || state.height != geom.tab_bar_h
                || state.dpi != geom.dpi;
            state.width = geom.vis_w;
            state.height = geom.tab_bar_h;
            state.dpi = geom.dpi;
            if resized {
                recompute_layout(state);
                snap_pill_to_active(self.hwnd, state);
                sync_tooltips(self.hwnd, state);
            }

            SetWindowPos(
                self.hwnd,
                null_mut(),
                geom.vis_x,
                visible_top_y,
                geom.vis_w,
                geom.tab_bar_h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            if resized {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
        }
    }

    pub fn bring_to_top(&self) {
        if self.is_child {
            return;
        }
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn paint_now(&self) {
        unsafe {
            UpdateWindow(self.hwnd);
        }
    }

    pub fn show_status_hint(&mut self, text: &str) {
        unsafe {
            let state = &mut *self.state_ptr;
            state.status_hint = Some(text.to_string());
            SetTimer(self.hwnd, TIMER_OPACITY_HINT, 1200, None);
            InvalidateRect(self.hwnd, null_mut(), 0);
            self.paint_now();
        }
    }

    pub fn show_opacity_hint(&mut self, pct: u8) {
        self.show_status_hint(&format!("透明度 {pct}%"));
    }

    pub fn set_muted_sites(&mut self, muted: &[bool]) {
        unsafe {
            let state = &mut *self.state_ptr;
            if state.muted_sites.as_slice() != muted {
                state.muted_sites = muted.to_vec();
                sync_tooltips(self.hwnd, state);
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
        }
    }

    pub fn set_site_zooms(&mut self, zooms: &HashMap<String, u16>) {
        unsafe {
            let state = &mut *self.state_ptr;
            if &state.site_zooms != zooms {
                state.site_zooms = zooms.clone();
                sync_tooltips(self.hwnd, state);
            }
        }
    }

    pub fn set_loading(&mut self, loading: bool) {
        unsafe {
            let state = &mut *self.state_ptr;
            if state.loading == loading {
                return;
            }
            state.loading = loading;
            if loading {
                if state.loading_alpha <= 0.01 {
                    state.loading_phase = 0.0;
                }
                state.loading_last_tick = Some(std::time::Instant::now());
                SetTimer(self.hwnd, TIMER_LOADING_ANIM, 16, None);
            } else if state.loading_alpha > 0.01 {
                state.loading_last_tick = Some(std::time::Instant::now());
                SetTimer(self.hwnd, TIMER_LOADING_ANIM, 16, None);
            }
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }

    pub fn overflow_button_screen_pos(&self) -> Option<(i32, i32)> {
        unsafe {
            let state = &*self.state_ptr;
            let btn = state
                .buttons
                .iter()
                .find(|b| b.target == HitTarget::Overflow)?;
            let mut pt = POINT {
                x: btn.rect.left,
                y: btn.rect.bottom + scale(4, state.dpi),
            };
            ClientToScreen(self.hwnd, &mut pt);
            Some((pt.x, pt.y))
        }
    }

    pub fn render_snapshot(&self) -> Option<SiteSnapshot> {
        unsafe {
            let state = &*self.state_ptr;
            let w = state.width;
            let h = state.height;
            if w <= 0 || h <= 0 {
                return None;
            }
            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
                return None;
            }
            let bmp = CreateCompatibleBitmap(screen_dc, w, h);
            if bmp.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(null_mut(), screen_dc);
                return None;
            }
            let old_bmp = SelectObject(mem_dc, bmp);
            paint_tabbar_into_dc(mem_dc, w, h, state);
            SelectObject(mem_dc, old_bmp);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            Some(SiteSnapshot::from_raw(bmp, w, h))
        }
    }

    pub fn set_dragging_site(&mut self, idx: Option<usize>) {
        unsafe {
            let state = &mut *self.state_ptr;
            if state.dragging_site != idx {
                state.dragging_site = idx;
                InvalidateRect(self.hwnd, null_mut(), 0);
                UpdateWindow(self.hwnd);
            }
        }
    }

    pub fn reorder_target_index(&self, current_idx: usize, local_x: i32) -> usize {
        unsafe {
            let state = &*self.state_ptr;
            let spans: Vec<(i32, i32)> = state
                .buttons
                .iter()
                .filter_map(|b| match b.target {
                    HitTarget::Site(_) => Some((b.rect.left, b.rect.right)),
                    _ => None,
                })
                .collect();
            compute_reorder_target(&spans, current_idx, local_x)
        }
    }

    pub fn hide(&self) {
        unsafe {
            if !self.hwnd.is_null() {
                KillTimer(self.hwnd, TIMER_LOADING_ANIM);
                KillTimer(self.hwnd, TIMER_PILL_ANIM);
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    st.pill_anim_start = None;
                }
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for TabBar {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                KillTimer(self.hwnd, TIMER_OPACITY_HINT);
                KillTimer(self.hwnd, TIMER_PILL_ANIM);
                KillTimer(self.hwnd, TIMER_LOADING_ANIM);
            }
            if !self.state_ptr.is_null() {
                let tt = (*self.state_ptr).tooltip_hwnd;
                if !tt.is_null() {
                    DestroyWindow(tt);
                    (*self.state_ptr).tooltip_hwnd = null_mut();
                }
            }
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

fn active_tab_span(state: &TabBarState) -> Option<(f32, f32)> {
    state.buttons.iter().find_map(|b| match b.target {
        HitTarget::Site(idx) if idx == state.active_index => {
            Some((b.rect.left as f32, b.rect.right as f32))
        }
        _ => None,
    })
}

fn snap_pill_to_active(hwnd: HWND, state: &mut TabBarState) {
    unsafe {
        if state.pill_anim_start.is_some() {
            KillTimer(hwnd, TIMER_PILL_ANIM);
            state.pill_anim_start = None;
        }
        if let Some((l, r)) = active_tab_span(state) {
            state.pill_from_l = l;
            state.pill_from_r = r;
            state.pill_to_l = l;
            state.pill_to_r = r;
            state.pill_cur_l = l;
            state.pill_cur_r = r;
            state.pill_valid = true;
        } else {
            state.pill_valid = false;
        }
    }
}

fn compute_reorder_target(tab_spans: &[(i32, i32)], current_idx: usize, local_x: i32) -> usize {
    if tab_spans.len() <= 1 || current_idx >= tab_spans.len() {
        return current_idx;
    }
    if current_idx > 0 {
        let (l, r) = tab_spans[current_idx - 1];
        if local_x < (l + r) / 2 {
            return current_idx - 1;
        }
    }
    if current_idx + 1 < tab_spans.len() {
        let (l, r) = tab_spans[current_idx + 1];
        if local_x > (l + r) / 2 {
            return current_idx + 1;
        }
    }
    current_idx
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

const TAB_ICON_DIP: i32 = 16;
const TAB_ICON_GAP_DIP: i32 = 4;

fn estimate_tab_ideal_width(name: &str, dpi: u32) -> i32 {
    let mut text_dip = 0i32;
    for ch in name.chars() {
        text_dip += if !ch.is_ascii() {
            13
        } else if ch.is_ascii_uppercase() || matches!(ch, 'w' | 'W' | 'm' | 'M') {
            9
        } else if matches!(ch, 'i' | 'l' | 't' | 'f' | 'r' | 'j' | 'I' | '1') {
            5
        } else {
            7
        };
    }
    scale((text_dip + 26).clamp(48, 140), dpi)
}

fn recompute_layout(state: &mut TabBarState) {
    state.buttons.clear();
    state.seg_rect = None;
    state.divider_x = None;
    state.overflow_from = None;

    let w = state.width.max(240);
    let h = state.height.max(24);
    let dpi = state.dpi;

    let margin = scale(10, dpi);
    let btn_size = scale(28, dpi).min((h - scale(6, dpi)).max(scale(20, dpi)));
    let btn_top = (h - btn_size) / 2;
    let btn_bottom = btn_top + btn_size;
    let icon_gap = scale(2, dpi);
    let div_pad = scale(6, dpi);

    // Right group (Window controls): [Narrow] [Widen] [Hide]
    // Group divider: 6px + 1px + 6px
    // Left group (Page & Pin): [Refresh] [Pin]
    let mut right_edge = w - margin;
    let mut right_buttons: Vec<ButtonRect> = Vec::with_capacity(6);

    let push_icon = |dst: &mut Vec<ButtonRect>, edge: &mut i32, target: HitTarget| {
        let left = (*edge - btn_size).max(margin);
        dst.push(ButtonRect {
            rect: RECT {
                left,
                top: btn_top,
                right: *edge,
                bottom: btn_bottom,
            },
            icon: None,
            target,
        });
        *edge = left;
    };

    push_icon(&mut right_buttons, &mut right_edge, HitTarget::Hide);
    right_edge -= icon_gap;
    push_icon(&mut right_buttons, &mut right_edge, HitTarget::Widen);
    right_edge -= icon_gap;
    push_icon(&mut right_buttons, &mut right_edge, HitTarget::Narrow);

    right_edge -= div_pad;
    let div_x = right_edge - 1;
    state.divider_x = Some(div_x);
    right_edge = div_x - div_pad;

    push_icon(&mut right_buttons, &mut right_edge, HitTarget::Pin);
    right_edge -= icon_gap;
    push_icon(&mut right_buttons, &mut right_edge, HitTarget::Refresh);
    right_edge -= icon_gap;
    push_icon(&mut right_buttons, &mut right_edge, HitTarget::Settings);

    // Left segmented capsule for site switching
    let seg_h = scale(28, dpi).min((h - scale(6, dpi)).max(scale(20, dpi)));
    let seg_top = (h - seg_h) / 2;
    let seg_bottom = seg_top + seg_h;
    let seg_pad = scale(3, dpi);
    let tab_top = seg_top + seg_pad;
    let tab_bottom = (seg_bottom - seg_pad).max(tab_top + 12);
    let tab_gap = scale(2, dpi);

    let site_count = state.sites.len();
    let drag_reserve = scale(12, dpi);
    let max_seg_right = (right_edge - drag_reserve).max(margin + scale(72, dpi));
    let avail_inner = (max_seg_right - margin - seg_pad * 2).max(48);

    if site_count > 0 {
        let tabs: Vec<_> = state
            .sites
            .iter()
            .map(|site| {
                let width = estimate_tab_ideal_width(&site.name, dpi);
                let icon = match site_icon(site) {
                    SiteIcon::Initial => favicon_cache_path(&site.url)
                        .filter(|p| p.is_file())
                        .map(TabIcon::Custom),
                    icon => Some(TabIcon::Builtin(icon)),
                };
                let width = if icon.is_some() {
                    width + scale(TAB_ICON_DIP, dpi)
                } else {
                    width
                };
                (width, icon)
            })
            .collect();
        let total_gaps = tab_gap * ((site_count as i32) - 1).max(0);
        let ideal_sum = tabs.iter().map(|(width, _)| width).sum::<i32>() + total_gaps;

        let mut tab_x = margin + seg_pad;
        let max_even_tab = ((avail_inner - total_gaps) / (site_count as i32)).max(scale(38, dpi));
        let need_shrink = ideal_sum > avail_inner;
        let compact_icon = need_shrink && max_even_tab < scale(58, dpi);
        let compact_icon_w = scale(34, dpi);
        let compact_plain_w = max_even_tab.max(scale(42, dpi));
        let overflow_w = scale(34, dpi);
        let seg_inner_limit = max_seg_right - seg_pad;

        // 预先估算每个标签宽度，判断是否存在溢出
        let planned_widths: Vec<i32> = tabs
            .iter()
            .map(|(ideal, icon)| {
                if compact_icon {
                    if icon.is_some() {
                        compact_icon_w
                    } else {
                        compact_plain_w
                    }
                } else if need_shrink {
                    (*ideal).min(max_even_tab)
                } else {
                    *ideal
                }
            })
            .collect();
        let planned_sum = planned_widths.iter().sum::<i32>() + total_gaps;
        let will_overflow = site_count > 1 && planned_sum > avail_inner;
        let tab_limit_x = if will_overflow {
            (seg_inner_limit - overflow_w - tab_gap).max(margin + seg_pad + scale(36, dpi))
        } else {
            seg_inner_limit
        };

        let mut visible_count = 0usize;
        for (idx, ((_ideal, icon), tab_w)) in
            tabs.into_iter().zip(planned_widths.into_iter()).enumerate()
        {
            if tab_x + tab_w > tab_limit_x && idx > 0 {
                break;
            }
            let clamped_w = tab_w.min((tab_limit_x - tab_x).max(scale(34, dpi)));
            state.buttons.push(ButtonRect {
                rect: RECT {
                    left: tab_x,
                    top: tab_top,
                    right: tab_x + clamped_w,
                    bottom: tab_bottom,
                },
                icon,
                target: HitTarget::Site(idx),
            });
            tab_x += clamped_w + tab_gap;
            visible_count += 1;
        }

        if visible_count < site_count {
            state.overflow_from = Some(visible_count);
            let ov_right = (tab_x + overflow_w).min(seg_inner_limit);
            if ov_right > tab_x + scale(18, dpi) {
                state.buttons.push(ButtonRect {
                    rect: RECT {
                        left: tab_x,
                        top: tab_top,
                        right: ov_right,
                        bottom: tab_bottom,
                    },
                    icon: None,
                    target: HitTarget::Overflow,
                });
            }
        }

        if let Some(last_tab) = state.buttons.last() {
            state.seg_rect = Some(RECT {
                left: margin,
                top: seg_top,
                right: last_tab.rect.right + seg_pad,
                bottom: seg_bottom,
            });
        }
    }

    state.buttons.extend(right_buttons.into_iter().rev());
}

unsafe fn sync_tooltips(owner: HWND, state: &mut TabBarState) {
    if state.tooltip_hwnd.is_null() {
        return;
    }
    let pin_tip = if state.pinned {
        "取消置顶"
    } else {
        "置顶窗口"
    };
    let overflow_tip = state
        .overflow_from
        .map(|from| format!("更多站点 ({})", state.sites.len().saturating_sub(from)))
        .unwrap_or_default();
    let entries: [(usize, HitTarget, &str); 7] = [
        (1, HitTarget::Refresh, "刷新 (F5)"),
        (2, HitTarget::Pin, pin_tip),
        (3, HitTarget::Narrow, "缩小宽度"),
        (4, HitTarget::Widen, "增大宽度"),
        (5, HitTarget::Hide, "收起面板"),
        (6, HitTarget::Settings, "设置"),
        (7, HitTarget::Overflow, &overflow_tip),
    ];

    for (uid, target, text) in entries {
        let rect = state
            .buttons
            .iter()
            .find(|b| b.target == target)
            .map(|b| b.rect)
            .unwrap_or(RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            });
        let mut wide = to_wide(text);
        let mut ti: TTTOOLINFOW = std::mem::zeroed();
        ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
        ti.uFlags = TTF_SUBCLASS;
        ti.hwnd = owner;
        ti.uId = uid;
        ti.rect = rect;
        ti.lpszText = wide.as_mut_ptr();

        if !state.tooltip_registered {
            SendMessageW(
                state.tooltip_hwnd,
                TTM_ADDTOOLW,
                0,
                &ti as *const TTTOOLINFOW as LPARAM,
            );
        } else {
            SendMessageW(
                state.tooltip_hwnd,
                TTM_NEWTOOLRECTW,
                0,
                &ti as *const TTTOOLINFOW as LPARAM,
            );
            SendMessageW(
                state.tooltip_hwnd,
                TTM_UPDATETIPTEXTW,
                0,
                &ti as *const TTTOOLINFOW as LPARAM,
            );
        }
    }
    state.tooltip_registered = true;

    const SITE_TOOLTIP_UID_BASE: usize = 100;
    let site_btns: Vec<(usize, RECT)> = state
        .buttons
        .iter()
        .filter_map(|b| match b.target {
            HitTarget::Site(idx) => Some((idx, b.rect)),
            _ => None,
        })
        .collect();
    let new_count = site_btns.len();
    for (slot, (site_idx, rect)) in site_btns.into_iter().enumerate() {
        let Some(site) = state.sites.get(site_idx) else {
            continue;
        };
        let mut parts: Vec<String> = vec![site.name.clone()];
        if let Some(&pct) = state.site_zooms.get(&site.url) {
            if pct != 100 {
                parts.push(format!("{pct}%"));
            }
        }
        if state.muted_sites.get(site_idx).copied().unwrap_or(false) {
            parts.push("已静音".to_string());
        }
        if let Some(hk) = &site.hotkey {
            parts.push(hk.display.clone());
        }
        let tip = parts.join(" · ");
        let mut wide = to_wide(&tip);
        let mut ti: TTTOOLINFOW = std::mem::zeroed();
        ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
        ti.uFlags = TTF_SUBCLASS;
        ti.hwnd = owner;
        ti.uId = SITE_TOOLTIP_UID_BASE + slot;
        ti.rect = rect;
        ti.lpszText = wide.as_mut_ptr();
        if slot >= state.tooltip_site_count {
            SendMessageW(
                state.tooltip_hwnd,
                TTM_ADDTOOLW,
                0,
                &ti as *const TTTOOLINFOW as LPARAM,
            );
        } else {
            SendMessageW(
                state.tooltip_hwnd,
                TTM_NEWTOOLRECTW,
                0,
                &ti as *const TTTOOLINFOW as LPARAM,
            );
            SendMessageW(
                state.tooltip_hwnd,
                TTM_UPDATETIPTEXTW,
                0,
                &ti as *const TTTOOLINFOW as LPARAM,
            );
        }
    }
    for slot in new_count..state.tooltip_site_count {
        let mut ti: TTTOOLINFOW = std::mem::zeroed();
        ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
        ti.hwnd = owner;
        ti.uId = SITE_TOOLTIP_UID_BASE + slot;
        SendMessageW(
            state.tooltip_hwnd,
            TTM_DELTOOLW,
            0,
            &ti as *const TTTOOLINFOW as LPARAM,
        );
    }
    state.tooltip_site_count = new_count;
}

unsafe extern "system" fn tabbar_wnd_proc(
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

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TabBarState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_NCHITTEST => HTCLIENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            let cursor_id = match state.hover {
                Some(HitTarget::ResizeLeft | HitTarget::ResizeRight) => IDC_SIZEWE,
                Some(_) => IDC_HAND,
                None => IDC_ARROW,
            };
            SetCursor(LoadCursorW(null_mut(), cursor_id));
            1
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                state.tracking_leave = true;
            }
            let pt = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            let hit = hit_test(state, pt);
            if hit != state.hover {
                state.hover = hit;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            if state.hover.is_some() {
                state.hover = None;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let pt = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            match hit_test(state, pt) {
                None => {
                    PostMessageW(state.controller_hwnd, WM_TAB_BEGIN_DRAG, 0, 0);
                }
                Some(HitTarget::ResizeLeft) => {
                    PostMessageW(state.controller_hwnd, WM_TAB_BEGIN_DRAG, 1, 0);
                }
                Some(HitTarget::ResizeRight) => {
                    PostMessageW(state.controller_hwnd, WM_TAB_BEGIN_DRAG, 2, 0);
                }
                Some(HitTarget::Site(idx)) => {
                    PostMessageW(state.controller_hwnd, WM_TAB_BEGIN_REORDER, idx, 0);
                }
                Some(_) => {}
            }
            0
        }
        WM_LBUTTONUP => {
            let pt = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            if let Some(target) = hit_test(state, pt) {
                match target {
                    HitTarget::Site(_) => {}
                    HitTarget::Overflow => {
                        if let Some(from) = state.overflow_from {
                            PostMessageW(state.controller_hwnd, WM_TAB_OVERFLOW_MENU, from, 0);
                        }
                    }
                    HitTarget::Narrow => {
                        PostMessageW(state.controller_hwnd, WM_TAB_NARROW, 0, 0);
                    }
                    HitTarget::Widen => {
                        PostMessageW(state.controller_hwnd, WM_TAB_WIDEN, 0, 0);
                    }
                    HitTarget::Refresh => {
                        PostMessageW(state.controller_hwnd, WM_TAB_REFRESH, 0, 0);
                    }
                    HitTarget::Settings => {
                        PostMessageW(state.controller_hwnd, WM_TAB_OPEN_SETTINGS, 0, 0);
                    }
                    HitTarget::Pin => {
                        PostMessageW(state.controller_hwnd, WM_TAB_TOGGLE_PIN, 0, 0);
                    }
                    HitTarget::Hide => {
                        PostMessageW(state.controller_hwnd, WM_TAB_HIDE_NOW, 0, 0);
                    }
                    HitTarget::ResizeLeft | HitTarget::ResizeRight => {}
                }
            }
            0
        }
        WM_RBUTTONUP => {
            let pt = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            let param = match hit_test(state, pt) {
                Some(HitTarget::Site(idx)) => idx + 1,
                _ => 0,
            };
            PostMessageW(state.controller_hwnd, WM_TAB_CONTEXT_MENU, param, 0);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as i32;
            if delta != 0 {
                let ctrl_held =
                    (wparam & MK_CONTROL_FLAG) != 0 || GetKeyState(VK_CONTROL as i32) < 0;
                let mag: isize = if ctrl_held { 5 } else { 10 };
                let step = if delta > 0 { mag } else { -mag };
                let target_msg = if ctrl_held {
                    WM_TAB_ADJUST_WIDTH
                } else {
                    WM_TAB_ADJUST_OPACITY
                };
                PostMessageW(state.controller_hwnd, target_msg, step as WPARAM, 0);
            }
            0
        }
        WM_TIMER if wparam == TIMER_OPACITY_HINT => {
            KillTimer(hwnd, TIMER_OPACITY_HINT);
            state.status_hint = None;
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_TIMER if wparam == TIMER_PILL_ANIM => {
            if let Some(start) = state.pill_anim_start {
                let t = (start.elapsed().as_secs_f32() * 1000.0 / PILL_ANIM_DURATION_MS)
                    .clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                state.pill_cur_l =
                    state.pill_from_l + (state.pill_to_l - state.pill_from_l) * eased;
                state.pill_cur_r =
                    state.pill_from_r + (state.pill_to_r - state.pill_from_r) * eased;
                if t >= 1.0 {
                    state.pill_cur_l = state.pill_to_l;
                    state.pill_cur_r = state.pill_to_r;
                    state.pill_anim_start = None;
                    KillTimer(hwnd, TIMER_PILL_ANIM);
                }
                InvalidateRect(hwnd, null_mut(), 0);
            } else {
                KillTimer(hwnd, TIMER_PILL_ANIM);
            }
            0
        }
        WM_TIMER if wparam == TIMER_LOADING_ANIM => {
            let now = std::time::Instant::now();
            let dt = state
                .loading_last_tick
                .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.004, 0.08))
                .unwrap_or(0.016);
            state.loading_last_tick = Some(now);
            state.loading_phase = (state.loading_phase + dt * 0.92) % 1.0;
            if state.loading {
                state.loading_alpha = (state.loading_alpha + dt * 6.0).min(1.0);
            } else {
                state.loading_alpha = (state.loading_alpha - dt * 4.5).max(0.0);
                if state.loading_alpha <= 0.001 {
                    state.loading_alpha = 0.0;
                    state.loading_last_tick = None;
                    KillTimer(hwnd, TIMER_LOADING_ANIM);
                }
            }
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_PAINT => {
            paint_tabbar(hwnd, state);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn hit_test(state: &TabBarState, pt: POINT) -> Option<HitTarget> {
    let handle_w = scale(6, state.dpi);
    if pt.x >= 0 && pt.x < handle_w {
        return Some(HitTarget::ResizeLeft);
    }
    if pt.x >= state.width - handle_w && pt.x < state.width {
        return Some(HitTarget::ResizeRight);
    }
    state.buttons.iter().find_map(|b| {
        if pt.x >= b.rect.left && pt.x < b.rect.right && pt.y >= b.rect.top && pt.y < b.rect.bottom
        {
            Some(b.target)
        } else {
            None
        }
    })
}

unsafe fn paint_tabbar(hwnd: HWND, state: &TabBarState) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);

    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);

    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, bmp);

    paint_tabbar_into_dc(mem_dc, w, h, state);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
    EndPaint(hwnd, &ps);
}

unsafe fn create_round_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> *mut GpPath {
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if path.is_null() {
        return null_mut();
    }
    let d = (radius * 2.0).clamp(1.0, w.min(h));
    if d <= 1.0 {
        return path;
    }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

unsafe fn gdip_round_rect(
    g: *mut GpGraphics,
    r: &RECT,
    radius: f32,
    fill_argb: Option<u32>,
    border_argb: Option<u32>,
) {
    let w = (r.right - r.left) as f32;
    let h = (r.bottom - r.top) as f32;
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let path = create_round_path(r.left as f32, r.top as f32, w, h, radius);
    if path.is_null() {
        return;
    }
    if let Some(col) = fill_argb {
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(col, &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(g, brush as *mut GpBrush, path);
            GdipDeleteBrush(brush as *mut GpBrush);
        }
    }
    if let Some(col) = border_argb {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(col, 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe fn gdip_create_round_pen(col: u32, width: f32) -> *mut GpPen {
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(col, width, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipSetPenLineJoin(pen, LineJoinRound);
    }
    pen
}

unsafe fn draw_vector_icon(
    g: *mut GpGraphics,
    target: HitTarget,
    rect: &RECT,
    stroke_col: u32,
    pinned: bool,
    dpi: u32,
) {
    let s = (dpi as f32) / 96.0;
    let pw = (1.35 * s).max(1.2);
    let cx = (rect.left + rect.right) as f32 * 0.5;
    let cy = (rect.top + rect.bottom) as f32 * 0.5;

    let pen = gdip_create_round_pen(stroke_col, pw);
    if pen.is_null() {
        return;
    }

    let draw_three = |points: [(f32, f32); 3]| {
        let points = points.map(|(x, y)| PointF { X: x, Y: y });
        GdipDrawLines(g, pen, points.as_ptr(), 3);
    };

    match target {
        HitTarget::Refresh => {
            let r = 4.6 * s;
            GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, 28.0, 300.0);
            let rad = 328.0_f32.to_radians();
            let ax = cx + r * rad.cos();
            let ay = cy + r * rad.sin();
            draw_three([(ax, ay - 2.6 * s), (ax, ay), (ax - 2.6 * s, ay)]);
        }
        HitTarget::Pin => {
            let body = [
                (1.4, -5.1),
                (5.1, -1.4),
                (2.4, -0.1),
                (1.7, 2.9),
                (-2.9, -1.7),
                (0.1, -2.4),
            ]
            .map(|(x, y)| PointF {
                X: cx + x * s,
                Y: cy + y * s,
            });
            if pinned {
                let mut brush: *mut GpSolidFill = null_mut();
                if GdipCreateSolidFill(stroke_col, &mut brush) == 0 && !brush.is_null() {
                    GdipFillPolygon(
                        g,
                        brush as *mut GpBrush,
                        body.as_ptr(),
                        body.len() as i32,
                        FillModeAlternate,
                    );
                    GdipDeleteBrush(brush as *mut GpBrush);
                }
            }
            GdipDrawPolygon(g, pen, body.as_ptr(), body.len() as i32);
            GdipDrawLine(
                g,
                pen,
                cx - 0.6 * s,
                cy + 0.6 * s,
                cx - 4.8 * s,
                cy + 4.8 * s,
            );
        }
        HitTarget::Narrow | HitTarget::Widen => {
            let h = 2.9 * s;
            for (outer, inner) in [(-5.6, -3.5), (-3.1, -1.0), (3.1, 1.0), (5.6, 3.5)] {
                let (base, tip) = if matches!(target, HitTarget::Narrow) {
                    (outer, inner)
                } else {
                    (inner, outer)
                };
                let x = cx + base * s;
                draw_three([(x, cy - h), (cx + tip * s, cy), (x, cy + h)]);
            }
        }
        HitTarget::Hide => {
            let half = 3.8 * s;
            GdipDrawLine(g, pen, cx - half, cy - half, cx + half, cy + half);
            GdipDrawLine(g, pen, cx + half, cy - half, cx - half, cy + half);
        }
        HitTarget::Settings => {
            let top = 5.35 * s;
            let valley = 3.95 * s;
            // 每齿占 60°：齿顶为 ±9°，两侧各过渡 7°，30° 处为齿谷中心。
            let profile = [
                (-16.0, valley),
                (-9.0, top),
                (0.0, top),
                (9.0, top),
                (16.0, valley),
                (30.0, valley),
            ];
            let points: [PointF; 36] = std::array::from_fn(|i| {
                let (offset, radius) = profile[i % profile.len()];
                let angle = (i / profile.len()) as f32 * 60.0 + offset;
                let (sin, cos) = angle.to_radians().sin_cos();
                PointF {
                    X: cx + radius * cos,
                    Y: cy + radius * sin,
                }
            });
            GdipDrawPolygon(g, pen, points.as_ptr(), points.len() as i32);
            let hole = 1.85 * s;
            GdipDrawEllipse(g, pen, cx - hole, cy - hole, hole * 2.0, hole * 2.0);
        }
        HitTarget::Site(_) | HitTarget::Overflow | HitTarget::ResizeLeft | HitTarget::ResizeRight => {}
    }

    GdipDeletePen(pen);
}

unsafe fn paint_tabbar_into_dc(mem_dc: HDC, w: i32, h: i32, state: &TabBarState) {
    let pal = palette_for(state.theme);

    let rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let bg_brush = CreateSolidBrush(pal.bg_bgr);
    FillRect(mem_dc, &rc, bg_brush);
    DeleteObject(bg_brush);

    // Subtle 1px outer top/side outline matching DWMWA_BORDER_COLOR
    let outer_pen = CreatePen(PS_SOLID, 1, pal.outer_border_bgr);
    let old_pen = SelectObject(mem_dc, outer_pen);
    MoveToEx(mem_dc, 0, h - 1, null_mut());
    LineTo(mem_dc, 0, 0);
    LineTo(mem_dc, w - 1, 0);
    LineTo(mem_dc, w - 1, h);
    SelectObject(mem_dc, old_pen);
    DeleteObject(outer_pen);

    // Bottom 1px divider line separating top bar from webpage below (#E5E8EE)
    let div_pen = CreatePen(PS_SOLID, 1, pal.bottom_divider_bgr);
    let old_div_pen = SelectObject(mem_dc, div_pen);
    MoveToEx(mem_dc, 1, h - 1, null_mut());
    LineTo(mem_dc, w - 1, h - 1);
    SelectObject(mem_dc, old_div_pen);
    DeleteObject(div_pen);

    // Edge resize affordances on left/right borders
    let draw_grip = |cx: i32, active: bool| {
        let col = if active {
            pal.grip_hover_bgr
        } else {
            pal.grip_idle_bgr
        };
        let grip_pen = CreatePen(PS_SOLID, scale(2, state.dpi).max(1), col);
        let op = SelectObject(mem_dc, grip_pen);
        let gy1 = h / 2 - scale(5, state.dpi);
        let gy2 = h / 2 + scale(5, state.dpi);
        MoveToEx(mem_dc, cx, gy1, null_mut());
        LineTo(mem_dc, cx, gy2);
        SelectObject(mem_dc, op);
        DeleteObject(grip_pen);
    };
    draw_grip(
        scale(4, state.dpi),
        state.hover == Some(HitTarget::ResizeLeft),
    );
    draw_grip(
        w - scale(5, state.dpi),
        state.hover == Some(HitTarget::ResizeRight),
    );

    // Anti-aliased GDI+ shapes & vector icons
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);

        // 1. Segmented Control outer capsule (#E6E9EF, radius 8px)
        if let Some(seg) = &state.seg_rect {
            let seg_r = (8.0 * (state.dpi as f32) / 96.0).max(4.0);
            gdip_round_rect(g, seg, seg_r, Some(pal.seg_bg_argb), None);
        }

        // 2. 非激活标签的 hover / drag 底色（先于激活胶囊）
        let tab_r = (6.0 * (state.dpi as f32) / 96.0).max(3.0);
        let btn_r = (6.0 * (state.dpi as f32) / 96.0).max(3.0);

        for btn in &state.buttons {
            if let HitTarget::Site(idx) = btn.target {
                let is_active = idx == state.active_index;
                let is_hovered = state.hover == Some(btn.target);
                let is_dragging = state.dragging_site == Some(idx);
                if !is_active && (is_hovered || is_dragging) {
                    gdip_round_rect(
                        g,
                        &btn.rect,
                        tab_r,
                        Some(pal.tab_hover_bg_argb),
                        if is_dragging {
                            Some(pal.tab_drag_border_argb)
                        } else {
                            None
                        },
                    );
                }
            }
        }

        // 3. 滑动激活胶囊（独立绘制层）
        if state.pill_valid {
            if let Some(active_btn) = state
                .buttons
                .iter()
                .find(|b| b.target == HitTarget::Site(state.active_index))
            {
                let pill_rc = RECT {
                    left: state.pill_cur_l.round() as i32,
                    top: active_btn.rect.top,
                    right: state.pill_cur_r.round() as i32,
                    bottom: active_btn.rect.bottom,
                };
                if pill_rc.right - pill_rc.left > 1 {
                    let shadow_rc = RECT {
                        left: pill_rc.left,
                        top: pill_rc.top + 1,
                        right: pill_rc.right,
                        bottom: pill_rc.bottom + 1,
                    };
                    gdip_round_rect(
                        g,
                        &shadow_rc,
                        tab_r,
                        Some(pal.tab_active_shadow_argb),
                        None,
                    );
                    let is_drag_active = state.dragging_site == Some(state.active_index);
                    gdip_round_rect(
                        g,
                        &pill_rc,
                        tab_r,
                        Some(pal.tab_active_bg_argb),
                        Some(if is_drag_active {
                            pal.tab_drag_border_argb
                        } else {
                            pal.tab_active_border_argb
                        }),
                    );
                }
            }
        }

        // 4. 静音角标 + 右侧工具图标按钮
        for btn in &state.buttons {
            let is_hovered = state.hover == Some(btn.target);
            match btn.target {
                HitTarget::Site(idx) => {
                    if state.muted_sites.get(idx).copied().unwrap_or(false) {
                        // 克制的低饱和灰微型静音喇叭图标（右上角内缩，不抢眼）
                        let s = scale(8, state.dpi).max(6) as f32;
                        let right = btn.rect.right as f32 - scale(3, state.dpi) as f32;
                        let top = btn.rect.top as f32 + scale(3, state.dpi) as f32;
                        let left = right - s;
                        let col = match state.theme {
                            Theme::Light => argb(0xB8, 0x7A, 0x82, 0x8E),
                            Theme::Dark => argb(0xB8, 0x8B, 0x94, 0xA3),
                        };
                        let mut brush: *mut GpSolidFill = null_mut();
                        if GdipCreateSolidFill(col, &mut brush) == 0 && !brush.is_null() {
                            let body = [
                                PointF { X: left + s * 0.10, Y: top + s * 0.36 },
                                PointF { X: left + s * 0.34, Y: top + s * 0.36 },
                                PointF { X: left + s * 0.62, Y: top + s * 0.14 },
                                PointF { X: left + s * 0.62, Y: top + s * 0.86 },
                                PointF { X: left + s * 0.34, Y: top + s * 0.64 },
                                PointF { X: left + s * 0.10, Y: top + s * 0.64 },
                            ];
                            GdipFillPolygon(
                                g,
                                brush as *mut GpBrush,
                                body.as_ptr(),
                                body.len() as i32,
                                FillModeAlternate,
                            );
                            GdipDeleteBrush(brush as *mut GpBrush);
                        }
                        let mut pen: *mut GpPen = null_mut();
                        if GdipCreatePen1(col, (s * 0.14).max(1.0), UnitPixel, &mut pen) == 0
                            && !pen.is_null()
                        {
                            GdipSetPenStartCap(pen, LineCapRound);
                            GdipSetPenEndCap(pen, LineCapRound);
                            GdipDrawLine(
                                g,
                                pen,
                                left + s * 0.72,
                                top + s * 0.32,
                                left + s * 0.96,
                                top + s * 0.68,
                            );
                            GdipDrawLine(
                                g,
                                pen,
                                left + s * 0.96,
                                top + s * 0.32,
                                left + s * 0.72,
                                top + s * 0.68,
                            );
                            GdipDeletePen(pen);
                        }
                    }
                }
                HitTarget::Pin => {
                    let bg = if state.pinned {
                        Some(pal.pin_active_bg_argb)
                    } else if is_hovered {
                        Some(pal.icon_hover_bg_argb)
                    } else {
                        None
                    };
                    if bg.is_some() {
                        gdip_round_rect(g, &btn.rect, btn_r, bg, None);
                    }
                    let stroke = if state.pinned {
                        pal.pin_active_stroke_argb
                    } else if is_hovered {
                        pal.icon_stroke_hover_argb
                    } else {
                        pal.icon_stroke_argb
                    };
                    draw_vector_icon(
                        g,
                        HitTarget::Pin,
                        &btn.rect,
                        stroke,
                        state.pinned,
                        state.dpi,
                    );
                }
                HitTarget::Hide => {
                    if is_hovered {
                        gdip_round_rect(g, &btn.rect, btn_r, Some(pal.close_hover_bg_argb), None);
                    }
                    let stroke = if is_hovered {
                        pal.close_hover_stroke_argb
                    } else {
                        pal.icon_stroke_argb
                    };
                    draw_vector_icon(g, HitTarget::Hide, &btn.rect, stroke, false, state.dpi);
                }
                HitTarget::Refresh | HitTarget::Narrow | HitTarget::Widen | HitTarget::Settings => {
                    if is_hovered {
                        gdip_round_rect(g, &btn.rect, btn_r, Some(pal.icon_hover_bg_argb), None);
                    }
                    let stroke = if is_hovered {
                        pal.icon_stroke_hover_argb
                    } else {
                        pal.icon_stroke_argb
                    };
                    draw_vector_icon(g, btn.target, &btn.rect, stroke, false, state.dpi);
                }
                HitTarget::Overflow => {
                    let active_hidden = state
                        .overflow_from
                        .is_some_and(|from| state.active_index >= from);
                    if active_hidden {
                        let shadow_rc = RECT {
                            left: btn.rect.left,
                            top: btn.rect.top + 1,
                            right: btn.rect.right,
                            bottom: btn.rect.bottom + 1,
                        };
                        gdip_round_rect(
                            g,
                            &shadow_rc,
                            tab_r,
                            Some(pal.tab_active_shadow_argb),
                            None,
                        );
                        gdip_round_rect(
                            g,
                            &btn.rect,
                            tab_r,
                            Some(pal.tab_active_bg_argb),
                            Some(pal.tab_active_border_argb),
                        );
                    } else if is_hovered {
                        gdip_round_rect(g, &btn.rect, tab_r, Some(pal.tab_hover_bg_argb), None);
                    }
                }
                HitTarget::ResizeLeft | HitTarget::ResizeRight => {}
            }
        }

        // 3. Group vertical separator (1px x 14px)
        if let Some(dx) = state.divider_x {
            let div_h = scale(14, state.dpi);
            let dy1 = (h - div_h) as f32 * 0.5;
            let dy2 = dy1 + div_h as f32;
            let mut sep_pen: *mut GpPen = null_mut();
            if GdipCreatePen1(pal.group_divider_argb, 1.0, UnitPixel, &mut sep_pen) == 0
                && !sep_pen.is_null()
            {
                GdipDrawLine(g, sep_pen, dx as f32 + 0.5, dy1, dx as f32 + 0.5, dy2);
                GdipDeletePen(sep_pen);
            }
        }

        // 4. 顶栏底边 2 DIP 极细流光加载进度条（加载中循环扫光，完成柔淡出）
        if state.loading_alpha > 0.01 && w > 8 {
            let ui_pal = crate::ui_theme::ui_palette(state.theme);
            let bar_h = scale(2, state.dpi).max(2);
            let span_w = (w - 2).max(1) as f32;
            let seg_w = (span_w * 0.28).clamp(scale(72, state.dpi) as f32, scale(220, state.dpi) as f32);
            let travel = span_w + seg_w;
            // 轻微缓入缓出速度感，扫过整条顶栏底边
            let p = state.loading_phase;
            let eased_p = p * p * (3.0 - 2.0 * p);
            let head_x = 1.0 + eased_p * travel - seg_w;
            let draw_l = head_x.max(1.0);
            let draw_r = (head_x + seg_w).min((w - 1) as f32);
            if draw_r > draw_l + 1.0 {
                let scale_alpha = |c: u32, mul: f32| -> u32 {
                    let a = (((c >> 24) & 0xFF) as f32 * mul).round().clamp(0.0, 255.0) as u32;
                    (c & 0x00FF_FFFF) | (a << 24)
                };
                let glow_col = scale_alpha(ui_pal.loading_glow_argb, state.loading_alpha);
                let core_col = scale_alpha(ui_pal.loading_bar_argb, state.loading_alpha);
                let glow_rc = RECT {
                    left: draw_l.round() as i32,
                    top: (h - bar_h).max(0),
                    right: draw_r.round() as i32,
                    bottom: h,
                };
                gdip_round_rect(g, &glow_rc, (bar_h as f32) * 0.5, Some(glow_col), None);
                let core_inset = ((draw_r - draw_l) * 0.22).max(2.0);
                let core_l = (draw_l + core_inset).min(draw_r);
                let core_r = (draw_r - core_inset).max(core_l);
                if core_r > core_l + 1.0 {
                    let core_rc = RECT {
                        left: core_l.round() as i32,
                        top: (h - bar_h).max(0),
                        right: core_r.round() as i32,
                        bottom: h,
                    };
                    gdip_round_rect(g, &core_rc, (bar_h as f32) * 0.5, Some(core_col), None);
                }
            }
        }

        GdipDeleteGraphics(g);
    }

    // Crisp ClearType tab labels rendered via GDI after GDI+ flush
    let font = create_tab_font(state.dpi, false);
    let font_bold = create_tab_font(state.dpi, true);
    SetBkMode(mem_dc, TRANSPARENT as i32);
    let mut badges = Vec::with_capacity(state.sites.len());

    for btn in &state.buttons {
        if let HitTarget::Site(idx) = btn.target {
            let is_active = idx == state.active_index;
            let is_hovered = state.hover == Some(btn.target);
            SetTextColor(
                mem_dc,
                if is_active || is_hovered {
                    pal.tab_text_active_bgr
                } else {
                    pal.tab_text_inactive_bgr
                },
            );
            let old_font = SelectObject(mem_dc, if is_active { font_bold } else { font });
            let mut text_rect = RECT {
                left: btn.rect.left + scale(4, state.dpi),
                top: btn.rect.top,
                right: btn.rect.right - scale(4, state.dpi),
                bottom: btn.rect.bottom,
            };
            let mut wide = to_wide(&state.sites[idx].name);
            let flags = DT_SINGLELINE | DT_NOPREFIX;
            if let Some(icon) = &btn.icon {
                let size = scale(TAB_ICON_DIP, state.dpi).min(btn.rect.bottom - btn.rect.top - 2);
                let gap = scale(TAB_ICON_GAP_DIP, state.dpi);
                let available = text_rect.right - text_rect.left - size - gap;
                // 以当前字重实测宽度，使图文整体居中；窄到只够省略号时单独显示图标。
                let text_w = if available >= scale(30, state.dpi) {
                    let mut measure = text_rect;
                    DrawTextW(
                        mem_dc,
                        wide.as_mut_ptr(),
                        -1,
                        &mut measure,
                        flags | DT_CALCRECT,
                    );
                    (measure.right - measure.left).min(available)
                } else {
                    0
                };
                let label_w = if text_w > 0 { gap + text_w } else { 0 };
                let left = (btn.rect.left + btn.rect.right - size - label_w) / 2;
                let top = (btn.rect.top + btn.rect.bottom - size) / 2;
                badges.push((
                    TabIcon::clone(icon),
                    RECT {
                        left,
                        top,
                        right: left + size,
                        bottom: top + size,
                    },
                ));
                text_rect.left = left + size + gap;
                text_rect.right = text_rect.left + text_w;
            }
            if text_rect.right > text_rect.left {
                DrawTextW(
                    mem_dc,
                    wide.as_mut_ptr(),
                    -1,
                    &mut text_rect,
                    flags | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }
            SelectObject(mem_dc, old_font);
        } else if btn.target == HitTarget::Overflow {
            if let Some(from) = state.overflow_from {
                let hidden = state.sites.len().saturating_sub(from);
                if hidden > 0 {
                    let active_hidden = state.active_index >= from;
                    let is_hovered = state.hover == Some(HitTarget::Overflow);
                    SetTextColor(
                        mem_dc,
                        if active_hidden || is_hovered {
                            pal.tab_text_active_bgr
                        } else {
                            pal.tab_text_inactive_bgr
                        },
                    );
                    let old_font = SelectObject(
                        mem_dc,
                        if active_hidden { font_bold } else { font },
                    );
                    let mut ov_rc = btn.rect;
                    let label = to_wide(&format!("+{hidden}"));
                    DrawTextW(
                        mem_dc,
                        label.as_ptr(),
                        -1,
                        &mut ov_rc,
                        DT_SINGLELINE | DT_NOPREFIX | DT_CENTER | DT_VCENTER,
                    );
                    SelectObject(mem_dc, old_font);
                }
            }
        }
    }

    DeleteObject(font);
    DeleteObject(font_bold);

    // GDI 的文字测量和绘制结束后，再用 GDI+ 缩放透明图标。
    if !badges.is_empty() && GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        for (icon, rect) in badges {
            match icon {
                TabIcon::Builtin(icon) => {
                    if matches!(state.theme, Theme::Dark) && icon == SiteIcon::ChatGpt {
                        gdip_round_rect(
                            g,
                            &rect,
                            scale(4, state.dpi) as f32,
                            Some(0xFFFF_FFFF),
                            None,
                        );
                    }
                    draw_site_icon(g, &rect, icon);
                }
                TabIcon::Custom(path) => {
                    draw_custom_favicon(g, &rect, &path);
                }
            }
        }
        GdipDeleteGraphics(g);
    }

    if let Some(hint) = &state.status_hint {
        let right_group_left = state
            .buttons
            .iter()
            .filter(|b| {
                matches!(
                    b.target,
                    HitTarget::Narrow
                        | HitTarget::Widen
                        | HitTarget::Refresh
                        | HitTarget::Pin
                        | HitTarget::Hide
                        | HitTarget::Settings
                )
            })
            .map(|b| b.rect.left)
            .min()
            .unwrap_or(w - scale(10, state.dpi));
        let max_pill_w = (right_group_left - scale(12, state.dpi)).max(0);
        let pill_h = scale(24, state.dpi)
            .min((h - scale(6, state.dpi)).max(scale(18, state.dpi)));
        let pill_top = (h - pill_h) / 2;
        let pill_font = create_hint_font(state.dpi);
        let old_font = SelectObject(mem_dc, pill_font);
        SetBkMode(mem_dc, TRANSPARENT as i32);
        let mut text = to_wide(hint);
        let mut measure = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        DrawTextW(
            mem_dc,
            text.as_mut_ptr(),
            -1,
            &mut measure,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        let text_w = measure.right - measure.left;
        let pad_x = scale(10, state.dpi);
        let pill_w = (pad_x * 2 + text_w).min(max_pill_w);
        if pill_w >= scale(28, state.dpi) {
            let right_edge = right_group_left - scale(8, state.dpi);
            let pill = RECT {
                left: right_edge - pill_w,
                top: pill_top,
                right: right_edge,
                bottom: pill_top + pill_h,
            };
            let radius = scale(7, state.dpi) as f32;
            let (shadow, bg, border, fg) = match state.theme {
                Theme::Light => (
                    argb(0x16, 0x0F, 0x17, 0x2A),
                    argb(0xFA, 0xFF, 0xFF, 0xFF),
                    argb(0xFF, 0xD8, 0xDE, 0xE6),
                    bgr(0x24, 0x29, 0x2F),
                ),
                Theme::Dark => (
                    argb(0x38, 0x00, 0x00, 0x00),
                    argb(0xF6, 0x2A, 0x30, 0x3C),
                    argb(0xFF, 0x42, 0x4B, 0x5C),
                    bgr(0xF0, 0xF2, 0xF6),
                ),
            };
            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                let shadow_rc = RECT {
                    left: pill.left,
                    top: pill.top + scale(1, state.dpi).max(1),
                    right: pill.right,
                    bottom: pill.bottom + scale(1, state.dpi).max(1),
                };
                gdip_round_rect(g, &shadow_rc, radius, Some(shadow), None);
                gdip_round_rect(g, &pill, radius, Some(bg), Some(border));
                GdipDeleteGraphics(g);
            }
            SetTextColor(mem_dc, fg);
            let mut text_rect = RECT {
                left: pill.left + pad_x,
                top: pill.top,
                right: pill.right - pad_x,
                bottom: pill.bottom,
            };
            DrawTextW(
                mem_dc,
                text.as_mut_ptr(),
                -1,
                &mut text_rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
        }
        SelectObject(mem_dc, old_font);
        DeleteObject(pill_font);
    }
}

unsafe fn create_hint_font(dpi: u32) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, 12, false)
}

unsafe fn create_tab_font(dpi: u32, bold: bool) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, 13, bold)
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::compute_reorder_target;

    #[test]
    fn reorder_target_prevents_oscillation_on_unequal_widths() {
        let spans = [(10, 60), (64, 154), (158, 220)];
        // Dragging tab 0 right: middle of tab 1 is (64+154)/2 = 109
        assert_eq!(compute_reorder_target(&spans, 0, 108), 0);
        assert_eq!(compute_reorder_target(&spans, 0, 110), 1);

        // Once swapped into slot 1, dragging left back into tab 0 requires crossing tab 0 midpoint (35)
        assert_eq!(compute_reorder_target(&spans, 1, 50), 1);
        assert_eq!(compute_reorder_target(&spans, 1, 34), 0);
    }
}

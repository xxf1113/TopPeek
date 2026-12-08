use crate::animator::SiteSnapshot;
use crate::config::SiteEntry;
use crate::monitor::PanelGeometry;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    InvalidateRect, LineTo, MoveToEx, ReleaseDC, RoundRect, SelectObject, SetBkMode,
    SetTextColor, UpdateWindow, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DT_CENTER, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_MEDIUM, FW_NORMAL,
    FW_SEMIBOLD, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassExW, SetCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CREATESTRUCTW, GWLP_USERDATA, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_SIZEALL,
    IDC_SIZEWE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_CREATE, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_TAB_SWITCH_SITE: u32 = WM_APP + 20;
pub const WM_TAB_REFRESH: u32 = WM_APP + 21;
pub const WM_TAB_TOGGLE_PIN: u32 = WM_APP + 22;
pub const WM_TAB_HIDE_NOW: u32 = WM_APP + 23;
pub const WM_TAB_NARROW: u32 = WM_APP + 24;
pub const WM_TAB_WIDEN: u32 = WM_APP + 25;
pub const WM_TAB_BEGIN_DRAG: u32 = WM_APP + 27;
pub const WM_TAB_BEGIN_REORDER: u32 = WM_APP + 28;
pub const WM_TAB_CONTEXT_MENU: u32 = WM_APP + 29;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const COL_BG: u32 = rgb(24, 26, 31);
const COL_BORDER: u32 = rgb(48, 54, 66);
const COL_PILL_ACTIVE: u32 = rgb(37, 99, 235);
const COL_PILL_HOVER: u32 = rgb(45, 51, 59);
const COL_PIN_ACTIVE: u32 = rgb(217, 119, 6);
const COL_TEXT_ACTIVE: u32 = rgb(248, 250, 252);
const COL_TEXT_MUTED: u32 = rgb(156, 163, 175);

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    Site(usize),
    Narrow,
    Widen,
    Refresh,
    Pin,
    Hide,
    ResizeLeft,
    ResizeRight,
}

#[derive(Clone)]
struct ButtonRect {
    rect: RECT,
    label: String,
    target: HitTarget,
}

struct TabBarState {
    controller_hwnd: HWND,
    sites: Vec<SiteEntry>,
    active_index: usize,
    pinned: bool,
    dpi: u32,
    hover: Option<HitTarget>,
    dragging_site: Option<usize>,
    tracking_leave: bool,
    buttons: Vec<ButtonRect>,
    width: i32,
    height: i32,
}

pub struct TabBar {
    hwnd: HWND,
    state_ptr: *mut TabBarState,
}

impl TabBar {
    pub fn create(controller_hwnd: HWND, sites: &[SiteEntry], dpi: u32) -> Option<Self> {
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
                sites: sites.to_vec(),
                active_index: 0,
                pinned: false,
                dpi,
                hover: None,
                dragging_site: None,
                tracking_leave: false,
                buttons: Vec::new(),
                width: 600,
                height: 36,
            });
            let state_ptr = Box::into_raw(state);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                to_wide("TopHoverPanelBar").as_ptr(),
                WS_POPUP,
                0,
                -200,
                600,
                36,
                null_mut(),
                null_mut(),
                hinst,
                state_ptr as *mut _,
            );

            if hwnd.is_null() {
                drop(Box::from_raw(state_ptr));
                return None;
            }

            Some(Self { hwnd, state_ptr })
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
    ) {
        unsafe {
            let state = &mut *self.state_ptr;
            state.sites = sites.to_vec();
            state.active_index = active_index;
            state.pinned = pinned;
            state.dpi = dpi;
            recompute_layout(state);
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }

    pub fn position(&mut self, geom: &PanelGeometry, visible_top_y: i32, make_visible: bool) {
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
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for TabBar {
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

fn recompute_layout(state: &mut TabBarState) {
    state.buttons.clear();
    let w = state.width.max(240);
    let h = state.height.max(22);
    let dpi = state.dpi;

    let handle_w = scale(8, dpi);
    let margin = handle_w + scale(3, dpi);
    let pad_y = scale(4, dpi).min((h - 14).max(2) / 2);
    let gap = scale(4, dpi);
    let small_gap = scale(2, dpi);
    let top = pad_y;
    let bottom = (h - pad_y).max(top + 12);

    // Compact right-side controls (ordered right to left)
    let actions = [
        (HitTarget::Hide, "\u{E711}".to_string(), scale(24, dpi), small_gap),
        (HitTarget::Pin, "\u{E718}".to_string(), scale(24, dpi), small_gap),
        (HitTarget::Refresh, "\u{E72C}".to_string(), scale(24, dpi), gap),
        (HitTarget::Widen, "\u{E710}".to_string(), scale(24, dpi), small_gap),
        (HitTarget::Narrow, "\u{E738}".to_string(), scale(24, dpi), gap),
    ];

    let mut right_edge = w - margin;
    let mut right_buttons = Vec::new();
    for (target, label, bw, trailing_gap) in actions {
        let left = (right_edge - bw).max(margin);
        right_buttons.push(ButtonRect {
            rect: RECT {
                left,
                top,
                right: right_edge,
                bottom,
            },
            label,
            target,
        });
        right_edge = left - trailing_gap;
    }

    // Reserve at least a small drag zone between tabs and right buttons when space permits
    let site_count = state.sites.len();
    let mut left_edge = margin;
    let avail_for_tabs = (right_edge - left_edge - scale(8, dpi)).max(80);
    if site_count > 0 {
        let total_gaps = gap * ((site_count as i32) - 1).max(0);
        let max_per_tab = ((avail_for_tabs - total_gaps) / (site_count as i32)).max(scale(42, dpi));
        for (idx, site) in state.sites.iter().enumerate() {
            let chars = site.name.chars().count().clamp(2, 14) as i32;
            let ideal_w = scale(chars * 8 + 18, dpi).clamp(scale(48, dpi), scale(110, dpi));
            let tab_w = ideal_w.min(max_per_tab);
            if left_edge + tab_w > right_edge - scale(2, dpi) {
                break;
            }
            state.buttons.push(ButtonRect {
                rect: RECT {
                    left: left_edge,
                    top,
                    right: left_edge + tab_w,
                    bottom,
                },
                label: site.name.clone(),
                target: HitTarget::Site(idx),
            });
            left_edge += tab_w + gap;
        }
    }

    state.buttons.extend(right_buttons.into_iter().rev());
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
                None => IDC_SIZEALL,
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
                    HitTarget::Narrow => {
                        PostMessageW(state.controller_hwnd, WM_TAB_NARROW, 0, 0);
                    }
                    HitTarget::Widen => {
                        PostMessageW(state.controller_hwnd, WM_TAB_WIDEN, 0, 0);
                    }
                    HitTarget::Refresh => {
                        PostMessageW(state.controller_hwnd, WM_TAB_REFRESH, 0, 0);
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
        WM_PAINT => {
            paint_tabbar(hwnd, state);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn hit_test(state: &TabBarState, pt: POINT) -> Option<HitTarget> {
    let handle_w = scale(8, state.dpi);
    if pt.x >= 0 && pt.x < handle_w {
        return Some(HitTarget::ResizeLeft);
    }
    if pt.x >= state.width - handle_w && pt.x < state.width {
        return Some(HitTarget::ResizeRight);
    }
    state.buttons.iter().find_map(|b| {
        if pt.x >= b.rect.left
            && pt.x < b.rect.right
            && pt.y >= b.rect.top
            && pt.y < b.rect.bottom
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

unsafe fn paint_tabbar_into_dc(mem_dc: HDC, w: i32, h: i32, state: &TabBarState) {
    let rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let bg_brush = CreateSolidBrush(COL_BG);
    FillRect(mem_dc, &rc, bg_brush);
    DeleteObject(bg_brush);

    // Subtle side/bottom border separating top bar from webpage below
    let border_pen = CreatePen(PS_SOLID as i32, 1, COL_BORDER);
    let old_pen = SelectObject(mem_dc, border_pen);
    MoveToEx(mem_dc, 0, h - 1, null_mut());
    LineTo(mem_dc, w, h - 1);
    MoveToEx(mem_dc, 0, 0, null_mut());
    LineTo(mem_dc, 0, h);
    MoveToEx(mem_dc, w - 1, 0, null_mut());
    LineTo(mem_dc, w - 1, h);
    SelectObject(mem_dc, old_pen);
    DeleteObject(border_pen);

    let font = create_ui_font(state.dpi, false);
    let font_bold = create_ui_font(state.dpi, true);
    let icon_font = create_icon_font(state.dpi);
    SetBkMode(mem_dc, TRANSPARENT as i32);

    let radius = scale(9, state.dpi);

    let draw_grip = |cx: i32, active: bool| {
        let col = if active { COL_TEXT_ACTIVE } else { COL_BORDER };
        let grip_pen = CreatePen(PS_SOLID as i32, scale(2, state.dpi).max(1), col);
        let op = SelectObject(mem_dc, grip_pen);
        let gy1 = h / 2 - scale(5, state.dpi);
        let gy2 = h / 2 + scale(5, state.dpi);
        MoveToEx(mem_dc, cx, gy1, null_mut());
        LineTo(mem_dc, cx, gy2);
        SelectObject(mem_dc, op);
        DeleteObject(grip_pen);
    };
    let left_active = state.hover == Some(HitTarget::ResizeLeft);
    let right_active = state.hover == Some(HitTarget::ResizeRight);
    draw_grip(scale(4, state.dpi), left_active);
    draw_grip(w - scale(5, state.dpi), right_active);

    for btn in &state.buttons {
        let is_active_site = btn.target == HitTarget::Site(state.active_index);
        let is_active_pin = btn.target == HitTarget::Pin && state.pinned;
        let is_hovered = state.hover == Some(btn.target);
        let is_dragging_site =
            matches!(btn.target, HitTarget::Site(idx) if state.dragging_site == Some(idx));

        let fill_color = if is_active_site {
            Some(COL_PILL_ACTIVE)
        } else if is_active_pin {
            Some(COL_PIN_ACTIVE)
        } else if is_hovered || is_dragging_site {
            Some(COL_PILL_HOVER)
        } else {
            None
        };

        if let Some(col) = fill_color {
            let border_col = if is_dragging_site {
                COL_TEXT_ACTIVE
            } else {
                col
            };
            let brush = CreateSolidBrush(col);
            let pen = CreatePen(PS_SOLID as i32, 1, border_col);
            let ob = SelectObject(mem_dc, brush);
            let op = SelectObject(mem_dc, pen);
            RoundRect(
                mem_dc,
                btn.rect.left,
                btn.rect.top,
                btn.rect.right,
                btn.rect.bottom,
                radius,
                radius,
            );
            SelectObject(mem_dc, op);
            SelectObject(mem_dc, ob);
            DeleteObject(pen);
            DeleteObject(brush);
        }

        let active_text = is_active_site || is_active_pin || is_hovered || is_dragging_site;
        SetTextColor(
            mem_dc,
            if active_text {
                COL_TEXT_ACTIVE
            } else {
                COL_TEXT_MUTED
            },
        );
        let old_font = SelectObject(
            mem_dc,
            if !matches!(btn.target, HitTarget::Site(_)) {
                icon_font
            } else if is_active_site {
                font_bold
            } else {
                font
            },
        );
        let mut text_rect = btn.rect;
        let label_text: &str = if btn.target == HitTarget::Pin {
            if state.pinned {
                "\u{E840}"
            } else {
                "\u{E718}"
            }
        } else {
            &btn.label
        };
        let mut wide = to_wide(label_text);
        DrawTextW(
            mem_dc,
            wide.as_mut_ptr(),
            -1,
            &mut text_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(mem_dc, old_font);
    }

    DeleteObject(font);
    DeleteObject(font_bold);
    DeleteObject(icon_font);
}

unsafe fn create_ui_font(dpi: u32, bold: bool) -> HFONT {
    let height = -scale(12, dpi);
    let face = to_wide("Microsoft YaHei UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        if bold { FW_SEMIBOLD as i32 } else { FW_MEDIUM as i32 },
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}

unsafe fn create_icon_font(dpi: u32) -> HFONT {
    let height = -scale(11, dpi);
    let face = to_wide("Segoe Fluent Icons");
    CreateFontW(
        height,
        0,
        0,
        0,
        FW_NORMAL as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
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

//! 划词文字解读：静默读取选中文字 + 光标旁现代圆角解读卡片。

use crate::config::{ScreenshotPrompt, SiteEntry, Theme};
use crate::tab_switcher::{
    draw_custom_favicon, draw_site_icon, favicon_cache_path, site_icon, SiteIcon,
};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows::core::VARIANT;
use windows::Win32::Foundation::HWND as WinHwnd;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, SAFEARRAY};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextRange, TreeScope_Subtree, UIA_ControlTypePropertyId,
    UIA_DocumentControlTypeId, UIA_TextPatternId,
};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W,
    InvalidateRect, MonitorFromPoint, ReleaseDC, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipAddPathBezier, GdipClosePathFigure, GdipCreateFromHDC,
    GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics,
    GdipDeletePath, GdipDeletePen, GdipDrawLine, GdipDrawLines, GdipDrawPath, GdipFillPath,
    GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetSmoothingMode, GpBrush,
    GpGraphics, GpPath, GpPen, GpSolidFill, LineCapRound, LineJoinRound, PointF as GpPointF,
    SmoothingModeHighQuality, UnitPixel,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, Sleep};
use windows_sys::Win32::UI::Controls::{EM_SETMARGINS, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, MapVirtualKeyW, SendInput, SetFocus, TrackMouseEvent, INPUT,
    INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, TME_LEAVE,
    TRACKMOUSEEVENT, VK_C, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetParent,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SendMessageW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    CS_DROPSHADOW, DLGC_WANTALLKEYS, EC_LEFTMARGIN, EC_RIGHTMARGIN, ES_AUTOHSCROLL, GUITHREADINFO,
    GWLP_USERDATA, GWLP_WNDPROC, IDC_ARROW, IDC_HAND, MSG, SW_SHOW, WA_INACTIVE, WM_ACTIVATE,
    WM_CANCELMODE, WM_CHAR, WM_CLOSE, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETFONT, WM_SETCURSOR, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const CARD_CLASS: &str = "TopPeekSelectionCard";
const EM_SETCUEBANNER: u32 = 0x1501;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CARD_WIDTH_DIP: i32 = 416;
const DEFAULT_PROMPT: &str = "请解读以下内容：";
const CUE_BANNER: &str = "输入指令，留空回车默认解读...";
const SWITCH_TO_SHOT_LABEL: &str = "改用截图";

pub enum SelectionCardOutcome {
    Send {
        prompt: String,
        target_site_idx: Option<usize>,
        from_quick_prompt: bool,
        new_chat: bool,
    },
    SwitchToScreenshot,
    Cancel,
}

// ---------------------------------------------------------------------------
// 三层静默获取选中文字（聚焦 UIA → 前台可见失焦 Document UIA → 剪贴板兜底）
// ---------------------------------------------------------------------------

#[link(name = "oleaut32")]
extern "system" {
    fn SafeArrayGetLBound(psa: *const SAFEARRAY, ndim: u32, pllbound: *mut i32) -> i32;
    fn SafeArrayGetUBound(psa: *const SAFEARRAY, ndim: u32, plubound: *mut i32) -> i32;
    fn SafeArrayAccessData(psa: *const SAFEARRAY, ppvdata: *mut *mut std::ffi::c_void) -> i32;
    fn SafeArrayUnaccessData(psa: *const SAFEARRAY) -> i32;
    fn SafeArrayDestroy(psa: *mut SAFEARRAY) -> i32;
}

const MAX_UIA_DOCUMENTS_TO_SCAN: i32 = 32;

fn clip_rect_to_window(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    win: RECT,
) -> Option<(f64, f64, f64, f64)> {
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0
    {
        return None;
    }
    let left = x.max(win.left as f64);
    let top = y.max(win.top as f64);
    let right = (x + w).min(win.right as f64);
    let bottom = (y + h).min(win.bottom as f64);
    if right > left && bottom > top {
        Some((left, top, right, bottom))
    } else {
        None
    }
}

fn point_to_box_dist_sq(px: f64, py: f64, left: f64, top: f64, right: f64, bottom: f64) -> f64 {
    let cx = px.clamp(left, right);
    let cy = py.clamp(top, bottom);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy
}

fn visible_selection_distance(
    rects: &[(f64, f64, f64, f64)],
    win: RECT,
    cursor: Option<POINT>,
) -> Option<f64> {
    let mut best: Option<f64> = None;
    for &(x, y, w, h) in rects {
        if let Some((l, t, r, b)) = clip_rect_to_window(x, y, w, h, win) {
            let d = match cursor {
                Some(pt) => point_to_box_dist_sq(pt.x as f64, pt.y as f64, l, t, r, b),
                None => 0.0,
            };
            best = Some(match best {
                Some(cur) => cur.min(d),
                None => d,
            });
        }
    }
    best
}

fn uia_rect_intersects_window(doc: windows::Win32::Foundation::RECT, win: RECT) -> bool {
    doc.right > doc.left
        && doc.bottom > doc.top
        && doc.right > win.left
        && doc.left < win.right
        && doc.bottom > win.top
        && doc.top < win.bottom
}

unsafe fn read_text_range_rects(range: &IUIAutomationTextRange) -> Vec<(f64, f64, f64, f64)> {
    let Ok(psa) = range.GetBoundingRectangles() else {
        return Vec::new();
    };
    if psa.is_null() {
        return Vec::new();
    }
    let mut rects = Vec::new();
    if (*psa).cDims == 1 && (*psa).cbElements == std::mem::size_of::<f64>() as u32 {
        let mut lb = 0i32;
        let mut ub = -1i32;
        if SafeArrayGetLBound(psa, 1, &mut lb) >= 0
            && SafeArrayGetUBound(psa, 1, &mut ub) >= 0
            && ub >= lb
        {
            let count = (ub - lb + 1) as usize;
            if count >= 4 {
                let mut data: *mut std::ffi::c_void = null_mut();
                if SafeArrayAccessData(psa, &mut data) >= 0 && !data.is_null() {
                    let slice = std::slice::from_raw_parts(data as *const f64, count);
                    for chunk in slice.chunks_exact(4) {
                        let (x, y, w, h) = (chunk[0], chunk[1], chunk[2], chunk[3]);
                        if x.is_finite()
                            && y.is_finite()
                            && w.is_finite()
                            && h.is_finite()
                            && w > 0.0
                            && h > 0.0
                        {
                            rects.push((x, y, w, h));
                        }
                    }
                    SafeArrayUnaccessData(psa);
                }
            }
        }
    }
    SafeArrayDestroy(psa);
    rects
}

unsafe fn extract_uia_selection(
    el: &IUIAutomationElement,
    visible_in: Option<RECT>,
    cursor: Option<POINT>,
) -> Option<(String, f64)> {
    let pattern = el
        .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        .ok()?;
    let selection = pattern.GetSelection().ok()?;
    let count = selection.Length().ok()?;
    if count <= 0 {
        return None;
    }
    let mut out = String::new();
    let mut best_dist = f64::INFINITY;
    let mut any_visible = visible_in.is_none();
    for i in 0..count {
        let Ok(range) = selection.GetElement(i) else {
            continue;
        };
        if let Some(win) = visible_in {
            let rects = read_text_range_rects(&range);
            let Some(dist) = visible_selection_distance(&rects, win, cursor) else {
                continue;
            };
            any_visible = true;
            best_dist = best_dist.min(dist);
        }
        if let Ok(text) = range.GetText(8192) {
            out.push_str(&text.to_string());
        }
    }
    if !any_visible {
        return None;
    }
    let trimmed = out.trim();
    if trimmed.chars().count() >= 2 {
        Some((trimmed.to_string(), if best_dist.is_finite() { best_dist } else { 0.0 }))
    } else {
        None
    }
}

unsafe fn is_shell_window(hwnd: HWND) -> bool {
    let cls = class_name_of(hwnd);
    ["Progman", "WorkerW", "CabinetWClass"]
        .iter()
        .any(|c| cls.eq_ignore_ascii_case(c))
}

/// 扫描前台窗口内可见的 `Document` 元素（例如 Readest 等应用的嵌套 iframe），
/// 读取因浮动工具条抢焦点而变灰的失焦选区，并要求选区矩形落当前窗口视口内。
unsafe fn capture_unfocused_document_via_uia(automation: &IUIAutomation) -> Option<String> {
    let fg = GetForegroundWindow();
    if fg.is_null() || is_shell_window(fg) {
        return None;
    }
    let mut win_rect: RECT = std::mem::zeroed();
    if GetWindowRect(fg, &mut win_rect) == 0
        || win_rect.right <= win_rect.left
        || win_rect.bottom <= win_rect.top
    {
        return None;
    }
    let mut pt = POINT { x: 0, y: 0 };
    let cursor = if GetCursorPos(&mut pt) != 0 {
        Some(pt)
    } else {
        None
    };

    let root = automation.ElementFromHandle(WinHwnd(fg)).ok()?;
    let cond = automation
        .CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_DocumentControlTypeId.0),
        )
        .ok()?;
    let docs = root.FindAll(TreeScope_Subtree, &cond).ok()?;
    let count = docs.Length().ok()?.min(MAX_UIA_DOCUMENTS_TO_SCAN);

    let mut best: Option<(String, f64)> = None;
    for i in 0..count {
        let Ok(doc) = docs.GetElement(i) else {
            continue;
        };
        if doc.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
            continue;
        }
        if let Ok(doc_rc) = doc.CurrentBoundingRectangle() {
            if !uia_rect_intersects_window(doc_rc, win_rect) {
                continue;
            }
        }
        if let Some((text, dist)) = extract_uia_selection(&doc, Some(win_rect), cursor) {
            let replace = match &best {
                None => true,
                Some((_, best_dist)) => dist < *best_dist,
            };
            if replace {
                best = Some((text, dist));
                if dist == 0.0 {
                    break;
                }
            }
        }
    }
    best.map(|(text, _)| text)
}

fn uia_worker_sender() -> Option<&'static std::sync::mpsc::Sender<std::sync::mpsc::Sender<Option<String>>>> {
    use std::sync::{mpsc, OnceLock};
    static WORKER: OnceLock<Option<mpsc::Sender<mpsc::Sender<Option<String>>>>> = OnceLock::new();
    WORKER
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel::<mpsc::Sender<Option<String>>>();
            let spawned = std::thread::Builder::new()
                .name("uia-selection".into())
                .spawn(move || unsafe {
                    use windows::Win32::System::Com::{
                        CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED,
                    };
                    let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                    let automation: Option<IUIAutomation> = CoCreateInstance(
                        &CUIAutomation,
                        None::<&windows::core::IUnknown>,
                        CLSCTX_INPROC_SERVER,
                    )
                    .ok();
                    while let Ok(reply) = rx.recv() {
                        let result = automation.as_ref().and_then(|auto| {
                            if let Ok(focused) = auto.GetFocusedElement() {
                                if let Some((text, _)) = extract_uia_selection(&focused, None, None)
                                {
                                    return Some(text);
                                }
                            }
                            capture_unfocused_document_via_uia(auto)
                        });
                        let _ = reply.send(result);
                    }
                    if com_ok {
                        CoUninitialize();
                    }
                });
            spawned.ok().map(|_| tx)
        })
        .as_ref()
}

fn capture_via_uia() -> Option<String> {
    unsafe {
        // 避免前台为 TopPeek 自身窗口时触发同进程 UIA 探测。
        let fg = GetForegroundWindow();
        if !fg.is_null() {
            let mut fg_pid = 0u32;
            GetWindowThreadProcessId(fg, &mut fg_pid);
            if fg_pid == GetCurrentProcessId() {
                return None;
            }
        }
    }
    let tx = uia_worker_sender()?;
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    if tx.send(reply_tx).is_err() {
        return None;
    }
    // 硬性 160ms 超时上限：即使前台应用可访问性树庞大或卡死，也绝不卡住截图热键触发。
    reply_rx
        .recv_timeout(std::time::Duration::from_millis(160))
        .ok()
        .flatten()
}

unsafe fn class_name_of(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

/// 桌面/资源管理器处于前台时，只有真正聚焦在 Edit 类控件上才尝试 Ctrl+C，避免误复制文件。
unsafe fn should_skip_clipboard_probe() -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() {
        return false;
    }
    let mut fg_pid = 0u32;
    let tid = GetWindowThreadProcessId(fg, &mut fg_pid);
    if fg_pid == GetCurrentProcessId() {
        return true;
    }
    let fg_cls = class_name_of(fg);
    // 跳过终端、控制台、SSH 与远程桌面窗口，避免发送 Ctrl+C (SIGINT) 误杀前台任务。
    if matches!(
        fg_cls.as_str(),
        "CASCADIA_HOSTING_WINDOW_CLASS"
            | "ConsoleWindowClass"
            | "mintty"
            | "VirtualConsoleClass"
            | "Alacritty"
            | "org.wezfurlong.wezterm"
            | "PuTTY"
            | "TscShellContainerClass"
            | "VMUIFrame"
            | "Qt5QWindowIcon"
    ) {
        return true;
    }
    if !is_shell_window(fg) {
        return false;
    }
    let mut info: GUITHREADINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    let focus = if tid != 0 && GetGUIThreadInfo(tid, &mut info) != 0 {
        info.hwndFocus
    } else {
        null_mut()
    };
    let focus_cls = class_name_of(focus).to_ascii_lowercase();
    !focus_cls.contains("edit")
}

unsafe fn open_clipboard_with_retry() -> bool {
    for attempt in 0..6 {
        if OpenClipboard(null_mut()) != 0 {
            return true;
        }
        if attempt + 1 < 6 {
            Sleep(5);
        }
    }
    false
}

fn is_hglobal_clipboard_format(fmt: u32) -> bool {
    // 跳过 GDI 对象/渲染器句柄格式与保留区，防止 GlobalSize/GlobalLock 访问非 HGLOBAL 句柄。
    !matches!(
        fmt,
        2 | 3 | 9 | 14 | 0x0080 | 0x0082 | 0x0083 | 0x008E | 0x0200..=0x03FF
    )
}

unsafe fn snapshot_clipboard_after_open() -> Vec<(u32, Vec<u8>)> {
    const MAX_BACKUP_TOTAL_BYTES: usize = 32 * 1024 * 1024;
    let mut entries = Vec::new();
    let mut total_bytes = 0usize;
    let mut fmt = EnumClipboardFormats(0);
    while fmt != 0 {
        if is_hglobal_clipboard_format(fmt) {
            let handle = GetClipboardData(fmt);
            if !handle.is_null() {
                let sz = GlobalSize(handle);
                if sz > 0 && total_bytes.saturating_add(sz) <= MAX_BACKUP_TOTAL_BYTES {
                    let ptr = GlobalLock(handle) as *const u8;
                    if !ptr.is_null() {
                        let bytes = std::slice::from_raw_parts(ptr, sz).to_vec();
                        GlobalUnlock(handle);
                        total_bytes += bytes.len();
                        entries.push((fmt, bytes));
                    }
                }
            }
        }
        fmt = EnumClipboardFormats(fmt);
    }
    entries
}

unsafe fn restore_clipboard_entries_after_open(entries: &[(u32, Vec<u8>)]) {
    let _ = EmptyClipboard();
    for (fmt, bytes) in entries {
        if bytes.is_empty() {
            continue;
        }
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if hmem.is_null() {
            continue;
        }
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            GlobalFree(hmem);
            continue;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        GlobalUnlock(hmem);
        if SetClipboardData(*fmt, hmem).is_null() {
            GlobalFree(hmem);
        }
    }
}

unsafe fn clipboard_unicode_after_open() -> Option<Vec<u16>> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
        return None;
    }
    let handle = GetClipboardData(CF_UNICODETEXT);
    if handle.is_null() {
        return None;
    }
    let max_units = GlobalSize(handle) / std::mem::size_of::<u16>();
    if max_units == 0 {
        return None;
    }
    let ptr = GlobalLock(handle) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while len < max_units && *ptr.add(len) != 0 {
        len += 1;
    }
    let data = std::slice::from_raw_parts(ptr, len).to_vec();
    GlobalUnlock(handle);
    Some(data)
}

unsafe fn set_clipboard_unicode_after_open(data: &[u16]) -> bool {
    let bytes = (data.len() + 1) * std::mem::size_of::<u16>();
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if hmem.is_null() {
        return false;
    }
    let ptr = GlobalLock(hmem) as *mut u16;
    if ptr.is_null() {
        GlobalFree(hmem);
        return false;
    }
    if !data.is_empty() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
    }
    *ptr.add(data.len()) = 0;
    GlobalUnlock(hmem);
    if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
        GlobalFree(hmem);
        false
    } else {
        true
    }
}

pub fn write_text_to_clipboard(text: &str) -> bool {
    let data: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        if !open_clipboard_with_retry() {
            return false;
        }
        let ok = EmptyClipboard() != 0 && set_clipboard_unicode_after_open(&data);
        CloseClipboard();
        ok
    }
}

fn is_extended_vk(vk: u16) -> bool {
    matches!(vk, VK_RMENU | VK_RCONTROL | VK_LWIN | VK_RWIN)
}

fn key_event(vk: u16, keyup: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
    let mut flags = if keyup { KEYEVENTF_KEYUP } else { 0 };
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn capture_via_clipboard() -> Option<String> {
    unsafe {
        if should_skip_clipboard_probe() {
            return None;
        }
        let seq_before = GetClipboardSequenceNumber();
        if !open_clipboard_with_retry() {
            return None;
        }
        let backup = snapshot_clipboard_after_open();
        CloseClipboard();

        let ctrl_already_down =
            GetAsyncKeyState(VK_LCONTROL as i32) < 0 || GetAsyncKeyState(VK_RCONTROL as i32) < 0;
        let mut inputs: Vec<INPUT> = Vec::with_capacity(10);
        for vk in [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN] {
            if GetAsyncKeyState(vk as i32) < 0 {
                inputs.push(key_event(vk, true));
            }
        }
        if !ctrl_already_down {
            inputs.push(key_event(VK_CONTROL, false));
        }
        inputs.push(key_event(VK_C, false));
        inputs.push(key_event(VK_C, true));
        if !ctrl_already_down {
            inputs.push(key_event(VK_CONTROL, true));
        }
        let sent = SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        if sent != inputs.len() as u32 {
            // 若部分发送失败，确保不会把合成按下的 Ctrl 留在按下状态。
            if !ctrl_already_down {
                let release = [key_event(VK_C, true), key_event(VK_CONTROL, true)];
                SendInput(
                    release.len() as u32,
                    release.as_ptr(),
                    std::mem::size_of::<INPUT>() as i32,
                );
            }
            return None;
        }

        let mut changed = false;
        for _ in 0..9 {
            Sleep(10);
            if GetClipboardSequenceNumber() != seq_before {
                changed = true;
                break;
            }
        }
        if !changed {
            return None;
        }
        if !open_clipboard_with_retry() {
            return None;
        }
        let is_file_drop = IsClipboardFormatAvailable(CF_HDROP) != 0;
        let new_text = if is_file_drop {
            None
        } else {
            clipboard_unicode_after_open()
        };
        restore_clipboard_entries_after_open(&backup);
        CloseClipboard();
        let data = new_text?;
        let text = String::from_utf16_lossy(&data);
        let trimmed = text.trim();
        if is_meaningful_selection(trimmed) {
            Some(trimmed.to_string())
        } else {
            None
        }
    }
}

pub fn capture_selected_text() -> Option<String> {
    if let Some(text) = capture_via_uia() {
        return Some(text);
    }
    capture_via_clipboard()
}

fn is_meaningful_selection(trimmed: &str) -> bool {
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if chars.next().is_some() {
        return true;
    }
    // 允许单个非 ASCII 字符（例如查单个汉字、公式符号），避免误过滤单字解读。
    !first.is_ascii()
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn colorref_to_argb(c: u32) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

fn blend_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mut out = 0u32;
    for shift in [0u32, 8, 16] {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        let value = (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32;
        out |= value << shift;
    }
    out
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

#[derive(Clone, Copy)]
struct CardPalette {
    bg: u32,
    surface: u32,
    preview_bg: u32,
    quote_bar: u32,
    border: u32,
    keycap_bg: u32,
    keycap_border: u32,
    text: u32,
    muted: u32,
    primary_bg: u32,
    primary_fg: u32,
    hover: u32,
    hover_border: u32,
    dark_mode: i32,
}

fn card_palette(theme: Theme) -> CardPalette {
    match theme {
        Theme::Light => CardPalette {
            bg: rgb(249, 250, 252),
            surface: rgb(255, 255, 255),
            preview_bg: rgb(240, 242, 246),
            quote_bar: rgb(176, 184, 198),
            border: rgb(224, 228, 235),
            keycap_bg: rgb(242, 244, 248),
            keycap_border: rgb(216, 221, 230),
            text: rgb(24, 26, 32),
            muted: rgb(108, 114, 126),
            primary_bg: rgb(42, 47, 66),
            primary_fg: rgb(255, 255, 255),
            hover: rgb(243, 245, 249),
            hover_border: rgb(196, 203, 214),
            dark_mode: 0,
        },
        Theme::Dark => CardPalette {
            bg: rgb(28, 30, 35),
            surface: rgb(37, 40, 48),
            preview_bg: rgb(33, 36, 43),
            quote_bar: rgb(92, 102, 120),
            border: rgb(52, 56, 66),
            keycap_bg: rgb(44, 48, 56),
            keycap_border: rgb(68, 73, 86),
            text: rgb(240, 242, 246),
            muted: rgb(154, 160, 174),
            primary_bg: rgb(232, 236, 244),
            primary_fg: rgb(22, 24, 30),
            hover: rgb(45, 49, 59),
            hover_border: rgb(78, 84, 98),
            dark_mode: 1,
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardHover {
    Switch,
    Send,
    Chip(usize),
    Target,
    NewChat,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextStyle {
    SingleCenter,
    SingleLeftEllipsis,
    Preview,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontKind {
    Small,
    Keycap,
}

struct TextTask {
    rc: RECT,
    text: Vec<u16>,
    color: u32,
    font_kind: FontKind,
    style: TextStyle,
}

struct CardState {
    pal: CardPalette,
    dpi: u32,
    font: HFONT,
    small_font: HFONT,
    keycap_font: HFONT,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    edit_hwnd: HWND,
    edit_old_proc: isize,
    width: i32,
    height: i32,
    top_label: String,
    meta_rect: RECT,
    switch_rect: RECT,
    switch_label_rect: RECT,
    switch_keycap_rect: RECT,
    preview_rect: RECT,
    preview_text_rect: RECT,
    quote_bar_rect: RECT,
    preview_text: String,
    input_rect: RECT,
    send_rect: RECT,
    chip_rects: Vec<RECT>,
    chip_texts: Vec<String>,
    target_rect: RECT,
    new_chat_rect: RECT,
    target_text: String,
    prompts: Vec<ScreenshotPrompt>,
    sites: Vec<SiteEntry>,
    site_names: Vec<String>,
    selected_site_idx: usize,
    new_chat: bool,
    new_chat_overridden: bool,
    hover: Option<CardHover>,
    tracking_leave: bool,
    ready: bool,
    done: bool,
    outcome: Option<SelectionCardOutcome>,
}

unsafe fn create_card_font(dpi: u32, size_dip: i32) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, size_dip, false)
}

unsafe fn measure_text_width(hdc: HDC, font: HFONT, text: &str) -> i32 {
    if hdc.is_null() || text.is_empty() {
        return 0;
    }
    let old = SelectObject(hdc, font);
    let wide = to_wide(text);
    let mut sz: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(hdc, wide.as_ptr(), (wide.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old);
    sz.cx
}

unsafe fn measure_line_height(hdc: HDC, font: HFONT, fallback: i32) -> i32 {
    if hdc.is_null() {
        return fallback;
    }
    let old = SelectObject(hdc, font);
    let sample = to_wide("Ag中");
    let mut sz: SIZE = std::mem::zeroed();
    let ok = GetTextExtentPoint32W(hdc, sample.as_ptr(), (sample.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old);
    if ok != 0 && sz.cy > 0 {
        sz.cy
    } else {
        fallback
    }
}

unsafe fn measure_wrapped_height(
    hdc: HDC,
    font: HFONT,
    text: &str,
    max_width: i32,
    line_h: i32,
    max_lines: i32,
) -> i32 {
    if hdc.is_null() || text.is_empty() {
        return line_h;
    }
    let old = SelectObject(hdc, font);
    let mut wide = to_wide(text);
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: max_width.max(1),
        bottom: 0,
    };
    DrawTextW(
        hdc,
        wide.as_mut_ptr(),
        -1,
        &mut rc,
        DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
    );
    SelectObject(hdc, old);
    let h = rc.bottom - rc.top;
    h.clamp(line_h, line_h * max_lines.max(1))
}

fn collapse_preview_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim_end().to_string()
}

unsafe fn add_round_rect_path(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let d = (r * 2.0).min(w).min(h).max(0.0);
    if d <= 0.01 {
        GdipAddPathArc(path, x, y, 0.1, 0.1, 180.0, 90.0);
        GdipAddPathArc(path, x + w - 0.1, y, 0.1, 0.1, 270.0, 90.0);
        GdipAddPathArc(path, x + w - 0.1, y + h - 0.1, 0.1, 0.1, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - 0.1, 0.1, 0.1, 90.0, 90.0);
        GdipClosePathFigure(path);
        return;
    }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
}

unsafe fn fill_round_rect(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill_col: u32,
    stroke_col: Option<u32>,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return;
    }
    add_round_rect_path(path, x, y, w, h, r);
    let mut fill: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(colorref_to_argb(fill_col), &mut fill) == 0 && !fill.is_null() {
        GdipFillPath(g, fill as *mut GpBrush, path);
        GdipDeleteBrush(fill as *mut GpBrush);
    }
    if let Some(sc) = stroke_col {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(colorref_to_argb(sc), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe fn draw_sparkle_icon(g: *mut GpGraphics, rc: &RECT) {
    let cx = (rc.left + rc.right) as f32 * 0.5;
    let cy = (rc.top + rc.bottom) as f32 * 0.5;
    let r = ((rc.right - rc.left).min(rc.bottom - rc.top) as f32 * 0.46).max(3.0);
    let c = r * 0.18;

    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
        GdipAddPathBezier(path, cx, cy - r, cx, cy - c, cx + c, cy, cx + r, cy);
        GdipAddPathBezier(path, cx + r, cy, cx + c, cy, cx, cy + c, cx, cy + r);
        GdipAddPathBezier(path, cx, cy + r, cx, cy + c, cx - c, cy, cx - r, cy);
        GdipAddPathBezier(path, cx - r, cy, cx - c, cy, cx, cy - c, cx, cy - r);
        GdipClosePathFigure(path);

        let mut fill: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(colorref_to_argb(rgb(78, 134, 245)), &mut fill) == 0
            && !fill.is_null()
        {
            GdipFillPath(g, fill as *mut GpBrush, path);
            GdipDeleteBrush(fill as *mut GpBrush);
        }
        GdipDeletePath(path);
    }

    // 中心浅青高光点缀
    let ir = (r * 0.28).max(1.2);
    let ic = ir * 0.25;
    let mut inner: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut inner) == 0 && !inner.is_null() {
        GdipAddPathBezier(inner, cx, cy - ir, cx, cy - ic, cx + ic, cy, cx + ir, cy);
        GdipAddPathBezier(inner, cx + ir, cy, cx + ic, cy, cx, cy + ic, cx, cy + ir);
        GdipAddPathBezier(inner, cx, cy + ir, cx, cy + ic, cx - ic, cy, cx - ir, cy);
        GdipAddPathBezier(inner, cx - ir, cy, cx - ic, cy, cx, cy - ic, cx, cy - ir);
        GdipClosePathFigure(inner);

        let mut hi: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(colorref_to_argb(rgb(162, 226, 255)), &mut hi) == 0
            && !hi.is_null()
        {
            GdipFillPath(g, hi as *mut GpBrush, inner);
            GdipDeleteBrush(hi as *mut GpBrush);
        }
        GdipDeletePath(inner);
    }
}

unsafe fn layout_header_rects_with_dc(state: &mut CardState, hdc: HDC) {
    let dpi = state.dpi;
    let pad_x = scale(14, dpi);
    let pad_top = scale(12, dpi);
    let top_h = scale(28, dpi);
    let width = if state.width > 0 {
        state.width
    } else {
        scale(CARD_WIDTH_DIP, dpi)
    };

    let label_w = measure_text_width(hdc, state.small_font, SWITCH_TO_SHOT_LABEL);
    let tab_w = measure_text_width(hdc, state.keycap_font, "Tab") + scale(10, dpi);
    let sw_pad_l = scale(10, dpi);
    let sw_pad_r = scale(7, dpi);
    let sw_gap = scale(6, dpi);
    let switch_w = sw_pad_l + label_w + sw_gap + tab_w + sw_pad_r;
    let switch_rect = RECT {
        left: width - pad_x - switch_w,
        top: pad_top,
        right: width - pad_x,
        bottom: pad_top + top_h,
    };
    let switch_label_rect = RECT {
        left: switch_rect.left + sw_pad_l,
        top: pad_top,
        right: switch_rect.left + sw_pad_l + label_w + scale(2, dpi),
        bottom: pad_top + top_h,
    };
    let keycap_h = scale(18, dpi);
    let keycap_y = pad_top + (top_h - keycap_h) / 2;
    let switch_keycap_rect = RECT {
        left: switch_rect.right - sw_pad_r - tab_w,
        top: keycap_y,
        right: switch_rect.right - sw_pad_r,
        bottom: keycap_y + keycap_h,
    };

    let new_chat_btn_w = if !state.site_names.is_empty() {
        top_h
    } else {
        0
    };
    let new_chat_gap = if new_chat_btn_w > 0 {
        scale(6, dpi)
    } else {
        0
    };

    let target_rect = if !state.site_names.is_empty() {
        let icon_space = scale(25, dpi);
        let right_space = if state.site_names.len() > 1 {
            scale(18, dpi)
        } else {
            scale(10, dpi)
        };
        let max_target_w = (switch_rect.left - pad_x - new_chat_btn_w - new_chat_gap - scale(76, dpi))
            .max(scale(72, dpi));
        let name_w = measure_text_width(hdc, state.small_font, &state.target_text);
        let target_w = (icon_space + name_w + right_space)
            .min(max_target_w)
            .max(scale(60, dpi));
        RECT {
            left: pad_x,
            top: pad_top,
            right: pad_x + target_w,
            bottom: pad_top + top_h,
        }
    } else {
        std::mem::zeroed()
    };

    let new_chat_rect = if target_rect.right > target_rect.left && new_chat_btn_w > 0 {
        RECT {
            left: target_rect.right + new_chat_gap,
            top: pad_top,
            right: target_rect.right + new_chat_gap + new_chat_btn_w,
            bottom: pad_top + top_h,
        }
    } else {
        std::mem::zeroed()
    };

    let meta_left = if new_chat_rect.right > new_chat_rect.left {
        new_chat_rect.right + scale(8, dpi)
    } else if target_rect.right > target_rect.left {
        target_rect.right + scale(8, dpi)
    } else {
        pad_x
    };
    let meta_rect = RECT {
        left: meta_left,
        top: pad_top,
        right: (switch_rect.left - scale(8, dpi)).max(meta_left),
        bottom: pad_top + top_h,
    };

    state.switch_rect = switch_rect;
    state.switch_label_rect = switch_label_rect;
    state.switch_keycap_rect = switch_keycap_rect;
    state.target_rect = target_rect;
    state.new_chat_rect = new_chat_rect;
    state.meta_rect = meta_rect;
}

unsafe fn layout_header_rects(state: &mut CardState) {
    let hdc = GetDC(null_mut());
    layout_header_rects_with_dc(state, hdc);
    if !hdc.is_null() {
        ReleaseDC(null_mut(), hdc);
    }
}

unsafe fn build_layout(state: &mut CardState, collapsed: &str, prompts: &[ScreenshotPrompt]) {
    let dpi = state.dpi;
    let small_font = state.small_font;
    let pad_x = scale(14, dpi);
    let pad_top = scale(12, dpi);
    let pad_bottom = scale(14, dpi);
    let gap = scale(10, dpi);
    let width = scale(CARD_WIDTH_DIP, dpi);
    let inner_w = width - pad_x * 2;
    let top_h = scale(28, dpi);

    state.width = width;
    let hdc = GetDC(null_mut());
    layout_header_rects_with_dc(state, hdc);

    // 引用预览区
    let preview_top = pad_top + top_h + gap;
    let preview_pad_l = scale(20, dpi);
    let preview_pad_r = scale(12, dpi);
    let preview_pad_y = scale(9, dpi);
    let line_h = measure_line_height(hdc, small_font, scale(17, dpi));
    let text_w = (inner_w - preview_pad_l - preview_pad_r).max(1);
    let text_h = measure_wrapped_height(hdc, small_font, collapsed, text_w, line_h, 2);
    let preview_h = text_h + preview_pad_y * 2;
    let preview_rect = RECT {
        left: pad_x,
        top: preview_top,
        right: width - pad_x,
        bottom: preview_top + preview_h,
    };
    let preview_text_rect = RECT {
        left: preview_rect.left + preview_pad_l,
        top: preview_rect.top + preview_pad_y,
        right: preview_rect.right - preview_pad_r,
        bottom: preview_rect.bottom - preview_pad_y,
    };
    let quote_left = preview_rect.left + scale(10, dpi);
    let quote_bar_rect = RECT {
        left: quote_left,
        top: preview_rect.top + scale(9, dpi),
        right: quote_left + scale(3, dpi).max(2),
        bottom: preview_rect.bottom - scale(9, dpi),
    };

    // 复合输入栏 + 内嵌发送按钮
    let input_top = preview_rect.bottom + gap;
    let input_h = scale(38, dpi);
    let input_rect = RECT {
        left: pad_x,
        top: input_top,
        right: width - pad_x,
        bottom: input_top + input_h,
    };
    let send_inset = scale(4, dpi);
    let send_w = scale(36, dpi);
    let send_rect = RECT {
        left: input_rect.right - send_inset - send_w,
        top: input_rect.top + send_inset,
        right: input_rect.right - send_inset,
        bottom: input_rect.bottom - send_inset,
    };

    // 底部等宽快捷网格（前 5 条，去掉 12345 序号）
    let n = prompts.len().min(5);
    let mut chip_rects = Vec::with_capacity(n);
    let mut chip_texts = Vec::with_capacity(n);
    let final_bottom = if n > 0 {
        let chip_top = input_rect.bottom + gap;
        let chip_h = scale(30, dpi);
        let chip_gap = scale(8, dpi);
        let tile_w = (inner_w - chip_gap * (n as i32 - 1)) / (n as i32);
        for (i, prompt) in prompts.iter().enumerate().take(n) {
            let label_raw = prompt.label.trim();
            let label_src = if label_raw.is_empty() {
                prompt.prompt.trim()
            } else {
                label_raw
            };
            let left = pad_x + (i as i32) * (tile_w + chip_gap);
            let right = if i + 1 == n {
                width - pad_x
            } else {
                left + tile_w
            };
            chip_rects.push(RECT {
                left,
                top: chip_top,
                right,
                bottom: chip_top + chip_h,
            });
            chip_texts.push(label_src.to_string());
        }
        chip_top + chip_h
    } else {
        input_rect.bottom
    };

    if !hdc.is_null() {
        ReleaseDC(null_mut(), hdc);
    }
    state.height = final_bottom + pad_bottom;
    state.preview_rect = preview_rect;
    state.preview_text_rect = preview_text_rect;
    state.quote_bar_rect = quote_bar_rect;
    state.input_rect = input_rect;
    state.send_rect = send_rect;
    state.chip_rects = chip_rects;
    state.chip_texts = chip_texts;
}

unsafe fn compute_card_position(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let work = if GetMonitorInfoW(hmon, &mut mi) != 0 {
        mi.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    };
    let off = scale(12, dpi);
    let mut x = pt.x + off;
    let mut y = pt.y + off;
    if x + width > work.right - 4 {
        x = pt.x - width - off;
    }
    if y + height > work.bottom - 4 {
        y = pt.y - height - off;
    }
    let min_x = work.left + 4;
    let max_x = (work.right - width - 4).max(min_x);
    let min_y = work.top + 4;
    let max_y = (work.bottom - height - 4).max(min_y);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

fn pt_in_rect(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn hit_test_card(state: &CardState, x: i32, y: i32) -> Option<CardHover> {
    if pt_in_rect(&state.switch_rect, x, y) {
        return Some(CardHover::Switch);
    }
    if pt_in_rect(&state.send_rect, x, y) {
        return Some(CardHover::Send);
    }
    for (i, rc) in state.chip_rects.iter().enumerate() {
        if pt_in_rect(rc, x, y) {
            return Some(CardHover::Chip(i));
        }
    }
    if state.new_chat_rect.right > state.new_chat_rect.left
        && pt_in_rect(&state.new_chat_rect, x, y)
    {
        return Some(CardHover::NewChat);
    }
    if state.site_names.len() > 1
        && state.target_rect.right > state.target_rect.left
        && pt_in_rect(&state.target_rect, x, y)
    {
        return Some(CardHover::Target);
    }
    None
}

unsafe fn read_hwnd_text(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

fn no_modifiers_down() -> bool {
    for vk in [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN] {
        if unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 } {
            return false;
        }
    }
    true
}

fn digit_prompt_index(vk: u32) -> Option<usize> {
    if (b'1' as u32..=b'9' as u32).contains(&vk) {
        Some((vk - b'1' as u32) as usize)
    } else {
        None
    }
}

fn finish_card(state: &mut CardState, outcome: SelectionCardOutcome) {
    state.outcome = Some(outcome);
    state.done = true;
}

unsafe fn send_with_edit_text(state: &mut CardState) {
    let raw = read_hwnd_text(state.edit_hwnd);
    let trimmed = raw.trim();
    let prompt = if trimmed.is_empty() {
        DEFAULT_PROMPT.to_string()
    } else {
        trimmed.to_string()
    };
    let target = state.selected_site_idx;
    finish_card(
        state,
        SelectionCardOutcome::Send {
            prompt,
            target_site_idx: Some(target),
            from_quick_prompt: false,
            new_chat: state.new_chat,
        },
    );
}

fn send_prompt_by_index(state: &mut CardState, idx: usize) -> bool {
    let Some(prompt) = state.prompts.get(idx).cloned() else {
        return false;
    };
    let mut target = state.selected_site_idx;
    if let Some(name) = prompt
        .target_site
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(pos) = state
            .site_names
            .iter()
            .position(|n| n == name)
            .or_else(|| {
                state
                    .site_names
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(name))
            })
        {
            target = pos;
        }
    }
    let effective_new_chat = if state.new_chat_overridden {
        state.new_chat
    } else {
        prompt.new_chat.resolve(state.new_chat)
    };
    finish_card(
        state,
        SelectionCardOutcome::Send {
            prompt: prompt.prompt.clone(),
            target_site_idx: Some(target),
            from_quick_prompt: true,
            new_chat: effective_new_chat,
        },
    );
    true
}

unsafe fn paint_card(hdc: HDC, state: &CardState) {
    let pal = state.pal;
    let dpi = state.dpi;
    let w = state.width.max(1);
    let h = state.height.max(1);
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
    FillRect(mem_dc, &full, state.bg_brush);

    let switch_hover = state.hover == Some(CardHover::Switch);
    let send_hover = state.hover == Some(CardHover::Send);
    let target_hover = state.site_names.len() > 1 && state.hover == Some(CardHover::Target);
    let new_chat_hover = state.hover == Some(CardHover::NewChat);
    let u = dpi as f32 / 96.0;

    // ---------- 阶段 1：纯 GDI+ 圆角块、图标与边框 ----------
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 顶栏左侧：目标站点锚点按钮
        if state.target_rect.right > state.target_rect.left {
            let tr = state.target_rect;
            fill_round_rect(
                g,
                tr.left as f32 + 0.5,
                tr.top as f32 + 0.5,
                (tr.right - tr.left - 1) as f32,
                (tr.bottom - tr.top - 1) as f32,
                scale(8, dpi) as f32,
                if target_hover { pal.hover } else { pal.surface },
                Some(if target_hover {
                    pal.hover_border
                } else {
                    pal.border
                }),
            );
            let icon_sz = scale(14, dpi);
            let icon_rc = RECT {
                left: tr.left + scale(7, dpi),
                top: tr.top + ((tr.bottom - tr.top) - icon_sz) / 2,
                right: tr.left + scale(7, dpi) + icon_sz,
                bottom: tr.top + ((tr.bottom - tr.top) - icon_sz) / 2 + icon_sz,
            };
            let mut drew_site_icon = false;
            if let Some(site) = state.sites.get(state.selected_site_idx) {
                let icon = site_icon(site);
                if icon != SiteIcon::Initial {
                    draw_site_icon(g, &icon_rc, icon);
                    drew_site_icon = true;
                } else if let Some(path) = favicon_cache_path(&site.url) {
                    if path.exists() {
                        drew_site_icon = draw_custom_favicon(g, &icon_rc, &path);
                    }
                }
            }
            if !drew_site_icon {
                draw_sparkle_icon(g, &icon_rc);
            }
            if state.site_names.len() > 1 {
                let mut pen: *mut GpPen = null_mut();
                if GdipCreatePen1(
                    colorref_to_argb(pal.muted),
                    (1.3 * u).max(1.1),
                    UnitPixel,
                    &mut pen,
                ) == 0
                    && !pen.is_null()
                {
                    GdipSetPenStartCap(pen, LineCapRound);
                    GdipSetPenEndCap(pen, LineCapRound);
                    GdipSetPenLineJoin(pen, LineJoinRound);
                    let vx = (tr.right - scale(10, dpi)) as f32;
                    let vy = (tr.top + tr.bottom) as f32 * 0.5;
                    let chev = [
                        GpPointF {
                            X: vx - 3.0 * u,
                            Y: vy - 1.3 * u,
                        },
                        GpPointF {
                            X: vx,
                            Y: vy + 1.8 * u,
                        },
                        GpPointF {
                            X: vx + 3.0 * u,
                            Y: vy - 1.3 * u,
                        },
                    ];
                    GdipDrawLines(g, pen, chev.as_ptr(), chev.len() as i32);
                    GdipDeletePen(pen);
                }
            }
        }

        // 顶栏：临时「新开会话」图标切换按钮
        if state.new_chat_rect.right > state.new_chat_rect.left {
            let nr = state.new_chat_rect;
            let (nc_fill, nc_border, nc_icon) = if state.new_chat {
                if pal.dark_mode != 0 {
                    (rgb(38, 52, 78), rgb(108, 160, 255), rgb(128, 178, 255))
                } else {
                    (rgb(235, 242, 255), rgb(78, 134, 245), rgb(52, 110, 230))
                }
            } else if new_chat_hover {
                (pal.hover, pal.hover_border, pal.text)
            } else {
                (pal.surface, pal.border, pal.muted)
            };
            fill_round_rect(
                g,
                nr.left as f32 + 0.5,
                nr.top as f32 + 0.5,
                (nr.right - nr.left - 1) as f32,
                (nr.bottom - nr.top - 1) as f32,
                scale(8, dpi) as f32,
                nc_fill,
                Some(nc_border),
            );
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(
                colorref_to_argb(nc_icon),
                (1.4 * u).max(1.2),
                UnitPixel,
                &mut pen,
            ) == 0
                && !pen.is_null()
            {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipSetPenLineJoin(pen, LineJoinRound);
                let cx = (nr.left + nr.right) as f32 * 0.5;
                let cy = (nr.top + nr.bottom) as f32 * 0.5;
                let pt = |dx: f32, dy: f32| GpPointF {
                    X: cx + dx * u,
                    Y: cy + dy * u,
                };
                let bubble = [
                    pt(-5.2, 5.0),
                    pt(-5.2, -4.0),
                    pt(-4.2, -4.8),
                    pt(4.2, -4.8),
                    pt(5.2, -4.0),
                    pt(5.2, 2.2),
                    pt(4.2, 3.0),
                    pt(-2.4, 3.0),
                    pt(-5.2, 5.0),
                ];
                GdipDrawLines(g, pen, bubble.as_ptr(), bubble.len() as i32);
                let py = -0.9;
                let h0 = pt(-2.1, py);
                let h1 = pt(2.1, py);
                let v0 = pt(0.0, py - 2.1);
                let v1 = pt(0.0, py + 2.1);
                GdipDrawLine(g, pen, h0.X, h0.Y, h1.X, h1.Y);
                GdipDrawLine(g, pen, v0.X, v0.Y, v1.X, v1.Y);
                GdipDeletePen(pen);
            }
        }

        // 顶栏右侧：改用截图 + 内嵌 Tab 键帽
        fill_round_rect(
            g,
            state.switch_rect.left as f32 + 0.5,
            state.switch_rect.top as f32 + 0.5,
            (state.switch_rect.right - state.switch_rect.left - 1) as f32,
            (state.switch_rect.bottom - state.switch_rect.top - 1) as f32,
            scale(8, dpi) as f32,
            if switch_hover { pal.hover } else { pal.surface },
            Some(if switch_hover {
                pal.hover_border
            } else {
                pal.border
            }),
        );
        fill_round_rect(
            g,
            state.switch_keycap_rect.left as f32 + 0.5,
            state.switch_keycap_rect.top as f32 + 0.5,
            (state.switch_keycap_rect.right - state.switch_keycap_rect.left - 1) as f32,
            (state.switch_keycap_rect.bottom - state.switch_keycap_rect.top - 1) as f32,
            scale(4, dpi) as f32,
            pal.keycap_bg,
            Some(pal.keycap_border),
        );

        // 引用预览区 + 左侧圆角竖线
        fill_round_rect(
            g,
            state.preview_rect.left as f32,
            state.preview_rect.top as f32,
            (state.preview_rect.right - state.preview_rect.left) as f32,
            (state.preview_rect.bottom - state.preview_rect.top) as f32,
            scale(10, dpi) as f32,
            pal.preview_bg,
            None,
        );
        let qbw = (state.quote_bar_rect.right - state.quote_bar_rect.left) as f32;
        let qbh = (state.quote_bar_rect.bottom - state.quote_bar_rect.top) as f32;
        fill_round_rect(
            g,
            state.quote_bar_rect.left as f32,
            state.quote_bar_rect.top as f32,
            qbw,
            qbh,
            qbw * 0.5,
            pal.quote_bar,
            None,
        );

        // 复合输入栏
        fill_round_rect(
            g,
            state.input_rect.left as f32 + 0.5,
            state.input_rect.top as f32 + 0.5,
            (state.input_rect.right - state.input_rect.left - 1) as f32,
            (state.input_rect.bottom - state.input_rect.top - 1) as f32,
            scale(10, dpi) as f32,
            pal.surface,
            Some(pal.border),
        );

        // 内嵌发送按钮 + 斜向右上纸飞机图标
        let send_toward = if pal.dark_mode != 0 {
            pal.bg
        } else {
            rgb(255, 255, 255)
        };
        let send_fill = if send_hover {
            blend_color(pal.primary_bg, send_toward, 0.14)
        } else {
            pal.primary_bg
        };
        fill_round_rect(
            g,
            state.send_rect.left as f32 + 0.5,
            state.send_rect.top as f32 + 0.5,
            (state.send_rect.right - state.send_rect.left - 1) as f32,
            (state.send_rect.bottom - state.send_rect.top - 1) as f32,
            scale(7, dpi) as f32,
            send_fill,
            None,
        );
        {
            let cx = (state.send_rect.left + state.send_rect.right) as f32 * 0.5;
            let cy = (state.send_rect.top + state.send_rect.bottom) as f32 * 0.5;
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(
                colorref_to_argb(pal.primary_fg),
                (1.5 * u).max(1.25),
                UnitPixel,
                &mut pen,
            ) == 0
                && !pen.is_null()
            {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipSetPenLineJoin(pen, LineJoinRound);
                let tip = GpPointF {
                    X: cx + 5.5 * u,
                    Y: cy - 5.5 * u,
                };
                let left = GpPointF {
                    X: cx - 5.5 * u,
                    Y: cy - 1.65 * u,
                };
                let mid = GpPointF {
                    X: cx - 0.55 * u,
                    Y: cy + 0.55 * u,
                };
                let bot = GpPointF {
                    X: cx + 1.65 * u,
                    Y: cy + 5.5 * u,
                };
                let pts = [tip, bot, mid, left, tip];
                GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
                GdipDrawLine(g, pen, tip.X, tip.Y, mid.X, mid.Y);
                GdipDeletePen(pen);
            }
        }

        // 底部等宽快捷网格
        let chip_radius = scale(8, dpi) as f32;
        for (i, rc) in state.chip_rects.iter().enumerate() {
            let hovered = state.hover == Some(CardHover::Chip(i));
            fill_round_rect(
                g,
                rc.left as f32 + 0.5,
                rc.top as f32 + 0.5,
                (rc.right - rc.left - 1) as f32,
                (rc.bottom - rc.top - 1) as f32,
                chip_radius,
                if hovered { pal.hover } else { pal.surface },
                Some(if hovered {
                    pal.hover_border
                } else {
                    pal.border
                }),
            );
        }

        GdipDeleteGraphics(g);
    }

    // ---------- 阶段 2：原生 GDI 文字 ----------
    let mut text_tasks: Vec<TextTask> = Vec::new();
    if state.target_rect.right > state.target_rect.left {
        let tr = state.target_rect;
        let right_pad = if state.site_names.len() > 1 {
            scale(18, dpi)
        } else {
            scale(9, dpi)
        };
        let text_left = tr.left + scale(25, dpi);
        text_tasks.push(TextTask {
            rc: RECT {
                left: text_left,
                top: tr.top,
                right: (tr.right - right_pad).max(text_left),
                bottom: tr.bottom,
            },
            text: to_wide(&state.target_text),
            color: pal.text,
            font_kind: FontKind::Small,
            style: TextStyle::SingleLeftEllipsis,
        });
    }
    text_tasks.push(TextTask {
        rc: state.meta_rect,
        text: to_wide(&state.top_label),
        color: pal.muted,
        font_kind: FontKind::Small,
        style: TextStyle::SingleLeftEllipsis,
    });
    text_tasks.push(TextTask {
        rc: state.switch_label_rect,
        text: to_wide(SWITCH_TO_SHOT_LABEL),
        color: pal.text,
        font_kind: FontKind::Small,
        style: TextStyle::SingleCenter,
    });
    text_tasks.push(TextTask {
        rc: state.switch_keycap_rect,
        text: to_wide("Tab"),
        color: pal.muted,
        font_kind: FontKind::Keycap,
        style: TextStyle::SingleCenter,
    });
    if !state.preview_text.is_empty() {
        text_tasks.push(TextTask {
            rc: state.preview_text_rect,
            text: to_wide(&state.preview_text),
            color: pal.text,
            font_kind: FontKind::Small,
            style: TextStyle::Preview,
        });
    }
    for (i, rc) in state.chip_rects.iter().enumerate() {
        if let Some(label) = state.chip_texts.get(i) {
            let pad = scale(6, dpi);
            text_tasks.push(TextTask {
                rc: RECT {
                    left: rc.left + pad,
                    top: rc.top,
                    right: (rc.right - pad).max(rc.left + pad),
                    bottom: rc.bottom,
                },
                text: to_wide(label),
                color: pal.text,
                font_kind: FontKind::Small,
                style: TextStyle::SingleCenter,
            });
        }
    }

    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, state.font);
    for mut task in text_tasks {
        let f = match task.font_kind {
            FontKind::Small => state.small_font,
            FontKind::Keycap => state.keycap_font,
        };
        SelectObject(mem_dc, f);
        SetTextColor(mem_dc, task.color);
        let flags = match task.style {
            TextStyle::SingleCenter => {
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
            }
            TextStyle::SingleLeftEllipsis => {
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
            }
            TextStyle::Preview => {
                DT_LEFT | DT_TOP | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX | DT_EDITCONTROL
            }
        };
        DrawTextW(mem_dc, task.text.as_mut_ptr(), -1, &mut task.rc, flags);
    }
    SelectObject(mem_dc, old_font);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CardState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let old_proc = {
        let state = &mut *state_ptr;
        match msg {
            WM_GETDLGCODE => return DLGC_WANTALLKEYS as LRESULT,
            WM_KEYDOWN => {
                let vk = wparam as u32;
                if vk == VK_RETURN as u32 {
                    send_with_edit_text(state);
                    return 0;
                }
                if vk == VK_TAB as u32 {
                    finish_card(state, SelectionCardOutcome::SwitchToScreenshot);
                    return 0;
                }
                if vk == VK_ESCAPE as u32 {
                    finish_card(state, SelectionCardOutcome::Cancel);
                    return 0;
                }
                if let Some(idx) = digit_prompt_index(vk) {
                    if no_modifiers_down()
                        && read_hwnd_text(state.edit_hwnd).trim().is_empty()
                        && send_prompt_by_index(state, idx)
                    {
                        return 0;
                    }
                }
            }
            WM_CHAR => {
                let ch = wparam as u32;
                if ch == 13 || ch == 9 || ch == 27 {
                    return 0;
                }
                if let Some(idx) = digit_prompt_index(ch) {
                    if read_hwnd_text(state.edit_hwnd).trim().is_empty()
                        && idx < state.prompts.len().min(9)
                    {
                        return 0;
                    }
                }
            }
            WM_MOUSEWHEEL => {
                if state.site_names.len() > 1 {
                    let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
                    if delta != 0 {
                        let count = state.site_names.len();
                        if delta < 0 {
                            state.selected_site_idx = (state.selected_site_idx + 1) % count;
                        } else {
                            state.selected_site_idx = (state.selected_site_idx + count - 1) % count;
                        }
                        state.target_text = state
                            .site_names
                            .get(state.selected_site_idx)
                            .cloned()
                            .unwrap_or_default();
                        layout_header_rects(state);
                        let parent = GetParent(hwnd);
                        if !parent.is_null() {
                            InvalidateRect(parent, null_mut(), 0);
                        }
                        return 0;
                    }
                }
            }
            _ => {}
        }
        state.edit_old_proc
    };
    let old = std::mem::transmute::<isize, WNDPROC>(old_proc);
    CallWindowProcW(old, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn card_wnd_proc(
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
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CardState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_card(hdc, state);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.surface);
            SetTextColor(hdc, state.pal.text);
            state.edit_brush as LRESULT
        }
        WM_SETCURSOR => {
            if wparam as HWND != hwnd {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let cur = match state.hover {
                Some(CardHover::Switch)
                | Some(CardHover::Send)
                | Some(CardHover::Chip(_))
                | Some(CardHover::Target)
                | Some(CardHover::NewChat) => IDC_HAND,
                None => IDC_ARROW,
            };
            SetCursor(LoadCursorW(null_mut(), cur));
            1
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                state.tracking_leave = true;
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
            }
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let new_hover = hit_test_card(state, x, y);
            if state.hover != new_hover {
                state.hover = new_hover;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            if state.hover.take().is_some() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if state.site_names.len() > 1 {
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
                if delta != 0 {
                    let count = state.site_names.len();
                    if delta < 0 {
                        state.selected_site_idx = (state.selected_site_idx + 1) % count;
                    } else {
                        state.selected_site_idx = (state.selected_site_idx + count - 1) % count;
                    }
                    state.target_text = state
                        .site_names
                        .get(state.selected_site_idx)
                        .cloned()
                        .unwrap_or_default();
                    layout_header_rects(state);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let mut focus_edit: HWND = null_mut();
            if pt_in_rect(&state.send_rect, x, y) {
                send_with_edit_text(state);
                return 0;
            }
            if !state.edit_hwnd.is_null() && pt_in_rect(&state.input_rect, x, y) {
                focus_edit = state.edit_hwnd;
            } else {
                match hit_test_card(state, x, y) {
                    Some(CardHover::Switch) => {
                        finish_card(state, SelectionCardOutcome::SwitchToScreenshot)
                    }
                    Some(CardHover::Send) => send_with_edit_text(state),
                    Some(CardHover::Chip(idx)) => {
                        let _ = send_prompt_by_index(state, idx);
                    }
                    Some(CardHover::Target) => {
                        if state.site_names.len() > 1 {
                            state.selected_site_idx =
                                (state.selected_site_idx + 1) % state.site_names.len();
                            state.target_text = state
                                .site_names
                                .get(state.selected_site_idx)
                                .cloned()
                                .unwrap_or_default();
                            layout_header_rects(state);
                            InvalidateRect(hwnd, null_mut(), 0);
                        }
                    }
                    Some(CardHover::NewChat) => {
                        state.new_chat = !state.new_chat;
                        state.new_chat_overridden = true;
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                    None => {
                        focus_edit = state.edit_hwnd;
                    }
                }
            }
            let _ = state;
            if !focus_edit.is_null() {
                SetFocus(focus_edit);
            }
            0
        }
        WM_LBUTTONUP => 0,
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == VK_RETURN as u32 {
                send_with_edit_text(state);
                return 0;
            }
            if vk == VK_TAB as u32 {
                finish_card(state, SelectionCardOutcome::SwitchToScreenshot);
                return 0;
            }
            if vk == VK_ESCAPE as u32 {
                finish_card(state, SelectionCardOutcome::Cancel);
                return 0;
            }
            if let Some(idx) = digit_prompt_index(vk) {
                if no_modifiers_down() && read_hwnd_text(state.edit_hwnd).trim().is_empty() {
                    if send_prompt_by_index(state, idx) {
                        return 0;
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            let ch = wparam as u32;
            if ch == 13 || ch == 9 || ch == 27 {
                return 0;
            }
            if let Some(idx) = digit_prompt_index(ch) {
                if read_hwnd_text(state.edit_hwnd).trim().is_empty()
                    && idx < state.prompts.len().min(9)
                {
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATE => {
            let active = (wparam & 0xFFFF) as u32;
            let other = lparam as HWND;
            if state.ready
                && active == WA_INACTIVE
                && other != state.edit_hwnd
                && other != hwnd
            {
                finish_card(state, SelectionCardOutcome::Cancel);
            }
            0
        }
        WM_CANCELMODE | WM_CLOSE => {
            finish_card(state, SelectionCardOutcome::Cancel);
            0
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn show_selection_card(
    theme: Theme,
    selected_text: &str,
    prompts: &[ScreenshotPrompt],
    sites: &[SiteEntry],
    site_names: &[String],
    default_target_idx: usize,
    default_new_chat: bool,
    fallback_dpi: u32,
) -> SelectionCardOutcome {
    unsafe {
        let dpi = {
            use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
            let mut pt: POINT = std::mem::zeroed();
            let mut resolved = fallback_dpi.max(96);
            if GetCursorPos(&mut pt) != 0 {
                let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                if !hmon.is_null() {
                    let mut dx = 0u32;
                    let mut dy = 0u32;
                    if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx >= 72
                    {
                        resolved = dx;
                    }
                }
            }
            resolved
        };
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(CARD_CLASS);
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = Some(card_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = cls.as_ptr();
        RegisterClassExW(&wc);

        let pal = card_palette(theme);
        let font = create_card_font(dpi, 13);
        let small_font = create_card_font(dpi, 12);
        let keycap_font = create_card_font(dpi, 10);
        let bg_brush = CreateSolidBrush(pal.bg);
        let edit_brush = CreateSolidBrush(pal.surface);

        let selected_site_idx = if site_names.is_empty() {
            0
        } else {
            default_target_idx.min(site_names.len() - 1)
        };
        let preview_src: String = selected_text.chars().take(600).collect();
        let preview_text = collapse_preview_text(&preview_src);
        let char_count = selected_text.chars().count();
        let top_label = if site_names.is_empty() {
            format!("选中 {} 字", char_count)
        } else {
            format!("· 选中 {} 字", char_count)
        };

        let mut state = Box::new(CardState {
            pal,
            dpi,
            font,
            small_font,
            keycap_font,
            bg_brush,
            edit_brush,
            edit_hwnd: null_mut(),
            edit_old_proc: 0,
            width: 0,
            height: 0,
            top_label,
            meta_rect: std::mem::zeroed(),
            switch_rect: std::mem::zeroed(),
            switch_label_rect: std::mem::zeroed(),
            switch_keycap_rect: std::mem::zeroed(),
            preview_rect: std::mem::zeroed(),
            preview_text_rect: std::mem::zeroed(),
            quote_bar_rect: std::mem::zeroed(),
            preview_text,
            input_rect: std::mem::zeroed(),
            send_rect: std::mem::zeroed(),
            chip_rects: Vec::new(),
            chip_texts: Vec::new(),
            target_rect: std::mem::zeroed(),
            new_chat_rect: std::mem::zeroed(),
            target_text: site_names.get(selected_site_idx).cloned().unwrap_or_default(),
            prompts: prompts.to_vec(),
            sites: sites.to_vec(),
            site_names: site_names.to_vec(),
            selected_site_idx,
            new_chat: default_new_chat,
            new_chat_overridden: false,
            hover: None,
            tracking_leave: false,
            ready: false,
            done: false,
            outcome: None,
        });
        let collapsed = state.preview_text.clone();
        build_layout(&mut state, &collapsed, prompts);
        let (x, y) = compute_card_position(state.width, state.height, dpi);
        let card_w = state.width;
        let card_h = state.height;

        let state_ptr: *mut CardState = Box::into_raw(state);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            to_wide("").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            card_w,
            card_h,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *mut _,
        );
        if hwnd.is_null() {
            drop(Box::from_raw(state_ptr));
            DeleteObject(font);
            DeleteObject(small_font);
            DeleteObject(keycap_font);
            DeleteObject(bg_brush);
            DeleteObject(edit_brush);
            return SelectionCardOutcome::Cancel;
        }

        crate::ui_theme::apply_rounded_dwm_frame(hwnd, theme, pal.border);

        let edit_h = scale(22, dpi);
        let input_rc = (*state_ptr).input_rect;
        let send_rc = (*state_ptr).send_rect;
        let edit_x = input_rc.left + scale(12, dpi);
        let edit_w = (send_rc.left - edit_x - scale(8, dpi)).max(scale(20, dpi));
        let edit_y = input_rc.top + ((input_rc.bottom - input_rc.top) - edit_h) / 2;
        let edit = CreateWindowExW(
            0,
            to_wide("EDIT").as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | (ES_AUTOHSCROLL as u32),
            edit_x,
            edit_y,
            edit_w,
            edit_h,
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !edit.is_null() {
            SendMessageW(edit, WM_SETFONT, font as usize, 0);
            let cue = to_wide(CUE_BANNER);
            SendMessageW(edit, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
            let margin = scale(1, dpi);
            SendMessageW(
                edit,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                ((margin << 16) | (margin & 0xFFFF)) as isize,
            );
            SetWindowLongPtrW(edit, GWLP_USERDATA, state_ptr as isize);
            let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass_proc as *const () as isize);
            (*state_ptr).edit_old_proc = old;
            (*state_ptr).edit_hwnd = edit;
        }

        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let focus_edit = (*state_ptr).edit_hwnd;
        if !focus_edit.is_null() {
            SetFocus(focus_edit);
        }
        (*state_ptr).ready = true;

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

        let edit_hwnd = (*state_ptr).edit_hwnd;
        let edit_old_proc = (*state_ptr).edit_old_proc;
        if !edit_hwnd.is_null() && IsWindow(edit_hwnd) != 0 && edit_old_proc != 0 {
            SetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC, edit_old_proc);
            SetWindowLongPtrW(edit_hwnd, GWLP_USERDATA, 0);
        }
        DestroyWindow(hwnd);
        let mut state = Box::from_raw(state_ptr);
        let outcome = state.outcome.take().unwrap_or(SelectionCardOutcome::Cancel);
        DeleteObject(font);
        DeleteObject(small_font);
        DeleteObject(keycap_font);
        DeleteObject(bg_brush);
        DeleteObject(edit_brush);
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_selection_distance_filters_offscreen_and_ranks_by_cursor() {
        let win = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        // Completely offscreen rects (e.g. previous/next EPUB page) must be rejected.
        let offscreen = vec![(-800.0, 200.0, 600.0, 40.0), (2600.0, 200.0, 400.0, 40.0)];
        assert_eq!(
            visible_selection_distance(&offscreen, win, Some(POINT { x: 1500, y: 500 })),
            None
        );

        // Zero/invalid size rects must be rejected.
        let degenerate = vec![(100.0, 100.0, 0.0, 20.0), (100.0, 100.0, 20.0, -5.0)];
        assert_eq!(
            visible_selection_distance(&degenerate, win, Some(POINT { x: 100, y: 100 })),
            None
        );

        // Cursor inside visible rect has distance 0.
        let onscreen = vec![(1440.0, 542.0, 950.0, 46.0)];
        assert_eq!(
            visible_selection_distance(&onscreen, win, Some(POINT { x: 1600, y: 560 })),
            Some(0.0)
        );

        // Closer visible selection ranks ahead of farther visible selection.
        let near = visible_selection_distance(
            &[(1440.0, 542.0, 200.0, 40.0)],
            win,
            Some(POINT { x: 1500, y: 500 }),
        )
        .unwrap();
        let far = visible_selection_distance(
            &[(200.0, 100.0, 200.0, 40.0)],
            win,
            Some(POINT { x: 1500, y: 500 }),
        )
        .unwrap();
        assert!(near < far);
    }
}

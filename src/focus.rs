use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;
use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::HWND as WinHWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationValuePattern, TreeScope_Descendants,
    UIA_ClassNamePropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_InvokePatternId, UIA_IsKeyboardFocusablePropertyId,
    UIA_SelectionItemPatternId, UIA_TabItemControlTypeId, UIA_ValuePatternId,
};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, SetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow,
    GA_ROOT, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
};

struct ComGuard {
    initialized: bool,
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub fn force_foreground_window(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        if IsWindow(hwnd) == 0 {
            return false;
        }
        let fg = GetForegroundWindow();
        if fg == hwnd || (!fg.is_null() && GetAncestor(fg, GA_ROOT) == hwnd) {
            return true;
        }
        let cur_tid = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        let fg_tid = if !fg.is_null() {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        } else {
            0
        };

        let attached_fg =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
        let attached_target = target_tid != 0
            && target_tid != cur_tid
            && AttachThreadInput(cur_tid, target_tid, 1) != 0;

        SetForegroundWindow(hwnd);

        if attached_target {
            AttachThreadInput(cur_tid, target_tid, 0);
        }
        if attached_fg {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
        let fg_after = GetForegroundWindow();
        fg_after == hwnd || (!fg_after.is_null() && GetAncestor(fg_after, GA_ROOT) == hwnd)
    }
}

static FOCUS_INPUT_SEQ: AtomicU64 = AtomicU64::new(0);

/// Cancel any in-flight `focus_webpage_input_async` worker so hiding the panel,
/// switching tabs, or reloading config never steals focus later.
pub fn cancel_pending_webpage_focus() {
    FOCUS_INPUT_SEQ.fetch_add(1, Ordering::Relaxed);
}

fn is_hwnd_or_ancestor_foreground(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let root = root_window(hwnd);
        fg == hwnd || fg == root || GetAncestor(fg, GA_ROOT) == root
    }
}

fn root_window(hwnd: HWND) -> HWND {
    if hwnd.is_null() {
        return hwnd;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if root.is_null() {
        hwnd
    } else {
        root
    }
}

fn rect_inside_window(el_rect: &windows::Win32::Foundation::RECT, win_rect: &RECT) -> bool {
    el_rect.right > win_rect.left
        && el_rect.left < win_rect.right
        && el_rect.bottom > win_rect.top
        && el_rect.top < win_rect.bottom
}

pub fn focus_webpage_input_async(edge_hwnd: HWND, visible_top_y: i32) {
    let seq = FOCUS_INPUT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    if edge_hwnd.is_null() {
        return;
    }
    let raw_hwnd = edge_hwnd as isize;
    thread::spawn(move || {
        if FOCUS_INPUT_SEQ.load(Ordering::Relaxed) != seq {
            return;
        }
        let _ = focus_webpage_input_sync(raw_hwnd, visible_top_y, seq);
    });
}

fn focus_webpage_input_sync(
    raw_hwnd: isize,
    visible_top_y: i32,
    seq: u64,
) -> windows::core::Result<()> {
    let hwnd = raw_hwnd as HWND;
    if unsafe { IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 } {
        return Ok(());
    }
    if !is_hwnd_or_ancestor_foreground(hwnd) {
        return Ok(());
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };

    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let win_hwnd = WinHWND(raw_hwnd as *mut core::ffi::c_void);

    let mut win_rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(hwnd, &mut win_rect) } == 0 {
        return Ok(());
    }

    // If an editable input inside this panel already has focus, leave it alone.
    if let Ok(focused) = unsafe { uia.GetFocusedElement() } {
        if let Ok(ct) = unsafe { focused.CurrentControlType() } {
            if ct == UIA_EditControlTypeId {
                if let Ok(rect) = unsafe { focused.CurrentBoundingRectangle() } {
                    let w = rect.right - rect.left;
                    let h = rect.bottom - rect.top;
                    if rect.top >= visible_top_y
                        && w >= 40
                        && h >= 14
                        && rect_inside_window(&rect, &win_rect)
                    {
                        return Ok(());
                    }
                }
            }
        }
    }

    if FOCUS_INPUT_SEQ.load(Ordering::Relaxed) != seq {
        return Ok(());
    }

    let root = unsafe { uia.ElementFromHandle(win_hwnd)? };
    let cond_edit = unsafe {
        uia.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_EditControlTypeId.0),
        )?
    };
    let cond_focusable = unsafe {
        uia.CreatePropertyCondition(UIA_IsKeyboardFocusablePropertyId, &VARIANT::from(true))?
    };
    let cond = unsafe { uia.CreateAndCondition(&cond_edit, &cond_focusable)? };

    let mut found = unsafe { root.FindAll(TreeScope_Descendants, &cond) };
    let empty = found
        .as_ref()
        .map(|arr| unsafe { arr.Length().unwrap_or(0) == 0 })
        .unwrap_or(true);
    if empty {
        thread::sleep(Duration::from_millis(80));
        if FOCUS_INPUT_SEQ.load(Ordering::Relaxed) != seq
            || unsafe { IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 }
            || !is_hwnd_or_ancestor_foreground(hwnd)
        {
            return Ok(());
        }
        found = unsafe { root.FindAll(TreeScope_Descendants, &cond) };
    }

    if FOCUS_INPUT_SEQ.load(Ordering::Relaxed) != seq {
        return Ok(());
    }

    let arr = found?;
    let len = unsafe { arr.Length()? };
    let mut best: Option<(f64, IUIAutomationElement)> = None;

    for i in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(i) }) else {
            continue;
        };
        let offscreen = unsafe { el.CurrentIsOffscreen() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let enabled = unsafe { el.CurrentIsEnabled() }
            .map(|b| b.as_bool())
            .unwrap_or(true);
        if offscreen || !enabled {
            continue;
        }
        let Ok(rect) = (unsafe { el.CurrentBoundingRectangle() }) else {
            continue;
        };
        let w = (rect.right - rect.left) as f64;
        let h = (rect.bottom - rect.top) as f64;
        if w < 40.0 || h < 14.0 || rect.top < visible_top_y || !rect_inside_window(&rect, &win_rect)
        {
            continue;
        }

        let mut score = (rect.bottom as f64) + w.min(900.0) * 0.5;
        if w >= 200.0 {
            score += 400.0;
        }

        if let Ok(name) = unsafe { el.CurrentName() } {
            let lower = name.to_string().to_ascii_lowercase();
            let raw_name = name.to_string();
            if lower.contains("search") || raw_name.contains("搜索") {
                score -= 600.0;
            }
            if lower.contains("prompt")
                || lower.contains("message")
                || lower.contains("ask")
                || lower.contains("chat")
                || raw_name.contains("输入")
                || raw_name.contains("提问")
                || raw_name.contains("发消息")
                || raw_name.contains("问")
            {
                score += 300.0;
            }
        }

        let replace = best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score);
        if replace {
            best = Some((score, el));
        }
    }

    if let Some((_, target)) = best {
        if FOCUS_INPUT_SEQ.load(Ordering::Relaxed) != seq
            || unsafe { IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 }
            || !is_hwnd_or_ancestor_foreground(hwnd)
        {
            return Ok(());
        }
        unsafe {
            let _ = target.SetFocus();
        }
    }

    Ok(())
}

static TAB_SELECT_SEQ: AtomicU64 = AtomicU64::new(0);

/// Asynchronously select the N-th tab inside a reparented `WS_CHILD` Edge window so the
/// controller UI thread never blocks on cross-process UIA calls (avoids `SetParent` deadlocks).
/// Skips stale requests when rapid switches happen back-to-back, and posts `done_msg` with
/// `(req_id, success)` back to `controller_hwnd` on completion.
pub fn select_edge_tab_async(
    edge_hwnd: HWND,
    tab_index: usize,
    controller_hwnd: HWND,
    done_msg: u32,
) -> u64 {
    let req_id = TAB_SELECT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return req_id;
    }
    let raw_edge = edge_hwnd as isize;
    let raw_ctrl = controller_hwnd as isize;
    thread::spawn(move || {
        if TAB_SELECT_SEQ.load(Ordering::Relaxed) != req_id {
            return;
        }
        let ok = select_edge_tab_inner(raw_edge, tab_index, Some(req_id)).unwrap_or(false);
        if raw_ctrl != 0 && TAB_SELECT_SEQ.load(Ordering::Relaxed) == req_id {
            unsafe {
                PostMessageW(
                    raw_ctrl as HWND,
                    done_msg,
                    req_id as usize,
                    if ok { 1 } else { 0 },
                );
            }
        }
    });
    req_id
}

/// Select the N-th tab inside a hosted multi-tab Edge window via UI Automation.
/// Works even while the Edge window is hidden, without global keyboard shortcuts.
pub fn select_edge_tab(edge_hwnd: HWND, tab_index: usize) -> bool {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return false;
    }
    select_edge_tab_inner(edge_hwnd as isize, tab_index, None).unwrap_or(false)
}

fn find_edge_tabs(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
) -> windows::core::Result<Vec<IUIAutomationElement>> {
    let cond = unsafe {
        uia.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_TabItemControlTypeId.0),
        )?
    };
    let arr = unsafe { root.FindAll(TreeScope_Descendants, &cond)? };
    let len = unsafe { arr.Length()? };
    let mut edge_tabs = Vec::new();
    let mut all_tabs = Vec::new();
    for i in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(i) }) else {
            continue;
        };
        let is_edge_tab = unsafe { el.CurrentClassName() }
            .map(|c| c == "EdgeTab")
            .unwrap_or(false);
        if is_edge_tab {
            edge_tabs.push(el.clone());
        }
        all_tabs.push(el);
    }
    if !edge_tabs.is_empty() {
        Ok(edge_tabs)
    } else {
        Ok(all_tabs)
    }
}

fn vertical_tab_container_width(uia: &IUIAutomation, root: &IUIAutomationElement) -> Option<i32> {
    let cond = unsafe {
        uia.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from(BSTR::from("EdgeVerticalTabContainerView")),
        )
        .ok()?
    };
    let el = unsafe { root.FindFirst(TreeScope_Descendants, &cond).ok()? };
    let rect = unsafe { el.CurrentBoundingRectangle().ok()? };
    Some(rect.right - rect.left)
}

fn focus_document_fallback(uia: &IUIAutomation, root: &IUIAutomationElement) {
    if let Ok(doc_cond) = unsafe {
        uia.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_DocumentControlTypeId.0),
        )
    } {
        if let Ok(doc) = unsafe { root.FindFirst(TreeScope_Descendants, &doc_cond) } {
            unsafe {
                let _ = doc.SetFocus();
            }
        }
    }
}

fn focus_element_by_class(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    class_name: &str,
) -> bool {
    let Ok(cond) = (unsafe {
        uia.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from(BSTR::from(class_name)),
        )
    }) else {
        return false;
    };
    let Ok(el) = (unsafe { root.FindFirst(TreeScope_Descendants, &cond) }) else {
        return false;
    };
    unsafe { el.SetFocus().is_ok() }
}

fn clear_edge_vt_hover(edge_hwnd: HWND) {
    const WM_MOUSELEAVE: u32 = 0x02A3;
    let outside_lp = (300isize << 16) | 700isize;
    unsafe {
        PostMessageW(edge_hwnd, WM_MOUSEMOVE, 0, outside_lp);
        PostMessageW(edge_hwnd, WM_MOUSELEAVE, 0, 0);
    }
}

fn collapse_vt_now(uia: &IUIAutomation, root: &IUIAutomationElement, edge_hwnd: HWND) {
    clear_edge_vt_hover(edge_hwnd);
    let _ = focus_element_by_class(uia, root, "OmniboxViewViews");
    thread::sleep(Duration::from_millis(35));
    if vertical_tab_container_width(uia, root).is_some_and(|w| w > 120) {
        // If OmniboxViewViews already held Views focus, bounce focus through the
        // content widget first so Edge fires a real focus-exit transition.
        let _ = focus_visible_render_widget(edge_hwnd);
        thread::sleep(Duration::from_millis(25));
        clear_edge_vt_hover(edge_hwnd);
        let _ = focus_element_by_class(uia, root, "OmniboxViewViews");
        thread::sleep(Duration::from_millis(45));
    }
    if !focus_visible_render_widget(edge_hwnd) {
        focus_document_fallback(uia, root);
    }
}

fn select_edge_tab_inner(
    raw_hwnd: isize,
    tab_index: usize,
    req_id: Option<u64>,
) -> windows::core::Result<bool> {
    let is_stale = || req_id.is_some_and(|id| TAB_SELECT_SEQ.load(Ordering::Relaxed) != id);
    if is_stale() {
        return Ok(false);
    }
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let root = unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void))? };
    let tabs = find_edge_tabs(&uia, &root)?;
    let Some(item) = tabs.get(tab_index) else {
        return Ok(false);
    };
    if is_stale() {
        return Ok(false);
    }
    let edge_hwnd = raw_hwnd as HWND;
    let prev_rwh = find_visible_render_widget(edge_hwnd);
    let pat: IUIAutomationSelectionItemPattern =
        unsafe { item.GetCurrentPatternAs(UIA_SelectionItemPatternId)? };
    unsafe {
        pat.Select()?;
    }
    // UIA EdgeTab.Select() places Edge's internal Views FocusManager inside the collapsed
    // vertical tab strip, which expands EdgeVerticalTabContainerView (62px -> 386px) as an
    // overlay over the webpage. Win32 SetFocus(rwh) does NOT exit Views focus, whereas
    // moving UIA focus to OmniboxViewViews (cropped off-screen inside ClipHost) immediately
    // collapses the strip back to 62px. Only do this while the panel owns foreground so a
    // hidden background switch never steals focus from another app.
    let owns_fg = is_hwnd_or_ancestor_foreground(edge_hwnd);
    if owns_fg {
        let _ = focus_element_by_class(&uia, &root, "OmniboxViewViews");
    }
    // Wait until the newly selected tab's Chrome_RenderWidgetHostHWND swaps in (up to 240ms),
    // then focus it directly so keyboard input lands inside the webpage.
    let mut rwh_swapped = false;
    for step in 0..12 {
        thread::sleep(Duration::from_millis(20));
        if is_stale() {
            return Ok(false);
        }
        let cur_rwh = find_visible_render_widget(edge_hwnd);
        if cur_rwh != 0 && cur_rwh != prev_rwh {
            rwh_swapped = true;
            break;
        }
        if step >= 3 && cur_rwh != 0 && prev_rwh == 0 {
            break;
        }
    }
    if !rwh_swapped && is_stale() {
        return Ok(false);
    }
    if owns_fg && vertical_tab_container_width(&uia, &root).is_some_and(|w| w > 120) {
        collapse_vt_now(&uia, &root, edge_hwnd);
    } else if !focus_visible_render_widget(edge_hwnd) {
        focus_document_fallback(&uia, &root);
    }
    // Re-check in case a heavy tab expanded the strip slightly after swapping in.
    for _ in 0..3 {
        if is_stale() || !is_hwnd_or_ancestor_foreground(edge_hwnd) {
            break;
        }
        if !vertical_tab_container_width(&uia, &root).is_some_and(|w| w > 120) {
            break;
        }
        collapse_vt_now(&uia, &root, edge_hwnd);
    }
    Ok(true)
}

unsafe extern "system" fn find_visible_rwh_proc(child: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam as *mut isize);
    let mut class_buf = [0u16; 64];
    let len = GetClassNameW(child, class_buf.as_mut_ptr(), class_buf.len() as i32);
    if len <= 0 {
        return 1;
    }
    let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
    if class_name == "Chrome_RenderWidgetHostHWND" && IsWindowVisible(child) != 0 {
        let mut rc: RECT = std::mem::zeroed();
        if GetWindowRect(child, &mut rc) != 0
            && (rc.right - rc.left) >= 200
            && (rc.bottom - rc.top) >= 150
        {
            *out = child as isize;
            return 0;
        }
    }
    1
}

fn find_visible_render_widget(edge_hwnd: HWND) -> isize {
    if edge_hwnd.is_null() {
        return 0;
    }
    let mut rwh_raw: isize = 0;
    unsafe {
        EnumChildWindows(
            edge_hwnd,
            Some(find_visible_rwh_proc),
            &mut rwh_raw as *mut isize as LPARAM,
        );
    }
    rwh_raw
}

fn focus_visible_render_widget(edge_hwnd: HWND) -> bool {
    let rwh_raw = find_visible_render_widget(edge_hwnd);
    if rwh_raw == 0 {
        return false;
    }
    let rwh = rwh_raw as HWND;
    unsafe {
        let cur_tid = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(rwh, std::ptr::null_mut());
        let attached = target_tid != 0
            && target_tid != cur_tid
            && AttachThreadInput(cur_tid, target_tid, 1) != 0;
        let _ = SetFocus(rwh);
        if attached {
            AttachThreadInput(cur_tid, target_tid, 0);
        }
    }
    true
}

fn invoke_by_class_name(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    class_name: &str,
) -> bool {
    let Ok(cond) = (unsafe {
        uia.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from(BSTR::from(class_name)),
        )
    }) else {
        return false;
    };
    let Ok(el) = (unsafe { root.FindFirst(TreeScope_Descendants, &cond) }) else {
        return false;
    };
    let Ok(pat) =
        (unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) })
    else {
        return false;
    };
    unsafe { pat.Invoke().is_ok() }
}

/// Asynchronously reload the active tab in a reparented `ClipHost` Edge window via UIA
/// `ReloadButton` `InvokePattern`, avoiding `SendInput(Ctrl+R)` failures and controller
/// thread deadlocks.
pub fn reload_edge_tab_async(edge_hwnd: HWND) {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return;
    }
    let raw_hwnd = edge_hwnd as isize;
    thread::spawn(move || {
        let _ = reload_edge_tab(raw_hwnd as HWND);
    });
}

pub fn reload_edge_tab(edge_hwnd: HWND) -> bool {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return false;
    }
    reload_edge_tab_inner(edge_hwnd as isize).unwrap_or(false)
}

fn reload_edge_tab_inner(raw_hwnd: isize) -> windows::core::Result<bool> {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let root = unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void))? };
    let ok = invoke_by_class_name(&uia, &root, "ReloadButton");
    let edge_hwnd = raw_hwnd as HWND;
    if is_hwnd_or_ancestor_foreground(edge_hwnd)
        && vertical_tab_container_width(&uia, &root).is_some_and(|w| w > 120)
    {
        collapse_vt_now(&uia, &root, edge_hwnd);
    }
    Ok(ok)
}

pub fn count_edge_tabs(edge_hwnd: HWND) -> Option<usize> {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return None;
    }
    count_edge_tabs_inner(edge_hwnd as isize).ok()
}

fn count_edge_tabs_inner(raw_hwnd: isize) -> windows::core::Result<usize> {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let root = unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void))? };
    let tabs = find_edge_tabs(&uia, &root)?;
    Ok(tabs.len())
}

fn send_key_inputs(inputs: &[INPUT]) {
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn kbd_input(vk: u16, flags: u32) -> INPUT {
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

fn find_address_bar(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
) -> windows::core::Result<Option<IUIAutomationElement>> {
    // Prefer Edge's exact Omnibox class first so we never hit a webpage search box.
    if let Ok(omni_cond) = unsafe {
        uia.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from(BSTR::from("OmniboxViewViews")),
        )
    } {
        if let Ok(omni) = unsafe { root.FindFirst(TreeScope_Descendants, &omni_cond) } {
            if unsafe {
                omni.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .is_ok()
            } {
                return Ok(Some(omni));
            }
        }
    }
    let cond = unsafe {
        uia.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_EditControlTypeId.0),
        )?
    };
    let arr = unsafe { root.FindAll(TreeScope_Descendants, &cond)? };
    let len = unsafe { arr.Length()? };
    let mut best: Option<(i32, IUIAutomationElement)> = None;
    for i in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(i) }) else {
            continue;
        };
        let Ok(rect) = (unsafe { el.CurrentBoundingRectangle() }) else {
            continue;
        };
        if (rect.right - rect.left) < 120 || (rect.bottom - rect.top) < 16 {
            continue;
        }
        if unsafe {
            el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .is_err()
        } {
            continue;
        }
        let replace = best
            .as_ref()
            .is_none_or(|(best_top, _)| rect.top < *best_top);
        if replace {
            best = Some((rect.top, el));
        }
    }
    Ok(best.map(|(_, el)| el))
}

/// Navigate the active tab of a hosted Edge window to `url` via the address bar.
/// Focuses the owning top-level window (ClipHost in `tabs` mode) temporarily so Enter commits.
pub fn navigate_active_edge_tab(edge_hwnd: HWND, url: &str) -> bool {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return false;
    }
    let fg_target = root_window(edge_hwnd);
    let prev_fg = unsafe { GetForegroundWindow() };
    let _ = force_foreground_window(fg_target);
    let ok = navigate_active_edge_tab_inner(edge_hwnd as isize, url).unwrap_or(false);
    if !prev_fg.is_null() && prev_fg != fg_target && unsafe { IsWindow(prev_fg) != 0 } {
        unsafe {
            SetForegroundWindow(prev_fg);
        }
    }
    ok
}

fn navigate_active_edge_tab_inner(raw_hwnd: isize, url: &str) -> windows::core::Result<bool> {
    let edge_hwnd = raw_hwnd as HWND;
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let root = unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void))? };
    let Some(bar) = find_address_bar(&uia, &root)? else {
        return Ok(false);
    };
    let val_pat: IUIAutomationValuePattern =
        unsafe { bar.GetCurrentPatternAs(UIA_ValuePatternId)? };
    unsafe {
        bar.SetFocus()?;
        val_pat.SetValue(&BSTR::from(url))?;
    }
    if !is_hwnd_or_ancestor_foreground(edge_hwnd) {
        let _ = force_foreground_window(root_window(edge_hwnd));
    }
    if !is_hwnd_or_ancestor_foreground(edge_hwnd) {
        return Ok(false);
    }
    send_key_inputs(&[
        kbd_input(VK_RETURN, 0),
        kbd_input(VK_RETURN, KEYEVENTF_KEYUP),
    ]);
    Ok(true)
}

fn middle_click_tab(raw_hwnd: isize, tab_index: usize) -> bool {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let Ok(uia) = (unsafe {
        CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }) else {
        return false;
    };
    let Ok(root) = (unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void)) })
    else {
        return false;
    };
    let Ok(tabs) = find_edge_tabs(&uia, &root) else {
        return false;
    };
    let Some(item) = tabs.get(tab_index) else {
        return false;
    };
    let Ok(rect) = (unsafe { item.CurrentBoundingRectangle() }) else {
        return false;
    };
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return false;
    }
    let mut pt = POINT {
        x: (rect.left + rect.right) / 2,
        y: (rect.top + rect.bottom) / 2,
    };
    let edge_hwnd = raw_hwnd as HWND;
    const MK_MBUTTON: usize = 0x0010;
    unsafe {
        if ScreenToClient(edge_hwnd, &mut pt) == 0 {
            return false;
        }
        let lparam = ((pt.y as isize) << 16) | ((pt.x as u16) as isize);
        PostMessageW(edge_hwnd, WM_MBUTTONDOWN, MK_MBUTTON, lparam);
        PostMessageW(edge_hwnd, WM_MBUTTONUP, 0, lparam);
    }
    clear_edge_vt_hover(edge_hwnd);
    true
}

fn collapse_vertical_tabs_if_expanded(raw_hwnd: isize) {
    let edge_hwnd = raw_hwnd as HWND;
    if !is_hwnd_or_ancestor_foreground(edge_hwnd) {
        return;
    }
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let Ok(uia) = (unsafe {
        CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }) else {
        return;
    };
    let Ok(root) = (unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void)) })
    else {
        return;
    };
    if vertical_tab_container_width(&uia, &root).is_some_and(|w| w > 120) {
        collapse_vt_now(&uia, &root, edge_hwnd);
    }
}

fn invoke_new_tab_button(raw_hwnd: isize) -> bool {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let Ok(uia) = (unsafe {
        CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }) else {
        return false;
    };
    let Ok(root) = (unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void)) })
    else {
        return false;
    };
    invoke_by_class_name(&uia, &root, "EdgeNewTabButton")
}

fn invoke_tab_close_button(raw_hwnd: isize, tab_index: usize) -> bool {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };
    let Ok(uia) = (unsafe {
        CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }) else {
        return false;
    };
    let Ok(root) = (unsafe { uia.ElementFromHandle(WinHWND(raw_hwnd as *mut core::ffi::c_void)) })
    else {
        return false;
    };
    let Ok(tabs) = find_edge_tabs(&uia, &root) else {
        return false;
    };
    let Some(item) = tabs.get(tab_index) else {
        return false;
    };
    invoke_by_class_name(&uia, item, "EdgeTabCloseButton")
}

/// Open a new tab inside the hosted Edge window and navigate it to `url`.
/// Prefers UIA `EdgeNewTabButton` `InvokePattern` (works reliably under `SetParent`),
/// falling back to Ctrl+T on the owning top-level window.
/// Returns the new tab index on success (or `None` if opening failed).
pub fn open_edge_tab_with_url(edge_hwnd: HWND, url: &str) -> Option<usize> {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return None;
    }
    let before = count_edge_tabs(edge_hwnd)?;
    let fg_target = root_window(edge_hwnd);
    let prev_fg = unsafe { GetForegroundWindow() };
    let _ = force_foreground_window(fg_target);
    let invoked = invoke_new_tab_button(edge_hwnd as isize);
    if !invoked {
        send_key_inputs(&[
            kbd_input(VK_CONTROL, 0),
            kbd_input(b'T' as u16, 0),
            kbd_input(b'T' as u16, KEYEVENTF_KEYUP),
            kbd_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ]);
    }
    let mut after = before;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(20));
        if let Some(c) = count_edge_tabs(edge_hwnd) {
            if c > before {
                after = c;
                break;
            }
        }
    }
    if after <= before && invoked {
        // UIA button reported Ok but no tab appeared yet; try Ctrl+T fallback once.
        send_key_inputs(&[
            kbd_input(VK_CONTROL, 0),
            kbd_input(b'T' as u16, 0),
            kbd_input(b'T' as u16, KEYEVENTF_KEYUP),
            kbd_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ]);
        for _ in 0..25 {
            thread::sleep(Duration::from_millis(20));
            if let Some(c) = count_edge_tabs(edge_hwnd) {
                if c > before {
                    after = c;
                    break;
                }
            }
        }
    }
    if after <= before {
        if !prev_fg.is_null() && prev_fg != fg_target && unsafe { IsWindow(prev_fg) != 0 } {
            unsafe {
                SetForegroundWindow(prev_fg);
            }
        }
        return None;
    }
    let nav_ok = navigate_active_edge_tab_inner(edge_hwnd as isize, url).unwrap_or(false);
    collapse_vertical_tabs_if_expanded(edge_hwnd as isize);
    if !prev_fg.is_null() && prev_fg != fg_target && unsafe { IsWindow(prev_fg) != 0 } {
        unsafe {
            SetForegroundWindow(prev_fg);
        }
    }
    if nav_ok {
        Some(after - 1)
    } else {
        let _ = close_edge_tab(edge_hwnd, after - 1);
        None
    }
}

/// Close the given tab inside the hosted Edge window.
/// Prefers posting middle-click directly to the target `EdgeTab` (works even when the
/// vertical tab strip is collapsed and `SetParent` Edge ignores `Ctrl+W`), then tries
/// `EdgeTabCloseButton` `InvokePattern`, and finally `Ctrl+W` on the root window.
pub fn close_edge_tab(edge_hwnd: HWND, tab_index: usize) -> bool {
    if edge_hwnd.is_null() || unsafe { IsWindow(edge_hwnd) == 0 } {
        return false;
    }
    let Some(before) = count_edge_tabs(edge_hwnd) else {
        return false;
    };
    if before <= 1 || tab_index >= before {
        return false;
    }

    // 1. Middle-click directly on the tab's bounding rect (zero SendInput/focus stealing).
    if middle_click_tab(edge_hwnd as isize, tab_index) {
        for _ in 0..25 {
            thread::sleep(Duration::from_millis(20));
            if let Some(c) = count_edge_tabs(edge_hwnd) {
                if c < before {
                    collapse_vertical_tabs_if_expanded(edge_hwnd as isize);
                    return true;
                }
            }
        }
    }

    // 2. Fallback: select the tab and invoke EdgeTabCloseButton if exposed.
    if !select_edge_tab(edge_hwnd, tab_index) {
        return false;
    }
    let invoked = invoke_tab_close_button(edge_hwnd as isize, tab_index);
    let mut closed = false;
    if invoked {
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(15));
            if let Some(c) = count_edge_tabs(edge_hwnd) {
                if c < before {
                    collapse_vertical_tabs_if_expanded(edge_hwnd as isize);
                    return true;
                }
            }
        }
    }

    // 3. Final fallback: Ctrl+W on the owning top-level window.
    let fg_target = root_window(edge_hwnd);
    let prev_fg = unsafe { GetForegroundWindow() };
    let _ = force_foreground_window(fg_target);
    if is_hwnd_or_ancestor_foreground(edge_hwnd) {
        send_key_inputs(&[
            kbd_input(VK_CONTROL, 0),
            kbd_input(b'W' as u16, 0),
            kbd_input(b'W' as u16, KEYEVENTF_KEYUP),
            kbd_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ]);
        for _ in 0..30 {
            thread::sleep(Duration::from_millis(15));
            if let Some(c) = count_edge_tabs(edge_hwnd) {
                if c < before {
                    closed = true;
                    break;
                }
            }
        }
    }
    collapse_vertical_tabs_if_expanded(edge_hwnd as isize);
    if !prev_fg.is_null() && prev_fg != fg_target && unsafe { IsWindow(prev_fg) != 0 } {
        unsafe {
            SetForegroundWindow(prev_fg);
        }
    }
    closed
}

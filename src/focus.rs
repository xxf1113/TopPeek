use std::thread;
use std::time::Duration;
use windows::core::VARIANT;
use windows::Win32::Foundation::HWND as WinHWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants,
    UIA_ControlTypePropertyId, UIA_EditControlTypeId, UIA_IsKeyboardFocusablePropertyId,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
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
        if fg == hwnd {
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
        GetForegroundWindow() == hwnd
    }
}

pub fn focus_webpage_input_async(edge_hwnd: HWND, visible_top_y: i32) {
    if edge_hwnd.is_null() {
        return;
    }
    let raw_hwnd = edge_hwnd as isize;
    thread::spawn(move || {
        let _ = focus_webpage_input_sync(raw_hwnd, visible_top_y);
    });
}

fn focus_webpage_input_sync(raw_hwnd: isize, visible_top_y: i32) -> windows::core::Result<()> {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard {
        initialized: hr.is_ok(),
    };

    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let win_hwnd = WinHWND(raw_hwnd as *mut core::ffi::c_void);

    // If an editable input inside the visible panel already has focus, leave it alone.
    if let Ok(focused) = unsafe { uia.GetFocusedElement() } {
        if let Ok(ct) = unsafe { focused.CurrentControlType() } {
            if ct == UIA_EditControlTypeId {
                if let Ok(rect) = unsafe { focused.CurrentBoundingRectangle() } {
                    let w = rect.right - rect.left;
                    let h = rect.bottom - rect.top;
                    if rect.top >= visible_top_y && w >= 40 && h >= 14 {
                        return Ok(());
                    }
                }
            }
        }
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
        found = unsafe { root.FindAll(TreeScope_Descendants, &cond) };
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
        if w < 40.0 || h < 14.0 || rect.top < visible_top_y {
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
        unsafe {
            let _ = target.SetFocus();
        }
    }

    Ok(())
}

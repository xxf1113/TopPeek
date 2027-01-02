//! WebView2 宿主面板（阶段 1）。
//!
//! 结构：
//! - `PanelHost` 拥有一个独立的无边框 `WS_POPUP | WS_CLIPCHILDREN` 面板窗口（`WS_EX_TOOLWINDOW | WS_EX_LAYERED`，
//!   DWM 圆角 + 边框色，分层窗口用于按旧版 `AnimProxy` 的同一帧曲线淡入淡出）。顶栏是它的独立 `WS_CHILD` 子窗口（见 `tabbar.rs` 的 `create_child`），
//!   网页区由每站点一个 `ICoreWebView2Controller` 铺在 `tab_bar_h..vis_h` 并四边内缩 2px，
//!   避免圆角被网页子 HWND 顶出。
//! - 所有站点共享一个 `ICoreWebView2Environment`（用户数据目录默认
//!   `%LOCALAPPDATA%\TopPeek\WebView2Data`，便携模式为 EXE 同目录 `WebView2Data`）。
//! - 切换站点只切 `SetIsVisible` + `SetBounds`，不销毁会话；`sync_sites` 按 URL 做差量。
//! - WebView2 回调都在 UI 线程消息循环里执行，共享状态放在 `Rc<RefCell<HostCore>>`。

use crate::animator::AnimationFrame;
use crate::config::{Config, ExternalLinkMode, SiteEntry, Theme};
use crate::monitor::{MonitorInfo, PanelGeometry};
use crate::userscript::{load_with_synced_scripts, UserScript};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    ExecuteScriptCompletedHandler, FaviconChangedEventHandler, GetFaviconCompletedHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    TrySuspendCompletedHandler, WebMessageReceivedEventHandler, WindowCloseRequestedEventHandler,
    ZoomFactorChangedEventHandler,
};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL as WinBool, HWND as WinHWND, RECT as WinRect};
use windows::Win32::System::Com::IStream;
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, UpdateWindow,
    HBRUSH, HDC, PAINTSTRUCT,
};
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_ESCAPE_DISABLE,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT, VK_RWIN,
    VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindow, GetWindowLongPtrW,
    GetWindowRect, IsWindow, IsWindowVisible, LoadCursorW, PostMessageW, RegisterClassExW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, CREATESTRUCTW,
    GWLP_USERDATA, GW_OWNER, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WM_APP, WM_CLOSE, WM_CREATE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_XBUTTONUP, WNDCLASSEXW,
    WS_CAPTION,
    WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    WS_VISIBLE,
};

/// 面板宿主发给主控制器窗口的通知消息。
pub const WM_APP_HOST_ENV_FAILED: u32 = WM_APP + 40;
pub const WM_APP_HOST_TAB: u32 = WM_APP + 41;
pub const WM_APP_HOST_ESC: u32 = WM_APP + 42;
pub const WM_APP_HOST_DPI: u32 = WM_APP + 43;
pub const WM_APP_HOST_FAVICON: u32 = WM_APP + 45;
pub const WM_APP_HOST_SCREENSHOT_FALLBACK: u32 = WM_APP + 46;
pub const WM_APP_HOST_ZOOM: u32 = WM_APP + 47;
pub const WM_APP_HOST_TEXT_FALLBACK: u32 = WM_APP + 48;
pub const WM_APP_HOST_LOADING: u32 = WM_APP + 49;

#[derive(Clone)]
pub struct ScriptMenuItem {
    pub id: u32,
    pub script: String,
    pub caption: String,
}

/// 网页区相对面板四边的内缩（像素），防止网页子 HWND 顶出 DWM 圆角。
const WEB_INSET_PX: i32 = 2;
/// 弹窗上限，防止被网页脚本无限弹窗拖垮。
const MAX_POPUPS: usize = 8;

const LIGHT_BG: COLORREF = 0x00FF_FFFF; // #FFFFFF
const DARK_BG: COLORREF = 0x001F_1A18; // #181A1F (COLORREF = 0x00BBGGRR)
const LIGHT_BORDER: COLORREF = 0x00D9_D9D9;
const DARK_BORDER: COLORREF = 0x0034_2D2A; // #2A2D34
const MAX_FAVICON_BYTES: usize = 256 * 1024;
static FAVICON_SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static FAVICON_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const BLUR_INPUT_SCRIPT: &str = r#"(() => { const el = document.activeElement; if (el && (el.isContentEditable || /^(INPUT|TEXTAREA)$/i.test(el.tagName))) { el.blur(); } })()"#;

/// 聚焦网页输入区域：过滤不可见/只读/搜索框，按“页面靠下 + 宽度大 + 提示词命中”打分后聚焦。
/// 返回 `focused:<TAG>:<score>`（失败返回空串），便于在日志里核对命中结果。
const FOCUS_INPUT_SCRIPT: &str = r#"(() => {
  try {
    const hint = /prompt|message|ask|提问|输入/i;
    const visible = (el) => {
      if (el.disabled || el.readOnly) return false;
      if (el.offsetParent === null) return false;
      if (!el.getClientRects || el.getClientRects().length === 0) return false;
      const st = window.getComputedStyle(el);
      if (!st || st.visibility === 'hidden' || st.display === 'none') return false;
      const r = el.getBoundingClientRect();
      if (r.width < 4 || r.height < 4) return false;
      return true;
    };
    const selector = 'textarea, [contenteditable="true"], input[type="text"], input:not([type])';
    let best = null;
    let bestScore = -Infinity;
    const nodes = document.querySelectorAll(selector);
    for (let i = 0; i < nodes.length; i++) {
      const el = nodes[i];
      if (el.tagName === 'INPUT' && el.type === 'search') continue;
      if (!visible(el)) continue;
      const r = el.getBoundingClientRect();
      const text = [el.placeholder, el.getAttribute('aria-label'), el.name, el.id]
        .filter(Boolean)
        .join(' ');
      let score = r.top + r.width * 0.5;
      if (hint.test(text)) score += 500;
      if (score > bestScore) {
        bestScore = score;
        best = el;
      }
    }
    if (!best) return '';
    best.focus();
    best.scrollIntoView({ block: 'center' });
    return 'focused:' + (best.tagName || '') + ':' + Math.round(bestScore);
  } catch (e) {
    return '';
  }
})();
"#;

const FETCH_HIRES_FAVICON_JS: &str = r#"(() => {
  (async () => {
    if (window.__tp_hires_fav_href === location.href) return;
    window.__tp_hires_fav_href = location.href;
    const byUrl = new Map();
    const add = (url, score) => {
      if (!url || (!url.startsWith('http://') && !url.startsWith('https://'))) return;
      const prev = byUrl.get(url);
      if (prev === undefined || score > prev) byUrl.set(url, score);
    };
    const links = document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"], link[rel="apple-touch-icon-precomposed"]');
    for (const el of links) {
      let url;
      try {
        url = new URL(el.getAttribute('href') || el.href || '', location.href);
      } catch (_) {
        continue;
      }
      if (url.protocol !== 'http:' && url.protocol !== 'https:') continue;
      const rel = (el.getAttribute('rel') || '').toLowerCase();
      const type = (el.getAttribute('type') || '').trim().toLowerCase();
      let score = 0;
      if (type === 'image/svg+xml' || url.pathname.toLowerCase().includes('.svg')) {
        score = 512;
      } else {
        const sizes = (el.getAttribute('sizes') || '').toLowerCase();
        for (const m of sizes.matchAll(/(\d+)x(\d+)/g)) {
          score = Math.max(score, parseInt(m[1], 10) || 0, parseInt(m[2], 10) || 0);
        }
        if (score <= 0) score = rel.includes('apple-touch-icon') ? 180 : 32;
      }
      add(url.href, score);
    }
    try {
      add(new URL('/apple-touch-icon.png', location.origin).href, 120);
    } catch (_) {}
    const candidates = Array.from(byUrl, ([url, score]) => ({ url, score }))
      .sort((a, b) => b.score - a.score || a.url.localeCompare(b.url));
    const fallbackUrls = [];
    for (let i = 0; i < candidates.length; i++) {
      const url = candidates[i].url;
      try {
        const res = await fetch(url, { credentials: 'include' });
        if (!res.ok) continue;
        const blob = await res.blob();
        const objectUrl = URL.createObjectURL(blob);
        const img = new Image();
        const loaded = await new Promise((resolve) => {
          img.onload = () => resolve(true);
          img.onerror = () => resolve(false);
          img.src = objectUrl;
        });
        URL.revokeObjectURL(objectUrl);
        if (!loaded || img.naturalWidth < 1 || img.naturalHeight < 1) continue;
        if (img.naturalWidth < 32 && i < candidates.length - 1) continue;
        const canvas = document.createElement('canvas');
        canvas.width = 128;
        canvas.height = 128;
        const ctx = canvas.getContext('2d');
        if (!ctx) continue;
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = 'high';
        const scale = Math.min(128 / img.naturalWidth, 128 / img.naturalHeight);
        const drawW = img.naturalWidth * scale;
        const drawH = img.naturalHeight * scale;
        ctx.drawImage(img, (128 - drawW) / 2, (128 - drawH) / 2, drawW, drawH);
        const dataUrl = canvas.toDataURL('image/png');
        const prefix = 'data:image/png;base64,';
        if (!dataUrl.startsWith(prefix)) continue;
        window.chrome?.webview?.postMessage('TP_FAVICON_PNG\t' + dataUrl.slice(prefix.length));
        return;
      } catch (_) {
        if (url.startsWith('https://') && fallbackUrls.length < 3) fallbackUrls.push(url);
      }
    }
    if (fallbackUrls.length > 0) {
      window.chrome?.webview?.postMessage('TP_FAVICON_URLS\t' + fallbackUrls.join('\t'));
    }
  })().catch(() => {});
})();"#;

const SCREENSHOT_INJECT_TEMPLATE: &str = r##"(() => {
  const promptText = __TP_SHOT_PROMPT__;
  const autoSubmit = __TP_SHOT_AUTO_SUBMIT__;
  const visible = (el) => {
    if (el.disabled || el.readOnly) return false;
    if (el.offsetParent === null) return false;
    if (!el.getClientRects || el.getClientRects().length === 0) return false;
    const st = window.getComputedStyle(el);
    if (!st || st.visibility === 'hidden' || st.display === 'none') return false;
    const r = el.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return false;
    return true;
  };
  const visibleNode = (el) => {
    if (!el || el.offsetParent === null) return false;
    if (!el.getClientRects || el.getClientRects().length === 0) return false;
    const st = window.getComputedStyle(el);
    if (!st || st.visibility === 'hidden' || st.display === 'none') return false;
    const r = el.getBoundingClientRect();
    return r.width >= 4 && r.height >= 4;
  };
  const isBtnDisabled = (btn) =>
    !!(btn.disabled || btn.getAttribute('disabled') !== null || btn.getAttribute('aria-disabled') === 'true');
  const isStopBtn = (btn) => {
    const meta = [btn.getAttribute('aria-label'), btn.getAttribute('data-testid'), btn.getAttribute('title'), btn.textContent]
      .filter(Boolean)
      .join(' ');
    return /stop|停止|终止|取消|cancel/i.test(meta);
  };
  const findSendButton = (target) => {
    let disabledMatch = null;
    try {
      const selectors = [
        'button[data-testid="send-button"]',
        'button[data-testid="composer-send-button"]',
        '#composer-submit-button',
        'button.send-button',
        'button[aria-label*="Send" i]',
        'button[aria-label*="发送"]',
        'button[aria-label*="提交"]',
        '[role="button"][aria-label*="Send" i]',
        '[role="button"][aria-label*="发送"]',
        'button[type="submit"]'
      ];
      for (let i = 0; i < selectors.length; i++) {
        const nodes = document.querySelectorAll(selectors[i]);
        for (let j = 0; j < nodes.length; j++) {
          const btn = nodes[j];
          if (!visibleNode(btn) || isStopBtn(btn)) continue;
          if (!isBtnDisabled(btn)) return { btn, disabled: false };
          if (!disabledMatch) disabledMatch = btn;
        }
      }
      const form = target && target.closest && target.closest('form');
      if (form) {
        const btns = form.querySelectorAll('button, [role="button"]');
        for (let k = 0; k < btns.length; k++) {
          const btn = btns[k];
          if (!visibleNode(btn) || isStopBtn(btn)) continue;
          const meta = [btn.getAttribute('aria-label'), btn.getAttribute('data-testid'), btn.getAttribute('title'), btn.textContent]
            .filter(Boolean)
            .join(' ');
          if (/send|发送|提交|submit/i.test(meta)) {
            if (!isBtnDisabled(btn)) return { btn, disabled: false };
            if (!disabledMatch) disabledMatch = btn;
          }
        }
      }
    } catch (_) {}
    if (disabledMatch) return { btn: disabledMatch, disabled: true };
    return null;
  };
  const pressEnter = (target) => {
    try {
      if (target && target.focus) target.focus();
      const opts = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true };
      target.dispatchEvent(new KeyboardEvent('keydown', opts));
      target.dispatchEvent(new KeyboardEvent('keypress', opts));
      target.dispatchEvent(new KeyboardEvent('keyup', opts));
    } catch (_) {}
  };
  const submitWhenReady = (el) => {
    let attempts = 0;
    const maxAttempts = 16;
    const trySend = () => {
      attempts++;
      const found = findSendButton(el);
      if (found && !found.disabled) {
        try { found.btn.click(); } catch (_) { pressEnter(el); }
        return;
      }
      if (found && found.disabled) {
        if (attempts < maxAttempts) {
          setTimeout(trySend, 200);
        }
        return;
      }
      if (attempts < 2) {
        setTimeout(trySend, 200);
        return;
      }
      pressEnter(el);
    };
    setTimeout(trySend, 450);
  };
  const run = () => {
    try {
      const hint = /prompt|message|ask|提问|输入/i;
      const pictureHint = /image|图片|图像|附件|paste/i;
      const selector = '#prompt-textarea, .ql-editor, rich-textarea, textarea, [contenteditable="true"]';
      let best = null;
      let bestScore = -Infinity;
      const nodes = document.querySelectorAll(selector);
      for (let i = 0; i < nodes.length; i++) {
        const el = nodes[i];
        if (!visible(el)) continue;
        const r = el.getBoundingClientRect();
        const text = [el.placeholder, el.getAttribute('aria-label'), el.name, el.id, el.className]
          .filter(Boolean)
          .join(' ');
        let score = r.top + r.width * 0.5;
        if (hint.test(text)) score += 500;
        if (el.id === 'prompt-textarea') score += 1000;
        if (el.classList && el.classList.contains('ql-editor')) score += 800;
        if (el.getAttribute && el.getAttribute('contenteditable') === 'true') score += 600;
        if (el.tagName === 'TEXTAREA') score += 400;
        if (el.tagName === 'RICH-TEXTAREA') score += 200;
        if (pictureHint.test(text)) score += 200;
        if (score > bestScore) {
          bestScore = score;
          best = el;
        }
      }
      if (!best) return 'fallback';
      const target = best;
      target.focus();
      if (target.scrollIntoView) target.scrollIntoView({ block: 'center' });
      const raw = atob('__TP_SHOT_B64__');
      const bytes = new Uint8Array(raw.length);
      for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
      const file = new File([bytes], 'screenshot.png', { type: 'image/png' });
      const dt = new DataTransfer();
      dt.items.add(file);
      const event = new ClipboardEvent('paste', {
        clipboardData: dt,
        bubbles: true,
        cancelable: true
      });
      target.dispatchEvent(event);
      if (typeof promptText === 'string' && promptText.length > 0) {
        setTimeout(() => {
          const editable = insertPrompt(target, promptText) || target;
          if (autoSubmit) submitWhenReady(editable);
        }, 80);
      }
      return 'ok';
    } catch (_) {
      return 'fallback';
    }
  };
  const insertPrompt = (target, text) => {
    try {
      let el = target;
      const tagOf = (node) => (node && node.tagName ? String(node.tagName).toUpperCase() : '');
      const isEditable = (node) =>
        node && (tagOf(node) === 'TEXTAREA' || tagOf(node) === 'INPUT' || node.isContentEditable ||
          (node.getAttribute && node.getAttribute('contenteditable') === 'true'));
      if (!isEditable(el) && el.querySelector) {
        const inner = el.querySelector('textarea, input[type="text"], input:not([type]), [contenteditable="true"], .ql-editor');
        if (inner) el = inner;
      }
      const tag = tagOf(el);
      if (tag === 'TEXTAREA' || tag === 'INPUT') {
        el.focus();
        const proto = tag === 'INPUT' ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
        let setter = null;
        try {
          setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set || null;
        } catch (_) {}
        if (setter) {
          try {
            setter.call(el, text);
          } catch (_) {
            el.value = text;
          }
        } else {
          el.value = text;
        }
        let inputEvt;
        try {
          inputEvt = new InputEvent('input', { bubbles: true, inputType: 'insertText', data: text });
        } catch (_) {
          inputEvt = new Event('input', { bubbles: true });
        }
        el.dispatchEvent(inputEvt);
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return el;
      }
      if (el.isContentEditable || (el.getAttribute && el.getAttribute('contenteditable') === 'true')) {
        el.focus();
        const putCaretAtEnd = () => {
          try {
            const sel = window.getSelection?.();
            if (!sel) return;
            const range = document.createRange();
            range.selectNodeContents(el);
            range.collapse(false);
            sel.removeAllRanges();
            sel.addRange(range);
          } catch (_) {}
        };
        putCaretAtEnd();
        const norm = (s) => String(s || '').replace(/\s+/g, ' ').trim();
        const wantNorm = norm(text);
        let inserted = false;
        try { inserted = !!document.execCommand('insertText', false, text); } catch (_) {}
        const curNorm = norm(el.innerText || el.textContent || '');
        if (!inserted && (!wantNorm || !curNorm.includes(wantNorm))) {
          try {
            el.dispatchEvent(new InputEvent('beforeinput', { bubbles: true, cancelable: true, inputType: 'insertText', data: text }));
          } catch (_) {}
          el.textContent = text;
          try {
            el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: text }));
          } catch (_) {
            el.dispatchEvent(new Event('input', { bubbles: true }));
          }
          putCaretAtEnd();
        }
        return el;
      }
    } catch (_) {}
    return target;
  };
  const delay = __TP_SHOT_DELAY__;
  if (delay <= 0) return run();
  let tries = 0;
  const attempt = () => {
    tries++;
    const status = run();
    if (status === 'fallback' && tries < 6) {
      setTimeout(attempt, 220);
      return;
    }
    try {
      window.chrome?.webview?.postMessage('TP_SHOT_RESULT\t' + status);
    } catch (_) {}
  };
  setTimeout(attempt, delay);
  return 'queued';
})();"##;

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn json_escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn screenshot_inject_script(
    png_base64: &str,
    prompt: Option<&str>,
    delay_ms: u32,
    auto_submit: bool,
) -> String {
    let prompt_json = prompt
        .map(json_escape_string)
        .unwrap_or_else(|| "null".to_string());
    SCREENSHOT_INJECT_TEMPLATE
        .replace("__TP_SHOT_B64__", png_base64)
        .replace("__TP_SHOT_PROMPT__", &prompt_json)
        .replace(
            "__TP_SHOT_AUTO_SUBMIT__",
            if auto_submit { "true" } else { "false" },
        )
        .replace("__TP_SHOT_DELAY__", &delay_ms.to_string())
}

const TEXT_INJECT_TEMPLATE: &str = r##"(() => {
  const text = __TP_TEXT__;
  const autoSubmit = __TP_TEXT_AUTO_SUBMIT__;
  const visible = (el) => {
    if (el.disabled || el.readOnly) return false;
    if (el.offsetParent === null) return false;
    if (!el.getClientRects || el.getClientRects().length === 0) return false;
    const st = window.getComputedStyle(el);
    if (!st || st.visibility === 'hidden' || st.display === 'none') return false;
    const r = el.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return false;
    return true;
  };
  const insertText = (target, value) => {
    try {
      let el = target;
      const tagOf = (node) => (node && node.tagName ? String(node.tagName).toUpperCase() : '');
      const isEditable = (node) =>
        node && (tagOf(node) === 'TEXTAREA' || tagOf(node) === 'INPUT' || node.isContentEditable ||
          (node.getAttribute && node.getAttribute('contenteditable') === 'true'));
      if (!isEditable(el) && el.querySelector) {
        const inner = el.querySelector('textarea, input[type="text"], input:not([type]), [contenteditable="true"], .ql-editor');
        if (inner) el = inner;
      }
      const tag = tagOf(el);
      if (tag === 'TEXTAREA' || tag === 'INPUT') {
        el.focus();
        const proto = tag === 'INPUT' ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
        let setter = null;
        try {
          setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set || null;
        } catch (_) {}
        if (setter) {
          try {
            setter.call(el, value);
          } catch (_) {
            el.value = value;
          }
        } else {
          el.value = value;
        }
        let inputEvt;
        try {
          inputEvt = new InputEvent('input', { bubbles: true, inputType: 'insertText', data: value });
        } catch (_) {
          inputEvt = new Event('input', { bubbles: true });
        }
        el.dispatchEvent(inputEvt);
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      }
      if (el.isContentEditable || (el.getAttribute && el.getAttribute('contenteditable') === 'true')) {
        el.focus();
        try {
          const sel = window.getSelection?.();
          if (sel) {
            const range = document.createRange();
            range.selectNodeContents(el);
            range.collapse(false);
            sel.removeAllRanges();
            sel.addRange(range);
          }
        } catch (_) {}
        const norm = (s) => String(s || '').replace(/\s+/g, ' ').trim();
        const wantNorm = norm(value);
        let inserted = false;
        try { inserted = !!document.execCommand('insertText', false, value); } catch (_) {}
        const curNorm = norm(el.innerText || el.textContent || '');
        if (!inserted && (!wantNorm || !curNorm.includes(wantNorm))) {
          try {
            el.dispatchEvent(new InputEvent('beforeinput', { bubbles: true, cancelable: true, inputType: 'insertText', data: value }));
          } catch (_) {}
          el.textContent = value;
          try {
            el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: value }));
          } catch (_) {
            el.dispatchEvent(new Event('input', { bubbles: true }));
          }
        }
        return true;
      }
    } catch (_) {}
    return false;
  };
  const clickSend = (target) => {
    const isDisabled = (btn) =>
      !!(btn.disabled || btn.getAttribute('disabled') !== null || btn.getAttribute('aria-disabled') === 'true');
    const isStop = (btn) => {
      const meta = [btn.getAttribute('aria-label'), btn.getAttribute('data-testid'), btn.getAttribute('title'), btn.textContent]
        .filter(Boolean)
        .join(' ');
      return /stop|停止|终止|取消|cancel/i.test(meta);
    };
    try {
      const selectors = [
        'button[data-testid="send-button"]',
        'button[data-testid="composer-send-button"]',
        '#composer-submit-button',
        'button.send-button',
        'button[aria-label*="Send" i]',
        'button[aria-label*="发送"]',
        'button[aria-label*="提交"]',
        '[role="button"][aria-label*="Send" i]',
        '[role="button"][aria-label*="发送"]',
        'button[type="submit"]'
      ];
      for (let i = 0; i < selectors.length; i++) {
        const nodes = document.querySelectorAll(selectors[i]);
        for (let j = 0; j < nodes.length; j++) {
          const btn = nodes[j];
          if (!isDisabled(btn) && !isStop(btn) && visible(btn)) {
            btn.click();
            return;
          }
        }
      }
      const form = target.closest && target.closest('form');
      if (form) {
        const btns = form.querySelectorAll('button, [role="button"]');
        for (let k = 0; k < btns.length; k++) {
          const btn = btns[k];
          const meta = [btn.getAttribute('aria-label'), btn.getAttribute('data-testid'), btn.getAttribute('title'), btn.textContent].filter(Boolean).join(' ');
          if (!isDisabled(btn) && !isStop(btn) && visible(btn) && /send|发送|提交|submit/i.test(meta)) {
            btn.click();
            return;
          }
        }
      }
    } catch (_) {}
    try {
      const opts = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true };
      target.dispatchEvent(new KeyboardEvent('keydown', opts));
      target.dispatchEvent(new KeyboardEvent('keypress', opts));
      target.dispatchEvent(new KeyboardEvent('keyup', opts));
    } catch (_) {}
  };
  const run = () => {
    try {
      const hint = /prompt|message|ask|提问|输入/i;
      const pictureHint = /image|图片|图像|附件|paste/i;
      const selector = '#prompt-textarea, .ql-editor, rich-textarea, textarea, [contenteditable="true"]';
      let best = null;
      let bestScore = -Infinity;
      const nodes = document.querySelectorAll(selector);
      for (let i = 0; i < nodes.length; i++) {
        const el = nodes[i];
        if (!visible(el)) continue;
        const r = el.getBoundingClientRect();
        const meta = [el.placeholder, el.getAttribute('aria-label'), el.name, el.id, el.className]
          .filter(Boolean)
          .join(' ');
        let score = r.top + r.width * 0.5;
        if (hint.test(meta)) score += 500;
        if (el.id === 'prompt-textarea') score += 1000;
        if (el.classList && el.classList.contains('ql-editor')) score += 800;
        if (el.getAttribute && el.getAttribute('contenteditable') === 'true') score += 600;
        if (el.tagName === 'TEXTAREA') score += 400;
        if (el.tagName === 'RICH-TEXTAREA') score += 200;
        if (pictureHint.test(meta)) score += 200;
        if (score > bestScore) {
          bestScore = score;
          best = el;
        }
      }
      if (!best) return 'fallback';
      best.focus();
      if (best.scrollIntoView) best.scrollIntoView({ block: 'center' });
      if (!insertText(best, text)) return 'fallback';
      if (autoSubmit) {
        setTimeout(() => clickSend(best), 120);
      }
      return 'ok';
    } catch (_) {
      return 'fallback';
    }
  };
  const delay = __TP_TEXT_DELAY__;
  if (delay <= 0) return run();
  let tries = 0;
  const attempt = () => {
    tries++;
    const status = run();
    if (status === 'fallback' && tries < 6) {
      setTimeout(attempt, 220);
      return;
    }
    try {
      window.chrome?.webview?.postMessage('TP_TEXT_RESULT\t' + status);
    } catch (_) {}
  };
  setTimeout(attempt, delay);
  return 'queued';
})();"##;

fn text_inject_script(text: &str, delay_ms: u32, auto_submit: bool) -> String {
    TEXT_INJECT_TEMPLATE
        .replace("__TP_TEXT_DELAY__", &delay_ms.to_string())
        .replace(
            "__TP_TEXT_AUTO_SUBMIT__",
            if auto_submit { "true" } else { "false" },
        )
        .replace("__TP_TEXT__", &json_escape_string(text))
}

const NEW_CHAT_TRIGGER_TEMPLATE: &str = r##"(() => {
  try {
    const homeRaw = __TP_HOME_URL__;
    const parseUrl = (u) => {
      try {
        const p = new URL(u, location.href);
        return { origin: p.origin.toLowerCase(), path: (p.pathname.replace(/\/+$/, '') || '/') };
      } catch (_) {
        return { origin: '', path: '' };
      }
    };
    const cur = parseUrl(location.href);
    const home = parseUrl(homeRaw);
    const sameOrigin = !!home.origin && cur.origin === home.origin;
    const isHomeLike = sameOrigin && (
      cur.path === home.path ||
      (home.path === '/' && (cur.path === '/app' || cur.path === '/new'))
    );
    const hasMessages = () => {
      const msgs = document.querySelectorAll(
        '[data-message-author-role], user-query, model-response, message-content, .ds-markdown, [data-testid="user-message"], [data-testid="conversation-turn"]'
      );
      for (let i = 0; i < msgs.length; i++) {
        const r = msgs[i].getBoundingClientRect();
        if (r.width > 0 && r.height > 0) return true;
      }
      return false;
    };
    if (isHomeLike && !hasMessages()) {
      return 'ready';
    }
    // 专属 Gem / GPTs 链接直接回跳配置的首页，避免通用新对话按钮跳出专属助手
    if (/^\/(gem|g)\//i.test(home.path)) {
      return 'navigate';
    }
    const visibleNode = (el) => {
      if (!el || el.offsetParent === null) return false;
      if (!el.getClientRects || el.getClientRects().length === 0) return false;
      const st = window.getComputedStyle(el);
      if (!st || st.visibility === 'hidden' || st.display === 'none') return false;
      const r = el.getBoundingClientRect();
      return r.width >= 4 && r.height >= 4;
    };
    const isDisabled = (el) =>
      !!(el.disabled || el.getAttribute('disabled') !== null || el.getAttribute('aria-disabled') === 'true');
    const selectors = [
      '[data-testid="create-new-chat-button"]',
      'a[data-testid="new-chat-button"]',
      'button[data-testid="new-chat-button"]',
      'button[data-test-id="new-chat-button"]',
      'button[aria-label*="New chat" i]',
      'a[aria-label*="New chat" i]',
      '[role="button"][aria-label*="New chat" i]',
      'button[aria-label*="开启新对话"]',
      '[role="button"][aria-label*="开启新对话"]',
      'button[aria-label*="新建对话"]',
      'button[aria-label*="新对话"]',
      'a[aria-label*="新对话"]',
      '[role="button"][aria-label*="新对话"]'
    ];
    for (let i = 0; i < selectors.length; i++) {
      const nodes = document.querySelectorAll(selectors[i]);
      for (let j = 0; j < nodes.length; j++) {
        const btn = nodes[j];
        if (visibleNode(btn) && !isDisabled(btn)) {
          btn.click();
          return 'spa';
        }
      }
    }
    const candidates = document.querySelectorAll('button, a, [role="button"]');
    for (let k = 0; k < candidates.length; k++) {
      const el = candidates[k];
      if (!visibleNode(el) || isDisabled(el)) continue;
      const txt = (el.textContent || '').trim();
      if (txt.length > 0 && txt.length <= 12 && /^(new chat|开启新对话|新对话|新建对话|发起新对话)$/i.test(txt)) {
        el.click();
        return 'spa';
      }
    }
    return 'navigate';
  } catch (_) {
    return 'navigate';
  }
})();"##;

fn new_chat_trigger_script(home_url: &str) -> String {
    NEW_CHAT_TRIGGER_TEMPLATE.replace("__TP_HOME_URL__", &json_escape_string(home_url))
}

fn dispatch_screenshot_script(
    rc: &Rc<RefCell<HostCore>>,
    webview: &ICoreWebView2,
    ctrl_hwnd: HWND,
    png_bytes: &[u8],
    dib_bytes: Vec<u8>,
    prompt: Option<&str>,
    delay_ms: u32,
    auto_submit: bool,
) {
    if delay_ms > 0 {
        if let Ok(mut core) = rc.try_borrow_mut() {
            core.pending_fallback_dib = Some(dib_bytes.clone());
        }
    }
    let script = screenshot_inject_script(&encode_base64(png_bytes), prompt, delay_ms, auto_submit);
    let dib_for_handler = dib_bytes.clone();
    let handler = ExecuteScriptCompletedHandler::create(Box::new(
        move |hr: windows::core::Result<()>, result: String| -> windows::core::Result<()> {
            let ok = if delay_ms > 0 {
                result == "\"queued\"" || result == "\"ok\""
            } else {
                result == "\"ok\""
            };
            if hr.is_err() || !ok {
                crate::screenshot::write_dib_to_clipboard(&dib_for_handler);
                unsafe {
                    PostMessageW(ctrl_hwnd, WM_APP_HOST_SCREENSHOT_FALLBACK, 0, 0);
                }
            }
            Ok(())
        },
    ));
    let js = HSTRING::from(script);
    if let Err(err) = unsafe { webview.ExecuteScript(PCWSTR(js.as_ptr()), &handler) } {
        crate::trace(&format!("Screenshot: 注入调用失败: {err:?}"));
        crate::screenshot::write_dib_to_clipboard(&dib_bytes);
        unsafe {
            PostMessageW(ctrl_hwnd, WM_APP_HOST_SCREENSHOT_FALLBACK, 0, 0);
        }
    }
}

fn dispatch_text_script(
    rc: &Rc<RefCell<HostCore>>,
    webview: &ICoreWebView2,
    ctrl_hwnd: HWND,
    text: String,
    delay_ms: u32,
    auto_submit: bool,
) {
    if delay_ms > 0 {
        if let Ok(mut core) = rc.try_borrow_mut() {
            core.pending_fallback_text = Some(text.clone());
        }
    }
    let script = text_inject_script(&text, delay_ms, auto_submit);
    let text_for_handler = text.clone();
    let handler = ExecuteScriptCompletedHandler::create(Box::new(
        move |hr: windows::core::Result<()>, result: String| -> windows::core::Result<()> {
            let ok = if delay_ms > 0 {
                result == "\"queued\"" || result == "\"ok\""
            } else {
                result == "\"ok\""
            };
            if hr.is_err() || !ok {
                crate::selection::write_text_to_clipboard(&text_for_handler);
                unsafe {
                    PostMessageW(ctrl_hwnd, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
                }
            }
            Ok(())
        },
    ));
    let js = HSTRING::from(script);
    if let Err(err) = unsafe { webview.ExecuteScript(PCWSTR(js.as_ptr()), &handler) } {
        crate::trace(&format!("Selection: 文本注入调用失败: {err:?}"));
        crate::selection::write_text_to_clipboard(&text);
        unsafe {
            PostMessageW(ctrl_hwnd, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
        }
    }
}

struct SiteSession {
    url: String,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    /// 已发起 CreateCoreWebView2Controller、等待完成回调
    pending: bool,
    nav_completed: bool,
    loading: bool,
    script_menus: Vec<ScriptMenuItem>,
    last_active_at: Instant,
    suspended: bool,
    suspending: bool,
    zoom_pct: u16,
    muted: bool,
}

const BG_SUSPEND_IDLE_SECS: u64 = 180;
const MEMORY_SWEEP_INTERVAL_SECS: u64 = 10;

fn url_domain(url: &str) -> &str {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let end = rest
        .find(|c| c == '/' || c == '?' || c == '#')
        .unwrap_or(rest.len());
    &rest[..end]
}

fn set_memory_target_level(webview: &ICoreWebView2, low: bool) {
    if let Ok(core19) = webview.cast::<ICoreWebView2_19>() {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        unsafe {
            let _ = core19.SetMemoryUsageTargetLevel(level);
        }
    }
}

fn is_session_playing_audio(webview: &ICoreWebView2) -> bool {
    if let Ok(core8) = webview.cast::<ICoreWebView2_8>() {
        let mut playing = WinBool(0);
        if unsafe { core8.IsDocumentPlayingAudio(&mut playing) }.is_ok() {
            return playing.as_bool();
        }
    }
    false
}

struct PendingScreenshot {
    site_idx: usize,
    png_bytes: Vec<u8>,
    dib_bytes: Vec<u8>,
    prompt: Option<String>,
    auto_submit: bool,
    created_at: Instant,
}

struct PendingTextPrompt {
    site_idx: usize,
    text: String,
    auto_submit: bool,
    created_at: Instant,
}

enum NavScreenshotAction {
    Inject {
        webview: ICoreWebView2,
        script: String,
    },
    Fallback(Vec<u8>),
    InjectText {
        webview: ICoreWebView2,
        script: String,
        text: String,
    },
}

struct PopupEntry {
    hwnd: HWND,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
}

struct HostCore {
    panel_hwnd: HWND,
    controller_hwnd: HWND,
    env: Option<ICoreWebView2Environment>,
    env_failed: Option<String>,
    sessions: Vec<SiteSession>,
    active: usize,
    max_preload: usize,
    visible: bool,
    web_bounds: RECT,
    theme: Theme,
    opacity_pct: u8,
    ua: String,
    popups: Vec<PopupEntry>,
    user_scripts: Vec<UserScript>,
    script_job: Option<std::thread::JoinHandle<Vec<UserScript>>>,
    exe_dir: Option<PathBuf>,
    download_dir: String,
    download_dir_applied: bool,
    pending_screenshot: Option<PendingScreenshot>,
    pending_text_prompt: Option<PendingTextPrompt>,
    pending_fallback_dib: Option<Vec<u8>>,
    pending_fallback_text: Option<String>,
    last_memory_sweep: Instant,
    site_zooms: HashMap<String, u16>,
    last_zoom_event: Option<(String, u16)>,
    external_link_mode: ExternalLinkMode,
}

impl HostCore {
    fn set_scripts(&mut self, scripts: Vec<UserScript>) {
        let names = scripts
            .iter()
            .map(|s| format!("{} v{}", s.name, s.version))
            .collect::<Vec<_>>()
            .join(", ");
        crate::trace(&format!(
            "UserScript: 已加载 {} 个脚本: {names}",
            scripts.len()
        ));
        self.user_scripts = scripts;
    }

    fn background_color(&self) -> COLORREF {
        match self.theme {
            Theme::Light => LIGHT_BG,
            Theme::Dark => DARK_BG,
        }
    }

    fn target_alpha(&self) -> u8 {
        ((self.opacity_pct as u32 * 255 + 50) / 100).clamp(76, 255) as u8
    }

    fn take_pending_text_prompt(&mut self, site_idx: usize) -> Option<(String, bool)> {
        let pending = self.pending_text_prompt.as_ref()?;
        if pending.site_idx != site_idx {
            return None;
        }
        let pending = self.pending_text_prompt.take()?;
        if pending.created_at.elapsed() > Duration::from_secs(20) {
            return None;
        }
        Some((pending.text, pending.auto_submit))
    }

    fn handle_navigation_completed(
        &mut self,
        site_url: &str,
        success: bool,
    ) -> Vec<NavScreenshotAction> {
        let Some(site_idx) = self.sessions.iter().position(|s| s.url == site_url) else {
            return Vec::new();
        };
        self.sessions[site_idx].nav_completed = success;
        self.sessions[site_idx].loading = false;
        let ctrl_hwnd = self.controller_hwnd;
        unsafe {
            PostMessageW(ctrl_hwnd, WM_APP_HOST_LOADING, 0, 0);
        }
        if !success {
            return Vec::new();
        }
        let mut actions = Vec::new();
        if let Some(pending) = self.pending_screenshot.take() {
            if pending.site_idx != site_idx {
                self.pending_screenshot = Some(pending);
            } else if pending.created_at.elapsed() > Duration::from_secs(15) {
                self.pending_fallback_dib = None;
                actions.push(NavScreenshotAction::Fallback(pending.dib_bytes));
            } else {
                let webview = self
                    .sessions
                    .get(site_idx)
                    .and_then(|session| session.webview.clone());
                match webview {
                    Some(webview) => {
                        self.pending_fallback_dib = Some(pending.dib_bytes.clone());
                        let script = screenshot_inject_script(
                            &encode_base64(&pending.png_bytes),
                            pending.prompt.as_deref(),
                            450,
                            pending.auto_submit,
                        );
                        actions.push(NavScreenshotAction::Inject { webview, script });
                    }
                    None => {
                        self.pending_fallback_dib = None;
                        actions.push(NavScreenshotAction::Fallback(pending.dib_bytes));
                    }
                }
            }
        }
        if let Some((text, auto_submit)) = self.take_pending_text_prompt(site_idx) {
            let webview = self
                .sessions
                .get(site_idx)
                .and_then(|session| session.webview.clone());
            match webview {
                Some(webview) => {
                    self.pending_fallback_text = Some(text.clone());
                    let script = text_inject_script(&text, 450, auto_submit);
                    actions.push(NavScreenshotAction::InjectText {
                        webview,
                        script,
                        text,
                    });
                }
                None => {
                    crate::selection::write_text_to_clipboard(&text);
                    let ctrl = self.controller_hwnd;
                    unsafe {
                        PostMessageW(ctrl, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
                    }
                }
            }
        }
        actions
    }

    /// 收集切换活动站点所需执行的 COM 操作并更新内存状态；调用方释放 `RefCell` 后再执行 COM IPC。
    fn plan_apply_active(&mut self) -> ApplyActivePlan {
        let active = self.active;
        let bounds = self.web_bounds;
        let mut active_ctrl = None;
        let mut active_webview = None;
        let mut resume_active = false;
        let mut active_domain = String::new();
        if let Some(session) = self.sessions.get_mut(active) {
            active_ctrl = session.controller.clone();
            active_webview = session.webview.clone();
            session.last_active_at = Instant::now();
            if session.suspended || session.suspending {
                resume_active = true;
                active_domain = url_domain(&session.url).to_string();
                session.suspended = false;
                session.suspending = false;
            }
        }
        let mut inactive = Vec::new();
        for (i, session) in self.sessions.iter().enumerate() {
            if i == active {
                continue;
            }
            if let Some(ctrl) = &session.controller {
                inactive.push((ctrl.clone(), session.webview.clone()));
            }
        }
        ApplyActivePlan {
            bounds,
            active_ctrl,
            active_webview,
            resume_active,
            active_domain,
            inactive,
        }
    }

    /// 收集唤醒被挂起活动站点所需的 COM 句柄；调用方释放 `RefCell` 后再执行 COM IPC。
    fn plan_wake_active(&mut self) -> Option<WakeActivePlan> {
        let active = self.active;
        let session = self.sessions.get_mut(active)?;
        session.last_active_at = Instant::now();
        if !(session.suspended || session.suspending) {
            return None;
        }
        session.suspended = false;
        session.suspending = false;
        Some(WakeActivePlan {
            controller: session.controller.clone(),
            webview: session.webview.clone(),
            domain: url_domain(&session.url).to_string(),
        })
    }

    /// 收集需要更新 bounds 的控制器（始终跳过已挂起/挂起中的后台标签，避免对挂起渲染进程
    /// 同步调用 `SetBounds` 导致 UI 线程卡死；同时由调用方释放 `RefCell` 借用后再发 COM IPC，
    /// 彻底杜绝 STA 消息泵重入导致 `RefCell` 借用冲突）。
    fn collect_bounds_controllers(&self, active_only: bool) -> Vec<ICoreWebView2Controller> {
        let mut out = Vec::new();
        if let Some(s) = self.sessions.get(self.active) {
            if !s.suspended && !s.suspending {
                if let Some(ctrl) = &s.controller {
                    out.push(ctrl.clone());
                }
            }
        }
        if active_only {
            return out;
        }
        for (i, session) in self.sessions.iter().enumerate() {
            if i == self.active || session.suspended || session.suspending {
                continue;
            }
            if let Some(ctrl) = &session.controller {
                out.push(ctrl.clone());
            }
        }
        out
    }

    fn collect_theme_targets(
        &self,
    ) -> Vec<(Option<ICoreWebView2Controller>, Option<ICoreWebView2>)> {
        self.sessions
            .iter()
            .map(|s| (s.controller.clone(), s.webview.clone()))
            .collect()
    }

    /// 按 URL 差量同步站点；返回 `(待新建 URL 列表, 待关闭的旧会话)`（由调用方释放借用后再关闭 COM）。
    fn plan_creations(
        &mut self,
        sites: &[SiteEntry],
        max_preload: usize,
    ) -> (Vec<String>, Vec<SiteSession>) {
        self.max_preload = max_preload;
        let mut old = std::mem::take(&mut self.sessions);
        self.sessions = sites
            .iter()
            .map(|site| match old.iter().position(|s| s.url == site.url) {
                Some(pos) => old.remove(pos),
                None => {
                    let zoom_pct = self.site_zooms.get(&site.url).copied().unwrap_or(100);
                    SiteSession {
                        url: site.url.clone(),
                        controller: None,
                        webview: None,
                        pending: false,
                        nav_completed: false,
                        loading: false,
                        script_menus: Vec::new(),
                        last_active_at: Instant::now(),
                        suspended: false,
                        suspending: false,
                        zoom_pct,
                        muted: false,
                    }
                }
            })
            .collect();
        if self.active >= self.sessions.len() {
            self.active = 0;
        }
        (self.collect_pending(), old)
    }

    /// 选取应启动的会话：活动站点总是可以懒加载；其余站点受 max_preload 上限约束（0=不限）。
    /// 上限按“已有/在建会话”计数，避免把名额浪费在已加载站点上导致目标站点白屏。
    fn collect_pending(&mut self) -> Vec<String> {
        if self.env.is_none() || self.script_job.is_some() || self.sessions.is_empty() {
            return Vec::new();
        }
        let loaded: Vec<bool> = self
            .sessions
            .iter()
            .map(|s| s.controller.is_some())
            .collect();
        let pending: Vec<bool> = self.sessions.iter().map(|s| s.pending).collect();
        let mut out = Vec::new();
        for idx in pending_plan(&loaded, &pending, self.active, self.max_preload) {
            let session = &mut self.sessions[idx];
            session.pending = true;
            out.push(session.url.clone());
        }
        out
    }
}

/// 计算本轮应该新建 controller 的会话下标（与 COM 无关，便于单测）：
/// 活动站点总是入选（不受预加载上限约束）；其余站点按配置顺序补齐，
/// 直到“已加载 + 在建”的会话数达到 `max_preload`（`0` = 不限）。
fn pending_plan(
    loaded: &[bool],
    pending: &[bool],
    active: usize,
    max_preload: usize,
) -> Vec<usize> {
    if loaded.is_empty() || loaded.len() != pending.len() {
        return Vec::new();
    }
    let limit = if max_preload == 0 {
        usize::MAX
    } else {
        max_preload.max(1)
    };
    let active = active.min(loaded.len() - 1);
    let mut out = Vec::new();
    let active_new = !loaded[active] && !pending[active];
    if active_new {
        out.push(active);
    }
    // 活动站点本身也算占用一个名额：否则首次启动时总数会变成 max_preload + 1。
    let mut alive = loaded
        .iter()
        .zip(pending.iter())
        .filter(|(loaded, pending)| **loaded || **pending)
        .count();
    if active_new {
        alive += 1;
    }
    for idx in 0..loaded.len() {
        if alive >= limit {
            break;
        }
        if idx == active || loaded[idx] || pending[idx] {
            continue;
        }
        out.push(idx);
        alive += 1;
    }
    out
}

struct ApplyActivePlan {
    bounds: RECT,
    active_ctrl: Option<ICoreWebView2Controller>,
    active_webview: Option<ICoreWebView2>,
    resume_active: bool,
    active_domain: String,
    inactive: Vec<(ICoreWebView2Controller, Option<ICoreWebView2>)>,
}

fn execute_apply_active(plan: ApplyActivePlan) {
    if let Some(ctrl) = &plan.active_ctrl {
        unsafe {
            let _ = ctrl.SetBounds(WinRect {
                left: plan.bounds.left,
                top: plan.bounds.top,
                right: plan.bounds.right,
                bottom: plan.bounds.bottom,
            });
            let _ = ctrl.SetIsVisible(WinBool(1));
        }
    }
    if plan.resume_active {
        if let Some(webview) = &plan.active_webview {
            if let Ok(core3) = webview.cast::<ICoreWebView2_3>() {
                unsafe {
                    let _ = core3.Resume();
                }
            }
        }
        crate::trace(&format!("WebView2: 已唤醒站点 {}", plan.active_domain));
    }
    if let Some(webview) = &plan.active_webview {
        set_memory_target_level(webview, false);
    }
    for (ctrl, webview) in &plan.inactive {
        unsafe {
            let _ = ctrl.SetIsVisible(WinBool(0));
        }
        if let Some(wv) = webview {
            set_memory_target_level(wv, true);
        }
    }
}

struct WakeActivePlan {
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    domain: String,
}

fn execute_wake_active(plan: WakeActivePlan) {
    if let Some(controller) = &plan.controller {
        unsafe {
            let _ = controller.SetIsVisible(WinBool(1));
        }
    }
    if let Some(webview) = &plan.webview {
        let resumed = match webview.cast::<ICoreWebView2_3>() {
            Ok(core3) => unsafe { core3.Resume() },
            Err(err) => Err(err),
        };
        if let Err(err) = resumed {
            crate::trace(&format!(
                "WebView2: Resume 失败 {}: {err:?}，尝试 Reload",
                plan.domain
            ));
            unsafe {
                let _ = webview.Reload();
            }
        }
        set_memory_target_level(webview, false);
    }
    crate::trace(&format!("WebView2: 已唤醒站点 {}", plan.domain));
}

fn sweep_idle_sessions_detached(rc: &Rc<RefCell<HostCore>>) {
    let candidates: Vec<(ICoreWebView2Controller, ICoreWebView2, String)> = {
        let Ok(mut core) = rc.try_borrow_mut() else {
            return;
        };
        if core.last_memory_sweep.elapsed().as_secs() < MEMORY_SWEEP_INTERVAL_SECS {
            return;
        }
        core.last_memory_sweep = Instant::now();
        let pending_idx = core.pending_screenshot.as_ref().map(|p| p.site_idx);
        let pending_text_idx = core.pending_text_prompt.as_ref().map(|p| p.site_idx);
        let active = core.active;
        let visible = core.visible;
        let mut out = Vec::new();
        for (i, session) in core.sessions.iter().enumerate() {
            if (i == active && visible)
                || pending_idx == Some(i)
                || pending_text_idx == Some(i)
                || !session.nav_completed
                || session.suspended
                || session.suspending
                || session.last_active_at.elapsed().as_secs() < BG_SUSPEND_IDLE_SECS
            {
                continue;
            }
            if let (Some(ctrl), Some(wv)) = (session.controller.clone(), session.webview.clone()) {
                out.push((ctrl, wv, session.url.clone()));
            }
        }
        out
    };

    let weak = Rc::downgrade(rc);
    for (controller, webview, url) in candidates {
        if is_session_playing_audio(&webview) {
            continue;
        }
        let marked = {
            let Ok(mut core) = rc.try_borrow_mut() else {
                break;
            };
            let Some(pos) = core.sessions.iter().position(|s| s.url == url) else {
                continue;
            };
            if (pos == core.active && core.visible)
                || core.sessions[pos].suspended
                || core.sessions[pos].suspending
            {
                false
            } else {
                core.sessions[pos].suspending = true;
                true
            }
        };
        if !marked {
            continue;
        }
        unsafe {
            let _ = controller.SetIsVisible(WinBool(0));
        }
        let Ok(core3) = webview.cast::<ICoreWebView2_3>() else {
            if let Ok(mut core) = rc.try_borrow_mut() {
                if let Some(s) = core.sessions.iter_mut().find(|s| s.url == url) {
                    s.suspending = false;
                }
            }
            continue;
        };
        let weak_cb = weak.clone();
        let url_cb = url.clone();
        let handler = TrySuspendCompletedHandler::create(Box::new(
            move |hr: windows::core::Result<()>,
                  is_successful: bool|
                  -> windows::core::Result<()> {
                let Some(rc) = weak_cb.upgrade() else {
                    return Ok(());
                };
                let (restore_ctrl, restore_wv, do_resume) = {
                    let Ok(mut core) = rc.try_borrow_mut() else {
                        return Ok(());
                    };
                    let Some(pos) = core.sessions.iter().position(|s| s.url == url_cb) else {
                        return Ok(());
                    };
                    let is_active_now = pos == core.active && core.visible;
                    if hr.is_ok() && is_successful {
                        if is_active_now {
                            core.sessions[pos].suspending = false;
                            core.sessions[pos].suspended = false;
                            (
                                core.sessions[pos].controller.clone(),
                                core.sessions[pos].webview.clone(),
                                true,
                            )
                        } else {
                            core.sessions[pos].suspended = true;
                            core.sessions[pos].suspending = false;
                            crate::trace(&format!(
                                "WebView2: 已挂起闲置后台标签 {}",
                                url_domain(&url_cb)
                            ));
                            (None, None, false)
                        }
                    } else {
                        core.sessions[pos].suspending = false;
                        if is_active_now {
                            (core.sessions[pos].controller.clone(), None, false)
                        } else {
                            (None, None, false)
                        }
                    }
                };
                if let Some(ctrl) = restore_ctrl {
                    unsafe {
                        let _ = ctrl.SetIsVisible(WinBool(1));
                    }
                }
                if do_resume {
                    if let Some(wv) = restore_wv {
                        if let Ok(core3) = wv.cast::<ICoreWebView2_3>() {
                            unsafe {
                                let _ = core3.Resume();
                            }
                        }
                    }
                }
                Ok(())
            },
        ));
        if let Err(err) = unsafe { core3.TrySuspend(&handler) } {
            if let Ok(mut core) = rc.try_borrow_mut() {
                if let Some(s) = core.sessions.iter_mut().find(|s| s.url == url) {
                    s.suspending = false;
                }
            }
            crate::trace(&format!(
                "WebView2: TrySuspend 调用失败 {}: {err:?}",
                url_domain(&url)
            ));
        }
    }
}

fn apply_theme_to_targets(
    targets: &[(Option<ICoreWebView2Controller>, Option<ICoreWebView2>)],
    theme: Theme,
) {
    let scheme = if theme == Theme::Dark {
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
    } else {
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT
    };
    let (a, r, g, b) = match theme {
        Theme::Light => (255u8, 255u8, 255u8, 255u8),
        Theme::Dark => (255u8, 0x18u8, 0x1Au8, 0x1Fu8),
    };
    let bg = COREWEBVIEW2_COLOR {
        A: a,
        R: r,
        G: g,
        B: b,
    };
    for (ctrl, webview) in targets {
        if let Some(ctrl) = ctrl {
            if let Ok(ctrl2) = ctrl.cast::<ICoreWebView2Controller2>() {
                unsafe {
                    let _ = ctrl2.SetDefaultBackgroundColor(bg);
                }
            }
        }
        if let Some(webview) = webview {
            set_webview_theme(webview, scheme);
        }
    }
}

fn apply_bounds_to_controllers(controllers: &[ICoreWebView2Controller], bounds: RECT) {
    let win_rect = WinRect {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
    };
    for ctrl in controllers {
        unsafe {
            let _ = ctrl.SetBounds(win_rect);
        }
    }
}

fn close_session(session: SiteSession) {
    if let Some(ctrl) = session.controller {
        unsafe {
            let _ = ctrl.Close();
        }
    }
}

fn set_webview_theme(webview: &ICoreWebView2, scheme: COREWEBVIEW2_PREFERRED_COLOR_SCHEME) {
    if let Ok(core13) = webview.cast::<ICoreWebView2_13>() {
        if let Ok(profile) = unsafe { core13.Profile() } {
            unsafe {
                let _ = profile.SetPreferredColorScheme(scheme);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) unsafe fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let text = p.to_string().unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const c_void));
    text
}

/// 相对路径基准目录：安装模式（配置目录与 EXE 目录不同）优先使用配置目录，
/// 避免安装到只读目录（如 `Program Files`）后落盘失败；便携模式两者相同，行为不变。
fn resolve_relative_base(exe_dir: Option<&Path>) -> Option<PathBuf> {
    let cfg_path = crate::config::config_path();
    let cfg_dir = cfg_path.parent().filter(|p| !p.as_os_str().is_empty());
    match (cfg_dir, exe_dir) {
        (Some(cfg_d), Some(exe_d)) if cfg_d != exe_d => Some(cfg_d.to_path_buf()),
        (Some(cfg_d), None) => Some(cfg_d.to_path_buf()),
        _ => exe_dir.map(Path::to_path_buf),
    }
}

/// 用户数据目录：UserDataDir 优先；其次便携模式（配置或 EXE 同目录 `portable.txt`）用 EXE 同目录；
/// 默认 `%LOCALAPPDATA%\TopPeek\WebView2Data`。相对路径在安装模式下基于配置目录，便携模式下基于 EXE 目录。
pub fn user_data_dir(portable: bool, exe_dir: Option<&Path>, override_dir: &str) -> PathBuf {
    let override_dir = override_dir.trim();
    if !override_dir.is_empty() {
        let p = PathBuf::from(override_dir);
        return if p.is_absolute() {
            p
        } else {
            resolve_relative_base(exe_dir).map(|d| d.join(&p)).unwrap_or(p)
        };
    }
    if portable {
        if let Some(dir) = exe_dir {
            return dir.join("WebView2Data");
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| exe_dir.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("TopPeek").join("WebView2Data")
}

pub fn resolve_download_dir(exe_dir: Option<&Path>, override_dir: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    let override_dir = override_dir.trim();
    if !override_dir.is_empty() {
        let path = PathBuf::from(override_dir);
        return Some(if path.is_absolute() {
            path
        } else {
            resolve_relative_base(exe_dir)
                .map(|dir| dir.join(&path))
                .unwrap_or(path)
        });
    }
    // Profile 会保留上次写入的目录。清空设置时写回系统路径，而不是跳过或传空串。
    let downloads = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None)
            .ok()
            .map(|path| take_pwstr(path))
    };
    downloads
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|path| !path.is_empty())
                .map(|path| PathBuf::from(path).join("Downloads"))
        })
}

fn apply_download_dir(webview: &ICoreWebView2, dir: Option<&Path>) {
    let Some(dir) = dir.filter(|path| !path.as_os_str().is_empty()) else {
        crate::trace("WebView2: 无法解析系统下载目录");
        return;
    };
    if let Err(err) = std::fs::create_dir_all(dir) {
        crate::trace(&format!(
            "WebView2: 创建下载目录失败 {}: {err}",
            dir.display()
        ));
    }
    let wide_path: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let result = webview.cast::<ICoreWebView2_13>().and_then(|view| unsafe {
        view.Profile()?
            .SetDefaultDownloadFolderPath(PCWSTR(wide_path.as_ptr()))
    });
    match result {
        Ok(()) => crate::trace(&format!("WebView2: 下载目录已设为 {}", dir.display())),
        Err(err) => crate::trace(&format!(
            "WebView2: 设置下载目录失败 {}: {err}",
            dir.display()
        )),
    }
}

/// 标准桌面 Edge UA（用运行时主版本号拼装，避免 WebView2 默认 UA 暴露 WebView 标记）。
fn desktop_edge_ua(browser_version: &str) -> String {
    let major = browser_version
        .split('.')
        .next()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or("131");
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
         Chrome/{major}.0.0.0 Safari/537.36 Edg/{major}.0.0.0"
    )
}

/// 判断前台窗口是否属于本面板：面板自身、WebView2 子 HWND（GetAncestor 回到家面板）、
/// 或面板拥有的 OAuth 弹窗（GW_OWNER == 面板）。
pub fn is_panel_foreground(fg: HWND, panel_hwnd: HWND) -> bool {
    if fg.is_null() || panel_hwnd.is_null() {
        return false;
    }
    if unsafe { IsWindow(fg) == 0 || IsWindowVisible(fg) == 0 } {
        return false;
    }
    if fg == panel_hwnd {
        return true;
    }
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOT};
        if GetAncestor(fg, GA_ROOT) == panel_hwnd {
            return true;
        }
        if GetWindow(fg, GW_OWNER) == panel_hwnd {
            return true;
        }
    }
    false
}

/// 仅当前台窗口是面板拥有且可见的顶层弹窗（GW_OWNER == 面板）时返回 true；
/// 不把 WebView2 内部子窗口（GetAncestor 回到面板）当成弹窗。
pub fn is_owned_popup_foreground(fg: HWND, panel_hwnd: HWND) -> bool {
    if fg.is_null() || panel_hwnd.is_null() || fg == panel_hwnd {
        return false;
    }
    unsafe {
        IsWindow(fg) != 0 && IsWindowVisible(fg) != 0 && GetWindow(fg, GW_OWNER) == panel_hwnd
    }
}

fn prepare_scripts(mut scripts: Vec<UserScript>, cache: &Path) -> Vec<UserScript> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO,
    };
    let title = wide("TopPeek · 油猴脚本依赖");
    scripts.retain_mut(|script| {
        let file = script.file_name.clone();
        let confirm = |urls: &[&str]| {
            let prompt = format!(
                "允许为 {file} 下载并缓存以下依赖吗？\n\n{}\n\n\
                 这些代码会随脚本在匹配页面中运行。只允许可信来源。选择“否”将跳过本次加载。",
                urls.join("\n")
            );
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    wide(&prompt).as_ptr(),
                    title.as_ptr(),
                    MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND,
                ) == IDYES
            }
        };
        match script.prepare_libraries(cache, confirm, crate::dav_client::fetch_library) {
            Ok(true) => true,
            Ok(false) => {
                crate::trace(&format!("UserScript: 未批准依赖，跳过 {file}"));
                false
            }
            Err(err) => {
                let msg =
                    format!("{file} 依赖加载失败，本次已跳过。\n{err}\n重启 TopPeek 可重试。");
                crate::trace(&format!("UserScript: {msg}"));
                unsafe {
                    MessageBoxW(
                        std::ptr::null_mut(),
                        wide(&msg).as_ptr(),
                        title.as_ptr(),
                        MB_ICONWARNING | MB_SETFOREGROUND,
                    );
                }
                false
            }
        }
    });
    scripts
}

/// 宿主面板窗口句柄。
pub struct PanelHost {
    core: Rc<RefCell<HostCore>>,
    hwnd: HWND,
}

impl PanelHost {
    /// 创建隐藏的面板宿主窗口并异步启动共享环境。失败（窗口创建失败）返回 `None`，调用方回退旧逻辑。
    pub fn create(
        controller_hwnd: HWND,
        cfg: &Config,
        _mon: &MonitorInfo,
        exe_dir: Option<&Path>,
    ) -> Option<PanelHost> {
        let class = wide("TopPeekWebPanel");
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(panel_wnd_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassExW(&wc);

            let core = Rc::new(RefCell::new(HostCore {
                panel_hwnd: std::ptr::null_mut(),
                controller_hwnd,
                env: None,
                env_failed: None,
                sessions: Vec::new(),
                active: 0,
                max_preload: cfg.max_preload_sites,
                visible: false,
                web_bounds: RECT {
                    left: WEB_INSET_PX,
                    top: 0,
                    right: 600,
                    bottom: 400,
                },
                theme: cfg.theme,
                opacity_pct: cfg.opacity_pct.clamp(30, 100),
                ua: desktop_edge_ua(""),
                popups: Vec::new(),
                user_scripts: Vec::new(),
                script_job: None,
                exe_dir: exe_dir.map(Path::to_path_buf),
                download_dir: cfg.download_dir.clone(),
                download_dir_applied: false,
                pending_screenshot: None,
                pending_text_prompt: None,
                pending_fallback_dib: None,
                pending_fallback_text: None,
                last_memory_sweep: Instant::now(),
                site_zooms: cfg.site_zoom.clone(),
                last_zoom_event: None,
                external_link_mode: cfg.external_link_mode,
            }));

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                class.as_ptr(),
                wide("TopPeek").as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                -4000,
                600,
                400,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                Rc::as_ptr(&core) as *mut c_void,
            );
            if hwnd.is_null() {
                return None;
            }
            // 按配置不透明度初始化；动画时由 `set_anim_frame` 逐帧写 alpha。
            let alpha = core.borrow().target_alpha();
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            core.borrow_mut().panel_hwnd = hwnd;
            apply_dwm_attrs(hwnd, cfg.theme);

            let portable_file = exe_dir.is_some_and(|d| d.join("portable.txt").exists());
            let data_dir =
                user_data_dir(cfg.portable || portable_file, exe_dir, &cfg.user_data_dir);
            if let Err(err) = std::fs::create_dir_all(&data_dir) {
                crate::trace(&format!(
                    "WebView2: 创建用户数据目录失败 {}: {err}",
                    data_dir.display()
                ));
            }
            let data_wide = wide(&data_dir.to_string_lossy());

            // 用户脚本：依次扫描 <数据目录同级>\scripts、<配置目录>\scripts（安装版 %LOCALAPPDATA%\TopPeek\scripts）、
            // EXE 同级 scripts（优先级最高，可覆盖同名脚本），按路径去重并保证 exe_dir/scripts 最后覆盖。
            let mut script_dirs: Vec<PathBuf> = Vec::new();
            let mut push_dir = |dir: PathBuf| {
                script_dirs.retain(|existing| {
                    !existing
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&dir.to_string_lossy())
                });
                script_dirs.push(dir);
            };
            if let Some(parent) = data_dir.parent() {
                push_dir(parent.join("scripts"));
            }
            let cfg_path = crate::config::config_path();
            if cfg_path
                .parent()
                .is_some_and(|p| !p.as_os_str().is_empty())
            {
                push_dir(cfg_path.with_file_name("scripts"));
            }
            if let Some(dir) = exe_dir {
                push_dir(dir.join("scripts"));
            }
            let sync_dir = crate::dav_sync::script_dir();
            let cache = sync_dir.with_file_name(".requires");
            let scripts = load_with_synced_scripts(&script_dirs, sync_dir);
            if scripts.iter().any(UserScript::has_libraries) {
                // 与 WebView2 环境并行准备；在依赖就绪之前不创建站点，避免首次导航漏注入。
                match std::thread::Builder::new()
                    .name("userscript-require".into())
                    .spawn(move || prepare_scripts(scripts, &cache))
                {
                    Ok(job) => core.borrow_mut().script_job = Some(job),
                    Err(err) => crate::trace(&format!("UserScript: 启动依赖线程失败：{err}")),
                }
            } else {
                core.borrow_mut().set_scripts(scripts);
            }

            let rc = core.clone();
            let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |hr: windows::core::Result<()>,
                      env: Option<ICoreWebView2Environment>|
                      -> windows::core::Result<()> {
                    let failure = match (hr.is_ok(), env) {
                        (true, Some(env)) => {
                            let mut raw = PWSTR::null();
                            let ok = env.BrowserVersionString(&mut raw).is_ok();
                            let version = if ok { take_pwstr(raw) } else { String::new() };
                            if let Ok(mut core) = rc.try_borrow_mut() {
                                core.ua = desktop_edge_ua(&version);
                                core.env = Some(env);
                            }
                            start_pending_controllers(&rc);
                            None
                        }
                        _ => Some(format!(
                            "CreateCoreWebView2Environment 失败: {}",
                            hr.err()
                                .map(|e| format!("0x{:08X} {}", e.code().0 as u32, e.message()))
                                .unwrap_or_else(|| "未知错误".to_string())
                        )),
                    };
                    if let Some(reason) = failure {
                        crate::trace(&format!("WebView2: {reason}"));
                        if let Ok(mut core) = rc.try_borrow_mut() {
                            let ctrl = core.controller_hwnd;
                            core.env_failed = Some(reason);
                            drop(core);
                            PostMessageW(ctrl, WM_APP_HOST_ENV_FAILED, 0, 0);
                        }
                    }
                    Ok(())
                },
            ));
            let hr = CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR(std::ptr::null()),
                PCWSTR(data_wide.as_ptr()),
                None,
                &handler,
            );
            if let Err(err) = hr {
                crate::trace(&format!(
                    "WebView2: CreateCoreWebView2EnvironmentWithOptions 调用失败: {err:?}"
                ));
                core.borrow_mut().env_failed = Some(format!("{err:?}"));
                let ctrl = controller_hwnd;
                PostMessageW(ctrl, WM_APP_HOST_ENV_FAILED, 0, 0);
            }
            Some(Self { core, hwnd })
        }
    }

    pub fn poll_scripts(&self) {
        sweep_idle_sessions_detached(&self.core);
        let Ok(mut core) = self.core.try_borrow_mut() else {
            return;
        };
        let Some(job) = core.script_job.take_if(|job| job.is_finished()) else {
            return;
        };
        core.set_scripts(job.join().unwrap_or_default());
        drop(core);
        start_pending_controllers(&self.core);
    }

    /// 宿主面板窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否有 OAuth 等由页面触发的新窗口在打开（期间暂停自动收起）。
    pub fn popup_active(&self) -> bool {
        let mut dead_controllers = Vec::new();
        let active = match self.core.try_borrow_mut() {
            Ok(mut core) => {
                let mut alive = Vec::with_capacity(core.popups.len());
                for p in core.popups.drain(..) {
                    if unsafe { IsWindow(p.hwnd) } == 0 {
                        if let Some(controller) = p.controller {
                            dead_controllers.push(controller);
                        }
                    } else {
                        alive.push(p);
                    }
                }
                core.popups = alive;
                core.popups
                    .iter()
                    .any(|p| unsafe { IsWindow(p.hwnd) != 0 && IsWindowVisible(p.hwnd) != 0 })
            }
            Err(_) => match self.core.try_borrow() {
                Ok(core) => core
                    .popups
                    .iter()
                    .any(|p| unsafe { IsWindow(p.hwnd) != 0 && IsWindowVisible(p.hwnd) != 0 }),
                Err(_) => false,
            },
        };
        for controller in dead_controllers {
            let _ = unsafe { controller.Close() };
        }
        active
    }

    /// 关闭并移除所有弹窗（会话切换/注销/休眠时调用）。
    pub fn close_all_popups(&self) {
        let entries = match self.core.try_borrow_mut() {
            Ok(mut core) => std::mem::take(&mut core.popups),
            Err(_) => return,
        };
        for entry in entries {
            if let Some(controller) = entry.controller {
                let _ = unsafe { controller.Close() };
            }
            if unsafe { IsWindow(entry.hwnd) } != 0 {
                unsafe {
                    DestroyWindow(entry.hwnd);
                }
            }
        }
    }

    /// 按 URL 差量同步站点，不销毁未改动的会话；新站点按预加载上限启动。
    pub fn sync_sites(&mut self, sites: &[SiteEntry], max_preload: usize) {
        let (urls, removed) = self.core.borrow_mut().plan_creations(sites, max_preload);
        for session in removed {
            close_session(session);
        }
        for url in urls {
            start_controller(&self.core, url);
        }
    }

    pub fn set_active(&mut self, idx: usize) {
        let plan = {
            let mut core = self.core.borrow_mut();
            if idx < core.sessions.len() {
                core.active = idx;
            }
            core.plan_apply_active()
        };
        execute_apply_active(plan);
        // 先 drop 掉可变借用，再触发懒加载：目标站点不在初始预加载窗口内时也能立刻出内容。
        start_pending_controllers(&self.core);
    }

    /// 在宽度动画第 0ms 立即将当前活动 WebView2 会话预扩至目标宽度（先释放 RefCell 借用
    /// 再执行 COM `SetBounds`，且跳过已挂起后台标签防止卡死）。
    pub fn prepare_width_target(&mut self, target_w: i32, h: i32, tab_bar_h: i32) {
        let bounds = RECT {
            left: WEB_INSET_PX,
            top: tab_bar_h,
            right: (target_w - WEB_INSET_PX).max(WEB_INSET_PX + 1),
            bottom: (h - WEB_INSET_PX).max(tab_bar_h + 1),
        };
        let ctrls = {
            let mut core = self.core.borrow_mut();
            core.web_bounds = bounds;
            core.collect_bounds_controllers(true)
        };
        apply_bounds_to_controllers(&ctrls, bounds);
    }

    /// 宽度缩放动画帧更新：
    /// - 中间帧（`sync_all == false`）只更新父窗口轮廓，不再逐帧调用 `ctrl.SetBounds`；
    /// - 结束帧（`sync_all == true`）确保父窗口落到最终 `(x, y, w, h)`、补齐非挂起后台标签
    ///   的 bounds，并重绘边框与底色。
    pub fn set_anim_width(&mut self, x: i32, y: i32, w: i32, h: i32, sync_all: bool) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            if sync_all {
                InvalidateRect(self.hwnd, std::ptr::null(), 1);
            }
        }
        if sync_all {
            let (bounds, bg_ctrls, active_ctrl) = {
                let core = self.core.borrow();
                let mut bg = Vec::new();
                for (i, s) in core.sessions.iter().enumerate() {
                    if i == core.active || s.suspended || s.suspending {
                        continue;
                    }
                    if let Some(ctrl) = &s.controller {
                        bg.push(ctrl.clone());
                    }
                }
                let active_ctrl = core
                    .sessions
                    .get(core.active)
                    .filter(|s| !s.suspended && !s.suspending)
                    .and_then(|s| s.controller.clone());
                (core.web_bounds, bg, active_ctrl)
            };
            apply_bounds_to_controllers(&bg_ctrls, bounds);
            if let Some(ctrl) = active_ctrl {
                unsafe {
                    let _ = ctrl.NotifyParentWindowPositionChanged();
                }
            }
        }
    }

    pub fn set_geometry(&mut self, geom: &PanelGeometry, window_y: i32) {
        self.set_geometry_impl(geom, window_y, false);
    }

    /// 拖动边缘实时缩放时仅更新活动站点 bounds，松手提交时再同步其余非挂起后台站点。
    pub fn set_geometry_live(&mut self, geom: &PanelGeometry, window_y: i32) {
        self.set_geometry_impl(geom, window_y, true);
    }

    fn set_geometry_impl(&mut self, geom: &PanelGeometry, window_y: i32, active_only: bool) {
        unsafe {
            let visible = self.core.borrow().visible;
            let mut flags = SWP_NOACTIVATE;
            if !visible {
                flags |= SWP_NOZORDER;
            }
            // 静止显示时恢复为配置不透明度（动画过程中可能停在中间 alpha）。
            let alpha = self.core.borrow().target_alpha();
            SetLayeredWindowAttributes(self.hwnd, 0, alpha, LWA_ALPHA);
            SetWindowPos(
                self.hwnd,
                if visible {
                    HWND_TOPMOST
                } else {
                    std::ptr::null_mut()
                },
                geom.vis_x,
                window_y,
                geom.vis_w,
                geom.vis_h,
                flags,
            );
        }
        let bounds = RECT {
            left: WEB_INSET_PX,
            top: geom.tab_bar_h,
            right: (geom.vis_w - WEB_INSET_PX).max(WEB_INSET_PX + 1),
            bottom: (geom.vis_h - WEB_INSET_PX).max(geom.tab_bar_h + 1),
        };
        let (ctrls, active_ctrl) = {
            let mut core = self.core.borrow_mut();
            let changed = core.web_bounds.left != bounds.left
                || core.web_bounds.top != bounds.top
                || core.web_bounds.right != bounds.right
                || core.web_bounds.bottom != bounds.bottom;
            let ctrls = if changed || !active_only {
                core.web_bounds = bounds;
                core.collect_bounds_controllers(active_only)
            } else {
                Vec::new()
            };
            let active_ctrl = core
                .sessions
                .get(core.active)
                .filter(|s| !s.suspended && !s.suspending)
                .and_then(|s| s.controller.clone());
            (ctrls, active_ctrl)
        };
        if !ctrls.is_empty() {
            apply_bounds_to_controllers(&ctrls, bounds);
        }
        if let Some(ctrl) = active_ctrl {
            unsafe {
                let _ = ctrl.NotifyParentWindowPositionChanged();
            }
        }
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
        }
    }

    /// 用旧版 `AnimProxy` 的同一帧数据驱动面板窗口（位置 / 尺寸 / 透明度）。
    ///
    /// `web_bounds` 始终按最终尺寸 `geom.vis_w × geom.vis_h` 计算，且只在尺寸变化时更新：
    /// `Reveal` 卷帘只改父窗口 `frame.height`，网页区保持最终大小由窗口裁剪，避免每帧
    /// 改 web_bounds 触发 WebView2 内部重排闪烁。逐帧不做 `InvalidateRect`：改尺寸由系统
    /// 按需重绘，纯位移 + 改 alpha 交给 DWM 合成。
    pub fn set_anim_frame(&mut self, geom: &PanelGeometry, frame: AnimationFrame) {
        let bounds = RECT {
            left: WEB_INSET_PX,
            top: geom.tab_bar_h,
            right: (geom.vis_w - WEB_INSET_PX).max(WEB_INSET_PX + 1),
            bottom: (geom.vis_h - WEB_INSET_PX).max(geom.tab_bar_h + 1),
        };
        let (visible, active_controller, target_alpha, bounds_ctrls) = {
            let mut core = self.core.borrow_mut();
            let bounds_ctrls = if core.web_bounds.left != bounds.left
                || core.web_bounds.top != bounds.top
                || core.web_bounds.right != bounds.right
                || core.web_bounds.bottom != bounds.bottom
            {
                core.web_bounds = bounds;
                core.collect_bounds_controllers(true)
            } else {
                Vec::new()
            };
            let ctrl = core
                .sessions
                .get(core.active)
                .and_then(|s| s.controller.clone());
            (core.visible, ctrl, core.target_alpha(), bounds_ctrls)
        };
        if !bounds_ctrls.is_empty() {
            apply_bounds_to_controllers(&bounds_ctrls, bounds);
        }
        let alpha = ((frame.alpha as u32 * target_alpha as u32) / 255) as u8;
        unsafe {
            SetLayeredWindowAttributes(self.hwnd, 0, alpha, LWA_ALPHA);
            let mut flags = SWP_NOACTIVATE;
            if !visible {
                flags |= SWP_NOZORDER;
            }
            SetWindowPos(
                self.hwnd,
                if visible {
                    HWND_TOPMOST
                } else {
                    std::ptr::null_mut()
                },
                frame.x,
                frame.y,
                frame.width,
                frame.height,
                flags,
            );
            if let Some(ctrl) = active_controller {
                let _ = ctrl.NotifyParentWindowPositionChanged();
            }
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        {
            let mut core = self.core.borrow_mut();
            core.visible = visible;
            if !visible {
                let active = core.active;
                if let Some(session) = core.sessions.get_mut(active) {
                    session.last_active_at = Instant::now();
                }
            }
        }
        unsafe {
            ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if visible {
            let plan = self.core.borrow_mut().plan_wake_active();
            if let Some(plan) = plan {
                execute_wake_active(plan);
            }
        }
    }

    pub fn set_opacity(&self, pct: u8) {
        let alpha = {
            let mut core = self.core.borrow_mut();
            core.opacity_pct = pct.clamp(30, 100);
            core.target_alpha()
        };
        unsafe {
            SetLayeredWindowAttributes(self.hwnd, 0, alpha, LWA_ALPHA);
        }
    }

    pub fn active_script_menus(&self) -> Vec<ScriptMenuItem> {
        let core = self.core.borrow();
        core.sessions
            .get(core.active)
            .map(|session| session.script_menus.clone())
            .unwrap_or_default()
    }

    pub fn invoke_script_menu(&self, id: u32) {
        let webview = {
            let core = self.core.borrow();
            core.sessions
                .get(core.active)
                .and_then(|session| session.webview.clone())
        };
        if let Some(webview) = webview {
            let script = wide(&format!(
                "window.__tp_gm_invoke && window.__tp_gm_invoke({id});"
            ));
            unsafe {
                let _ = webview.ExecuteScript(
                    PCWSTR(script.as_ptr()),
                    None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                );
            }
        }
    }

    pub fn paste_screenshot_to_site(
        &mut self,
        site_idx: usize,
        png_bytes: Vec<u8>,
        dib_bytes: Vec<u8>,
        prompt: Option<String>,
        auto_submit: bool,
        new_chat: bool,
    ) {
        let (ready_info, ctrl_hwnd) = {
            let mut core = self.core.borrow_mut();
            let ready = core.sessions.get(site_idx).and_then(|session| {
                if session.webview.is_some() && session.nav_completed {
                    session.webview.clone().map(|wv| {
                        (
                            wv,
                            session.url.clone(),
                            session.suspended || session.suspending,
                        )
                    })
                } else {
                    None
                }
            });
            if ready.is_some() {
                core.pending_screenshot = None;
                core.pending_fallback_dib = None;
            }
            (ready, core.controller_hwnd)
        };
        if let Some((webview, home_url, was_suspended)) = ready_info {
            if was_suspended {
                if let Ok(core3) = webview.cast::<ICoreWebView2_3>() {
                    unsafe {
                        let _ = core3.Resume();
                    }
                }
                let mut core = self.core.borrow_mut();
                if let Some(session) = core.sessions.get_mut(site_idx) {
                    session.suspended = false;
                    session.suspending = false;
                }
            }
            if !new_chat {
                dispatch_screenshot_script(
                    &self.core,
                    &webview,
                    ctrl_hwnd,
                    &png_bytes,
                    dib_bytes,
                    prompt.as_deref(),
                    0,
                    auto_submit,
                );
                return;
            }
            let rc_cb = self.core.clone();
            let wv_cb = webview.clone();
            let home_cb = home_url.clone();
            let png_err = png_bytes.clone();
            let dib_err = dib_bytes.clone();
            let prompt_err = prompt.clone();
            let png_cb = png_bytes;
            let dib_cb = dib_bytes;
            let prompt_cb = prompt;
            let trigger_js = HSTRING::from(new_chat_trigger_script(&home_url));
            let handler = ExecuteScriptCompletedHandler::create(Box::new(
                move |hr: windows::core::Result<()>, result: String| -> windows::core::Result<()> {
                    if hr.is_ok() && result == "\"ready\"" {
                        dispatch_screenshot_script(
                            &rc_cb,
                            &wv_cb,
                            ctrl_hwnd,
                            &png_cb,
                            dib_cb.clone(),
                            prompt_cb.as_deref(),
                            0,
                            auto_submit,
                        );
                    } else if hr.is_ok() && result == "\"spa\"" {
                        crate::trace("Screenshot: 已通过 SPA 触发新会话，延迟注入截图");
                        dispatch_screenshot_script(
                            &rc_cb,
                            &wv_cb,
                            ctrl_hwnd,
                            &png_cb,
                            dib_cb.clone(),
                            prompt_cb.as_deref(),
                            420,
                            auto_submit,
                        );
                    } else {
                        crate::trace("Screenshot: 回退跳转站点首页以新开会话");
                        if let Ok(mut core) = rc_cb.try_borrow_mut() {
                            if let Some(s) = core.sessions.get_mut(site_idx) {
                                s.nav_completed = false;
                            }
                            core.pending_screenshot = Some(PendingScreenshot {
                                site_idx,
                                png_bytes: png_cb.clone(),
                                dib_bytes: dib_cb.clone(),
                                prompt: prompt_cb.clone(),
                                auto_submit,
                                created_at: Instant::now(),
                            });
                            core.pending_fallback_dib = None;
                        }
                        if unsafe { wv_cb.Navigate(&HSTRING::from(home_cb.as_str())) }.is_err() {
                            if let Ok(mut core) = rc_cb.try_borrow_mut() {
                                core.pending_screenshot = None;
                            }
                            dispatch_screenshot_script(
                                &rc_cb,
                                &wv_cb,
                                ctrl_hwnd,
                                &png_cb,
                                dib_cb.clone(),
                                prompt_cb.as_deref(),
                                0,
                                auto_submit,
                            );
                        }
                    }
                    Ok(())
                },
            ));
            if unsafe { webview.ExecuteScript(PCWSTR(trigger_js.as_ptr()), &handler) }.is_err() {
                let mut core = self.core.borrow_mut();
                if let Some(s) = core.sessions.get_mut(site_idx) {
                    s.nav_completed = false;
                }
                core.pending_screenshot = Some(PendingScreenshot {
                    site_idx,
                    png_bytes: png_err,
                    dib_bytes: dib_err.clone(),
                    prompt: prompt_err,
                    auto_submit,
                    created_at: Instant::now(),
                });
                core.pending_fallback_dib = None;
                drop(core);
                if unsafe { webview.Navigate(&HSTRING::from(home_url.as_str())) }.is_err() {
                    if let Ok(mut core) = self.core.try_borrow_mut() {
                        core.pending_screenshot = None;
                    }
                    crate::screenshot::write_dib_to_clipboard(&dib_err);
                    unsafe {
                        PostMessageW(ctrl_hwnd, WM_APP_HOST_SCREENSHOT_FALLBACK, 0, 0);
                    }
                }
            }
            return;
        }
        let mut core = self.core.borrow_mut();
        if site_idx >= core.sessions.len() {
            drop(core);
            crate::screenshot::write_dib_to_clipboard(&dib_bytes);
            unsafe {
                PostMessageW(ctrl_hwnd, WM_APP_HOST_SCREENSHOT_FALLBACK, 0, 0);
            }
            return;
        }
        core.pending_screenshot = Some(PendingScreenshot {
            site_idx,
            png_bytes,
            dib_bytes,
            prompt,
            auto_submit,
            created_at: Instant::now(),
        });
        core.pending_fallback_dib = None;
    }

    pub fn send_text_to_site(
        &mut self,
        site_idx: usize,
        text: String,
        auto_submit: bool,
        new_chat: bool,
    ) {
        let (ready_info, ctrl_hwnd) = {
            let mut core = self.core.borrow_mut();
            let ctrl_hwnd = core.controller_hwnd;
            let ready = core.sessions.get(site_idx).and_then(|session| {
                if session.webview.is_some() && session.nav_completed {
                    session.webview.clone().map(|wv| {
                        (
                            wv,
                            session.url.clone(),
                            session.suspended || session.suspending,
                        )
                    })
                } else {
                    None
                }
            });
            if ready.is_some() {
                core.pending_text_prompt = None;
            }
            (ready, ctrl_hwnd)
        };
        if let Some((webview, home_url, was_suspended)) = ready_info {
            if was_suspended {
                if let Ok(core3) = webview.cast::<ICoreWebView2_3>() {
                    unsafe {
                        let _ = core3.Resume();
                    }
                }
                let mut core = self.core.borrow_mut();
                if let Some(session) = core.sessions.get_mut(site_idx) {
                    session.suspended = false;
                    session.suspending = false;
                }
            }
            if !new_chat {
                dispatch_text_script(&self.core, &webview, ctrl_hwnd, text, 0, auto_submit);
                return;
            }
            let rc_cb = self.core.clone();
            let wv_cb = webview.clone();
            let home_cb = home_url.clone();
            let text_err = text.clone();
            let text_cb = text;
            let trigger_js = HSTRING::from(new_chat_trigger_script(&home_url));
            let handler = ExecuteScriptCompletedHandler::create(Box::new(
                move |hr: windows::core::Result<()>, result: String| -> windows::core::Result<()> {
                    if hr.is_ok() && result == "\"ready\"" {
                        dispatch_text_script(
                            &rc_cb,
                            &wv_cb,
                            ctrl_hwnd,
                            text_cb.clone(),
                            0,
                            auto_submit,
                        );
                    } else if hr.is_ok() && result == "\"spa\"" {
                        crate::trace("Selection: 已通过 SPA 触发新会话，延迟注入文本");
                        dispatch_text_script(
                            &rc_cb,
                            &wv_cb,
                            ctrl_hwnd,
                            text_cb.clone(),
                            420,
                            auto_submit,
                        );
                    } else {
                        crate::trace("Selection: 回退跳转站点首页以新开会话");
                        if let Ok(mut core) = rc_cb.try_borrow_mut() {
                            if let Some(s) = core.sessions.get_mut(site_idx) {
                                s.nav_completed = false;
                            }
                            core.pending_text_prompt = Some(PendingTextPrompt {
                                site_idx,
                                text: text_cb.clone(),
                                auto_submit,
                                created_at: Instant::now(),
                            });
                            core.pending_fallback_text = None;
                        }
                        if unsafe { wv_cb.Navigate(&HSTRING::from(home_cb.as_str())) }.is_err() {
                            if let Ok(mut core) = rc_cb.try_borrow_mut() {
                                core.pending_text_prompt = None;
                            }
                            dispatch_text_script(
                                &rc_cb,
                                &wv_cb,
                                ctrl_hwnd,
                                text_cb.clone(),
                                0,
                                auto_submit,
                            );
                        }
                    }
                    Ok(())
                },
            ));
            if unsafe { webview.ExecuteScript(PCWSTR(trigger_js.as_ptr()), &handler) }.is_err() {
                let mut core = self.core.borrow_mut();
                if let Some(s) = core.sessions.get_mut(site_idx) {
                    s.nav_completed = false;
                }
                core.pending_text_prompt = Some(PendingTextPrompt {
                    site_idx,
                    text: text_err.clone(),
                    auto_submit,
                    created_at: Instant::now(),
                });
                core.pending_fallback_text = None;
                drop(core);
                if unsafe { webview.Navigate(&HSTRING::from(home_url.as_str())) }.is_err() {
                    if let Ok(mut core) = self.core.try_borrow_mut() {
                        core.pending_text_prompt = None;
                    }
                    crate::selection::write_text_to_clipboard(&text_err);
                    unsafe {
                        PostMessageW(ctrl_hwnd, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
                    }
                }
            }
            return;
        }
        let mut core = self.core.borrow_mut();
        if site_idx >= core.sessions.len() {
            drop(core);
            crate::selection::write_text_to_clipboard(&text);
            unsafe {
                PostMessageW(ctrl_hwnd, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
            }
            return;
        }
        core.pending_text_prompt = Some(PendingTextPrompt {
            site_idx,
            text,
            auto_submit,
            created_at: Instant::now(),
        });
        drop(core);
        start_pending_controllers(&self.core);
    }

    pub fn set_download_dir(&self, download_dir: &str) {
        let (webview, exe_dir) = {
            let mut core = self.core.borrow_mut();
            core.download_dir = download_dir.to_owned();
            let webview = core
                .sessions
                .iter()
                .find_map(|session| session.webview.clone());
            core.download_dir_applied = webview.is_some();
            (webview, core.exe_dir.clone())
        };
        if let Some(webview) = webview {
            let path = resolve_download_dir(exe_dir.as_deref(), download_dir);
            apply_download_dir(&webview, path.as_deref());
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        let targets = {
            let mut core = self.core.borrow_mut();
            core.theme = theme;
            core.collect_theme_targets()
        };
        apply_theme_to_targets(&targets, theme);
        apply_dwm_attrs(self.hwnd, theme);
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn reload_active(&mut self) {
        let webview = {
            let core = self.core.borrow();
            core.sessions
                .get(core.active)
                .and_then(|s| s.webview.clone())
        };
        if let Some(webview) = webview {
            unsafe {
                let _ = webview.Reload();
            }
        }
    }

    /// 读取站点当前实时 URL；仅返回 http/https 页面，过滤 about:blank、edge:// 等。
    pub fn site_current_url(&self, idx: usize) -> Option<String> {
        let webview = {
            let core = self.core.borrow();
            core.sessions.get(idx).and_then(|s| s.webview.clone())
        }?;
        let mut raw = PWSTR::null();
        let result = unsafe { webview.Source(&mut raw) };
        if result.is_err() {
            if !raw.is_null() {
                unsafe {
                    let _ = take_pwstr(raw);
                }
            }
            return None;
        }
        let url = unsafe { take_pwstr(raw) };
        let trimmed = url.trim();
        let bytes = trimmed.as_bytes();
        let is_http = (bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"http://"))
            || (bytes.len() > 8 && bytes[..8].eq_ignore_ascii_case(b"https://"));
        is_http.then(|| trimmed.to_string())
    }

    /// 激活当前站点并把焦点交给页面（MoveFocus(PROGRAMMATIC) + 尽量聚焦可输入元素）。
    pub fn focus_active_input(&mut self) {
        let (controller, webview) = {
            let core = self.core.borrow();
            match core.sessions.get(core.active) {
                Some(s) => (s.controller.clone(), s.webview.clone()),
                None => (None, None),
            }
        };
        if let Some(ctrl) = controller {
            unsafe {
                let _ = ctrl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        if let Some(webview) = webview {
            let script = HSTRING::from(FOCUS_INPUT_SCRIPT);
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_hr, json: String| {
                if !json.is_empty() {
                    crate::trace(&format!("WebView2: focus -> {json}"));
                }
                Ok(())
            }));
            unsafe {
                let _ = webview.ExecuteScript(PCWSTR(script.as_ptr()), &handler);
            }
        }
    }

    /// 主动让当前活动站点的输入框失焦（用于“不聚焦”站点，避免历史输入框复活闪烁光标）。
    pub fn blur_active_input(&mut self) {
        let webview = {
            let core = self.core.borrow();
            core.sessions.get(core.active).and_then(|s| s.webview.clone())
        };
        if let Some(webview) = webview {
            let script = HSTRING::from(BLUR_INPUT_SCRIPT);
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_hr, _json: String| Ok(())));
            unsafe {
                let _ = webview.ExecuteScript(PCWSTR(script.as_ptr()), &handler);
            }
        }
    }

    /// 弹出托盘气泡提示（由主程序调用 tray，本模块只提供文本）。
    pub fn env_failure_text(&self) -> Option<String> {
        self.core.borrow().env_failed.clone()
    }

    pub fn set_external_link_mode(&self, mode: ExternalLinkMode) {
        self.core.borrow_mut().external_link_mode = mode;
    }

    pub fn take_zoom_event(&self) -> Option<(String, u16)> {
        self.core.borrow_mut().last_zoom_event.take()
    }

    pub fn active_site_loading(&self) -> bool {
        let core = self.core.borrow();
        core.sessions
            .get(core.active)
            .is_some_and(|s| s.loading || (s.pending && !s.nav_completed))
    }

    pub fn site_zoom_pct(&self, idx: usize) -> u16 {
        self.core
            .borrow()
            .sessions
            .get(idx)
            .map(|s| s.zoom_pct)
            .unwrap_or(100)
    }

    pub fn reset_site_zoom(&self, idx: usize) {
        let controller = {
            let mut core = self.core.borrow_mut();
            let Some(session) = core.sessions.get_mut(idx) else {
                return;
            };
            let url = session.url.clone();
            session.zoom_pct = 100;
            let ctrl = session.controller.clone();
            core.site_zooms.remove(&url);
            ctrl
        };
        if let Some(ctrl) = controller {
            unsafe {
                let _ = ctrl.SetZoomFactor(1.0);
            }
        }
    }

    pub fn site_is_muted(&self, idx: usize) -> bool {
        self.core
            .borrow()
            .sessions
            .get(idx)
            .map(|s| s.muted)
            .unwrap_or(false)
    }

    pub fn muted_flags(&self) -> Vec<bool> {
        self.core.borrow().sessions.iter().map(|s| s.muted).collect()
    }

    pub fn toggle_site_mute(&self, idx: usize) -> Option<bool> {
        let (webview, new_muted) = {
            let mut core = self.core.borrow_mut();
            let session = core.sessions.get_mut(idx)?;
            session.muted = !session.muted;
            (session.webview.clone(), session.muted)
        };
        if let Some(wv) = webview {
            if let Ok(core8) = wv.cast::<ICoreWebView2_8>() {
                unsafe {
                    let _ = core8.SetIsMuted(WinBool(i32::from(new_muted)));
                }
            }
        }
        Some(new_muted)
    }

    pub fn navigate_site_home(&self, idx: usize) -> bool {
        let (webview, url, was_suspended) = {
            let mut core = self.core.borrow_mut();
            let Some(session) = core.sessions.get_mut(idx) else {
                return false;
            };
            let was_suspended = session.suspended;
            session.suspended = false;
            session.suspending = false;
            (session.webview.clone(), session.url.clone(), was_suspended)
        };
        let Some(wv) = webview else {
            return false;
        };
        if was_suspended {
            if let Ok(core3) = wv.cast::<ICoreWebView2_3>() {
                unsafe {
                    let _ = core3.Resume();
                }
            }
        }
        unsafe { wv.Navigate(&HSTRING::from(url.as_str())).is_ok() }
    }

    #[allow(dead_code)]
    pub fn go_back_active(&self) -> bool {
        let webview = {
            let core = self.core.borrow();
            core.sessions.get(core.active).and_then(|s| s.webview.clone())
        };
        let Some(wv) = webview else {
            return false;
        };
        let mut can = WinBool(0);
        if unsafe { wv.CanGoBack(&mut can) }.is_ok() && can.as_bool() {
            unsafe { wv.GoBack().is_ok() }
        } else {
            false
        }
    }

    #[allow(dead_code)]
    pub fn go_forward_active(&self) -> bool {
        let webview = {
            let core = self.core.borrow();
            core.sessions.get(core.active).and_then(|s| s.webview.clone())
        };
        let Some(wv) = webview else {
            return false;
        };
        let mut can = WinBool(0);
        if unsafe { wv.CanGoForward(&mut can) }.is_ok() && can.as_bool() {
            unsafe { wv.GoForward().is_ok() }
        } else {
            false
        }
    }
}

impl Drop for PanelHost {
    fn drop(&mut self) {
        let popup_hwnds: Vec<HWND> = self.core.borrow().popups.iter().map(|p| p.hwnd).collect();
        for h in popup_hwnds {
            if unsafe { IsWindow(h) } != 0 {
                unsafe {
                    DestroyWindow(h);
                }
            }
        }
        if unsafe { IsWindow(self.hwnd) } != 0 {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
        let sessions = std::mem::take(&mut self.core.borrow_mut().sessions);
        for session in sessions {
            close_session(session);
        }
        self.core.borrow_mut().env = None;
    }
}

fn apply_dwm_attrs(hwnd: HWND, theme: Theme) {
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let border: COLORREF = match theme {
            Theme::Light => LIGHT_BORDER,
            Theme::Dark => DARK_BORDER,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let dark: i32 = i32::from(theme == Theme::Dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

fn start_pending_controllers(rc: &Rc<RefCell<HostCore>>) {
    let urls = match rc.try_borrow_mut() {
        Ok(mut core) => core.collect_pending(),
        Err(_) => return,
    };
    for url in urls {
        start_controller(rc, url);
    }
}

fn start_controller(rc: &Rc<RefCell<HostCore>>, url: String) {
    let (env, panel_hwnd) = match rc.try_borrow() {
        Ok(core) => (core.env.clone(), core.panel_hwnd),
        Err(_) => return,
    };
    let Some(env) = env else {
        return;
    };
    let rc_cb = rc.clone();
    let url_cb = url.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |hr: windows::core::Result<()>,
              controller: Option<ICoreWebView2Controller>|
              -> windows::core::Result<()> {
            let controller = match (hr.is_ok(), controller) {
                (true, Some(c)) => c,
                _ => {
                    crate::trace(&format!("WebView2: 创建 controller 失败: {url_cb}"));
                    if let Ok(mut core) = rc_cb.try_borrow_mut() {
                        if let Some(s) = core.sessions.iter_mut().find(|s| s.url == url_cb) {
                            s.pending = false;
                        }
                    }
                    return Ok(());
                }
            };
            let webview = match unsafe { controller.CoreWebView2() } {
                Ok(w) => w,
                Err(err) => {
                    crate::trace(&format!("WebView2: CoreWebView2 失败: {err:?}"));
                    let _ = unsafe { controller.Close() };
                    if let Ok(mut core) = rc_cb.try_borrow_mut() {
                        if let Some(s) = core.sessions.iter_mut().find(|s| s.url == url_cb) {
                            s.pending = false;
                        }
                    }
                    return Ok(());
                }
            };
            configure_page(&controller, &webview, &rc_cb, &url_cb);

            let mut matched = false;
            let mut restore_zoom = 100u16;
            let mut restore_muted = false;
            let active_plan = if let Ok(mut core) = rc_cb.try_borrow_mut() {
                if let Some(session) = core.sessions.iter_mut().find(|s| s.url == url_cb) {
                    session.pending = false;
                    session.controller = Some(controller.clone());
                    session.webview = Some(webview.clone());
                    restore_zoom = session.zoom_pct;
                    restore_muted = session.muted;
                    matched = true;
                }
                if matched {
                    Some(core.plan_apply_active())
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(plan) = active_plan {
                execute_apply_active(plan);
            }
            if !matched {
                // 会话在等待期间已被差量移除：直接关闭。
                let _ = unsafe { controller.Close() };
                return Ok(());
            }
            if restore_zoom != 100 {
                unsafe {
                    let _ = controller.SetZoomFactor(restore_zoom as f64 / 100.0);
                }
            }
            if restore_muted {
                if let Ok(core8) = webview.cast::<ICoreWebView2_8>() {
                    unsafe {
                        let _ = core8.SetIsMuted(WinBool(1));
                    }
                }
            }
            let rc_zoom = rc_cb.clone();
            let url_zoom = url_cb.clone();
            let mut zoom_token = EventRegistrationToken::default();
            let zoom_handler = ZoomFactorChangedEventHandler::create(Box::new(
                move |sender: Option<ICoreWebView2Controller>, _args| {
                    let Some(ctrl) = sender else {
                        return Ok(());
                    };
                    let mut factor = 1.0f64;
                    if unsafe { ctrl.ZoomFactor(&mut factor) }.is_err() {
                        return Ok(());
                    }
                    let pct = (factor * 100.0).round().clamp(50.0, 200.0) as u16;
                    let mut post_ctrl: Option<HWND> = None;
                    if let Ok(mut core) = rc_zoom.try_borrow_mut() {
                        let changed = core
                            .sessions
                            .iter_mut()
                            .find(|s| s.url == url_zoom)
                            .map(|s| {
                                if s.zoom_pct != pct {
                                    s.zoom_pct = pct;
                                    true
                                } else {
                                    false
                                }
                            })
                            .unwrap_or(false);
                        if changed {
                            if pct == 100 {
                                core.site_zooms.remove(&url_zoom);
                            } else {
                                core.site_zooms.insert(url_zoom.clone(), pct);
                            }
                            core.last_zoom_event = Some((url_zoom.clone(), pct));
                            post_ctrl = Some(core.controller_hwnd);
                        }
                    }
                    if let Some(ctrl_hwnd) = post_ctrl {
                        unsafe {
                            PostMessageW(ctrl_hwnd, WM_APP_HOST_ZOOM, 0, pct as isize);
                        }
                    }
                    Ok(())
                },
            ));
            if unsafe { controller.add_ZoomFactorChanged(&zoom_handler, &mut zoom_token) }.is_err()
            {
                crate::trace("WebView2: add_ZoomFactorChanged 注册失败");
            }
            let _ = unsafe { webview.Navigate(&HSTRING::from(url_cb.as_str())) };
            Ok(())
        },
    ));
    if let Err(err) = unsafe { env.CreateCoreWebView2Controller(WinHWND(panel_hwnd), &handler) } {
        crate::trace(&format!(
            "WebView2: CreateCoreWebView2Controller 调用失败: {err:?}"
        ));
        if let Some(s) = rc.borrow_mut().sessions.iter_mut().find(|s| s.url == url) {
            s.pending = false;
        }
    }
}

const ZOOM_WHEEL_SCRIPT: &str = r#"(() => {
  if (window.__topPeekZoomHook) return;
  window.__topPeekZoomHook = true;
  let acc = 0;
  window.addEventListener('wheel', (e) => {
    if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || !e.deltaY) return;
    e.preventDefault();
    e.stopPropagation();
    if (Math.abs(e.deltaY) >= 50) {
      acc = 0;
      window.chrome?.webview?.postMessage(e.deltaY < 0 ? 'TP_ZOOM\t5' : 'TP_ZOOM\t-5');
    } else {
      acc += e.deltaY;
      if (Math.abs(acc) >= 50) {
        const msg = acc < 0 ? 'TP_ZOOM\t5' : 'TP_ZOOM\t-5';
        acc = 0;
        window.chrome?.webview?.postMessage(msg);
      }
    }
  }, { capture: true, passive: false });
})();"#;

fn apply_session_zoom(rc: &Rc<RefCell<HostCore>>, url: &str, pct: u16) {
    let pct = ((pct as f64 / 5.0).round() as i32 * 5).clamp(50, 200) as u16;
    let (controller, post_ctrl) = {
        let Ok(mut core) = rc.try_borrow_mut() else {
            return;
        };
        let Some(session) = core.sessions.iter_mut().find(|s| s.url == url) else {
            return;
        };
        if session.zoom_pct == pct {
            return;
        }
        session.zoom_pct = pct;
        let ctrl = session.controller.clone();
        if pct == 100 {
            core.site_zooms.remove(url);
        } else {
            core.site_zooms.insert(url.to_string(), pct);
        }
        core.last_zoom_event = Some((url.to_string(), pct));
        (ctrl, core.controller_hwnd)
    };
    if let Some(ctrl) = controller {
        unsafe {
            let _ = ctrl.SetZoomFactor(pct as f64 / 100.0);
        }
    }
    unsafe {
        PostMessageW(post_ctrl, WM_APP_HOST_ZOOM, 0, pct as isize);
    }
}

fn step_session_zoom(rc: &Rc<RefCell<HostCore>>, url: &str, delta: i32) {
    let Ok(core) = rc.try_borrow() else {
        return;
    };
    let cur = core
        .sessions
        .iter()
        .find(|s| s.url == url)
        .map(|s| s.zoom_pct)
        .unwrap_or(100);
    drop(core);
    let next = ((cur as i32 + delta).clamp(50, 200) as f64 / 5.0).round() as i32 * 5;
    apply_session_zoom(rc, url, next.clamp(50, 200) as u16);
}

/// 统一给某个 webview 套用主题与 UA/背景色（主站点与 OAuth 弹窗共用，避免两份拼装逻辑）。
fn apply_page_appearance(
    controller: &ICoreWebView2Controller,
    webview: &ICoreWebView2,
    theme: Theme,
    ua: &str,
) {
    let scheme = if theme == Theme::Dark {
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
    } else {
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT
    };
    unsafe {
        if let Ok(ctrl2) = controller.cast::<ICoreWebView2Controller2>() {
            let (a, r, g, b) = match theme {
                Theme::Light => (255u8, 255u8, 255u8, 255u8),
                Theme::Dark => (255u8, 0x18u8, 0x1Au8, 0x1Fu8),
            };
            let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: a,
                R: r,
                G: g,
                B: b,
            });
        }
        if let Ok(settings) = webview.Settings() {
            let _ = settings.SetAreDefaultContextMenusEnabled(WinBool(1));
            let _ = settings.SetIsStatusBarEnabled(WinBool(0));
            let _ = settings.SetIsZoomControlEnabled(WinBool(0));
            if let Ok(settings2) = settings.cast::<ICoreWebView2Settings2>() {
                let _ = settings2.SetUserAgent(PCWSTR(HSTRING::from(ua).as_ptr()));
            }
        }
    }
    set_webview_theme(webview, scheme);
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (width > 0 && height > 0).then_some((width, height))
}

fn existing_favicon_width(path: &Path) -> u32 {
    let Ok(mut file) = std::fs::File::open(path) else {
        return 0;
    };
    let mut header = [0u8; 24];
    if std::io::Read::read_exact(&mut file, &mut header).is_err() {
        return 0;
    }
    png_dimensions(&header).map_or(0, |(width, _)| width)
}

fn save_favicon_bytes(bytes: &[u8], dest: &Path, skip_if_not_larger: bool) -> bool {
    if bytes.len() > MAX_FAVICON_BYTES {
        return false;
    }
    let Some((width, _)) = png_dimensions(bytes) else {
        return false;
    };
    let _guard = FAVICON_SAVE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let existing = existing_favicon_width(dest);
    if skip_if_not_larger && existing >= width {
        return false;
    }
    if !skip_if_not_larger && existing > width {
        return false;
    }
    let Some(parent) = dest.parent() else {
        return false;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let seq = FAVICON_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = parent.join(format!(".favicon-{seq}.tmp"));
    if std::fs::write(&tmp, bytes).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    if std::fs::rename(&tmp, dest).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut buf = 0u32;
    let mut bits = 0u32;
    let mut chars = 0usize;
    let mut padding = 0usize;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            if padding > 2 {
                return None;
            }
            continue;
        }
        if padding > 0 {
            return None;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        buf = (buf << 6) | value;
        bits += 6;
        chars += 1;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1u32 << bits) - 1;
        }
    }
    if chars % 4 == 1 {
        return None;
    }
    if padding > 0 {
        let rem = chars % 4;
        if !((padding == 1 && rem == 3) || (padding == 2 && rem == 2)) {
            return None;
        }
    }
    Some(out)
}

fn save_favicon_png(stream: IStream, dest: &Path) -> bool {
    let mut bytes = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let mut read = 0u32;
        let hr = unsafe {
            stream.Read(
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                Some(&mut read),
            )
        };
        if hr.0 < 0 {
            return false;
        }
        if read == 0 {
            break;
        }
        if bytes.len() + read as usize > MAX_FAVICON_BYTES {
            return false;
        }
        bytes.extend_from_slice(&buf[..read as usize]);
    }
    save_favicon_bytes(&bytes, dest, true)
}

struct FaviconHttpHandle(*mut c_void);

impl Drop for FaviconHttpHandle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn open_favicon_http(ptr: *mut c_void) -> Option<FaviconHttpHandle> {
    (!ptr.is_null()).then_some(FaviconHttpHandle(ptr))
}

fn https_favicon_target(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("https://")?;
    if rest.is_empty() || rest.len() > 8192 || rest.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let end = bracketed.find(']')?;
        let host = &bracketed[..end];
        let after = &bracketed[end + 1..];
        let port = if after.is_empty() {
            443
        } else {
            let port = after.strip_prefix(':')?;
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            port.parse::<u16>().ok()?
        };
        (host, port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.is_empty() || port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        (host, port.parse::<u16>().ok()?)
    } else {
        (authority, 443)
    };
    if host.is_empty() || port == 0 {
        return None;
    }
    let mut target = rest[authority_end..].to_string();
    if let Some(hash) = target.find('#') {
        target.truncate(hash);
    }
    if target.is_empty() {
        target.push('/');
    } else if target.starts_with('?') {
        target.insert(0, '/');
    }
    Some((host.to_string(), port, target))
}

fn fetch_https_favicon(url: &str) -> Option<Vec<u8>> {
    let (host, port, target) = https_favicon_target(url)?;
    let agent = wide("TopPeek");
    let host_w = wide(&host);
    let verb = wide("GET");
    let target_w = wide(&target);
    let headers = wide(&format!(
        "User-Agent: TopPeek/{}\r\nAccept: image/png,image/*;q=0.8,*/*;q=0.5\r\n",
        env!("CARGO_PKG_VERSION")
    ));
    unsafe {
        let session = open_favicon_http(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000) == 0 {
            return None;
        }
        let connection = open_favicon_http(WinHttpConnect(session.0, host_w.as_ptr(), port, 0))?;
        let request = open_favicon_http(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            target_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        if WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        ) == 0
        {
            return None;
        }
        if WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            return None;
        }
        if WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut status = 0u32;
        let mut status_len = 4u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
        {
            return None;
        }
        if !(200..300).contains(&status) {
            return None;
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                return None;
            }
            if read == 0 {
                break;
            }
            if data.len() + read as usize > MAX_FAVICON_BYTES {
                return None;
            }
            data.extend_from_slice(&buf[..read as usize]);
        }
        Some(data)
    }
}

fn configure_page(
    controller: &ICoreWebView2Controller,
    webview: &ICoreWebView2,
    rc: &Rc<RefCell<HostCore>>,
    site_url: &str,
) {
    let (theme, ua, bounds, download_setting) = {
        let mut core = rc.borrow_mut();
        // 所有站点共用同一个默认 Profile，只在首个页面创建时应用一次。
        let download_setting =
            (!core.download_dir_applied).then(|| (core.exe_dir.clone(), core.download_dir.clone()));
        core.download_dir_applied = true;
        (
            core.theme,
            core.ua.clone(),
            core.web_bounds,
            download_setting,
        )
    };
    if let Some((exe_dir, download_dir)) = download_setting {
        let path = resolve_download_dir(exe_dir.as_deref(), &download_dir);
        apply_download_dir(webview, path.as_deref());
    }

    unsafe {
        let _ = controller.SetBounds(WinRect {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        });
    }
    apply_page_appearance(controller, webview, theme, &ua);

    // OAuth 等新窗口：deferral 挂起直到我们自建弹窗完成，期间暂停自动收起。
    let rc_nw = rc.clone();
    let mut token = EventRegistrationToken::default();
    let nw_handler = NewWindowRequestedEventHandler::create(Box::new(
        move |_sender, args: Option<ICoreWebView2NewWindowRequestedEventArgs>| {
            if let Some(args) = args {
                handle_new_window(&rc_nw, args);
            }
            Ok(())
        },
    ));
    if unsafe { webview.add_NewWindowRequested(&nw_handler, &mut token) }.is_err() {
        crate::trace("WebView2: add_NewWindowRequested 注册失败");
    }

    // 快捷键兜底：Tab/Esc 交给主状态处理；Ctrl+±/0 按 5% 缩放；Alt+Left/Right 与鼠标/键盘前进后退键直接导航。
    let ctrl_hwnd = rc.borrow().controller_hwnd;
    let accel_webview = webview.clone();
    let rc_accel = rc.clone();
    let url_accel = site_url.to_string();
    let mut token2 = EventRegistrationToken::default();
    let accel_handler = AcceleratorKeyPressedEventHandler::create(Box::new(
        move |_sender, args: Option<ICoreWebView2AcceleratorKeyPressedEventArgs>| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind: COREWEBVIEW2_KEY_EVENT_KIND = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            if unsafe { args.KeyEventKind(&mut kind) }.is_err() {
                return Ok(());
            }
            let mut vk = 0u32;
            if unsafe { args.VirtualKey(&mut vk) }.is_err() {
                return Ok(());
            }
            let modifier_mask =
                |vk_code: i32| -> bool { unsafe { (GetAsyncKeyState(vk_code) as u16 & 0x8000) != 0 } };
            // 只处理 KEY_DOWN / SYSTEM_KEY_DOWN：避免一次按键转发两次（短按变成连切两站）。
            if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                let ctrl = modifier_mask(VK_CONTROL as i32);
                let alt = modifier_mask(VK_MENU as i32);
                let shift = modifier_mask(VK_SHIFT as i32);
                let win = modifier_mask(VK_LWIN as i32) || modifier_mask(VK_RWIN as i32);
                if ctrl && !alt && !win {
                    if vk == 0xBB || vk == 0x6B {
                        step_session_zoom(&rc_accel, &url_accel, 5);
                        unsafe {
                            let _ = args.SetHandled(WinBool(1));
                        }
                        return Ok(());
                    } else if vk == 0xBD || vk == 0x6D {
                        step_session_zoom(&rc_accel, &url_accel, -5);
                        unsafe {
                            let _ = args.SetHandled(WinBool(1));
                        }
                        return Ok(());
                    } else if !shift && (vk == 0x30 || vk == 0x60) {
                        apply_session_zoom(&rc_accel, &url_accel, 100);
                        unsafe {
                            let _ = args.SetHandled(WinBool(1));
                        }
                        return Ok(());
                    }
                }
                if vk == VK_TAB as u32 || vk == VK_ESCAPE as u32 {
                    if modifier_mask(VK_CONTROL as i32)
                        || modifier_mask(VK_MENU as i32)
                        || modifier_mask(VK_SHIFT as i32)
                        || modifier_mask(VK_LWIN as i32)
                        || modifier_mask(VK_RWIN as i32)
                    {
                        return Ok(());
                    }
                    if vk == VK_TAB as u32
                        && !rc_accel.try_borrow().is_ok_and(|c| c.sessions.len() > 1)
                    {
                        return Ok(());
                    }
                    let msg = if vk == VK_TAB as u32 {
                        WM_APP_HOST_TAB
                    } else {
                        WM_APP_HOST_ESC
                    };
                    unsafe {
                        let _ = args.SetHandled(WinBool(1));
                        PostMessageW(ctrl_hwnd, msg, 0, 0);
                    }
                } else if vk == 0xA6 || vk == 0xA7 {
                    let mut can = WinBool(0);
                    unsafe {
                        if vk == 0xA6 {
                            if accel_webview.CanGoBack(&mut can).is_ok() && can.as_bool() {
                                let _ = accel_webview.GoBack();
                                let _ = args.SetHandled(WinBool(1));
                            }
                        } else if accel_webview.CanGoForward(&mut can).is_ok() && can.as_bool() {
                            let _ = accel_webview.GoForward();
                            let _ = args.SetHandled(WinBool(1));
                        }
                    }
                }
            } else if kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                && (vk == VK_LEFT as u32 || vk == VK_RIGHT as u32)
                && modifier_mask(VK_MENU as i32)
                && !modifier_mask(VK_CONTROL as i32)
                && !modifier_mask(VK_SHIFT as i32)
                && !modifier_mask(VK_LWIN as i32)
                && !modifier_mask(VK_RWIN as i32)
            {
                let mut can = WinBool(0);
                unsafe {
                    if vk == VK_LEFT as u32 {
                        if accel_webview.CanGoBack(&mut can).is_ok() && can.as_bool() {
                            let _ = accel_webview.GoBack();
                            let _ = args.SetHandled(WinBool(1));
                        }
                    } else if accel_webview.CanGoForward(&mut can).is_ok() && can.as_bool() {
                        let _ = accel_webview.GoForward();
                        let _ = args.SetHandled(WinBool(1));
                    }
                }
            }
            Ok(())
        },
    ));
    if unsafe { controller.add_AcceleratorKeyPressed(&accel_handler, &mut token2) }.is_err() {
        crate::trace("WebView2: add_AcceleratorKeyPressed 注册失败");
    }

    // 注入 Ctrl+滚轮 5% 步进缩放拦截脚本（禁用 WebView2 固定档位缩放后接管）。
    {
        let zoom_js = HSTRING::from(ZOOM_WHEEL_SCRIPT);
        let zoom_js_handler =
            AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_hr, _id| {
                Ok(())
            }));
        let _ = unsafe {
            webview.AddScriptToExecuteOnDocumentCreated(PCWSTR(zoom_js.as_ptr()), &zoom_js_handler)
        };
    }

    // 用户脚本：只注入 @match 命中当前站点 URL 的脚本，必须在 Navigate 之前注册，
    // 从而等价于 Tampermonkey 的 @run-at document-start（OAuth 弹窗不走这里）。
    let scripts: Vec<UserScript> = {
        let core = rc.borrow();
        core.user_scripts
            .iter()
            .filter(|script| script.matches_url(site_url))
            .cloned()
            .collect()
    };
    for script in &scripts {
        crate::trace(&format!(
            "UserScript: 注入 {} → {site_url}",
            script.file_name
        ));
        let file = script.file_name.clone();
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
            move |hr: windows::core::Result<()>, id: String| -> windows::core::Result<()> {
                match hr {
                    Ok(()) => crate::trace(&format!("UserScript: 已注入 {file} (id={id})")),
                    Err(err) => crate::trace(&format!(
                        "UserScript: 注入失败 {file}: 0x{:08X} {}",
                        err.code().0 as u32,
                        err.message()
                    )),
                }
                Ok(())
            },
        ));
        let js = HSTRING::from(script.wrapped_js.as_str());
        if let Err(err) =
            unsafe { webview.AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), &handler) }
        {
            crate::trace(&format!(
                "UserScript: AddScriptToExecuteOnDocumentCreated 调用失败 {}: {err:?}",
                script.file_name
            ));
        }
    }

    // 油猴脚本菜单：页面导航时清空旧页面的菜单，脚本通过 WebMessage 上报注册表。
    let rc_nav = rc.clone();
    let nav_url = site_url.to_string();
    let mut nav_token = EventRegistrationToken::default();
    let nav_handler = NavigationStartingEventHandler::create(Box::new(
        move |_sender, _args: Option<ICoreWebView2NavigationStartingEventArgs>| {
            if let Ok(mut core) = rc_nav.try_borrow_mut() {
                if let Some(session) = core.sessions.iter_mut().find(|s| s.url == nav_url) {
                    session.nav_completed = false;
                    session.loading = true;
                    session.script_menus.clear();
                }
            }
            unsafe {
                PostMessageW(ctrl_hwnd, WM_APP_HOST_LOADING, 0, 0);
            }
            Ok(())
        },
    ));
    if unsafe { webview.add_NavigationStarting(&nav_handler, &mut nav_token) }.is_err() {
        crate::trace("WebView2: add_NavigationStarting 注册失败");
    }

    let custom_favicon_dest = if crate::tab_switcher::site_icon(&SiteEntry {
        name: String::new(),
        url: site_url.to_string(),
        hotkey: None,
        auto_focus: true,
    }) == crate::tab_switcher::SiteIcon::Initial
    {
        crate::tab_switcher::favicon_cache_path(site_url)
    } else {
        None
    };

    let rc_msg = rc.clone();
    let msg_url = site_url.to_string();
    let msg_favicon_dest = custom_favicon_dest.clone();
    let mut msg_token = EventRegistrationToken::default();
    let msg_handler = WebMessageReceivedEventHandler::create(Box::new(
        move |_sender, args: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut raw = PWSTR::null();
            if unsafe { args.TryGetWebMessageAsString(&mut raw) }.is_err() {
                return Ok(());
            }
            let text = unsafe { take_pwstr(raw) };
            if text == "TP_ZOOM\t5" {
                step_session_zoom(&rc_msg, &msg_url, 5);
                return Ok(());
            } else if text == "TP_ZOOM\t-5" {
                step_session_zoom(&rc_msg, &msg_url, -5);
                return Ok(());
            }
            if let Some(payload) = text.strip_prefix("TP_GM_MENUS") {
                let mut items = Vec::new();
                for line in payload.lines() {
                    let mut parts = line.splitn(3, '\t');
                    let (Some(id), Some(script), Some(caption)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    let Ok(id) = id.parse::<u32>() else {
                        continue;
                    };
                    let caption = caption.trim();
                    if caption.is_empty() {
                        continue;
                    }
                    items.push(ScriptMenuItem {
                        id,
                        script: script.trim().to_string(),
                        caption: caption.to_string(),
                    });
                    if items.len() >= 64 {
                        break;
                    }
                }
                if let Ok(mut core) = rc_msg.try_borrow_mut() {
                    if let Some(session) = core.sessions.iter_mut().find(|s| s.url == msg_url) {
                        session.script_menus = items;
                    }
                }
            }
            if let Some(dest_path) = &msg_favicon_dest {
                if let Some(b64) = text.strip_prefix("TP_FAVICON_PNG\t") {
                    if let Some(bytes) = decode_base64(b64) {
                        if save_favicon_bytes(&bytes, dest_path, false) {
                            unsafe {
                                PostMessageW(ctrl_hwnd, WM_APP_HOST_FAVICON, 0, 0);
                            }
                        }
                    }
                } else if let Some(payload) = text.strip_prefix("TP_FAVICON_URLS\t") {
                    if existing_favicon_width(dest_path) < 64 {
                        let urls: Vec<String> = payload
                            .split('\t')
                            .filter(|url| url.starts_with("https://"))
                            .take(3)
                            .map(str::to_string)
                            .collect();
                        if !urls.is_empty() {
                            let dest = dest_path.clone();
                            let notify_hwnd = ctrl_hwnd as isize;
                            let _ = std::thread::spawn(move || {
                                for url in urls {
                                    let Some(body) = fetch_https_favicon(&url) else {
                                        continue;
                                    };
                                    let Some((width, _)) = png_dimensions(&body) else {
                                        continue;
                                    };
                                    if width >= 32
                                        && save_favicon_bytes(&body, &dest, false)
                                    {
                                        unsafe {
                                            PostMessageW(
                                                notify_hwnd as HWND,
                                                WM_APP_HOST_FAVICON,
                                                0,
                                                0,
                                            );
                                        }
                                        break;
                                    }
                                }
                            });
                        }
                    }
                }
            }
            if let Some(status) = text.strip_prefix("TP_TEXT_RESULT\t") {
                if status == "ok" {
                    if let Ok(mut core) = rc_msg.try_borrow_mut() {
                        core.pending_fallback_text = None;
                    }
                } else {
                    let pending = rc_msg
                        .try_borrow_mut()
                        .ok()
                        .and_then(|mut core| core.pending_fallback_text.take());
                    if let Some(pending) = pending {
                        crate::selection::write_text_to_clipboard(&pending);
                        unsafe {
                            PostMessageW(ctrl_hwnd, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
                        }
                    }
                }
            }
            if let Some(status) = text.strip_prefix("TP_SHOT_RESULT\t") {
                if status == "ok" {
                    if let Ok(mut core) = rc_msg.try_borrow_mut() {
                        core.pending_fallback_dib = None;
                    }
                } else if status == "fallback" {
                    let dib = rc_msg
                        .try_borrow_mut()
                        .ok()
                        .and_then(|mut core| core.pending_fallback_dib.take());
                    if let Some(dib) = dib {
                        crate::screenshot::write_dib_to_clipboard(&dib);
                        unsafe {
                            PostMessageW(ctrl_hwnd, WM_APP_HOST_SCREENSHOT_FALLBACK, 0, 0);
                        }
                    }
                }
            }
            Ok(())
        },
    ));
    if unsafe { webview.add_WebMessageReceived(&msg_handler, &mut msg_token) }.is_err() {
        crate::trace("WebView2: add_WebMessageReceived 注册失败");
    }

    let rc_nav_done = rc.clone();
    let nav_done_url = site_url.to_string();
    let mut nav_done_general_token = EventRegistrationToken::default();
    let nav_done_general_handler = NavigationCompletedEventHandler::create(Box::new(
        move |_sender, args: Option<ICoreWebView2NavigationCompletedEventArgs>| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut success = WinBool(0);
            let ok = unsafe { args.IsSuccess(&mut success) }.is_ok() && success.0 != 0;
            let actions = rc_nav_done
                .try_borrow_mut()
                .ok()
                .map(|mut core| core.handle_navigation_completed(&nav_done_url, ok))
                .unwrap_or_default();
            for action in actions {
                match action {
                    NavScreenshotAction::Inject { webview, script } => {
                        let js = HSTRING::from(script);
                        unsafe {
                            let _ = webview.ExecuteScript(
                                PCWSTR(js.as_ptr()),
                                None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                            );
                        }
                    }
                    NavScreenshotAction::Fallback(dib) => {
                        crate::screenshot::write_dib_to_clipboard(&dib);
                        unsafe {
                            PostMessageW(ctrl_hwnd, WM_APP_HOST_SCREENSHOT_FALLBACK, 0, 0);
                        }
                    }
                    NavScreenshotAction::InjectText {
                        webview,
                        script,
                        text,
                    } => {
                        let js = HSTRING::from(script);
                        if unsafe {
                            webview.ExecuteScript(
                                PCWSTR(js.as_ptr()),
                                None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                            )
                        }
                        .is_err()
                        {
                            if let Ok(mut core) = rc_nav_done.try_borrow_mut() {
                                core.pending_fallback_text = None;
                            }
                            crate::selection::write_text_to_clipboard(&text);
                            unsafe {
                                PostMessageW(ctrl_hwnd, WM_APP_HOST_TEXT_FALLBACK, 0, 0);
                            }
                        }
                    }
                }
            }
            Ok(())
        },
    ));
    if unsafe { webview.add_NavigationCompleted(&nav_done_general_handler, &mut nav_done_general_token) }
        .is_err()
    {
        crate::trace("WebView2: add_NavigationCompleted 注册失败");
    }

    // 自定义站点：优先抓高清 Favicon，并保留 WebView2 原生 Favicon 作为兜底与防降级缓存。
    if let Some(dest_path) = custom_favicon_dest {
        let mut nav_done_token = EventRegistrationToken::default();
        let nav_done_handler = NavigationCompletedEventHandler::create(Box::new(
            move |sender: Option<ICoreWebView2>,
                  args: Option<ICoreWebView2NavigationCompletedEventArgs>|
                  -> windows::core::Result<()> {
                let (Some(sender), Some(args)) = (sender, args) else {
                    return Ok(());
                };
                let mut success = WinBool(0);
                if unsafe { args.IsSuccess(&mut success) }.is_ok() && success.0 != 0 {
                    let js = wide(FETCH_HIRES_FAVICON_JS);
                    unsafe {
                        let _ = sender.ExecuteScript(
                            PCWSTR(js.as_ptr()),
                            None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                        );
                    }
                }
                Ok(())
            },
        ));
        if unsafe { webview.add_NavigationCompleted(&nav_done_handler, &mut nav_done_token) }.is_err() {
            crate::trace("WebView2: add_NavigationCompleted 注册失败");
        }

        if let Ok(core15) = webview.cast::<ICoreWebView2_15>() {
            let dest_for_event = dest_path.clone();
            let fav_handler = FaviconChangedEventHandler::create(Box::new(
                move |sender: Option<ICoreWebView2>,
                      _args: Option<windows::core::IUnknown>|
                      -> windows::core::Result<()> {
                    if let Some(sender) = sender {
                        if let Ok(core15) = sender.cast::<ICoreWebView2_15>() {
                            let dest = dest_for_event.clone();
                            let done_handler = GetFaviconCompletedHandler::create(Box::new(
                                move |hr: windows::core::Result<()>,
                                      stream: Option<IStream>|
                                      -> windows::core::Result<()> {
                                    if hr.is_ok() {
                                        if let Some(stream) = stream {
                                            if save_favicon_png(stream, &dest) {
                                                unsafe {
                                                    PostMessageW(
                                                        ctrl_hwnd,
                                                        WM_APP_HOST_FAVICON,
                                                        0,
                                                        0,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    Ok(())
                                },
                            ));
                            unsafe {
                                let _ = core15.GetFavicon(
                                    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                                    &done_handler,
                                );
                            }
                        }
                    }
                    Ok(())
                },
            ));
            let mut fav_token = EventRegistrationToken::default();
            if unsafe { core15.add_FaviconChanged(&fav_handler, &mut fav_token) }.is_err() {
                crate::trace("WebView2: add_FaviconChanged 注册失败");
            }
        }
    }
}

fn handle_new_window(rc: &Rc<RefCell<HostCore>>, args: ICoreWebView2NewWindowRequestedEventArgs) {
    let deferral = match unsafe { args.GetDeferral() } {
        Ok(d) => d,
        Err(_) => return,
    };
    let uri = unsafe {
        let mut raw = PWSTR::null();
        if args.Uri(&mut raw).is_ok() {
            take_pwstr(raw)
        } else {
            String::new()
        }
    };
    let trimmed_uri = uri.trim();
    let uri_bytes = trimmed_uri.as_bytes();
    let is_http = (uri_bytes.len() > 7 && uri_bytes[..7].eq_ignore_ascii_case(b"http://"))
        || (uri_bytes.len() > 8 && uri_bytes[..8].eq_ignore_ascii_case(b"https://"));
    let ctrl_held = unsafe { (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 };
    let is_sized_popup = unsafe {
        args.WindowFeatures().ok().is_some_and(|f| {
            let mut has_size = WinBool(0);
            f.HasSize(&mut has_size).is_ok() && has_size.as_bool()
        })
    };
    let mode = match rc.try_borrow() {
        Ok(core) => core.external_link_mode,
        Err(_) => ExternalLinkMode::Popup,
    };
    let open_in_browser =
        is_http && (ctrl_held || (mode == ExternalLinkMode::Browser && !is_sized_popup));
    if open_in_browser {
        let open_w = wide("open");
        let uri_w = wide(trimmed_uri);
        unsafe {
            let _ = args.SetHandled(WinBool(1));
            ShellExecuteW(
                std::ptr::null_mut(),
                open_w.as_ptr(),
                uri_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
        crate::trace(&format!("WebView2: 默认浏览器打开外链 -> {trimmed_uri}"));
        let _ = unsafe { deferral.Complete() };
        return;
    }
    let (env, panel_hwnd, theme, allow) = match rc.try_borrow() {
        Ok(core) => (
            core.env.clone(),
            core.panel_hwnd,
            core.theme,
            core.popups.len() < MAX_POPUPS,
        ),
        Err(_) => (None, std::ptr::null_mut(), Theme::Light, false),
    };
    if !allow {
        unsafe {
            let _ = args.SetHandled(WinBool(1));
            let _ = deferral.Complete();
        }
        return;
    }
    let Some(env) = env else {
        let _ = unsafe { deferral.Complete() };
        return;
    };
    let Some(popup_hwnd) = create_popup_window(panel_hwnd, &uri, rc, theme) else {
        let _ = unsafe { deferral.Complete() };
        return;
    };
    with_popup_entry(rc, popup_hwnd, |core| {
        core.popups.push(PopupEntry {
            hwnd: popup_hwnd,
            controller: None,
            webview: None,
        });
    });

    let rc_cb = rc.clone();
    let deferral_cb = deferral.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |hr: windows::core::Result<()>,
              controller: Option<ICoreWebView2Controller>|
              -> windows::core::Result<()> {
            let mut delivered = false;
            if let (true, Some(controller)) = (hr.is_ok(), controller) {
                if unsafe { IsWindow(popup_hwnd) } == 0 {
                    let _ = unsafe { controller.Close() };
                } else if let Ok(webview) = unsafe { controller.CoreWebView2() } {
                    let bounds = client_rect(popup_hwnd);
                    unsafe {
                        let _ = controller.SetBounds(WinRect {
                            left: 0,
                            top: 0,
                            right: bounds.0,
                            bottom: bounds.1,
                        });
                        let _ = controller.SetIsVisible(WinBool(1));
                    }
                    // 弹窗也套用主题/UA/背景色（与主站点同一份逻辑）。
                    let (theme, ua) = rc_cb
                        .try_borrow()
                        .map(|c| (c.theme, c.ua.clone()))
                        .unwrap_or((Theme::Light, String::new()));
                    apply_page_appearance(&controller, &webview, theme, &ua);
                    // 页面自己发起关闭（window.close）时销毁弹窗；计数与 controller 清理
                    // 统一在 popup_wnd_proc 的 WM_DESTROY 里做一次，这里不重复递减。
                    let popup_isize = popup_hwnd as isize;
                    let mut close_token = EventRegistrationToken::default();
                    let close_handler = WindowCloseRequestedEventHandler::create(Box::new(
                        move |_sender, _args| {
                            let h = popup_isize as HWND;
                            unsafe {
                                if IsWindow(h) != 0 {
                                    DestroyWindow(h);
                                }
                            }
                            Ok(())
                        },
                    ));
                    if unsafe { webview.add_WindowCloseRequested(&close_handler, &mut close_token) }
                        .is_err()
                    {
                        crate::trace("WebView2: 弹窗 add_WindowCloseRequested 注册失败");
                    }
                    let mut stored = false;
                    if let Ok(mut core) = rc_cb.try_borrow_mut() {
                        for p in core.popups.iter_mut().filter(|p| p.hwnd == popup_hwnd) {
                            p.controller = Some(controller.clone());
                            p.webview = Some(webview.clone());
                            stored = true;
                        }
                    }
                    if !stored {
                        let _ = unsafe { controller.Close() };
                    } else if unsafe { args.SetNewWindow(&webview) }.is_ok() {
                        if let Err(err) =
                            unsafe { args.SetHandled(windows::Win32::Foundation::BOOL(1)) }
                        {
                            crate::trace(&format!("WebView2: 弹窗 SetHandled 失败: {err:?}"));
                        }
                        delivered = true;
                    }
                } else {
                    let _ = unsafe { controller.Close() };
                }
            }
            if !delivered {
                crate::trace("WebView2: OAuth 弹窗 controller 创建失败，回退默认行为");
                unsafe {
                    let _ = args.SetHandled(WinBool(0));
                    if IsWindow(popup_hwnd) != 0 {
                        DestroyWindow(popup_hwnd);
                    }
                }
            }
            let _ = unsafe { deferral_cb.Complete() };
            Ok(())
        },
    ));
    if let Err(err) = unsafe { env.CreateCoreWebView2Controller(WinHWND(popup_hwnd), &handler) } {
        crate::trace(&format!(
            "WebView2: 弹窗 CreateCoreWebView2Controller 失败: {err:?}"
        ));
        unsafe {
            let _ = deferral.Complete();
            if IsWindow(popup_hwnd) != 0 {
                DestroyWindow(popup_hwnd);
            }
        }
    }
}

fn with_popup_entry(rc: &Rc<RefCell<HostCore>>, _hwnd: HWND, f: impl FnOnce(&mut HostCore)) {
    if let Ok(mut core) = rc.try_borrow_mut() {
        f(&mut core);
    }
}

fn client_rect(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rc) != 0 {
            ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1))
        } else {
            (960, 700)
        }
    }
}

fn create_popup_window(
    owner: HWND,
    uri: &str,
    rc: &Rc<RefCell<HostCore>>,
    theme: Theme,
) -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("TopPeekWebPopup");
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(popup_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.lpszClassName = class.as_ptr();
        RegisterClassExW(&wc);

        // 以面板为中心摆一个常规可缩放窗口。
        let mut panel_rc: RECT = std::mem::zeroed();
        if GetWindowRect(owner, &mut panel_rc) == 0 {
            panel_rc = RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 800,
            };
        }
        let w = 1000.min((panel_rc.right - panel_rc.left).max(640));
        let h = 720.min((panel_rc.bottom - panel_rc.top).max(480));
        let x = panel_rc.left + ((panel_rc.right - panel_rc.left) - w) / 2;
        let y = panel_rc.top + 48;

        let leaked = Rc::into_raw(rc.clone());
        let title = wide(if uri.is_empty() { "TopPeek" } else { uri });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN | WS_VISIBLE,
            x,
            y,
            w,
            h,
            owner,
            std::ptr::null_mut(),
            hinst,
            leaked as *mut c_void,
        );
        if hwnd.is_null() {
            drop(Rc::from_raw(leaked));
            return None;
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        apply_dwm_attrs(hwnd, theme);
        SetForegroundWindow(hwnd);
        Some(hwnd)
    }
}

/// 从弹窗记录中取走匹配项（返回后由调用方关闭 controller）。
fn take_popup(rc_ptr: *const RefCell<HostCore>, hwnd: HWND) -> Option<PopupEntry> {
    if rc_ptr.is_null() {
        return None;
    }
    let rc = unsafe { &*rc_ptr };
    match rc.try_borrow_mut() {
        Ok(mut core) => core
            .popups
            .iter()
            .position(|p| p.hwnd == hwnd)
            .map(|pos| core.popups.remove(pos)),
        Err(_) => None,
    }
}

unsafe fn popup_refresh_bounds(rc_ptr: *const RefCell<HostCore>, hwnd: HWND) {
    if rc_ptr.is_null() {
        return;
    }
    let controller = {
        let rc = &*rc_ptr;
        match rc.try_borrow() {
            Ok(core) => core
                .popups
                .iter()
                .find(|p| p.hwnd == hwnd)
                .and_then(|p| p.controller.clone()),
            Err(_) => None,
        }
    };
    if let Some(controller) = controller {
        let (w, h) = client_rect(hwnd);
        let _ = controller.SetBounds(WinRect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        });
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            0
        }
        WM_SIZE => {
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            popup_refresh_bounds(rc_ptr, hwnd);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            if let Some(entry) = take_popup(rc_ptr, hwnd) {
                if let Some(controller) = entry.controller {
                    let _ = controller.Close();
                }
            }
            0
        }
        WM_XBUTTONUP => {
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            if !rc_ptr.is_null() {
                let webview = (&*rc_ptr).try_borrow().ok().and_then(|core| {
                    core.popups
                        .iter()
                        .find(|p| p.hwnd == hwnd)
                        .and_then(|p| p.webview.clone())
                });
                if let Some(webview) = webview {
                    let button = ((wparam >> 16) & 0xFFFF) as u32;
                    let mut can = WinBool(0);
                    if button == 1 && webview.CanGoBack(&mut can).is_ok() && can.as_bool() {
                        let _ = webview.GoBack();
                    } else if button == 2
                        && webview.CanGoForward(&mut can).is_ok()
                        && can.as_bool()
                    {
                        let _ = webview.GoForward();
                    }
                }
            }
            0
        }
        WM_NCDESTROY => {
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RefCell<HostCore>;
            if !rc_ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Rc::from_raw(rc_ptr));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn panel_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            0
        }
        WM_ERASEBKGND => {
            let hdc = wparam as HDC;
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            let color = if rc_ptr.is_null() {
                LIGHT_BG
            } else {
                (&*rc_ptr)
                    .try_borrow()
                    .map(|c| c.background_color())
                    .unwrap_or(LIGHT_BG)
            };
            let brush: HBRUSH = CreateSolidBrush(color);
            FillRect(hdc, &rc, brush);
            DeleteObject(brush as _);
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            let color = if rc_ptr.is_null() {
                LIGHT_BG
            } else {
                (&*rc_ptr)
                    .try_borrow()
                    .map(|c| c.background_color())
                    .unwrap_or(LIGHT_BG)
            };
            let brush: HBRUSH = CreateSolidBrush(color);
            FillRect(hdc, &ps.rcPaint, brush);
            DeleteObject(brush as _);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CLOSE => {
            // 点击关闭不销毁宿主，只请求收起面板。
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            if !rc_ptr.is_null() {
                let ctrl = (&*rc_ptr)
                    .try_borrow()
                    .map(|c| c.controller_hwnd)
                    .unwrap_or(std::ptr::null_mut());
                if !ctrl.is_null() {
                    PostMessageW(ctrl, crate::tabbar::WM_TAB_HIDE_NOW, 0, 0);
                }
            }
            0
        }
        WM_DISPLAYCHANGE => {
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            if !rc_ptr.is_null() {
                let ctrl = (&*rc_ptr)
                    .try_borrow()
                    .map(|c| c.controller_hwnd)
                    .unwrap_or(std::ptr::null_mut());
                if !ctrl.is_null() {
                    PostMessageW(ctrl, WM_APP_HOST_DPI, 0, 0);
                }
            }
            0
        }
        WM_XBUTTONUP => {
            let rc_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<HostCore>;
            if !rc_ptr.is_null() {
                let webview = (&*rc_ptr).try_borrow().ok().and_then(|core| {
                    core.sessions
                        .get(core.active)
                        .and_then(|s| s.webview.clone())
                });
                if let Some(webview) = webview {
                    let button = ((wparam >> 16) & 0xFFFF) as u32;
                    let mut can = WinBool(0);
                    if button == 1 && webview.CanGoBack(&mut can).is_ok() && can.as_bool() {
                        let _ = webview.GoBack();
                    } else if button == 2
                        && webview.CanGoForward(&mut can).is_ok()
                        && can.as_bool()
                    {
                        let _ = webview.GoForward();
                    }
                }
            }
            0
        }
        WM_NCDESTROY => {
            // GWLP_USERDATA 里只存放 PanelHost 持有的 Rc 的非拥有指针（强引用在 PanelHost 里），
            // 这里不需要也不能 Box::from_raw / Rc::from_raw；只清空槽位，避免后续消息读到失效指针。
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::pending_plan;

    #[test]
    fn active_site_loads_even_when_preload_budget_is_full() {
        // MaxPreloadSites=1，站点 0 已加载；切到第 5 个站点时必须立刻懒加载它（否则白屏）。
        let loaded = vec![true, false, false, false, false, false, false];
        let pending = vec![false; 7];
        assert_eq!(pending_plan(&loaded, &pending, 4, 1), vec![4]);
    }

    #[test]
    fn fresh_start_active_counts_toward_preload_budget() {
        // 首次启动（无任何已加载会话），MaxPreloadSites=2、活动站点 0：总共只应建 2 个 controller。
        let loaded = vec![false; 4];
        let pending = vec![false; 4];
        assert_eq!(pending_plan(&loaded, &pending, 0, 2), vec![0, 1]);
    }

    #[test]
    fn preload_fills_budget_after_counting_loaded_sessions() {
        // 已加载 1 个、限额 2：只再补 1 个，且按配置顺序取第一个未加载站点。
        let loaded = vec![true, false, false, false];
        let pending = vec![false; 4];
        assert_eq!(pending_plan(&loaded, &pending, 0, 2), vec![1]);
    }

    #[test]
    fn unlimited_preload_starts_everything_active_first() {
        let loaded = vec![false; 4];
        let pending = vec![false; 4];
        assert_eq!(pending_plan(&loaded, &pending, 2, 0), vec![2, 0, 1, 3]);
    }
}

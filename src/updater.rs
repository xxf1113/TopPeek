use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    MB_YESNO, SW_SHOWNORMAL,
};

const RELEASE_URL_PREFIX: &str = "https://github.com/xxf1113/TopPeek/";
const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/xxf1113/TopPeek/releases/latest";
const MAX_RESPONSE: usize = 512 * 1024;

static CHECKING: AtomicBool = AtomicBool::new(false);

struct CheckingGuard;

impl Drop for CheckingGuard {
    fn drop(&mut self) {
        CHECKING.store(false, Ordering::Release);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Handle(*mut c_void);

impl Handle {
    fn new(ptr: *mut c_void, context: &str) -> Result<Self, String> {
        if ptr.is_null() {
            Err(format!("{context}：{}", winhttp_error()))
        } else {
            Ok(Self(ptr))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn winhttp_error() -> String {
    format!("WinHTTP 错误 {}", unsafe { GetLastError() })
}

fn check(ok: i32, context: &str) -> Result<(), String> {
    if ok == 0 {
        Err(format!("{context}：{}", winhttp_error()))
    } else {
        Ok(())
    }
}

fn fetch_latest_release() -> Result<(String, String), String> {
    let user_agent = wide(&format!("TopPeek/{}", env!("CARGO_PKG_VERSION")));
    let host = wide(API_HOST);
    let verb = wide("GET");
    let path = wide(API_PATH);
    let headers = wide(&format!(
        "User-Agent: TopPeek/{}\r\nAccept: application/vnd.github+json\r\n",
        env!("CARGO_PKG_VERSION")
    ));
    unsafe {
        let session = Handle::new(
            WinHttpOpen(
                user_agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            "初始化更新检查会话失败",
        )?;
        check(
            WinHttpSetTimeouts(session.0, 5_000, 10_000, 10_000, 15_000),
            "设置更新检查超时失败",
        )?;
        let connection = Handle::new(
            WinHttpConnect(session.0, host.as_ptr(), 443, 0),
            "连接 GitHub API 失败",
        )?;
        let request = Handle::new(
            WinHttpOpenRequest(
                connection.0,
                verb.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ),
            "创建更新检查请求失败",
        )?;
        check(
            WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                null(),
                0,
                0,
                0,
            ),
            "发送更新检查请求失败",
        )?;
        check(
            WinHttpReceiveResponse(request.0, null_mut()),
            "读取 GitHub API 响应失败",
        )?;
        let mut status = 0u32;
        let mut status_len = 4u32;
        check(
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut status_len,
                null_mut(),
            ),
            "读取更新检查 HTTP 状态失败",
        )?;
        if !(200..300).contains(&status) {
            return Err(format!("GitHub API 返回 HTTP {status}"));
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            let mut read = 0u32;
            check(
                WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut read,
                ),
                "读取更新信息失败",
            )?;
            if read == 0 {
                break;
            }
            if data.len() + read as usize > MAX_RESPONSE {
                return Err("更新信息超过大小限制。".into());
            }
            data.extend_from_slice(&buf[..read as usize]);
        }
        let text = String::from_utf8(data)
            .map_err(|_| "GitHub API 响应不是有效的 UTF-8。".to_string())?;
        let tag =
            extract_json_string(&text, "tag_name").ok_or("GitHub API 响应缺少 tag_name。")?;
        let html_url =
            extract_json_string(&text, "html_url").ok_or("GitHub API 响应缺少 html_url。")?;
        if !html_url.starts_with(RELEASE_URL_PREFIX) {
            return Err("更新地址不是受信任的 TopPeek Release 页面。".into());
        }
        Ok((tag, html_url))
    }
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let bytes = json.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = json[from..].find(&needle) {
        let mut i = from + rel + needle.len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            from += rel + needle.len();
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'"' {
            from += rel + needle.len();
            continue;
        }
        i += 1;
        let mut out = String::new();
        let mut chars = json[i..].chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            code = code * 16 + chars.next()?.to_digit(16)?;
                        }
                        out.push(char::from_u32(code)?);
                    }
                    _ => return None,
                },
                other => out.push(other),
            }
        }
        return None;
    }
    None
}

fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let tag = tag.trim();
    let tag = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    let core = tag.split('-').next().unwrap_or(tag);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = match parts.next() {
        Some(part) => part.parse::<u32>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn show_update_message(text: &[u16], flags: u32) {
    let title = wide("TopPeek · 检查更新");
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            flags | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

pub fn check_for_updates_async() {
    if CHECKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("update-check".into())
        .spawn(|| {
            let _guard = CheckingGuard;
            let current = env!("CARGO_PKG_VERSION");
            match fetch_latest_release() {
                Ok((tag, html_url)) => {
                    match (parse_semver(&tag), parse_semver(current)) {
                        (Some(latest), Some(cur)) if latest > cur => {
                            let text = wide(&format!(
                                "发现新版本 {tag}（当前 v{current}），是否打开 GitHub 下载页面？"
                            ));
                            let title = wide("TopPeek · 检查更新");
                            let answer = unsafe {
                                MessageBoxW(
                                    null_mut(),
                                    text.as_ptr(),
                                    title.as_ptr(),
                                    MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
                                )
                            };
                            if answer == IDYES {
                                let op = wide("open");
                                let url = wide(&html_url);
                                unsafe {
                                    ShellExecuteW(
                                        null_mut(),
                                        op.as_ptr(),
                                        url.as_ptr(),
                                        null(),
                                        null(),
                                        SW_SHOWNORMAL,
                                    );
                                }
                            }
                        }
                        (Some(_), Some(_)) => {
                            let text = wide(&format!("当前已是最新版本（v{current}）。"));
                            show_update_message(&text, MB_OK | MB_ICONINFORMATION);
                        }
                        _ => {
                            let text = wide(&format!(
                                "检查更新失败：无法识别版本号（最新：{tag}，当前：v{current}）"
                            ));
                            show_update_message(&text, MB_OK | MB_ICONWARNING);
                        }
                    }
                }
                Err(err) => {
                    let text = wide(&format!("检查更新失败：{err}"));
                    show_update_message(&text, MB_OK | MB_ICONWARNING);
                }
            }
        });
    if let Err(err) = spawned {
        CHECKING.store(false, Ordering::Release);
        crate::trace(&format!("Update: 启动更新检查线程失败：{err}"));
    }
}

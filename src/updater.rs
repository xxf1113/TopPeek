use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDNO, IDYES, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
    MB_TOPMOST, MB_YESNO, MB_YESNOCANCEL, SW_SHOWNORMAL,
};

const RELEASE_URL_PREFIX: &str = "https://github.com/xxf1113/TopPeek/";
const RELEASE_DOWNLOAD_PREFIX: &str = "https://github.com/xxf1113/TopPeek/releases/download/";
const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/xxf1113/TopPeek/releases/latest";
const MAX_RESPONSE: usize = 512 * 1024;
const CHECKSUMS_MAX_BYTES: usize = 64 * 1024;
const INSTALLER_MAX_BYTES: usize = 64 * 1024 * 1024;

static CHECKING: AtomicBool = AtomicBool::new(false);

struct CheckingGuard;

impl Drop for CheckingGuard {
    fn drop(&mut self) {
        CHECKING.store(false, Ordering::Release);
    }
}

struct ReleaseInfo {
    tag: String,
    html_url: String,
    setup_url: Option<String>,
    setup_name: Option<String>,
    checksums_url: Option<String>,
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

fn is_installed_edition() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(".installed").exists()))
        .unwrap_or(false)
}

fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "仅支持 HTTPS 下载地址。".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') => {
            let port = p
                .parse::<u16>()
                .map_err(|_| "下载地址端口无效。".to_string())?;
            (h, port)
        }
        _ => (authority, 443),
    };
    if host.is_empty()
        || port == 0
        || host.contains('@')
        || host.bytes().any(|b| b <= 0x20)
    {
        return Err("下载地址主机名无效。".to_string());
    }
    Ok((host.to_string(), port, path.to_string()))
}

unsafe fn harden_winhttp_request(request: *mut c_void) -> Result<(), String> {
    let redirect_policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
    check(
        WinHttpSetOption(
            request,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&redirect_policy as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        ),
        "设置重定向安全策略失败",
    )?;
    let disable_cookies: u32 = WINHTTP_DISABLE_COOKIES;
    check(
        WinHttpSetOption(
            request,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable_cookies as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        ),
        "禁用 Cookie 失败",
    )?;
    let autologon: u32 = WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH;
    check(
        WinHttpSetOption(
            request,
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            (&autologon as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        ),
        "设置自动认证安全级别失败",
    )?;
    Ok(())
}

unsafe fn open_https_request(url: &str, receive_timeout_ms: i32) -> Result<(Handle, Handle, Handle), String> {
    let (host, port, path) = parse_https_url(url)?;
    let user_agent = wide(&format!("TopPeek/{}", env!("CARGO_PKG_VERSION")));
    let host_w = wide(&host);
    let verb_w = wide("GET");
    let path_w = wide(&path);
    let headers = wide(&format!("User-Agent: TopPeek/{}\r\n", env!("CARGO_PKG_VERSION")));

    let session = Handle::new(
        WinHttpOpen(
            user_agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ),
        "初始化下载会话失败",
    )?;
    check(
        WinHttpSetTimeouts(session.0, 5_000, 10_000, 10_000, receive_timeout_ms),
        "设置下载超时失败",
    )?;
    let connection = Handle::new(
        WinHttpConnect(session.0, host_w.as_ptr(), port, 0),
        "连接下载服务器失败",
    )?;
    let request = Handle::new(
        WinHttpOpenRequest(
            connection.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ),
        "创建下载请求失败",
    )?;
    harden_winhttp_request(request.0)?;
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
        "发送下载请求失败",
    )?;
    check(
        WinHttpReceiveResponse(request.0, null_mut()),
        "接收下载响应失败",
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
        "读取 HTTP 状态失败",
    )?;
    if !(200..300).contains(&status) {
        return Err(format!("下载服务器返回 HTTP {status}"));
    }
    Ok((session, connection, request))
}

fn download_https_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    unsafe {
        let (_session, _conn, request) = open_https_request(url, 60_000)?;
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
                "读取下载内容失败",
            )?;
            if read == 0 {
                break;
            }
            if data.len() + read as usize > max_bytes {
                return Err("下载内容超过大小限制。".into());
            }
            data.extend_from_slice(&buf[..read as usize]);
        }
        Ok(data)
    }
}

fn download_https_to_file(url: &str, dest: &Path, max_bytes: usize) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建临时目录失败：{e}"))?;
    }
    let part = dest.with_file_name(format!(
        "{}.part",
        dest.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("TopPeek-setup")
    ));
    let res = (|| -> Result<(), String> {
        let mut file = File::create(&part).map_err(|e| format!("创建临时文件失败：{e}"))?;
        unsafe {
            let (_session, _conn, request) = open_https_request(url, 60_000)?;
            let mut total = 0usize;
            let mut buf = [0u8; 32 * 1024];
            loop {
                let mut read = 0u32;
                check(
                    WinHttpReadData(
                        request.0,
                        buf.as_mut_ptr().cast(),
                        buf.len() as u32,
                        &mut read,
                    ),
                    "读取安装包数据失败",
                )?;
                if read == 0 {
                    break;
                }
                total += read as usize;
                if total > max_bytes {
                    return Err("安装包超过大小限制。".into());
                }
                file.write_all(&buf[..read as usize])
                    .map_err(|e| format!("写入安装包失败：{e}"))?;
            }
        }
        file.flush().map_err(|e| format!("刷新安装包失败：{e}"))?;
        drop(file);
        if dest.exists() {
            let _ = fs::remove_file(dest);
        }
        fs::rename(&part, dest).map_err(|e| format!("保存安装包失败：{e}"))?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&part);
    }
    res
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let compress = |h: &mut [u32; 8], block: &[u8]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    };

    let mut file = File::open(path).map_err(|e| format!("打开安装包校验失败：{e}"))?;
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut pending = [0u8; 64];
    let mut pending_len = 0usize;
    let mut total_len = 0u64;
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("读取安装包校验失败：{e}"))?;
        if n == 0 {
            break;
        }
        total_len += n as u64;
        let mut slice = &buf[..n];
        if pending_len > 0 {
            let take = (64 - pending_len).min(slice.len());
            pending[pending_len..pending_len + take].copy_from_slice(&slice[..take]);
            pending_len += take;
            slice = &slice[take..];
            if pending_len == 64 {
                compress(&mut h, &pending);
                pending_len = 0;
            }
        }
        while slice.len() >= 64 {
            compress(&mut h, &slice[..64]);
            slice = &slice[64..];
        }
        if !slice.is_empty() {
            pending[..slice.len()].copy_from_slice(slice);
            pending_len = slice.len();
        }
    }
    let bit_len = total_len.wrapping_mul(8);
    pending[pending_len] = 0x80;
    pending_len += 1;
    if pending_len > 56 {
        pending[pending_len..].fill(0);
        compress(&mut h, &pending);
        pending_len = 0;
    }
    pending[pending_len..56].fill(0);
    pending[56..64].copy_from_slice(&bit_len.to_be_bytes());
    compress(&mut h, &pending);
    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{word:08x}");
    }
    Ok(hex)
}

fn is_safe_setup_filename(name: &str) -> bool {
    if !name.ends_with("-setup-x64.exe") || name.len() <= "-setup-x64.exe".len() {
        return false;
    }
    if name.starts_with('.') || name.contains("..") {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn parse_expected_sha256(sums_text: &str, file_name: &str) -> Option<String> {
    let clean = sums_text.strip_prefix('\u{feff}').unwrap_or(sums_text);
    for line in clean.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(raw_name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let name = raw_name.trim_start_matches('*');
        if name.eq_ignore_ascii_case(file_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn extract_release_assets(json: &str) -> (Option<String>, Option<String>, Option<String>) {
    let bytes = json.as_bytes();
    let needle = "\"assets\"";
    let Some(pos) = json.find(needle) else {
        return (None, None, None);
    };
    let mut i = pos + needle.len();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return (None, None, None);
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'[' {
        return (None, None, None);
    }
    i += 1;

    let mut setup_url = None;
    let mut setup_name = None;
    let mut checksums_url = None;
    let mut depth = 0usize;
    let mut obj_start = None;
    let mut in_str = false;
    let mut escape = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    obj_start = Some(i);
                }
                depth += 1;
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    if let Some(start) = obj_start.take() {
                        let obj = &json[start..=i];
                        if let (Some(name), Some(url)) = (
                            extract_json_string(obj, "name"),
                            extract_json_string(obj, "browser_download_url"),
                        ) {
                            if url.starts_with(RELEASE_DOWNLOAD_PREFIX) {
                                if is_safe_setup_filename(&name) {
                                    setup_name = Some(name);
                                    setup_url = Some(url);
                                } else if name == "SHA256SUMS.txt" {
                                    checksums_url = Some(url);
                                }
                            }
                        }
                    }
                }
            }
            b']' if depth == 0 => break,
            _ => {}
        }
        i += 1;
    }
    (setup_url, setup_name, checksums_url)
}

fn fetch_latest_release() -> Result<ReleaseInfo, String> {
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
        harden_winhttp_request(request.0)?;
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
        let (setup_url, setup_name, checksums_url) = extract_release_assets(&text);
        Ok(ReleaseInfo {
            tag,
            html_url,
            setup_url,
            setup_name,
            checksums_url,
        })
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

fn open_shell_target(target: &str) -> Result<(), String> {
    let op = wide("open");
    let t = wide(target);
    let rc = unsafe {
        ShellExecuteW(null_mut(), op.as_ptr(), t.as_ptr(), null(), null(), SW_SHOWNORMAL) as isize
    };
    if rc > 32 {
        Ok(())
    } else {
        Err(format!("无法启动目标（ShellExecuteW 返回 {rc}）。"))
    }
}

fn show_update_message(text: &[u16], flags: u32) -> i32 {
    let title = wide("TopPeek · 检查更新");
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            flags | MB_SETFOREGROUND | MB_TOPMOST,
        )
    }
}

fn download_and_launch_installer(info: &ReleaseInfo, setup_url: &str, setup_name: &str) -> Result<(), String> {
    if !is_safe_setup_filename(setup_name) {
        return Err(format!("安装包文件名不安全：{setup_name}"));
    }
    let sums_url = info
        .checksums_url
        .as_deref()
        .ok_or_else(|| "发布页缺少 SHA256SUMS.txt 校验文件，已中止自动安装。".to_string())?;
    let sums_bytes = download_https_bytes(sums_url, CHECKSUMS_MAX_BYTES)?;
    let sums_text = String::from_utf8(sums_bytes)
        .map_err(|_| "校验文件不是有效的 UTF-8。".to_string())?;
    let expected = parse_expected_sha256(&sums_text, setup_name)
        .ok_or_else(|| format!("SHA256SUMS.txt 中未找到 {setup_name} 的校验记录，已中止自动安装。"))?;

    let dest = std::env::temp_dir().join("TopPeek-update").join(setup_name);
    download_https_to_file(setup_url, &dest, INSTALLER_MAX_BYTES)?;
    let actual = sha256_file_hex(&dest)?;
    if actual != expected {
        let _ = fs::remove_file(&dest);
        return Err(format!("安装包 SHA-256 校验失败。\n预期：{expected}\n实际：{actual}"));
    }
    open_shell_target(&dest.to_string_lossy())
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
                Ok(info) => match (parse_semver(&info.tag), parse_semver(current)) {
                    (Some(latest), Some(cur)) if latest > cur => {
                        if is_installed_edition() {
                            if let (Some(setup_url), Some(setup_name)) =
                                (&info.setup_url, &info.setup_name)
                            {
                                let text = wide(&format!(
                                    "发现新版本 {}（当前 v{current}）。\n\n点击「是」立即下载安装包并运行升级；\n点击「否」打开 GitHub 发布页手动下载。",
                                    info.tag
                                ));
                                let answer =
                                    show_update_message(&text, MB_YESNOCANCEL | MB_ICONINFORMATION);
                                if answer == IDYES {
                                    if let Err(err) = download_and_launch_installer(
                                        &info, setup_url, setup_name,
                                    ) {
                                        let fallback_text = wide(&format!(
                                            "自动下载升级失败：{err}\n\n是否改为在浏览器打开 GitHub 发布页？"
                                        ));
                                        if show_update_message(
                                            &fallback_text,
                                            MB_YESNO | MB_ICONWARNING,
                                        ) == IDYES
                                        {
                                            let _ = open_shell_target(&info.html_url);
                                        }
                                    }
                                } else if answer == IDNO {
                                    let _ = open_shell_target(&info.html_url);
                                }
                                return;
                            }
                        }
                        let text = wide(&format!(
                            "发现新版本 {}（当前 v{current}），是否打开 GitHub 下载页面？",
                            info.tag
                        ));
                        if show_update_message(&text, MB_YESNO | MB_ICONINFORMATION) == IDYES {
                            let _ = open_shell_target(&info.html_url);
                        }
                    }
                    (Some(_), Some(_)) => {
                        let text = wide(&format!("当前已是最新版本（v{current}）。"));
                        show_update_message(&text, MB_OK | MB_ICONINFORMATION);
                    }
                    _ => {
                        let text = wide(&format!(
                            "检查更新失败：无法识别版本号（最新：{}，当前：v{current}）",
                            info.tag
                        ));
                        show_update_message(&text, MB_OK | MB_ICONWARNING);
                    }
                },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        let dir = std::env::temp_dir().join(format!("toppeek-sha256-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let empty = dir.join("empty.bin");
        fs::write(&empty, b"").unwrap();
        assert_eq!(
            sha256_file_hex(&empty).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let abc = dir.join("abc.bin");
        fs::write(&abc, b"abc").unwrap();
        assert_eq!(
            sha256_file_hex(&abc).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_expected_sha256_handles_bom_blank_lines_and_star_prefix() {
        let h = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sums = format!("\u{feff}\n# comment\n\n{h} *TopPeek-v1.7.0-setup-x64.exe\n");
        assert_eq!(
            parse_expected_sha256(&sums, "TopPeek-v1.7.0-setup-x64.exe").as_deref(),
            Some(h)
        );
        assert_eq!(
            parse_expected_sha256(&sums, "toppeek-v1.7.0-setup-x64.exe").as_deref(),
            Some(h)
        );
        assert!(parse_expected_sha256(&sums, "other.exe").is_none());
    }

    #[test]
    fn setup_filename_rejects_traversal_and_unsafe_paths() {
        assert!(is_safe_setup_filename("TopPeek-v1.6.7-setup-x64.exe"));
        assert!(!is_safe_setup_filename("../evil-setup-x64.exe"));
        assert!(!is_safe_setup_filename("..\\evil-setup-x64.exe"));
        assert!(!is_safe_setup_filename("C:\\evil-setup-x64.exe"));
        assert!(!is_safe_setup_filename("\\\\server\\share\\a-setup-x64.exe"));
        assert!(!is_safe_setup_filename(".hidden-setup-x64.exe"));
        assert!(!is_safe_setup_filename("-setup-x64.exe"));
    }

    #[test]
    fn semver_and_release_assets_parsing() {
        assert_eq!(parse_semver("v1.6.7"), Some((1, 6, 7)));
        assert_eq!(parse_semver("1.6"), Some((1, 6, 0)));
        assert_eq!(parse_semver("v1.6.7-rc.1"), Some((1, 6, 7)));
        assert_eq!(parse_semver("1.6.7.1"), None);

        let json = r#"{
          "tag_name": "v1.6.7",
          "html_url": "https://github.com/xxf1113/TopPeek/releases/tag/v1.6.7",
          "assets": [
            {"name": "../bad-setup-x64.exe", "browser_download_url": "https://github.com/xxf1113/TopPeek/releases/download/v1.6.7/bad-setup-x64.exe"},
            {"name": "TopPeek-v1.6.7-setup-x64.exe", "browser_download_url": "https://github.com/xxf1113/TopPeek/releases/download/v1.6.7/TopPeek-v1.6.7-setup-x64.exe"},
            {"name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/xxf1113/TopPeek/releases/download/v1.6.7/SHA256SUMS.txt"}
          ]
        }"#;
        let (setup_url, setup_name, sums_url) = extract_release_assets(json);
        assert_eq!(setup_name.as_deref(), Some("TopPeek-v1.6.7-setup-x64.exe"));
        assert!(setup_url.is_some());
        assert!(sums_url.is_some());
    }
}

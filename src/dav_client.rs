//! 只读 WebDAV 与脚本依赖下载。依赖使用独立、无凭据的 HTTPS 会话。

use crate::tabbar::to_wide;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::BTreeSet;
use std::ffi::c_void;
use std::fmt::Write;
use std::io::{Cursor, Read};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};

const MIB: usize = 1024 * 1024;
const MAX_FILES: usize = 128;
const MAX_SCRIPT: usize = 4 * MIB;
const MAX_TOTAL: usize = 32 * MIB;
pub const CONFIG_BACKUP_DIR: &str = "TopPeek_Backup";
pub const CONFIG_BACKUP_FILE: &str = "TopPeek-config.ini";
const MAX_CONFIG_BYTES: usize = 2 * MIB;
const TOO_LARGE: &str = "数据过大：目录限 2 MiB，ZIP 和脚本总量各限 32 MiB，单脚本限 4 MiB。";
const DAV: &str = "DAV:";
const BAD_URL: &str = "请填写完整的 HTTPS WebDAV 目录地址，不含账号、密码、查询参数或片段。";

struct Folder<'a> {
    host: &'a str,
    port: u16,
    path: String,
}

fn https_parts(url: &str) -> Option<(&str, u16, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") || url.len() > 8192 {
        return None;
    }
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port))
            if !authority.ends_with(']') && port.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (host, port.parse::<u16>().ok()?)
        }
        _ => (authority, 443),
    };
    if host.starts_with('[') {
        host.strip_prefix('[')?
            .strip_suffix(']')?
            .parse::<std::net::Ipv6Addr>()
            .ok()?;
    } else if host.trim_matches('.').is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return None;
    }
    (port != 0).then_some((host, port, path))
}

fn decode_path(path: &str) -> Option<String> {
    if path.len() > 8192 || path.contains(['?', '#']) {
        return None;
    }
    let mut bytes = path.bytes();
    let mut out = Vec::with_capacity(path.len());
    while let Some(mut b) = bytes.next() {
        if b == b'%' {
            let hi = (bytes.next()? as char).to_digit(16)?;
            let lo = (bytes.next()? as char).to_digit(16)?;
            b = (hi * 16 + lo) as u8;
            if b == b'/' {
                return None;
            }
        }
        out.push(b);
    }
    // 可保留字面量百分号，但不能留下可再次解码的转义序列。
    if out
        .windows(3)
        .any(|s| s[0] == b'%' && s[1].is_ascii_hexdigit() && s[2].is_ascii_hexdigit())
    {
        return None;
    }
    let path = String::from_utf8(out).ok()?;
    if path.contains(['\\', ':', '?']) || path.chars().any(char::is_control) {
        return None;
    }
    Some(path)
}

fn encode_path(path: &str) -> String {
    let mut encoded = String::new();
    for b in path.bytes() {
        // RFC 3986 pchar 允许 `@` 直接出现在路径中，兼容 jsDelivr/unpkg 版本化 CDN URL。
        if b.is_ascii_alphanumeric() || b"/-._~@".contains(&b) {
            encoded.push(b as char);
        } else {
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    encoded
}

fn folder(url: &str) -> Result<Folder<'_>, String> {
    let (host, port, path) = https_parts(url).ok_or(BAD_URL)?;
    let mut path = decode_path(path).ok_or(BAD_URL)?;
    if path.contains("//") || path.split('/').any(|s| matches!(s, "." | "..")) {
        return Err(BAD_URL.into());
    }
    if !path.ends_with('/') {
        path.push('/');
    }
    Ok(Folder { host, port, path })
}

pub fn validate_url(url: &str) -> Result<(), String> {
    folder(url).map(|_| ())
}

fn safe_script(name: &str) -> bool {
    if name.starts_with('.')
        || name.trim() != name
        || name.contains(['/', '\\', ':', '?', '<', '>', '"', '|', '*'])
        || name.chars().any(char::is_control)
        || name.encode_utf16().count() > 246
        || !name.to_ascii_lowercase().ends_with(".user.js")
    {
        return false;
    }
    // Windows 设备名即使带扩展名也不能作为普通文件使用。
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
}

fn relative_path(folder: &Folder<'_>, href: &str) -> Option<String> {
    let path = if href.contains("://") {
        let (host, port, path) = https_parts(href)?;
        if !host.eq_ignore_ascii_case(folder.host) || port != folder.port {
            return None;
        }
        path
    } else {
        href
    };
    let decoded = decode_path(path)?;
    if decoded.starts_with('/') {
        if decoded == folder.path.trim_end_matches('/') {
            return Some(String::new());
        }
        return decoded.strip_prefix(&folder.path).map(str::to_owned);
    }
    Some(
        decoded
            .strip_prefix("./")
            .map(str::to_owned)
            .unwrap_or(decoded),
    )
}

fn status(node: Node<'_, '_>) -> Option<u16> {
    let line = node
        .children()
        .find(|n| n.has_tag_name((DAV, "status")))?
        .text()?;
    line.split_ascii_whitespace().nth(1)?.parse().ok()
}

// 篡改猴的 UTC 时间戳为固定宽度，文件名顺序就是备份时间顺序。
fn is_backup(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("backup-chrome-")
        .and_then(|s| s.strip_suffix("Z.zip"))
    else {
        return false;
    };
    let pattern = b"0000-00-00T00-00-00-000";
    stamp.len() == pattern.len()
        && stamp.bytes().zip(pattern).all(|(b, &p)| {
            if p == b'0' {
                b.is_ascii_digit()
            } else {
                b == p
            }
        })
}

#[derive(Debug, Default)]
struct Listing {
    scripts: BTreeSet<String>,
    backup: Option<String>,
}

fn list_scripts(folder: &Folder<'_>, xml: &str) -> Result<Listing, String> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 60_000,
    };
    let doc =
        Document::parse_with_options(xml, options).map_err(|_| "无法解析 WebDAV 目录 XML。")?;
    let root = doc.root_element();
    if !root.has_tag_name((DAV, "multistatus")) {
        return Err("服务器未返回 WebDAV 目录，请检查地址是否为 WebDAV 接口。".into());
    }
    let mut listing = Listing::default();
    for response in root
        .children()
        .filter(|n| n.has_tag_name((DAV, "response")))
    {
        let Some(href) = response
            .children()
            .find(|n| n.has_tag_name((DAV, "href")))
            .and_then(|n| n.text())
        else {
            continue;
        };
        let Some(name) = relative_path(folder, href.trim()) else {
            continue;
        };
        // propstat 按属性分组；有成功组即可，不能因另一组 404 丢掉整项。
        let code = status(response).or_else(|| {
            response
                .children()
                .filter(|n| n.has_tag_name((DAV, "propstat")))
                .filter_map(status)
                .min_by_key(|code| !(200..300).contains(code))
        });
        let Some(code) = code else { continue };
        if !(200..300).contains(&code) {
            if name.is_empty() {
                return Err(http_error(code as u32));
            }
            continue;
        }
        if response
            .descendants()
            .any(|n| n.has_tag_name((DAV, "collection")))
        {
            continue;
        }
        if safe_script(&name) {
            listing.scripts.insert(name);
            if listing.scripts.len() > MAX_FILES {
                return Err(format!(
                    "WebDAV 目录脚本超过 {MAX_FILES} 个，请减少后重试。"
                ));
            }
        } else if is_backup(&name) && listing.backup.as_ref().is_none_or(|old| name > *old) {
            listing.backup = Some(name);
        }
    }
    // 兼容原来的散装脚本目录，不把历史快照和当前脚本混在一起。
    if !listing.scripts.is_empty() {
        listing.backup = None;
    }
    Ok(listing)
}

fn http_error(code: u32) -> String {
    let reason = match code {
        300..=399 => "不跟随重定向，请填写最终的 HTTPS 目录地址",
        401 => "认证失败，请检查账号和应用密码",
        403 => "没有读取权限",
        404 => "未找到目录或脚本，请核对同步路径",
        405 | 501 => "服务器不支持 WebDAV 请求，请检查接口地址",
        429 => "请求过于频繁，请稍后重试",
        _ => "请求失败，请检查服务器状态",
    };
    format!("WebDAV {reason}（HTTP {code}）。")
}

fn network_error() -> String {
    let code = unsafe { GetLastError() };
    let reason = match code {
        ERROR_WINHTTP_TIMEOUT => "请求超时",
        ERROR_WINHTTP_SECURE_FAILURE => "HTTPS 证书或安全连接验证失败",
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "无法解析服务器域名",
        ERROR_WINHTTP_CANNOT_CONNECT | ERROR_WINHTTP_CONNECTION_ERROR => "无法连接服务器或连接中断",
        _ => "网络请求失败",
    };
    format!("{reason}（WinHTTP {code}）。")
}

struct Handle(*mut c_void);

impl Handle {
    fn new(ptr: *mut c_void) -> Result<Self, String> {
        if ptr.is_null() {
            Err(network_error())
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

fn check(ok: i32) -> Result<(), String> {
    if ok == 0 {
        Err(network_error())
    } else {
        Ok(())
    }
}

struct Client<'a> {
    connection: Handle,
    _session: Handle,
    account: Option<(&'a str, &'a str)>,
    deadline: Instant,
}

impl<'a> Client<'a> {
    fn connect(
        host: &str,
        port: u16,
        account: Option<(&'a str, &'a str)>,
        deadline: Instant,
    ) -> Result<Self, String> {
        let session = unsafe {
            Handle::new(WinHttpOpen(
                to_wide("TopPeek").as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?
        };
        let connection = unsafe {
            check(WinHttpSetTimeouts(session.0, 5_000, 10_000, 10_000, 15_000))?;
            Handle::new(WinHttpConnect(session.0, to_wide(host).as_ptr(), port, 0))?
        };
        Ok(Self {
            connection,
            _session: session,
            account,
            deadline,
        })
    }

    fn request(&self, method: &str, path: &str, limit: usize) -> Result<Vec<u8>, String> {
        if Instant::now() >= self.deadline {
            return Err("HTTPS 请求超时。".into());
        }
        let (headers, body) = if method == "PROPFIND" {
            (
                "Depth: 1\r\nContent-Type: application/xml; charset=utf-8\r\n",
                r#"<propfind xmlns="DAV:"><prop><resourcetype/></prop></propfind>"#,
            )
        } else {
            ("", "")
        };
        let mut data = Vec::new();
        unsafe {
            let request = Handle::new(WinHttpOpenRequest(
                self.connection.0,
                to_wide(method).as_ptr(),
                to_wide(path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
            ))?;
            let disable_features = if self.account.is_some() {
                WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES
            } else {
                WINHTTP_DISABLE_COOKIES
            };
            check(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disable_features as *const u32).cast(),
                4,
            ))?;
            if self.account.is_none() {
                let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
                check(WinHttpSetOption(
                    request.0,
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    (&policy as *const u32).cast(),
                    4,
                ))?;
            }
            let autologon = WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH;
            check(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                (&autologon as *const u32).cast(),
                4,
            ))?;
            if let Some((username, password)) = self.account {
                check(WinHttpSetCredentials(
                    request.0,
                    WINHTTP_AUTH_TARGET_SERVER,
                    WINHTTP_AUTH_SCHEME_BASIC,
                    to_wide(username).as_ptr(),
                    to_wide(password).as_ptr(),
                    null_mut(),
                ))?;
            }
            let len = body.len() as u32;
            check(WinHttpSendRequest(
                request.0,
                to_wide(headers).as_ptr(),
                headers.len() as u32,
                if len == 0 {
                    null()
                } else {
                    body.as_ptr().cast()
                },
                len,
                len,
                0,
            ))?;
            check(WinHttpReceiveResponse(request.0, null_mut()))?;
            let mut code = 0u32;
            check(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut code as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ))?;
            if !(200..300).contains(&code) {
                return Err(if self.account.is_some() {
                    http_error(code)
                } else {
                    format!("依赖下载失败（HTTP {code}）。")
                });
            }
            let mut buf = [0u8; 16 * 1024];
            loop {
                if Instant::now() >= self.deadline {
                    return Err("HTTPS 请求超时。".into());
                }
                let mut n = 0;
                check(WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut n,
                ))?;
                if n == 0 {
                    break;
                }
                if data.len() + n as usize > limit {
                    return Err(if self.account.is_some() {
                        TOO_LARGE
                    } else {
                        "依赖文件超过大小限制。"
                    }
                    .into());
                }
                data.extend_from_slice(&buf[..n as usize]);
            }
        }
        Ok(data)
    }
}

pub fn fetch_library(url: &str, limit: usize) -> Result<String, String> {
    let (host, port, path) = https_parts(url).ok_or("依赖必须使用 HTTPS，且地址不能包含账号。")?;
    let path = decode_path(path)
        .filter(|p| !p.is_empty() && !p.split('/').any(|part| matches!(part, "." | "..")))
        .ok_or("依赖地址无效，暂不支持查询参数或片段。")?;
    let client = Client::connect(host, port, None, Instant::now() + Duration::from_secs(20))?;
    let bytes = client.request("GET", &encode_path(&path), limit)?;
    String::from_utf8(bytes).map_err(|_| "依赖文件不是 UTF-8。".into())
}

fn resolve_backup_folder_path(folder_path: &str) -> String {
    let trimmed = folder_path.trim_end_matches('/');
    let segments: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if let Some(last) = segments.last() {
        if last.eq_ignore_ascii_case(CONFIG_BACKUP_DIR) {
            return format!("/{}/", segments.join("/"));
        }
    }
    if segments.len() >= 2 {
        let mut parent = segments[..segments.len() - 1].to_vec();
        parent.push(CONFIG_BACKUP_DIR);
        format!("/{}/", parent.join("/"))
    } else if segments.is_empty() {
        format!("/{CONFIG_BACKUP_DIR}/")
    } else {
        format!("/{}/{CONFIG_BACKUP_DIR}/", segments.join("/"))
    }
}

fn format_remote_url(folder: &Folder<'_>, path: &str) -> String {
    if folder.port == 443 {
        format!("https://{}{}", folder.host, path)
    } else {
        format!("https://{}:{}{}", folder.host, folder.port, path)
    }
}

fn ensure_dir(client: &Client<'_>, dir_path: &str) -> Result<(), String> {
    let encoded = encode_path(dir_path);
    unsafe {
        let request = Handle::new(WinHttpOpenRequest(
            client.connection.0,
            to_wide("MKCOL").as_ptr(),
            to_wide(&encoded).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
        ))?;
        let disable_features = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES;
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable_features as *const u32).cast(),
            4,
        ))?;
        let autologon = WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH;
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            (&autologon as *const u32).cast(),
            4,
        ))?;
        if let Some((username, password)) = client.account {
            check(WinHttpSetCredentials(
                request.0,
                WINHTTP_AUTH_TARGET_SERVER,
                WINHTTP_AUTH_SCHEME_BASIC,
                to_wide(username).as_ptr(),
                to_wide(password).as_ptr(),
                null_mut(),
            ))?;
        }
        check(WinHttpSendRequest(
            request.0,
            null(),
            0,
            null(),
            0,
            0,
            0,
        ))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut code = 0u32;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut code as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ))?;
        if (200..300).contains(&code) || code == 405 {
            return Ok(());
        }
        Err(match code {
            401 | 403 => format!("WebDAV 认证失败或无创建目录权限（HTTP {code}）。"),
            _ => http_error(code),
        })
    }
}

fn put_raw(client: &Client<'_>, path: &str, body: &[u8]) -> Result<(), String> {
    let encoded = encode_path(path);
    let headers = "Content-Type: text/plain; charset=utf-8\r\n";
    unsafe {
        let request = Handle::new(WinHttpOpenRequest(
            client.connection.0,
            to_wide("PUT").as_ptr(),
            to_wide(&encoded).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
        ))?;
        let disable_features = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES;
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable_features as *const u32).cast(),
            4,
        ))?;
        let autologon = WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH;
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            (&autologon as *const u32).cast(),
            4,
        ))?;
        if let Some((username, password)) = client.account {
            check(WinHttpSetCredentials(
                request.0,
                WINHTTP_AUTH_TARGET_SERVER,
                WINHTTP_AUTH_SCHEME_BASIC,
                to_wide(username).as_ptr(),
                to_wide(password).as_ptr(),
                null_mut(),
            ))?;
        }
        let len = body.len() as u32;
        check(WinHttpSendRequest(
            request.0,
            to_wide(headers).as_ptr(),
            headers.len() as u32,
            if len == 0 {
                null()
            } else {
                body.as_ptr().cast()
            },
            len,
            len,
            0,
        ))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut code = 0u32;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut code as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ))?;
        if (200..300).contains(&code) {
            return Ok(());
        }
        Err(match code {
            401 | 403 => format!("WebDAV 认证失败或无写入权限（HTTP {code}）。"),
            _ => http_error(code),
        })
    }
}

fn is_timestamped_config_backup(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("TopPeek-config-")
        .and_then(|s| s.strip_suffix(".ini"))
    else {
        return false;
    };
    let pattern = b"00000000-000000";
    stamp.len() == pattern.len()
        && stamp.bytes().zip(pattern).all(|(b, &p)| {
            if p == b'0' {
                b.is_ascii_digit()
            } else {
                b == p
            }
        })
}

fn find_latest_config_backup_in_xml(dir_folder: &Folder<'_>, xml: &str) -> Option<String> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 60_000,
    };
    let doc = Document::parse_with_options(xml, options).ok()?;
    let root = doc.root_element();
    if !root.has_tag_name((DAV, "multistatus")) {
        return None;
    }
    let mut latest_ts: Option<String> = None;
    let mut has_legacy = false;
    for response in root
        .children()
        .filter(|n| n.has_tag_name((DAV, "response")))
    {
        let Some(href) = response
            .children()
            .find(|n| n.has_tag_name((DAV, "href")))
            .and_then(|n| n.text())
        else {
            continue;
        };
        let Some(name) = relative_path(dir_folder, href.trim()) else {
            continue;
        };
        let code = status(response).or_else(|| {
            response
                .children()
                .filter(|n| n.has_tag_name((DAV, "propstat")))
                .filter_map(status)
                .min_by_key(|code| !(200..300).contains(code))
        });
        if !code.is_some_and(|c| (200..300).contains(&c)) {
            continue;
        }
        if response
            .descendants()
            .any(|n| n.has_tag_name((DAV, "collection")))
        {
            continue;
        }
        if is_timestamped_config_backup(&name) {
            if latest_ts.as_ref().is_none_or(|old| name > *old) {
                latest_ts = Some(name);
            }
        } else if name.eq_ignore_ascii_case(CONFIG_BACKUP_FILE) {
            has_legacy = true;
        }
    }
    latest_ts.or_else(|| has_legacy.then(|| CONFIG_BACKUP_FILE.to_string()))
}

pub fn put_config_backup(
    url: &str,
    username: &str,
    password: &str,
    file_name: &str,
    body: &[u8],
) -> Result<String, String> {
    if body.len() > MAX_CONFIG_BYTES {
        return Err("配置文件超过 2 MiB 大小限制。".into());
    }
    let folder = folder(url)?;
    let client = Client::connect(
        folder.host,
        folder.port,
        Some((username, password)),
        Instant::now() + Duration::from_secs(30),
    )?;
    let primary_dir = resolve_backup_folder_path(&folder.path);
    let fallback_dir = format!("{}{CONFIG_BACKUP_DIR}/", folder.path);
    let target_dir = match ensure_dir(&client, &primary_dir) {
        Ok(()) => primary_dir,
        Err(err)
            if (err.contains("HTTP 403")
                || err.contains("HTTP 404")
                || err.contains("HTTP 409"))
                && primary_dir != fallback_dir =>
        {
            ensure_dir(&client, &fallback_dir)?;
            fallback_dir.clone()
        }
        Err(err) => return Err(err),
    };
    let remote_path = format!("{target_dir}{file_name}");
    if let Err(err) = put_raw(&client, &remote_path, body) {
        if err.contains("HTTP 403") && target_dir != fallback_dir {
            ensure_dir(&client, &fallback_dir)?;
            let fb_path = format!("{fallback_dir}{file_name}");
            put_raw(&client, &fb_path, body)?;
            return Ok(format_remote_url(&folder, &fb_path));
        }
        return Err(err);
    }
    Ok(format_remote_url(&folder, &remote_path))
}

pub fn get_config_backup(
    url: &str,
    username: &str,
    password: &str,
    max_bytes: usize,
) -> Result<(Vec<u8>, String), String> {
    let folder = folder(url)?;
    let client = Client::connect(
        folder.host,
        folder.port,
        Some((username, password)),
        Instant::now() + Duration::from_secs(30),
    )?;
    let primary_dir = resolve_backup_folder_path(&folder.path);
    let fallback_dir = format!("{}{CONFIG_BACKUP_DIR}/", folder.path);
    let mut dir_candidates = vec![primary_dir.clone()];
    if fallback_dir != primary_dir {
        dir_candidates.push(fallback_dir);
    }
    let mut last_err: Option<String> = None;
    for dir_path in dir_candidates {
        let encoded_dir = encode_path(&dir_path);
        let xml_bytes = match client.request("PROPFIND", &encoded_dir, 2 * MIB) {
            Ok(bytes) => bytes,
            Err(err) if err.contains("HTTP 404") || err.contains("HTTP 403") => {
                last_err = Some(err);
                continue;
            }
            Err(err) => return Err(err),
        };
        let Ok(xml) = String::from_utf8(xml_bytes) else {
            continue;
        };
        let dir_folder = Folder {
            host: folder.host,
            port: folder.port,
            path: dir_path.clone(),
        };
        let Some(latest_name) = find_latest_config_backup_in_xml(&dir_folder, &xml) else {
            continue;
        };
        let remote_path = format!("{dir_path}{latest_name}");
        let encoded = encode_path(&remote_path);
        match client.request("GET", &encoded, max_bytes) {
            Ok(bytes) => return Ok((bytes, format_remote_url(&folder, &remote_path))),
            Err(err) if err.contains("HTTP 404") => continue,
            Err(err) => return Err(err),
        }
    }
    if let Some(err) = last_err {
        if err.contains("HTTP 403") {
            return Err(format!(
                "WebDAV 访问 {CONFIG_BACKUP_DIR}/ 被拒绝（{err}），请检查账号目录权限。"
            ));
        }
    }
    Err(format!(
        "WebDAV 上未找到 {CONFIG_BACKUP_DIR}/ 下的配置备份文件。"
    ))
}

#[derive(Default)]
pub struct Download {
    pub backup: Option<String>,
    pub scripts: Vec<(String, String)>,
}

pub fn fetch(
    url: &str,
    username: &str,
    password: &str,
    test_only: bool,
) -> Result<Download, String> {
    let folder = folder(url)?;
    if username.is_empty() || username.contains([':', '\0']) || password.contains('\0') {
        return Err("请检查 WebDAV 账号和密码格式。".into());
    }
    let client = Client::connect(
        folder.host,
        folder.port,
        Some((username, password)),
        Instant::now() + Duration::from_secs(120),
    )?;
    let path = encode_path(&folder.path);
    let xml = client.request("PROPFIND", &path, 2 * MIB)?;
    let xml = std::str::from_utf8(&xml).map_err(|_| "WebDAV 目录不是有效的 UTF-8。")?;
    read_listing(&folder, xml, test_only, |target, limit| {
        client.request("GET", target, limit)
    })
}

fn read_listing(
    folder: &Folder<'_>,
    xml: &str,
    test_only: bool,
    mut get: impl FnMut(&str, usize) -> Result<Vec<u8>, String>,
) -> Result<Download, String> {
    let listing = list_scripts(folder, xml)?;
    let mut download = Download {
        backup: listing.backup,
        ..Download::default()
    };
    if test_only {
        return Ok(download);
    }
    let path = encode_path(&folder.path);
    if let Some(name) = &download.backup {
        let data = get(&format!("{path}{name}"), MAX_TOTAL)?;
        download.scripts = read_backup(data)?;
    } else {
        let mut remaining = MAX_TOTAL;
        for name in listing.scripts {
            let target = format!("{path}{}", encode_path(&name));
            let raw = String::from_utf8(get(&target, remaining.min(MAX_SCRIPT))?)
                .map_err(|_| "WebDAV 脚本不是有效的 UTF-8。")?;
            remaining -= raw.len();
            download.scripts.push((name, raw));
        }
    }
    Ok(download)
}

fn read_backup(data: Vec<u8>) -> Result<Vec<(String, String)>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))
        .map_err(|_| "无法打开最新的篡改猴 ZIP，请检查备份是否完整。")?;
    let mut scripts = Vec::new();
    let mut remaining = MAX_TOTAL;
    for index in 0..archive.len() {
        let entry = archive.by_index_data(index).map_err(|_| "ZIP 目录损坏。")?;
        let path = entry.name().map_err(|_| "ZIP 文件名编码无效。")?;
        // 只取普通文件的安全文件名，不在磁盘上解压目录、设置或脚本存储。
        if !entry.is_file()
            || path.contains(['\\', ':'])
            || path.split('/').any(|s| matches!(s, "" | "." | ".."))
        {
            continue;
        }
        let name = path.rsplit('/').next().unwrap();
        if !safe_script(name) {
            continue;
        }
        if scripts.len() >= MAX_FILES {
            return Err(format!("ZIP 中的脚本超过 {MAX_FILES} 个。"));
        }
        let limit = remaining.min(MAX_SCRIPT);
        if entry.size() > limit as u64 {
            return Err(TOO_LARGE.into());
        }
        let name = name.to_owned();
        let file = archive
            .by_index(index)
            .map_err(|_| "无法读取 ZIP 脚本，请使用未加密的标准 ZIP。")?;
        let mut raw = String::new();
        file.take(limit as u64 + 1)
            .read_to_string(&mut raw)
            .map_err(|_| "ZIP 脚本损坏或不是有效的 UTF-8。")?;
        if raw.len() > limit {
            return Err(TOO_LARGE.into());
        }
        remaining -= raw.len();
        scripts.push((name, raw));
    }
    if scripts.is_empty() {
        return Err("最新的篡改猴 ZIP 中没有可读取的 .user.js 脚本。".into());
    }
    Ok(scripts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dav_hrefs_decode_once_and_deduplicate() {
        let dir = folder("https://DAV.example/a%20b/Tampermonkey/sync").unwrap();
        let xml = r#"<d:multistatus xmlns:d="DAV:">
            <d:response><d:href>https://dav.example:443/a%20b/Tampermonkey/sync/%E7%8C%AB%20%2B.user.js</d:href>
              <d:propstat><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat>
              <d:propstat><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
            <d:response><d:href>/a%20b/Tampermonkey/sync/猫%20+.user.js</d:href><d:status>HTTP/2 200</d:status></d:response>
            <d:response><d:href>./A&amp;B.user.js</d:href><d:status>HTTP/1.1 204 No Content</d:status></d:response>
            <d:response><d:href>abc.user.js</d:href><d:status>HTTP/1.1 200 OK</d:status></d:response>
        </d:multistatus>"#;
        let names: Vec<_> = list_scripts(&dir, xml)
            .unwrap()
            .scripts
            .into_iter()
            .collect();
        assert_eq!(names, ["A&B.user.js", "abc.user.js", "猫 +.user.js"]);
        assert_eq!(encode_path(&names[2]), "%E7%8C%AB%20%2B.user.js");
    }

    #[test]
    fn ignores_foreign_nested_unsafe_and_failed_entries() {
        let dir = folder("https://dav.example/sync/").unwrap();
        let mut xml = String::from(r#"<multistatus xmlns="DAV:">"#);
        for href in [
            "/sync/",
            "https://other.example/sync/a.user.js",
            "https://dav.example:444/sync/a.user.js",
            "//other.example/sync/a.user.js",
            "/sync2/a.user.js",
            "../a.user.js",
            "d/a.user.js",
            "%2e%2e%2fa.user.js",
            "..%5ca.user.js",
            "%252F.user.js",
            "a%00.user.js",
            "%FF.user.js",
            "a.user.js?x=.user.js",
            "a%3Ab.user.js",
            "NUL.user.js",
            "x.meta.json",
        ] {
            write!(
                xml,
                "<response><href>{href}</href><status>HTTP/1.1 200 OK</status></response>"
            )
            .unwrap();
        }
        xml.push_str(r#"<response><href>failed.user.js</href><propstat><status>HTTP/1.1 403 Forbidden</status></propstat></response>
            <response><href>dir.user.js</href><propstat><prop><resourcetype><collection/></resourcetype></prop><status>HTTP/1.1 200 OK</status></propstat></response>
            </multistatus>"#);
        assert!(list_scripts(&dir, &xml).unwrap().scripts.is_empty());
        assert!(list_scripts(&dir, "<html/>").is_err());
        let denied = r#"<multistatus xmlns="DAV:"><response><href>/sync/</href>
            <propstat><status>HTTP/1.1 403 Forbidden</status></propstat></response></multistatus>"#;
        assert!(list_scripts(&dir, denied).unwrap_err().contains("403"));
    }

    #[test]
    fn tampermonkey_listing_downloads_only_script_bodies() {
        let dir = folder("https://dav.example/dav/Tampermonkey/sync").unwrap();
        let xml = r#"<D:multistatus xmlns:D="DAV:">
            <D:response><D:href>/dav/Tampermonkey/sync/01234567-89ab-cdef-0123-456789abcdef.user.js</D:href>
            <D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
            <D:response><D:href>/dav/Tampermonkey/sync/01234567-89ab-cdef-0123-456789abcdef.meta.json</D:href><D:status>HTTP/1.1 200 OK</D:status></D:response>
            <D:response><D:href>/dav/Tampermonkey/sync/backup-chrome-2026-12-19T05-52-38-182Z.zip</D:href><D:status>HTTP/1.1 200 OK</D:status></D:response>
            </D:multistatus>"#;
        assert!(
            read_listing(&dir, xml, true, |_, _| panic!("test must not GET"))
                .unwrap()
                .scripts
                .is_empty()
        );
        let files = read_listing(&dir, xml, false, |target, _| {
            assert_eq!(
                target,
                "/dav/Tampermonkey/sync/01234567-89ab-cdef-0123-456789abcdef.user.js"
            );
            Ok("body".into())
        })
        .unwrap();
        assert_eq!(files.scripts.len(), 1);
        assert_eq!(files.scripts[0].1, "body");
        assert!(read_listing(&dir, xml, false, |_, _| Err("offline".into())).is_err());
    }

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, text) in entries {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file(name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn jianguoyun_uses_only_the_latest_backup_and_reads_its_scripts() {
        let dir = folder("https://dav.jianguoyun.com/dav/Tampermonkey").unwrap();
        let latest = "backup-chrome-2026-12-19T05-52-38-182Z.zip";
        let xml = format!(
            r#"<multistatus xmlns="DAV:">
            <response><href>/dav/Tampermonkey/{latest}</href><propstat><prop><resourcetype/></prop><status>HTTP/1.1 200 OK</status></propstat></response>
            <response><href>backup-chrome-2026-12-16T05-59-22-217Z.zip</href><status>HTTP/1.1 200 OK</status></response>
            <response><href>backup-chrome-2026-12-20T05-52-38-182Z.zip</href><status>HTTP/1.1 403 Forbidden</status></response>
            <response><href>https://other.example/dav/Tampermonkey/backup-chrome-2026-12-21T05-52-38-182Z.zip</href><status>HTTP/1.1 200 OK</status></response>
            <response><href>backup-chrome-latestZ.zip</href><status>HTTP/1.1 200 OK</status></response>
            <response><href>misc.zip</href><status>HTTP/1.1 200 OK</status></response>
            </multistatus>"#
        );
        let probe = read_listing(&dir, &xml, true, |_, _| panic!("probe must not GET")).unwrap();
        assert_eq!(probe.backup.as_deref(), Some(latest));
        let script = "// ==UserScript==\n// @name 示例\n// @match https://example.org/*\n// ==/UserScript==\nconsole.log(1);";
        let mut archive = Some(make_zip(&[
            ("示例.user.js", script),
            ("scripts/other.user.js", script),
            ("示例.options.json", "{}"),
            ("示例.storage.json", "{}"),
            ("../outside.user.js", script),
            ("/root.user.js", script),
            ("folder\\outside.user.js", script),
            ("file:stream.user.js", script),
            ("CON.user.js", script),
            ("other.js", script),
        ]));
        let download = read_listing(&dir, &xml, false, |target, limit| {
            assert_eq!(target, format!("/dav/Tampermonkey/{latest}"));
            assert_eq!(limit, MAX_TOTAL);
            Ok(archive.take().unwrap())
        })
        .unwrap();
        assert_eq!(download.backup.as_deref(), Some(latest));
        assert_eq!(download.scripts.len(), 2);
        assert_eq!(download.scripts[0].0, "示例.user.js");
        assert_eq!(download.scripts[1].0, "other.user.js");
        for (name, raw) in download.scripts {
            let parsed = crate::userscript::parse_userscript(name, &raw).unwrap();
            assert_eq!(parsed.name, "示例");
        }
    }

    #[test]
    fn loose_scripts_take_precedence_over_backups() {
        let dir = folder("https://dav.jianguoyun.com/dav/Tampermonkey").unwrap();
        let xml = r#"<multistatus xmlns="DAV:">
            <response><href>backup-chrome-2026-12-19T05-52-38-182Z.zip</href><status>HTTP/1.1 200 OK</status></response>
            <response><href>loose.user.js</href><status>HTTP/1.1 200 OK</status></response>
            </multistatus>"#;
        let download = read_listing(&dir, xml, false, |target, _| {
            assert_eq!(target, "/dav/Tampermonkey/loose.user.js");
            Ok(b"script".to_vec())
        })
        .unwrap();
        assert_eq!(download.backup, None);
        assert_eq!(
            download.scripts,
            [("loose.user.js".to_owned(), "script".to_owned())]
        );
    }

    #[test]
    fn rejects_invalid_empty_or_oversize_backups() {
        assert!(read_backup(b"not a zip".to_vec()).is_err());
        assert!(read_backup(make_zip(&[("settings.json", "{}")])).is_err());
        let oversized = "a".repeat(MAX_SCRIPT + 1);
        let compressed = make_zip(&[("big.user.js", &oversized)]);
        assert!(compressed.len() < MAX_SCRIPT);
        assert_eq!(read_backup(compressed).unwrap_err(), TOO_LARGE);
    }

    #[test]
    fn rejects_ambiguous_urls_before_connecting() {
        for url in [
            "http://dav.example/",
            "https://user@dav.example/",
            "https://dav.example/a?q=1",
            "https://dav.example/#frag",
            "https://dav.example/%2e%2e/a/",
            "https://dav.example/a%2fb/",
        ] {
            assert!(validate_url(url).is_err());
            assert!(fetch_library(url, 1024).is_err());
        }
    }
}

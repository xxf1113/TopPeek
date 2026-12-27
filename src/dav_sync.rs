//! WebDAV 只读同步。网络线程只返回候选脚本，只有设置页确认后才能写入加载目录。
use crate::config::config_path;
use crate::dav_client;
use crate::tabbar::to_wide;
use crate::userscript::{parse_userscript, save_script};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND, HWND, POINT};
use windows_sys::Win32::Security::Credentials::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MessageBoxW, TrackPopupMenu, IDYES,
    MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_YESNO, MF_STRING,
    TPM_RETURNCMD, TPM_RIGHTBUTTON,
};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub url: String,
    pub username: String,
    pub minutes: u32,
}

pub fn script_dir() -> PathBuf {
    config_path().with_file_name("scripts").join("webdav")
}

pub fn backup_config(cfg_path: &Path) -> Result<String, String> {
    let (cfg, password) = read_account()?;
    if cfg.url.trim().is_empty() || password.is_empty() {
        return Err("请先在「脚本同步」页配置并保存 WebDAV 地址、用户名和应用密码。".into());
    }
    let bytes = fs::read(cfg_path).map_err(|e| format!("读取本地配置文件失败：{e}"))?;
    let file_name = format!(
        "TopPeek-config-{}.ini",
        crate::settings_dialog::local_timestamp_compact()
    );
    let remote_url =
        dav_client::put_config_backup(&cfg.url, &cfg.username, &password, &file_name, &bytes)?;
    Ok(format!(
        "已备份配置到 WebDAV：\n{}\n（{} 字节）",
        remote_url,
        bytes.len()
    ))
}

pub fn download_config_backup() -> Result<(String, String), String> {
    let (cfg, password) = read_account()?;
    if cfg.url.trim().is_empty() || password.is_empty() {
        return Err("请先在「脚本同步」页配置并保存 WebDAV 地址、用户名和应用密码。".into());
    }
    let (bytes, remote_url) =
        dav_client::get_config_backup(&cfg.url, &cfg.username, &password, 2 * 1024 * 1024)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| "WebDAV 备份文件不是有效的 UTF-8 文本。".to_string())?;
    Ok((text, remote_url))
}

// 每份便携安装独立保存。地址、账号、间隔和密码同存，避免配置文件被改后向别处发送密码。
fn target() -> Vec<u16> {
    to_wide(&format!("TopPeek:WebDAV:{}", config_path().display()))
}

fn decode(blob: &str) -> Result<(Settings, String), String> {
    let mut fields = blob.splitn(4, '\n');
    let mut next = || fields.next().ok_or("WebDAV 凭据不完整，请重新设置");
    let url = next()?.to_string();
    let username = next()?.to_string();
    let minutes = next()?.parse().map_err(|_| "同步间隔无效")?;
    Ok((
        Settings {
            url,
            username,
            minutes,
        },
        next()?.to_string(),
    ))
}

fn read_account() -> Result<(Settings, String), String> {
    unsafe {
        let mut item = std::ptr::null_mut();
        if CredReadW(target().as_ptr(), CRED_TYPE_GENERIC, 0, &mut item) == 0 {
            return if GetLastError() == ERROR_NOT_FOUND {
                Ok(Default::default())
            } else {
                Err("无法读取 Windows 凭据管理器".into())
            };
        }
        let result = if (*item).CredentialBlobSize == 0 {
            Err("WebDAV 凭据为空，请重新设置".into())
        } else {
            let bytes = std::slice::from_raw_parts(
                (*item).CredentialBlob,
                (*item).CredentialBlobSize as usize,
            );
            std::str::from_utf8(bytes)
                .map_err(|_| "无法读取 WebDAV 设置".to_string())
                .and_then(decode)
        };
        CredFree(item.cast());
        result
    }
}

fn credentials(cfg: &Settings, password: String) -> Result<String, String> {
    dav_client::validate_url(&cfg.url)?;
    if cfg.username.trim().is_empty()
        || cfg.username.contains([':', '\n', '\r', '\0'])
        || cfg.url.contains(['\n', '\r', '\0'])
    {
        return Err("请检查 WebDAV 地址和用户名".into());
    }
    if !password.is_empty() {
        return Ok(password);
    }
    let (saved, secret) = read_account()?;
    if same_source(cfg, &saved) && !secret.is_empty() {
        Ok(secret)
    } else {
        Err(String::from("请输入该地址和账号对应的应用密码"))
    }
}

pub fn save(cfg: Settings, password: String) -> Result<(), String> {
    let mut key = target();
    if cfg.url.is_empty() {
        unsafe {
            if CredDeleteW(key.as_ptr(), CRED_TYPE_GENERIC, 0) == 0
                && GetLastError() != ERROR_NOT_FOUND
            {
                return Err("无法清除 WebDAV 凭据".into());
            }
        }
    } else {
        let secret = credentials(&cfg, password)?;
        let mut blob =
            format!("{}\n{}\n{}\n{}", cfg.url, cfg.username, cfg.minutes, secret).into_bytes();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err("WebDAV 设置过长，无法写入 Windows 凭据管理器".into());
        }
        let mut user = to_wide(&cfg.username);
        let item = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: key.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..unsafe { std::mem::zeroed() }
        };
        if unsafe { CredWriteW(&item, 0) } == 0 {
            return Err("无法保存到 Windows 凭据管理器".into());
        }
    }
    let mut state = STATE.lock().unwrap();
    if cfg.url.is_empty() || state.source.as_ref().is_some_and(|s| !same_source(s, &cfg)) {
        state.changes = Changes::default();
        state.source = None;
        state.notice = None;
        state.message.clear();
    }
    let activate = cfg.minutes > 0 && (state.cfg.minutes == 0 || !same_source(&cfg, &state.cfg));
    state.next = if activate && !cfg.url.is_empty() && !state.busy {
        Some(Instant::now())
    } else {
        next_check(&cfg)
    };
    state.cfg = cfg;
    Ok(())
}

fn same_source(a: &Settings, b: &Settings) -> bool {
    a.url == b.url && a.username == b.username
}

struct Candidate {
    file: String,
    raw: String,
    label: String,
    update: bool,
}

#[derive(Default)]
struct Changes {
    backup: Option<String>,
    total: usize,
    pending: Vec<Candidate>,
    missing: BTreeSet<String>,
    skipped: usize,
}

#[derive(Default)]
struct State {
    cfg: Settings,
    source: Option<Settings>,
    next: Option<Instant>,
    busy: bool,
    message: String,
    notice: Option<String>,
    changes: Changes,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    let mut state = State::default();
    match read_account() {
        Ok((cfg, _)) => {
            if cfg.minutes > 0 && !cfg.url.is_empty() {
                state.next = Some(Instant::now());
            }
            state.cfg = cfg;
        }
        Err(e) => state.message = e,
    }
    Mutex::new(state)
});

pub fn settings() -> Settings {
    STATE.lock().unwrap().cfg.clone()
}

pub fn status() -> String {
    let state = STATE.lock().unwrap();
    if state.message.is_empty() {
        "密码保存在 Windows 凭据管理器，清空地址可移除。".into()
    } else {
        state.message.clone()
    }
}

fn next_check(cfg: &Settings) -> Option<Instant> {
    (cfg.minutes > 0 && !cfg.url.is_empty())
        .then(|| Instant::now() + Duration::from_secs(u64::from(cfg.minutes) * 60))
}

/// 由托盘计时器驱动。请求无论成功与否都按间隔调度，不在连接错误时连续重试。
pub fn tick() -> Option<String> {
    let mut state = STATE.lock().unwrap();
    let notice = state.notice.take();
    if !state.busy && state.next.is_some_and(|t| Instant::now() >= t) {
        let cfg = state.cfg.clone();
        state.next = next_check(&cfg);
        drop(state);
        if let Err(e) = start(cfg, String::new(), false) {
            STATE.lock().unwrap().message = e;
        }
    }
    notice
}

pub fn start(cfg: Settings, password: String, test_only: bool) -> Result<(), String> {
    let password = credentials(&cfg, password)?;
    let mut state = STATE.lock().unwrap();
    if state.busy {
        return Err("正在连接 WebDAV，请稍候".into());
    }
    if !test_only {
        if state
            .source
            .as_ref()
            .is_some_and(|old| !same_source(old, &cfg))
        {
            state.changes = Changes::default();
        }
        state.notice = None;
        state.source = Some(cfg.clone());
        if same_source(&state.cfg, &cfg) {
            state.next = next_check(&state.cfg);
        }
    }
    state.busy = true;
    state.message = if test_only {
        "正在测试连接…"
    } else {
        "正在检查云端脚本…"
    }
    .into();
    let started = std::thread::Builder::new()
        .name("webdav-sync".into())
        .spawn(move || {
            let result = dav_client::fetch(&cfg.url, &cfg.username, &password, test_only).and_then(
                |download| {
                    let mut changes = if test_only {
                        Changes::default()
                    } else {
                        compare(&script_dir(), download.scripts)?
                    };
                    changes.backup = download.backup;
                    Ok(changes)
                },
            );
            let mut state = STATE.lock().unwrap();
            state.busy = false;
            if !test_only && !state.source.as_ref().is_some_and(|s| same_source(s, &cfg)) {
                return;
            }
            state.message = match result {
                Err(e) => e,
                Ok(changes) if test_only => match changes.backup {
                    Some(name) => format!("连接成功，发现备份：{name}"),
                    None => "连接成功：可读取同步目录".into(),
                },
                Ok(changes) => {
                    let pending = changes.pending.len();
                    let missing = changes.missing.len();
                    if (pending > 0 || missing > 0)
                        && (changes.missing != state.changes.missing
                            || changes.pending.iter().map(|p| &p.file).ne(state
                                .changes
                                .pending
                                .iter()
                                .map(|p| &p.file)))
                    {
                        state.notice = Some(format!(
                            "{pending} 项待确认，{missing} 项云端未找到。请到设置 → 脚本同步查看。"
                        ));
                    }
                    state.changes = changes;
                    state.changes.summary()
                }
            };
        });
    if started.is_err() {
        state.busy = false;
        state.message = "无法启动同步线程".into();
        return Err(state.message.clone());
    }
    Ok(())
}

impl Changes {
    fn summary(&self) -> String {
        if self.total == 0 && self.missing.is_empty() {
            return "目录中没有 .user.js 或 backup-chrome-…Z.zip，请检查地址。".into();
        }
        let summary = format!(
            "云端 {} · 待确认 {} · 云端未找到 {} · 跳过 {}",
            self.total,
            self.pending.len(),
            self.missing.len(),
            self.skipped
        );
        match &self.backup {
            Some(name) => format!("{summary}\r\n备份：{name}"),
            None => summary,
        }
    }
}

const DISABLED: &str = ".disabled";

fn local_files(dir: &Path) -> Result<Vec<(String, bool)>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("无法读取同步目录：{e}")),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let base = name.strip_suffix(DISABLED).unwrap_or(&name);
        if base.to_ascii_lowercase().ends_with(".user.js") {
            files.push((base.to_owned(), base != name));
        }
    }
    files.sort();
    Ok(files)
}

fn local_path(dir: &Path, file: &str, disabled: bool) -> PathBuf {
    if disabled {
        dir.join(format!("{file}{DISABLED}"))
    } else {
        dir.join(file)
    }
}

fn compare(dir: &Path, files: Vec<(String, String)>) -> Result<Changes, String> {
    let mut changes = Changes {
        total: files.len(),
        ..Changes::default()
    };
    let mut seen = BTreeSet::new();
    for (file, raw) in files {
        if !seen.insert(file.to_lowercase()) {
            return Err("云端存在同名脚本（不区分大小写），请先重命名。".into());
        }
        let Ok(script) = parse_userscript(file.clone(), &raw) else {
            changes.skipped += 1;
            continue;
        };
        let disabled = local_path(dir, &file, true)
            .try_exists()
            .map_err(|e| e.to_string())?;
        let update = match fs::read(local_path(dir, &file, disabled)) {
            Ok(old) if old == raw.as_bytes() => continue,
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("无法比较已同步脚本：{e}")),
        };
        let label = format!("{} v{}", script.name, script.version);
        changes.pending.push(Candidate {
            file,
            raw,
            label,
            update,
        });
    }
    for (file, _) in local_files(dir)? {
        if !seen.contains(&file.to_lowercase()) {
            changes.missing.insert(file);
        }
    }
    Ok(changes)
}

unsafe fn choose(hwnd: HWND, labels: &[String]) -> Option<usize> {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return None;
    }
    for (i, text) in labels.iter().enumerate() {
        let label = text
            .chars()
            .take(100)
            .collect::<String>()
            .replace('&', "&&");
        AppendMenuW(menu, MF_STRING, i + 1, to_wide(&label).as_ptr());
    }
    let mut pos = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pos);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pos.x,
        pos.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(menu);
    (id as usize).checked_sub(1).filter(|&i| i < labels.len())
}

unsafe fn confirm(hwnd: HWND, message: &str) -> bool {
    MessageBoxW(
        hwnd,
        to_wide(message).as_ptr(),
        to_wide("TopPeek · 脚本同步").as_ptr(),
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    ) == IDYES
}

// Win32 菜单和对话框会分派计时器消息，不能在模态调用期间持锁。
unsafe fn with_changes(hwnd: HWND, action: impl FnOnce(&mut Changes) -> Result<(), String>) {
    let mut state = STATE.lock().unwrap();
    if state.busy {
        drop(state);
        MessageBoxW(
            hwnd,
            to_wide("正在同步，请完成后再试。").as_ptr(),
            to_wide("脚本同步").as_ptr(),
            MB_ICONINFORMATION,
        );
        return;
    }
    state.busy = true;
    let mut changes = std::mem::take(&mut state.changes);
    drop(state);
    let result = action(&mut changes);
    let mut state = STATE.lock().unwrap();
    state.busy = false;
    state.changes = changes;
    if let Err(e) = result {
        drop(state);
        MessageBoxW(
            hwnd,
            to_wide(&e).as_ptr(),
            to_wide("脚本同步").as_ptr(),
            MB_ICONERROR,
        );
    }
}

pub unsafe fn review(hwnd: HWND) {
    with_changes(hwnd, |changes| {
        if changes.pending.is_empty() {
            MessageBoxW(
                hwnd,
                to_wide("没有待确认的脚本。请先同步篡改猴 ZIP 备份或 .user.js 目录。").as_ptr(),
                to_wide("脚本同步").as_ptr(),
                MB_ICONINFORMATION,
            );
            return Ok(());
        }
        let labels: Vec<_> = changes
            .pending
            .iter()
            .map(|item| {
                let action = if item.update { "更新" } else { "新增" };
                format!("[{action}] {}", item.label)
            })
            .collect();
        let Some(i) = choose(hwnd, &labels) else {
            return Ok(());
        };
        let item = &changes.pending[i];
        let script = parse_userscript(item.file.clone(), &item.raw)?;
        let mut source = STATE
            .lock()
            .unwrap()
            .source
            .as_ref()
            .map(|s| s.url.clone())
            .unwrap_or_default();
        if let Some(name) = &changes.backup {
            source.push_str(&format!("\n备份：{name}"));
        }
        let dir = script_dir();
        let disabled = local_path(&dir, &item.file, true)
            .try_exists()
            .map_err(|e| e.to_string())?;
        let mode = if disabled {
            "保留停用状态"
        } else {
            "重启后启用"
        };
        let prompt = format!(
            "确认{}？（{mode}）\n来源：{source}\n文件：{}\n匹配网址：\n{}\n\n\
             脚本可以读取和修改匹配页面的内容。仅确认来自可信来源的脚本。\n\
             本地手动安装的同名脚本优先。",
            labels[i],
            item.file,
            script.matches.join("\n")
        );
        if !confirm(hwnd, &prompt) {
            return Ok(());
        }
        let name = if disabled {
            format!("{}{DISABLED}", item.file)
        } else {
            item.file.clone()
        };
        save_script(&dir, &name, &item.raw)?;
        changes.pending.remove(i);
        let mut state = STATE.lock().unwrap();
        state.notice = None;
        state.message = format!("已保存，{mode}。{}", changes.summary());
        Ok(())
    });
}

pub unsafe fn manage(hwnd: HWND) {
    with_changes(hwnd, |changes| {
        let dir = script_dir();
        let files = local_files(&dir)?;
        if files.is_empty() {
            MessageBoxW(
                hwnd,
                to_wide("尚未安装同步脚本，请先查看待确认列表。").as_ptr(),
                to_wide("脚本同步").as_ptr(),
                MB_ICONINFORMATION,
            );
            return Ok(());
        }
        let labels: Vec<_> = files
            .iter()
            .map(|(file, disabled)| {
                let name = fs::read_to_string(local_path(&dir, file, *disabled))
                    .ok()
                    .and_then(|raw| parse_userscript(file.clone(), &raw).ok())
                    .map(|s| format!("{} v{}", s.name, s.version))
                    .unwrap_or_else(|| file.clone());
                let status = if *disabled { "已停用" } else { "已启用" };
                let missing = if changes.missing.contains(file) {
                    "[云端未找到]"
                } else {
                    ""
                };
                format!("[{status}]{missing} {name}")
            })
            .collect();
        let Some(i) = choose(hwnd, &labels) else {
            return Ok(());
        };
        let (file, disabled) = &files[i];
        let actions = [
            if *disabled { "启用" } else { "停用" }.to_owned(),
            "删除本地副本".to_owned(),
        ];
        let Some(action) = choose(hwnd, &actions) else {
            return Ok(());
        };
        let path = local_path(&dir, file, *disabled);
        if action == 1 {
            if !confirm(
                hwnd,
                &format!(
                    "删除 {} 的本地副本？\n不会删除云端文件。下次同步时可能再次提示安装。",
                    labels[i]
                ),
            ) {
                return Ok(());
            }
            fs::remove_file(path).map_err(|e| e.to_string())?;
            changes.missing.remove(file);
            changes.pending.retain(|c| c.file != *file);
        } else {
            let dest = local_path(&dir, file, !disabled);
            if dest.try_exists().map_err(|e| e.to_string())? {
                return Err("本地已有同名文件，未执行覆盖。".into());
            }
            fs::rename(path, dest).map_err(|e| e.to_string())?;
        }
        STATE.lock().unwrap().message = "操作完成，重启后生效。".into();
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userscript::{load_user_scripts, load_with_synced_scripts};

    #[test]
    fn sync_needs_confirmation_and_preserves_local_state() {
        let root = std::env::temp_dir().join(format!(
            "toppeek-dav-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let dir = root.join("webdav");
        let name = "00000000-0000-4000-8000-000000000001.user.js";
        let script = "// ==UserScript==\n// @name 例子\n// @version 1\n// @match https://example.org/*\n// ==/UserScript==\nconsole.log(1);";
        let manual = save_script(&root, "manual.user.js", script).unwrap();
        let changes = compare(
            &dir,
            vec![
                (name.into(), script.into()),
                ("bad.user.js".into(), "invalid".into()),
            ],
        )
        .unwrap();
        assert_eq!((changes.pending.len(), changes.skipped), (1, 1));
        assert!(!changes.pending[0].update);
        assert!(!dir.exists());
        let item = &changes.pending[0];
        let installed = save_script(&dir, &item.file, &item.raw).unwrap();
        let load = || load_user_scripts(std::slice::from_ref(&dir));
        assert_eq!(load()[0].name, "例子");
        assert!(compare(&dir, vec![(name.into(), script.into())])
            .unwrap()
            .pending
            .is_empty());
        let newer = script.replace("version 1", "version 2");
        let changes = compare(&dir, vec![(name.into(), newer.clone())]).unwrap();
        assert!(changes.pending[0].update);
        assert_eq!(load()[0].version, "1");
        let off = local_path(&dir, name, true);
        fs::rename(&installed, &off).unwrap();
        assert!(
            compare(&dir, vec![(name.into(), newer.clone())])
                .unwrap()
                .pending[0]
                .update
        );
        save_script(&dir, &format!("{name}{DISABLED}"), &newer).unwrap();
        assert!(load().is_empty());
        assert!(compare(&dir, vec![]).unwrap().missing.contains(name));
        fs::rename(off, installed).unwrap();
        assert_eq!(load()[0].version, "2");
        assert_eq!(fs::read_to_string(&manual).unwrap(), script);
        let merged = || load_with_synced_scripts(std::slice::from_ref(&root), dir.clone());
        let scripts = merged();
        assert_eq!(scripts.len(), 1);
        assert_eq!(scripts[0].file_name, "manual.user.js");
        fs::remove_file(manual).unwrap();
        assert_eq!(merged()[0].version, "2");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn schedule_and_account_binding() {
        let (mut cfg, _) = decode("https://dav.example/sync/\nuser\n30\nplaceholder").unwrap();
        assert!(next_check(&cfg).is_some());
        let mut other = cfg.clone();
        other.url = "https://other.example/sync/".into();
        assert!(!same_source(&cfg, &other));
        other.url.clone_from(&cfg.url);
        other.username = "another".into();
        assert!(!same_source(&cfg, &other));
        cfg.minutes = 0;
        assert!(next_check(&cfg).is_none());
        assert!(decode("incomplete").is_err());
    }
}

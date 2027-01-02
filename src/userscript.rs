//! 轻量级用户脚本（`scripts/*.user.js`）。
//!
//! 解析 `@name` / `@version` / `@match` / `@include` / `@exclude` / `@run-at` / `@require`，
//! 并把脚本包进「top-frame 守卫 + location.href 精确校验 + 局部 GM_info / GM_* 兼容层 + try/catch」的
//! 外层立即执行函数，交给 WebView2 的 `AddScriptToExecuteOnDocumentCreated` 在
//! 文档创建时注入（等价 Tampermonkey 的 `@run-at document-start`）。
//!
//! 不引入任何第三方依赖：通配符匹配、JS 正则转义与 JSON 字符串转义都在本模块内实现。

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone)]
pub struct UserScript {
    pub file_name: String,
    pub name: String,
    pub version: String,
    /// 来自 `@match`；若完全没有 `@match` 则回退到 `@include`。
    pub matches: Vec<String>,
    /// 已包好守卫、GM_info 与 try/catch 的最终脚本。
    pub wrapped_js: String,
    requires: Vec<String>,
    body_start: usize,
}

impl UserScript {
    /// 该脚本是否应在 `url` 上注入（Rust 侧粗筛，精确路径由 JS 外层 `location.href` 守卫把关）。
    ///
    /// 站点配置常写成裸域名（如 `https://gemini.google.com`），而 `@match` 往往是
    /// `https://gemini.google.com/*`；这里除直接通配符匹配外，还补一个同源判定和
    /// 末尾补 `/` 的候选，避免因站点未写路径而漏注入。
    pub fn matches_url(&self, url: &str) -> bool {
        let url = url.trim();
        let with_slash = format!("{}/", url.trim_end_matches('/'));
        self.matches.iter().any(|pattern| {
            wildcard_match(pattern, url)
                || wildcard_match(pattern, &with_slash)
                || origin_of(pattern)
                    .is_some_and(|p| origin_of(url).is_some_and(|u| wildcard_match(p, u)))
        })
    }
}

/// 取 `scheme://host` 部分（不含路径）；无法识别时返回 `None`。
fn origin_of(url: &str) -> Option<&str> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let host_end = rest
        .find('/')
        .map(|idx| scheme_end + idx)
        .unwrap_or(url.len());
    if host_end <= scheme_end {
        return None;
    }
    Some(&url[..host_end])
}

/// 安装与启动共用同一套元数据校验，避免安装成功后被加载器静默跳过。
pub(crate) fn parse_userscript(file_name: String, raw: &str) -> Result<UserScript, &'static str> {
    let text = raw.trim_start_matches('\u{feff}');
    let (prefix, rest) = text
        .split_once("==UserScript==")
        .ok_or("未找到油猴脚本头，请下载 .user.js 原文件。")?;
    if text.contains('\0')
        || !prefix.trim_end().ends_with("//")
        || prefix.trim_start().starts_with('<')
    {
        return Err("脚本格式无效，请下载脚本原文件，而不是网页。");
    }
    let (header, tail) = rest
        .split_once("==/UserScript==")
        .ok_or("脚本头缺少结束标记 // ==/UserScript==。")?;
    let body = tail
        .split_once('\n')
        .map(|(_, code)| code)
        .filter(|code| !code.trim().is_empty())
        .ok_or("脚本头之后没有可执行内容。")?;

    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut matches: Vec<String> = Vec::new();
    let mut includes: Vec<String> = Vec::new();
    let mut excludes = Vec::new();
    let mut requires = Vec::new();
    let mut run_at = "document-start".to_string();

    for line in header.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix("//").unwrap_or(line).trim();
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let key = key.trim_start_matches('@').to_ascii_lowercase();
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "name" if name.is_none() => name = Some(value.to_string()),
            "version" if version.is_none() => version = Some(value.to_string()),
            "match" => matches.push(value.to_string()),
            "include" => includes.push(value.to_string()),
            "run-at" => run_at = value.to_ascii_lowercase(),
            "require" => requires.push(value.to_owned()),
            "exclude" | "exclude-match" => {
                if value.starts_with('/') && value.ends_with('/') {
                    return Err("暂不支持正则形式的排除规则，请使用网址通配符。");
                }
                excludes.push(value);
            }
            _ => {}
        }
    }

    if matches.is_empty() {
        matches = includes;
    }
    if matches.is_empty() {
        return Err("脚本缺少有效的 @match 或 @include 网址规则。");
    }

    let name = name.unwrap_or_else(|| file_name.clone());
    let version = version.unwrap_or_else(|| "0.0.0".to_string());

    let test_expr = matches
        .iter()
        .map(|pattern| format!("{}.test(__u)", pattern_to_js_regex(pattern)))
        .collect::<Vec<_>>()
        .join(" || ");

    let mut wrapped = String::with_capacity(body.len() + 640);
    wrapped.push_str("(() => {\n");
    wrapped.push_str("  if (window.self !== window.top) return;\n");
    wrapped.push_str("  const __u = String(location.href || '');\n");
    wrapped.push_str(&format!("  if (!({test_expr})) return;\n"));
    for excluded in excludes {
        wrapped.push_str(&format!(
            "  if ({}.test(__u)) return;\n",
            pattern_to_js_regex(excluded)
        ));
    }
    wrapped.push_str(&format!(
        "  const GM_info = {{ script: {{ name: {}, version: {} }} }};\n",
        json_string(&name),
        json_string(&version)
    ));
    wrapped.push_str("  const unsafeWindow = window;\n");
    wrapped.push_str(&format!(
        "  const __tp_gm_prefix = \"__tp_gm:\" + {} + \":\";\n",
        json_string(&file_name)
    ));
    wrapped.push_str(GM_SHIM);
    wrapped.push_str("  const __tp_run = function () {\n    try {\n");
    let body_start = wrapped.len();
    wrapped.push_str(body);
    wrapped.push_str("\n    } catch (e) {\n      console.error('[TopPeek UserScript]', ");
    wrapped.push_str(&json_string(&file_name));
    wrapped.push_str(", e);\n    }\n  };\n");
    match run_at.as_str() {
        "document-end" => wrapped.push_str("  if (document.readyState === 'loading') {\n    document.addEventListener('DOMContentLoaded', () => __tp_run.call(window), { once: true });\n  } else {\n    __tp_run.call(window);\n  }\n"),
        "document-idle" => wrapped.push_str("  if (document.readyState === 'loading') {\n    document.addEventListener('DOMContentLoaded', () => setTimeout(() => __tp_run.call(window), 0), { once: true });\n  } else {\n    setTimeout(() => __tp_run.call(window), 0);\n  }\n"),
        _ => {
            // 保留原来的启动时机；document-start 时可能还没有 <html>。
            wrapped.push_str("  if (document.documentElement) {\n    __tp_run.call(window);\n  } else {\n");
            wrapped.push_str("    const __tp_obs = new MutationObserver(() => {\n      if (document.documentElement) {\n        __tp_obs.disconnect();\n        __tp_run.call(window);\n      }\n    });\n");
            wrapped.push_str("    __tp_obs.observe(document, { childList: true });\n  }\n");
        }
    }
    wrapped.push_str("})();\n");

    Ok(UserScript {
        file_name,
        name,
        version,
        matches,
        wrapped_js: wrapped,
        requires,
        body_start,
    })
}

const GM_SHIM: &str = r##"  const GM_getValue = (key, fallback) => {
    try {
      const raw = localStorage.getItem(__tp_gm_prefix + String(key));
      return raw === null ? fallback : JSON.parse(raw);
    } catch (_) {
      return fallback;
    }
  };
  const GM_setValue = (key, value) => {
    try {
      localStorage.setItem(__tp_gm_prefix + String(key), JSON.stringify(value));
    } catch (_) {}
  };
  const GM_deleteValue = (key) => {
    try {
      localStorage.removeItem(__tp_gm_prefix + String(key));
    } catch (_) {}
  };
  const GM_listValues = () => {
    try {
      const keys = [];
      for (let i = 0; i < localStorage.length; i++) {
        const key = localStorage.key(i);
        if (key !== null && key.startsWith(__tp_gm_prefix)) {
          keys.push(key.slice(__tp_gm_prefix.length));
        }
      }
      return keys;
    } catch (_) {
      return [];
    }
  };
  const GM_addStyle = (css) => {
    const style = document.createElement('style');
    style.textContent = String(css || '');
    const parent = document.head || document.documentElement;
    if (parent) parent.appendChild(style);
    return style;
  };
  const reg = window.__tp_gm_registry || (window.__tp_gm_registry = { nextId: 1, items: [] });
  const __tp_sync_menus = () => { try { const lines = ['TP_GM_MENUS']; for (const it of reg.items) { const clean = (s) => String(s || '').replace(/[\t\r\n]+/g, ' ').trim(); lines.push(`${it.id}\t${clean(it.script)}\t${clean(it.caption)}`); } window.chrome?.webview?.postMessage(lines.join('\n')); } catch (_) {} };
  const GM_registerMenuCommand = (caption, fn) => {
    if (typeof fn !== 'function') return 0;
    const id = reg.nextId++;
    reg.items.push({ id, script: GM_info.script.name, caption: String(caption || ''), fn });
    __tp_sync_menus();
    return id;
  };
  const GM_unregisterMenuCommand = (id) => {
    reg.items = reg.items.filter((x) => x.id !== id);
    __tp_sync_menus();
  };
  window.__tp_gm_invoke = (id) => {
    const item = reg.items.find((x) => x.id === id);
    if (item) {
      try { item.fn(); } catch (e) { console.error('[TopPeek GM_menu]', e); }
    }
  };
  const GM_notification = (details) => {};
  const GM_openInTab = (url) => window.open(url, '_blank', 'noopener');
  const GM_setClipboard = (text) => {
    try {
      navigator.clipboard?.writeText(String(text ?? '')).catch(() => {});
    } catch (_) {}
  };
  const GM_download = (detailsOrUrl, name) => {
    const details = typeof detailsOrUrl === 'string' ? { url: detailsOrUrl, name } : (detailsOrUrl || {});
    let anchor;
    try {
      if (!details.url) throw new Error('GM_download: missing URL');
      anchor = document.createElement('a');
      anchor.href = String(details.url);
      if (details.name) anchor.download = String(details.name);
      anchor.style.display = 'none';
      const parent = document.body || document.documentElement;
      if (!parent) throw new Error('GM_download: no document root');
      parent.appendChild(anchor);
      anchor.click();
      if (typeof details.onload === 'function') {
        setTimeout(() => {
          try { details.onload({}); } catch (_) {}
        }, 0);
      }
    } catch (err) {
      if (typeof details.onerror === 'function') {
        setTimeout(() => {
          try { details.onerror(err); } catch (_) {}
        }, 0);
      }
    } finally {
      if (anchor && anchor.parentNode) anchor.parentNode.removeChild(anchor);
    }
    return { abort() {} };
  };
  const GM_xmlhttpRequest = (details) => {
    const d = details || {};
    const controller = new AbortController();
    const response = {
      readyState: 1,
      status: 0,
      statusText: '',
      response: null,
      responseText: '',
      responseHeaders: '',
      finalUrl: typeof d.url === 'string' ? d.url : '',
      responseURL: typeof d.url === 'string' ? d.url : ''
    };
    const call = (fn) => {
      if (typeof fn === 'function') {
        try { fn(response); } catch (err) { console.error('[TopPeek GM]', err); }
      }
    };
    const ready = (state) => {
      response.readyState = state;
      call(d.onreadystatechange);
    };
    (async () => {
      try {
        ready(1);
        if (!d.url) throw new Error('GM_xmlhttpRequest: missing URL');
        const method = String(d.method || 'GET').toUpperCase();
        const init = {
          method,
          headers: d.headers || {},
          signal: controller.signal
        };
        if (d.data !== undefined && method !== 'GET' && method !== 'HEAD') {
          init.body = d.data;
        }
        const res = await fetch(String(d.url), init);
        response.status = res.status;
        response.statusText = res.statusText;
        response.finalUrl = res.url || response.finalUrl;
        response.responseURL = response.finalUrl;
        const headerLines = [];
        res.headers.forEach((value, key) => headerLines.push(key + ': ' + value));
        response.responseHeaders = headerLines.join('\r\n');
        ready(2);
        ready(3);
        const type = String(d.responseType || 'text').toLowerCase();
        if (type === 'json') {
          response.response = await res.json();
          response.responseText = JSON.stringify(response.response);
        } else if (type === 'blob') {
          response.response = await res.blob();
        } else if (type === 'arraybuffer') {
          response.response = await res.arrayBuffer();
        } else {
          response.responseText = await res.text();
          response.response = response.responseText;
        }
        ready(4);
        call(d.onload);
      } catch (err) {
        response.error = err;
        ready(4);
        call(d.onerror);
      }
    })();
    return { abort() { controller.abort(); } };
  };
  const getValue = (key, fallback) => Promise.resolve(GM_getValue(key, fallback));
  const setValue = (key, value) => Promise.resolve(GM_setValue(key, value));
  const deleteValue = (key) => Promise.resolve(GM_deleteValue(key));
  const listValues = () => Promise.resolve(GM_listValues());
  const addStyle = (css) => Promise.resolve(GM_addStyle(css));
  const openInTab = GM_openInTab;
  const setClipboard = (text) => Promise.resolve(GM_setClipboard(text));
  const registerMenuCommand = GM_registerMenuCommand;
  const unregisterMenuCommand = GM_unregisterMenuCommand;
  const notification = GM_notification;
  const download = GM_download;
  const xmlHttpRequest = GM_xmlhttpRequest;
  const GM = { info: GM_info, getValue, setValue, deleteValue, listValues, addStyle, openInTab, setClipboard, registerMenuCommand, unregisterMenuCommand, notification, download, xmlHttpRequest };
"##;

const MAX_LIBRARY: usize = 4 * 1024 * 1024;
const MAX_LIBRARIES_SIZE: usize = 8 * 1024 * 1024;

fn cache_name(url: &str) -> String {
    // 使用跨 rustc 版本稳定的 FNV-1a 64-bit 哈希，避免升级编译器导致缓存失效和孤立文件。
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}.cache")
}

/// 兼容旧版本使用 `DefaultHasher` 生成的 `@require` 缓存文件名，升级后静默迁移不重复弹窗。
fn legacy_cache_name(url: &str) -> String {
    let mut key = DefaultHasher::new();
    url.hash(&mut key);
    format!("{:016x}.cache", key.finish())
}

fn read_cached_library(path: &Path, url: &str) -> Option<String> {
    let data = fs::read_to_string(path).ok()?;
    let (source, code) = data.split_once('\n')?;
    (source == url && code.len() <= MAX_LIBRARY && valid_library(code)).then(|| code.to_owned())
}

fn valid_library(code: &str) -> bool {
    let text = code.trim_start_matches('\u{feff}').trim_start();
    !text.is_empty() && !text.starts_with('<') && !text.contains('\0')
}

impl UserScript {
    pub fn has_libraries(&self) -> bool {
        !self.requires.is_empty()
    }

    /// 仅对去重后的已启用脚本调用。缓存与下载都按声明顺序拼入同一个执行作用域。
    pub fn prepare_libraries(
        &mut self,
        dir: &Path,
        confirm: impl FnOnce(&[&str]) -> bool,
        mut fetch: impl FnMut(&str, usize) -> Result<String, String>,
    ) -> Result<bool, String> {
        if self.requires.is_empty() {
            return Ok(true);
        }
        if self.requires.len() > 8
            || self.requires.iter().any(|url| {
                url.len() > 512
                    || !url.is_ascii()
                    || url.bytes().any(|c| c.is_ascii_control() || c == b' ')
            })
        {
            return Err("依赖地址过长或无效，最多支持 8 个依赖，请使用 URL 编码。".into());
        }
        let mut missing = Vec::new();
        let mut libraries = BTreeMap::new();
        for url in &self.requires {
            let new_name = cache_name(url);
            let new_path = dir.join(&new_name);
            let legacy_name = legacy_cache_name(url);
            let legacy_path = dir.join(&legacy_name);
            let cached = if let Some(code) = read_cached_library(&new_path, url) {
                // 新缓存已就绪时，顺手清理同 URL 的旧版冗余缓存文件
                if legacy_name != new_name && read_cached_library(&legacy_path, url).is_some() {
                    let _ = fs::remove_file(&legacy_path);
                }
                Some(code)
            } else if legacy_name != new_name {
                if let Some(code) = read_cached_library(&legacy_path, url) {
                    if fs::rename(&legacy_path, &new_path).is_err()
                        && save_script(dir, &new_name, &format!("{url}\n{code}")).is_ok()
                    {
                        let _ = fs::remove_file(&legacy_path);
                    }
                    Some(code)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(code) = cached {
                libraries.insert(url.as_str(), code);
            } else if !missing.contains(&url.as_str()) {
                missing.push(url.as_str());
            }
        }
        if !missing.is_empty() && !confirm(&missing) {
            return Ok(false);
        }
        let mut prefix = String::new();
        let mut remaining = MAX_LIBRARIES_SIZE;
        for url in &self.requires {
            let limit = MAX_LIBRARY.min(remaining);
            let code = match libraries.entry(url.as_str()) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let code = fetch(url, limit).map_err(|err| format!("{url}\n{err}"))?;
                    if !valid_library(&code) {
                        return Err("依赖内容为空、包含空字符或返回了网页。".into());
                    }
                    save_script(dir, &cache_name(url), &format!("{url}\n{code}"))?;
                    entry.insert(code)
                }
            };
            if code.len() > limit {
                return Err("脚本依赖总量超过 8 MiB。".into());
            }
            remaining -= code.len();
            prefix.push_str(code.trim_start_matches('\u{feff}'));
            prefix.push_str("\n;\n");
        }
        self.wrapped_js.insert_str(self.body_start, &prefix);
        self.requires.clear();
        Ok(true)
    }
}

/// 只保存用户确认过的原始内容，启动时仍由 load_user_scripts 统一解析和加载。
pub fn install_user_script(
    source: &Path,
    dir: &Path,
    confirm: impl FnOnce(&UserScript, bool) -> bool,
) -> Result<Option<PathBuf>, String> {
    if !is_user_script_path(source) {
        return Err("请选择以 .user.js 结尾的油猴脚本文件。".into());
    }
    let file = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("文件名无效。")?;
    let raw = fs::read_to_string(source)
        .map_err(|e| format!("无法读取脚本，请确认文件为 UTF-8 编码。\n{e}"))?;
    let script = parse_userscript(file.to_owned(), &raw)?;
    let dest = dir.join(file);
    let replacing = dest
        .try_exists()
        .map_err(|e| format!("无法检查安装目录：{e}"))?;
    if !confirm(&script, replacing) {
        return Ok(None);
    }
    save_script(dir, file, &raw).map(Some)
}

pub(crate) fn save_script(dir: &Path, file: &str, raw: &str) -> Result<PathBuf, String> {
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
    let dest = dir.join(file);
    fs::create_dir_all(dir).map_err(|e| format!("无法创建脚本目录 {}：{e}", dir.display()))?;
    // 同目录唯一临时文件写完 sync 再原子替换，避免并发/崩溃遗留文件冲突与半写状态。
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp = dir.join(format!(".toppeek-{}-{seq}.tmp", std::process::id()));
    let mut output =
        fs::File::create_new(&temp).map_err(|e| format!("无法写入 {}：{e}", dir.display()))?;
    let written = output.write_all(raw.as_bytes()).and_then(|_| output.sync_all());
    drop(output);
    if let Err(e) = written.and_then(|_| fs::rename(&temp, &dest)) {
        let _ = fs::remove_file(temp);
        return Err(format!("无法安装到 {}：{e}", dest.display()));
    }
    Ok(dest)
}

/// 从多个 `scripts` 目录加载用户脚本。
///
/// 目录按传入顺序扫描，同名文件（不区分大小写）由后出现的目录覆盖先出现的目录；
/// 结果按文件名排序。读取或解析失败只记 `trace` 日志，不影响宿主启动。
pub fn load_user_scripts(dirs: &[PathBuf]) -> Vec<UserScript> {
    let mut seen_dirs: Vec<PathBuf> = Vec::new();
    let mut scripts: BTreeMap<String, UserScript> = BTreeMap::new();

    for dir in dirs {
        if seen_dirs.iter().any(|seen| seen == dir) {
            continue;
        }
        seen_dirs.push(dir.clone());

        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| is_user_script_path(path))
            .collect();
        files.sort();

        for path in files {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string();
            let raw = match std::fs::read(&path) {
                Ok(raw) => raw,
                Err(err) => {
                    crate::trace(&format!("UserScript: 读取失败 {}: {err}", path.display()));
                    continue;
                }
            };
            let text = match String::from_utf8(raw) {
                Ok(text) => text,
                Err(_) => {
                    crate::trace(&format!("UserScript: 非 UTF-8，已跳过 {}", path.display()));
                    continue;
                }
            };
            match parse_userscript(file_name.clone(), &text) {
                Ok(script) => {
                    scripts.insert(file_name.to_ascii_lowercase(), script);
                }
                Err(reason) => crate::trace(&format!("UserScript: 已跳过 {file_name}：{reason}")),
            }
        }
    }

    scripts.into_values().collect()
}

/// 手动脚本优先。篡改猴用 UUID 命名，文件名不同也可能是同一脚本。
pub fn load_with_synced_scripts(dirs: &[PathBuf], sync_dir: PathBuf) -> Vec<UserScript> {
    let mut scripts = load_user_scripts(dirs);
    for synced in load_user_scripts(&[sync_dir]) {
        if !scripts.iter().any(|local| {
            local.file_name.eq_ignore_ascii_case(&synced.file_name)
                || (local.name == synced.name && local.matches == synced.matches)
        }) {
            scripts.push(synced);
        }
    }
    scripts
}

fn is_user_script_path(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    name.to_ascii_lowercase().ends_with(".user.js")
}

/// 不区分大小写的通配符匹配，`*` 匹配任意长度（含空）字符。
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let text: Vec<char> = text.to_ascii_lowercase().chars().collect();

    let mut p = 0usize;
    let mut t = 0usize;
    let mut star: Option<usize> = None;
    let mut resume = 0usize;

    while t < text.len() {
        if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            resume = t;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            resume += 1;
            t = resume;
        } else {
            return false;
        }
    }

    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

fn push_escaped_regex_segment(out: &mut String, segment: &str, star_replacement: &str) {
    for ch in segment.chars() {
        match ch {
            '\\' | '^' | '$' | '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '/' => {
                out.push('\\');
                out.push(ch);
            }
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '*' => out.push_str(star_replacement),
            _ => out.push(ch),
        }
    }
}

/// 把 `@match` 通配符转成 JS 正则字面量，例如 `/^https:\/\/gemini\.google\.com\/.*$/i`。
/// 对 `scheme://host/path` 模式，将主机段中的 `*` 严格限定为 `[^\/?#]*`，杜绝跨源越界注入。
pub fn pattern_to_js_regex(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    out.push_str("/^");
    if let Some((scheme, rest)) = pattern.split_once("://") {
        push_escaped_regex_segment(&mut out, scheme, "[^:]+");
        out.push_str(":\\/\\/");
        if let Some(slash) = rest.find('/') {
            let (host, path) = rest.split_at(slash);
            push_escaped_regex_segment(&mut out, host, "[^\\/?#]*");
            push_escaped_regex_segment(&mut out, path, ".*");
        } else {
            push_escaped_regex_segment(&mut out, rest, "[^\\/?#]*");
        }
    } else {
        push_escaped_regex_segment(&mut out, pattern, ".*");
    }
    out.push_str("$/i");
    out
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}// ==UserScript==\r\n// @name         Demo Script\r\n// @version      1.2.3\r\n// @match        https://gemini.google.com/*\r\n// @match        https://example.com/app*\r\n// ==/UserScript==\r\n\r\n(function () { console.log('hi'); })();\r\n";

    #[test]
    fn require_approval_order_cache_and_failure() {
        let dir = std::env::temp_dir().join(format!(
            "toppeek-requires-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = "https://cdn.example/GM_config%20CN.js";
        let second = "https://cdn.example/lang.js";
        let make = |url: &str| {
            let text = SAMPLE.replace(
                "// ==/UserScript==",
                &format!("// @require {first}\n// @require {url}\n// ==/UserScript=="),
            );
            parse_userscript("viewer.user.js".into(), &text).unwrap()
        };
        let mut script = make(second);
        assert!(!script
            .prepare_libraries(&dir, |_| false, |_, _| panic!("no approval"))
            .unwrap());
        assert!(!dir.exists());
        let original = script.wrapped_js.clone();
        assert!(script
            .prepare_libraries(
                &dir,
                |urls| urls == [first, second],
                |url, _| {
                    Ok(if url == first {
                        "var config = 1; // end"
                    } else {
                        "<html>error</html>"
                    }
                    .into())
                }
            )
            .is_err());
        assert_eq!(script.wrapped_js, original);
        assert!(script
            .prepare_libraries(
                &dir,
                |urls| urls == [second],
                |url, _| {
                    assert_eq!(url, second);
                    Ok("function setLang() {}".into())
                }
            )
            .unwrap());
        assert!(script
            .wrapped_js
            .contains("try {\nvar config = 1; // end\n;\nfunction setLang() {}\n;\n"));
        assert_eq!(script.wrapped_js.matches("console.log('hi')").count(), 1);
        let mut cached = make(second);
        assert!(cached
            .prepare_libraries(
                &dir,
                |_| panic!("already approved"),
                |_, _| panic!("offline")
            )
            .unwrap());
        assert_eq!(cached.wrapped_js, script.wrapped_js);
        let mut upgraded = make("https://cdn.example/lang-v2.js");
        assert!(!upgraded
            .prepare_libraries(&dir, |_| false, |_, _| panic!("version changed"))
            .unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parses_metadata_and_wraps_script() {
        let script = parse_userscript("demo.user.js".to_string(), SAMPLE).expect("should parse");
        assert_eq!(script.name, "Demo Script");
        assert_eq!(script.version, "1.2.3");
        assert_eq!(
            script.matches,
            vec!["https://gemini.google.com/*", "https://example.com/app*"]
        );
        assert!(script.wrapped_js.contains("window.self !== window.top"));
        assert!(script
            .wrapped_js
            .contains("https:\\/\\/gemini\\.google\\.com\\/.*"));
        assert!(script.wrapped_js.contains("console.log('hi')"));
        assert!(script.wrapped_js.contains("name: \"Demo Script\""));
        assert!(script.wrapped_js.contains("document.documentElement"));
    }

    #[test]
    fn include_fallback_and_missing_scope() {
        let include_only = "// ==UserScript==\n// @name X\n// @include https://a.test/*\n// ==/UserScript==\nbody();\n";
        let script =
            parse_userscript("x.user.js".to_string(), include_only).expect("include fallback");
        assert_eq!(script.matches, vec!["https://a.test/*"]);
        assert_eq!(script.version, "0.0.0");

        let no_scope = "// ==UserScript==\n// @name X\n// ==/UserScript==\nbody();\n";
        assert!(parse_userscript("x.user.js".to_string(), no_scope).is_err());
    }

    #[test]
    fn bare_origin_site_url_still_matches() {
        let script = parse_userscript("demo.user.js".to_string(), SAMPLE).expect("should parse");
        // 站点配置写的是裸域名，@match 带 /* —— 仍需粗筛命中，否则永远不会注入
        assert!(script.matches_url("https://gemini.google.com"));
        assert!(script.matches_url("https://gemini.google.com/app/abc"));
        assert!(script.matches_url("https://example.com/app"));
        assert!(!script.matches_url("https://accounts.google.com"));
        assert!(!script.matches_url("https://chatgpt.com/"));
    }

    #[test]
    fn install_confirm_replace_and_reload() {
        let root = std::env::temp_dir().join(format!(
            "toppeek-install-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let dir = root.join("scripts");
        let source = root.join("网页增强.user.js");
        fs::write(&source, SAMPLE).unwrap();
        let installed = install_user_script(&source, &dir, |script, replacing| {
            assert!(!replacing);
            assert_eq!(script.name, "Demo Script");
            assert_eq!(script.matches.len(), 2);
            true
        })
        .unwrap()
        .unwrap();
        assert_eq!(installed, dir.join("网页增强.user.js"));
        assert_eq!(fs::read_to_string(&installed).unwrap(), SAMPLE);
        let updated = SAMPLE.replace("1.2.3", "2.0.0");
        fs::write(&source, &updated).unwrap();
        assert!(install_user_script(&source, &dir, |_, replacing| {
            assert!(replacing);
            false
        })
        .unwrap()
        .is_none());
        assert_eq!(fs::read_to_string(&installed).unwrap(), SAMPLE);
        install_user_script(&source, &dir, |_, replacing| replacing)
            .unwrap()
            .unwrap();
        let loaded = load_user_scripts(std::slice::from_ref(&dir));
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].version, "2.0.0");
        assert!(loaded[0].matches_url("https://gemini.google.com"));
        fs::write(&source, "<html>not a script</html>").unwrap();
        assert!(install_user_script(&source, &dir, |_, _| panic!("invalid script")).is_err());
        assert_eq!(fs::read_to_string(&installed).unwrap(), updated);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn script_scope_and_timing() {
        let text = SAMPLE.replace(
            "// @name",
            "// @exclude https://example.com/app/private/*\n// @run-at DOCUMENT-END\n// @name",
        );
        let js = parse_userscript("end.user.js".into(), &text)
            .unwrap()
            .wrapped_js;
        assert!(js.contains(r"private\/.*$/i.test(__u)) return;"));
        assert!(js.contains("const __tp_run = function () {"));
        assert!(js.contains("if (document.readyState === 'loading')"));
        assert!(js.contains("'DOMContentLoaded', () => __tp_run.call(window), { once: true }"));
        let idle = text.replace("DOCUMENT-END", "document-idle");
        assert!(parse_userscript("idle.user.js".into(), &idle)
            .unwrap()
            .wrapped_js
            .contains("setTimeout(() => __tp_run.call(window), 0)"));
        let empty = SAMPLE.split_once("(function").unwrap().0;
        assert!(parse_userscript("empty.user.js".into(), empty).is_err());
    }

    #[test]
    fn wildcard_and_regex_helpers() {
        assert!(wildcard_match(
            "https://gemini.google.com/*",
            "https://GEMINI.google.com/app/x"
        ));
        assert!(wildcard_match("*://*.test/*", "https://a.test/"));
        assert!(!wildcard_match("https://a.test/*", "https://b.test/"));
        assert_eq!(
            pattern_to_js_regex("https://gemini.google.com/*"),
            "/^https:\\/\\/gemini\\.google\\.com\\/.*$/i"
        );
        // 主机通配符不得跨 `/` 或 `?` 匹配攻击者域
        assert_eq!(
            pattern_to_js_regex("https://*.example.com/*"),
            "/^https:\\/\\/[^\\/?#]*\\.example\\.com\\/.*$/i"
        );
        // 子域通配符 + 路径的 @match 应能粗匹配裸域名站点配置
        let sub = parse_userscript(
            "sub.user.js".into(),
            "// ==UserScript==\n// @name Sub\n// @match https://*.google.com/app/*\n// ==/UserScript==\nconsole.log(1);\n",
        )
        .unwrap();
        assert!(sub.matches_url("https://gemini.google.com"));
        assert!(!sub.matches_url("https://evil.com"));
    }

    #[test]
    fn migrates_legacy_default_hasher_require_cache_without_prompt() {
        let root = std::env::temp_dir().join(format!(
            "toppeek-legacy-cache-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let url = "https://update.greasyfork.org/scripts/6158/23710/GM_config%20CN.js";
        let legacy_path = root.join(legacy_cache_name(url));
        let new_path = root.join(cache_name(url));
        fs::write(&legacy_path, format!("{url}\nwindow.__legacy_ok = 1;")).unwrap();

        let text = format!(
            "// ==UserScript==\n// @name LegacyTest\n// @match https://example.com/*\n// @require {url}\n// ==/UserScript==\nconsole.log(1);\n"
        );
        let mut script = parse_userscript("legacy.user.js".into(), &text).unwrap();
        let loaded = script
            .prepare_libraries(
                &root,
                |_| panic!("should not prompt when legacy cache exists"),
                |_, _| panic!("should not fetch when legacy cache exists"),
            )
            .unwrap();
        assert!(loaded);
        assert!(script.wrapped_js.contains("window.__legacy_ok = 1;"));
        assert!(new_path.exists());
        if legacy_path != new_path {
            assert!(!legacy_path.exists());
        }
        fs::remove_dir_all(root).unwrap();
    }
}

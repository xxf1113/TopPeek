//! 轻量级用户脚本（`scripts/*.user.js`）。
//!
//! 只解析 TopPeek 需要的元数据（`@name` / `@version` / `@match` / `@include`），
//! 并把脚本包进「top-frame 守卫 + location.href 精确校验 + 局部 GM_info + try/catch」的
//! 外层立即执行函数，交给 WebView2 的 `AddScriptToExecuteOnDocumentCreated` 在
//! 文档创建时注入（等价 Tampermonkey 的 `@run-at document-start`）。
//!
//! 不引入任何第三方依赖：通配符匹配、JS 正则转义与 JSON 字符串转义都在本模块内实现。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct UserScript {
    pub file_name: String,
    pub name: String,
    pub version: String,
    /// 来自 `@match`；若完全没有 `@match` 则回退到 `@include`。
    pub matches: Vec<String>,
    /// 已包好守卫、GM_info 与 try/catch 的最终脚本。
    pub wrapped_js: String,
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
                    .is_some_and(|p| origin_of(url).is_some_and(|u| p.eq_ignore_ascii_case(u)))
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

/// 解析 `.user.js` 元数据并生成包装后的脚本；没有 `@match` / `@include` 时返回 `None`。
pub fn parse_userscript(file_name: String, raw: &str) -> Option<UserScript> {
    let text = raw.trim_start_matches('\u{feff}');
    let header_start = text.find("==UserScript==")?;
    let after_marker = &text[header_start..];
    let header_end = after_marker.find("==/UserScript==")?;
    let header = &after_marker[..header_end];

    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut matches: Vec<String> = Vec::new();
    let mut includes: Vec<String> = Vec::new();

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
            _ => {}
        }
    }

    if matches.is_empty() {
        matches = includes;
    }
    if matches.is_empty() {
        return None;
    }

    let name = name.unwrap_or_else(|| file_name.clone());
    let version = version.unwrap_or_else(|| "0.0.0".to_string());

    // 关闭标记之后的内容才是脚本本体（跳过该行的换行）。
    let body_start = header_end + "==/UserScript==".len();
    let body = after_marker[body_start..]
        .split_once('\n')
        .map(|(_, rest)| rest)
        .unwrap_or("");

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
    wrapped.push_str(&format!(
        "  const GM_info = {{ script: {{ name: {}, version: {} }} }};\n",
        json_string(&name),
        json_string(&version)
    ));
    wrapped.push_str("  const __tp_run = () => {\n    try {\n");
    wrapped.push_str(body);
    wrapped.push_str("\n    } catch (e) {\n      console.error('[TopPeek UserScript]', ");
    wrapped.push_str(&json_string(&file_name));
    wrapped.push_str(", e);\n    }\n  };\n");
    // WebView2 在文档刚创建时就会执行注入脚本，此时 document.documentElement 可能
    // 尚未建立；脚本本体依赖它写 :root 变量，因此等 <html> 出现后再执行（时机仍早于解析正文）。
    wrapped.push_str("  if (document.documentElement) {\n    __tp_run();\n  } else {\n");
    wrapped.push_str("    const __tp_obs = new MutationObserver(() => {\n      if (document.documentElement) {\n        __tp_obs.disconnect();\n        __tp_run();\n      }\n    });\n");
    wrapped.push_str("    __tp_obs.observe(document, { childList: true });\n  }\n})();\n");

    Some(UserScript {
        file_name,
        name,
        version,
        matches,
        wrapped_js: wrapped,
    })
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
                Some(script) => {
                    scripts.insert(file_name.to_ascii_lowercase(), script);
                }
                None => {
                    crate::trace(&format!(
                        "UserScript: 缺少 @match/@include，已跳过 {file_name}"
                    ));
                }
            }
        }
    }

    scripts.into_values().collect()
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

/// 把 `@match` 通配符转成 JS 正则字面量，例如 `/^https:\/\/gemini\.google\.com\/.*$/i`。
pub fn pattern_to_js_regex(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 8);
    out.push_str("/^");
    for ch in pattern.chars() {
        match ch {
            '\\' | '^' | '$' | '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '/' => {
                out.push('\\');
                out.push(ch);
            }
            '*' => out.push_str(".*"),
            _ => out.push(ch),
        }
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
        assert!(parse_userscript("x.user.js".to_string(), no_scope).is_none());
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
    }
}

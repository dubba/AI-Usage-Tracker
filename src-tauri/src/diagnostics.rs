//! Support diagnostics: a small rotating log file and a copyable report.
//!
//! Everything that reaches the log file or the report goes through [`redact`]
//! first, so a user can paste the report into a bug report without exposing
//! tokens, cookies, email addresses, or their account name. The call sites
//! never log raw provider responses, so redaction is a second line of defense,
//! not the only one.

use crate::state::AppState;
use parking_lot::Mutex;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const LOG_DIR_NAME: &str = "logs";
const LOG_FILE: &str = "app.log";
const ROTATED_LOG_FILE: &str = "app.log.1";
/// The log rotates once it reaches this size, so two files hold at most twice.
const MAX_LOG_BYTES: u64 = 256 * 1024;
const MAX_LINE_CHARS: usize = 1000;
/// How many recent log lines the report includes.
const REPORT_LOG_LINES: usize = 200;
const REDACTED: &str = "[redacted]";

static LOG_DIR: OnceLock<PathBuf> = OnceLock::new();
/// The open log file, kept between lines so a line costs one write instead of a size check, an
/// open and a write. Its lock also serializes writers and clearing.
static WRITER: Mutex<Option<OpenLog>> = Mutex::new(None);

struct OpenLog {
    dir: PathBuf,
    file: fs::File,
    /// Bytes in the file, counted as lines are written.
    len: u64,
}

/// Starts writing the log file under `data_dir`. Until this runs (or if the
/// folder cannot be created) messages still go to stderr.
pub fn init(data_dir: &Path) {
    let dir = data_dir.join(LOG_DIR_NAME);
    if crate::platform::fs_util::ensure_private_dir(&dir).is_ok() {
        let _ = LOG_DIR.set(dir);
    }
}

/// Routine events worth a line in Copy Diagnostics: the desktop updater, Sync Devices
/// (`pairing::sync_log`), and the startup and refresh timing lines (`perf`).
pub fn info(message: &str) {
    log("INFO", message);
}

/// Like [`info`], but only when `message` differs from the last one logged under `key` in this
/// process. For lines a refresh would otherwise repeat unchanged every few minutes. The key stays
/// in memory only; it never reaches the log.
pub fn info_on_change(key: &str, message: &str) {
    if changed_since_last(key, message) {
        info(message);
    }
}

fn changed_since_last(key: &str, message: &str) -> bool {
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};
    /// Far above the account limit; reaching it just starts over.
    const MAX_KEYS: usize = 512;
    static LAST: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    let mut hasher = DefaultHasher::new();
    message.hash(&mut hasher);
    let digest = hasher.finish();
    let mut guard = LAST.lock();
    let last = guard.get_or_insert_with(HashMap::new);
    if last.get(key) == Some(&digest) {
        return false;
    }
    if last.len() >= MAX_KEYS {
        last.clear();
    }
    last.insert(key.to_string(), digest);
    true
}

pub fn warn(message: &str) {
    log("WARN", message);
}

pub fn error(message: &str) {
    log("ERROR", message);
}

fn log(level: &str, message: &str) {
    let timestamp = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let line = format_line(level, message, &timestamp);
    eprintln!("{line}");
    if let Some(dir) = LOG_DIR.get() {
        append_line(dir, &line, MAX_LOG_BYTES);
    }
}

/// One redacted, single-line, length-bounded log entry.
fn format_line(level: &str, message: &str, timestamp: &str) -> String {
    let mut message = redact(message).replace(['\r', '\n'], " ");
    if let Some((index, _)) = message.char_indices().nth(MAX_LINE_CHARS) {
        message.truncate(index);
        message.push('…');
    }
    format!("{timestamp} {level} {message}")
}

fn append_line(dir: &Path, line: &str, max_bytes: u64) {
    let mut held = WRITER.lock();
    // Another folder (only tests log to more than one) starts over; a full file rotates.
    if held
        .as_ref()
        .is_some_and(|open| open.dir != dir || open.len >= max_bytes)
    {
        *held = None;
    }
    if held.is_none() {
        let path = dir.join(LOG_FILE);
        if fs::metadata(&path).is_ok_and(|meta| meta.len() >= max_bytes) {
            // Replaces any previous rotated file.
            let _ = fs::rename(&path, dir.join(ROTATED_LOG_FILE));
        }
        *held = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()
            .map(|file| OpenLog {
                dir: dir.to_path_buf(),
                len: file.metadata().map_or(0, |meta| meta.len()),
                file,
            });
    }
    if let Some(open) = held.as_mut() {
        let entry = format!("{line}\n");
        // One write per line, not buffered, so a crash loses nothing already logged.
        if open.file.write_all(entry.as_bytes()).is_ok() {
            open.len += entry.len() as u64;
        } else {
            // Reopened with the next line (the file may have been removed).
            *held = None;
        }
    }
}

/// Deletes the log files. Later messages start a new one.
pub fn clear_log() -> Result<(), String> {
    LOG_DIR.get().map_or(Ok(()), |dir| clear_log_in(dir))
}

fn clear_log_in(dir: &Path) -> Result<(), String> {
    let mut held = WRITER.lock();
    // Closed first: the next line opens a new file.
    *held = None;
    for name in [LOG_FILE, ROTATED_LOG_FILE] {
        match fs::remove_file(dir.join(name)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("Unable to delete the app log: {error}"))
            }
            _ => {}
        }
    }
    Ok(())
}

/// The last `count` log lines, oldest first, across the rotated file and the
/// current one.
fn recent_lines(dir: &Path, count: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for name in [ROTATED_LOG_FILE, LOG_FILE] {
        if let Ok(text) = fs::read_to_string(dir.join(name)) {
            lines.extend(text.lines().map(str::to_string));
        }
    }
    let skip = lines.len().saturating_sub(count);
    lines.split_off(skip)
}

/// A plain-text report for a bug report. Contains no tokens, emails, or
/// account names: only versions, settings, and per-account status.
/// One entry per usage bar: its id, the remaining percentage and whether the
/// provider sent a reset time (never the time itself). Shows why a card reads
/// "Starts on first use" or has no countdown.
fn describe_windows(windows: &[crate::model::UsageWindow]) -> String {
    if windows.is_empty() {
        return "none".into();
    }
    windows
        .iter()
        .map(|window| {
            format!(
                "{} {} reset={}",
                window.id,
                window
                    .remaining_percent
                    .map_or("n/a".to_string(), |value| format!("{}%", value.round())),
                if window.resets_at.is_some() {
                    "yes"
                } else {
                    "no"
                },
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn build_report(
    app_version: &str,
    state: Option<&AppState>,
    startup_issue: Option<&str>,
) -> String {
    let mut report = String::new();
    let mut line = |text: String| {
        report.push_str(&text);
        report.push('\n');
    };
    line("AI Usage Tracker diagnostics".into());
    line(format!(
        "Generated: {}",
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    ));
    line(format!(
        "Version: {app_version} ({} {})",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    line(format!(
        "Startup: {}",
        startup_issue.unwrap_or("started normally")
    ));

    match state {
        None => line("The app state is not available.".into()),
        Some(state) => {
            let settings = state.settings.get();
            line(format!(
                "Settings: refresh every {} min, automatic updates {}, beta releases {}, start at login {}",
                settings.account_refresh_minutes,
                on_off(settings.automatic_updates_enabled),
                on_off(settings.include_beta_updates),
                on_off(settings.autostart_enabled),
            ));
            let accounts = state.store.list();
            line(format!("Accounts: {}", accounts.len()));
            for account in accounts {
                let usage = account.last_usage.as_ref();
                line(format!(
                    "- {} {} | sign-in needed: {} | data: {} | fetched: {} | plan: {} | error: {}",
                    account.provider,
                    account.id,
                    if account.auth_required { "yes" } else { "no" },
                    usage.map_or("none".to_string(), |usage| format!("{:?}", usage.freshness)),
                    usage.map_or("never", |usage| usage.fetched_at.as_str()),
                    account.plan.as_deref().unwrap_or("unknown"),
                    account.last_error.as_deref().unwrap_or("none"),
                ));
                if let Some(usage) = usage {
                    line(format!("  windows: {}", describe_windows(&usage.windows)));
                }
            }
        }
    }

    line(format!("Recent log (up to {REPORT_LOG_LINES} lines):"));
    match LOG_DIR.get() {
        Some(dir) => {
            let lines = recent_lines(dir, REPORT_LOG_LINES);
            if lines.is_empty() {
                line("(empty)".into());
            }
            for entry in lines {
                line(entry);
            }
        }
        None => line("(logging has not started)".into()),
    }
    redact(&report)
}

fn on_off(value: bool) -> &'static str {
    if value {
        "on"
    } else {
        "off"
    }
}

// ---------------------------------------------------------------------------
// Redaction
// ---------------------------------------------------------------------------

/// Field names whose values are secrets. Matched case-insensitively, at a word
/// boundary, followed by `=` or `:` (plain, or as a JSON key).
const SENSITIVE_KEYS: &[&str] = &[
    "access_token",
    "refresh_token",
    "id_token",
    "client_secret",
    "code_verifier",
    "authorization",
    "set-cookie",
    "cookie",
    "password",
    "api_key",
    "api-key",
    "apikey",
    "secret",
    "token",
];

/// Query parameters that carry an OAuth authorization code or state, an API key, a session, a
/// signature or other credentials. Redacted only in query-string form (`?code=…`, `&key=…`), so
/// prose such as "status code: 404", "state: waiting" or "key: weekly" is left alone.
const QUERY_SENSITIVE_KEYS: &[&str] = &["code", "state", "key", "session", "sig", "auth"];

/// Keys whose value is the rest of the line (headers with spaces and `;`).
const LINE_VALUED_KEYS: &[&str] = &["authorization", "set-cookie", "cookie"];

/// Removes anything that could identify the user or unlock an account from a
/// piece of text: secret fields, bearer tokens, JWTs and other long opaque
/// strings, email addresses, and the user's home folder name.
pub fn redact(text: &str) -> String {
    let text = redact_home_folders(text);
    let text = redact_secret_fields(&text);
    let text = redact_bearer_tokens(&text);
    redact_tokens(&text)
}

/// Error text for a command's `Err`, which the page shows to the user. Tauri and
/// IO errors routinely include absolute paths (with the user's home folder name)
/// and other detail the page does not need, so the text goes through [`redact`]
/// and is capped in length.
pub fn command_error(error: impl std::fmt::Display) -> String {
    const MAX_CHARS: usize = 300;
    let text = redact(&error.to_string());
    match text.char_indices().nth(MAX_CHARS) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text,
    }
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Where the value of a sensitive field starts and ends, if `from` (just after
/// the key) is followed by a separator and a non-empty value.
fn secret_value_span(text: &str, from: usize, to_end_of_line: bool) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut index = from;
    // A JSON key's closing quote.
    if index < len && (bytes[index] == b'"' || bytes[index] == b'\'') {
        index += 1;
    }
    while index < len && bytes[index] == b' ' {
        index += 1;
    }
    if index >= len || (bytes[index] != b'=' && bytes[index] != b':') {
        return None;
    }
    index += 1;
    while index < len && bytes[index] == b' ' {
        index += 1;
    }
    if index >= len {
        return None;
    }
    let quote = match bytes[index] {
        q @ (b'"' | b'\'') => {
            index += 1;
            Some(q)
        }
        _ => None,
    };
    let start = index;
    let end = if let Some(quote) = quote {
        bytes[start..]
            .iter()
            .position(|&byte| byte == quote)
            .map_or(len, |offset| start + offset)
    } else if to_end_of_line {
        bytes[start..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(len, |offset| start + offset)
    } else {
        bytes[start..]
            .iter()
            .position(|&byte| {
                byte.is_ascii_whitespace()
                    || matches!(byte, b'&' | b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
            })
            .map_or(len, |offset| start + offset)
    };
    (end > start).then_some((start, end))
}

fn redact_secret_fields(text: &str) -> String {
    // ASCII lowercasing keeps every byte offset, so positions carry over.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    'scan: while index < text.len() {
        let at_word_start = index == 0 || !is_word_byte(lower.as_bytes()[index - 1]);
        if at_word_start {
            let in_query = index > 0 && matches!(lower.as_bytes()[index - 1], b'?' | b'&');
            let query_keys = QUERY_SENSITIVE_KEYS
                .iter()
                .filter(|key| in_query && lower.as_bytes().get(index + key.len()) == Some(&b'='));
            for key in SENSITIVE_KEYS.iter().chain(query_keys) {
                if lower[index..].starts_with(key) {
                    let to_end_of_line = LINE_VALUED_KEYS.contains(key);
                    if let Some((start, end)) =
                        secret_value_span(text, index + key.len(), to_end_of_line)
                    {
                        out.push_str(&text[index..start]);
                        out.push_str(REDACTED);
                        // Already redacted (a second pass): step over the
                        // marker as a whole instead of cutting it at `]`.
                        index = if text[start..].starts_with(REDACTED) {
                            start + REDACTED.len()
                        } else {
                            end
                        };
                        continue 'scan;
                    }
                }
            }
        }
        let ch = text[index..]
            .chars()
            .next()
            .expect("index is on a boundary");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn redact_bearer_tokens(text: &str) -> String {
    const MARKER: &str = "bearer ";
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(found) = lower[index..].find(MARKER) {
        let start = index + found;
        let value_start = start + MARKER.len();
        let value_end = text[value_start..]
            .find(char::is_whitespace)
            .map_or(text.len(), |offset| value_start + offset);
        out.push_str(&text[index..value_start]);
        if value_end > value_start && &text[value_start..value_end] != REDACTED {
            out.push_str(REDACTED);
        } else {
            out.push_str(&text[value_start..value_end]);
        }
        index = value_end;
    }
    out.push_str(&text[index..]);
    out
}

fn redact_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() {
            out.push_str(&redact_word(&token));
            token.clear();
            out.push(ch);
        } else {
            token.push(ch);
        }
    }
    out.push_str(&redact_word(&token));
    out
}

/// One whitespace-separated word. A URL is a single word, and a secret inside it (a path
/// segment, a query value under a name not listed above) would hide in the whole, so a word
/// with URL delimiters is checked piece by piece between them.
fn redact_word(word: &str) -> String {
    const URL_DELIMITERS: &[char] = &['?', '&', '=', '#', '/'];
    let whole = redact_token(word);
    if whole != word || !word.contains(URL_DELIMITERS) {
        return whole;
    }
    let mut out = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(at) = rest.find(URL_DELIMITERS) {
        out.push_str(&redact_token(&rest[..at]));
        let delimiter = rest[at..].chars().next().expect("found a delimiter");
        out.push(delimiter);
        rest = &rest[at + delimiter.len_utf8()..];
    }
    out.push_str(&redact_token(rest));
    out
}

fn redact_token(token: &str) -> String {
    let core = token.trim_matches(|c: char| {
        matches!(
            c,
            '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';' | ':' | '.'
        )
    });
    if core.is_empty() || core == REDACTED {
        return token.to_string();
    }
    let replacement = if let Some(masked) = mask_email(core) {
        masked
    } else if is_jwt(core) || is_opaque_secret(core) {
        REDACTED.to_string()
    } else {
        return token.to_string();
    };
    token.replacen(core, &replacement, 1)
}

/// `someone@example.com` becomes `s***@example.com`: enough to tell accounts
/// apart in a report without naming the person.
fn mask_email(value: &str) -> Option<String> {
    let (local, domain) = value.split_once('@')?;
    let first = local.chars().next()?;
    if domain.contains('@') || !domain.contains('.') || domain.starts_with('.') {
        return None;
    }
    Some(format!("{first}***@{domain}"))
}

fn is_jwt(value: &str) -> bool {
    value.starts_with("eyJ") && value.matches('.').count() >= 2
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// A long run of token characters with digits or mixed case: an API key,
/// session id, or base64 secret. Account ids (UUIDs), URLs, and file paths
/// are deliberately left alone: they are useful in a report and not secret.
fn is_opaque_secret(value: &str) -> bool {
    value.len() >= 32
        && !value.starts_with('/')
        && !is_uuid(value)
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+' | b'/' | b'=' | b'.')
        })
        && (value.bytes().any(|byte| byte.is_ascii_digit())
            || (value.bytes().any(|byte| byte.is_ascii_uppercase())
                && value.bytes().any(|byte| byte.is_ascii_lowercase())))
}

/// Replaces the user name in home-folder paths (`/Users/name/...`,
/// `/home/name/...`, `C:\Users\name\...`) with `~`.
fn redact_home_folders(text: &str) -> String {
    let mut text = text.to_string();
    for marker in ["/Users/", "/home/", "\\Users\\"] {
        text = replace_folder_after(&text, marker);
    }
    for variable in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(variable) {
            // Skip trivial values such as "/" that would mangle everything.
            if home.len() > 3 {
                text = replace_ignoring_ascii_case(&text, &home, "~");
            }
        }
    }
    text
}

/// `text` with every occurrence of `needle` replaced, ignoring ASCII case: Windows paths come
/// back as `C:\Users\Name` or `c:\users\name` depending on the API that wrote them.
fn replace_ignoring_ascii_case(text: &str, needle: &str, replacement: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(found) = lower[index..].find(&needle) {
        out.push_str(&text[index..index + found]);
        out.push_str(replacement);
        index += found + needle.len();
    }
    out.push_str(&text[index..]);
    out
}

fn replace_folder_after(text: &str, marker: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    // ASCII lowercasing keeps byte offsets, so a match in the lowercase copy is one in `rest`.
    let marker_lower = marker.to_ascii_lowercase();
    while let Some(found) = rest.to_ascii_lowercase().find(&marker_lower) {
        out.push_str(&rest[..found]);
        let after = &rest[found + marker.len()..];
        let name_end = after
            .find(|c: char| matches!(c, '/' | '\\' | ' ' | '"' | '\'') || c.is_whitespace())
            .unwrap_or(after.len());
        if name_end == 0 {
            // "/Users/" with nothing after it: keep it as written.
            out.push_str(marker);
        } else {
            out.push('~');
        }
        rest = &after[name_end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;

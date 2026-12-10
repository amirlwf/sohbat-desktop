//! Smart local logging: structured JSON lines, bounded size, redacted.
//! Passwords, tokens and secrets are never written to disk.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1_000_000;
static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init(dir: PathBuf) {
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut slot) = LOG_PATH.lock() {
        *slot = Some(dir.join("sohbat.log"));
    }
    log("info", "app_start", "SohBat 0.1 desktop (Tauri) started");
}

pub fn log_dir() -> Option<PathBuf> {
    LOG_PATH.lock().ok().and_then(|slot| {
        slot.as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    })
}

/// Redacts values that look like credentials. Pure function, unit tested.
pub fn redact(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut redact_next = false;
    for token in input.split_inclusive(|c: char| c.is_whitespace() || c == '&' || c == ';') {
        if redact_next {
            out.push_str("[redacted]");
            if token.ends_with([' ', '\t', '&', ';']) { out.push(token.chars().last().unwrap()); }
            redact_next = token.to_ascii_lowercase().contains("bearer");
            continue;
        }
        let lower = token.to_ascii_lowercase();
        let sensitive = [
            "password",
            "passwd",
            "token",
            "secret",
            "authorization",
            "bearer ",
            "api_key",
            "apikey",
            "invite",
        ]
        .iter()
        .any(|k| lower.contains(k));
        if sensitive {
            if let Some(eq) = token.find(['=', ':']) {
                out.push_str(&token[..=eq]);
                out.push_str("[redacted]");
                redact_next = token[eq + 1..].trim().is_empty();
                if token.ends_with([' ', '\t', '&', ';']) {
                    out.push(token.chars().last().unwrap());
                }
                continue;
            }
            out.push_str("[redacted]");
            continue;
        }
        out.push_str(token);
    }
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn log(level: &str, event: &str, message: &str) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!(
        "{{\"ts\":{},\"level\":\"{}\",\"service\":\"sohbat-desktop\",\"version\":\"0.1\",\"event\":\"{}\",\"message\":\"{}\"}}\n",
        ts,
        json_escape(level),
        json_escape(event),
        json_escape(&redact(message))
    );
    eprint!("{line}");
    let path = match LOG_PATH.lock() {
        Ok(slot) => slot.clone(),
        Err(_) => None,
    };
    if let Some(path) = path {
        if fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
            let rotated = path.with_extension("log.1");
            let _ = fs::rename(&path, rotated);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_password_and_token_values() {
        assert_eq!(redact("password=hunter2 ok"), "password=[redacted] ok");
        assert!(!redact("token: abc123").contains("abc123"));
        assert!(!redact("Authorization: Bearer xyz").contains("xyz"));
    }

    #[test]
    fn keeps_normal_messages() {
        assert_eq!(
            redact("call connected channel=main"),
            "call connected channel=main"
        );
    }

    #[test]
    fn escapes_json() {
        assert_eq!(json_escape("a\"b\\c"), "a\\\"b\\\\c");
    }
}

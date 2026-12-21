//! Turning sizes, times, modes and errors into short interface text.

use chrono::{DateTime, Local, Utc};
use moorline_api::KError;
use moorline_api::sftp::FileKind;
use rust_i18n::t;

const UNIT_STEP: f64 = 1024.0;
const UNIT_KEYS: [&str; 5] = [
    "units.b",
    "units.kib",
    "units.mib",
    "units.gib",
    "units.tib",
];

/// `512 B`, `1.5 KB`, `12 MB` (steps of 1024, one decimal below 10).
pub fn bytes(n: u64) -> String {
    let mut value = n as f64;
    let mut unit = 0;
    while value >= UNIT_STEP && unit + 1 < UNIT_KEYS.len() {
        value /= UNIT_STEP;
        unit += 1;
    }
    let number = if unit == 0 || value >= 10.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    format!("{number} {}", t!(UNIT_KEYS[unit]))
}

/// `3.2 MB/s`.
pub fn speed(bytes_per_sec: u64) -> String {
    t!("units.per_second", size = bytes(bytes_per_sec)).into_owned()
}

/// Local time, minutes precision: `2026-12-20 14:02`, or `today 14:02`.
pub fn date(at: DateTime<Utc>) -> String {
    date_seen_at(at, Local::now())
}

fn date_seen_at(at: DateTime<Utc>, now: DateTime<Local>) -> String {
    let local = at.with_timezone(&Local);
    if local.date_naive() == now.date_naive() {
        t!("units.today", time = local.format("%H:%M")).into_owned()
    } else {
        local.format("%Y-%m-%d %H:%M").to_string()
    }
}

/// `drwxr-xr-x` from the kind and the permission bits (setuid, setgid and sticky shown as
/// `s`/`S` and `t`/`T` like `ls`).
pub fn mode(kind: &FileKind, mode: u32) -> String {
    let kind = match kind {
        FileKind::Dir => 'd',
        FileKind::Symlink => 'l',
        FileKind::File | FileKind::Other => '-',
    };
    let mut text = String::with_capacity(10);
    text.push(kind);
    for (shift, special, special_char) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        let bits = (mode >> shift) & 0o7;
        text.push(if bits & 0o4 != 0 { 'r' } else { '-' });
        text.push(if bits & 0o2 != 0 { 'w' } else { '-' });
        let exec = bits & 0o1 != 0;
        text.push(match (mode & special != 0, exec) {
            (true, true) => special_char,
            (true, false) => special_char.to_ascii_uppercase(),
            (false, true) => 'x',
            (false, false) => '-',
        });
    }
    text
}

/// One line for an error, in the interface language. Messages from the core never hold
/// secrets (`KError` contract), so the detail is shown as is.
pub fn error(error: &KError) -> String {
    let text = match error {
        KError::NotFound(what) => t!("error.not_found", what = what),
        KError::VaultLocked => t!("error.vault_locked"),
        KError::AuthFailed(detail) => t!("error.auth_failed", detail = detail),
        KError::HostKeyRejected { host } => t!("error.host_key_rejected", host = host),
        KError::Connection(detail) => t!("error.connection", detail = detail),
        KError::Disconnected => t!("error.disconnected"),
        KError::Timeout { secs } => t!("error.timeout", secs = secs),
        KError::Remote(detail) => t!("error.remote", detail = detail),
        KError::Sftp(detail) => t!("error.sftp", detail = detail),
        KError::Io(detail) => t!("error.io", detail = detail),
        KError::Invalid(detail) => t!("error.invalid", detail = detail),
        KError::Conflict(detail) => t!("error.conflict", detail = detail),
        KError::Unsupported(detail) => t!("error.unsupported", detail = detail),
        KError::Cancelled => t!("error.cancelled"),
        KError::PolicyDenied(_)
        | KError::UserDenied
        | KError::ApprovalTimeout { .. }
        | KError::Ambiguous { .. }
        | KError::Internal(_) => t!("error.internal", detail = error.to_string()),
    };
    text.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_steps_of_1024() {
        rust_i18n::set_locale("en");
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(20 * 1024 * 1024), "20 MB");
        assert_eq!(bytes(u64::MAX), "16777216 TB");
        assert_eq!(speed(2048), "2.0 KB/s");
    }

    #[test]
    fn only_today_is_named_today() {
        rust_i18n::set_locale("en");
        let now = Local::now();
        let seen = |at: DateTime<Local>| date_seen_at(at.with_timezone(&Utc), now);
        assert_eq!(seen(now), format!("today {}", now.format("%H:%M")));
        let earlier = now - chrono::Duration::days(2);
        assert_eq!(seen(earlier), earlier.format("%Y-%m-%d %H:%M").to_string());
        let ahead = now + chrono::Duration::days(1);
        assert_eq!(seen(ahead), ahead.format("%Y-%m-%d %H:%M").to_string());
    }

    #[test]
    fn modes_read_like_ls() {
        assert_eq!(mode(&FileKind::Dir, 0o755), "drwxr-xr-x");
        assert_eq!(mode(&FileKind::File, 0o644), "-rw-r--r--");
        assert_eq!(mode(&FileKind::Symlink, 0o777), "lrwxrwxrwx");
        assert_eq!(mode(&FileKind::File, 0o4755), "-rwsr-xr-x");
        assert_eq!(mode(&FileKind::File, 0o2644), "-rw-r-Sr--");
        assert_eq!(mode(&FileKind::Dir, 0o1777), "drwxrwxrwt");
    }

    #[test]
    fn errors_name_what_went_wrong() {
        rust_i18n::set_locale("en");
        let text = error(&KError::Timeout { secs: 30 });
        assert!(text.contains("30"), "{text}");
        let text = error(&KError::NotFound("/srv/x".into()));
        assert!(text.contains("/srv/x"), "{text}");
    }
}

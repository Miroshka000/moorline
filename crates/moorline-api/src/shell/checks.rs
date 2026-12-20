//! The rules behind the validated types in `validated.rs`.

use super::invalid;
use crate::KResult;
use chrono::{DateTime, NaiveDate, NaiveDateTime};

/// Longest identifier the checks accept.
const MAX_IDENT_LEN: usize = 255;
/// Longest remote path.
const MAX_PATH_LEN: usize = 4096;
/// Longest relative age, e.g. `9999999m`.
const MAX_RELATIVE_AGE_LEN: usize = 8;

/// Letters, digits and `:-_.@`, plus `\xNN` escapes as `systemd-escape` writes them, starting
/// with a letter or digit (so the root units `-.mount` and `-.slice` are not accepted).
pub(super) fn systemd_unit(unit: &str) -> KResult<()> {
    identifier(unit, "systemd unit", char::is_ascii_alphanumeric, |c| {
        c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.' | '\\' | '@')
    })?;
    let escapes_ok = unit.split('\\').skip(1).all(|after| {
        after.starts_with('x')
            && after
                .get(1..3)
                .is_some_and(|hex| hex.chars().all(|c| c.is_ascii_hexdigit()))
    });
    if escapes_ok {
        Ok(())
    } else {
        Err(invalid(
            "systemd unit",
            "has a `\\` that is not a `\\xNN` escape",
        ))
    }
}

/// `[a-zA-Z0-9][a-zA-Z0-9_.-]*`: container names and ids, compose service names.
pub(super) fn docker_name(name: &str) -> KResult<()> {
    identifier(name, "docker name", char::is_ascii_alphanumeric, |c| {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
    })
}

/// `[registry[:port]/]name[:tag][@digest]` from letters, digits and `._-/:@`.
pub(super) fn image_ref(image: &str) -> KResult<()> {
    identifier(image, "image", char::is_ascii_alphanumeric, |c| {
        c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':' | '@')
    })
}

/// `[A-Za-z_][A-Za-z0-9_]*`.
pub(super) fn env_name(name: &str) -> KResult<()> {
    identifier(
        name,
        "environment variable name",
        |c| c.is_ascii_alphabetic() || *c == '_',
        |c| c.is_ascii_alphanumeric() || c == '_',
    )
}

/// A relative age (`45s`, `30m`, `2h`, `1d`), a date, a date and time, or RFC 3339.
pub(super) fn since(value: &str) -> KResult<()> {
    let relative = value.len() <= MAX_RELATIVE_AGE_LEN
        && value
            .strip_suffix(['s', 'm', 'h', 'd'])
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if relative
        || DateTime::parse_from_rfc3339(value).is_ok()
        || NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M").is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok()
    {
        return Ok(());
    }
    Err(invalid(
        "since",
        "must be like 30m, 2h, 1d, 2026-12-20, 2026-12-20 14:05 or RFC 3339",
    ))
}

/// Starts with `/`, no NUL, CR or LF, at most 4096 bytes.
pub(super) fn remote_path(path: &str) -> KResult<()> {
    if path.len() > MAX_PATH_LEN {
        return Err(invalid("path", "is too long"));
    }
    if !path.starts_with('/') {
        return Err(invalid("path", "must be absolute"));
    }
    if path.contains(['\0', '\n', '\r']) {
        return Err(invalid("path", "contains NUL or a line break"));
    }
    Ok(())
}

/// ASCII from `rest`, starting with a `first` character, never longer than `MAX_IDENT_LEN`.
fn identifier(
    value: &str,
    what: &str,
    first: impl Fn(&char) -> bool,
    rest: impl Fn(char) -> bool,
) -> KResult<()> {
    if value.len() > MAX_IDENT_LEN {
        return Err(invalid(what, "is too long"));
    }
    if !value.chars().next().is_some_and(|c| first(&c)) {
        return Err(invalid(
            what,
            "is empty or starts with a character that is not allowed",
        ));
    }
    if !value.chars().all(rest) {
        return Err(invalid(what, "has characters that are not allowed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_corpus;

    #[test]
    fn checks_accept_ordinary_names() {
        for unit in [
            "nginx.service",
            "getty@tty1.service",
            "dev-sda1.device",
            "a\\x2db.mount",
        ] {
            assert!(systemd_unit(unit).is_ok(), "{unit}");
        }
        for name in ["web", "app_1", "3f2a9c01", "compose-web-1"] {
            assert!(docker_name(name).is_ok(), "{name}");
        }
        for image in [
            "nginx",
            "ghcr.io/org/app:1.2.3",
            "localhost:5000/app@sha256:ab12",
        ] {
            assert!(image_ref(image).is_ok(), "{image}");
        }
        for name in ["LANG", "_X1", "lc_all"] {
            assert!(env_name(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn checks_reject_injections_options_and_junk() {
        let too_long = "a".repeat(MAX_IDENT_LEN + 1);
        let junk = test_corpus::all()
            .map(str::to_owned)
            .chain(["".to_owned(), too_long])
            .collect::<Vec<_>>();
        for value in &junk {
            assert!(systemd_unit(value).is_err(), "unit {value:?}");
            assert!(docker_name(value).is_err(), "docker name {value:?}");
            assert!(image_ref(value).is_err(), "image {value:?}");
            assert!(env_name(value).is_err(), "env {value:?}");
        }
        assert!(env_name("1X").is_err());
        assert!(env_name("A-B").is_err());
        assert!(systemd_unit("-.mount").is_err());
        for unit in [r"a\x2", r"a\y2d", r"a\"] {
            assert!(systemd_unit(unit).is_err(), "{unit}");
        }
    }

    #[test]
    fn since_accepts_ages_dates_and_rfc3339() {
        for value in [
            "45s",
            "30m",
            "2h",
            "1d",
            "2026-12-20",
            "2026-12-20 14:05",
            "2026-12-20 14:05:09",
            "2026-12-20T14:05:09Z",
            "2026-12-20T14:05:09+03:00",
        ] {
            assert!(since(value).is_ok(), "{value}");
        }
        for value in [
            "",
            "m",
            "30",
            "30 m",
            "-1h",
            "1w",
            "999999999m",
            "yesterday; reboot",
            "$(id)",
        ] {
            assert!(since(value).is_err(), "{value:?}");
        }
    }

    #[test]
    fn remote_path_must_be_absolute_and_single_line() {
        assert!(remote_path("/var/log/syslog").is_ok());
        assert!(remote_path("/srv/a b/c").is_ok());
        for path in ["", "var/log", "/a\nb", "/a\rb", "/a\0b"] {
            assert!(remote_path(path).is_err(), "{path:?}");
        }
        assert!(remote_path(&format!("/{}", "a".repeat(MAX_PATH_LEN))).is_err());
    }
}

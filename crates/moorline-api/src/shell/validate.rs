use super::invalid;
use crate::KResult;
use chrono::{DateTime, NaiveDate, NaiveDateTime};

/// Longest identifier the validators accept.
const MAX_IDENT_LEN: usize = 255;
/// Longest remote path [`remote_path`] accepts.
const MAX_PATH_LEN: usize = 4096;
/// Longest relative age [`since`] accepts, e.g. `9999999m`.
const MAX_RELATIVE_AGE_LEN: usize = 8;

/// A systemd unit: letters, digits and `:-_.\@`, not starting with `-`
/// (so the root units `-.mount` and `-.slice` are not accepted).
pub fn systemd_unit(unit: &str) -> KResult<&str> {
    identifier(unit, "systemd unit", |c| {
        c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.' | '\\' | '@')
    })
}

/// A docker container name or id: `[a-zA-Z0-9][a-zA-Z0-9_.-]*`.
pub fn docker_container(container: &str) -> KResult<&str> {
    identifier(container, "container", |c| {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
    })
}

/// A docker image reference: `[registry[:port]/]name[:tag][@digest]`, from letters, digits and
/// `._-/:@`, starting with a letter or digit.
pub fn image_ref(image: &str) -> KResult<&str> {
    identifier(image, "image", |c| {
        c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':' | '@')
    })
}

/// An environment variable name: `[A-Za-z_][A-Za-z0-9_]*`.
pub fn env_name(name: &str) -> KResult<&str> {
    let first_ok = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if !first_ok || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(invalid(
            "environment variable name",
            "is not [A-Za-z_][A-Za-z0-9_]*",
        ));
    }
    if name.len() > MAX_IDENT_LEN {
        return Err(invalid("environment variable name", "is too long"));
    }
    Ok(name)
}

/// A `since` value: a relative age (`45s`, `30m`, `2h`, `1d`), a date (`2026-12-20`), a date and
/// time (`2026-12-20 14:05[:09]`) or RFC 3339. `moorline-agent` rewrites it for each tool.
pub fn since(value: &str) -> KResult<&str> {
    let relative = value
        .strip_suffix(['s', 'm', 'h', 'd'])
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        && value.len() <= MAX_RELATIVE_AGE_LEN;
    let absolute = DateTime::parse_from_rfc3339(value).is_ok()
        || NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M").is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok();
    if relative || absolute {
        Ok(value)
    } else {
        Err(invalid(
            "since",
            "must be like 30m, 2h, 1d, 2026-12-20, 2026-12-20 14:05 or RFC 3339",
        ))
    }
}

/// An absolute remote path: starts with `/`, no NUL, CR or LF, at most 4096 bytes.
pub fn remote_path(path: &str) -> KResult<&str> {
    if !path.starts_with('/') {
        return Err(invalid("path", "must be absolute"));
    }
    if path.contains(['\0', '\n', '\r']) {
        return Err(invalid("path", "contains NUL or a line break"));
    }
    if path.len() > MAX_PATH_LEN {
        return Err(invalid("path", "is too long"));
    }
    Ok(path)
}

/// An identifier from `allowed` ASCII characters that starts with a letter or digit,
/// so it can never be read as an option.
fn identifier<'a>(value: &'a str, what: &str, allowed: impl Fn(char) -> bool) -> KResult<&'a str> {
    let Some(first) = value.chars().next() else {
        return Err(invalid(what, "is empty"));
    };
    if value.len() > MAX_IDENT_LEN {
        return Err(invalid(what, "is too long"));
    }
    if !first.is_ascii_alphanumeric() || !value.chars().all(allowed) {
        return Err(invalid(what, "has characters that are not allowed"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_corpus;

    #[test]
    fn validators_accept_ordinary_names() {
        for unit in [
            "nginx.service",
            "getty@tty1.service",
            "dev-sda1.device",
            "a\\x2db.mount",
        ] {
            assert_eq!(systemd_unit(unit).unwrap(), unit);
        }
        for container in ["web", "app_1", "3f2a9c01", "compose-web-1"] {
            assert_eq!(docker_container(container).unwrap(), container);
        }
        for image in [
            "nginx",
            "ghcr.io/org/app:1.2.3",
            "localhost:5000/app@sha256:ab12",
        ] {
            assert_eq!(image_ref(image).unwrap(), image);
        }
        for name in ["LANG", "_X1", "lc_all"] {
            assert_eq!(env_name(name).unwrap(), name);
        }
    }

    #[test]
    fn validators_reject_injections_options_and_junk() {
        let too_long = "a".repeat(MAX_IDENT_LEN + 1);
        let junk = test_corpus::all()
            .map(str::to_owned)
            .chain(["".to_owned(), too_long])
            .collect::<Vec<_>>();
        for value in &junk {
            assert!(systemd_unit(value).is_err(), "unit {value:?}");
            assert!(docker_container(value).is_err(), "container {value:?}");
            assert!(image_ref(value).is_err(), "image {value:?}");
            assert!(env_name(value).is_err(), "env {value:?}");
        }
        assert!(env_name("1X").is_err());
        assert!(env_name("A-B").is_err());
        assert!(systemd_unit("-.mount").is_err());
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
            assert_eq!(since(value).unwrap(), value);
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

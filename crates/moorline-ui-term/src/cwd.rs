//! The shell's working directory from OSC 7 reports.

/// The directory an OSC 7 report names: the path of `file://host/path`, or the path alone when
/// the model already dropped the scheme; percent-decoded either way (OSC 7 sends a URL). `None`
/// for an empty path, a broken escape or control characters.
pub(crate) fn parse_working_directory(report: &str) -> Option<String> {
    let encoded = match report.strip_prefix("file://") {
        Some(rest) => &rest[rest.find('/')?..],
        None => report,
    };
    let path = percent_decode(encoded)?;
    (!path.is_empty() && !path.chars().any(char::is_control)).then_some(path)
}

/// `%XX` escapes decoded as UTF-8; `None` for a broken escape or invalid UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_lose_the_host_and_get_decoded() {
        assert_eq!(
            parse_working_directory("file://web-1/home/deploy/my%20app").as_deref(),
            Some("/home/deploy/my app")
        );
        assert_eq!(
            parse_working_directory("file:///srv/%D0%B4%D0%B0").as_deref(),
            Some("/srv/да")
        );
        assert_eq!(
            parse_working_directory("/var/log").as_deref(),
            Some("/var/log")
        );
        assert_eq!(
            parse_working_directory("/srv/my%20app").as_deref(),
            Some("/srv/my app")
        );
    }

    #[test]
    fn broken_reports_are_dropped() {
        assert_eq!(parse_working_directory("file://host-only"), None);
        assert_eq!(parse_working_directory("file://h/bad%zz"), None);
        assert_eq!(parse_working_directory("file://h/%ff"), None);
        assert_eq!(parse_working_directory("file://h/a%0Ab"), None);
        assert_eq!(parse_working_directory(""), None);
    }
}

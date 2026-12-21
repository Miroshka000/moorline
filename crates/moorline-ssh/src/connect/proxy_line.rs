//! The `ProxyCommand` line: `%h`, `%p`, `%r` filled in, and nothing in them the local shell
//! could read as syntax.

use moorline_api::model::Host;
use moorline_api::{KError, KResult};

/// `%h`, `%p`, `%r` and `%%` replaced as OpenSSH does; other `%` sequences stay as written.
/// The line runs in a local shell, so an address or user that could be read as shell syntax
/// there (`;`, `$(…)`, `&`, quotes…) is `Invalid`, like OpenSSH 9.6 refuses it
/// (CVE-2023-51385).
pub(crate) fn expand(template: &str, host: &Host) -> KResult<String> {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('h') => out.push_str(plain_word("address", &host.address, HOST_CHARS)?),
            Some('p') => out.push_str(&host.port.to_string()),
            Some('r') => out.push_str(plain_word("user", &host.username, USER_CHARS)?),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    Ok(out)
}

/// Besides ASCII letters and digits, what a host name or IP address (IPv6 in brackets) needs.
const HOST_CHARS: &str = ".-_:[]";
/// Besides ASCII letters and digits, what a login name needs (`user@REALM` included).
const USER_CHARS: &str = ".-_@";

/// `value` when every character is a letter, a digit or one of `extra`, and it does not start
/// with `-` (an option to the command); `Invalid` otherwise.
fn plain_word<'a>(what: &str, value: &'a str, extra: &str) -> KResult<&'a str> {
    let plain = |c: char| c.is_ascii_alphanumeric() || extra.contains(c);
    if !value.is_empty() && !value.starts_with('-') && value.chars().all(plain) {
        return Ok(value);
    }
    Err(KError::Invalid(format!(
        "the {what} {value:?} cannot go into ProxyCommand: only letters, digits and {extra} \
         are allowed there"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::new_host;

    #[test]
    fn expands_like_openssh() {
        let mut host = new_host("t", "target-a");
        host.port = 2222;
        host.username = "tester".into();
        assert_eq!(
            expand("ssh -W %h:%p -l %r bastion %% %x %", &host).unwrap(),
            "ssh -W target-a:2222 -l tester bastion % %x %"
        );
        host.address = "[fe80::1]".into();
        host.username = "tester@EXAMPLE.ORG".into();
        assert_eq!(
            expand("%r@%h", &host).unwrap(),
            "tester@EXAMPLE.ORG@[fe80::1]"
        );
    }

    #[test]
    fn shell_syntax_in_the_address_or_user_is_invalid() {
        for address in [
            "127.0.0.1$(touch x)",
            "127.0.0.1&echo i5>f",
            "a;b",
            "a|b",
            "`id`",
            "a b",
            "\"a\"",
            "%PATH%",
            "-oProxyCommand=x",
            "",
        ] {
            let mut host = new_host("t", address);
            assert!(
                matches!(expand("nc %h %p", &host), Err(KError::Invalid(_))),
                "{address:?}"
            );
            host.address = "ok".into();
            host.username = address.into();
            assert!(
                matches!(expand("x %r", &host), Err(KError::Invalid(_))),
                "{address:?}"
            );
            // Not named in the command: not checked.
            assert!(expand("nc ok %p", &host).is_ok());
        }
    }
}

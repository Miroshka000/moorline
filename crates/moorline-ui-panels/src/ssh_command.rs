use moorline_api::ids::HostId;
use moorline_api::model::{Host, ProxySpec};
use moorline_api::shell::quote_posix;

/// Port `ssh` uses without `-p`.
const SSH_PORT: u16 = 22;

/// The `ssh` command that reaches `host` from any terminal, to read and to copy; `all` names its
/// jump hosts. `None` behind a SOCKS5 or HTTP proxy, which plain `ssh` has no option for, and
/// for a text no shell can take (one with a NUL).
pub fn ssh_command(host: &Host, all: &[Host]) -> Option<String> {
    let mut words = vec!["ssh".to_owned()];
    match &host.proxy {
        None => {}
        Some(ProxySpec::Command { command }) => {
            words.extend(["-o".to_owned(), format!("ProxyCommand={command}")]);
        }
        Some(ProxySpec::Socks5(_) | ProxySpec::Http(_)) => return None,
    }
    let jumps: Vec<String> = host
        .jump_hosts
        .iter()
        .filter_map(|id| find(all, *id))
        .map(jump)
        .collect();
    if !jumps.is_empty() {
        words.extend(["-J".to_owned(), jumps.join(",")]);
    }
    if host.port != SSH_PORT {
        words.extend(["-p".to_owned(), host.port.to_string()]);
    }
    words.push(login(host));
    let words: Option<Vec<String>> = words.into_iter().map(quoted_if_needed).collect();
    Some(words?.join(" "))
}

fn find(all: &[Host], id: HostId) -> Option<&Host> {
    all.iter().find(|host| host.id == id)
}

/// `deploy@10.0.1.11`, or the address alone while no user is given.
fn login(host: &Host) -> String {
    if host.username.is_empty() {
        host.address.clone()
    } else {
        format!("{}@{}", host.username, host.address)
    }
}

/// A hop of `-J`: `jump@bastion.example.net:2222`, an IPv6 address in brackets.
fn jump(host: &Host) -> String {
    let address = if host.address.contains(':') {
        format!("[{}]", host.address)
    } else {
        host.address.clone()
    };
    let mut hop = address;
    if !host.username.is_empty() {
        hop = format!("{}@{hop}", host.username);
    }
    if host.port != SSH_PORT {
        hop = format!("{hop}:{}", host.port);
    }
    hop
}

/// A word made only of characters no shell gives a meaning stays readable as it is.
fn quoted_if_needed(word: String) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "@.:,-_/=".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        Some(word)
    } else {
        quote_posix(&word).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::model::ProxyServer;
    use moorline_testkit::fixtures::Fixtures;
    use moorline_testkit::fixtures::ids::{DB_1, STAGING, WEB_1};

    fn command(id: HostId, change: impl FnOnce(&mut Host)) -> Option<String> {
        let hosts = Fixtures::demo().hosts;
        let mut host = find(&hosts, id).expect("a demo host").clone();
        change(&mut host);
        ssh_command(&host, &hosts)
    }

    #[test]
    fn user_port_and_jump_hosts_are_in_the_command() {
        let same = |_: &mut Host| ();
        assert_eq!(
            command(WEB_1, same).as_deref(),
            Some("ssh deploy@10.0.1.11")
        );
        assert_eq!(
            command(STAGING, same).as_deref(),
            Some("ssh -p 2222 deploy@staging.example.net")
        );
        assert_eq!(
            command(DB_1, same).as_deref(),
            Some("ssh -J jump@bastion.example.net admin@10.0.2.21")
        );
    }

    #[test]
    fn what_a_shell_would_read_as_syntax_is_quoted() {
        let odd = command(WEB_1, |host| host.username = "a b;rm".to_owned());
        assert_eq!(odd.as_deref(), Some("ssh 'a b;rm@10.0.1.11'"));
        let proxied = command(WEB_1, |host| {
            host.proxy = Some(ProxySpec::Command {
                command: "ssh -W %h:%p gw".to_owned(),
            });
        });
        assert_eq!(
            proxied.as_deref(),
            Some("ssh -o 'ProxyCommand=ssh -W %h:%p gw' deploy@10.0.1.11")
        );
    }

    #[test]
    fn a_socks_proxy_has_no_plain_command() {
        let server = ProxyServer {
            address: "127.0.0.1".to_owned(),
            port: 1080,
            username: None,
            identity: None,
        };
        assert_eq!(
            command(WEB_1, |host| host.proxy = Some(ProxySpec::Socks5(server))),
            None
        );
    }
}

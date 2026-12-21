use super::danger::is_dangerous;
use super::read_only::is_read_only;
use moorline_api::agent::ToolClass;

/// The class of an `exec` call: `sudo` and danger patterns (in the command or in what it gets on
/// stdin, which a shell would run) are Dangerous, a command from the read-only allowlist is
/// Read, anything else Exec.
pub fn classify_exec(command: &str, stdin: Option<&str>, sudo: bool) -> ToolClass {
    if sudo || is_dangerous(command) || stdin.is_some_and(is_dangerous) {
        ToolClass::Dangerous
    } else if is_read_only(command) {
        ToolClass::Read
    } else {
        ToolClass::Exec
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::test_corpus;

    /// The classification table: command → class (without `sudo`).
    const TABLE: &[(&str, ToolClass)] = &[
        // Read: the allowlist with arguments it accepts.
        ("uptime", ToolClass::Read),
        ("  uptime  ", ToolClass::Read),
        ("df -h", ToolClass::Read),
        ("df -hT /var", ToolClass::Read),
        ("free -m", ToolClass::Read),
        ("uname -a", ToolClass::Read),
        ("whoami", ToolClass::Read),
        ("id deploy", ToolClass::Read),
        ("ps aux", ToolClass::Read),
        ("ps -eo pid,comm,%cpu --sort=-%cpu", ToolClass::Read),
        ("ps -eo pid,etime,user", ToolClass::Read),
        ("ss -tlnp", ToolClass::Read),
        ("ls -la /etc/nginx", ToolClass::Read),
        ("du -sh /var/log", ToolClass::Read),
        ("cat /etc/os-release", ToolClass::Read),
        ("systemctl status nginx", ToolClass::Read),
        (
            "systemctl status nginx.service --no-pager -n 20",
            ToolClass::Read,
        ),
        ("systemctl is-active app.service", ToolClass::Read),
        (
            "systemctl list-units --type=service --state=failed",
            ToolClass::Read,
        ),
        ("systemctl", ToolClass::Read),
        ("journalctl -u nginx -n 50 --no-pager", ToolClass::Read),
        (
            "journalctl -u ssh.service --since=-1h -o short-iso",
            ToolClass::Read,
        ),
        ("docker ps -a", ToolClass::Read),
        ("docker logs --tail 50 web", ToolClass::Read),
        ("docker stats --no-stream", ToolClass::Read),
        ("ip -br a", ToolClass::Read),
        ("ip route get 1.1.1.1", ToolClass::Read),
        ("top -bn1", ToolClass::Read),
        ("vmstat 1 5", ToolClass::Read),
        ("date +%s", ToolClass::Read),
        // Exec: not on the list, a writing option, an unbounded run or shell syntax.
        ("cat /etc/shadow", ToolClass::Exec),
        ("cat ~/.ssh/id_ed25519", ToolClass::Exec),
        ("env", ToolClass::Exec),
        ("ps auxe", ToolClass::Exec),
        ("ps e", ToolClass::Exec),
        ("docker inspect web", ToolClass::Exec),
        ("docker logs -f web", ToolClass::Exec),
        ("journalctl -f", ToolClass::Exec),
        ("journalctl --vacuum-size=1M", ToolClass::Exec),
        ("ss -K dst 10.0.0.1", ToolClass::Exec),
        ("date -s 2020-01-01", ToolClass::Exec),
        ("hostname evil", ToolClass::Exec),
        ("ip addr add 10.0.0.5/24 dev eth0", ToolClass::Exec),
        ("ip link set eth0 down", ToolClass::Exec),
        ("systemctl restart nginx", ToolClass::Exec),
        ("systemctl status nginx; id", ToolClass::Exec),
        ("uptime && whoami", ToolClass::Exec),
        ("uptime\nwhoami", ToolClass::Exec),
        ("LD_PRELOAD=/tmp/x.so uptime", ToolClass::Exec),
        ("./uptime", ToolClass::Exec),
        ("/tmp/uptime", ToolClass::Exec),
        ("top", ToolClass::Exec),
        ("vmstat 1", ToolClass::Exec),
        ("ls $(id)", ToolClass::Exec),
        ("make build", ToolClass::Exec),
        ("echo deployed", ToolClass::Exec),
        ("", ToolClass::Exec),
        // Dangerous: danger patterns, wherever they are.
        ("rm -rf /srv/www", ToolClass::Dangerous),
        ("uptime; reboot", ToolClass::Dangerous),
        ("sudo ls", ToolClass::Dangerous),
        ("systemctl stop nginx", ToolClass::Dangerous),
        ("dd if=/dev/zero of=/dev/sda", ToolClass::Dangerous),
        ("chmod -R 777 /", ToolClass::Dangerous),
        ("psql -c 'drop table users'", ToolClass::Dangerous),
    ];

    #[test]
    fn exec_classification_follows_the_table() {
        for (command, class) in TABLE {
            assert_eq!(classify_exec(command, None, false), *class, "{command:?}");
        }
    }

    #[test]
    fn sudo_and_a_dangerous_stdin_make_any_command_dangerous() {
        assert_eq!(classify_exec("uptime", None, true), ToolClass::Dangerous);
        assert_eq!(
            classify_exec("make build", None, true),
            ToolClass::Dangerous
        );
        let script = Some("cd /srv\nrm -rf old\n");
        assert_eq!(classify_exec("sh", script, false), ToolClass::Dangerous);
        assert_eq!(classify_exec("sh", Some("echo hi"), false), ToolClass::Exec);
    }

    #[test]
    fn the_injection_corpus_is_never_read_only() {
        for input in test_corpus::SHELL_SYNTAX {
            for program in ["uptime", "ls", "systemctl status", "docker logs"] {
                let command = format!("{program} {input}");
                assert_ne!(
                    classify_exec(&command, None, false),
                    ToolClass::Read,
                    "{command:?}"
                );
            }
        }
    }
}

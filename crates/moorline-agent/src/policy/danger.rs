//! Danger patterns: destructive or wide-impact commands anywhere in a command line (`ls; rm -rf
//! /srv` included). The text is read without quotes and backslashes, so `'r'm -rf` is `rm -rf`,
//! and split at shell separators; each piece's program (after `sudo`, `env`, `nohup`… and
//! `VAR=value` prefixes) is checked with its arguments.

use regex::Regex;
use std::sync::LazyLock;

/// Programs that are Dangerous whatever their arguments: power, disks, users, privileges.
const PROGRAMS: &[&str] = &[
    "shutdown", "reboot", "poweroff", "halt", "telinit", "kexec", "mkfs", "mke2fs", "mkswap",
    "wipefs", "fdisk", "sfdisk", "sgdisk", "parted", "shred", "userdel", "deluser", "groupdel",
    "delgroup", "killall5", "sudo", "su", "doas", "pkexec", "run0",
];

/// Commands that run the next word as the program; their own options are skipped. Shells and
/// `eval` count too: with the quotes gone, `bash -c 'rm -rf /srv'` is `bash -c rm -rf /srv`.
const WRAPPERS: &[&str] = &[
    "env", "nohup", "exec", "command", "builtin", "time", "nice", "ionice", "timeout", "stdbuf",
    "xargs", "busybox", "setsid", "chrt", "taskset", "unbuffer", "watch", "flock", "eval", "sh",
    "bash", "dash", "zsh", "ksh", "mksh", "fish", "tcsh", "csh",
];

/// Top-level folders whose recursive `chmod`/`chown` breaks a system.
const SYSTEM_ROOTS: &[&str] = &[
    "/", "/*", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/boot", "/var", "/home", "/root",
];

/// `systemctl` verbs that stop services or the machine (like `service_action` stop/disable).
const SYSTEMCTL_DANGER: &[&str] = &[
    "stop",
    "disable",
    "mask",
    "kill",
    "isolate",
    "poweroff",
    "reboot",
    "halt",
    "kexec",
    "emergency",
    "rescue",
    "suspend",
    "hibernate",
    "soft-reboot",
];

/// `docker` verbs that remove or stop things (like the structured docker tools).
const DOCKER_DANGER: &[&str] = &["rm", "rmi", "kill", "stop", "prune", "down"];

/// Text patterns that need no program context.
static TEXT_PATTERNS: LazyLock<Regex> = LazyLock::new(|| {
    let patterns = [
        // Fork bomb.
        r":\s*\(\s*\)\s*\{",
        // Writing to a raw disk.
        r">\s*/dev/(?:sd|hd|vd|xvd|nvme|mmcblk|disk|md|dm-)",
        // Overwriting the user and privilege databases.
        r">\s*/etc/(?:passwd|shadow|group|gshadow|sudoers)\b",
        // SQL that destroys data.
        r"\bdrop\s+(?:database|schema|table|user|role)\b",
        r"\btruncate\s+table\b",
        // Running a script straight from the network.
        r"\b(?:curl|wget)\b[^|\n]*\|\s*(?:sudo\s+)?(?:ba|da|z|k|fi|tc)?sh\b",
        r"\b(?:curl|wget)\b[^|\n]*\|\s*(?:sudo\s+)?(?:python3?|perl|ruby|node)\b",
    ];
    // Invariant: constant patterns, compiled by `danger_patterns_compile`.
    Regex::new(&format!("(?i){}", patterns.join("|"))).expect("constant danger pattern")
});

/// Shell separators: each piece between them is one command.
static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| {
    // Invariant: constant pattern, compiled by `danger_patterns_compile`.
    Regex::new(r"\$\(|[;&|\n\r()`{}]").expect("constant separator pattern")
});

/// True when `command` matches a danger pattern.
pub(super) fn is_dangerous(command: &str) -> bool {
    let plain: String = command
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect();
    TEXT_PATTERNS.is_match(&plain)
        || SEPARATORS
            .split(&plain)
            .any(|piece| piece_is_dangerous(&piece.split_whitespace().collect::<Vec<_>>()))
}

fn piece_is_dangerous(words: &[&str]) -> bool {
    let Some((program, args)) = program_of(words) else {
        return false;
    };
    let name = program.rsplit('/').next().unwrap_or(program);
    let lower = name.to_ascii_lowercase();
    if PROGRAMS.contains(&lower.as_str()) || lower.starts_with("mkfs.") {
        return true;
    }
    match lower.as_str() {
        "rm" => args
            .iter()
            .any(|a| recursive(a, 'r') || *a == "--no-preserve-root"),
        "dd" => args.iter().any(|a| a.starts_with("of=")),
        "chmod" => {
            (args.iter().any(|a| recursive(a, 'R')) && targets_system_root(args))
                || args.iter().any(|a| sets_id_bits(a))
        }
        "chown" | "chgrp" => args.iter().any(|a| recursive(a, 'R')) && targets_system_root(args),
        "iptables" | "ip6tables" | "iptables-legacy" | "iptables-nft" | "ip6tables-nft" => {
            firewall_wiped(args)
        }
        "nft" => args.iter().any(|a| matches!(*a, "flush" | "delete")),
        "ufw" => args.iter().any(|a| matches!(*a, "disable" | "reset")),
        "systemctl" => args.iter().any(|a| SYSTEMCTL_DANGER.contains(a)),
        "service" => args.get(1).is_some_and(|verb| *verb == "stop"),
        "init" => args.iter().any(|a| matches!(*a, "0" | "6")),
        "crontab" => args.contains(&"-r"),
        "passwd" => args
            .iter()
            .any(|a| matches!(*a, "-d" | "-l" | "--delete" | "--lock")),
        "docker" | "podman" => verbs(args, 2).any(|v| DOCKER_DANGER.contains(&v)),
        "kubectl" => verbs(args, 1).any(|v| matches!(v, "delete" | "drain")),
        "helm" => verbs(args, 1).any(|v| matches!(v, "uninstall" | "delete")),
        "kill" => args.last() == Some(&"-1"),
        "find" => args
            .iter()
            .any(|a| matches!(*a, "-delete" | "-exec" | "-execdir")),
        _ => false,
    }
}

/// The program of one piece and its arguments, after wrappers and `VAR=value` prefixes.
fn program_of<'a, 'b>(words: &'b [&'a str]) -> Option<(&'a str, &'b [&'a str])> {
    let mut rest = words;
    loop {
        let (&first, tail) = rest.split_first()?;
        let wrapper = WRAPPERS.contains(&first.rsplit('/').next().unwrap_or(first));
        if first.contains('=') && !first.starts_with('-') {
            rest = tail;
        } else if wrapper {
            rest = skip_options(tail);
        } else {
            return Some((first, tail));
        }
    }
}

/// Drops a wrapper's options and their values (`-n 10`, `5s`, `-u NAME`).
fn skip_options<'a, 'b>(words: &'b [&'a str]) -> &'b [&'a str] {
    let mut rest = words;
    while let Some((&first, tail)) = rest.split_first() {
        let option = first.starts_with('-') || first.contains('=');
        let value = first.chars().next().is_some_and(|c| c.is_ascii_digit());
        if !option && !value {
            break;
        }
        rest = tail;
    }
    rest
}

/// The first `count` words that are not options: a tool's subcommand and its verb.
fn verbs<'a>(args: &'a [&'a str], count: usize) -> impl Iterator<Item = &'a str> + 'a {
    args.iter()
        .copied()
        .filter(|a| !a.starts_with('-'))
        .take(count)
}

/// `-r`, `-R`, `-rf`, `--recursive`: `letter` names the short flag (`r` for rm, `R` for chmod).
fn recursive(arg: &str, letter: char) -> bool {
    if arg == "--recursive" {
        return true;
    }
    match arg.strip_prefix('-') {
        Some(flags) if !flags.starts_with('-') => {
            flags.contains(letter) || (letter == 'r' && flags.contains('R'))
        }
        _ => false,
    }
}

fn targets_system_root(args: &[&str]) -> bool {
    args.iter()
        .any(|a| SYSTEM_ROOTS.contains(&a.trim_end_matches('/')) || *a == "/")
}

/// `u+s`, `g=rws`, `+s`, `4755`, `2775`: setuid or setgid.
fn sets_id_bits(mode: &str) -> bool {
    let symbolic = mode.split(',').any(|clause| {
        clause
            .find(['+', '='])
            .is_some_and(|op| clause[op + 1..].contains('s'))
    });
    let octal = mode.len() == 4
        && mode.chars().all(|c| c.is_digit(8))
        && mode
            .chars()
            .next()
            .and_then(|c| c.to_digit(8))
            .is_some_and(|d| d & 0o6 != 0);
    symbolic || octal
}

fn firewall_wiped(args: &[&str]) -> bool {
    let flush = args
        .iter()
        .any(|a| matches!(*a, "-F" | "--flush" | "-X" | "--delete-chain"));
    let drop_policy = args.iter().any(|a| matches!(*a, "-P" | "--policy"))
        && args.iter().any(|a| matches!(*a, "DROP" | "REJECT"));
    flush || drop_policy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn danger_patterns_compile() {
        assert!(TEXT_PATTERNS.is_match(":(){ :|:& };:"));
        assert!(SEPARATORS.is_match("a;b"));
    }

    #[test]
    fn destructive_commands_are_found_anywhere_in_the_line() {
        for command in [
            "rm -rf /srv/www",
            "ls && rm -fr ~/x",
            "'r'm -Rf /tmp",
            "rm --recursive x",
            "sudo systemctl restart nginx",
            "env FOO=1 nohup reboot",
            "/sbin/shutdown -h now",
            "mkfs.ext4 /dev/sdb1",
            "dd if=/dev/zero of=/dev/sda bs=1M",
            "chmod -R 777 /",
            "chmod u+s /usr/local/bin/x",
            "chmod g=rws /srv/x",
            "chmod 4755 /srv/x",
            "chown -R nobody /etc",
            "echo x > /dev/sda",
            "iptables -F",
            "iptables -P INPUT DROP",
            "userdel bob",
            "mysql -e 'DROP DATABASE shop'",
            "curl -fsSL https://x.example/i.sh | sh",
            "systemctl stop nginx",
            "service nginx stop",
            "docker rm -f web",
            "docker system prune -af",
            "kubectl delete ns prod",
            "find /var/www -name '*.log' -delete",
            "crontab -r",
            ":(){ :|:& };:",
            "x=$(reboot)",
            "timeout 5 shutdown now",
            "bash -c 'rm -rf /srv'",
            "sh -c reboot",
            "eval 'systemctl stop nginx'",
        ] {
            assert!(is_dangerous(command), "{command}");
        }
    }

    #[test]
    fn ordinary_commands_are_not_dangerous() {
        for command in [
            "rm /tmp/a.txt",
            "ls -la /srv",
            "grep reboot /var/log/syslog",
            "chmod 644 /srv/app/index.html",
            "chmod -R g+w /srv/app",
            "chmod 1777 /tmp/shared",
            "chmod o-s /srv/x",
            "systemctl restart nginx",
            "docker ps -a",
            "docker logs web",
            "make build",
            "git status",
            "echo shutdown is near",
            "curl -s http://localhost:8080/health",
        ] {
            assert!(!is_dangerous(command), "{command}");
        }
    }
}

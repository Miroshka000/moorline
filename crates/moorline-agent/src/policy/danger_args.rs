//! What makes one program's arguments dangerous: the programs and verbs of the danger table and
//! the checks of their flags.

/// Programs that are Dangerous whatever their arguments: power, disks, users, privileges.
pub const PROGRAMS: &[&str] = &[
    "shutdown", "reboot", "poweroff", "halt", "telinit", "kexec", "mkfs", "mke2fs", "mkswap",
    "wipefs", "fdisk", "sfdisk", "sgdisk", "parted", "shred", "userdel", "deluser", "groupdel",
    "delgroup", "killall5", "sudo", "su", "doas", "pkexec", "run0",
];

/// Commands that run the next word as the program; their own options are skipped. Shells and
/// `eval` count too: with the quotes gone, `bash -c 'rm -rf /srv'` is `bash -c rm -rf /srv`.
pub const WRAPPERS: &[&str] = &[
    "env", "nohup", "exec", "command", "builtin", "time", "nice", "ionice", "timeout", "stdbuf",
    "xargs", "busybox", "setsid", "chrt", "taskset", "unbuffer", "watch", "flock", "eval", "sh",
    "bash", "dash", "zsh", "ksh", "mksh", "fish", "tcsh", "csh",
];

/// Top-level folders whose recursive `chmod`/`chown` breaks a system.
const SYSTEM_ROOTS: &[&str] = &[
    "/", "/*", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/boot", "/var", "/home", "/root",
];

/// `systemctl` verbs that stop services or the machine (like `service_action` stop/disable).
pub const SYSTEMCTL_DANGER: &[&str] = &[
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
pub const DOCKER_DANGER: &[&str] = &["rm", "rmi", "kill", "stop", "prune", "down"];

/// `-r`, `-R`, `-rf`, `--recursive`: `letter` names the short flag (`r` for rm, `R` for chmod).
pub fn recursive(arg: &str, letter: char) -> bool {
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

/// A recursive change aimed at a top-level system folder.
pub fn targets_system_root(args: &[&str]) -> bool {
    args.iter()
        .any(|a| SYSTEM_ROOTS.contains(&a.trim_end_matches('/')) || *a == "/")
}

/// `u+s`, `g=rws`, `+s`, `4755`, `2775`: setuid or setgid.
pub fn sets_id_bits(mode: &str) -> bool {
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

/// Rules flushed or a default policy that drops everything.
pub fn firewall_wiped(args: &[&str]) -> bool {
    let flush = args
        .iter()
        .any(|a| matches!(*a, "-F" | "--flush" | "-X" | "--delete-chain"));
    let drop_policy = args.iter().any(|a| matches!(*a, "-P" | "--policy"))
        && args.iter().any(|a| matches!(*a, "DROP" | "REJECT"));
    flush || drop_policy
}

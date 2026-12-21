//! The built-in read-only allowlist: simple commands that only look at the system. Each program
//! has its own argument check; anything outside it (an unknown flag, a writing option, a second
//! command) is no longer Read. Programs that print file contents or the environment (`cat`
//! beyond a few system files, `env`, `docker inspect`) are left out: a deny rule on a file must
//! not be bypassed by a command that runs without a question.

use super::args::{Positional, Spec};
use super::read_only_specs::spec_of;
use super::read_only_tools::{docker_ok, ip_ok, systemctl_ok};
use moorline_api::agent::is_simple_command;

/// Longest command the allowlist looks at.
const MAX_READ_ONLY_COMMAND: usize = 1024;
/// Largest iteration count accepted for `top -n` and the sysstat tools.
const MAX_SAMPLES: u32 = 30;

/// System files `cat` may print: facts about the machine, no secrets.
const SYSTEM_FILES: &[&str] = &[
    "/etc/os-release",
    "/usr/lib/os-release",
    "/etc/hostname",
    "/etc/issue",
    "/etc/debian_version",
    "/etc/redhat-release",
    "/etc/timezone",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/proc/cpuinfo",
    "/proc/meminfo",
    "/proc/loadavg",
    "/proc/uptime",
    "/proc/version",
    "/proc/mounts",
    "/proc/swaps",
];

const DATE: Spec = Spec::new(
    "uRI",
    "--utc --universal --rfc-email --iso-8601 --iso-8601= --rfc-3339=",
)
.values("-d --date");
const SYSSTAT: Spec = Spec::new("adsSmtwzxyNpP", "")
    .values("--unit")
    .words(Positional::Number, 2);
const TIMEDATECTL: Spec = Spec::new("a", "--no-pager --all").words(Positional::Name, 1);

/// True when `command` is a simple command from the allowlist with arguments it accepts.
pub(super) fn is_read_only(command: &str) -> bool {
    if command.len() > MAX_READ_ONLY_COMMAND || !is_simple_command(command) {
        return false;
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    let Some((&program, args)) = words.split_first() else {
        return false;
    };
    match program {
        "date" => date_ok(args),
        "ps" => ps_ok(args),
        "top" => top_ok(args),
        "vmstat" | "iostat" | "mpstat" => samples_ok(args),
        "cat" => matches!(args, [file] if SYSTEM_FILES.contains(file)),
        "timedatectl" => subcommand_ok(&TIMEDATECTL, args, &["status", "show", "list-timezones"]),
        "hostnamectl" => subcommand_ok(&TIMEDATECTL, args, &["status"]),
        "systemctl" => systemctl_ok(args),
        "docker" => docker_ok(args),
        "ip" => ip_ok(args),
        other => spec_of(other).is_some_and(|spec| spec.accepts(args)),
    }
}

/// `date`, `date -u`, `date +%s`: never `-s`/`--set`.
fn date_ok(args: &[&str]) -> bool {
    let (formats, flags): (Vec<&str>, Vec<&str>) = args.iter().partition(|a| a.starts_with('+'));
    formats.len() <= 1 && DATE.accepts(&flags)
}

/// `ps` long options that take the next word as their value.
const PS_VALUED: &[&str] = &["--format", "--pid", "--ppid", "--user", "--sort", "--cols"];
/// `ps` short options that take the next word as their value, also at the end of a cluster
/// (`-eo pid,comm`).
const PS_VALUED_SHORT: &str = "oOpqUuGgCt";

/// The next word is the value of `arg`.
fn ps_value_follows(arg: &str) -> bool {
    match arg.strip_prefix('-') {
        Some(long) if long.starts_with('-') => PS_VALUED.contains(&arg),
        Some(short) => short
            .chars()
            .last()
            .is_some_and(|c| PS_VALUED_SHORT.contains(c)),
        None => false,
    }
}

/// `ps` has no option that writes, but its BSD `e` prints every process's environment (secrets
/// included): a word of BSD options with an `e` is not Read.
fn ps_ok(args: &[&str]) -> bool {
    let mut value_next = false;
    for arg in args {
        let plain = arg.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ',' | ':' | '=' | '+' | '%' | '.')
        });
        let bsd_options = !value_next && !arg.starts_with('-');
        if !plain || (bsd_options && arg.contains('e')) {
            return false;
        }
        value_next = ps_value_follows(arg);
    }
    true
}

/// `top` only in batch mode with a bounded number of iterations (`top -bn1`).
fn top_ok(args: &[&str]) -> bool {
    let mut batch = false;
    let mut iterations: Option<u32> = None;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let Some(flags) = word.strip_prefix('-') else {
            return false;
        };
        for (at, flag) in flags.char_indices() {
            match flag {
                'b' => batch = true,
                'c' | 'H' | 'i' | 'S' | 'E' | 'e' => {}
                'n' => {
                    let rest = &flags[at + 1..];
                    let value = if rest.is_empty() {
                        words.next().copied()
                    } else {
                        Some(rest)
                    };
                    iterations = value.and_then(|v| v.parse().ok());
                    break;
                }
                _ => return false,
            }
        }
    }
    batch && iterations.is_some_and(|n| (1..=MAX_SAMPLES).contains(&n))
}

/// `vmstat`, `iostat`, `mpstat`: one snapshot, or `<delay> <count>` with a small count (a delay
/// alone repeats forever).
fn samples_ok(args: &[&str]) -> bool {
    let Some(numbers) = SYSSTAT.positionals(args) else {
        return false;
    };
    match numbers.as_slice() {
        [] => true,
        [_, count] => count.parse::<u32>().is_ok_and(|n| n <= MAX_SAMPLES),
        _ => false,
    }
}

fn subcommand_ok(spec: &Spec, args: &[&str], verbs: &[&str]) -> bool {
    spec.positionals(args)
        .is_some_and(|words| words.iter().all(|w| verbs.contains(w)))
}

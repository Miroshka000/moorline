//! The built-in read-only allowlist: simple commands that only look at the system. Each program
//! has its own argument check; anything outside it (an unknown flag, a writing option, a second
//! command) is no longer Read. Programs that print file contents or the environment (`cat`
//! beyond a few system files, `env`, `docker inspect`) are left out: a deny rule on a file must
//! not be bypassed by a command that runs without a question.

use super::args::{Positional, Spec};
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

const NONE: Spec = Spec::new("", "");
const UPTIME: Spec = Spec::new("ps", "--pretty --since");
const NPROC: Spec = Spec::new("", "--all");
const HOSTNAME: Spec = Spec::new(
    "fsdiIA",
    "--fqdn --short --domain --ip-address --all-ip-addresses --all-fqdns",
);
const UNAME: Spec = Spec::new(
    "asnrvmpio",
    "--all --kernel-name --nodename --kernel-release --kernel-version --machine --processor \
     --hardware-platform --operating-system",
);
const ID: Spec =
    Spec::new("ugGnrz", "--user --group --groups --name --real --zero").words(Positional::Name, 1);
const GROUPS: Spec = NONE.words(Positional::Name, 1);
const DATE: Spec = Spec::new(
    "uRI",
    "--utc --universal --rfc-email --iso-8601 --iso-8601= --rfc-3339=",
)
.values("-d --date");
const FREE: Spec = Spec::new(
    "bkmghltwv",
    "--bytes --kilo --mega --giga --tera --peta --kibi --mebi --gibi --tebi --pebi --human --si \
     --lohi --total --wide --committed",
);
const DF: Spec = Spec::new(
    "ahHiklPT",
    "--all --human-readable --si --inodes --local --portability --print-type --total --sync \
     --no-sync --output --output=",
)
.values("-t -x -B --type --exclude-type --block-size")
.words(Positional::Path, 16);
const DU: Spec = Spec::new(
    "achHkmsLPxSlbD0",
    "--all --apparent-size --bytes --total --human-readable --si --summarize --one-file-system \
     --count-links --dereference --no-dereference --separate-dirs --time --null",
)
.values("-d --max-depth -t --threshold -B --block-size --exclude")
.words(Positional::Path, 16);
const LS: Spec = Spec::new(
    "aAbBcCdfFgGhHiklLmnNopqQrRsStuUvxX1Z",
    "--all --almost-all --directory --classify --inode --recursive --reverse --size \
     --numeric-uid-gid --literal --human-readable --si --full-time --group-directories-first \
     --color --color= --time-style= --sort= --time= --quoting-style= --indicator-style= --format=",
)
.values("-I --ignore -T -w --width")
.words(Positional::Path, 16);
const PWD: Spec = Spec::new("LP", "");
const STAT: Spec = Spec::new("LftT", "--dereference --file-system --terse")
    .values("-c --format --printf")
    .words(Positional::Path, 16);
const WHICH: Spec = Spec::new("a", "").words(Positional::Name, 8);
const W: Spec = Spec::new("hsuif", "").words(Positional::Name, 1);
const WHO: Spec = Spec::new("abdHlmpqrsTtu", "--all --boot --heading --count --runlevel");
const LAST: Spec = Spec::new("aFiwx", "")
    .values("-n")
    .words(Positional::Name, 3);
const LSBLK: Spec = Spec::new(
    "abdDfiJlmnOpPrSstz",
    "--all --bytes --nodeps --discard --fs --ascii --json --list --perms --noheadings --pairs \
     --raw --inverse --topology --scsi --tree --output=",
)
.values("-o --output -e -I -x")
.words(Positional::Path, 8);
const LSCPU: Spec = Spec::new(
    "abcJxy",
    "--all --online --offline --json --hex --physical --extended --extended= --parse --parse=",
);
const LSMEM: Spec = Spec::new(
    "abJnPr",
    "--all --bytes --json --noheadings --pairs --raw --summary --summary=",
);
const LSPCI: Spec = Spec::new("kmnvtDPQ", "").values("-s -d");
const LSUSB: Spec = Spec::new("vtV", "").values("-s -d");
const LSB_RELEASE: Spec = Spec::new(
    "acdirsv",
    "--all --codename --description --id --release --short --version",
);
const GETCONF: Spec = Spec::new("a", "").words(Positional::Name, 2);
const LOCALE: Spec = Spec::new("akv", "");
const SS: Spec = Spec::new(
    "tulnpaxw46HeomirOs",
    "--tcp --udp --listening --numeric --processes --all --summary --ipv4 --ipv6 --extended \
     --memory --info --no-header --oneline --resolve --options --raw --unix",
)
.values("-A --query -f --family")
.words(Positional::Any, 12);
const NETSTAT: Spec = Spec::new(
    "tulnpaesirgWvo46",
    "--tcp --udp --listening --numeric --program --all --statistics --interfaces --route \
     --groups --wide --extend --timers",
);
const SYSSTAT: Spec = Spec::new("adsSmtwzxyNpP", "")
    .values("--unit")
    .words(Positional::Number, 2);
const JOURNALCTL: Spec = Spec::new(
    "qrxeakmlb",
    "--no-pager --utc --no-hostname --all --full --no-full --reverse --catalog --dmesg --quiet \
     --merge --list-boots --disk-usage --header --system --user --boot --boot= --pager-end",
)
.values(
    "-u --unit --user-unit -n --lines -o --output --output-fields -p --priority --facility -S \
     --since -U --until -t --identifier -g --grep --case-sensitive -M --machine -D --directory \
     --file -F --field -I",
)
.words(Positional::Any, 8);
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
        "uptime" => UPTIME.accepts(args),
        "whoami" | "arch" | "users" | "lsmod" | "tty" => NONE.accepts(args),
        "nproc" => NPROC.accepts(args),
        "hostname" => HOSTNAME.accepts(args),
        "uname" => UNAME.accepts(args),
        "id" => ID.accepts(args),
        "groups" => GROUPS.accepts(args),
        "date" => date_ok(args),
        "free" => FREE.accepts(args),
        "df" => DF.accepts(args),
        "du" => DU.accepts(args),
        "ls" => LS.accepts(args),
        "pwd" => PWD.accepts(args),
        "stat" => STAT.accepts(args),
        "which" => WHICH.accepts(args),
        "ps" => ps_ok(args),
        "top" => top_ok(args),
        "w" => W.accepts(args),
        "who" => WHO.accepts(args),
        "last" => LAST.accepts(args),
        "lsblk" => LSBLK.accepts(args),
        "lscpu" => LSCPU.accepts(args),
        "lsmem" => LSMEM.accepts(args),
        "lspci" => LSPCI.accepts(args),
        "lsusb" => LSUSB.accepts(args),
        "lsb_release" => LSB_RELEASE.accepts(args),
        "getconf" => GETCONF.accepts(args),
        "locale" => LOCALE.accepts(args),
        "ss" => SS.accepts(args),
        "netstat" => NETSTAT.accepts(args),
        "vmstat" | "iostat" | "mpstat" => samples_ok(args),
        "cat" => matches!(args, [file] if SYSTEM_FILES.contains(file)),
        "timedatectl" => subcommand_ok(&TIMEDATECTL, args, &["status", "show", "list-timezones"]),
        "hostnamectl" => subcommand_ok(&TIMEDATECTL, args, &["status"]),
        "journalctl" => JOURNALCTL.accepts(args),
        "systemctl" => systemctl_ok(args),
        "docker" => docker_ok(args),
        "ip" => ip_ok(args),
        _ => false,
    }
}

/// `date`, `date -u`, `date +%s`: never `-s`/`--set`.
fn date_ok(args: &[&str]) -> bool {
    let (formats, flags): (Vec<&str>, Vec<&str>) = args.iter().partition(|a| a.starts_with('+'));
    formats.len() <= 1 && DATE.accepts(&flags)
}

/// `ps` has no option that writes: its words only select and format.
fn ps_ok(args: &[&str]) -> bool {
    args.iter().all(|arg| {
        arg.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ',' | ':' | '=' | '+' | '%' | '.')
        })
    })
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

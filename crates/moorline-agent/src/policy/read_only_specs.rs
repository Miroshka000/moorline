//! Flags and words of the read-only programs whose arguments a [`Spec`] describes whole.

use super::args::{Positional, Spec};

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

/// Programs checked by their [`Spec`] alone.
const PROGRAMS: &[(&str, Spec)] = &[
    ("uptime", UPTIME),
    ("whoami", NONE),
    ("arch", NONE),
    ("users", NONE),
    ("lsmod", NONE),
    ("tty", NONE),
    ("nproc", NPROC),
    ("hostname", HOSTNAME),
    ("uname", UNAME),
    ("id", ID),
    ("groups", GROUPS),
    ("free", FREE),
    ("df", DF),
    ("du", DU),
    ("ls", LS),
    ("pwd", PWD),
    ("stat", STAT),
    ("which", WHICH),
    ("w", W),
    ("who", WHO),
    ("last", LAST),
    ("lsblk", LSBLK),
    ("lscpu", LSCPU),
    ("lsmem", LSMEM),
    ("lspci", LSPCI),
    ("lsusb", LSUSB),
    ("lsb_release", LSB_RELEASE),
    ("getconf", GETCONF),
    ("locale", LOCALE),
    ("ss", SS),
    ("netstat", NETSTAT),
    ("journalctl", JOURNALCTL),
];

/// The flags and words `program` accepts, when a [`Spec`] says it all.
pub(super) fn spec_of(program: &str) -> Option<&'static Spec> {
    PROGRAMS
        .iter()
        .find(|(name, _)| *name == program)
        .map(|(_, spec)| spec)
}

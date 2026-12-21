//! Read-only forms of the tools with subcommands: `systemctl`, `docker`, `ip`.

use super::args::{Positional, Spec, is_name};
use moorline_api::shell::SystemdUnit;

const SYSTEMCTL: Spec = Spec::new(
    "laq",
    "--no-pager --full --all --plain --no-legend --failed --value --system --user --quiet \
     --no-ask-password",
)
.values("-t --type --state -p --property -n --lines -o --output")
.words(Positional::Any, 16);

/// `systemctl` verbs that only look.
const SYSTEMCTL_READS: &[&str] = &[
    "status",
    "is-active",
    "is-enabled",
    "is-failed",
    "is-system-running",
    "show",
    "list-units",
    "list-unit-files",
    "list-timers",
    "list-sockets",
    "list-dependencies",
    "list-jobs",
    "get-default",
];

/// `systemctl` with a read verb (or none: `list-units`) and unit names.
pub(super) fn systemctl_ok(args: &[&str]) -> bool {
    let Some(words) = SYSTEMCTL.positionals(args) else {
        return false;
    };
    match words.split_first() {
        None => true,
        Some((verb, units)) => {
            SYSTEMCTL_READS.contains(verb)
                && units.iter().all(|unit| SystemdUnit::new(*unit).is_ok())
        }
    }
}

const DOCKER_PS: Spec = Spec::new("aqls", "--all --quiet --latest --size --no-trunc")
    .values("-n --last -f --filter --format");
const DOCKER_IMAGES: Spec = Spec::new("aq", "--all --quiet --no-trunc --digests")
    .values("-f --filter --format")
    .words(Positional::Name, 1);
/// `docker logs` without `-f`: it would never end.
const DOCKER_LOGS: Spec = Spec::new("t", "--timestamps --details")
    .values("-n --tail --since --until")
    .words(Positional::Name, 1);
const DOCKER_STATS: Spec = Spec::new("a", "--no-stream --all --no-trunc")
    .values("--format")
    .words(Positional::Name, 16);
const DOCKER_INFO: Spec = Spec::new("", "").values("-f --format");
const DOCKER_LIST: Spec = Spec::new("q", "--quiet").values("-f --filter --format");
const DOCKER_CONTAINER: Spec = Spec::new("", "").words(Positional::Name, 2);

/// `docker` subcommands that only look; `inspect` is left out because it prints the environment.
pub(super) fn docker_ok(args: &[&str]) -> bool {
    match args {
        ["ps", rest @ ..] | ["container", "ls" | "list" | "ps", rest @ ..] => {
            DOCKER_PS.accepts(rest)
        }
        ["images", rest @ ..] | ["image", "ls" | "list", rest @ ..] => DOCKER_IMAGES.accepts(rest),
        ["logs", rest @ ..] | ["container", "logs", rest @ ..] => {
            DOCKER_LOGS.positionals(rest).is_some_and(|w| w.len() == 1)
        }
        ["stats", rest @ ..] => rest.contains(&"--no-stream") && DOCKER_STATS.accepts(rest),
        ["version" | "info", rest @ ..] => DOCKER_INFO.accepts(rest),
        ["network" | "volume" | "compose", "ls" | "list", rest @ ..]
        | ["compose", "ps", rest @ ..] => DOCKER_LIST.accepts(rest),
        ["system", "df", rest @ ..] => DOCKER_INFO.accepts(rest),
        ["top" | "port", rest @ ..] => DOCKER_CONTAINER
            .positionals(rest)
            .is_some_and(|w| !w.is_empty()),
        _ => false,
    }
}

/// `ip` flags before the object (iproute2 style: one dash, whole words).
const IP_FLAGS: &[&str] = &[
    "-4",
    "-6",
    "-s",
    "-d",
    "-j",
    "-p",
    "-c",
    "-o",
    "-h",
    "-a",
    "-br",
    "-brief",
    "-json",
    "-pretty",
    "-color",
    "-details",
    "-stats",
    "-statistics",
    "-oneline",
    "-human",
    "-all",
];
const IP_OBJECTS: &[&str] = &[
    "a",
    "ad",
    "addr",
    "address",
    "l",
    "li",
    "link",
    "r",
    "ro",
    "route",
    "n",
    "ne",
    "neigh",
    "neighbor",
    "neighbour",
    "ru",
    "rule",
];
const IP_READS: &[&str] = &["show", "sh", "list", "ls", "lst", "get"];
/// Words that change something, anywhere after the object.
const IP_CHANGES: &[&str] = &[
    "add", "del", "delete", "change", "chg", "replace", "flush", "set", "append", "prepend",
    "save", "restore", "monitor", "exec", "help",
];

/// `ip addr`, `ip -br link show`, `ip route get 1.1.1.1`.
pub(super) fn ip_ok(args: &[&str]) -> bool {
    let rest: Vec<&str> = args
        .iter()
        .copied()
        .skip_while(|word| IP_FLAGS.contains(word))
        .collect();
    let Some((object, words)) = rest.split_first() else {
        return false;
    };
    let verb_ok = words.first().is_none_or(|first| {
        IP_READS.contains(first) || !first.chars().all(|c| c.is_ascii_lowercase())
    });
    IP_OBJECTS.contains(object)
        && verb_ok
        && words
            .iter()
            .all(|word| is_name(word) && !IP_CHANGES.contains(word))
}

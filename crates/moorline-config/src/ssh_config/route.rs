//! Which of `ProxyJump` and `ProxyCommand` `ssh` follows when a host gets both: the one it reads
//! first, except that `ProxyJump none` only stops later `ProxyJump`s (OpenSSH `readconf.c`,
//! checked against `ssh -G` 9.5 and 10.3). The parsed config keeps the first value of each on
//! its own, so the order comes from the rules that apply, and inside one block from the text.

use super::directive_order::{Directive, written_first};
use ssh2_config::{HostParams, SshConfig};
use std::cmp::Ordering;

/// How `ssh` reaches a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route<'p> {
    Direct,
    /// `ProxyJump` hops, outermost first.
    Jump(&'p [String]),
    /// `ProxyCommand` as written, its `%` tokens unexpanded.
    Command(&'p str),
}

/// The route `ssh` takes with `params`, resolved for `name` from `config` (parsed from `text`);
/// `None` when both directives are set and their order cannot be told.
pub(super) fn route<'p>(
    config: &SshConfig,
    text: &str,
    name: &str,
    params: &'p HostParams,
) -> Option<Route<'p>> {
    let jump = params.proxy_jump.as_deref().filter(|hops| !is_none(hops));
    let command = params.proxy_command.as_deref();
    match (jump, command) {
        (None, None) => Some(Route::Direct),
        (Some(hops), None) => Some(Route::Jump(hops)),
        (None, Some(command)) => Some(command_route(command)),
        (Some(hops), Some(command)) => Some(match first_read(config, text, name, params)? {
            Directive::Jump => Route::Jump(hops),
            Directive::Command => command_route(command),
        }),
    }
}

fn is_none(hops: &[String]) -> bool {
    matches!(hops, [only] if only.eq_ignore_ascii_case("none"))
}

fn command_route(command: &str) -> Route<'_> {
    if command.eq_ignore_ascii_case("none") {
        Route::Direct
    } else {
        Route::Command(command)
    }
}

/// Which directive the rules that apply to `name` set first.
fn first_read(
    config: &SshConfig,
    text: &str,
    name: &str,
    params: &HostParams,
) -> Option<Directive> {
    let rules: Vec<_> = config.intersecting_hosts(name).collect();
    let jump_at = rules.iter().position(|r| r.params.proxy_jump.is_some())?;
    let command_at = rules
        .iter()
        .position(|r| r.params.proxy_command.is_some())?;
    // These rules are matched without the user, so a `Match user` block may count differently
    // from the query: they must hold the values the query found.
    let same = rules[jump_at].params.proxy_jump == params.proxy_jump
        && rules[command_at].params.proxy_command == params.proxy_command;
    if !same {
        return None;
    }
    match jump_at.cmp(&command_at) {
        Ordering::Less => Some(Directive::Jump),
        Ordering::Greater => Some(Directive::Command),
        Ordering::Equal => written_first(text, rules[jump_at]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssh2_config::ParseRule;

    /// The same cases as `ssh -G` 9.5 and 10.3 answered.
    const CONFIG: &str = "\
Host legacy
    ProxyCommand nc %h %p
Host jump-first
    ProxyJump gw
    ProxyCommand nc %h %p
Host command-first
    ProxyCommand nc %h %p
    ProxyJump gw
Host direct
    ProxyCommand none
Host gw
    ProxyJump none
Host none-first
    ProxyJump none
    ProxyCommand nc %h %p
Host jump-then-none
    ProxyJump gw
    ProxyCommand none
Host *
    ProxyJump gw
";

    /// The route of `name`, written out.
    fn route_of(name: &str) -> String {
        let config = SshConfig::default()
            .parse(&mut CONFIG.as_bytes(), ParseRule::STRICT)
            .unwrap();
        let params = config.query(name);
        match route(&config, CONFIG, name, &params) {
            Some(Route::Direct) => "direct".to_owned(),
            Some(Route::Jump(hops)) => format!("jump {}", hops.join(",")),
            Some(Route::Command(command)) => format!("command {command}"),
            None => "unknown".to_owned(),
        }
    }

    #[test]
    fn follows_the_directive_read_first() {
        for (name, expected) in [
            ("legacy", "command nc %h %p"),
            ("jump-first", "jump gw"),
            ("command-first", "command nc %h %p"),
            ("direct", "direct"),
            ("gw", "direct"),
            ("none-first", "command nc %h %p"),
            ("jump-then-none", "jump gw"),
            ("other", "jump gw"),
        ] {
            assert_eq!(route_of(name), expected, "{name}");
        }
    }
}

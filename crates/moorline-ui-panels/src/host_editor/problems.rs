//! Where each problem of the host form is shown and what it says.

use super::form::HostProblem;
use super::jumps::JumpProblem;
use super::proxy::ProxyProblem;
use moorline_api::model::MAX_JUMP_DEPTH;
use rust_i18n::t;

/// The field a problem is shown under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    Address,
    Port,
    User,
    Keepalive,
    Env,
    Color,
    Jumps,
    ProxyAddress,
    ProxyPort,
    ProxyCommand,
}

pub(super) fn spot(problem: &HostProblem) -> Spot {
    match problem {
        HostProblem::AddressMissing | HostProblem::AddressHasSpaces => Spot::Address,
        HostProblem::Port => Spot::Port,
        HostProblem::UserMissing => Spot::User,
        HostProblem::Keepalive => Spot::Keepalive,
        HostProblem::EnvLine(_) => Spot::Env,
        HostProblem::Color => Spot::Color,
        HostProblem::Jump(_) => Spot::Jumps,
        HostProblem::Proxy(ProxyProblem::AddressMissing) => Spot::ProxyAddress,
        HostProblem::Proxy(ProxyProblem::Port) => Spot::ProxyPort,
        HostProblem::Proxy(ProxyProblem::CommandMissing) => Spot::ProxyCommand,
    }
}

/// The message; `host_label` names hosts of a jump cycle.
pub(super) fn message(
    problem: &HostProblem,
    host_label: impl Fn(moorline_api::ids::HostId) -> String,
) -> String {
    let text = match problem {
        HostProblem::AddressMissing | HostProblem::Proxy(ProxyProblem::AddressMissing) => {
            t!("hosts.address_missing")
        }
        HostProblem::AddressHasSpaces => t!("hosts.address_spaces"),
        HostProblem::Port | HostProblem::Proxy(ProxyProblem::Port) => t!("hosts.bad_port"),
        HostProblem::UserMissing => t!("hosts.user_missing"),
        HostProblem::Keepalive => t!("hosts.bad_keepalive"),
        HostProblem::EnvLine(line) => t!("hosts.bad_env", line = line),
        HostProblem::Color => t!("hosts.bad_color"),
        HostProblem::Jump(JumpProblem::Cycle(id)) => t!("hosts.jump_cycle", host = host_label(*id)),
        HostProblem::Jump(JumpProblem::TooDeep) => t!("hosts.jump_too_deep", max = MAX_JUMP_DEPTH),
        HostProblem::Jump(JumpProblem::Missing(_)) => t!("hosts.jump_missing"),
        HostProblem::Proxy(ProxyProblem::CommandMissing) => t!("hosts.command_missing"),
    };
    text.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_has_a_place_and_words() {
        rust_i18n::set_locale("en");
        let problems = [
            HostProblem::AddressMissing,
            HostProblem::AddressHasSpaces,
            HostProblem::Port,
            HostProblem::UserMissing,
            HostProblem::Keepalive,
            HostProblem::EnvLine(3),
            HostProblem::Color,
            HostProblem::Jump(JumpProblem::TooDeep),
            HostProblem::Proxy(ProxyProblem::CommandMissing),
        ];
        for problem in &problems {
            let text = message(problem, |_| "gw".into());
            assert!(
                !text.is_empty() && !text.starts_with("hosts."),
                "{problem:?}: {text}"
            );
        }
        assert_eq!(
            spot(&HostProblem::Proxy(ProxyProblem::Port)),
            Spot::ProxyPort
        );
        assert!(message(&HostProblem::EnvLine(3), |_| String::new()).contains('3'));
    }
}

use moorline_api::agent::AgentMode;
use rust_i18n::t;

/// Every mode in menu order, from the strictest.
pub const MODES: [AgentMode; 5] = [
    AgentMode::Hidden,
    AgentMode::ReadOnly,
    AgentMode::Ask,
    AgentMode::AutoEdits,
    AgentMode::Bypass,
];

/// Ctrl/Cmd+Shift+A: the next mode in menu order, wrapping from "no questions" to "hidden".
pub fn next_mode(mode: AgentMode) -> AgentMode {
    let index = MODES.iter().position(|m| *m == mode).unwrap_or(0);
    MODES[(index + 1) % MODES.len()]
}

/// Switching on "no questions" always asks the user first, whatever started the switch.
pub fn needs_confirmation(from: AgentMode, to: AgentMode) -> bool {
    to == AgentMode::Bypass && from != AgentMode::Bypass
}

/// The mode's name in the UI.
pub fn mode_label(mode: AgentMode) -> String {
    match mode {
        AgentMode::Hidden => t!("agent_mode.hidden"),
        AgentMode::ReadOnly => t!("agent_mode.read_only"),
        AgentMode::Ask => t!("agent_mode.ask"),
        AgentMode::AutoEdits => t!("agent_mode.auto_edits"),
        AgentMode::Bypass => t!("agent_mode.bypass"),
    }
    .into_owned()
}

/// One line on what agents may do in the mode, for menus and the confirmation.
pub fn mode_description(mode: AgentMode) -> String {
    match mode {
        AgentMode::Hidden => t!("agent_mode.hidden_hint"),
        AgentMode::ReadOnly => t!("agent_mode.read_only_hint"),
        AgentMode::Ask => t!("agent_mode.ask_hint"),
        AgentMode::AutoEdits => t!("agent_mode.auto_edits_hint"),
        AgentMode::Bypass => t!("agent_mode.bypass_hint"),
    }
    .into_owned()
}

/// The mode as stored and audited (`read_only`, `bypass`, …).
pub fn mode_key(mode: AgentMode) -> &'static str {
    match mode {
        AgentMode::Hidden => "hidden",
        AgentMode::ReadOnly => "read_only",
        AgentMode::Ask => "ask",
        AgentMode::AutoEdits => "auto_edits",
        AgentMode::Bypass => "bypass",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cycle_visits_every_mode_once() {
        let mut mode = AgentMode::ReadOnly;
        let mut seen = Vec::new();
        for _ in 0..MODES.len() {
            mode = next_mode(mode);
            seen.push(mode);
        }
        assert_eq!(mode, AgentMode::ReadOnly);
        seen.sort_by_key(|m| mode_key(*m));
        seen.dedup();
        assert_eq!(seen.len(), MODES.len());
        assert_eq!(next_mode(AgentMode::Bypass), AgentMode::Hidden);
    }

    #[test]
    fn only_entering_bypass_needs_confirmation() {
        for from in MODES {
            for to in MODES {
                let expected = to == AgentMode::Bypass && from != AgentMode::Bypass;
                assert_eq!(needs_confirmation(from, to), expected, "{from:?} -> {to:?}");
            }
        }
    }

    #[test]
    fn keys_match_the_serde_names() {
        for mode in MODES {
            let json = serde_json::to_value(mode).ok();
            assert_eq!(json, Some(serde_json::Value::from(mode_key(mode))));
        }
    }
}

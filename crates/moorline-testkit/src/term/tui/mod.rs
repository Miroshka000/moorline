//! [`FakeTuiProfiles`] and its built-in profiles.

mod notation;

pub use notation::parse_keys;

use moorline_api::KResult;
use moorline_api::term::{Outbound, TerminalModel, TuiButton, TuiMatcher, TuiProfile, TuiProfiles};
use regex::Regex;

/// [`TuiProfiles`] with built-in profiles for nano, vim/nvim, htop/btop and less/man; button
/// keys are in the notation of [`parse_keys`].
pub struct FakeTuiProfiles {
    profiles: Vec<TuiProfile>,
}

impl FakeTuiProfiles {
    pub fn new(profiles: Vec<TuiProfile>) -> Self {
        Self { profiles }
    }

    pub fn profiles(&self) -> &[TuiProfile] {
        &self.profiles
    }
}

impl Default for FakeTuiProfiles {
    fn default() -> Self {
        Self::new(builtin_profiles())
    }
}

fn button(label: &str, keys: &str, secondary: bool) -> TuiButton {
    TuiButton {
        label: label.to_owned(),
        keys: keys.to_owned(),
        icon: None,
        secondary,
    }
}

fn profile(name: &str, command: &str, buttons: Vec<TuiButton>) -> TuiProfile {
    TuiProfile {
        name: name.to_owned(),
        matcher: TuiMatcher {
            command: Some(command.to_owned()),
            title: None,
            alt_screen_only: true,
        },
        buttons,
    }
}

fn builtin_profiles() -> Vec<TuiProfile> {
    vec![
        profile(
            "nano",
            r"^nano\b",
            vec![
                button("Save", "C-o", false),
                button("Exit", "C-x", false),
                button("Search", "C-w", false),
                button("Cut line", "C-k", false),
                button("Paste", "C-u", true),
            ],
        ),
        profile(
            "vim",
            r"^n?vim?\b",
            vec![
                button("Save", "Esc :w Enter", false),
                button("Quit", "Esc :q Enter", false),
                button("Save and quit", "Esc :wq Enter", false),
                button("Quit without saving", "Esc :q! Enter", true),
            ],
        ),
        profile(
            "htop",
            r"^(htop|btop|top)\b",
            vec![
                button("Search", "F3", false),
                button("Tree", "F5", false),
                button("Kill", "F9", false),
                button("Quit", "q", false),
            ],
        ),
        profile(
            "less",
            r"^(less|man|more)\b",
            vec![
                button("Page up", "PgUp", false),
                button("Page down", "PgDn", false),
                button("Search", "/", false),
                button("Quit", "q", false),
            ],
        ),
    ]
}

fn matches(pattern: Option<&str>, text: Option<&str>) -> bool {
    match (pattern, text) {
        (Some(pattern), Some(text)) => Regex::new(pattern).is_ok_and(|re| re.is_match(text)),
        _ => false,
    }
}

impl TuiProfiles for FakeTuiProfiles {
    fn active_profile(
        &self,
        command: Option<&str>,
        title: &str,
        alt_screen: bool,
    ) -> Option<TuiProfile> {
        self.profiles
            .iter()
            .filter(|p| alt_screen || !p.matcher.alt_screen_only)
            .find(|p| {
                matches(p.matcher.command.as_deref(), command)
                    || matches(p.matcher.title.as_deref(), Some(title))
            })
            .cloned()
    }

    fn encode_button(&self, model: &dyn TerminalModel, button: &TuiButton) -> KResult<Outbound> {
        let keys = parse_keys(&button.keys)?;
        Ok(keys
            .iter()
            .flat_map(|(key, mods)| model.encode_key(key, *mods))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::FakeTerminal;
    use moorline_api::term::TermSize;

    #[test]
    fn nano_activates_on_its_command_and_save_sends_ctrl_o() {
        let profiles = FakeTuiProfiles::default();
        let nano = profiles
            .active_profile(Some("nano /etc/hosts"), "", true)
            .unwrap();
        assert_eq!(nano.name, "nano");
        assert!(profiles.active_profile(Some("nano x"), "", false).is_none());
        let terminal = FakeTerminal::blank(
            TermSize {
                cols: 80,
                rows: 24,
                cell_width_px: 8,
                cell_height_px: 16,
            },
            10,
        );
        let save = &nano.buttons[0];
        assert_eq!(profiles.encode_button(&terminal, save).unwrap(), b"\x0f");
        let vim = profiles.active_profile(Some("nvim"), "", true).unwrap();
        let wq = vim
            .buttons
            .iter()
            .find(|b| b.keys == "Esc :wq Enter")
            .unwrap();
        assert_eq!(profiles.encode_button(&terminal, wq).unwrap(), b"\x1b:wq\r");
    }
}

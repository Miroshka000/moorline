//! A profile file: one profile per TOML file. Unknown keys are errors, so a typo does not
//! silently turn a profile off.
//!
//! ```toml
//! name = "nano"
//!
//! [matcher]
//! command = '^nano\b'        # regex on the command that started the app
//! title = '- nano$'          # regex on the window title (either or both)
//! alt_screen_only = true     # the default
//!
//! [[buttons]]
//! label = { en = "Save", ru = "Сохранить" }   # or: label = "Save"
//! keys = "C-o"                                 # notation of `parse_keys`
//! secondary = false                            # true: in the "more" menu
//! ```

use super::error::ProfileError;
use super::label::Label;
use super::matcher::Matcher;
use super::notation::parse_keys;
use moorline_api::term::{TuiButton, TuiMatcher, TuiProfile};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    name: String,
    matcher: MatcherFile,
    #[serde(default)]
    buttons: Vec<ButtonFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatcherFile {
    command: Option<String>,
    title: Option<String>,
    #[serde(default = "yes")]
    alt_screen_only: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ButtonFile {
    label: Label,
    keys: String,
    icon: Option<String>,
    #[serde(default)]
    secondary: bool,
}

/// A loaded profile: patterns compiled, labels per locale.
#[derive(Debug)]
pub(super) struct Profile {
    pub(super) name: String,
    pub(super) matcher: Matcher,
    buttons: Vec<Button>,
}

#[derive(Debug)]
struct Button {
    label: Label,
    keys: String,
    icon: Option<String>,
    secondary: bool,
}

impl Profile {
    /// Parses one file. A broken button is left out and reported; anything else wrong with the
    /// file rejects it.
    pub(super) fn parse(text: &str) -> Result<(Self, Vec<ProfileError>), ProfileError> {
        let file: ProfileFile = toml::from_str(text)?;
        if file.name.trim().is_empty() {
            return Err(ProfileError::NoName);
        }
        let matcher = Matcher::new(TuiMatcher {
            command: file.matcher.command,
            title: file.matcher.title,
            alt_screen_only: file.matcher.alt_screen_only,
        })?;
        let mut problems = Vec::new();
        let mut buttons = Vec::new();
        for button in file.buttons {
            let problem = button
                .label
                .problem()
                .or_else(|| parse_keys(&button.keys).err().map(Into::into));
            match problem {
                Some(problem) => problems.push(ProfileError::Button {
                    keys: button.keys,
                    problem,
                }),
                None => buttons.push(Button {
                    label: button.label,
                    keys: button.keys,
                    icon: button.icon,
                    secondary: button.secondary,
                }),
            }
        }
        let profile = Self {
            name: file.name,
            matcher,
            buttons,
        };
        Ok((profile, problems))
    }

    /// The profile as the API carries it, labels in `locale`.
    pub(super) fn to_api(&self, locale: &str) -> TuiProfile {
        TuiProfile {
            name: self.name.clone(),
            matcher: self.matcher.source().clone(),
            buttons: self
                .buttons
                .iter()
                .map(|button| TuiButton {
                    label: button.label.resolve(locale),
                    keys: button.keys.clone(),
                    icon: button.icon.clone(),
                    secondary: button.secondary,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_a_typo_or_a_bad_button_is_reported() {
        let typo = "name = \"x\"\n[matcher]\ncomand = '^x'\n";
        let error = Profile::parse(typo).unwrap_err();
        assert!(matches!(error, ProfileError::Toml(_)));
        assert!(error.to_string().contains("comand"));
        let text = "name = \"x\"\n[matcher]\ncommand = '^x'\n\
                    [[buttons]]\nlabel = \"Ok\"\nkeys = \"C-o\"\n\
                    [[buttons]]\nlabel = \"Bad\"\nkeys = \"F99\"\n";
        let (profile, problems) = Profile::parse(text).unwrap();
        assert_eq!(profile.to_api("en").buttons.len(), 1);
        assert_eq!(problems.len(), 1);
        assert!(matches!(&problems[0], ProfileError::Button { keys, .. } if keys == "F99"));
        assert!(profile.matcher.source().alt_screen_only);
    }
}

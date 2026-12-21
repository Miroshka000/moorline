//! Which TUI button profile applies right now. The command comes from the shell (OSC 133)
//! when it reports one, otherwise from the prompt line the user pressed Enter on (read again
//! once the shell's echo arrives) and from what was typed since the previous Enter.

use super::{command_candidates, reported_command_candidates};
use moorline_api::term::{Key, Modifiers, TuiProfile, TuiProfiles};

/// State behind the floating button bar.
#[derive(Debug, Default)]
pub(crate) struct TuiOverlay {
    reported: Option<String>,
    prompt_line: Option<String>,
    /// What was typed before the last Enter.
    typed: Option<String>,
    /// What has been typed since the last Enter.
    typing: String,
    /// Absolute line of the prompt the last Enter was pressed on.
    command_line: Option<i64>,
    title: String,
    alt_screen: bool,
    profile: Option<TuiProfile>,
    /// The user closed the bar; it comes back with the next full-screen app.
    hidden: bool,
}

impl TuiOverlay {
    /// The shell reported the command it started (`None`: it did not say which).
    pub(crate) fn command_started(&mut self, command: Option<String>) {
        self.reported = command.filter(|c| !c.trim().is_empty());
    }

    /// Printable text went to the shell.
    pub(crate) fn text_typed(&mut self, text: &str) {
        if !text.chars().any(char::is_control) {
            self.typing.push_str(text);
        }
    }

    /// A key went to the shell; true for a plain Enter, which runs the line.
    pub(crate) fn key_pressed(&mut self, key: &Key, mods: Modifiers) -> bool {
        match key {
            Key::Enter => return mods == Modifiers::default(),
            Key::Backspace => {
                self.typing.pop();
            }
            // History, cancel and line kill replace the line with something we cannot see.
            Key::Up | Key::Down | Key::Escape => self.typing.clear(),
            Key::Char('c' | 'u' | 'C' | 'U') if mods.ctrl => self.typing.clear(),
            _ => {}
        }
        false
    }

    /// Enter ran the line `prompt_line` at absolute line `abs_line` (outside full-screen apps).
    pub(crate) fn enter_pressed(&mut self, prompt_line: &str, abs_line: i64) {
        let typed = std::mem::take(&mut self.typing);
        if self.alt_screen {
            return;
        }
        self.prompt_line = Some(prompt_line.to_owned());
        self.typed = (!typed.trim().is_empty()).then_some(typed);
        self.command_line = Some(abs_line);
        self.reported = None;
    }

    /// The line the last Enter ran, while it can still be read again.
    pub(crate) fn command_line(&self) -> Option<i64> {
        self.command_line.filter(|_| !self.alt_screen)
    }

    /// The prompt line as it reads now: the echo of a fast Enter arrives after the key.
    pub(crate) fn prompt_line_updated(&mut self, prompt_line: &str) {
        if !self.alt_screen && self.prompt_line.is_some() {
            self.prompt_line = Some(prompt_line.to_owned());
        }
    }

    pub(crate) fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }

    /// Records whether a full-screen app is on; true when that changed.
    pub(crate) fn set_alt_screen(&mut self, on: bool) -> bool {
        if self.alt_screen && !on {
            self.hidden = false;
        }
        let changed = self.alt_screen != on;
        self.alt_screen = on;
        changed
    }

    /// Picks the profile again; true when the visible bar changed.
    pub(crate) fn refresh(&mut self, profiles: &dyn TuiProfiles) -> bool {
        let before = self.profile().map(|p| p.name.clone());
        self.profile = self.find(profiles);
        before != self.profile().map(|p| p.name.clone())
    }

    fn find(&self, profiles: &dyn TuiProfiles) -> Option<TuiProfile> {
        let candidates = match &self.reported {
            Some(command) => reported_command_candidates(command),
            None => self
                .prompt_line
                .iter()
                .chain(&self.typed)
                .flat_map(|line| command_candidates(line))
                .collect(),
        };
        candidates
            .iter()
            .find_map(|command| {
                profiles.active_profile(Some(command), &self.title, self.alt_screen)
            })
            .or_else(|| profiles.active_profile(None, &self.title, self.alt_screen))
    }

    /// The profile whose buttons are shown, if any.
    pub(crate) fn profile(&self) -> Option<&TuiProfile> {
        self.profile.as_ref().filter(|_| !self.hidden)
    }

    /// Closes the bar until the current full-screen app ends.
    pub(crate) fn hide(&mut self) {
        self.hidden = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::FakeTuiProfiles;

    fn name(overlay: &TuiOverlay) -> Option<&str> {
        overlay.profile().map(|p| p.name.as_str())
    }

    #[test]
    fn typed_command_picks_the_profile_in_the_alt_screen() {
        let profiles = FakeTuiProfiles::default();
        let mut overlay = TuiOverlay::default();
        overlay.enter_pressed("deploy@web-1:~$ sudo nano /etc/hosts", 10);
        assert_eq!(overlay.command_line(), Some(10));
        assert!(!overlay.refresh(&profiles), "no bar outside the alt screen");
        overlay.set_alt_screen(true);
        assert_eq!(overlay.command_line(), None);
        assert!(overlay.refresh(&profiles));
        assert_eq!(name(&overlay), Some("nano"));
        overlay.hide();
        assert!(overlay.profile().is_none());
        overlay.set_alt_screen(false);
        overlay.refresh(&profiles);
        assert!(overlay.profile().is_none());
        overlay.set_alt_screen(true);
        overlay.refresh(&profiles);
        assert_eq!(name(&overlay), Some("nano"));
    }

    #[test]
    fn a_reported_command_wins_over_the_typed_line() {
        let profiles = FakeTuiProfiles::default();
        let mut overlay = TuiOverlay::default();
        overlay.text_typed("./run.sh");
        overlay.enter_pressed("$ ./run.sh", 0);
        overlay.command_started(Some("htop".to_owned()));
        overlay.set_alt_screen(true);
        overlay.refresh(&profiles);
        assert_eq!(name(&overlay), Some("htop"));
        // A reported pipeline ends in the pager that took the screen.
        overlay.command_started(Some("git log | less".to_owned()));
        overlay.refresh(&profiles);
        assert_eq!(name(&overlay), Some("less"));
    }

    #[test]
    fn enter_inside_a_full_screen_app_changes_nothing() {
        let profiles = FakeTuiProfiles::default();
        let mut overlay = TuiOverlay::default();
        overlay.enter_pressed("$ less /var/log/syslog", 0);
        overlay.set_alt_screen(true);
        overlay.enter_pressed("some line inside less", 5);
        overlay.prompt_line_updated("other text");
        overlay.refresh(&profiles);
        assert_eq!(name(&overlay), Some("less"));
    }

    #[test]
    fn a_fast_enter_finds_the_command_in_the_echo_or_the_typing() {
        let profiles = FakeTuiProfiles::default();
        // Enter beat the echo: the line had only the prompt.
        let mut overlay = TuiOverlay::default();
        overlay.enter_pressed("tester@target-a:~$ ", 0);
        overlay.prompt_line_updated("tester@target-a:~$ vim notes.txt");
        overlay.set_alt_screen(true);
        overlay.refresh(&profiles);
        assert_eq!(name(&overlay), Some("vim"));
        // The echo came together with the app: what was typed still tells.
        let mut overlay = TuiOverlay::default();
        overlay.text_typed("htop -d 5x");
        overlay.key_pressed(&Key::Backspace, Modifiers::default());
        assert!(overlay.key_pressed(&Key::Enter, Modifiers::default()));
        overlay.enter_pressed("tester@target-a:~$ ", 0);
        overlay.set_alt_screen(true);
        overlay.refresh(&profiles);
        assert_eq!(name(&overlay), Some("htop"));
    }

    #[test]
    fn history_and_line_kill_forget_the_typing() {
        let mut overlay = TuiOverlay::default();
        overlay.text_typed("nano x");
        overlay.key_pressed(&Key::Up, Modifiers::default());
        overlay.enter_pressed("$ ", 0);
        assert_eq!(overlay.typed, None);
        overlay.text_typed("vim");
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        overlay.key_pressed(&Key::Char('u'), ctrl);
        overlay.enter_pressed("$ ", 0);
        assert_eq!(overlay.typed, None);
    }
}

//! Which command a prompt line runs, for TUI profiles when the shell does not report commands
//! (no OSC 133 shell integration): the line under the cursor when Enter was pressed.

/// Ends of common prompts: bash/sh, root, zsh/tcsh, fish/PowerShell, starship, oh-my-zsh.
const PROMPT_MARKERS: [&str; 6] = ["$ ", "# ", "% ", "> ", "❯ ", "➜ "];
/// Commands that run the next word as the real command.
const WRAPPERS: [&str; 7] = ["env", "exec", "command", "nohup", "time", "nice", "builtin"];
/// Privilege tools whose options may come before the command.
const PRIVILEGE_TOOLS: [&str; 2] = ["sudo", "doas"];
/// `sudo`/`doas` options that take a value as the next word.
const OPTIONS_WITH_VALUE: [&str; 8] = ["-u", "-g", "-C", "-h", "-p", "-U", "-r", "-t"];

/// Commands the line may have run, most likely first: the text after the first prompt marker
/// and its pipeline stages from the last, the whole line, then every shorter tail that starts
/// at a word.
pub(crate) fn command_candidates(line: &str) -> Vec<String> {
    let line = line.trim();
    let mut candidates = Candidates::default();
    if let Some(start) = PROMPT_MARKERS
        .iter()
        .filter_map(|marker| line.find(marker).map(|i| i + marker.len()))
        .min()
    {
        candidates.add_command(&line[start..]);
    }
    candidates.add_tails(line);
    candidates.0
}

/// Commands a command line the shell reported may run: the line, its pipeline stages from the
/// last (`git log | less` pages through `less`), then every shorter tail that starts at a word.
pub(crate) fn reported_command_candidates(command: &str) -> Vec<String> {
    let command = command.trim();
    let mut candidates = Candidates::default();
    candidates.add_command(command);
    candidates.add_tails(command);
    candidates.0
}

/// Distinct candidates in the order found.
#[derive(Default)]
struct Candidates(Vec<String>);

impl Candidates {
    fn add(&mut self, text: &str) {
        let command = strip_wrappers(text).trim();
        if !command.is_empty() && !self.0.iter().any(|c| c == command) {
            self.0.push(command.to_owned());
        }
    }

    /// `command`, then its pipeline stages from the last: the app on the screen is usually the
    /// last stage.
    fn add_command(&mut self, command: &str) {
        self.add(command);
        for stage in command.rsplit('|') {
            self.add(stage);
        }
    }

    /// `line`, then every tail of it that starts at a word.
    fn add_tails(&mut self, line: &str) {
        self.add(line);
        for (i, c) in line.char_indices() {
            if c.is_whitespace() {
                self.add(&line[i..]);
            }
        }
    }
}

/// `command` without leading variable assignments, wrappers and `sudo`/`doas` with options.
fn strip_wrappers(command: &str) -> &str {
    let mut rest = command.trim_start();
    loop {
        let (word, tail) = split_word(rest);
        if PRIVILEGE_TOOLS.contains(&word) {
            rest = skip_options(tail);
        } else if WRAPPERS.contains(&word) || is_assignment(word) {
            rest = tail;
        } else {
            return rest;
        }
    }
}

fn skip_options(mut rest: &str) -> &str {
    loop {
        let (word, tail) = split_word(rest);
        if !word.starts_with('-') {
            return rest;
        }
        rest = if OPTIONS_WITH_VALUE.contains(&word) {
            split_word(tail).1
        } else {
            tail
        };
    }
}

fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    (&text[..end], text[end..].trim_start())
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.starts_with(|c: char| c.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_after_the_prompt_comes_first() {
        assert_eq!(
            command_candidates("deploy@web-1:~$ nano /etc/hosts")[0],
            "nano /etc/hosts"
        );
        assert_eq!(command_candidates("root@db:/# htop")[0], "htop");
        assert_eq!(
            command_candidates("~/src ❯ nvim main.rs")[0],
            "nvim main.rs"
        );
        assert_eq!(command_candidates("PS C:\\> vim x")[0], "vim x");
        assert_eq!(command_candidates("htop")[0], "htop");
    }

    #[test]
    fn sudo_env_and_wrappers_are_skipped() {
        assert_eq!(
            command_candidates("$ sudo -u root -E nano /etc/sudoers")[0],
            "nano /etc/sudoers"
        );
        assert_eq!(
            command_candidates("$ TERM=xterm env LANG=C less x")[0],
            "less x"
        );
        assert_eq!(command_candidates("$ doas vim y")[0], "vim y");
    }

    #[test]
    fn unknown_prompts_still_yield_the_command_as_a_tail() {
        let candidates = command_candidates("host:~ top -d 1");
        assert!(
            candidates.contains(&"top -d 1".to_owned()),
            "{candidates:?}"
        );
        assert!(command_candidates("   ").is_empty());
    }

    #[test]
    fn the_last_pipeline_stage_comes_before_word_tails() {
        assert_eq!(
            reported_command_candidates("ls -la / | less"),
            [
                "ls -la / | less",
                "less",
                "ls -la /",
                "-la / | less",
                "/ | less",
                "| less"
            ]
        );
        let candidates = reported_command_candidates("echo '$ vim' | sudo less");
        assert_eq!(candidates[..2], ["echo '$ vim' | sudo less", "less"]);
        assert_eq!(
            command_candidates("$ git log | less")[..2],
            ["git log | less", "less"]
        );
    }
}

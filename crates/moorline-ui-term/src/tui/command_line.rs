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

/// Commands the line may have run, most likely first: the text after the first prompt marker,
/// the whole line, then every shorter tail that starts at a word.
pub(crate) fn command_candidates(line: &str) -> Vec<String> {
    let line = line.trim();
    let mut candidates: Vec<String> = Vec::new();
    let mut add = |text: &str| {
        let command = strip_wrappers(text).trim();
        if !command.is_empty() && !candidates.iter().any(|c| c == command) {
            candidates.push(command.to_owned());
        }
    };
    if let Some(start) = PROMPT_MARKERS
        .iter()
        .filter_map(|marker| line.find(marker).map(|i| i + marker.len()))
        .min()
    {
        add(&line[start..]);
    }
    add(line);
    for (i, c) in line.char_indices() {
        if c.is_whitespace() {
            add(&line[i..]);
        }
    }
    candidates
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
}

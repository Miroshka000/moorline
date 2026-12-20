/// Characters that let a shell chain, substitute, redirect, expand or escape. A command with
/// any of them (or a control character such as a newline) is not simple.
pub const SHELL_METACHARACTERS: &[char] = &[
    ';', '&', '|', '$', '`', '<', '>', '(', ')', '\\', '\'', '"', '{', '}', '[', ']', '*', '?',
    '!', '^',
];

/// True when `command` is one plain command: no shell metacharacters, no control characters.
pub fn is_simple_command(command: &str) -> bool {
    !command.trim().is_empty()
        && !command
            .chars()
            .any(|c| c.is_control() || SHELL_METACHARACTERS.contains(&c))
}

/// Trims and collapses runs of spaces and tabs to one space, for matching commands. Newlines
/// stay: `a\nb` is two commands and must never compare equal to `a b`.
pub fn normalize_command(command: &str) -> String {
    command
        .split([' ', '\t'])
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_corpus::SHELL_SYNTAX;

    #[test]
    fn simple_command_rejects_shell_syntax() {
        assert!(is_simple_command("systemctl status nginx"));
        assert!(is_simple_command("df -h ~"));
        for cmd in SHELL_SYNTAX.iter().copied().chain(["", "   "]) {
            assert!(!is_simple_command(cmd), "{cmd:?}");
        }
    }

    #[test]
    fn normalize_collapses_blanks_but_keeps_newlines() {
        assert_eq!(normalize_command("  du \t -sh   /var "), "du -sh /var");
        assert_eq!(normalize_command("ls\nrm -rf ~"), "ls\nrm -rf ~");
        assert_ne!(
            normalize_command("ls rm -rf ~"),
            normalize_command("ls\nrm -rf ~")
        );
    }
}

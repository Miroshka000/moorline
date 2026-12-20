/// Characters that let a shell chain, substitute, redirect, expand or escape. A command with
/// any of them (or a control character such as a newline) is not simple.
const SHELL_METACHARACTERS: &[char] = &[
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
    let mut normalized = String::with_capacity(command.len());
    let mut pending_space = false;
    for c in command.trim_matches([' ', '\t']).chars() {
        if c == ' ' || c == '\t' {
            pending_space = true;
            continue;
        }
        if pending_space {
            normalized.push(' ');
            pending_space = false;
        }
        normalized.push(c);
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_command_rejects_shell_syntax() {
        assert!(is_simple_command("systemctl status nginx"));
        assert!(is_simple_command("df -h ~"));
        for cmd in [
            "ls; rm -rf ~",
            "ls && rm -rf ~",
            "ls | sh",
            "echo $(id)",
            "echo `id`",
            "cat < /etc/shadow",
            "echo x > /etc/passwd",
            "ls\nrm -rf ~",
            "ls\rrm",
            "rm -rf {a,b}",
            "rm *",
            "echo 'x'",
            r"ls \; rm",
            "",
            "   ",
        ] {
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

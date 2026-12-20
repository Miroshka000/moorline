use super::glob::{glob_match_chars, has_wildcards};
use super::{glob_escape, is_simple_command, normalize_command};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubjectKind {
    Command,
    Path,
    Name,
}

/// Which allow patterns may match a subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AllowGuard {
    Any,
    /// Only patterns without wildcards, compared with the exact text: a command with shell syntax
    /// (blanks can change its meaning, e.g. in a `<<-` heredoc) or a path with a backslash (a
    /// separator on Windows hosts).
    ExactOnly,
    /// None: a relative path that climbs above its start.
    Never,
}

/// What rule patterns are compared with: one call part's subject, prepared once.
///
/// Deny and ask rules and the built-in path lists see the loose form: commands with runs of
/// blanks collapsed; paths with `\` read as `/`, `.` and `..` resolved (`..` stops at the root,
/// as the OS does) and letters compared without case. Allow rules and grants see the exact
/// form: a command with shell syntax as written, a path with only `.` and `..` resolved.
#[derive(Debug, Clone)]
pub struct RuleSubject {
    kind: SubjectKind,
    text: String,
    loose: Vec<char>,
    exact: Vec<char>,
    allow: AllowGuard,
}

impl RuleSubject {
    /// A free-form command (`exec`).
    pub fn command(raw: &str) -> Self {
        let text = normalize_command(raw);
        if is_simple_command(raw) {
            let exact = text.clone();
            return Self::new(SubjectKind::Command, text, &exact, AllowGuard::Any);
        }
        Self::new(SubjectKind::Command, text, raw, AllowGuard::ExactOnly)
    }

    /// An absolute path on a host, or a canonical path on this machine with `/` separators.
    pub fn path(raw: &str) -> Self {
        let slashed = raw.replace('\\', "/");
        match (normalize_path(&slashed), normalize_path(raw)) {
            (Some(loose), Some(exact)) => {
                let allow = if raw.contains('\\') {
                    AllowGuard::ExactOnly
                } else {
                    AllowGuard::Any
                };
                Self::new(SubjectKind::Path, loose, &exact, allow)
            }
            _ => Self::new(SubjectKind::Path, slashed, raw, AllowGuard::Never),
        }
    }

    /// A unit, container, image, forward spec or other name, compared as is.
    pub fn name(raw: &str) -> Self {
        Self::new(SubjectKind::Name, raw.to_owned(), raw, AllowGuard::Any)
    }

    /// The loose text deny and ask rules see; shown to the user.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_path(&self) -> bool {
        self.kind == SubjectKind::Path
    }

    /// A pattern matching exactly this subject (what grants save), or `None` when no allow
    /// rule could ever match it.
    pub fn exact_pattern(&self) -> Option<String> {
        let exact: String = self.exact.iter().collect();
        (self.allow != AllowGuard::Never).then(|| glob_escape(&exact))
    }

    pub(super) fn admits_allow(&self, pattern: &str) -> bool {
        match self.allow {
            AllowGuard::Any => true,
            AllowGuard::ExactOnly => !has_wildcards(pattern),
            AllowGuard::Never => false,
        }
    }

    /// Deny and ask rules, the built-in path lists: paths compare letters without case.
    pub(crate) fn matches_loosely(&self, pattern: &str) -> bool {
        glob_match_chars(pattern, &self.loose, self.is_path())
    }

    pub(super) fn matches_exactly(&self, pattern: &str) -> bool {
        glob_match_chars(pattern, &self.exact, false)
    }

    fn new(kind: SubjectKind, text: String, exact: &str, allow: AllowGuard) -> Self {
        Self {
            kind,
            loose: text.chars().collect(),
            text,
            exact: exact.chars().collect(),
            allow,
        }
    }
}

/// `/a/./b/../c` → `/a/c`, `C:/x/../y` → `C:/y`, `/../etc` → `/etc` (`..` at the root stays
/// there). `None` when a relative path climbs above its start.
fn normalize_path(path: &str) -> Option<String> {
    let (root, rest) = split_root(path);
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.pop().is_some() || !root.is_empty() => {}
            ".." => return None,
            name => parts.push(name),
        }
    }
    Some(format!("{root}{}", parts.join("/")))
}

/// `/` for POSIX paths, `C:/` for Windows ones, nothing for relative paths.
fn split_root(path: &str) -> (&str, &str) {
    if let Some(rest) = path.strip_prefix('/') {
        return ("/", rest);
    }
    let bytes = path.as_bytes();
    let has_drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    if has_drive {
        path.split_at(3)
    } else {
        ("", path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_lose_dot_segments_and_extra_slashes() {
        for (raw, normal) in [
            ("/etc/x/../shadow", "/etc/shadow"),
            ("/srv/./a//b/", "/srv/a/b"),
            ("//etc/shadow", "/etc/shadow"),
            ("/", "/"),
            ("C:/Users/me/../me/share/a.txt", "C:/Users/me/share/a.txt"),
            ("relative/./x", "relative/x"),
        ] {
            assert_eq!(normalize_path(raw).as_deref(), Some(normal), "{raw}");
        }
    }

    #[test]
    fn climbing_above_the_root_stops_at_the_root() {
        for (raw, normal) in [
            ("/../etc/shadow", "/etc/shadow"),
            ("/a/../../b", "/b"),
            ("C:/../Windows", "C:/Windows"),
        ] {
            let subject = RuleSubject::path(raw);
            assert_eq!(subject.text(), normal, "{raw}");
            assert_eq!(subject.exact_pattern().as_deref(), Some(normal), "{raw}");
        }
        let relative = RuleSubject::path("../x");
        assert_eq!(relative.exact_pattern(), None);
        assert!(!relative.admits_allow("*"));
    }

    #[test]
    fn paths_compare_loosely_without_case_and_with_backslashes_as_separators() {
        let mac = RuleSubject::path("/Users/Me/.SSH/id_ed25519");
        assert!(mac.matches_loosely("*/.ssh/*"));
        assert!(!mac.matches_exactly("*/.ssh/*"));

        let windows = RuleSubject::path(r"/C:/Users/me\.ssh\id_ed25519");
        assert!(windows.matches_loosely("*/.ssh/*"));
        assert!(!windows.admits_allow("/C:/Users/me/*"));
        let grant = windows.exact_pattern().unwrap();
        assert!(windows.admits_allow(&grant) && windows.matches_exactly(&grant));
    }

    #[test]
    fn commands_with_shell_syntax_admit_only_their_exact_text() {
        let simple = RuleSubject::command("du  -sh /var");
        assert_eq!(simple.text(), "du -sh /var");
        assert!(simple.admits_allow("du *"));
        assert_eq!(simple.exact_pattern().as_deref(), Some("du -sh /var"));

        let compound = RuleSubject::command("ls  | wc -l");
        assert_eq!(compound.text(), "ls | wc -l");
        assert!(!compound.admits_allow("ls *"));
        assert_eq!(compound.exact_pattern().as_deref(), Some("ls  | wc -l"));
    }
}

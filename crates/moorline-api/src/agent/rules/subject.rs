use super::glob::{glob_match_chars, has_wildcards};
use super::{glob_escape, is_simple_command, normalize_command};

/// Which allow patterns may match a subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AllowGuard {
    Any,
    /// Only patterns without wildcards: a command with shell syntax.
    ExactOnly,
    /// None: a path that climbs above its root with `..`.
    Never,
}

/// What rule patterns are compared with: one call part's subject, prepared once.
///
/// Commands collapse runs of blanks, paths drop `.` and `..` segments (a path that climbs above
/// its root keeps its raw text and never matches an allow rule), local paths are compared
/// without case by deny and ask rules.
#[derive(Debug, Clone)]
pub struct RuleSubject {
    text: String,
    chars: Vec<char>,
    allow: AllowGuard,
    fold_case: bool,
}

impl RuleSubject {
    /// A free-form command (`exec`).
    pub fn command(raw: &str) -> Self {
        let allow = if is_simple_command(raw) {
            AllowGuard::Any
        } else {
            AllowGuard::ExactOnly
        };
        Self::new(normalize_command(raw), allow, false)
    }

    /// An absolute path on a host.
    pub fn remote_path(raw: &str) -> Self {
        Self::path(raw, false)
    }

    /// A canonical path on this machine with `/` separators.
    pub fn local_path(raw: &str) -> Self {
        Self::path(raw, true)
    }

    /// A unit, container, image, forward spec or other name, compared as is.
    pub fn name(raw: &str) -> Self {
        Self::new(raw.to_owned(), AllowGuard::Any, false)
    }

    /// The normalized text rules see.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// A pattern matching exactly this subject (what grants save), or `None` when no allow
    /// rule could ever match it.
    pub fn exact_pattern(&self) -> Option<String> {
        (self.allow != AllowGuard::Never).then(|| glob_escape(&self.text))
    }

    pub(super) fn admits_allow(&self, pattern: &str) -> bool {
        match self.allow {
            AllowGuard::Any => true,
            AllowGuard::ExactOnly => !has_wildcards(pattern),
            AllowGuard::Never => false,
        }
    }

    /// Deny and ask rules, sensitive and secret path lists: case-insensitive on local paths.
    pub(crate) fn matches_loosely(&self, pattern: &str) -> bool {
        glob_match_chars(pattern, &self.chars, self.fold_case)
    }

    pub(super) fn matches_exactly(&self, pattern: &str) -> bool {
        glob_match_chars(pattern, &self.chars, false)
    }

    fn path(raw: &str, fold_case: bool) -> Self {
        match normalize_path(raw) {
            Some(text) => Self::new(text, AllowGuard::Any, fold_case),
            None => Self::new(raw.to_owned(), AllowGuard::Never, fold_case),
        }
    }

    fn new(text: String, allow: AllowGuard, fold_case: bool) -> Self {
        let chars = text.chars().collect();
        Self {
            text,
            chars,
            allow,
            fold_case,
        }
    }
}

/// `/a/./b/../c` → `/a/c`, `C:/x/../y` → `C:/y`. `None` when `..` climbs above the root.
fn normalize_path(path: &str) -> Option<String> {
    let (root, rest) = split_root(path);
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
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
            ("/", "/"),
            ("C:/Users/me/../me/share/a.txt", "C:/Users/me/share/a.txt"),
            ("relative/./x", "relative/x"),
        ] {
            assert_eq!(normalize_path(raw).as_deref(), Some(normal), "{raw}");
        }
    }

    #[test]
    fn climbing_above_the_root_is_not_normalized() {
        for raw in ["/../etc/shadow", "/a/../../b", "C:/../Windows"] {
            assert_eq!(normalize_path(raw), None, "{raw}");
            let subject = RuleSubject::remote_path(raw);
            assert_eq!(subject.text(), raw);
            assert_eq!(subject.exact_pattern(), None);
            assert!(!subject.admits_allow("*"));
        }
    }

    #[test]
    fn commands_with_shell_syntax_admit_only_exact_patterns() {
        let simple = RuleSubject::command("du  -sh /var");
        assert_eq!(simple.text(), "du -sh /var");
        assert!(simple.admits_allow("du *"));
        let compound = RuleSubject::command("ls | wc -l");
        assert!(!compound.admits_allow("ls *"));
        assert!(compound.admits_allow(&compound.exact_pattern().unwrap()));
    }
}

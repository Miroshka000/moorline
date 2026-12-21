//! Argument checks of the read-only allowlist: which flags a program may get and what its other
//! words may be. An unknown flag makes the command a plain Exec.

/// What the words that are not flags may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Positional {
    None,
    /// Paths and file names (`/var`, `.`, `logs`).
    Path,
    /// Users, containers, interfaces: letters, digits and `._@:-`.
    Name,
    Number,
    /// Filter expressions of `ss` and `journalctl`: any word without a leading `-`.
    Any,
}

/// Flags and words one program accepts. Flag lists are space-separated.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spec {
    /// One-letter flags without a value; they may be clustered (`-tlnp`).
    short: &'static str,
    /// Long flags without a value; an entry ending in `=` accepts `--flag=value`.
    long: &'static str,
    /// Flags followed by a value (`-n 50`, `--unit nginx`); `--flag=value` works too.
    valued: &'static str,
    positional: Positional,
    max_positional: usize,
}

impl Spec {
    pub(super) const fn new(short: &'static str, long: &'static str) -> Self {
        Self {
            short,
            long,
            valued: "",
            positional: Positional::None,
            max_positional: 0,
        }
    }

    pub(super) const fn values(mut self, valued: &'static str) -> Self {
        self.valued = valued;
        self
    }

    pub(super) const fn words(mut self, kind: Positional, max: usize) -> Self {
        self.positional = kind;
        self.max_positional = max;
        self
    }

    /// The words that are not flags, or `None` when a word breaks the spec.
    pub(super) fn positionals<'a>(&self, args: &[&'a str]) -> Option<Vec<&'a str>> {
        let mut positional = Vec::new();
        let mut words = args.iter();
        while let Some(&word) = words.next() {
            if word == "--" {
                positional.extend(words.by_ref().copied());
                break;
            }
            if let Some(long) = word.strip_prefix("--") {
                if self.valued_long(long) {
                    words.next()?;
                } else if !self.long_ok(long) {
                    return None;
                }
            } else if word.len() > 1 && word.starts_with('-') && !is_number(word) {
                if self.is_valued(word) {
                    words.next()?;
                } else if !word[1..].chars().all(|c| self.short.contains(c)) {
                    return None;
                }
            } else {
                positional.push(word);
            }
        }
        let fits = positional.len() <= self.max_positional
            && positional.iter().all(|word| word_ok(self.positional, word));
        fits.then_some(positional)
    }

    pub(super) fn accepts(&self, args: &[&str]) -> bool {
        self.positionals(args).is_some()
    }

    fn is_valued(&self, flag: &str) -> bool {
        self.valued.split_whitespace().any(|v| v == flag)
    }

    /// `--flag` (no `=`) that takes the next word as its value.
    fn valued_long(&self, long: &str) -> bool {
        !long.contains('=') && self.is_valued(&format!("--{long}"))
    }

    fn long_ok(&self, long: &str) -> bool {
        let mut flags = self.long.split_whitespace();
        match long.split_once('=') {
            Some((name, _)) => {
                flags.any(|f| f == format!("--{name}=")) || self.is_valued(&format!("--{name}"))
            }
            None => flags.any(|f| f == format!("--{long}")),
        }
    }
}

fn is_number(word: &str) -> bool {
    let digits = word.strip_prefix('-').unwrap_or(word);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

/// Users, containers, images, interfaces: no leading `-`, letters, digits and `._@:/-`.
pub(super) fn is_name(word: &str) -> bool {
    !word.starts_with('-')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | ':' | '/' | '-'))
}

fn word_ok(kind: Positional, word: &str) -> bool {
    match kind {
        Positional::None => false,
        Positional::Path | Positional::Any => !word.starts_with('-'),
        Positional::Name => is_name(word),
        Positional::Number => !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOURNAL: Spec = Spec::new("qr", "--no-pager --since=")
        .values("-u -n --unit")
        .words(Positional::Any, 4);

    #[test]
    fn clusters_values_and_long_forms() {
        assert!(JOURNAL.accepts(&["-u", "nginx", "-n", "50", "--no-pager"]));
        assert!(JOURNAL.accepts(&["-qr", "--unit", "nginx", "--since=-1h"]));
        assert!(JOURNAL.accepts(&["--unit=nginx", "_PID=1"]));
        assert!(!JOURNAL.accepts(&["-f"]));
        assert!(!JOURNAL.accepts(&["--vacuum-size=1M"]));
        assert!(!JOURNAL.accepts(&["-u"]), "a value is missing");
        assert!(!JOURNAL.accepts(&["-qf"]));
        assert!(!JOURNAL.accepts(&["--", "-rf"]));
    }

    #[test]
    fn positional_kinds_and_limits() {
        let names = Spec::new("", "").words(Positional::Name, 1);
        assert!(names.accepts(&["web_1"]));
        assert!(!names.accepts(&["a", "b"]));
        assert!(!names.accepts(&["a;b"]));
        assert!(!names.accepts(&["-rf"]));
        let numbers = Spec::new("", "").words(Positional::Number, 2);
        assert!(numbers.accepts(&["1", "5"]));
        assert!(!numbers.accepts(&["1s"]));
    }
}

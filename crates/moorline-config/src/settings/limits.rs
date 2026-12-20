use moorline_api::settings::{
    MAX_TRANSFER_CONNECTIONS_PER_HOST, MAX_TRANSFER_PARALLEL_FILES, Settings,
};
use std::ops::RangeInclusive;

/// Terminal font sizes, in points.
pub const TERMINAL_FONT_SIZES: RangeInclusive<f32> = 6.0..=72.0;
/// Most scrollback lines a terminal keeps.
pub const MAX_SCROLLBACK_LINES: u32 = 1_000_000;
/// UI languages with translations.
pub const LANGUAGES: [&str; 2] = ["en", "ru"];

/// One field's rule: what is wrong with it, and how to put back the default.
struct Check {
    field: &'static str,
    problem: fn(&Settings) -> Option<String>,
    reset: fn(&mut Settings, &Settings),
}

fn is_hex_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn outside<T: PartialOrd + std::fmt::Display>(
    value: T,
    range: RangeInclusive<T>,
) -> Option<String> {
    (!range.contains(&value))
        .then(|| format!("must be between {} and {}", range.start(), range.end()))
}

const CHECKS: [Check; 8] = [
    Check {
        field: "accent",
        problem: |s| {
            let bad = s.accent.as_deref().is_some_and(|a| !is_hex_color(a));
            bad.then(|| "must be a #rrggbb color".to_owned())
        },
        reset: |s, d| s.accent.clone_from(&d.accent),
    },
    Check {
        field: "ui_font",
        problem: |s| {
            let empty = s.ui_font.as_deref().is_some_and(|f| f.trim().is_empty());
            empty.then(|| "must name a font (leave it out for the system font)".to_owned())
        },
        reset: |s, d| s.ui_font.clone_from(&d.ui_font),
    },
    Check {
        field: "terminal_font",
        problem: |s| {
            s.terminal_font
                .trim()
                .is_empty()
                .then(|| "must name a font".to_owned())
        },
        reset: |s, d| s.terminal_font.clone_from(&d.terminal_font),
    },
    Check {
        field: "terminal_font_size",
        problem: |s| outside(s.terminal_font_size, TERMINAL_FONT_SIZES),
        reset: |s, d| s.terminal_font_size = d.terminal_font_size,
    },
    Check {
        field: "language",
        problem: |s| {
            let unknown = s
                .language
                .as_deref()
                .is_some_and(|l| !LANGUAGES.contains(&l));
            unknown.then(|| format!("must be one of {}", LANGUAGES.join(", ")))
        },
        reset: |s, d| s.language.clone_from(&d.language),
    },
    Check {
        field: "scrollback_lines",
        problem: |s| outside(s.scrollback_lines, 0..=MAX_SCROLLBACK_LINES),
        reset: |s, d| s.scrollback_lines = d.scrollback_lines,
    },
    Check {
        field: "transfer_parallel_files",
        problem: |s| outside(s.transfer_parallel_files, 1..=MAX_TRANSFER_PARALLEL_FILES),
        reset: |s, d| s.transfer_parallel_files = d.transfer_parallel_files,
    },
    Check {
        field: "transfer_connections_per_host",
        problem: |s| {
            let range = 1..=MAX_TRANSFER_CONNECTIONS_PER_HOST;
            outside(s.transfer_connections_per_host, range)
        },
        reset: |s, d| s.transfer_connections_per_host = d.transfer_connections_per_host,
    },
];

/// What is wrong with `settings`, one line per field, named as in `settings.toml`.
pub fn settings_problems(settings: &Settings) -> Vec<String> {
    CHECKS
        .iter()
        .filter_map(|check| (check.problem)(settings).map(|p| format!("{} {p}", check.field)))
        .collect()
}

/// `settings` with every invalid field set back to its default, and the names of those fields.
pub(crate) fn sanitize(mut settings: Settings) -> (Settings, Vec<&'static str>) {
    let defaults = Settings::default();
    let mut reset = Vec::new();
    for check in &CHECKS {
        if (check.problem)(&settings).is_some() {
            (check.reset)(&mut settings, &defaults);
            reset.push(check.field);
        }
    }
    (settings, reset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_valid() {
        assert!(settings_problems(&Settings::default()).is_empty());
    }

    #[test]
    fn every_broken_field_is_named_and_reset() {
        let broken = Settings {
            accent: Some("blue".into()),
            ui_font: Some(" ".into()),
            terminal_font: String::new(),
            terminal_font_size: f32::NAN,
            language: Some("de".into()),
            scrollback_lines: MAX_SCROLLBACK_LINES + 1,
            transfer_parallel_files: 0,
            transfer_connections_per_host: MAX_TRANSFER_CONNECTIONS_PER_HOST + 1,
            ..Settings::default()
        };
        assert_eq!(settings_problems(&broken).len(), CHECKS.len());
        let (fixed, reset) = sanitize(broken);
        assert_eq!(reset.len(), CHECKS.len());
        assert_eq!(fixed, Settings::default());
    }

    #[test]
    fn good_values_pass() {
        let good = Settings {
            accent: Some("#1A2b3C".into()),
            ui_font: Some("Inter".into()),
            terminal_font_size: 72.0,
            language: Some("ru".into()),
            scrollback_lines: 0,
            transfer_parallel_files: MAX_TRANSFER_PARALLEL_FILES,
            ..Settings::default()
        };
        assert!(
            settings_problems(&good).is_empty(),
            "{:?}",
            settings_problems(&good)
        );
        assert_eq!(sanitize(good.clone()).0, good);
        let wrong = Settings {
            accent: Some("#12345g".into()),
            terminal_font_size: 5.5,
            ..Settings::default()
        };
        assert_eq!(settings_problems(&wrong).len(), 2);
    }
}

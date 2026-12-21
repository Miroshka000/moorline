//! `{{name}}` placeholders in snippet bodies: which there are and filling them in.

use std::collections::BTreeMap;

const OPEN: &str = "{{";
const CLOSE: &str = "}}";

/// A piece of a snippet body.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part<'a> {
    Text(&'a str),
    Var(&'a str),
}

/// A piece of a body with the values typed so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// The snippet's own text.
    Text(String),
    /// A value put in for a variable.
    Value(String),
    /// The name of a variable that has no usable value yet.
    Missing(String),
}

/// Why a snippet could not be filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FillError {
    /// The variable has no value yet.
    Missing(String),
    /// The value holds a line break or another control character, which a terminal would run
    /// or interpret on its own.
    ControlCharacter(String),
}

/// A placeholder name: letters, digits, `_`, `-` and `.`, surrounded by optional spaces.
fn variable_name(inner: &str) -> Option<&str> {
    let name = inner.trim();
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
    valid.then_some(name)
}

fn parts(body: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find(OPEN) {
        let after_open = &rest[start + OPEN.len()..];
        let Some(end) = after_open.find(CLOSE) else {
            break;
        };
        let Some(name) = variable_name(&after_open[..end]) else {
            // Not a placeholder (`{{ }}`, `{{a b}}`): keep the braces as text and go on after them.
            parts.push(Part::Text(&rest[..start + OPEN.len()]));
            rest = after_open;
            continue;
        };
        if start > 0 {
            parts.push(Part::Text(&rest[..start]));
        }
        parts.push(Part::Var(name));
        rest = &after_open[end + CLOSE.len()..];
    }
    if !rest.is_empty() {
        parts.push(Part::Text(rest));
    }
    parts
}

/// The placeholder names of `body`, each once, in order of first use.
pub fn variables(body: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for part in parts(body) {
        if let Part::Var(name) = part
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    }
    names
}

/// The value of `name`: single-line plain text.
fn value<'v>(name: &str, values: &'v BTreeMap<String, String>) -> Result<&'v str, FillError> {
    let value = values
        .get(name)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| FillError::Missing(name.to_owned()))?;
    if value.chars().any(char::is_control) {
        return Err(FillError::ControlCharacter(name.to_owned()));
    }
    Ok(value)
}

/// `body` with every placeholder replaced by its value, verbatim: the text goes to the user's
/// own terminal, where they typed both. Values must be single-line plain text.
pub fn fill(body: &str, values: &BTreeMap<String, String>) -> Result<String, FillError> {
    let mut filled = String::with_capacity(body.len());
    for part in parts(body) {
        filled.push_str(match part {
            Part::Text(text) => text,
            Part::Var(name) => value(name, values)?,
        });
    }
    Ok(filled)
}

/// `body` as it stands while the values are being typed.
pub fn preview(body: &str, values: &BTreeMap<String, String>) -> Vec<Piece> {
    parts(body)
        .into_iter()
        .map(|part| match part {
            Part::Text(text) => Piece::Text(text.to_owned()),
            Part::Var(name) => match value(name, values) {
                Ok(value) => Piece::Value(value.to_owned()),
                Err(_) => Piece::Missing(name.to_owned()),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn finds_each_variable_once_in_order() {
        assert_eq!(
            variables("tail -n {{lines}} {{ file }} | grep {{lines}}"),
            ["lines", "file"]
        );
        assert!(variables("sudo systemctl restart nginx").is_empty());
    }

    #[test]
    fn braces_that_are_not_placeholders_stay_text() {
        assert!(variables("echo {{}} {{a b}} {{open").is_empty());
        let body = "docker ps --format '{{json .}}' {{name}}";
        assert_eq!(variables(body), ["name"]);
        assert_eq!(
            fill(body, &values(&[("name", "web")])).unwrap(),
            "docker ps --format '{{json .}}' web"
        );
    }

    #[test]
    fn fills_every_occurrence() {
        let filled = fill(
            "df -h {{path}} && du -sh {{path}}",
            &values(&[("path", "/var/log")]),
        );
        assert_eq!(filled.unwrap(), "df -h /var/log && du -sh /var/log");
    }

    #[test]
    fn missing_or_empty_values_are_reported() {
        assert_eq!(
            fill("tail -n {{lines}}", &values(&[])),
            Err(FillError::Missing("lines".into()))
        );
        assert_eq!(
            fill("tail -n {{lines}}", &values(&[("lines", "")])),
            Err(FillError::Missing("lines".into()))
        );
    }

    #[test]
    fn line_breaks_in_values_never_reach_the_terminal() {
        for bad in ["1\nreboot", "1\r", "\x1b[31m", "a\tb"] {
            assert_eq!(
                fill("tail -n {{lines}}", &values(&[("lines", bad)])),
                Err(FillError::ControlCharacter("lines".into())),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_preview_keeps_the_names_that_have_no_value() {
        let typed = values(&[("lines", "50"), ("file", "a\tb")]);
        assert_eq!(
            preview("tail -n {{lines}} {{file}}", &typed),
            [
                Piece::Text("tail -n ".into()),
                Piece::Value("50".into()),
                Piece::Text(" ".into()),
                Piece::Missing("file".into()),
            ]
        );
    }

    #[test]
    fn unicode_names_and_text_survive() {
        let filled = fill("echo «{{имя}}»", &values(&[("имя", "мир")]));
        assert_eq!(filled.unwrap(), "echo «мир»");
    }
}

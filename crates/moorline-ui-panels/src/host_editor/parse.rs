//! Reading the editor's text fields: port, keepalive, env lines, color, tags.

use super::form::DEFAULT_SSH_PORT;
use moorline_api::shell::EnvName;
use std::collections::BTreeMap;

/// 1..=65535; empty means 22.
pub(super) fn parse_port(text: &str) -> Option<u16> {
    let text = text.trim();
    if text.is_empty() {
        return Some(DEFAULT_SSH_PORT);
    }
    text.parse().ok().filter(|port| *port != 0)
}

/// Seconds; empty or 0 means "no keepalive". `None` = not a number.
pub(super) fn parse_keepalive(text: &str) -> Option<Option<u32>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    text.parse::<u32>()
        .ok()
        .map(|secs| (secs > 0).then_some(secs))
}

/// `NAME=value` lines; blank lines are skipped. `Err(line)` names the first bad one.
pub(super) fn parse_env(text: &str) -> Result<BTreeMap<String, String>, usize> {
    let mut env = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let (name, value) = line.split_once('=').ok_or(index + 1)?;
        let name = EnvName::new(name.trim()).map_err(|_| index + 1)?;
        env.insert(name.as_str().to_owned(), value.to_owned());
    }
    Ok(env)
}

/// `#rrggbb` or empty.
pub(super) fn parse_color(text: &str) -> Option<Option<String>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| Some(text.to_ascii_lowercase()))
}

/// Comma- or space-separated, trimmed, without duplicates, in order.
pub(super) fn parse_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text
        .split([',', ' '])
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if !tags.iter().any(|known| known == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

pub(super) fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

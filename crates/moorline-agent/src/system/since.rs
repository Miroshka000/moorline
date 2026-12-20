//! `Since` (`30m`, `2h`, `1d`, `2026-12-20`, `2026-12-20 14:05`, RFC 3339) in the forms
//! `docker logs --since` and `journalctl --since` accept. Dates without a zone are UTC.

use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat, TimeDelta, Utc};
use moorline_api::shell::Since;

/// A relative age: its number and unit letter.
fn relative(since: &str) -> Option<(i64, char)> {
    let unit = since.chars().last()?;
    let number = since.strip_suffix(unit)?.parse().ok()?;
    matches!(unit, 's' | 'm' | 'h' | 'd').then_some((number, unit))
}

/// The moment `since` names.
pub fn since_time(since: &Since, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let value = since.as_str();
    if let Some((number, unit)) = relative(value) {
        let age = match unit {
            's' => TimeDelta::try_seconds(number),
            'm' => TimeDelta::try_minutes(number),
            'h' => TimeDelta::try_hours(number),
            _ => TimeDelta::try_days(number),
        }?;
        return now.checked_sub_signed(age);
    }
    if let Ok(time) = DateTime::parse_from_rfc3339(value) {
        return Some(time.with_timezone(&Utc));
    }
    let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M"))
        .ok()
        .or_else(|| {
            NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .ok()?
                .and_hms_opt(0, 0, 0)
        })?;
    Some(naive.and_utc())
}

/// `docker logs --since`: a Go duration (`30m`, `24h`) or an RFC 3339 time.
pub fn docker_since(since: &Since, now: DateTime<Utc>) -> Option<String> {
    match relative(since.as_str()) {
        Some((days, 'd')) => Some(format!("{}h", days.checked_mul(24)?)),
        Some(_) => Some(since.as_str().to_owned()),
        None => since_time(since, now).map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true)),
    }
}

/// `journalctl --since`: `-30m`, `-1d` or `2026-12-20 14:05:00 UTC`.
pub fn journal_since(since: &Since, now: DateTime<Utc>) -> Option<String> {
    if relative(since.as_str()).is_some() {
        return Some(format!("-{}", since.as_str()));
    }
    since_time(since, now).map(|t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn since(value: &str) -> Since {
        Since::new(value).unwrap()
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-20T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn every_form_names_a_moment() {
        for (value, expected) in [
            ("30m", "2026-12-20T11:30:00Z"),
            ("1d", "2026-12-19T12:00:00Z"),
            ("2026-12-20", "2026-12-20T00:00:00Z"),
            ("2026-12-20 14:05", "2026-12-20T14:05:00Z"),
            ("2026-12-20T14:05:09+03:00", "2026-12-20T11:05:09Z"),
        ] {
            let time = since_time(&since(value), now()).unwrap();
            assert_eq!(
                time.to_rfc3339_opts(SecondsFormat::Secs, true),
                expected,
                "{value}"
            );
        }
    }

    #[test]
    fn docker_and_journalctl_get_their_own_forms() {
        assert_eq!(docker_since(&since("2d"), now()).as_deref(), Some("48h"));
        assert_eq!(docker_since(&since("45s"), now()).as_deref(), Some("45s"));
        assert_eq!(
            docker_since(&since("2026-12-20"), now()).as_deref(),
            Some("2026-12-20T00:00:00Z")
        );
        assert_eq!(journal_since(&since("2h"), now()).as_deref(), Some("-2h"));
        assert_eq!(
            journal_since(&since("2026-12-20 14:05"), now()).as_deref(),
            Some("2026-12-20 14:05:00 UTC")
        );
    }
}

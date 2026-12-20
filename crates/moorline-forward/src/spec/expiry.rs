use crate::error::ForwardError;
use chrono::{DateTime, TimeDelta, Utc};
use moorline_api::agent::{DEFAULT_FORWARD_TTL_MINUTES, MAX_FORWARD_TTL_MINUTES};
use moorline_api::forward::ForwardSpec;

/// The `expires_at` a forward runs with. A moment already past is refused. A forward an agent
/// opened (`created_by`) always expires: at most [`MAX_FORWARD_TTL_MINUTES`] from now, and
/// after [`DEFAULT_FORWARD_TTL_MINUTES`] when it named no moment.
pub(crate) fn effective_expiry(
    spec: &ForwardSpec,
    now: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, ForwardError> {
    if spec.expires_at.is_some_and(|at| at <= now) {
        return Err(ForwardError::Invalid(
            "expires_at is in the past".to_owned(),
        ));
    }
    if spec.created_by.is_none() {
        return Ok(spec.expires_at);
    }
    let latest = now + minutes(MAX_FORWARD_TTL_MINUTES);
    Ok(Some(spec.expires_at.map_or_else(
        || now + minutes(DEFAULT_FORWARD_TTL_MINUTES),
        |at| at.min(latest),
    )))
}

fn minutes(count: u32) -> TimeDelta {
    TimeDelta::minutes(i64::from(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::forward::ForwardKind;
    use moorline_api::ids::HostId;

    fn spec(created_by: Option<&str>, expires_at: Option<DateTime<Utc>>) -> ForwardSpec {
        ForwardSpec {
            host: HostId::new(),
            kind: ForwardKind::Dynamic {
                bind_addr: "127.0.0.1".into(),
                bind_port: 0,
            },
            auto_start: false,
            label: None,
            created_by: created_by.map(str::to_owned),
            expires_at,
        }
    }

    #[test]
    fn a_moment_in_the_past_is_invalid() {
        let now = Utc::now();
        for created_by in [None, Some("claude-code")] {
            let error = effective_expiry(&spec(created_by, Some(now)), now).unwrap_err();
            assert!(matches!(error, ForwardError::Invalid(_)));
        }
    }

    #[test]
    fn user_forwards_keep_what_they_asked_for() {
        let now = Utc::now();
        assert_eq!(effective_expiry(&spec(None, None), now).unwrap(), None);
        let far = now + TimeDelta::days(30);
        assert_eq!(
            effective_expiry(&spec(None, Some(far)), now).unwrap(),
            Some(far)
        );
    }

    #[test]
    fn agent_forwards_always_expire_within_the_cap() {
        let now = Utc::now();
        let agent = Some("claude-code");
        assert_eq!(
            effective_expiry(&spec(agent, None), now).unwrap(),
            Some(now + minutes(DEFAULT_FORWARD_TTL_MINUTES))
        );
        let soon = now + TimeDelta::minutes(5);
        assert_eq!(
            effective_expiry(&spec(agent, Some(soon)), now).unwrap(),
            Some(soon)
        );
        let far = now + TimeDelta::days(30);
        assert_eq!(
            effective_expiry(&spec(agent, Some(far)), now).unwrap(),
            Some(now + minutes(MAX_FORWARD_TTL_MINUTES))
        );
    }
}

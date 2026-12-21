//! One task per session: ends it after the idle time, and when the connection drops while
//! somebody still holds the session, reconnects under the same id (`Reconnecting` → `Connected`)
//! with jittered backoff until it works, the cause is permanent, or nobody holds it any more.

use super::backoff;
use super::connecting::Step;
use super::entry::SessionEntry;
use super::inner::Inner;
use moorline_api::KError;
use moorline_api::event::SessionState;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, watch};

const IDLE: &str = "idle";

pub(crate) async fn supervise(
    inner: Arc<Inner>,
    entry: Arc<SessionEntry>,
    mut ended: oneshot::Receiver<String>,
) {
    let mut stop = entry.stopped();
    loop {
        let reason = tokio::select! {
            reason = &mut ended => reason.unwrap_or_else(|_| "connection lost".to_owned()),
            _ = stop.wait_for(|stopped| *stopped) => return,
            () = idle(&entry, inner.deps.options.idle_disconnect) => {
                inner.end(entry.id, Some(IDLE.to_owned()));
                return;
            }
        };
        tracing::info!(session = %entry.id, %reason, "connection lost");
        entry.take_connection();
        if !entry.held() {
            inner.end(entry.id, Some(reason));
            return;
        }
        match reconnect(&inner, &entry, &mut stop).await {
            Some(next) => ended = next,
            None => return,
        }
    }
}

/// Resolves once nobody has held the session for `limit`. A lease taken and let go during the
/// countdown starts it over: every release wakes `released`.
async fn idle(entry: &SessionEntry, limit: Duration) {
    loop {
        if entry.held() {
            entry.released.notified().await;
            continue;
        }
        tokio::select! {
            () = tokio::time::sleep(limit) => {
                if !entry.held() {
                    return;
                }
            }
            () = entry.released.notified() => {}
        }
    }
}

/// Errors that another attempt cannot fix.
fn permanent(error: &KError) -> bool {
    matches!(
        error,
        KError::HostKeyRejected { .. }
            | KError::AuthFailed(_)
            | KError::NotFound(_)
            | KError::Invalid(_)
            | KError::VaultLocked
            | KError::Unsupported(_)
            | KError::UserDenied
            | KError::Cancelled
    )
}

/// The end signal of the new connection, or `None` once the session ended.
async fn reconnect(
    inner: &Arc<Inner>,
    entry: &Arc<SessionEntry>,
    stop: &mut watch::Receiver<bool>,
) -> Option<oneshot::Receiver<String>> {
    for attempt in 1..=u32::MAX {
        inner.publish_state(entry, SessionState::Reconnecting { attempt });
        let wait = backoff::delay(inner.deps.options.reconnect, attempt);
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            _ = stop.wait_for(|stopped| *stopped) => return None,
        }
        if !entry.held() {
            inner.end(entry.id, Some(IDLE.to_owned()));
            return None;
        }
        let result = tokio::select! {
            result = attempt_once(inner, entry) => result,
            _ = stop.wait_for(|stopped| *stopped) => return None,
        };
        match result {
            Ok(established) => return inner.go_live(entry, established).await,
            Err(error) if permanent(&error) => {
                inner.end(entry.id, Some(error.to_string()));
                return None;
            }
            Err(error) => tracing::debug!(session = %entry.id, attempt, %error, "reconnect failed"),
        }
    }
    None
}

async fn attempt_once(
    inner: &Inner,
    entry: &SessionEntry,
) -> moorline_api::KResult<crate::connect::Established> {
    let host = inner.deps.hosts.host(entry.host).await?;
    inner
        .establish_for(
            entry,
            &host,
            inner.deps.options.connect_timeout,
            Step::Reconnect,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::{HostId, SessionId};

    #[tokio::test(start_paused = true)]
    async fn the_idle_time_counts_from_the_last_release() {
        let limit = Duration::from_secs(60);
        let entry = SessionEntry::new(SessionId::new(), HostId::new(), None, true);
        drop(entry.lease());
        let idle = tokio::spawn({
            let entry = Arc::clone(&entry);
            async move { idle(&entry, limit).await }
        });
        tokio::time::sleep(limit / 2).await;
        drop(entry.lease());
        tokio::time::sleep(limit * 3 / 4).await;
        assert!(
            !idle.is_finished(),
            "ended before `limit` after the last release"
        );
        tokio::time::sleep(limit / 2).await;
        assert!(idle.is_finished());
    }

    #[test]
    fn only_transient_errors_are_retried() {
        assert!(!permanent(&KError::Connection("refused".into())));
        assert!(!permanent(&KError::Timeout { secs: 20 }));
        assert!(!permanent(&KError::Disconnected));
        assert!(permanent(&KError::AuthFailed("cancelled".into())));
        assert!(permanent(&KError::HostKeyRejected { host: "a".into() }));
        assert!(permanent(&KError::VaultLocked));
    }
}

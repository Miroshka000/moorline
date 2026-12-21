//! What `start` refuses before a transfer is queued.

use super::runner::path_of;
use crate::path::trim_end_slashes;
use moorline_api::sftp::{Endpoint, TransferSpec};
use moorline_api::{KError, KResult};
use std::path::Path;

/// Paths must be absolute; a copy onto itself or into itself is refused.
pub(crate) fn validate(spec: &TransferSpec) -> KResult<()> {
    for endpoint in [&spec.source, &spec.destination] {
        match endpoint {
            Endpoint::Local { path } if !Path::new(path).is_absolute() => {
                return Err(KError::Invalid(format!(
                    "local path `{path}` must be absolute"
                )));
            }
            Endpoint::Remote { path, .. } if !path.starts_with('/') => {
                return Err(KError::Invalid(format!(
                    "remote path `{path}` must be absolute"
                )));
            }
            _ => {}
        }
    }
    let same_side = match (&spec.source, &spec.destination) {
        (Endpoint::Local { .. }, Endpoint::Local { .. }) => true,
        (Endpoint::Remote { host: a, .. }, Endpoint::Remote { host: b, .. }) => a == b,
        _ => false,
    };
    let src = trim_end_slashes(path_of(&spec.source));
    let dst = trim_end_slashes(path_of(&spec.destination));
    if same_side && src == dst {
        return Err(KError::Invalid(
            "the source and the destination are the same".to_owned(),
        ));
    }
    let inside = dst
        .strip_prefix(src)
        .is_some_and(|rest| rest.starts_with(['/', '\\']));
    if same_side && spec.recursive && inside {
        return Err(KError::Invalid(format!("cannot copy {src} into itself")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::HostId;
    use moorline_api::sftp::ConflictPolicy;

    fn spec(source: Endpoint, destination: Endpoint, recursive: bool) -> TransferSpec {
        TransferSpec {
            source,
            destination,
            recursive,
            on_conflict: ConflictPolicy::Fail,
            preserve: false,
            verify: false,
        }
    }

    fn remote(host: HostId, path: &str) -> Endpoint {
        Endpoint::Remote {
            host,
            path: path.to_owned(),
        }
    }

    #[test]
    fn paths_must_be_absolute_and_distinct() {
        let host = HostId::new();
        let relative = spec(remote(host, "a"), remote(HostId::new(), "/b"), false);
        assert!(matches!(validate(&relative), Err(KError::Invalid(_))));
        let same = spec(remote(host, "/srv/a/"), remote(host, "/srv/a"), false);
        assert!(matches!(validate(&same), Err(KError::Invalid(_))));
        let into_itself = spec(remote(host, "/srv"), remote(host, "/srv/copy"), true);
        assert!(matches!(validate(&into_itself), Err(KError::Invalid(_))));
        let sibling = spec(remote(host, "/srv/a"), remote(host, "/srv/ab"), true);
        assert!(validate(&sibling).is_ok());
        let other_host = spec(remote(host, "/srv"), remote(HostId::new(), "/srv/x"), true);
        assert!(validate(&other_host).is_ok());
        let local = Endpoint::Local {
            path: "relative/file".to_owned(),
        };
        assert!(validate(&spec(local, remote(host, "/x"), false)).is_err());
    }
}

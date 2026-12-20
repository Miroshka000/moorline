//! Where a file pane looks (this machine or a host) and path arithmetic for each side:
//! native paths here, POSIX paths on servers.

use moorline_api::ids::HostId;
use moorline_api::sftp::Endpoint;
use std::path::Path;

/// The machine a pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Location {
    /// This computer.
    Local,
    /// A saved host, over SFTP.
    Remote(HostId),
}

impl Location {
    /// The host, for a remote location.
    pub fn host(self) -> Option<HostId> {
        match self {
            Location::Local => None,
            Location::Remote(host) => Some(host),
        }
    }

    /// The folder above `path`; `None` at a root.
    pub fn parent(self, path: &str) -> Option<String> {
        match self {
            Location::Local => Path::new(path)
                .parent()
                .map(|parent| parent.to_string_lossy().into_owned()),
            Location::Remote(_) => remote_parent(path),
        }
    }

    /// `name` inside `dir`.
    pub fn join(self, dir: &str, name: &str) -> String {
        match self {
            Location::Local => Path::new(dir).join(name).to_string_lossy().into_owned(),
            Location::Remote(_) if dir.ends_with('/') => format!("{dir}{name}"),
            Location::Remote(_) => format!("{dir}/{name}"),
        }
    }

    /// The transfer endpoint for `path` on this side.
    pub fn endpoint(self, path: &str) -> Endpoint {
        match self {
            Location::Local => Endpoint::Local {
                path: path.to_owned(),
            },
            Location::Remote(host) => Endpoint::Remote {
                host,
                path: path.to_owned(),
            },
        }
    }

    /// Whether `inner` is `outer` or lies inside it (copying a folder into itself).
    pub fn contains(self, outer: &str, inner: &str) -> bool {
        match self {
            Location::Local => Path::new(inner).starts_with(Path::new(outer)),
            Location::Remote(_) => {
                let outer = outer.trim_end_matches('/');
                inner == outer
                    || outer.is_empty()
                    || inner
                        .strip_prefix(outer)
                        .is_some_and(|rest| rest.starts_with('/'))
            }
        }
    }
}

fn remote_parent(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.rfind('/') {
        Some(0) => Some("/".to_owned()),
        Some(index) => Some(trimmed[..index].to_owned()),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> Location {
        Location::Remote(HostId::new())
    }

    #[test]
    fn remote_paths_are_posix() {
        assert_eq!(host().parent("/srv/www/"), Some("/srv".into()));
        assert_eq!(host().parent("/srv"), Some("/".into()));
        assert_eq!(host().parent("/"), None);
        assert_eq!(host().join("/", "etc"), "/etc");
        assert_eq!(host().join("/srv", "www"), "/srv/www");
    }

    #[test]
    fn a_folder_contains_itself_and_its_subfolders_only() {
        assert!(host().contains("/srv", "/srv"));
        assert!(host().contains("/srv/", "/srv/www"));
        assert!(!host().contains("/srv", "/srv2"));
        assert!(host().contains("/", "/etc"));
    }

    #[test]
    fn local_paths_follow_this_system() {
        let dir = std::env::temp_dir();
        let dir = dir.to_string_lossy();
        let child = Location::Local.join(&dir, "a.txt");
        assert_eq!(
            Location::Local.parent(&child).as_deref(),
            Some(dir.trim_end_matches(std::path::MAIN_SEPARATOR))
        );
        assert!(Location::Local.contains(&dir, &child));
        assert_eq!(
            Location::Local.endpoint(&child),
            Endpoint::Local {
                path: child.clone()
            }
        );
    }
}

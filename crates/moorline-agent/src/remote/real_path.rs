use moorline_api::sftp::RemoteFs;

/// Deepest path looked up component by component.
const MAX_DEPTH: usize = 256;

/// How the last component of a path is treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastLink {
    /// Followed, like a read or write of the file does.
    Follow,
    /// Kept, like `rename`, `remove` and `mkdir` act on the link itself.
    Keep,
}

/// The paths of one remote path the policy checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyPaths {
    /// After SFTP `realpath`: what the call acts on.
    pub real: String,
    /// As written (`.` and `..` resolved), when that differs from the real path.
    pub written: Option<String>,
}

impl PolicyPaths {
    /// The real path first.
    pub fn all(self) -> Vec<String> {
        std::iter::once(self.real).chain(self.written).collect()
    }
}

/// The paths of `path` the policy checks: the real path after SFTP `realpath` (for a path that
/// does not exist yet, the real path of the nearest existing folder plus the rest) and, when it
/// differs, the path as written. Both are checked: the real path so that a link cannot lead past
/// a rule, the written one because a program that later reads the written path
/// (`~/.ssh/authorized_keys` through a linked `.ssh`) follows the same link.
pub async fn policy_paths(fs: &dyn RemoteFs, path: &str, last: LastLink) -> PolicyPaths {
    let lexical = lexical(path);
    let real = match last {
        LastLink::Follow => real_path(fs, &lexical).await,
        LastLink::Keep => match split_parent(&lexical) {
            Some((parent, name)) => join(&real_path(fs, parent).await, name),
            None => lexical.clone(),
        },
    };
    let written = (real != lexical).then_some(lexical);
    PolicyPaths { real, written }
}

/// The real path of `path` (absolute, already lexical): `realpath` of the longest prefix the
/// server resolves, plus the rest. The written path when nothing resolves.
pub async fn real_path(fs: &dyn RemoteFs, path: &str) -> String {
    let mut prefix = path.to_owned();
    let mut rest: Vec<String> = Vec::new();
    for _ in 0..MAX_DEPTH {
        if let Ok(resolved) = fs.canonicalize(&prefix).await {
            return rest
                .iter()
                .rev()
                .fold(lexical(&resolved), |acc, name| join(&acc, name));
        }
        let Some((parent, name)) = split_parent(&prefix) else {
            break;
        };
        rest.push(name.to_owned());
        prefix = parent.to_owned();
    }
    path.to_owned()
}

/// `/a/./b/../c` → `/a/c`; `..` at the root stays at the root, as on the server.
pub fn lexical(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    format!("/{}", parts.join("/"))
}

/// `(parent, name)` of an absolute lexical path; `None` for `/`.
pub fn split_parent(path: &str) -> Option<(&str, &str)> {
    let (parent, name) = path.rsplit_once('/')?;
    if name.is_empty() {
        return None;
    }
    Some((if parent.is_empty() { "/" } else { parent }, name))
}

pub fn join(parent: &str, name: &str) -> String {
    format!("{}/{name}", parent.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_paths_and_parents() {
        assert_eq!(lexical("/a/./b/../c/"), "/a/c");
        assert_eq!(lexical("/../etc//shadow"), "/etc/shadow");
        assert_eq!(lexical("/"), "/");
        assert_eq!(split_parent("/etc/x"), Some(("/etc", "x")));
        assert_eq!(split_parent("/x"), Some(("/", "x")));
        assert_eq!(split_parent("/"), None);
        assert_eq!(join("/", "x"), "/x");
        assert_eq!(join("/a/", "x"), "/a/x");
    }
}

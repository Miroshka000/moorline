//! Remote (POSIX) path helpers and the names of Moorline's temporary files.

/// Suffix of a file being copied: `<name>.moorline-part`, renamed to `<name>` when complete.
pub const PART_SUFFIX: &str = ".moorline-part";
/// Infix of the temporary file of an atomic write: `<name>.moorline-tmp-<random>`.
pub(crate) const TMP_INFIX: &str = ".moorline-tmp-";

/// `dir/name`, without doubling a trailing slash.
pub(crate) fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// `path` without trailing slashes; `/` stays `/`.
pub(crate) fn trim_end_slashes(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() && path.starts_with('/') {
        "/"
    } else {
        trimmed
    }
}

/// The folder holding `path`; the root is its own parent, a bare name lives in `.`.
pub(crate) fn parent(path: &str) -> &str {
    match trim_end_slashes(path).rsplit_once('/') {
        Some(("", _)) => "/",
        Some((parent, _)) => parent,
        None => ".",
    }
}

/// The last component of `path`; `/` for the root.
pub(crate) fn file_name(path: &str) -> &str {
    let trimmed = trim_end_slashes(path);
    match trimmed.rsplit_once('/') {
        Some((_, "")) | None => trimmed,
        Some((_, name)) => name,
    }
}

/// True for `/`, `//` and friends.
pub(crate) fn is_root(path: &str) -> bool {
    trim_end_slashes(path) == "/"
}

/// A name a directory listing may honestly contain: not empty, not `.` or `..`, without `/`
/// or NUL. A server sending anything else is pointing outside the folder it lists.
pub(crate) fn is_plain_name(name: &str) -> bool {
    is_plain_raw_name(name.as_bytes())
}

/// [`is_plain_name`] for a name as the server sent it, which need not be UTF-8.
pub(crate) fn is_plain_raw_name(name: &[u8]) -> bool {
    !name.is_empty() && name != b"." && name != b".." && !name.contains(&b'/') && !name.contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_and_splits_posix_paths() {
        assert_eq!(join("/srv", "a"), "/srv/a");
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/srv/", "a"), "/srv/a");
        assert_eq!(parent("/srv/a"), "/srv");
        assert_eq!(parent("/srv/a/"), "/srv");
        assert_eq!(parent("/a"), "/");
        assert_eq!(parent("/"), "/");
        assert_eq!(parent("a"), ".");
        assert_eq!(file_name("/srv/a.txt"), "a.txt");
        assert_eq!(file_name("/srv/dir/"), "dir");
        assert_eq!(file_name("/"), "/");
        assert!(is_root("//"));
        assert!(!is_root("/srv"));
    }

    #[test]
    fn only_single_names_are_plain() {
        for plain in ["a.txt", ".env", "..x", "a b", "caf\u{e9}"] {
            assert!(is_plain_name(plain), "{plain}");
        }
        for odd in ["", ".", "..", "../x", "a/b", "/etc", "a\0b"] {
            assert!(!is_plain_name(odd), "{odd:?}");
        }
        assert!(is_plain_raw_name(b"caf\xe9"));
        assert!(!is_plain_raw_name(b"\xff/../x"));
    }
}

//! Turning "these files from that pane into this folder" into transfer specs.

use super::location::Location;
use moorline_api::sftp::{ConflictPolicy, TransferSpec};
use std::collections::HashSet;

/// A file or folder being dragged or copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

/// Files leaving one pane (the drag payload of a file row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraggedFiles {
    pub from: Location,
    pub items: Vec<CopyItem>,
}

/// Where the files go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyTarget {
    pub to: Location,
    pub dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyProblem {
    /// Copying a folder into itself or a file onto itself.
    IntoItself(String),
    Nothing,
}

/// A copy waiting to start: the names that already exist decide whether to ask first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyPlan {
    pub from: Location,
    pub target: CopyTarget,
    pub items: Vec<CopyItem>,
    /// Names already present in the target folder.
    pub conflicts: Vec<String>,
}

impl CopyPlan {
    /// Checks the copy; `existing` are the names in the target folder as the pane shows them.
    pub fn new(
        files: DraggedFiles,
        target: CopyTarget,
        existing: &HashSet<String>,
    ) -> Result<Self, CopyProblem> {
        if files.items.is_empty() {
            return Err(CopyProblem::Nothing);
        }
        if files.from == target.to {
            for item in &files.items {
                let copy = target.to.join(&target.dir, &item.name);
                let onto_itself = copy == item.path;
                let into_itself = item.is_dir && target.to.contains(&item.path, &target.dir);
                if onto_itself || into_itself {
                    return Err(CopyProblem::IntoItself(item.name.clone()));
                }
            }
        }
        let conflicts = files
            .items
            .iter()
            .filter(|item| existing.contains(&item.name))
            .map(|item| item.name.clone())
            .collect();
        Ok(Self {
            from: files.from,
            target,
            items: files.items,
            conflicts,
        })
    }

    /// One transfer per item, keeping modes, with `on_conflict` for names that exist.
    pub fn specs(&self, on_conflict: ConflictPolicy) -> Vec<TransferSpec> {
        self.items
            .iter()
            .map(|item| TransferSpec {
                source: self.from.endpoint(&item.path),
                destination: self
                    .target
                    .to
                    .endpoint(&self.target.to.join(&self.target.dir, &item.name)),
                recursive: item.is_dir,
                on_conflict,
                preserve: true,
                verify: false,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::HostId;
    use moorline_api::sftp::Endpoint;

    fn item(path: &str, is_dir: bool) -> CopyItem {
        CopyItem {
            name: path.rsplit('/').next().unwrap().to_owned(),
            path: path.to_owned(),
            is_dir,
        }
    }

    #[test]
    fn copies_between_two_servers_land_in_the_target_folder() {
        let (a, b) = (HostId::new(), HostId::new());
        let files = DraggedFiles {
            from: Location::Remote(a),
            items: vec![
                item("/srv/www", true),
                item("/home/deploy/notes.txt", false),
            ],
        };
        let target = CopyTarget {
            to: Location::Remote(b),
            dir: "/tmp".into(),
        };
        let existing = HashSet::from(["notes.txt".to_owned()]);
        let plan = CopyPlan::new(files, target, &existing).unwrap();
        assert_eq!(plan.conflicts, ["notes.txt"]);
        let specs = plan.specs(ConflictPolicy::Overwrite);
        assert_eq!(specs.len(), 2);
        assert_eq!(
            specs[0].destination,
            Endpoint::Remote {
                host: b,
                path: "/tmp/www".into()
            }
        );
        assert!(specs[0].recursive && !specs[1].recursive);
        assert!(
            specs
                .iter()
                .all(|s| s.preserve && s.on_conflict == ConflictPolicy::Overwrite)
        );
    }

    #[test]
    fn a_folder_never_goes_into_itself() {
        let host = Location::Remote(HostId::new());
        let files = DraggedFiles {
            from: host,
            items: vec![item("/srv/www", true)],
        };
        for dir in ["/srv/www", "/srv/www/assets", "/srv"] {
            let target = CopyTarget {
                to: host,
                dir: dir.into(),
            };
            assert_eq!(
                CopyPlan::new(files.clone(), target, &HashSet::new()),
                Err(CopyProblem::IntoItself("www".into())),
                "{dir}"
            );
        }
    }

    #[test]
    fn the_same_folder_on_another_host_is_fine() {
        let files = DraggedFiles {
            from: Location::Remote(HostId::new()),
            items: vec![item("/srv/www", true)],
        };
        let target = CopyTarget {
            to: Location::Remote(HostId::new()),
            dir: "/srv".into(),
        };
        assert!(CopyPlan::new(files, target, &HashSet::new()).is_ok());
        let nothing = DraggedFiles {
            from: Location::Local,
            items: vec![],
        };
        let target = CopyTarget {
            to: Location::Local,
            dir: "/".into(),
        };
        assert_eq!(
            CopyPlan::new(nothing, target, &HashSet::new()),
            Err(CopyProblem::Nothing)
        );
    }
}

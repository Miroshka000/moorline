//! What a transfer copies, worked out before it starts. The destination path is where the copy
//! lands (not a folder to copy into). Inside a copied tree symlinks are never followed: between
//! two servers they are recreated as links, with this machine on either end they are skipped,
//! like special files and names that are not UTF-8 or not a single plain name (a server could
//! send `../x` to write outside the destination).

use super::control::ControlRx;
use super::local;
use super::side::{Child, Kind, Meta, Side};
use crate::path::is_plain_name;
use futures::{StreamExt, TryStreamExt};
use moorline_api::{KError, KResult};

/// Folders listed at once while walking a tree.
const LISTINGS_IN_FLIGHT: usize = 8;

#[derive(Debug, Clone)]
pub(crate) struct FileItem {
    pub(crate) src: String,
    pub(crate) dst: String,
    pub(crate) meta: Meta,
}

#[derive(Debug, Clone)]
pub(crate) struct LinkItem {
    pub(crate) target: String,
    pub(crate) dst: String,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// The folder a single copied file lands in: usually there already, made if missing.
    pub(crate) parent: Option<String>,
    /// Folders to create, parents first.
    pub(crate) dirs: Vec<String>,
    pub(crate) links: Vec<LinkItem>,
    pub(crate) files: Vec<FileItem>,
    pub(crate) bytes_total: u64,
    /// Source paths left out.
    pub(crate) skipped: Vec<String>,
}

impl Plan {
    fn add_file(&mut self, src: String, dst: String, meta: Meta) {
        self.bytes_total += meta.size;
        self.files.push(FileItem { src, dst, meta });
    }
}

/// Plans copying `src` on `source` to `dst` on `dest`. The source itself may be a link (it is
/// followed); a folder needs `recursive`.
pub(crate) async fn plan(
    source: &Side,
    src: &str,
    dest: &Side,
    dst: &str,
    recursive: bool,
    control: &mut ControlRx,
) -> KResult<Plan> {
    let meta = source
        .meta(src, true)
        .await?
        .ok_or_else(|| KError::NotFound(format!("no such file: {src}")))?;
    let mut plan = Plan::default();
    match meta.kind {
        Kind::Dir if !recursive => {
            return Err(KError::Invalid(format!(
                "{src} is a folder: set recursive to copy it"
            )));
        }
        Kind::Dir => {
            let ends = Ends {
                source,
                dest,
                links_copy: !source.is_local() && !dest.is_local(),
            };
            walk(&mut plan, &ends, src, dst, control).await?;
        }
        Kind::File => {
            // Like a folder copy, a file copy creates the folders it lands in.
            plan.parent = dest.parent(dst);
            plan.add_file(src.to_owned(), dst.to_owned(), meta);
        }
        Kind::Symlink | Kind::Other => {
            return Err(KError::Invalid(format!(
                "{src} is neither a file nor a folder"
            )));
        }
    }
    Ok(plan)
}

/// The two ends of a folder copy.
struct Ends<'a> {
    source: &'a Side,
    dest: &'a Side,
    /// Links are recreated only between two servers.
    links_copy: bool,
}

/// Walks the tree level by level, listing several folders of a level at once.
async fn walk(
    plan: &mut Plan,
    ends: &Ends<'_>,
    src_root: &str,
    dst_root: &str,
    control: &mut ControlRx,
) -> KResult<()> {
    let mut level = vec![(src_root.to_owned(), dst_root.to_owned())];
    while !level.is_empty() {
        control.proceed().await?;
        plan.dirs.extend(level.iter().map(|(_, dst)| dst.clone()));
        let mut found = Found::default();
        for (src_dir, dst_dir, children) in list_level(ends.source, level).await? {
            for child in children {
                found.sort(plan, ends, &src_dir, &dst_dir, child);
            }
        }
        plan.links
            .extend(read_links(ends.source, found.links).await?);
        level = found.next;
    }
    Ok(())
}

/// The entries of each `(source folder, destination folder)` of a level.
async fn list_level(
    source: &Side,
    level: Vec<(String, String)>,
) -> KResult<Vec<(String, String, Vec<Child>)>> {
    futures::stream::iter(level)
        .map(|(src, dst)| async move {
            let children = source.children(&src).await?;
            Ok::<_, KError>((src, dst, children))
        })
        .buffered(LISTINGS_IN_FLIGHT)
        .try_collect()
        .await
}

/// The targets of `(source link, destination)` pairs.
async fn read_links(source: &Side, links: Vec<(String, String)>) -> KResult<Vec<LinkItem>> {
    futures::stream::iter(links)
        .map(|(src, dst)| async move {
            let target = source.read_link(&src).await?;
            Ok::<_, KError>(LinkItem { target, dst })
        })
        .buffered(LISTINGS_IN_FLIGHT)
        .try_collect()
        .await
}

/// What a level of the walk found besides files: folders to enter and links to read.
#[derive(Default)]
struct Found {
    next: Vec<(String, String)>,
    links: Vec<(String, String)>,
}

impl Found {
    /// Puts `child` of `src_dir` (copied into `dst_dir`) where it belongs.
    fn sort(
        &mut self,
        plan: &mut Plan,
        ends: &Ends<'_>,
        src_dir: &str,
        dst_dir: &str,
        child: Child,
    ) {
        let src = ends.source.join(src_dir, &child.name);
        if !addressable(&child, ends.dest) {
            plan.skipped.push(src);
            return;
        }
        let dst = ends.dest.join(dst_dir, &child.name);
        match child.meta.kind {
            Kind::Dir => self.next.push((src, dst)),
            Kind::File => plan.add_file(src, dst, child.meta),
            Kind::Symlink if ends.links_copy => self.links.push((src, dst)),
            Kind::Symlink | Kind::Other => plan.skipped.push(src),
        }
    }
}

/// Whether `child` can be copied under its own name: exact UTF-8, one plain name, also on this
/// machine when it is the destination.
fn addressable(child: &Child, dest: &Side) -> bool {
    child.exact
        && is_plain_name(&child.name)
        && (!dest.is_local() || local::is_plain_name(&child.name))
}

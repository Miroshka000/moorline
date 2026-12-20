//! What a transfer copies, worked out before it starts. The destination path is where the copy
//! ends up (not a folder to copy into). Symlinks inside a copied tree are never followed: they
//! are copied as links between two servers and skipped when this machine is one side.

use super::side::{Kind, Side};
use moorline_api::{KError, KResult};

#[derive(Debug, Clone)]
pub(super) enum Item {
    Dir(String),
    File {
        src: String,
        dst: String,
        size: u64,
        mode: u32,
    },
    Symlink {
        target: String,
        dst: String,
    },
}

#[derive(Debug, Default)]
pub(super) struct Plan {
    pub(super) items: Vec<Item>,
    pub(super) files_total: u64,
    pub(super) bytes_total: u64,
}

pub(super) fn plan(
    source: &Side,
    src: &str,
    dest: &Side,
    dst: &str,
    recursive: bool,
) -> KResult<Plan> {
    let meta = source
        .meta(src, true)?
        .ok_or_else(|| KError::NotFound(format!("no such file: {src}")))?;
    let mut plan = Plan::default();
    match meta.kind {
        Kind::Dir if !recursive => {
            return Err(KError::Invalid(format!(
                "{src} is a folder: set recursive to copy it"
            )));
        }
        Kind::Dir => walk(&mut plan, source, src, dest, dst)?,
        Kind::File | Kind::Symlink(_) => plan.add_file(src, dst, meta.size, meta.mode),
    }
    Ok(plan)
}

fn walk(plan: &mut Plan, source: &Side, src_dir: &str, dest: &Side, dst_dir: &str) -> KResult<()> {
    plan.items.push(Item::Dir(dst_dir.to_owned()));
    let links_copy = !source.is_local() && !dest.is_local();
    for name in source.children(src_dir)? {
        let src = source.join(src_dir, &name);
        let dst = dest.join(dst_dir, &name);
        let Some(meta) = source.meta(&src, false)? else {
            continue;
        };
        match meta.kind {
            Kind::Dir => walk(plan, source, &src, dest, &dst)?,
            Kind::File => plan.add_file(&src, &dst, meta.size, meta.mode),
            Kind::Symlink(target) if links_copy => plan.items.push(Item::Symlink { target, dst }),
            Kind::Symlink(_) => {}
        }
    }
    Ok(())
}

impl Plan {
    fn add_file(&mut self, src: &str, dst: &str, size: u64, mode: u32) {
        self.items.push(Item::File {
            src: src.to_owned(),
            dst: dst.to_owned(),
            size,
            mode,
        });
        self.files_total += 1;
        self.bytes_total += size;
    }
}

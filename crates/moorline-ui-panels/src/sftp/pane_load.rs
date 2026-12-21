//! Reading a pane's folder: connecting, listing, reconnecting, keeping the selection.

use super::listing::is_hidden;
use super::location::Location;
use super::pane::FilePane;
use super::pane_fs::PaneFs;
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::KError;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::sftp::FileEntry;
use std::future::Future;

/// A folder as read, with the file system if it had to be opened (again) for it.
struct Listing {
    fs: Option<PaneFs>,
    path: String,
    entries: Vec<FileEntry>,
}

impl FilePane {
    /// Connects if needed, then lists the home folder.
    pub(super) fn open_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let work = home_listing(self.core.clone(), self.location);
        self.list_with(work, None, window, cx);
    }

    /// Lists `path`, reconnecting once if the session dropped.
    pub(super) fn load(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.load_after(path, None, window, cx);
    }

    /// Lists `path` after a change; `outcome` (what went wrong with the change) stays on show
    /// over the fresh listing, which would otherwise clear it.
    pub(super) fn load_after(
        &mut self,
        path: String,
        outcome: Option<Notice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (core, location) = (self.core.clone(), self.location);
        match self.fs.clone() {
            Some(fs) => {
                let work = folder_listing(core, location, fs, path);
                self.list_with(work, outcome, window, cx);
            }
            None => self.list_with(home_listing(core, location), outcome, window, cx),
        }
    }

    fn list_with(
        &mut self,
        work: impl Future<Output = KResult<Listing>> + Send + 'static,
        outcome: Option<Notice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.next_generation();
        self.loading = true;
        self.runtime
            .run_in(window, cx, work, move |this, result, window, cx| {
                if generation != this.generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(listing) => this.show(listing, window, cx),
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                if outcome.is_some() {
                    this.notice = outcome;
                }
                cx.notify();
            });
        cx.notify();
    }

    fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// Shows a listing; the cursor stays on the same name when the folder is the same.
    fn show(&mut self, listing: Listing, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(fs) = listing.fs {
            self.fs = Some(fs);
        }
        let same_folder = listing.path == self.path;
        let cursor_name = self
            .selection
            .cursor()
            .and_then(|index| self.entry(index))
            .map(|entry| entry.name.clone());
        self.path = listing.path;
        self.entries = listing.entries;
        self.notice = None;
        self.update_visible();
        self.selection.clear();
        if let Some(name) = cursor_name.filter(|_| same_folder)
            && let Some(index) = self.visible_index_of(&name)
        {
            self.selection.click(index, false, false);
        }
        let path = self.path.clone();
        self.path_input
            .update(cx, |input, cx| input.set_value(path, window, cx));
    }

    pub(super) fn update_visible(&mut self) {
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.show_hidden || !is_hidden(entry))
            .map(|(index, _)| index)
            .collect();
    }

    /// The entry at visible row `index`.
    pub(super) fn entry(&self, index: usize) -> Option<&FileEntry> {
        self.visible.get(index).and_then(|i| self.entries.get(*i))
    }

    /// The visible row of the entry called `name`.
    pub(super) fn visible_index_of(&self, name: &str) -> Option<usize> {
        (0..self.visible.len()).find(|i| self.entry(*i).is_some_and(|e| e.name == name))
    }
}

/// Opens the location's file system and lists its home folder.
async fn home_listing(core: Core, location: Location) -> KResult<Listing> {
    let fs = PaneFs::open(&core, location).await?;
    let path = fs.home().await?;
    let entries = fs.list(path.clone()).await?;
    Ok(Listing {
        fs: Some(fs),
        path,
        entries,
    })
}

/// Lists `path` (typed paths resolved first), opening the file system again once if the
/// session dropped.
async fn folder_listing(
    core: Core,
    location: Location,
    fs: PaneFs,
    path: String,
) -> KResult<Listing> {
    match resolved_listing(&fs, path.clone()).await {
        Err(KError::Disconnected) => {
            let fs = PaneFs::open(&core, location).await?;
            let (path, entries) = resolved_listing(&fs, path).await?;
            Ok(Listing {
                fs: Some(fs),
                path,
                entries,
            })
        }
        listed => {
            let (path, entries) = listed?;
            Ok(Listing {
                fs: None,
                path,
                entries,
            })
        }
    }
}

/// The absolute form of `path` and what it holds.
async fn resolved_listing(fs: &PaneFs, path: String) -> KResult<(String, Vec<FileEntry>)> {
    let path = fs.resolve(path).await?;
    let entries = fs.list(path.clone()).await?;
    Ok((path, entries))
}

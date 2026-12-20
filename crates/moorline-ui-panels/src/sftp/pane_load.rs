//! Reading a pane's folder: connecting, listing, reconnecting, keeping the selection.

use super::listing::is_hidden;
use super::pane::FilePane;
use super::pane_fs::PaneFs;
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::sftp::FileEntry;
use moorline_api::{KError, KResult};

impl FilePane {
    /// Connects if needed, then lists the home folder.
    pub(super) fn open_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let location = self.location;
        let generation = self.next_generation();
        self.loading = true;
        self.runtime.run_in(
            window,
            cx,
            async move {
                let fs = PaneFs::open(&core, location).await?;
                let home = fs.home().await?;
                let entries = fs.list(home.clone()).await?;
                Ok((fs, home, entries))
            },
            move |this, result: KResult<(PaneFs, String, Vec<FileEntry>)>, window, cx| {
                if generation != this.generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok((fs, home, entries)) => {
                        this.fs = Some(fs);
                        this.show(home, entries, window, cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Lists `path`, reconnecting once if the session dropped.
    pub(super) fn load(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fs) = self.fs.clone() else {
            self.open_home(window, cx);
            return;
        };
        let core = self.core.clone();
        let location = self.location;
        let generation = self.next_generation();
        self.loading = true;
        self.runtime.run_in(
            window,
            cx,
            async move {
                let path = fs.resolve(path).await?;
                match fs.list(path.clone()).await {
                    Err(KError::Disconnected) => {
                        let fs = PaneFs::open(&core, location).await?;
                        let entries = fs.list(path.clone()).await?;
                        Ok((Some(fs), path, entries))
                    }
                    listed => Ok((None, path, listed?)),
                }
            },
            move |this, result: KResult<(Option<PaneFs>, String, Vec<FileEntry>)>, window, cx| {
                if generation != this.generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok((reopened, path, entries)) => {
                        if let Some(fs) = reopened {
                            this.fs = Some(fs);
                        }
                        this.show(path, entries, window, cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    fn show(
        &mut self,
        path: String,
        entries: Vec<FileEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same_folder = path == self.path;
        let cursor_name = self
            .selection
            .cursor()
            .and_then(|index| self.entry(index))
            .map(|entry| entry.name.clone());
        self.path = path;
        self.entries = entries;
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

    fn visible_index_of(&self, name: &str) -> Option<usize> {
        (0..self.visible.len()).find(|i| self.entry(*i).is_some_and(|e| e.name == name))
    }
}

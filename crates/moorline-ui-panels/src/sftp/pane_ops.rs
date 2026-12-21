//! What the user does in a pane: open, go up, select, drag and copy.

use super::copy_plan::{CopyItem, CopyTarget, DraggedFiles};
use super::listing::is_dir;
use super::pane::{FilePane, FilePaneEvent};
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::sftp::FileEntry;

impl FilePane {
    pub(super) fn navigate(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if path.is_empty() {
            return;
        }
        self.inline = None;
        self.confirm_delete = None;
        self.load(path, window, cx);
    }

    pub(super) fn go_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(parent) = self.location.parent(&self.path) {
            self.navigate(parent, window, cx);
        }
    }

    /// Opens a folder (or a link to one); files are left alone.
    pub(super) fn open_entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(entry), Some(fs)) = (self.entry(index).cloned(), self.fs.clone()) else {
            return;
        };
        if is_dir(&entry) {
            self.navigate(entry.path, window, cx);
            return;
        }
        self.runtime.run_in(
            window,
            cx,
            async move { fs.folder_of(&entry).await },
            |this, result, window, cx| match result {
                Ok(Some(folder)) => this.navigate(folder, window, cx),
                Ok(None) => {}
                Err(error) => {
                    this.notice = Some(Notice::error(&error));
                    cx.notify();
                }
            },
        );
    }

    /// The files the selection (or the cursor row) stands for.
    pub(super) fn selected_files(&self) -> Vec<FileEntry> {
        self.selection
            .targets()
            .into_iter()
            .filter_map(|index| self.entry(index).cloned())
            .collect()
    }

    /// The drag payload for row `index`: the whole selection if the row is in it.
    pub(super) fn drag_payload(&self, index: usize) -> DraggedFiles {
        let entries = if self.selection.is_selected(index) {
            self.selected_files()
        } else {
            self.entry(index).cloned().into_iter().collect()
        };
        DraggedFiles {
            from: self.location,
            items: entries.iter().map(copy_item).collect(),
        }
    }

    pub(super) fn copy_selection_to_other(&mut self, cx: &mut Context<Self>) {
        let items: Vec<CopyItem> = self.selected_files().iter().map(copy_item).collect();
        if items.is_empty() {
            return;
        }
        cx.emit(FilePaneEvent::CopyToOther(DraggedFiles {
            from: self.location,
            items,
        }));
    }

    /// Files dropped on the pane (`folder` = a folder row, else the current folder).
    pub(super) fn dropped(
        &mut self,
        files: &DraggedFiles,
        folder: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let target = CopyTarget {
            to: self.location,
            dir: folder.unwrap_or_else(|| self.path.clone()),
        };
        cx.emit(FilePaneEvent::Dropped {
            files: files.clone(),
            target,
        });
    }

    pub(super) fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        self.show_hidden = !self.show_hidden;
        self.update_visible();
        self.selection.clear();
        cx.notify();
    }
}

pub(super) fn copy_item(entry: &FileEntry) -> CopyItem {
    CopyItem {
        name: entry.name.clone(),
        path: entry.path.clone(),
        is_dir: is_dir(entry),
    }
}

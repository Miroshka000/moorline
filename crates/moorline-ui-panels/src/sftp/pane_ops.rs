//! What the user does in a pane: open, go up, select, drag, copy, create, rename, delete.

use super::copy_plan::{CopyItem, CopyTarget, DraggedFiles};
use super::listing::is_dir;
use super::pane::{FilePane, FilePaneEvent, InlineEdit};
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::KResult;
use moorline_api::sftp::FileEntry;
use rust_i18n::t;
use std::future::Future;
use std::pin::Pin;

/// A change to the file system, run on tokio.
type Work = Pin<Box<dyn Future<Output = KResult<()>> + Send>>;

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

    pub(super) fn start_inline(
        &mut self,
        edit: InlineEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fs.is_none() {
            return;
        }
        let value = match &edit {
            InlineEdit::NewFolder => String::new(),
            InlineEdit::Rename { from } => from.clone(),
        };
        self.name_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.inline = Some(edit);
        self.confirm_delete = None;
        cx.notify();
    }

    pub(super) fn rename_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.selection.cursor().and_then(|i| self.entry(i)).cloned() {
            self.start_inline(InlineEdit::Rename { from: entry.name }, window, cx);
        }
    }

    pub(super) fn ask_delete(&mut self, cx: &mut Context<Self>) {
        let files = self.selected_files();
        if !files.is_empty() {
            self.inline = None;
            self.confirm_delete = Some(files);
            cx.notify();
        }
    }

    pub(super) fn cancel_inline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inline = None;
        self.confirm_delete = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn commit_inline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(edit), Some(fs)) = (self.inline.take(), self.fs.clone()) else {
            return;
        };
        let name = self.name_input.read(cx).value().trim().to_owned();
        if !valid_name(&name) {
            self.notice = Some(Notice::error_text(t!("sftp.bad_name").into_owned()));
            self.inline = Some(edit);
            cx.notify();
            return;
        }
        let target = self.location.join(&self.path, &name);
        let work: Work = match edit {
            InlineEdit::NewFolder => Box::pin(async move { fs.mkdir(target).await }),
            InlineEdit::Rename { from } => {
                let from = self.location.join(&self.path, &from);
                Box::pin(async move { fs.rename(from, target).await })
            }
        };
        self.after(work, window, cx);
    }

    pub(super) fn delete_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(entries), Some(fs)) = (self.confirm_delete.take(), self.fs.clone()) else {
            return;
        };
        let work: Work = Box::pin(async move {
            for entry in entries {
                fs.remove(entry).await?;
            }
            Ok(())
        });
        self.after(work, window, cx);
    }

    /// Runs a change, then shows the folder again (or the error).
    fn after(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        self.runtime
            .run_in(window, cx, work, |this, result, window, cx| {
                if let Err(error) = result {
                    this.notice = Some(Notice::error(&error));
                }
                window.focus(&this.focus, cx);
                this.load(this.path.clone(), window, cx);
            });
        cx.notify();
    }

    pub(super) fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        self.show_hidden = !self.show_hidden;
        self.update_visible();
        self.selection.clear();
        cx.notify();
    }
}

/// A plain file name: not empty, no separators, not `.` or `..`.
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

pub(super) fn copy_item(entry: &FileEntry) -> CopyItem {
    CopyItem {
        name: entry.name.clone(),
        path: entry.path.clone(),
        is_dir: is_dir(entry),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_single_path_parts() {
        assert!(valid_name("notes.txt"));
        for bad in ["", ".", "..", "a/b", "a\\b"] {
            assert!(!valid_name(bad), "{bad:?}");
        }
    }
}

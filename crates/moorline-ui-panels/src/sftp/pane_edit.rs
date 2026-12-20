//! Changing files in a pane: a new folder (F7), renaming (F2) and deleting (Delete, F8), each
//! followed by a fresh listing.

use super::pane::{FilePane, InlineEdit};
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::KResult;
use rust_i18n::t;
use std::future::Future;
use std::pin::Pin;

/// A change to the file system, run on tokio.
type Work = Pin<Box<dyn Future<Output = KResult<()>> + Send>>;

impl FilePane {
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

    /// Runs a change, then shows the folder again; an error stays on show over the new listing
    /// (a change that failed halfway still changed something worth showing).
    fn after(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        self.runtime
            .run_in(window, cx, work, |this, result, window, cx| {
                let outcome = result.err().map(|error| Notice::error(&error));
                this.notice = outcome.clone();
                window.focus(&this.focus, cx);
                this.load_after(this.path.clone(), outcome, window, cx);
            });
        cx.notify();
    }
}

/// A plain file name: not empty, no separators, not `.` or `..`.
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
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

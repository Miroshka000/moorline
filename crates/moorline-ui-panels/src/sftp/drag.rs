//! What follows the pointer while files are dragged, and files dragged in from the system.

use super::copy_plan::{CopyItem, DraggedFiles};
use super::location::Location;
use gpui::{
    Context, ExternalPaths, IntoElement, ParentElement, Render, SharedString, Styled, Window, div,
};
use gpui_component::ActiveTheme;
use rust_i18n::t;

/// The small label next to the pointer: the file name, or how many files.
pub struct DragPreview {
    text: SharedString,
}

impl DragPreview {
    /// The label for `files`.
    pub fn new(files: &DraggedFiles) -> Self {
        let text = match files.items.as_slice() {
            [one] => one.name.clone(),
            many => t!("sftp.drag_count", count = many.len()).into_owned(),
        };
        Self { text: text.into() }
    }
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .text_sm()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .child(self.text.clone())
    }
}

/// Files dragged in from the system's file manager: they come from this machine. Which of them
/// are folders is found out off the UI thread ([`with_local_kinds`]).
pub fn from_system(paths: &ExternalPaths) -> DraggedFiles {
    let items = paths
        .paths()
        .iter()
        .map(|path| CopyItem {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            path: path.to_string_lossy().into_owned(),
            is_dir: false,
        })
        .collect();
    DraggedFiles {
        from: Location::Local,
        items,
    }
}

/// Marks the folders among files from this machine (`metadata` follows links, like a copy
/// does). Blocking: run it off the UI thread.
pub fn with_local_kinds(mut files: DraggedFiles) -> DraggedFiles {
    if files.from == Location::Local {
        for item in &mut files.items {
            item.is_dir = std::fs::metadata(&item.path).is_ok_and(|meta| meta.is_dir());
        }
    }
    files
}

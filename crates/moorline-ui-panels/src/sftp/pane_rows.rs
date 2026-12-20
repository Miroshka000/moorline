//! The file list of a pane: rows, clicks, dragging and dropping, and the file-manager keys.

use super::copy_plan::DraggedFiles;
use super::drag::{DragPreview, from_system};
use super::listing::is_dir;
use super::pane::{FilePane, InlineEdit};
use crate::actions::{
    CopyToOtherPane, Delete, ExtendNext, ExtendPrevious, FILE_PANE_CONTEXT, GoUp, NewFolder, Open,
    Rename, SelectAll, SelectNext, SelectPrevious, ToggleHidden,
};
use crate::common::{element_id, format, muted};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, ExternalPaths, InteractiveElement,
    IntoElement, ParentElement, Pixels, ScrollStrategy, Stateful, StatefulInteractiveElement,
    Styled, Window, div, px, uniform_list,
};
use gpui_component::{ActiveTheme, h_flex};
use moorline_api::sftp::{FileEntry, FileKind};
use rust_i18n::t;
use std::ops::Range;

pub(super) const SIZE_WIDTH: Pixels = px(80.);
pub(super) const DATE_WIDTH: Pixels = px(130.);
pub(super) const MODE_WIDTH: Pixels = px(90.);
const ROW_HEIGHT: Pixels = px(26.);

impl FilePane {
    pub(super) fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.visible.len();
        let side = self.side;
        let list = uniform_list(
            element_id(side, "files"),
            count,
            cx.processor(|this, range: Range<usize>, _window, cx| this.render_rows(range, cx)),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let container = div()
            .id(element_id(side, "list"))
            .debug_selector(|| format!("{side}-list"));
        self.wire_list_actions(container, cx)
            .flex_1()
            .min_h_0()
            .drag_over::<DraggedFiles>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, files: &DraggedFiles, _, cx| this.dropped(files, None, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.dropped(&from_system(paths), None, cx)
            }))
            .when(count == 0 && !self.loading && self.fs.is_some(), |this| {
                this.child(
                    div()
                        .p_3()
                        .child(muted(t!("sftp.empty_folder").into_owned(), cx)),
                )
            })
            .child(list)
    }

    /// The file-manager keys, active while the file list has focus (not the path or name field).
    fn wire_list_actions(&self, list: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        list.key_context(FILE_PANE_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, false, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, false, cx)))
            .on_action(cx.listener(|this, _: &ExtendPrevious, _, cx| this.step(-1, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendNext, _, cx| this.step(1, true, cx)))
            .on_action(cx.listener(|this, _: &Open, window, cx| {
                if let Some(cursor) = this.selection.cursor() {
                    this.open_entry(cursor, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &GoUp, window, cx| this.go_up(window, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.ask_delete(cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| this.rename_selected(window, cx)))
            .on_action(cx.listener(|this, _: &NewFolder, window, cx| {
                this.start_inline(InlineEdit::NewFolder, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CopyToOtherPane, _, cx| this.copy_selection_to_other(cx)),
            )
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.selection.select_all(this.visible.len());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleHidden, _, cx| this.toggle_hidden(cx)))
    }

    fn step(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        self.selection.step(delta, self.visible.len(), extend);
        if let Some(cursor) = self.selection.cursor() {
            self.scroll.scroll_to_item(cursor, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn render_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range
            .filter_map(|index| {
                let entry = self.entry(index)?.clone();
                Some(self.render_row(index, &entry, cx))
            })
            .collect()
    }

    fn render_row(&self, index: usize, entry: &FileEntry, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selection.is_selected(index);
        let cursor = self.selection.cursor() == Some(index);
        let payload = self.drag_payload(index);
        let selector = format!("{}-row-{}", self.side, entry.name);
        let row = h_flex()
            .id(element_id(&format!("{}-row", self.side), index))
            .debug_selector(|| selector)
            .h(ROW_HEIGHT)
            .px_2()
            .gap_2()
            .text_sm()
            .when(selected, |this| this.bg(cx.theme().list_active))
            .when(cursor && !selected, |this| this.bg(cx.theme().list_hover))
            .hover(|style| style.bg(cx.theme().list_hover))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.row_clicked(index, event, window, cx)
            }))
            .on_drag(payload, |files, _, _, cx| {
                cx.new(|_| DragPreview::new(files))
            });
        self.as_drop_target(row, entry, cx)
            .children(row_cells(entry, cx))
            .into_any_element()
    }

    /// A folder row takes dropped files into that folder (from a pane or from the system).
    fn as_drop_target(
        &self,
        row: Stateful<Div>,
        entry: &FileEntry,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if !is_dir(entry) {
            return row;
        }
        let (folder, for_system) = (entry.path.clone(), entry.path.clone());
        row.drag_over::<DraggedFiles>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, files: &DraggedFiles, _, cx| {
                this.dropped(files, Some(folder.clone()), cx)
            }))
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                this.dropped(&from_system(paths), Some(for_system.clone()), cx)
            }))
    }

    fn row_clicked(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if event.click_count() >= 2 {
            self.open_entry(index, window, cx);
            return;
        }
        let modifiers = event.modifiers();
        self.selection
            .click(index, modifiers.secondary(cx), modifiers.shift);
        cx.notify();
    }
}

/// Name (`dir/`, `link → target`), size, modification time and permissions.
fn row_cells(entry: &FileEntry, cx: &Context<FilePane>) -> [Div; 4] {
    let name = match (&entry.kind, &entry.symlink_target) {
        (FileKind::Dir, _) => format!("{}/", entry.name),
        (FileKind::Symlink, Some(target)) => format!("{} → {target}", entry.name),
        _ => entry.name.clone(),
    };
    let size = if entry.kind == FileKind::File {
        format::bytes(entry.size)
    } else {
        String::new()
    };
    let modified = entry.modified.map(format::date).unwrap_or_default();
    let mode = (entry.mode)
        .map(|mode| format::mode(&entry.kind, mode))
        .unwrap_or_default();
    let quiet = cx.theme().muted_foreground;
    [
        div().flex_1().min_w_0().truncate().child(name),
        div()
            .w(SIZE_WIDTH)
            .text_right()
            .text_color(quiet)
            .child(size),
        div().w(DATE_WIDTH).text_color(quiet).child(modified),
        div().w(MODE_WIDTH).text_xs().text_color(quiet).child(mode),
    ]
}

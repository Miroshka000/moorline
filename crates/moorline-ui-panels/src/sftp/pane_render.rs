//! Drawing a file pane and wiring its keys.

use super::copy_plan::DraggedFiles;
use super::drag::{DragPreview, from_system};
use super::listing::is_dir;
use super::pane::{FilePane, InlineEdit};
use crate::actions::{
    Cancel, CopyToOtherPane, Delete, ExtendNext, ExtendPrevious, FILE_PANE_CONTEXT, GoUp,
    NewFolder, Open, Refresh, Rename, SelectAll, SelectNext, SelectPrevious, ToggleHidden,
};
use crate::common::{format, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, ExternalPaths, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::select::Select;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::sftp::{FileEntry, FileKind};
use rust_i18n::t;
use std::ops::Range;

const SIZE_WIDTH: Pixels = px(80.);
const DATE_WIDTH: Pixels = px(130.);
const MODE_WIDTH: Pixels = px(90.);
const ROW_HEIGHT: Pixels = px(26.);

impl Render for FilePane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id(SharedString::from(format!("file-pane-{}", self.side)))
            .size_full()
            .min_w_0()
            .on_action(
                cx.listener(|this, _: &Refresh, window, cx| {
                    this.load(this.path.clone(), window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel_inline(window, cx)))
            .child(self.render_toolbar(cx))
            .children(render_notice(&self.notice, cx))
            .children(self.render_inline(cx))
            .children(self.render_confirm(cx))
            .child(self.render_columns(cx))
            .child(self.render_list(cx))
            .child(self.render_footer(cx))
    }
}

impl FilePane {
    /// The file-manager keys, active while the file list has focus (not the path or name field).
    fn wire_list_actions(
        &self,
        list: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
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

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.side;
        h_flex()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(190.))
                    .flex_none()
                    .child(Select::new(&self.location_select).small()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.path_input).small()),
            )
            .child(
                Button::new(SharedString::from(format!("{side}-up")))
                    .small()
                    .ghost()
                    .label(t!("sftp.up").into_owned())
                    .tooltip(t!("sftp.up_hint").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.go_up(window, cx))),
            )
            .child(
                Button::new(SharedString::from(format!("{side}-refresh")))
                    .small()
                    .ghost()
                    .label(t!("sftp.refresh").into_owned())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.load(this.path.clone(), window, cx)),
                    ),
            )
            .child(
                Button::new(SharedString::from(format!("{side}-mkdir")))
                    .small()
                    .ghost()
                    .label(t!("sftp.new_folder").into_owned())
                    .tooltip(t!("sftp.new_folder_hint").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.start_inline(InlineEdit::NewFolder, window, cx)
                    })),
            )
    }

    fn render_inline(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let edit = self.inline.as_ref()?;
        let side = self.side;
        let caption = match edit {
            InlineEdit::NewFolder => t!("sftp.new_folder_name").into_owned(),
            InlineEdit::Rename { from } => t!("sftp.rename_to", name = from).into_owned(),
        };
        Some(
            h_flex()
                .gap_2()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(muted(caption, cx).flex_none())
                .child(div().flex_1().child(Input::new(&self.name_input).small()))
                .child(
                    Button::new(SharedString::from(format!("{side}-inline-ok")))
                        .small()
                        .primary()
                        .label(t!("common.ok").into_owned())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.commit_inline(window, cx)),
                        ),
                )
                .child(
                    Button::new(SharedString::from(format!("{side}-inline-cancel")))
                        .small()
                        .ghost()
                        .label(t!("common.cancel").into_owned())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.cancel_inline(window, cx)),
                        ),
                ),
        )
    }

    fn render_confirm(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let files = self.confirm_delete.as_ref()?;
        let side = self.side;
        let question = match files.as_slice() {
            [one] => t!("sftp.confirm_delete_one", name = one.name).into_owned(),
            many => t!("sftp.confirm_delete_many", count = many.len()).into_owned(),
        };
        Some(
            h_flex()
                .gap_2()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().flex_1().text_sm().child(question))
                .child(
                    Button::new(SharedString::from(format!("{side}-delete-yes")))
                        .small()
                        .danger()
                        .label(t!("common.delete").into_owned())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.delete_confirmed(window, cx)),
                        ),
                )
                .child(
                    Button::new(SharedString::from(format!("{side}-delete-no")))
                        .small()
                        .ghost()
                        .label(t!("common.cancel").into_owned())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.cancel_inline(window, cx)),
                        ),
                ),
        )
    }

    fn render_columns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().child(t!("sftp.name").into_owned()))
            .child(
                div()
                    .w(SIZE_WIDTH)
                    .text_right()
                    .child(t!("sftp.size").into_owned()),
            )
            .child(div().w(DATE_WIDTH).child(t!("sftp.modified").into_owned()))
            .child(div().w(MODE_WIDTH).child(t!("sftp.mode").into_owned()))
    }

    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.visible.len();
        let list = uniform_list(
            SharedString::from(format!("{}-files", self.side)),
            count,
            cx.processor(|this, range: Range<usize>, _window, cx| this.render_rows(range, cx)),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let side = self.side;
        let container = div()
            .id(SharedString::from(format!("{side}-list")))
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
        let folder = is_dir(entry).then(|| entry.path.clone());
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
        let mode = entry
            .mode
            .map(|m| format::mode(&entry.kind, m))
            .unwrap_or_default();
        let selector = format!("{}-row-{}", self.side, entry.name);
        h_flex()
            .id(SharedString::from(format!("{}-row-{index}", self.side)))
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
            })
            .when_some(folder, |this, folder| {
                let for_system = folder.clone();
                this.drag_over::<DraggedFiles>(|style, _, _, cx| style.bg(cx.theme().drop_target))
                    .on_drop(cx.listener(move |this, files: &DraggedFiles, _, cx| {
                        this.dropped(files, Some(folder.clone()), cx)
                    }))
                    .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                        this.dropped(&from_system(paths), Some(for_system.clone()), cx)
                    }))
            })
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(
                div()
                    .w(SIZE_WIDTH)
                    .text_right()
                    .text_color(cx.theme().muted_foreground)
                    .child(size),
            )
            .child(
                div()
                    .w(DATE_WIDTH)
                    .text_color(cx.theme().muted_foreground)
                    .child(modified),
            )
            .child(
                div()
                    .w(MODE_WIDTH)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(mode),
            )
            .into_any_element()
    }

    fn row_clicked(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let modifiers = event.modifiers();
        if event.click_count() >= 2 {
            self.open_entry(index, window, cx);
            return;
        }
        self.selection
            .click(index, modifiers.secondary(cx), modifiers.shift);
        cx.notify();
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = if self.loading {
            t!("sftp.loading").into_owned()
        } else {
            let selected = self.selection.targets().len();
            t!(
                "sftp.footer",
                count = self.visible.len(),
                selected = selected
            )
            .into_owned()
        };
        h_flex()
            .px_2()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(muted(text, cx).text_xs())
    }
}

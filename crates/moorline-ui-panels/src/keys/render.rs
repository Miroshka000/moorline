//! Drawing the key manager: the bar or a form in its place, the key just made, and the list.

use super::view::{KeyForm, KeyManager};
use crate::common::{HostLines, empty_state, render_notice, render_page_notice};
use crate::look::{page_bar, soft_scroll, text_button, unfold};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled,
    Window, container_query, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, v_flex};
use rust_i18n::t;

/// From this width on a key is one line in columns, its whole fingerprint in it.
const ROOM_FOR_COLUMNS: Pixels = px(900.);

impl Render for KeyManager {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("key-manager")
            .size_full()
            .bg(cx.theme().background);
        let manager = cx.entity();
        let list = container_query(move |size, _, cx| {
            let columns = size.width >= ROOM_FOR_COLUMNS;
            manager.update(cx, |manager, cx| manager.render_list(columns, cx))
        });
        let filling = self.form != KeyForm::None;
        let bar = (!filling).then(|| self.render_bar(cx).into_any_element());
        let form = filling.then(|| self.render_form(cx).into_any_element());
        // What a form is told stands under the form.
        let (in_form, on_page) = match filling {
            true => (&self.notice, &None),
            false => (&None, &self.notice),
        };
        self.actions(root, cx)
            .child(unfold("bar", bar))
            .child(unfold("form", form))
            .child(render_notice("notice", in_form, cx))
            .child(unfold("generated", self.render_generated(cx)))
            .child(div().flex_1().min_h_0().w_full().child(list))
            .child(render_page_notice(on_page, cx))
    }
}

impl KeyManager {
    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        page_bar(cx)
            .child(
                text_button("keys-generate", t!("keys.generate").into_owned())
                    .primary()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_form(KeyForm::Generate, window, cx)
                    })),
            )
            .child(
                text_button("keys-import", t!("keys.import").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_form(KeyForm::Import, window, cx)
                    })),
            )
    }

    fn render_list(&self, columns: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let lines = HostLines::now(&self.core);
        let rows: Vec<AnyElement> = (self.identities.iter().enumerate())
            .map(|(index, identity)| self.render_row(index, identity, columns, &lines, cx))
            .collect();
        let empty = rows.is_empty();
        let list = div().id("keys-list").flex_1().min_h_0();
        let nothing = empty.then(|| empty_state(t!("keys.empty").into_owned(), cx));
        let found = self.render_found(columns, cx);
        v_flex()
            .size_full()
            .when(columns && !empty, |body| body.child(self.render_titles(cx)))
            .child(soft_scroll(
                self.list_actions(list, cx)
                    .children(nothing)
                    .children(rows)
                    .children(found),
            ))
    }
}

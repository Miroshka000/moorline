//! Drawing the keys that lie in `~/.ssh` and are not in the vault yet.

use super::found::{FoundKey, is_known};
use super::texts::{kind_text, proof_text};
use super::view::KeyManager;
use crate::common::element_id;
use crate::look::{
    Column, Touch, cell, mono_text, quiet_text, row_line, row_note, table_row, text_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    Styled, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, Disableable as _, h_flex, v_flex};
use rust_i18n::t;

const NAME: Column = Column::Share(1.2);
const KIND: Column = Column::Fixed(170.);
/// `SHA256:` and 43 characters.
const PROOF: Column = Column::Fixed(372.);
/// Three icon buttons and the gap before them.
const REST_LEAST: f32 = 96.;
/// Height of the line that says what these keys are.
const TITLE_HEIGHT: f32 = 44.;

impl KeyManager {
    /// The keys of `~/.ssh` that the vault does not have.
    fn unknown(&self) -> Vec<FoundKey> {
        self.found
            .iter()
            .filter(|key| !is_known(key, &self.identities))
            .cloned()
            .collect()
    }

    /// What they are, "add all", and a line for each; nothing when there are none.
    pub(super) fn render_found(
        &self,
        columns: bool,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let found = self.unknown();
        if found.is_empty() {
            return None;
        }
        let border = cx.theme().border;
        let rows: Vec<AnyElement> = (found.iter().enumerate())
            .map(|(index, key)| self.render_found_key(index, key, columns, cx))
            .collect();
        let several = found.len() > 1;
        let add_all = text_button("found-add-all", t!("keys.add_all").into_owned())
            .debug_selector(|| "found-add-all".into())
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, _, cx| this.add_found(found.clone(), cx)));
        let hint = div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(t!("keys.found_hint").into_owned());
        let words = v_flex()
            .flex_1()
            .min_w_0()
            .child(t!("keys.found").into_owned())
            .child(hint);
        let title = h_flex()
            .min_h(px(TITLE_HEIGHT))
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(border)
            .child(words)
            .when(several, |title| title.child(add_all));
        Some(v_flex().w_full().pt_4().child(title).children(rows))
    }

    fn render_found_key(
        &self,
        index: usize,
        key: &FoundKey,
        columns: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = div()
            .font_weight(FontWeight::MEDIUM)
            .child(key.name.clone());
        let kind = quiet_text(kind_text(&key.kind), cx).text_sm();
        let proof = proof_text(&key.kind).map(|proof| mono_text(proof, cx));
        let adding = key.clone();
        let add = text_button(element_id("found-add", index), t!("keys.add").into_owned())
            .debug_selector(move || format!("found-add-{index}"))
            .ghost()
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, _, cx| this.add_found(vec![adding.clone()], cx)));
        let row = table_row(element_id("found", index), false, &Touch::default(), cx);
        let row = if columns {
            row.child(
                row_line()
                    .child(cell(NAME).child(name))
                    .child(cell(KIND).child(kind))
                    .child(cell(PROOF).children(proof))
                    .child(rest_of_the_row().child(add)),
            )
        } else {
            row.child(
                row_line()
                    .child(cell(NAME).child(name))
                    .child(kind.flex_none())
                    .child(add),
            )
            .children(proof.map(|proof| row_note().child(proof)))
        };
        row.into_any_element()
    }
}

/// The place that the hosts and the buttons take in the table of the vault's keys, so that the
/// columns of both tables stand under each other.
fn rest_of_the_row() -> Div {
    h_flex()
        .flex_grow(1.)
        .flex_shrink_0()
        .flex_basis(px(REST_LEAST))
        .justify_end()
}

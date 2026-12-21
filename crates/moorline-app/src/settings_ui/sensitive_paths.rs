use super::{hint_text, row_box};
use crate::approvals::escape_hidden;
use crate::prefs::Prefs;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder as _,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_ui_panels::look::{
    IconName, Touch, code_field, icon_button, mono_text, row_end, row_line, table_row, text_button,
};
use rust_i18n::t;

/// A sensitive path glob as typed: trimmed, refused when empty or already on the list.
pub fn check_sensitive_path(existing: &[String], glob: &str) -> Result<String, String> {
    let glob = glob.trim();
    if glob.is_empty() {
        return Err(t!("paths.empty").into_owned());
    }
    if existing.iter().any(|p| p == glob) {
        return Err(t!("paths.duplicate").into_owned());
    }
    Ok(glob.to_owned())
}

/// Settings → Agents → sensitive paths: local paths that always ask, on top of the built-in list.
pub struct SensitivePaths {
    input: Entity<InputState>,
    error: Option<String>,
    _subscription: Subscription,
}

impl SensitivePaths {
    /// The list of sensitive paths with a line to add one.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("paths.placeholder").into_owned())
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add(window, cx);
                }
            });
        Self {
            input,
            error: None,
            _subscription: subscription,
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(existing) = Prefs::agent(cx).map(|agent| agent.sensitive_paths.clone()) else {
            return;
        };
        let typed = self.input.read(cx).value().to_string();
        match check_sensitive_path(&existing, &typed) {
            Ok(glob) => {
                self.error = None;
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                let what = format!("add sensitive path: {glob}");
                Prefs::update_agent(cx, what, move |agent| {
                    if !agent.sensitive_paths.contains(&glob) {
                        agent.sensitive_paths.push(glob.clone());
                    }
                });
            }
            Err(message) => self.error = Some(message),
        }
        cx.notify();
    }

    fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        let glob = Prefs::agent(cx).and_then(|agent| agent.sensitive_paths.get(index).cloned());
        let Some(glob) = glob else {
            return;
        };
        let what = format!("remove sensitive path: {glob}");
        Prefs::update_agent(cx, what, move |agent| {
            agent.sensitive_paths.retain(|kept| *kept != glob);
        });
    }
}

impl Render for SensitivePaths {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paths = Prefs::agent(cx)
            .map(|a| a.sensitive_paths.clone())
            .unwrap_or_default();
        let rows: Vec<AnyElement> = paths
            .iter()
            .enumerate()
            .map(|(index, glob)| self.render_path(index, glob, cx))
            .collect();
        let theme = cx.theme();
        let (danger, _mono) = (theme.danger, theme.mono_font_family.clone());
        let add = text_button("add-path", t!("paths.add").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)));
        let field = code_field(&self.input, cx);
        v_flex()
            .w_full()
            .gap_2()
            .children(row_box(rows, cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(field))
                    .child(add),
            )
            .when_some(self.error.clone(), |list, error| {
                list.child(div().text_sm().text_color(danger).child(error))
            })
            .child(hint_text(t!("paths.hint").into_owned(), cx))
    }
}

impl SensitivePaths {
    fn render_path(&self, index: usize, glob: &str, cx: &mut Context<Self>) -> AnyElement {
        let remove = icon_button(
            ("remove-path", index),
            IconName::Trash,
            t!("rules.remove").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.remove(index, cx)));
        let touch = Touch::default();
        let line = row_line()
            .child(mono_text(escape_hidden(glob), cx).flex_1())
            .child(row_end(&touch, false, None, vec![remove]));
        table_row(("path", index), false, &touch, cx)
            .child(line)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_are_trimmed_and_kept_once() {
        let existing = vec!["*/secrets/*".to_owned()];
        assert_eq!(
            check_sensitive_path(&[], "  */secrets/*  "),
            Ok("*/secrets/*".to_owned())
        );
        assert!(check_sensitive_path(&existing, "*/secrets/*").is_err());
        assert!(check_sensitive_path(&existing, "   ").is_err());
    }
}

use crate::approvals::escape_hidden;
use crate::prefs::Prefs;
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription,
    Window, div, prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use moorline_api::agent::AgentSettings;
use rust_i18n::t;

/// Adds a sensitive path glob; `Err` explains why it was not added.
pub fn add_sensitive_path(settings: &mut AgentSettings, glob: &str) -> Result<String, String> {
    let glob = glob.trim();
    if glob.is_empty() {
        return Err(t!("paths.empty").into_owned());
    }
    if settings.sensitive_paths.iter().any(|p| p == glob) {
        return Err(t!("paths.duplicate").into_owned());
    }
    settings.sensitive_paths.push(glob.to_owned());
    Ok(glob.to_owned())
}

/// Settings → Agents → sensitive paths: local paths that always ask, on top of the built-in list.
pub struct SensitivePaths {
    input: Entity<InputState>,
    error: Option<String>,
    _subscription: Subscription,
}

impl SensitivePaths {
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
        let Some(mut settings) = Prefs::agent(cx).cloned() else {
            return;
        };
        let typed = self.input.read(cx).value().to_string();
        match add_sensitive_path(&mut settings, &typed) {
            Ok(glob) => {
                self.error = None;
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                Prefs::update_agent(cx, format!("add sensitive path: {glob}"), move |stored| {
                    *stored = settings;
                });
            }
            Err(message) => self.error = Some(message),
        }
        cx.notify();
    }

    fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(mut settings) = Prefs::agent(cx).cloned() else {
            return;
        };
        if index < settings.sensitive_paths.len() {
            let glob = settings.sensitive_paths.remove(index);
            Prefs::update_agent(
                cx,
                format!("remove sensitive path: {glob}"),
                move |stored| {
                    *stored = settings;
                },
            );
        }
    }
}

impl Render for SensitivePaths {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paths = Prefs::agent(cx)
            .map(|a| a.sensitive_paths.clone())
            .unwrap_or_default();
        let theme = cx.theme();
        let (muted, danger, mono) = (
            theme.muted_foreground,
            theme.danger,
            theme.mono_font_family.clone(),
        );
        let rows: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(index, glob)| {
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(
                        div()
                            .flex_1()
                            .font_family(mono.clone())
                            .child(escape_hidden(glob)),
                    )
                    .child(
                        Button::new(("remove-path", index))
                            .label(t!("rules.remove").into_owned())
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(move |this, _, _, cx| this.remove(index, cx))),
                    )
            })
            .collect();
        v_flex()
            .w_full()
            .gap_2()
            .children(rows)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.input).small()))
                    .child(
                        Button::new("add-path")
                            .label(t!("paths.add").into_owned())
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    ),
            )
            .when_some(self.error.clone(), |list, error| {
                list.child(div().text_sm().text_color(danger).child(error))
            })
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(t!("paths.hint").into_owned()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_are_trimmed_and_kept_once() {
        let mut settings = AgentSettings::default();
        assert_eq!(
            add_sensitive_path(&mut settings, "  */secrets/*  "),
            Ok("*/secrets/*".to_owned())
        );
        assert!(add_sensitive_path(&mut settings, "*/secrets/*").is_err());
        assert!(add_sensitive_path(&mut settings, "   ").is_err());
        assert_eq!(settings.sensitive_paths, ["*/secrets/*"]);
    }
}

use crate::confirm::{Confirmation, confirm_then};
use crate::services::Services;
use gpui::{
    App, Context, IntoElement, ParentElement, Render, Styled, Task, WeakEntity, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_component::button::Button;
use gpui_component::{ActiveTheme as _, Sizable as _, v_flex};
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_mcp::AgentToken;
use rust_i18n::t;

/// Settings → Agents → bridge token: where it lives and a "new token" button. The token itself
/// is never shown: the bridge reads it from the file.
pub struct TokenView {
    status: Option<String>,
    _rotating: Option<Task<()>>,
}

impl TokenView {
    /// The token's place and the rotate button.
    pub fn new() -> Self {
        Self {
            status: None,
            _rotating: None,
        }
    }

    fn ask_rotate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let confirmation = Confirmation {
            title: t!("token.rotate_title").into_owned(),
            description: t!("token.rotate_hint").into_owned(),
            confirm_label: t!("token.rotate").into_owned(),
        };
        confirm_then(confirmation, window, cx, move |cx| rotate(view, cx));
    }
}

impl Default for TokenView {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes a new token and hands it to the running bridge server, which drops bridges that still
/// hold the old one.
fn rotate(view: WeakEntity<TokenView>, cx: &mut App) {
    let services = Services::global(cx);
    let (config_dir, bridge) = (services.dirs.config_dir.clone(), services.bridge.clone());
    let rotated = Services::call(cx, async move {
        let token = AgentToken::rotate(&config_dir).await?;
        bridge.set_token(token);
        Ok(())
    });
    let _gone = view.update(cx, |view, cx| {
        view._rotating = Some(cx.spawn(async move |view, cx| {
            let result = rotated.await;
            let _gone = view.update(cx, |view, cx| {
                view.status = Some(match result {
                    Ok(()) => t!("token.rotated").into_owned(),
                    Err(error) => t!("token.rotate_failed", error = error).into_owned(),
                });
                cx.notify();
            });
        }));
    });
}

impl Render for TokenView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let path = Services::global(cx)
            .dirs
            .config_dir
            .join(TOKEN_FILE_NAME)
            .display()
            .to_string();
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .items_start()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(t!("token.location", path = path).into_owned()),
            )
            .child(
                Button::new("token-rotate")
                    .label(t!("token.rotate").into_owned())
                    .small()
                    .on_click(cx.listener(|this, _, window, cx| this.ask_rotate(window, cx))),
            )
            .when_some(self.status.clone(), |column, status| {
                column.child(div().text_sm().child(status))
            })
    }
}

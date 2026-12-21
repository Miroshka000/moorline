use crate::confirm::{Confirmation, confirm_then};
use crate::services::Services;
use gpui::{
    App, Context, IntoElement, ParentElement, Render, Styled, Task, WeakEntity, Window, div,
};
use gpui_component::{h_flex, v_flex};
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_mcp::AgentToken;
use moorline_ui_panels::look::{field, mono_text, text_button};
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
        let rotate = text_button("token-rotate", t!("token.rotate").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.ask_rotate(window, cx)));
        let status = self.status.clone();
        v_flex()
            .gap_2()
            .child(field(
                t!("token.location").into_owned(),
                mono_text(path, cx).whitespace_normal(),
                None,
                cx,
            ))
            .child(
                h_flex()
                    .gap_3()
                    .child(rotate)
                    .children(status.map(|status| div().text_sm().child(status))),
            )
    }
}

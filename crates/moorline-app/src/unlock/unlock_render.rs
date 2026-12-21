//! Drawing the unlock screen: the sea with the moored boat, and the quay with the form.

use super::UnlockView;
use crate::brand::{BrandColors, Harbor, HarborLayout, post_bounds};
use crate::shell::window_strip;
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    MouseMoveEvent, ParentElement, Render, Styled, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_ui_panels::look::{CheckBox, text_button, unfold};
use rust_i18n::t;

/// Width of the unlock form.
const FORM_WIDTH: f32 = 320.;
/// Height of its fields and button.
const FIELD_HEIGHT: f32 = 40.;
/// How far the boat leans after the pointer at most, in radians.
const WIND: f32 = 0.045;

impl UnlockView {
    /// The sea with the boat; the wind follows the pointer.
    fn render_sea(
        &mut self,
        layout: HarborLayout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let moving = self.harbor.sail_on(cx.background_executor().now());
        if moving && !cx.reduce_motion() {
            window.request_animation_frame();
        }
        let harbor = if cx.reduce_motion() {
            Harbor::default()
        } else {
            self.harbor
        };
        let colors = BrandColors::of(cx.theme());
        let scene = canvas(
            |_, _, _| (),
            move |_, (), window, _| harbor.paint(&layout, &colors, window),
        );
        div()
            .id("harbor")
            .absolute()
            .top_0()
            .left_0()
            .w(layout.sea.size.width)
            .h_full()
            .on_mouse_move(cx.listener(move |this, moved: &MouseMoveEvent, _, cx| {
                let half = layout.sea.size.width / 2.;
                let side = ((moved.position.x - half) / half).clamp(-1., 1.);
                this.harbor.head(side * WIND);
                cx.notify();
            }))
            .child(scene.size_full())
            .into_any_element()
    }

    /// The quay with the form, and the post on its edge that holds the line.
    fn render_quay(&self, layout: HarborLayout, cx: &mut Context<Self>) -> AnyElement {
        let post = post_bounds(&layout);
        let form = self.render_form(cx);
        let theme = cx.theme();
        let post = div()
            .absolute()
            .left(post.left())
            .top(post.top())
            .w(post.size.width)
            .h(post.size.height)
            .rounded(theme.radius)
            .bg(theme.background);
        let quay = h_flex()
            .absolute()
            .right_0()
            .top_0()
            .h_full()
            .w(layout.quay_width)
            .justify_center()
            .bg(theme.background)
            .child(form);
        div()
            .absolute()
            .inset_0()
            .child(post)
            .child(quay)
            .into_any_element()
    }

    fn render_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = if self.creating {
            t!("unlock.create_title")
        } else {
            t!("unlock.unlock_title")
        };
        let muted = cx.theme().muted_foreground;
        v_flex()
            .w(px(FORM_WIDTH))
            .gap_5()
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.into_owned()),
                    )
                    .when(self.creating, |heading| {
                        heading.child(
                            div()
                                .text_color(muted)
                                .child(t!("unlock.create_hint").into_owned()),
                        )
                    }),
            )
            .child(self.render_fields(cx))
            .into_any_element()
    }

    /// The password, twice for a new vault, with what is wrong right below: that takes no room
    /// while nothing is.
    fn render_passwords(&self, cx: &Context<Self>) -> Div {
        let error = self
            .error
            .clone()
            .map(|error| div().pt_2().text_color(cx.theme().danger).child(error));
        let password = password_field(
            "unlock-password",
            t!("unlock.master_password").into_owned(),
            &self.password,
        );
        let repeat = self.creating.then(|| {
            password_field(
                "unlock-repeat",
                t!("unlock.repeat_password").into_owned(),
                &self.repeat,
            )
            .pt_4()
        });
        v_flex()
            .child(password)
            .children(repeat)
            .child(unfold("error", error))
    }

    /// The fields (`unlock-password`, `unlock-repeat` in tests), the button and "remember".
    fn render_fields(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let action = if self.creating {
            t!("unlock.create")
        } else {
            t!("unlock.unlock")
        };
        v_flex()
            .gap_4()
            .child(self.render_passwords(cx))
            .child(
                text_button("unlock-submit", action.into_owned())
                    .debug_selector(|| "unlock-submit".to_owned())
                    .primary()
                    .h(px(FIELD_HEIGHT))
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(h_flex().child(CheckBox::new(
                "unlock-remember",
                t!("unlock.remember").into_owned(),
                self.remember,
                move |remember, _, cx| {
                    let _closed = view.update(cx, |view, cx| {
                        view.remember = remember;
                        cx.notify();
                    });
                },
            )))
            .into_any_element()
    }
}

/// A password field under its name; tests find it as `selector`.
fn password_field(selector: &'static str, name: String, input: &Entity<InputState>) -> Div {
    v_flex()
        .gap_1p5()
        .child(div().font_weight(FontWeight::MEDIUM).child(name))
        .child(
            div()
                .debug_selector(move || selector.to_owned())
                .child(Input::new(input).min_h(px(FIELD_HEIGHT))),
        )
}

impl Render for UnlockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = HarborLayout::of(window.viewport_size());
        let sea = self.render_sea(layout, window, cx);
        let quay = self.render_quay(layout, cx);
        let strip = window_strip(
            div().into_any_element(),
            gpui::transparent_black(),
            window,
            cx,
        );
        div()
            .relative()
            .size_full()
            .child(sea)
            .child(quay)
            .child(div().absolute().top_0().left_0().w_full().child(strip))
    }
}

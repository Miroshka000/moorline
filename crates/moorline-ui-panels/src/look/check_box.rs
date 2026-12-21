use super::icons::IconName;
use super::motion::glide;
use gpui::{
    AnimationExt as _, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window,
    div, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, Icon, h_flex};
use std::rc::Rc;

/// Side of the box, its corner and the tick in it.
const SIDE: f32 = 18.;
const CORNER: f32 = 5.;
const TICK: f32 = 12.;
/// How large the tick is when it starts to appear.
const TICK_FROM: f32 = 0.5;

type OnChange = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Something to tick, with its name next to it. The tick grows into the box.
#[derive(IntoElement)]
pub struct CheckBox {
    id: ElementId,
    name: SharedString,
    checked: bool,
    on_change: OnChange,
}

impl CheckBox {
    /// A box called `name`; a click on either of them gives `on_change` the new state.
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        checked: bool,
        on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            checked,
            on_change: Rc::new(on_change),
        }
    }
}

impl RenderOnce for CheckBox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (checked, on_change) = (self.checked, self.on_change);
        let (edge, lit, ink) = (
            theme.input,
            theme.muted_foreground,
            theme.primary_foreground,
        );
        let ring = theme.ring;
        let share = if checked { 1. } else { 0. };
        let tick = div().with_spring("tick", glide().with_epsilon(0.01).to(share), {
            move |place, share: f32| {
                let side = TICK * (TICK_FROM + (1. - TICK_FROM) * share.clamp(0., 1.));
                let tick = Icon::new(IconName::Check).size(px(side)).text_color(ink);
                place.opacity(share.clamp(0., 1.)).child(tick)
            }
        });
        let square = div()
            .flex_none()
            .size(px(SIDE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(CORNER))
            .border_1()
            .map(|square| match checked {
                true => square.bg(theme.primary).border_color(theme.primary),
                false => square
                    .bg(theme.input_background())
                    .border_color(edge)
                    .group_hover("check-box", move |square| square.border_color(lit)),
            })
            .child(tick);
        h_flex()
            .id(self.id)
            .group("check-box")
            .role(Role::CheckBox)
            .aria_label(self.name.clone())
            .aria_toggled(Toggled::from(checked))
            .min_w_0()
            .gap_2()
            .cursor_pointer()
            .rounded(px(CORNER))
            .tab_index(0)
            .focus_visible(move |row| row.text_color(ring))
            .on_click(move |_, window, cx| on_change(!checked, window, cx))
            .child(square)
            .child(div().min_w_0().truncate().child(self.name))
    }
}

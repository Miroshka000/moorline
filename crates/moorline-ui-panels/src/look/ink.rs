use super::blend::blend;
use super::touch::{Touch, Touched};
use gpui::{App, ElementId, ParentElement as _, SharedString, Styled as _, div};
use gpui_component::ActiveTheme as _;

/// Quiet words that light up while the pointer is over what they stand in, or while they are
/// `chosen`; longer ones are cut. The plate next to them tells `touch` where the pointer is.
pub fn inked(
    touch: &Touch,
    id: impl Into<ElementId>,
    chosen: bool,
    words: impl Into<SharedString>,
    cx: &App,
) -> Touched {
    let (quiet, ink) = (cx.theme().muted_foreground, cx.theme().foreground);
    let words = words.into();
    touch.follow(id, chosen, move |share| {
        div()
            .relative()
            .min_w_0()
            .truncate()
            .text_color(blend(quiet, ink, share))
            .child(words)
    })
}

use super::icons::IconName;
use super::motion::appear;
use gpui::{
    AnimationExt as _, App, ClipboardItem, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use std::time::Duration;

/// How long the text says that it was copied.
const SAID_FOR: Duration = Duration::from_millis(1400);
/// Room for the word even where the text itself is shorter.
const LEAST_WIDTH: f32 = 96.;

/// Text that copies something when clicked and says so in its own place for a moment, instead of
/// a message in the corner of the window.
#[derive(IntoElement)]
pub struct CopyText {
    id: &'static str,
    text: SharedString,
    copies: String,
    tip: SharedString,
    said: SharedString,
}

/// Whether the word shows, and of which click, so an earlier click never hides a later word.
#[derive(Default)]
struct Said {
    clicks: usize,
    shows: bool,
}

impl CopyText {
    /// `text`, whose click copies `copies`; `tip` tells that beforehand and `said` afterwards.
    pub fn new(
        id: &'static str,
        text: impl Into<SharedString>,
        copies: String,
        tip: impl Into<SharedString>,
        said: impl Into<SharedString>,
    ) -> Self {
        Self {
            id,
            text: text.into(),
            copies,
            tip: tip.into(),
            said: said.into(),
        }
    }
}

impl RenderOnce for CopyText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| Said::default());
        let (shows, clicks) = {
            let said = state.read(cx);
            (said.shows, said.clicks)
        };
        let theme = cx.theme();
        let (ink, good) = (theme.link, theme.success);
        let (id, copies, tip) = (self.id, self.copies, self.tip);
        let word = h_flex()
            .absolute()
            .inset_0()
            .gap_1()
            .font_family(theme.font_family.clone())
            .text_color(good)
            .child(Icon::new(IconName::Check).xsmall())
            .child(self.said)
            .with_animation(("said", clicks), appear(), |word, share| {
                word.opacity(share)
            });
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .relative()
            .flex_none()
            .min_w(px(LEAST_WIDTH))
            .font_family(theme.mono_font_family.clone())
            .cursor_pointer()
            .hover(move |text| text.text_color(ink))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copies.clone()));
                say(&state, cx);
            })
            .child(div().when(shows, |text| text.opacity(0.)).child(self.text))
            .when(shows, |place| place.child(word))
    }
}

/// Shows the word now and takes it away in a moment.
fn say(state: &Entity<Said>, cx: &mut App) {
    state.update(cx, |said, cx| {
        said.clicks += 1;
        said.shows = true;
        cx.notify();
        let click = said.clicks;
        cx.spawn(async move |said, cx| {
            cx.background_executor().timer(SAID_FOR).await;
            // The text may be gone by now, and its state with it.
            let _gone = said.update(cx, |said, cx| {
                if said.clicks == click {
                    said.shows = false;
                    cx.notify();
                }
            });
        })
        .detach();
    });
}

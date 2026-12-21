//! Every panel of `moorline-ui-panels` on the fake core, for UI work and screenshots:
//!
//! ```sh
//! cargo run -p moorline-ui-panels --example gallery
//! cargo run -p moorline-ui-panels --example gallery -- --page docker --theme dark --lang ru
//! cargo run -p moorline-ui-panels --example gallery -- --tour
//! ```
//!
//! Left: the panels, and at the bottom of that column the light/dark theme and
//! English/Russian. The SFTP panel opens with the fake hosts `web-1` and `web-2` side by side:
//! drag files between them. `--page`, `--theme` and `--lang` choose what the window starts with
//! (pages: `host-editor`, `new-host`, `sftp`, `forwards`, `docker`, `snippets`, `import`,
//! `keys`); `--tour` shows every page in both themes, prints how often each was drawn and quits,
//! failing if a page never was.

#[path = "../../tests/support/fake_docker.rs"]
mod fake_docker;
mod options;
mod pages;
mod switches;
mod tour;

use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Div, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder as _, px, size,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Root, Sizable as _, Theme, h_flex, v_flex};
use moorline_api::core::Core;
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::Fixtures;
use options::Options;
use pages::{Page, open_page};
use std::collections::HashMap;
use switches::{language_button, theme_button};

/// Width of the page list on the left.
const NAV_WIDTH: f32 = 220.;

struct Gallery {
    core: Core,
    focus: FocusHandle,
    page: Page,
    view: AnyView,
    /// The last snippet pasted (the app would type it into a terminal).
    pasted: Option<String>,
    /// Frames drawn per page and theme (dark = `true`), for `--tour`.
    frames: HashMap<(Page, bool), usize>,
    _subscription: Option<Subscription>,
}

impl Gallery {
    fn new(core: Core, page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (view, subscription) = open_page(page, core.clone(), window, cx, Self::paste);
        Self {
            core,
            focus: cx.focus_handle(),
            page,
            view,
            pasted: None,
            frames: HashMap::new(),
            _subscription: subscription,
        }
    }

    fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let (view, subscription) = open_page(page, self.core.clone(), window, cx, Self::paste);
        self.view = view;
        self._subscription = subscription;
        self.page = page;
        cx.notify();
    }

    fn paste(&mut self, text: String, cx: &mut Context<Self>) {
        self.pasted = Some(text);
        cx.notify();
    }

    /// Frames drawn of `page` in the dark or the light theme.
    fn frames(&self, page: Page, dark: bool) -> usize {
        self.frames.get(&(page, dark)).copied().unwrap_or_default()
    }

    /// The page list, then the theme and language switches at the bottom.
    fn render_nav(&self, cx: &mut Context<Self>) -> Div {
        let pages = Page::ALL.iter().map(|page| {
            let page = *page;
            Button::new(SharedString::from(format!("page-{}", page.slug())))
                .small()
                .when(page == self.page, |b| b.primary())
                .when(page != self.page, |b| b.ghost())
                .label(page.title())
                .on_click(cx.listener(move |this, _, window, cx| this.open(page, window, cx)))
        });
        v_flex()
            .w(px(NAV_WIDTH))
            .h_full()
            .gap_1()
            .p_2()
            .border_r_1()
            .border_color(cx.theme().border)
            .children(pages)
            .child(div().flex_1())
            .child(theme_button(cx))
            .child(language_button(cx))
    }

    /// The panel, and under it what the snippets panel last pasted.
    fn render_page(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(div().flex_1().min_h_0().child(self.view.clone()))
            .when_some(self.pasted.clone(), |this, pasted| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Terminal ← {pasted}")),
                )
            })
    }
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.theme().is_dark();
        *self.frames.entry((self.page, dark)).or_default() += 1;
        h_flex()
            .id("gallery")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_nav(cx))
            .child(self.render_page(cx))
    }
}

fn open_window(core: Core, options: Options, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..WindowOptions::default()
    };
    let opened = cx.open_window(window_options, move |window, cx| {
        if let Some(mode) = options.theme {
            Theme::change(mode, Some(window), cx);
        }
        let gallery = cx.new(|cx| {
            let gallery = Gallery::new(core, options.page, window, cx);
            if options.tour {
                tour::start(window, cx);
            }
            gallery
        });
        cx.new(|cx| Root::new(gallery, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            eprintln!("gallery: cannot open a window: {error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = Options::from_args(std::env::args().skip(1))?;
    rust_i18n::set_locale(options.lang);
    // The core runs on tokio; the panels find this runtime through the entered handle.
    let tokio = tokio::runtime::Runtime::new()?;
    let _entered = tokio.enter();
    let fake = FakeCore::builder().build();
    fake_docker::seed(&fake, &Fixtures::demo().hosts)?;
    let core = fake.core.clone();
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            moorline_ui_panels::init(cx);
            open_window(core, options, cx);
            cx.activate(true);
        });
    drop(fake);
    if tour::failed() {
        return Err("the tour found a page that was never drawn".into());
    }
    Ok(())
}

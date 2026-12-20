//! Every panel of `moorline-ui-panels` on the fake core, for UI work and screenshots:
//!
//! ```sh
//! cargo run -p moorline-ui-panels --example gallery
//! ```
//!
//! Left: the panels. Top right: light/dark theme and English/Russian. The SFTP panel opens with
//! the fake hosts `web-1` and `web-2` side by side: drag files between them.

#[path = "../tests/support/fake_docker.rs"]
mod fake_docker;

use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder as _, px, size,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Root, Sizable as _, Theme, ThemeMode, h_flex, v_flex};
use moorline_api::core::Core;
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::{Fixtures, ids};
use moorline_ui_panels::{
    DockerPanel, ForwardsPanel, HostEditor, ImportWizard, KeyManager, SftpPanel, SnippetsEvent,
    SnippetsPanel,
};

/// Every panel, in the order of the list on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    HostEditor,
    NewHost,
    Sftp,
    Forwards,
    Docker,
    Snippets,
    Import,
    Keys,
}

impl Page {
    const ALL: [Page; 8] = [
        Page::HostEditor,
        Page::NewHost,
        Page::Sftp,
        Page::Forwards,
        Page::Docker,
        Page::Snippets,
        Page::Import,
        Page::Keys,
    ];

    fn title(self) -> &'static str {
        match self {
            Page::HostEditor => "Host editor (db-1)",
            Page::NewHost => "New host",
            Page::Sftp => "SFTP: web-1 ↔ web-2",
            Page::Forwards => "Forwards",
            Page::Docker => "Docker (web-1)",
            Page::Snippets => "Snippets (web-2)",
            Page::Import => "Import ~/.ssh/config",
            Page::Keys => "Keys",
        }
    }
}

struct Gallery {
    core: Core,
    focus: FocusHandle,
    page: Page,
    view: AnyView,
    /// The last snippet pasted (the app would type it into a terminal).
    pasted: Option<String>,
    _subscription: Option<Subscription>,
}

impl Gallery {
    fn new(core: Core, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let view = cx
            .new(|cx| SftpPanel::new(core.clone(), Some(ids::WEB_1), Some(ids::WEB_2), window, cx));
        Self {
            core,
            focus: cx.focus_handle(),
            page: Page::Sftp,
            view: view.into(),
            pasted: None,
            _subscription: None,
        }
    }

    fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        self._subscription = None;
        self.view = match page {
            Page::HostEditor => cx
                .new(|cx| HostEditor::new(core, Some(ids::DB_1), window, cx))
                .into(),
            Page::NewHost => cx.new(|cx| HostEditor::new(core, None, window, cx)).into(),
            Page::Sftp => cx
                .new(|cx| SftpPanel::new(core, Some(ids::WEB_1), Some(ids::WEB_2), window, cx))
                .into(),
            Page::Forwards => cx
                .new(|cx| ForwardsPanel::new(core, None, window, cx))
                .into(),
            Page::Docker => cx
                .new(|cx| DockerPanel::new(core, ids::WEB_1, window, cx))
                .into(),
            Page::Snippets => {
                let panel: Entity<SnippetsPanel> =
                    cx.new(|cx| SnippetsPanel::new(core, Some(ids::WEB_2), window, cx));
                self._subscription =
                    Some(cx.subscribe(&panel, |this, _, event: &SnippetsEvent, cx| {
                        let SnippetsEvent::Paste { text, run } = event;
                        this.pasted = Some(if *run {
                            format!("{text} [Enter]")
                        } else {
                            text.clone()
                        });
                        cx.notify();
                    }));
                panel.into()
            }
            Page::Import => cx.new(|cx| ImportWizard::new(core, window, cx)).into(),
            Page::Keys => cx.new(|cx| KeyManager::new(core, window, cx)).into(),
        };
        self.page = page;
        cx.notify();
    }
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.theme().is_dark();
        let nav = Page::ALL.iter().map(|page| {
            let page = *page;
            Button::new(SharedString::from(format!("page-{page:?}")))
                .small()
                .when(page == self.page, |b| b.primary())
                .when(page != self.page, |b| b.ghost())
                .label(page.title())
                .on_click(cx.listener(move |this, _, window, cx| this.open(page, window, cx)))
        });
        h_flex()
            .id("gallery")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                v_flex()
                    .w(px(220.))
                    .h_full()
                    .gap_1()
                    .p_2()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .children(nav)
                    .child(div().flex_1())
                    .child(
                        Button::new("theme")
                            .small()
                            .label(if dark { "Light theme" } else { "Dark theme" })
                            .on_click(|_, window, cx| {
                                let mode = if cx.theme().is_dark() {
                                    ThemeMode::Light
                                } else {
                                    ThemeMode::Dark
                                };
                                Theme::change(mode, Some(window), cx);
                            }),
                    )
                    .child(
                        Button::new("language")
                            .small()
                            .label(if rust_i18n::locale().to_string() == "ru" {
                                "English"
                            } else {
                                "Русский"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                let next = if rust_i18n::locale().to_string() == "ru" {
                                    "en"
                                } else {
                                    "ru"
                                };
                                rust_i18n::set_locale(next);
                                let page = this.page;
                                this.open(page, window, cx);
                            })),
                    ),
            )
            .child(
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
                    }),
            )
    }
}

fn open_window(core: Core, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        let gallery = cx.new(|cx| Gallery::new(core, window, cx));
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
            open_window(core, cx);
            cx.activate(true);
        });
    drop(fake);
    Ok(())
}

//! Window setup shared by the examples: a tokio runtime for the backends, gpui-component, the
//! terminal key bindings, theme and language from the command line.

pub mod demo_shell;

use gpui::{
    App, AppContext, Bounds, Focusable, TaskExt as _, WindowBounds, WindowOptions, px, size,
};
use gpui_component::{Root, Theme, ThemeMode};
use moorline_api::core::Core;
use moorline_ui_term::{TerminalEvent, TerminalSource, TerminalView};

/// Command-line switches every example understands.
pub struct Options {
    pub dark: bool,
    pub russian: bool,
}

impl Options {
    pub fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        Self {
            dark: has("--dark"),
            russian: has("--ru"),
        }
    }
}

/// The value after `flag`, if given.
pub fn arg_value(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

/// Opens one window with a terminal for `source` and runs until it is closed.
pub fn run(core: Core, source: TerminalSource, options: Options) -> std::io::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    // Backends spawn tokio tasks: the view starts them from the UI thread.
    let _runtime = runtime.enter();
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        moorline_ui_term::init(cx);
        rust_i18n::set_locale(if options.russian { "ru" } else { "en" });
        let mode = if options.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, None, cx);
        let bounds = Bounds::centered(None, size(px(980.), px(620.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            move |window, cx| {
                let terminal = cx.new(|cx| TerminalView::new(core, source, window, cx));
                cx.subscribe(&terminal, |_, event: &TerminalEvent, _| {
                    eprintln!("terminal event: {event:?}");
                })
                .detach();
                window.focus(&terminal.focus_handle(cx), cx);
                cx.new(|cx| Root::new(terminal, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

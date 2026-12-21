//! The model hears the theme's colours before any output and again when the theme changes
//! (TERM-2).

use super::*;
use gpui_component::{ActiveTheme, Theme, ThemeMode};
use moorline_api::term::{
    CommandZone, Cursor, Damage, GridPoint, ImagePlacement, Key, Line, Modifiers as TermModifiers,
    MouseAction, MouseButton as TermMouseButton, MouseReporting, Outbound, SearchMatch,
    SelectionMode, TermEvent, TermSize, TerminalFactory, TerminalModel,
};
use std::sync::Mutex;

/// Everything fed to the models it creates, in order.
#[derive(Clone, Default)]
struct RecordingTerminals {
    fed: Arc<Mutex<Vec<u8>>>,
}

impl RecordingTerminals {
    fn fed(&self) -> String {
        String::from_utf8_lossy(&self.fed.lock().unwrap()).into_owned()
    }
}

impl TerminalFactory for RecordingTerminals {
    fn create(&self, size: TermSize, scrollback_lines: usize) -> Box<dyn TerminalModel> {
        Box::new(Recording {
            inner: FakeTerminalFactory::blank().create(size, scrollback_lines),
            fed: self.fed.clone(),
        })
    }
}

/// A blank fake terminal that records what it is fed.
struct Recording {
    inner: Box<dyn TerminalModel>,
    fed: Arc<Mutex<Vec<u8>>>,
}

impl TerminalModel for Recording {
    fn advance(&mut self, bytes: &[u8]) -> Outbound {
        self.fed.lock().unwrap().extend_from_slice(bytes);
        self.inner.advance(bytes)
    }
    fn resize(&mut self, size: TermSize) {
        self.inner.resize(size);
    }
    fn size(&self) -> TermSize {
        self.inner.size()
    }
    fn visible_lines(&self) -> Vec<Line> {
        self.inner.visible_lines()
    }
    fn images(&self) -> Vec<ImagePlacement> {
        self.inner.images()
    }
    fn cursor(&self) -> Cursor {
        self.inner.cursor()
    }
    fn take_damage(&mut self) -> Damage {
        self.inner.take_damage()
    }
    fn take_events(&mut self) -> Vec<TermEvent> {
        self.inner.take_events()
    }
    fn title(&self) -> String {
        self.inner.title()
    }
    fn is_alt_screen(&self) -> bool {
        self.inner.is_alt_screen()
    }
    fn encode_key(&self, key: &Key, mods: TermModifiers) -> Outbound {
        self.inner.encode_key(key, mods)
    }
    fn encode_paste(&self, text: &str) -> Outbound {
        self.inner.encode_paste(text)
    }
    fn encode_mouse(
        &self,
        button: TermMouseButton,
        action: MouseAction,
        at: GridPoint,
        mods: TermModifiers,
    ) -> Option<Outbound> {
        self.inner.encode_mouse(button, action, at, mods)
    }
    fn mouse_reporting(&self) -> MouseReporting {
        self.inner.mouse_reporting()
    }
    fn encode_focus(&self, focused: bool) -> Option<Outbound> {
        self.inner.encode_focus(focused)
    }
    fn scrollback_len(&self) -> usize {
        self.inner.scrollback_len()
    }
    fn scroll_offset(&self) -> usize {
        self.inner.scroll_offset()
    }
    fn scroll_to(&mut self, offset: usize) {
        self.inner.scroll_to(offset);
    }
    fn select(&mut self, from: GridPoint, to: GridPoint, mode: SelectionMode) {
        self.inner.select(from, to, mode);
    }
    fn clear_selection(&mut self) {
        self.inner.clear_selection();
    }
    fn selection_text(&self) -> Option<String> {
        self.inner.selection_text()
    }
    fn selection_range(&self) -> Option<(GridPoint, GridPoint)> {
        self.inner.selection_range()
    }
    fn search(&self, pattern: &str, regex: bool, case_sensitive: bool) -> Vec<SearchMatch> {
        self.inner.search(pattern, regex, case_sensitive)
    }
    fn hyperlink_at(&self, at: GridPoint) -> Option<Arc<str>> {
        self.inner.hyperlink_at(at)
    }
    fn command_zones(&self) -> Vec<CommandZone> {
        self.inner.command_zones()
    }
    fn text_in_rows(&self, from: i64, to: i64) -> String {
        self.inner.text_in_rows(from, to)
    }
}

/// `rgb:rrrr/gggg/bbbb` of the theme's background.
fn background_of(cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        let colour = gpui::Rgba::from(cx.theme().background);
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (r, g, b) = (byte(colour.r), byte(colour.g), byte(colour.b));
        format!("\x1b]11;rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\")
    })
}

#[gpui::test]
fn the_model_hears_the_theme_colours_first_and_on_every_change(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let terminals = RecordingTerminals::default();
    let core = Core {
        terminals: Arc::new(terminals.clone()),
        ..probe_core(&shells)
    };
    let (view, cx) = open(cx, core, TerminalSource::local());
    wait_running(&view, cx);
    let first = background_of(cx);
    assert!(
        terminals.fed().starts_with("\x1b]10;"),
        "{:?}",
        terminals.fed()
    );
    assert!(terminals.fed().contains(&first));

    let dark = cx.update(|_, cx| cx.theme().is_dark());
    let mode = if dark {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    cx.update(|window, cx| Theme::change(mode, Some(window), cx));
    view.update(cx, |_, cx| cx.notify());
    settle(cx);
    let second = background_of(cx);
    assert_ne!(first, second);
    assert!(terminals.fed().contains(&second));

    let told = terminals.fed().len();
    view.update(cx, |_, cx| cx.notify());
    settle(cx);
    assert_eq!(terminals.fed().len(), told, "the same theme is told once");
}

use super::{FontChoice, monospace_first};
use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::select::{SearchableVec, SelectEvent, SelectState};
use moorline_ui_panels::look::select_field;
use rust_i18n::t;
use std::rc::Rc;

const WIDTH: f32 = 260.;

type Fonts = SearchableVec<FontChoice>;
type OnPick = Rc<dyn Fn(Option<String>, &mut App)>;

/// Which fonts a field offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    /// Any font, and the system's own one.
    Interface,
    /// Monospace fonts first.
    Terminal,
}

/// Choosing an installed font from a list where each one is written in itself.
pub struct FontField {
    kind: FontKind,
    select: Entity<SelectState<Fonts>>,
    installed: Vec<String>,
    /// The font the settings name; empty for the system's.
    family: SharedString,
    on_pick: OnPick,
    _listing: Task<()>,
    _subscription: Subscription,
}

impl FontField {
    /// A list of the fonts of this computer; `on_pick` gets the name, `None` for the system's.
    pub fn new(
        kind: FontKind,
        on_pick: impl Fn(Option<String>, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let subscription = cx.subscribe(&select, |this, _, event: &SelectEvent<Fonts>, cx| {
            let SelectEvent::Confirm(Some(family)) = event else {
                return;
            };
            this.family = family.clone();
            let family = Some(family.to_string()).filter(|family| !family.is_empty());
            (this.on_pick)(family, cx);
        });
        // Listing takes a third of a second on some desktops.
        let fonts = cx.text_system().clone();
        let names = cx.background_spawn(async move { fonts.all_font_names() });
        let listing = cx.spawn_in(window, async move |this, cx| {
            let names = names.await;
            let _closed = this.update_in(cx, |this, window, cx| {
                this.installed = match this.kind {
                    FontKind::Interface => names,
                    FontKind::Terminal => monospace_first(names),
                };
                this.fill(window, cx);
            });
        });
        Self {
            kind,
            select,
            installed: Vec::new(),
            family: SharedString::default(),
            on_pick: Rc::new(on_pick),
            _listing: listing,
            _subscription: subscription,
        }
    }

    /// Shows the font the settings name.
    pub fn show(&mut self, family: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.family.as_ref() != family || self.select.read(cx).selected_value().is_none() {
            self.family = SharedString::from(family.to_owned());
            self.fill(window, cx);
        }
    }

    /// Puts the installed fonts into the list, and the chosen one even if it is not installed.
    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let system = (self.kind == FontKind::Interface)
            .then(|| FontChoice::system(t!("settings.ui_font_system").into_owned()));
        let missing = !self.family.is_empty()
            && !(self.installed.iter()).any(|name| name.as_str() == self.family.as_ref());
        let missing = missing.then(|| FontChoice::named(self.family.clone()));
        let installed = self.installed.iter().cloned().map(FontChoice::named);
        let fonts: Vec<FontChoice> = system.into_iter().chain(missing).chain(installed).collect();
        let family = self.family.clone();
        self.select.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(fonts), window, cx);
            select.set_selected_value(&family, window, cx);
        });
    }
}

impl Render for FontField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(WIDTH)).child(
            select_field(&self.select).search_placeholder(t!("settings.find_font").into_owned()),
        )
    }
}

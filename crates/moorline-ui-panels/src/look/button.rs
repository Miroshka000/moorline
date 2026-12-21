use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, InteractiveElement, Interactivity, IntoElement,
    SharedString, Stateful, StyleRefinement, Styled, Window, div,
};
use gpui_component::button::{ButtonVariant, ButtonVariants};
use gpui_component::menu::DropdownMenu;
use gpui_component::{Disableable, Icon, Selectable};
use std::rc::Rc;

pub(super) type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The button of every page: words, an icon or both on a soft [`Plate`]. It is quiet until it is
/// made `primary()`, `danger()` or `ghost()`; with a menu it is a `dropdown_menu()`.
#[derive(IntoElement)]
pub struct SoftButton {
    pub(super) id: ElementId,
    pub(super) base: Stateful<Div>,
    pub(super) label: Option<SharedString>,
    pub(super) icon: Option<Icon>,
    pub(super) variant: ButtonVariant,
    pub(super) outline: bool,
    pub(super) small: bool,
    pub(super) caret: bool,
    pub(super) disabled: bool,
    pub(super) selected: bool,
    pub(super) loading: bool,
    pub(super) tooltip: Option<SharedString>,
    pub(super) focus: Option<FocusHandle>,
    pub(super) tab_stop: bool,
    pub(super) on_click: Option<OnClick>,
}

impl SoftButton {
    fn new(id: ElementId) -> Self {
        Self {
            base: div().id(id.clone()),
            id,
            label: None,
            icon: None,
            variant: ButtonVariant::Secondary,
            outline: false,
            small: false,
            caret: false,
            disabled: false,
            selected: false,
            loading: false,
            tooltip: None,
            focus: None,
            tab_stop: true,
            on_click: None,
        }
    }

    /// A button with words on it.
    pub fn text(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id.into()).label(label)
    }

    /// A quiet button that is only an icon; `name` is its tooltip and what a screen reader says.
    pub fn icon_only(
        id: impl Into<ElementId>,
        icon: impl Into<Icon>,
        name: impl Into<SharedString>,
    ) -> Self {
        Self::new(id.into()).icon(icon).ghost().tooltip(name)
    }

    /// The words on it.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The icon before the words.
    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// What it does, in words, for who rests the pointer on it.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// Tinted glass instead of a full color, for an answer that should be thought over.
    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    /// For a place inside a line of text.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// An arrow down after the words: it opens a list.
    pub fn dropdown_caret(mut self) -> Self {
        self.caret = true;
        self
    }

    /// Busy with what it was pressed for: it turns a wheel and takes no presses.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The keyboard's place on it, for who moves the keyboard there.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Whether Tab stops here.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.tab_stop = stop;
        self
    }

    /// What it does.
    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(on_click));
        self
    }
}

impl ButtonVariants for SoftButton {
    fn with_variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }
}

impl Disableable for SoftButton {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A selected button stays warm: its menu is open, or what it switches is on.
impl Selectable for SoftButton {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl Styled for SoftButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for SoftButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl DropdownMenu for SoftButton {}

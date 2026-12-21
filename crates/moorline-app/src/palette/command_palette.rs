use super::{PaletteGroup, PaletteRow, PaletteScope, palette_entries};
use crate::hosts::HostDirectory;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement, Render, Styled, Window, div, px, relative,
};
use gpui_component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_component::{ActiveTheme as _, Sizable as _, v_flex};
use rust_i18n::t;

/// Width of the palette and of quick connect over the workspace.
const PALETTE_WIDTH: f32 = 600.;
const CONNECT_WIDTH: f32 = 520.;
/// Tallest list of the overlay before it scrolls.
const LIST_MAX_HEIGHT: f32 = 420.;

/// The palette closed without running anything (Escape on an empty query).
#[derive(Debug, Clone)]
pub struct PaletteDismissed;

/// One search over hosts, workspace actions and snippets (Ctrl/Cmd+K), or over the hosts alone
/// (quick connect, and the page shown while no tab is open). Each entry dispatches an action, so
/// the workspace runs it exactly as if its shortcut was pressed.
pub struct CommandPalette {
    state: Entity<CommandState>,
    directory: Entity<HostDirectory>,
    scope: PaletteScope,
}

impl EventEmitter<PaletteDismissed> for CommandPalette {}

impl Focusable for CommandPalette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

impl CommandPalette {
    /// The palette over `directory`, listing `scope`.
    pub fn new(
        directory: Entity<HostDirectory>,
        scope: PaletteScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            directory,
            scope,
        }
    }

    /// What the palette lists.
    pub fn scope(&self) -> PaletteScope {
        self.scope
    }

    fn groups(&self, cx: &App) -> Vec<CommandGroup> {
        let directory = self.directory.read(cx);
        let mut grouped: Vec<(PaletteGroup, Vec<CommandItem>)> = Vec::new();
        for entry in palette_entries(directory.hosts(), directory.snippets(), self.scope) {
            let row = PaletteRow::of(&entry, directory, cx);
            let item = CommandItem::new()
                .label(entry.label)
                .keywords(entry.keywords)
                .action(entry.action)
                .child(move |_, cx| row.render(cx));
            match grouped.last_mut() {
                Some((group, items)) if *group == entry.group => items.push(item),
                _ => grouped.push((entry.group, vec![item])),
            }
        }
        // A list of nothing but hosts does not need to be called "Hosts".
        let titled = self.scope == PaletteScope::Everything;
        grouped
            .into_iter()
            .map(|(group, items)| {
                let list = CommandGroup::new().items(items);
                if titled {
                    list.label(group.title())
                } else {
                    list
                }
            })
            .collect()
    }

    fn command(&self, cx: &mut Context<Self>) -> Command {
        let placeholder = match self.scope {
            PaletteScope::Everything => t!("palette.placeholder"),
            PaletteScope::Hosts | PaletteScope::Start => t!("palette.hosts_placeholder"),
        };
        let (cancelled, confirmed) = (cx.weak_entity(), cx.weak_entity());
        self.groups(cx)
            .into_iter()
            .fold(Command::new(&self.state), Command::group)
            .placeholder(placeholder.into_owned())
            .large()
            .bordered(false)
            .on_cancel(move |_, cx| {
                let _gone = cancelled.update(cx, |_, cx| cx.emit(PaletteDismissed));
            })
            // Every entry closes the palette once its action ran (some actions do not close it).
            .on_confirm(move |_, _, cx| {
                let _gone = confirmed.update(cx, |_, cx| cx.emit(PaletteDismissed));
            })
            .empty(|_, _, cx| {
                div()
                    .p_3()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("palette.nothing").into_owned())
            })
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let command = self.command(cx);
        let theme = cx.theme();
        let frame = v_flex().overflow_hidden();
        if self.scope == PaletteScope::Start {
            // A page of its own: no frame, and as tall as the page lets it be.
            return frame
                .debug_selector(|| "start-hosts".to_owned())
                .size_full()
                .child(command.bg(theme.background).max_h(relative(1.)));
        }
        let width = match self.scope {
            PaletteScope::Hosts => CONNECT_WIDTH,
            _ => PALETTE_WIDTH,
        };
        frame
            .w(px(width))
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.input)
            .rounded(theme.radius_lg)
            .child(command.max_h(px(LIST_MAX_HEIGHT)))
    }
}

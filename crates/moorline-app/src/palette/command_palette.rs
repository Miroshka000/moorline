use super::{PaletteGroup, PaletteScope, palette_entries};
use crate::hosts::HostDirectory;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, Styled, Window, div, px,
};
use gpui_component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_component::{ActiveTheme as _, v_flex};
use rust_i18n::t;

/// Width of the palette overlay.
const PALETTE_WIDTH: f32 = 560.;

/// The palette closed without running anything (Escape on an empty query).
#[derive(Debug, Clone)]
pub struct PaletteDismissed;

/// Ctrl/Cmd+K: one search over hosts, workspace actions and snippets. Each entry dispatches an
/// action, so the workspace runs it exactly as if its shortcut was pressed.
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
            let item = CommandItem::new()
                .label(entry.label)
                .keywords(entry.keywords)
                .action(entry.action);
            match grouped.last_mut() {
                Some((group, items)) if *group == entry.group => items.push(item),
                _ => grouped.push((entry.group, vec![item])),
            }
        }
        grouped
            .into_iter()
            .map(|(group, items)| CommandGroup::new().label(group.title()).items(items))
            .collect()
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let placeholder = match self.scope {
            PaletteScope::Everything => t!("palette.placeholder"),
            PaletteScope::Hosts => t!("palette.hosts_placeholder"),
        };
        let (cancelled, confirmed) = (cx.weak_entity(), cx.weak_entity());
        let command = self
            .groups(cx)
            .into_iter()
            .fold(Command::new(&self.state), Command::group)
            .placeholder(placeholder.into_owned())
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
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("palette.nothing").into_owned())
            });
        let theme = cx.theme();
        v_flex()
            .w(px(PALETTE_WIDTH))
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .overflow_hidden()
            .child(command)
    }
}

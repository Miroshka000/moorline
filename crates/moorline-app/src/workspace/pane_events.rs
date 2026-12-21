use super::{Page, PageKind, PaneContent, Workspace};
use crate::confirm::show_error;
use crate::layout::PaneId;
use crate::sections::Section;
use crate::services::Services;
use crate::terminal::upload_dropped;
use gpui::{Context, Entity, Subscription, Window};
use moorline_api::term::{Key, Modifiers};
use moorline_ui_panels::{
    HostEditor, HostEditorEvent, ImportEvent, ImportWizard, KeyManager, SnippetsEvent,
    SnippetsPanel,
};
use moorline_ui_term::{DropTarget, ShellState, TerminalEvent, TerminalSource, TerminalView};
use rust_i18n::t;
use std::path::PathBuf;

impl Workspace {
    /// Listens to what the pane's view tells the app, for as long as the pane lives.
    pub(super) fn watch_pane(
        &mut self,
        pane: PaneId,
        content: &PaneContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription = match content {
            PaneContent::Terminal(terminal) => {
                Some(cx.subscribe_in(terminal, window, Self::on_terminal_event))
            }
            PaneContent::Settings(_) => None,
            PaneContent::Page(page) => self.watch_page(page, window, cx),
        };
        if let Some(subscription) = subscription {
            self.pane_subscriptions.insert(pane, subscription);
        }
    }

    fn watch_page(
        &mut self,
        page: &Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Subscription> {
        match page.kind {
            PageKind::Section(Section::Snippets) => page
                .downcast::<SnippetsPanel>()
                .map(|panel| cx.subscribe_in(&panel, window, Self::on_snippets_event)),
            PageKind::HostEditor(_) => page
                .downcast::<HostEditor>()
                .map(|editor| cx.subscribe_in(&editor, window, Self::on_host_editor_event)),
            PageKind::Import => page
                .downcast::<ImportWizard>()
                .map(|wizard| cx.subscribe_in(&wizard, window, Self::on_import_event)),
            PageKind::Section(Section::Keys) => page
                .downcast::<KeyManager>()
                .map(|keys| cx.subscribe_in(&keys, window, Self::on_keys_event)),
            PageKind::Section(_) => None,
        }
    }

    fn on_terminal_event(
        &mut self,
        terminal: &Entity<TerminalView>,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TerminalEvent::StateChanged(state) => {
                if *state == ShellState::Running {
                    let now = cx.background_executor().now();
                    self.moored.insert(terminal.entity_id(), now);
                }
                cx.notify();
            }
            TerminalEvent::TitleChanged(_) => cx.notify(),
            TerminalEvent::WorkingDirectoryChanged(folder) => {
                self.follow_folder(terminal, folder, window, cx);
            }
            TerminalEvent::FilesDropped {
                paths,
                target: DropTarget::Remote { session, cwd },
            } => self.upload(terminal, *session, cwd.clone(), paths.clone(), cx),
            TerminalEvent::FilesDropped {
                target: DropTarget::Local { .. },
                ..
            }
            | TerminalEvent::Bell
            | TerminalEvent::Notified { .. }
            | TerminalEvent::CommandFinished { .. } => {}
        }
    }

    /// The right panel's SFTP follows the folder of the terminal that has the keyboard.
    fn follow_folder(
        &mut self,
        terminal: &Entity<TerminalView>,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self.focused_content().and_then(PaneContent::terminal) == Some(terminal);
        let TerminalSource::Host(host) = *terminal.read(cx).source() else {
            return;
        };
        if let Some(sftp) = self.panel.sftp_of(host).filter(|_| focused).cloned() {
            sftp.update(cx, |sftp, cx| {
                sftp.follow_remote_folder(host, folder, window, cx)
            });
        }
    }

    /// Files dropped on a remote terminal go to its folder through the transfer engine.
    fn upload(
        &mut self,
        terminal: &Entity<TerminalView>,
        session: moorline_api::ids::SessionId,
        cwd: Option<String>,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let TerminalSource::Host(host) = *terminal.read(cx).source() else {
            return;
        };
        let core = Services::core(cx);
        let started = Services::call(cx, upload_dropped(core, host, session, cwd, paths));
        cx.spawn(async move |_, cx| {
            if let Err(error) = started.await {
                let message = t!("workspace.upload_failed", error = error).into_owned();
                cx.update(|cx| show_error(message, cx));
            }
        })
        .detach();
    }

    fn on_snippets_event(
        &mut self,
        _: &Entity<SnippetsPanel>,
        event: &SnippetsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SnippetsEvent::Paste { text, run } = event;
        self.paste_snippet(text, *run, window, cx);
    }

    /// Types a snippet into the focused terminal, or the last one that had the keyboard, and
    /// shows that terminal; Enter after it when `run`.
    pub(super) fn paste_snippet(
        &mut self,
        text: &str,
        run: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self
            .focused_content()
            .and_then(PaneContent::terminal)
            .cloned()
            .or_else(|| self.last_terminal.as_ref().and_then(|weak| weak.upgrade()));
        let Some(terminal) = target else {
            show_error(t!("workspace.snippet_needs_terminal").into_owned(), cx);
            return;
        };
        terminal.update(cx, |view, cx| {
            view.send_text(text, cx);
            if run {
                view.press_key(&Key::Enter, Modifiers::default(), cx);
            }
        });
        self.reveal_terminal(&terminal, window, cx);
    }

    /// Selects the tab and the pane that hold `terminal` and gives it the keyboard.
    fn reveal_terminal(
        &mut self,
        terminal: &Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.position(|tab| tab.holds(terminal)) else {
            return;
        };
        self.tabs.select(index);
        if let Some(tab) = self.tabs.active_mut() {
            let pane = tab
                .panes
                .iter()
                .find(|(_, content)| content.terminal() == Some(terminal))
                .map(|(pane, _)| *pane);
            if let Some(pane) = pane {
                tab.grid.focus(pane);
            }
        }
        self.focus_active(window, cx);
    }

    fn on_host_editor_event(
        &mut self,
        editor: &Entity<HostEditor>,
        event: &HostEditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            HostEditorEvent::Saved(_) | HostEditorEvent::Deleted(_) | HostEditorEvent::Closed => {
                self.close_page_view(editor.entity_id(), window, cx);
            }
        }
    }

    fn on_import_event(
        &mut self,
        wizard: &Entity<ImportWizard>,
        event: &ImportEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ImportEvent::Closed => self.close_page_view(wizard.entity_id(), window, cx),
            ImportEvent::Imported { .. } => {}
        }
    }
}

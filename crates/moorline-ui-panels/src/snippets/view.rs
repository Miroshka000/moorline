//! The snippets panel: find a snippet, fill in its variables, paste or run it; edit and pin.

use super::template::FillError;
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, RunSnippet, Save, SelectNext,
    SelectPrevious,
};
use crate::common::{BusEvent, CoreRuntime, Notice, listen, step_cursor};
use gpui::{
    AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    Stateful, Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::{HostId, SnippetId};
use moorline_api::model::{Host, Snippet};
use rust_i18n::t;

/// What the snippets panel asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnippetsEvent {
    /// Type `text` into the active terminal; `run` = press Enter after it.
    Paste {
        /// The snippet with its variables filled in; never a control character in a value.
        text: String,
        /// Run it (Enter) right away.
        run: bool,
    },
}

/// The inline editor of one snippet.
pub(super) struct SnippetEditor {
    /// A new snippet gets its id when the editor opens, so saving twice saves it once.
    pub id: SnippetId,
    pub name: Entity<InputState>,
    pub description: Entity<InputState>,
    pub tags: Entity<InputState>,
    pub body: Entity<TextareaState>,
}

/// Snippets from the vault. Opened for a host, the host's pinned snippets come first and can be
/// pinned or unpinned there.
pub struct SnippetsPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    pub(super) host: Option<Host>,
    host_id: Option<HostId>,
    pub(super) snippets: Vec<Snippet>,
    /// Indices into `snippets` that match the search, pinned first.
    pub(super) visible: Vec<usize>,
    pub(super) cursor: Option<usize>,
    pub(super) search: Entity<InputState>,
    /// One input per variable of the selected snippet.
    pub(super) variables: Vec<(String, Entity<InputState>)>,
    pub(super) editor: Option<SnippetEditor>,
    /// The snippet waiting for "delete for good?".
    pub(super) confirm_delete: Option<SnippetId>,
    pub(super) notice: Option<Notice>,
    _subscriptions: Vec<Subscription>,
    _bus: Task<()>,
}

impl EventEmitter<SnippetsEvent> for SnippetsPanel {}

impl SnippetsPanel {
    /// Every snippet; for a host, its pinned ones first and pinning on.
    pub fn new(
        core: Core,
        host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("snippets.search").into_owned()));
        let subscriptions = vec![cx.subscribe_in(
            &search,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.filter(window, cx);
                }
            },
        )];
        let bus = listen(
            &core,
            window,
            cx,
            |this: &mut Self, event, window, cx| match event {
                BusEvent::Core(CoreEvent::HostsChanged | CoreEvent::VaultUnlocked)
                | BusEvent::Resync => this.reload(window, cx),
                BusEvent::Core(_) => {}
            },
        );
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            host: None,
            host_id: host,
            snippets: Vec::new(),
            visible: Vec::new(),
            cursor: None,
            search,
            variables: Vec::new(),
            editor: None,
            confirm_delete: None,
            notice: None,
            _subscriptions: subscriptions,
            _bus: bus,
        };
        panel.reload(window, cx);
        panel
    }

    pub(super) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (store, host) = (self.core.hosts.clone(), self.host_id);
        self.runtime.run_in(
            window,
            cx,
            async move {
                let host = match host {
                    Some(id) => Some(store.host(id).await?),
                    None => None,
                };
                Ok((store.snippets().await?, host))
            },
            |this, result: KResult<(Vec<Snippet>, Option<Host>)>, window, cx| {
                match result {
                    Ok((snippets, host)) => {
                        this.snippets = snippets;
                        this.host = host;
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                this.filter(window, cx);
            },
        );
    }

    fn pinned(&self) -> &[SnippetId] {
        self.host
            .as_ref()
            .map_or(&[], |host| host.pinned_snippets.as_slice())
    }

    pub(super) fn is_pinned(&self, id: SnippetId) -> bool {
        self.pinned().contains(&id)
    }

    /// Applies the search text, keeping the selected snippet selected if it still matches.
    fn filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected().map(|snippet| snippet.id);
        let query = self.search.read(cx).value().trim().to_lowercase();
        let mut visible: Vec<usize> = (0..self.snippets.len())
            .filter(|index| matches_query(&self.snippets[*index], &query))
            .collect();
        visible.sort_by_key(|index| {
            let snippet = &self.snippets[*index];
            (!self.is_pinned(snippet.id), snippet.name.to_lowercase())
        });
        self.visible = visible;
        self.confirm_delete = None;
        self.cursor = selected
            .and_then(|id| self.visible.iter().position(|i| self.snippets[*i].id == id))
            .or_else(|| (!self.visible.is_empty()).then_some(0));
        self.rebuild_variables(window, cx);
        cx.notify();
    }

    pub(super) fn selected(&self) -> Option<&Snippet> {
        self.cursor
            .and_then(|cursor| self.visible.get(cursor))
            .and_then(|index| self.snippets.get(*index))
    }

    pub(super) fn select(&mut self, cursor: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor = Some(cursor);
        self.confirm_delete = None;
        self.rebuild_variables(window, cx);
        cx.notify();
    }

    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = step_cursor(self.cursor, delta, self.visible.len()) {
            self.select(next, window, cx);
        }
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &NewItem, window, cx| this.open_editor(None, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save_editor(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_editor(window, cx)))
            .on_action(cx.listener(|this, _: &Refresh, window, cx| this.reload(window, cx)))
    }

    pub(super) fn wire_list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(
                cx.listener(|this, _: &SelectPrevious, window, cx| this.step(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.paste(false, cx)))
            .on_action(cx.listener(|this, _: &RunSnippet, _, cx| this.paste(true, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.confirm_delete = this.selected().map(|snippet| snippet.id);
                cx.notify();
            }))
    }
}

fn matches_query(snippet: &Snippet, query: &str) -> bool {
    query.is_empty()
        || snippet.name.to_lowercase().contains(query)
        || snippet.description.to_lowercase().contains(query)
        || snippet.body.to_lowercase().contains(query)
        || snippet
            .tags
            .iter()
            .any(|tag| tag.to_lowercase().contains(query))
}

pub(super) fn fill_error_text(error: &FillError) -> String {
    match error {
        FillError::Missing(name) => t!("snippets.missing_value", name = name).into_owned(),
        FillError::ControlCharacter(name) => {
            t!("snippets.control_character", name = name).into_owned()
        }
    }
}

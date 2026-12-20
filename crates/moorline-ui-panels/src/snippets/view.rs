//! The snippets panel: find a snippet, fill in its variables, paste or run it; edit and pin.

use super::template::{self, FillError};
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, RunSnippet, Save, SelectNext,
    SelectPrevious,
};
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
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
use std::collections::BTreeMap;

/// What the snippets panel asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnippetsEvent {
    /// Type `text` into the active terminal; `run` = press Enter after it.
    Paste { text: String, run: bool },
}

/// The inline editor of one snippet.
pub(super) struct SnippetEditor {
    pub id: Option<SnippetId>,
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
    pub(super) confirm_delete: bool,
    pub(super) notice: Option<Notice>,
    _subscriptions: Vec<Subscription>,
    _bus: Task<()>,
}

impl EventEmitter<SnippetsEvent> for SnippetsPanel {}

impl SnippetsPanel {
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
            confirm_delete: false,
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
        self.confirm_delete = false;
        self.rebuild_variables(window, cx);
        cx.notify();
    }

    /// One input per variable; values typed for a name survive switching snippets.
    fn rebuild_variables(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names = self
            .selected()
            .map(|s| template::variables(&s.body))
            .unwrap_or_default();
        let mut old: BTreeMap<String, Entity<InputState>> = self.variables.drain(..).collect();
        self.variables = names
            .into_iter()
            .map(|name| {
                let input = old.remove(&name).unwrap_or_else(|| {
                    cx.new(|cx| InputState::new(window, cx).placeholder(name.clone()))
                });
                (name, input)
            })
            .collect();
    }

    /// The body with the variables filled in.
    pub(super) fn filled(&self, cx: &Context<Self>) -> Option<Result<String, FillError>> {
        let snippet = self.selected()?;
        let values: BTreeMap<String, String> = self
            .variables
            .iter()
            .map(|(name, input)| (name.clone(), input.read(cx).value().to_string()))
            .collect();
        Some(template::fill(&snippet.body, &values))
    }

    /// Pastes the filled snippet (and presses Enter when `run`).
    pub(super) fn paste(&mut self, run: bool, cx: &mut Context<Self>) {
        match self.filled(cx) {
            Some(Ok(text)) => {
                self.notice = None;
                cx.emit(SnippetsEvent::Paste { text, run });
            }
            Some(Err(error)) => self.notice = Some(Notice::error_text(fill_error_text(&error))),
            None => {}
        }
        cx.notify();
    }

    pub(super) fn toggle_pin(
        &mut self,
        id: SnippetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut host) = self.host.clone() else {
            return;
        };
        if let Some(position) = host.pinned_snippets.iter().position(|pinned| *pinned == id) {
            host.pinned_snippets.remove(position);
        } else {
            host.pinned_snippets.push(id);
        }
        let store = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { store.upsert_host(host).await },
            |this, result, window, cx| {
                if let Err(error) = result {
                    this.notice = Some(Notice::error(&error));
                }
                this.reload(window, cx);
            },
        );
    }

    pub(super) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected().map(|s| s.id) else {
            return;
        };
        self.confirm_delete = false;
        let store = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { store.delete_snippet(id).await },
            |this, result, window, cx| {
                if let Err(error) = result {
                    this.notice = Some(Notice::error(&error));
                }
                this.reload(window, cx);
            },
        );
    }

    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.visible.len();
        if len > 0 {
            let next = match self.cursor {
                None => 0,
                Some(current) => current.saturating_add_signed(delta).min(len - 1),
            };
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
                this.confirm_delete = this.selected().is_some();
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

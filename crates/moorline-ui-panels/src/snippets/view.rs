//! The snippets panel: find a snippet, fill in its variables, paste or run it; edit and pin.

use super::search::search_box;
use super::template::FillError;
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Subscription, Task, Window};
use gpui_component::input::{InputState, TextareaState};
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
    pub(super) host_id: Option<HostId>,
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
        let (search, subscription) = search_box(window, cx);
        let bus = listen(&core, window, cx, |this: &mut Self, event, window, cx| {
            if let BusEvent::Core(CoreEvent::HostsChanged | CoreEvent::VaultUnlocked)
            | BusEvent::Resync = event
            {
                this.reload(window, cx)
            }
        });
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
            _subscriptions: vec![subscription],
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
}

pub(super) fn fill_error_text(error: &FillError) -> String {
    match error {
        FillError::Missing(name) => t!("snippets.missing_value", name = name).into_owned(),
        FillError::ControlCharacter(name) => {
            t!("snippets.control_character", name = name).into_owned()
        }
    }
}

impl gpui::Focusable for SnippetsPanel {
    /// The search field: typing filters the snippets right away.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        gpui::Focusable::focus_handle(self.search.read(cx), cx)
    }
}

//! The editor's input fields, and moving values between them and a `HostForm`.

use super::form::HostForm;
use super::proxy::{ProxyForm, ProxyType};
use crate::common::Choice;
use gpui::{AppContext as _, Context, Entity, Window};
use gpui_component::input::{InputState, TextareaState};
use gpui_component::select::SelectState;
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId, IdentityId};
use rust_i18n::t;

pub(super) type OptionSelect<T> = SelectState<Vec<Choice<Option<T>>>>;
pub(super) type HostSelect = SelectState<Vec<Choice<HostId>>>;

/// Rows of the multi-line fields.
const ENV_ROWS: usize = 3;
const NOTES_ROWS: usize = 3;

/// Every control of the editor.
pub(super) struct Inputs {
    pub label: Entity<InputState>,
    pub address: Entity<InputState>,
    pub port: Entity<InputState>,
    pub username: Entity<InputState>,
    pub tags: Entity<InputState>,
    pub keepalive: Entity<InputState>,
    pub startup_command: Entity<InputState>,
    /// `#rrggbb` of the chosen color; `None` for none.
    pub color: Option<String>,
    pub env: Entity<TextareaState>,
    pub notes: Entity<TextareaState>,
    pub proxy_address: Entity<InputState>,
    pub proxy_port: Entity<InputState>,
    pub proxy_username: Entity<InputState>,
    /// A new proxy password; saved as a `Password` identity on save.
    pub proxy_password: Entity<InputState>,
    /// A new sign-in password; saved as a `Password` identity and chosen for the host on save.
    pub password: Entity<InputState>,
    pub proxy_command: Entity<InputState>,
    pub group: Entity<OptionSelect<GroupId>>,
    pub identity: Entity<OptionSelect<IdentityId>>,
    pub proxy_identity: Entity<OptionSelect<IdentityId>>,
    pub jump_add: Entity<HostSelect>,
    pub jump_hosts: Vec<HostId>,
    pub proxy_type: ProxyType,
    pub agent_mode: AgentMode,
    pub agent_forwarding: bool,
}

impl Inputs {
    /// Empty inputs with their placeholders.
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let mut input = |placeholder: &str| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        // Every `input` first: the closure holds `cx` until its last use.
        Self {
            label: input("web-1"),
            address: input("203.0.113.10"),
            port: input("22"),
            username: input("root"),
            tags: input("prod, web"),
            keepalive: input("30"),
            startup_command: input("tmux new -As main"),
            color: None,
            proxy_address: input("proxy.example.com"),
            proxy_port: input("1080"),
            proxy_username: input(""),
            proxy_command: input("ssh -W %h:%p gateway"),
            proxy_password: cx.new(|cx| InputState::new(window, cx).masked(true)),
            password: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(t!("hosts.password_placeholder").into_owned())
            }),
            env: cx.new(|cx| area(ENV_ROWS, "APP_ENV=prod", window, cx)),
            notes: cx.new(|cx| area(NOTES_ROWS, "", window, cx)),
            group: cx.new(|cx| SelectState::new(Vec::new(), None, window, cx)),
            identity: cx.new(|cx| SelectState::new(Vec::new(), None, window, cx)),
            proxy_identity: cx.new(|cx| SelectState::new(Vec::new(), None, window, cx)),
            jump_add: cx.new(|cx| SelectState::new(Vec::new(), None, window, cx)),
            jump_hosts: Vec::new(),
            proxy_type: ProxyType::None,
            agent_mode: AgentMode::default(),
            agent_forwarding: false,
        }
    }

    /// Puts `form` into the controls.
    pub fn fill<V: 'static>(&mut self, form: &HostForm, window: &mut Window, cx: &mut Context<V>) {
        let texts = [
            (&self.label, &form.label),
            (&self.address, &form.address),
            (&self.port, &form.port),
            (&self.username, &form.username),
            (&self.tags, &form.tags),
            (&self.keepalive, &form.keepalive),
            (&self.startup_command, &form.startup_command),
            (&self.proxy_address, &form.proxy.address),
            (&self.proxy_port, &form.proxy.port),
            (&self.proxy_username, &form.proxy.username),
            (&self.proxy_command, &form.proxy.command),
        ];
        for (input, value) in texts {
            let value = value.clone();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        for (area, value) in [(&self.env, &form.env), (&self.notes, &form.notes)] {
            let value = value.clone();
            area.update(cx, |area, cx| area.set_value(value, window, cx));
        }
        self.group.update(cx, |select, cx| {
            select.set_selected_value(&form.group, window, cx)
        });
        self.identity.update(cx, |select, cx| {
            select.set_selected_value(&form.identity, window, cx)
        });
        self.proxy_identity.update(cx, |select, cx| {
            select.set_selected_value(&form.proxy.identity, window, cx)
        });
        self.color = form.color.clone();
        self.jump_hosts = form.jump_hosts.clone();
        self.proxy_type = form.proxy.kind;
        self.agent_mode = form.agent_mode;
        self.agent_forwarding = form.agent_forwarding;
    }

    /// Reads the controls into a form.
    pub fn read<V: 'static>(&self, cx: &Context<V>) -> HostForm {
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let area = |area: &Entity<TextareaState>| area.read(cx).value().to_string();
        HostForm {
            label: text(&self.label),
            address: text(&self.address),
            port: text(&self.port),
            username: text(&self.username),
            group: self.group.read(cx).selected_value().copied().flatten(),
            tags: text(&self.tags),
            identity: self.identity.read(cx).selected_value().copied().flatten(),
            jump_hosts: self.jump_hosts.clone(),
            proxy: ProxyForm {
                kind: self.proxy_type,
                address: text(&self.proxy_address),
                port: text(&self.proxy_port),
                username: text(&self.proxy_username),
                identity: self
                    .proxy_identity
                    .read(cx)
                    .selected_value()
                    .copied()
                    .flatten(),
                command: text(&self.proxy_command),
            },
            agent_forwarding: self.agent_forwarding,
            keepalive: text(&self.keepalive),
            env: area(&self.env),
            startup_command: text(&self.startup_command),
            agent_mode: self.agent_mode,
            color: self.color.clone(),
            notes: area(&self.notes),
        }
    }
}

/// A multi-line field of `rows` rows.
fn area(
    rows: usize,
    placeholder: &str,
    window: &mut Window,
    cx: &mut Context<TextareaState>,
) -> TextareaState {
    TextareaState::new(window, cx)
        .rows(rows)
        .placeholder(placeholder.to_owned())
}

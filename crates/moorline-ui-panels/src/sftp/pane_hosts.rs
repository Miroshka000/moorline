//! The pane's controls, and its location dropdown: this machine and the saved hosts.

use super::location::Location;
use super::pane::{FilePane, LocationSelect};
use crate::common::{BusEvent, Choice, Notice, format, host_title, listen, on_enter, sorted_hosts};
use gpui::{AppContext as _, Context, Entity, SharedString, Subscription, Task, Window};
use gpui_component::IndexPath;
use gpui_component::input::InputState;
use gpui_component::select::{SearchableVec, SelectEvent, SelectState};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::model::Host;
use rust_i18n::t;

/// The location dropdown, the path field and the inline name field.
pub(super) type Controls = (
    Entity<LocationSelect>,
    Entity<InputState>,
    Entity<InputState>,
);

/// The dropdown before the hosts are read: "This computer", `location` chosen if it is that.
pub(super) fn location_select(
    location: Location,
    window: &mut Window,
    cx: &mut Context<LocationSelect>,
) -> LocationSelect {
    let choices = location_choices(&[]);
    let selected = choices
        .iter()
        .position(|choice| choice.value == location)
        .map(IndexPath::new);
    SelectState::new(SearchableVec::new(choices), selected, window, cx).searchable(true)
}

impl FilePane {
    /// The location dropdown, the path field (Enter goes there) and the name field (Enter
    /// creates or renames), wired to the pane.
    pub(super) fn controls(
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Controls, Vec<Subscription>) {
        let location_select = cx.new(|cx| location_select(location, window, cx));
        let path_input = cx.new(|cx| InputState::new(window, cx));
        let name_input = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&location_select, window, Self::on_location_chosen),
            on_enter(&path_input, window, cx, |this, input, window, cx| {
                let path = input.read(cx).value().trim().to_owned();
                this.navigate(path, window, cx);
            }),
            on_enter(&name_input, window, cx, |this, _, window, cx| {
                this.commit_inline(window, cx)
            }),
        ];
        ((location_select, path_input, name_input), subscriptions)
    }

    /// Reads the dropdown's hosts again when they change or the vault opens.
    pub(super) fn follow_hosts(
        core: &Core,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        listen(core, window, cx, |this: &mut Self, event, window, cx| {
            if let BusEvent::Core(CoreEvent::HostsChanged | CoreEvent::VaultUnlocked)
            | BusEvent::Resync = event
            {
                this.reload_hosts(window, cx)
            }
        })
    }

    fn on_location_chosen(
        &mut self,
        _: &Entity<LocationSelect>,
        event: &SelectEvent<SearchableVec<Choice<Location>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let SelectEvent::Confirm(Some(location)) = event {
            self.set_location(*location, window, cx);
        }
    }

    /// Reads the hosts for the dropdown. Without them (a locked vault) the pane still works on
    /// this machine and says why the hosts are missing.
    pub(super) fn reload_hosts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hosts = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { hosts.hosts().await },
            |this, result, window, cx| {
                match result {
                    Ok(hosts) => {
                        this.hosts = hosts;
                        this.hosts_notice = None;
                    }
                    Err(error) => {
                        this.hosts.clear();
                        let reason = format::error(&error);
                        let text = t!("sftp.hosts_unavailable", reason = reason).into_owned();
                        this.hosts_notice = Some(Notice::error_text(text));
                    }
                }
                this.show_location_choices(window, cx);
                cx.notify();
            },
        );
    }

    fn show_location_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = location_choices(&self.hosts);
        let current = self.location;
        self.location_select.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(choices), window, cx);
            select.set_selected_value(&current, window, cx);
        });
    }
}

/// "This computer" first, then the hosts by label.
fn location_choices(hosts: &[Host]) -> Vec<Choice<Location>> {
    let this_computer = SharedString::from(t!("sftp.this_computer").into_owned());
    let mut choices = vec![Choice::new(Location::Local, this_computer)];
    choices.extend(
        sorted_hosts(hosts)
            .into_iter()
            .map(|host| Choice::new(Location::Remote(host.id), host_title(host))),
    );
    choices
}

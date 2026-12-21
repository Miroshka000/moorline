//! Finding a trusted key: by address, saved host, key type or fingerprint.

use super::view::KnownHostsPanel;
use gpui::{App, AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use rust_i18n::t;

impl KnownHostsPanel {
    /// Indices of the keys that hold every word of the search, in the list's order.
    pub(super) fn visible(&self, cx: &App) -> Vec<usize> {
        let typed = self.search.read(cx).value().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        (self.entries.iter().enumerate())
            .filter(|(_, entry)| {
                let host = self.host_label(entry).unwrap_or_default();
                let text = [&entry.endpoint, host, &entry.key_type, &entry.fingerprint]
                    .join(" ")
                    .to_lowercase();
                words.iter().all(|word| text.contains(word))
            })
            .map(|(index, _)| index)
            .collect()
    }
}

/// The search field; typing in it filters the list and drops a question about a hidden row.
pub(super) fn search_box(
    window: &mut Window,
    cx: &mut Context<KnownHostsPanel>,
) -> (Entity<InputState>, Subscription) {
    let placeholder = t!("known_hosts.search").into_owned();
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let subscription = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            this.cursor = None;
            this.confirm_forget = None;
            cx.notify();
        }
    });
    (search, subscription)
}

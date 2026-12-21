//! Items for the dropdowns (`Select`) of the panels.

use gpui::SharedString;
use gpui_component::select::SelectItem;
use moorline_api::model::Host;

/// One option of a dropdown: a value and the text shown for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    pub value: T,
    pub title: SharedString,
}

impl<T> Choice<T> {
    /// An option showing `title` for `value`.
    pub fn new(value: T, title: impl Into<SharedString>) -> Self {
        Self {
            value,
            title: title.into(),
        }
    }
}

impl<T: Clone + PartialEq + 'static> SelectItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &T {
        &self.value
    }
}

/// `web-1 (deploy@10.0.1.11)`: label first, so typing a label finds it.
pub fn host_title(host: &Host) -> SharedString {
    format!("{} ({}@{})", host.label, host.username, host.address).into()
}

/// Hosts sorted by label, for host pickers.
pub fn sorted_hosts(hosts: &[Host]) -> Vec<&Host> {
    let mut sorted: Vec<&Host> = hosts.iter().collect();
    sorted.sort_by_key(|host| (host.label.to_lowercase(), host.id));
    sorted
}

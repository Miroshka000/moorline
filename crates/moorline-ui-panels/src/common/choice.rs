//! Items for the dropdowns (`Select`) of the panels.

use crate::look::{LineState, host_address, host_mark, parse_color};
use gpui::{
    AnyElement, App, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_component::select::SelectItem;
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_api::model::Host;

/// One option of a dropdown: a value and the text shown for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    pub value: T,
    pub title: SharedString,
    /// For a host: its name, address and color, drawn apart from each other.
    host: Option<HostName>,
}

#[derive(Debug, Clone, PartialEq)]
struct HostName {
    label: SharedString,
    address: SharedString,
    color: Option<Hsla>,
}

impl<T> Choice<T> {
    /// An option showing `title` for `value`.
    pub fn new(value: T, title: impl Into<SharedString>) -> Self {
        Self {
            value,
            title: title.into(),
            host: None,
        }
    }

    /// An option for `value` that is a host: its line, its name and, in the list, its address.
    pub fn of_host(value: T, host: &Host) -> Self {
        Self {
            host: Some(HostName {
                label: host.label.clone().into(),
                address: host_address(host).into(),
                color: host.appearance.color.as_deref().and_then(parse_color),
            }),
            ..Self::new(value, host_title(host))
        }
    }
}

impl<T: Clone + PartialEq + 'static> SelectItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    /// The chosen host is named by its label alone: there is little room for more.
    fn display_title(&self) -> Option<AnyElement> {
        let host = self.host.as_ref()?;
        Some(host.label.clone().into_any_element())
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(host) = &self.host else {
            return div().child(self.title.clone());
        };
        let theme = cx.theme();
        let color = host.color.unwrap_or(theme.muted_foreground);
        h_flex()
            .min_w_0()
            .gap_2p5()
            .child(host_mark(color, LineState::Idle))
            .child(div().flex_none().child(host.label.clone()))
            .when(!host.address.is_empty(), |row| {
                row.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(host.address.clone()),
                )
            })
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

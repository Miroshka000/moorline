//! The groups of the host part: a heading that folds its hosts. Folding glides: the hosts below
//! move up as the group closes.

use super::{HostSection, HostSidebar, host_rows::HOST_HEIGHT};
use gpui::{
    AnimationExt as _, AnyElement, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    percentage, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit_assets::IconName;
use moorline_api::ids::{GroupId, HostId};
use moorline_ui_panels::look::{Touch, fade, glide, inked};
use rust_i18n::t;
use std::collections::BTreeMap;

/// Height of a group heading.
const HEADING_HEIGHT: f32 = 30.;

impl HostSidebar {
    /// A group heading and its hosts. While a search or tag filter is on no group is folded; the
    /// column folded to icons has no headings to unfold a group with and lists every host.
    pub(super) fn render_section(
        &self,
        section: &HostSection,
        names: &BTreeMap<HostId, String>,
        filtering: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.is_collapsed() {
            let rows = section.hosts.iter();
            let rows: Vec<AnyElement> = rows
                .map(|host| self.render_short(host, names.get(&host.id), cx))
                .collect();
            return v_flex().children(rows).into_any_element();
        }
        let folded = |group: Option<GroupId>| !filtering && self.folded.contains(&group);
        // Folding a group hides its subgroups too.
        let shown = !section.ancestors.iter().any(|group| folded(Some(*group)));
        let open = shown && !folded(section.group);
        let heading = self.render_heading(section, open, cx);
        let rows: Vec<AnyElement> = section
            .hosts
            .iter()
            .map(|host| self.render_host(host, section.depth, cx))
            .collect();
        let name = group_name(section.group);
        let rows_height = px(HOST_HEIGHT * rows.len() as f32);
        v_flex()
            .child(folding(
                format!("heading-{name}"),
                shown.then_some(px(HEADING_HEIGHT)),
                vec![heading],
            ))
            .child(folding(
                format!("hosts-{name}"),
                open.then_some(rows_height),
                rows,
            ))
            .into_any_element()
    }

    /// The group's name; folded, it says how many hosts it hides.
    fn render_heading(
        &self,
        section: &HostSection,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = section.group;
        let title = if section.title.is_empty() {
            t!("sidebar.ungrouped").into_owned()
        } else {
            section.title.clone()
        };
        let selector = format!("sidebar-group-{title}");
        let touch = Touch::default();
        let count = div()
            .ml_auto()
            .text_color(cx.theme().muted_foreground)
            .child(section.hosts.len().to_string());
        super::column_row(SharedString::from(group_name(group)), None, &touch, cx)
            .debug_selector(move || selector)
            .h(px(HEADING_HEIGHT))
            .pl(super::indent(section.depth))
            .pr_3()
            .gap_1()
            .text_xs()
            .child(inked(&touch, "name", false, title, cx))
            .child(fold_mark(&touch, open, cx))
            .when(!open, |heading| heading.child(count))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.folded.remove(&group) {
                    this.folded.insert(group);
                }
                cx.notify();
            }))
            .into_any_element()
    }
}

/// The arrow after the name: it points down at the hosts of an open group, turns to the right
/// when the group folds, and shows on an open group only under the pointer.
fn fold_mark(touch: &Touch, open: bool, cx: &Context<HostSidebar>) -> impl IntoElement + use<> {
    let ink = cx.theme().muted_foreground;
    let turned = if open { 0.25 } else { 0. };
    let arrow = div().with_spring("turn", fade().to(turned), move |place, turn: f32| {
        place.child(
            Icon::new(IconName::ChevronRight)
                .size_3()
                .text_color(ink)
                .rotate(percentage(turn.rem_euclid(1.))),
        )
    });
    touch.follow("arrow", !open, |shown| {
        h_flex().flex_none().opacity(shown).child(arrow)
    })
}

/// `rows` in a frame that glides open to `height` and shut.
fn folding(id: String, height: Option<Pixels>, rows: Vec<AnyElement>) -> impl IntoElement {
    let frame = v_flex().flex_none().overflow_hidden();
    let target = glide().to(height.unwrap_or_default());
    frame.with_spring(SharedString::from(id), target, |frame, height| {
        // Shut, nothing of them can be seen or reached.
        if height < px(0.5) {
            frame
        } else {
            frame.h(height).children(rows)
        }
    })
}

fn group_name(group: Option<GroupId>) -> String {
    group.map_or_else(|| "group-none".to_owned(), |id| format!("group-{id}"))
}

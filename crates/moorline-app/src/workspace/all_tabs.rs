use super::tab_strip::TAB_AIR;
use super::{TabInfo, Workspace};
use crate::shell::STRIP_HEIGHT;
use gpui::{
    Anchor, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    SharedString, Styled as _, WeakEntity, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::h_flex;
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use moorline_ui_panels::look::{LINE_WIDTH, Unfold, host_mark, text_button, unfold};
use rust_i18n::t;

/// Tallest the list of all tabs grows before it scrolls.
const LIST_HEIGHT: Pixels = px(480.);

/// "3 more": how many tabs are out of sight, and the list of all of them. It stands in the strip
/// only while there are too many tabs for it.
pub(super) fn more_tabs(
    hidden: Option<usize>,
    tabs: &[TabInfo],
    open: Option<usize>,
    cx: &Context<Workspace>,
) -> Unfold {
    let button = hidden.map(|hidden| {
        let (tabs, workspace) = (tabs.to_vec(), cx.weak_entity());
        let list = text_button("tabs-more", t!("tabs.more", count = hidden).into_owned())
            .ghost()
            .small()
            .dropdown_caret()
            .debug_selector(|| "tabs-more".to_owned())
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                list_of_tabs(menu, &tabs, open, &workspace)
            });
        // In line with the titles of the tabs.
        h_flex().h(STRIP_HEIGHT - TAB_AIR).pl_1().child(list)
    });
    unfold("tabs-more-room", button).sideways()
}

/// Every tab as it is in the strip, the open one checked.
fn list_of_tabs(
    menu: PopupMenu,
    tabs: &[TabInfo],
    open: Option<usize>,
    workspace: &WeakEntity<Workspace>,
) -> PopupMenu {
    let menu = menu.scrollable(true).max_h(LIST_HEIGHT);
    tabs.iter().enumerate().fold(menu, |menu, (index, tab)| {
        let (title, line) = (SharedString::from(tab.title.clone()), tab.line);
        let workspace = workspace.clone();
        let row = PopupMenuItem::element(move |_, _| {
            let mark = match line {
                Some((color, state)) => host_mark(color, state),
                None => div().w(LINE_WIDTH).into_any_element(),
            };
            h_flex().gap_2p5().child(mark).child(title.clone())
        });
        let row = row.checked(open == Some(index));
        menu.item(row.on_click(move |_, window, cx| {
            let _gone = workspace.update(cx, |this, cx| this.pick_tab(index, window, cx));
        }))
    })
}

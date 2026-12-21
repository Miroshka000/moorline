//! The left column on `FakeCore`: pages open as tabs once and are highlighted, the column folds
//! to icons and initials, the host menu's pages, snippets reach the last terminal, the right
//! panel belongs to terminal tabs, and the keyboard rule of ARCHITECTURE §7.

use super::*;
use crate::sections::Section;
use crate::side_panel::PanelKind;
use crate::sidebar::{ColumnPage, SidebarEvent};
use crate::workspace::{PageKind, PaneContent, ToggleContextPanel, TogglePalette, ToggleSidebar};
use moorline_testkit::fixtures::ids::WEB_1;
use moorline_ui_panels::{SftpPanel, SnippetsEvent, SnippetsPanel};

pub(super) fn open_workspace(
    cx: &mut TestAppContext,
) -> (TestApp, Entity<Workspace>, &mut VisualTestContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let workspace = app
        .workspace(cx)
        .expect("an open vault starts on the workspace");
    let loaded = |cx: &mut VisualTestContext| {
        cx.read(|cx| !workspace.read(cx).directory().read(cx).hosts().is_empty())
    };
    assert!(settle(cx, loaded), "the fixture hosts load");
    (app, workspace, cx)
}

fn page_tabs(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<PageKind> {
    cx.read(|cx| {
        workspace
            .read(cx)
            .tabs()
            .iter()
            .filter_map(|tab| tab.page_kind())
            .collect()
    })
}

fn highlighted(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<ColumnPage> {
    frame(cx);
    cx.read(|cx| workspace.read(cx).sidebar().read(cx).active())
}

fn open_web_1(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    assert!(click(cx, "sidebar-host-web-1"), "web-1 is in the column");
    let running =
        |cx: &mut VisualTestContext| active_pane_state(workspace, cx) == Some(ShellState::Running);
    assert!(settle(cx, running), "the terminal runs");
}

#[gpui::test]
fn a_page_opens_once_and_the_column_highlights_it(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    assert!(click(cx, "section-keys"), "the keys page is in the column");
    assert!(settle(cx, |cx| page_tabs(&workspace, cx).len() == 1));
    assert!(click(cx, "section-journal"));
    assert!(settle(cx, |cx| page_tabs(&workspace, cx).len() == 2));
    assert_eq!(
        highlighted(&workspace, cx),
        Some(ColumnPage::Section(Section::Journal))
    );
    assert!(
        click(cx, "section-keys"),
        "a second click switches to the open tab"
    );
    assert_eq!(
        page_tabs(&workspace, cx),
        [
            PageKind::Section(Section::Keys),
            PageKind::Section(Section::Journal)
        ]
    );
    assert_eq!(
        highlighted(&workspace, cx),
        Some(ColumnPage::Section(Section::Keys))
    );
    for section in [Section::Forwards, Section::Snippets, Section::KnownHosts] {
        let selector: &'static str =
            Box::leak(format!("section-{}", section.key()).into_boxed_str());
        assert!(click(cx, selector), "{selector} is drawn");
        assert_eq!(
            highlighted(&workspace, cx),
            Some(ColumnPage::Section(section))
        );
    }
    assert!(click(cx, "sidebar-settings"));
    assert!(settle(cx, |cx| highlighted(&workspace, cx)
        == Some(ColumnPage::Settings)));
    open_web_1(&workspace, cx);
    assert_eq!(
        highlighted(&workspace, cx),
        None,
        "a terminal highlights no page"
    );
}

#[gpui::test]
fn the_folded_column_keeps_pages_and_hosts_one_click_away(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    assert!(
        click(cx, "sidebar-group-Production"),
        "the group heading is drawn"
    );
    assert!(
        bounds(cx, "sidebar-host-web-1").is_none(),
        "a folded group hides its hosts"
    );
    cx.simulate_keystrokes(keys_of::<ToggleSidebar>());
    let folded = |cx: &mut VisualTestContext| {
        cx.read(|cx| workspace.read(cx).sidebar().read(cx).is_collapsed())
    };
    assert!(settle(cx, folded), "the chord folds the column");
    assert!(click(cx, "section-sftp"), "pages are icons");
    let sftp = PageKind::Section(Section::Sftp);
    assert!(settle(cx, |cx| page_tabs(&workspace, cx) == [sftp]));
    // Folded to icons there are no headings to unfold with: every host shows.
    open_web_1(&workspace, cx);
    assert!(click(cx, "sidebar-collapse"), "the fold button is drawn");
    assert!(settle(cx, |cx| !folded(cx)), "the button unfolds it");
}

#[gpui::test]
fn the_host_menu_opens_its_editor_and_its_sftp(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    let sidebar = cx.read(|cx| workspace.read(cx).sidebar().clone());
    sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::EditHost(WEB_1)));
    let editor = PageKind::HostEditor(Some(WEB_1));
    assert!(settle(cx, |cx| page_tabs(&workspace, cx) == [editor]));
    sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::OpenSftp(WEB_1)));
    let sftp = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let content = workspace
                .read(cx)
                .focused_content()?
                .page()?
                .downcast::<SftpPanel>()?;
            Some(content.read(cx).panes().1.read(cx).target().to)
        })
    };
    let on_web_1 = moorline_ui_panels::Location::Remote(WEB_1);
    assert!(
        settle(cx, |cx| sftp(cx) == Some(on_web_1)),
        "web-1 is on the right"
    );
    sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::NewHost));
    assert!(settle(cx, |cx| page_tabs(&workspace, cx)
        .contains(&PageKind::HostEditor(None))));
}

#[gpui::test]
fn a_snippet_from_its_page_goes_to_the_last_terminal(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    open_web_1(&workspace, cx);
    let terminal = cx
        .read(|cx| {
            workspace
                .read(cx)
                .focused_content()
                .and_then(PaneContent::terminal)
                .cloned()
        })
        .expect("the terminal");
    assert!(click(cx, "section-snippets"));
    let panel = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            workspace
                .read(cx)
                .focused_content()?
                .page()?
                .downcast::<SnippetsPanel>()
        })
    };
    assert!(
        settle(cx, |cx| panel(cx).is_some()),
        "the snippets page opens"
    );
    let snippets = panel(cx).expect("the snippets page");
    snippets.update(cx, |_, cx| {
        cx.emit(SnippetsEvent::Paste {
            text: "echo from-the-snippets-page".to_owned(),
            run: false,
        })
    });
    let back = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            workspace
                .read(cx)
                .focused_content()
                .and_then(PaneContent::terminal)
                == Some(&terminal)
        })
    };
    assert!(settle(cx, back), "the terminal comes forward");
    let echoed = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            terminal
                .read(cx)
                .screen_text()
                .contains("from-the-snippets-page")
        })
    };
    assert!(settle(cx, echoed), "the shell got the snippet");
}

#[gpui::test]
fn the_right_panel_follows_terminal_tabs(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    open_web_1(&workspace, cx);
    cx.simulate_keystrokes(keys_of::<ToggleContextPanel>());
    let built = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let panel = workspace.read(cx).context_panel();
            panel.built.as_ref().map(|built| (built.host, built.kind))
        })
    };
    assert!(settle(cx, |cx| built(cx) == Some((WEB_1, PanelKind::Sftp))));
    for kind in [
        PanelKind::Ports,
        PanelKind::Docker,
        PanelKind::Logs,
        PanelKind::Snippets,
    ] {
        let selector: &'static str = Box::leak(format!("panel-{}", kind.key()).into_boxed_str());
        assert!(click(cx, selector), "{selector} is drawn");
        assert!(
            settle(cx, |cx| built(cx) == Some((WEB_1, kind))),
            "{selector} is built"
        );
    }
    assert!(click(cx, "section-keys"));
    assert!(
        settle(cx, |cx| cx.debug_bounds("panel-sftp").is_none()),
        "pages have no right panel"
    );
    cx.simulate_keystrokes(keys_of::<ToggleContextPanel>());
    assert!(
        settle(cx, |cx| built(cx).is_none()),
        "a hidden panel is dropped"
    );
}

/// ARCHITECTURE §7: in a terminal Ctrl+K belongs to the shell; the palette has its own chord
/// there, and outside a terminal Ctrl+K still opens it (Windows and Linux). The fake shell
/// ignores Ctrl+K and Ctrl+T and ends on Ctrl+D; that the bytes edit a real shell's line is
/// `real_shell_keys`.
#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn in_a_terminal_ctrl_k_is_the_shells_and_the_palette_has_its_chord(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    open_web_1(&workspace, cx);
    let palette_open =
        |cx: &mut VisualTestContext| cx.read(|cx| workspace.read(cx).palette().is_some());
    cx.simulate_keystrokes("ctrl-k ctrl-t");
    frame(cx);
    assert!(!palette_open(cx), "Ctrl+K and Ctrl+T reach the shell");
    assert_eq!(active_pane_state(&workspace, cx), Some(ShellState::Running));
    cx.simulate_keystrokes("ctrl-d");
    let ended = |cx: &mut VisualTestContext| {
        matches!(
            active_pane_state(&workspace, cx),
            Some(ShellState::Exited { .. })
        )
    };
    assert!(settle(cx, ended), "Ctrl+D reaches the shell and ends it");
    let tabs = cx.read(|cx| workspace.read(cx).tabs().active().map(|tab| tab.grid.len()));
    assert_eq!(tabs, Some(1), "Ctrl+D splits nothing");
    cx.simulate_keystrokes(keys_of::<TogglePalette>());
    assert!(
        settle(cx, palette_open),
        "Ctrl+Shift+K opens the palette in a terminal"
    );
    cx.simulate_keystrokes("escape");
    assert!(settle(cx, |cx| !palette_open(cx)));
    assert!(click(cx, "section-keys"));
    cx.simulate_keystrokes("ctrl-k");
    assert!(
        settle(cx, palette_open),
        "outside a terminal Ctrl+K opens the palette"
    );
}

//! The SFTP panel on the fake core, driven like a user: mouse drags, drops from the system, the
//! file-manager keys, this computer's pane, the location dropdown and the transfer queue.

mod drag_drop;
mod keyboard;
mod local;
mod locked;
mod queue;
mod reconnect;

use super::SftpPanel;
use super::pane::FilePane;
use crate::test_support::{init, open, set_text, wait_until};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;

const HOME: &str = "/home/deploy";
const REPORT: &str = "/home/deploy/p10-report.txt";
const REPORT_TEXT: &str = "quarterly numbers";

/// The fake core with a report in `web-1`'s home.
fn fake_with_report() -> FakeCore {
    let fake = FakeCore::builder().build();
    fake.fs_world
        .write_file(ids::WEB_1, REPORT, REPORT_TEXT)
        .unwrap();
    fake
}

/// The panel with `left` and `right` (`None` = this computer), once both panes are listed.
fn open_panel(
    cx: &mut TestAppContext,
    core: Core,
    left: Option<HostId>,
    right: Option<HostId>,
) -> (Entity<SftpPanel>, &mut VisualTestContext) {
    init(cx);
    let (panel, cx) = open(cx, move |window, cx| {
        SftpPanel::new(core, left, right, window, cx)
    });
    wait_until(cx, "both panes list their home folders", |cx| {
        panel.read_with(cx, |panel, cx| {
            [&panel.left, &panel.right].into_iter().all(|pane| {
                let pane = pane.read(cx);
                pane.fs.is_some() && !pane.loading
            })
        })
    });
    (panel, cx)
}

fn panes(cx: &mut VisualTestContext, panel: &Entity<SftpPanel>) -> [Entity<FilePane>; 2] {
    panel.read_with(cx, |panel, _| [panel.left.clone(), panel.right.clone()])
}

fn shows(cx: &mut VisualTestContext, pane: &Entity<FilePane>, name: &str) -> bool {
    pane.read_with(cx, |pane, _| pane.entries.iter().any(|e| e.name == name))
}

/// Types `path` into the pane's path field and presses Enter.
fn go_to(cx: &mut VisualTestContext, pane: &Entity<FilePane>, path: &str) {
    let input = pane.read_with(cx, |pane, _| pane.path_input.clone());
    set_text(cx, &input, path);
    input.update_in(cx, |input, window, cx| input.focus(window, cx));
    cx.simulate_keystrokes("enter");
}

fn wait_for_file(cx: &mut VisualTestContext, fake: &FakeCore, host: HostId, path: &str) {
    wait_until(cx, path, |_| fake.fs_world.read_file(host, path).is_some());
}

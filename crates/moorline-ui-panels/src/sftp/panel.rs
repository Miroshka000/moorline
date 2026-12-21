//! The SFTP panel: two file panes side by side, copies between them, the transfer queue.

use super::copy_plan::{CopyPlan, CopyProblem, CopyTarget, DraggedFiles};
use super::drag::with_local_kinds;
use super::location::Location;
use super::pane::{FilePane, FilePaneEvent};
use super::pane_fs::PaneFs;
use super::queue::TransferQueue;
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{AppContext as _, Context, Entity, Subscription, Task, Window};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::{HostId, TransferId};
use moorline_api::sftp::ConflictPolicy;
use moorline_api::{KError, KResult};
use rust_i18n::t;
use std::collections::{HashMap, HashSet};

/// Two panes, each showing this machine or any host; files dragged (or copied with F5) from one
/// to the other go through the transfer engine, server to server included.
pub struct SftpPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) left: Entity<FilePane>,
    pub(super) right: Entity<FilePane>,
    pub(super) queue: Entity<TransferQueue>,
    /// A copy waiting for "replace, skip or resume?".
    pub(super) pending: Option<CopyPlan>,
    pub(super) notice: Option<Notice>,
    /// Where each transfer started here lands, to refresh that pane when it is done.
    pub(super) started: HashMap<TransferId, CopyTarget>,
    /// The panes one above the other (a narrow column) instead of side by side.
    pub(super) stacked: bool,
    _subscriptions: Vec<Subscription>,
    _bus: Task<()>,
}

impl SftpPanel {
    /// `left` and `right`: a host each, or `None` for this machine.
    pub fn new(
        core: Core,
        left: Option<HostId>,
        right: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let location = |host: Option<HostId>| host.map_or(Location::Local, Location::Remote);
        let left = cx.new(|cx| FilePane::new(core.clone(), "left", location(left), window, cx));
        let right = cx.new(|cx| FilePane::new(core.clone(), "right", location(right), window, cx));
        let queue = cx.new(|cx| TransferQueue::new(core.clone(), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&left, window, Self::on_pane_event),
            cx.subscribe_in(&right, window, Self::on_pane_event),
        ];
        let bus = listen(&core, window, cx, |this: &mut Self, event, window, cx| {
            if let BusEvent::Core(CoreEvent::Transfer(progress)) = event {
                this.transfer_changed(progress.id, &progress.state, window, cx);
            }
        });
        Self {
            core,
            runtime: CoreRuntime::current(),
            left,
            right,
            queue,
            pending: None,
            notice: None,
            started: HashMap::new(),
            stacked: false,
            _subscriptions: subscriptions,
            _bus: bus,
        }
    }

    /// Lays the panes out one above the other, the right one (normally the host) on top: for a
    /// narrow column such as the app's right panel.
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// Opens `path` in each pane that shows `host`: the folder of the host's terminal (OSC 7).
    pub fn follow_remote_folder(
        &mut self,
        host: HostId,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for pane in [&self.left, &self.right] {
            pane.update(cx, |pane, cx| {
                if pane.location == Location::Remote(host) && pane.path != path {
                    pane.load(path.to_owned(), window, cx);
                }
            });
        }
    }

    /// The pane on each side, for the app to point at other hosts.
    pub fn panes(&self) -> (Entity<FilePane>, Entity<FilePane>) {
        (self.left.clone(), self.right.clone())
    }

    fn on_pane_event(
        &mut self,
        pane: &Entity<FilePane>,
        event: &FilePaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FilePaneEvent::Dropped { files, target } => {
                self.copy(files.clone(), target.clone(), window, cx)
            }
            FilePaneEvent::CopyToOther(files) => {
                let other = if pane == &self.left {
                    &self.right
                } else {
                    &self.left
                };
                let target = other.read(cx).target();
                self.copy(files.clone(), target, window, cx);
            }
        }
    }

    /// Plans a copy: finds out which names exist at the target, then starts it or asks first.
    pub fn copy(
        &mut self,
        files: DraggedFiles,
        target: CopyTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let known = [&self.left, &self.right]
            .into_iter()
            .find_map(|pane| pane.read(cx).names_in(target.to, &target.dir));
        let work = kinds_and_names(self.core.clone(), files, target.clone(), known);
        self.runtime
            .run_in(window, cx, work, move |this, result, window, cx| {
                let plan = result.map(|(files, names)| CopyPlan::new(files, target, &names));
                this.planned(plan, window, cx);
                cx.notify();
            });
    }

    /// Starts a planned copy, or asks about the names that exist, or says why it cannot be.
    fn planned(
        &mut self,
        plan: KResult<Result<CopyPlan, CopyProblem>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match plan {
            Ok(Ok(plan)) if plan.conflicts.is_empty() => {
                self.start(plan, ConflictPolicy::Fail, window, cx)
            }
            Ok(Ok(plan)) => self.pending = Some(plan),
            Ok(Err(CopyProblem::IntoItself(name))) => {
                let text = t!("sftp.into_itself", name = name).into_owned();
                self.notice = Some(Notice::error_text(text));
            }
            Ok(Err(CopyProblem::Nothing)) => {}
            Err(error) => self.notice = Some(Notice::error(&error)),
        }
    }

    /// Answers the conflict question (`None` = cancel).
    pub(super) fn resolve_pending(
        &mut self,
        policy: Option<ConflictPolicy>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(plan) = self.pending.take() else {
            return;
        };
        if let Some(policy) = policy {
            self.start(plan, policy, window, cx);
        }
        cx.notify();
    }
}

/// Which dropped files from this machine are folders, and the names in the target folder (the
/// pane's if it shows that folder, else read).
async fn kinds_and_names(
    core: Core,
    files: DraggedFiles,
    target: CopyTarget,
    known: Option<HashSet<String>>,
) -> KResult<(DraggedFiles, HashSet<String>)> {
    let files = tokio::task::spawn_blocking(move || with_local_kinds(files))
        .await
        .map_err(|e| KError::Internal(format!("reading dropped files: {e}")))?;
    if let Some(names) = known {
        return Ok((files, names));
    }
    let fs = PaneFs::open(&core, target.to).await?;
    let entries = fs.list(target.dir).await?;
    Ok((files, entries.into_iter().map(|e| e.name).collect()))
}

impl gpui::Focusable for SftpPanel {
    /// The left pane's file list.
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        gpui::Focusable::focus_handle(self.left.read(cx), cx)
    }
}

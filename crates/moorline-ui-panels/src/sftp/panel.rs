//! The SFTP panel: two file panes side by side, copies between them, the transfer queue.

use super::copy_plan::{CopyPlan, CopyProblem, CopyTarget, DraggedFiles};
use super::drag::with_local_kinds;
use super::location::Location;
use super::pane::{FilePane, FilePaneEvent};
use super::pane_fs::PaneFs;
use super::queue::TransferQueue;
use super::queue_model::is_finished;
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{AppContext as _, Context, Entity, Subscription, Task, Window};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::{HostId, TransferId};
use moorline_api::sftp::{ConflictPolicy, TransferState};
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
    started: HashMap<TransferId, CopyTarget>,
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
            _subscriptions: subscriptions,
            _bus: bus,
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
        let core = self.core.clone();
        let listing = target.clone();
        let work = async move {
            let files = tokio::task::spawn_blocking(move || with_local_kinds(files))
                .await
                .map_err(|e| KError::Internal(format!("reading dropped files: {e}")))?;
            let names = match known {
                Some(names) => names,
                None => {
                    let fs = PaneFs::open(&core, listing.to).await?;
                    let entries = fs.list(listing.dir.clone()).await?;
                    entries.into_iter().map(|e| e.name).collect()
                }
            };
            Ok((files, names))
        };
        self.runtime.run_in(
            window,
            cx,
            work,
            move |this, result: KResult<(DraggedFiles, HashSet<String>)>, window, cx| {
                match result.map(|(files, names)| CopyPlan::new(files, target, &names)) {
                    Ok(Ok(plan)) if plan.conflicts.is_empty() => {
                        this.start(plan, ConflictPolicy::Fail, window, cx)
                    }
                    Ok(Ok(plan)) => this.pending = Some(plan),
                    Ok(Err(CopyProblem::IntoItself(name))) => {
                        this.notice = Some(Notice::error_text(
                            t!("sftp.into_itself", name = name).into_owned(),
                        ))
                    }
                    Ok(Err(CopyProblem::Nothing)) => {}
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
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

    /// A transfer started here finished: refresh the pane that shows its target (a failed or
    /// cancelled copy changed nothing worth showing).
    fn transfer_changed(
        &mut self,
        id: TransferId,
        state: &TransferState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !is_finished(state) {
            return;
        }
        let Some(target) = self.started.remove(&id) else {
            return;
        };
        if *state == TransferState::Done {
            for pane in [self.left.clone(), self.right.clone()] {
                pane.update(cx, |pane, cx| {
                    pane.refresh_if_showing(target.to, &target.dir, window, cx)
                });
            }
        }
    }

    fn start(
        &mut self,
        plan: CopyPlan,
        policy: ConflictPolicy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let transfers = self.core.transfers.clone();
        let titles: Vec<String> = plan
            .items
            .iter()
            .map(|item| format!("{} → {}", item.name, self.place_name(&plan.target, cx)))
            .collect();
        let specs = plan.specs(policy);
        let target = plan.target.clone();
        self.notice = None;
        self.runtime.run_in(
            window,
            cx,
            async move {
                let mut started = Vec::with_capacity(specs.len());
                for spec in specs {
                    started.push(transfers.start(spec).await);
                }
                Ok(started)
            },
            move |this, result: KResult<Vec<KResult<TransferId>>>, window, cx| {
                let results = result.unwrap_or_else(|error| vec![Err(error)]);
                for (started, title) in results.into_iter().zip(titles) {
                    match started {
                        Ok(id) => {
                            this.started.insert(id, target.clone());
                            this.queue
                                .update(cx, |queue, cx| queue.set_title(id, title, cx));
                            // It may have finished before its id came back to us.
                            if let Some(progress) = this.core.transfers.status(id) {
                                this.transfer_changed(id, &progress.state, window, cx);
                            }
                        }
                        Err(error) => this.notice = Some(Notice::error(&error)),
                    }
                }
                cx.notify();
            },
        );
    }

    /// `web-2:/tmp` or `This computer:C:\Users\me`.
    fn place_name(&self, target: &CopyTarget, cx: &Context<Self>) -> String {
        let host_label = target.to.host().and_then(|id| {
            [&self.left, &self.right].into_iter().find_map(|pane| {
                pane.read(cx)
                    .hosts
                    .iter()
                    .find(|h| h.id == id)
                    .map(|h| h.label.clone())
            })
        });
        let place = host_label.unwrap_or_else(|| t!("sftp.this_computer").into_owned());
        format!("{place}:{}", target.dir)
    }
}

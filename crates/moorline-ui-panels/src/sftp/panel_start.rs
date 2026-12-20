//! Starting the transfers of a copy and refreshing the target pane when they are done.

use super::copy_plan::{CopyPlan, CopyTarget};
use super::panel::SftpPanel;
use super::queue_model::is_finished;
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::KResult;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{ConflictPolicy, TransferState};
use rust_i18n::t;

impl SftpPanel {
    /// One transfer per item, each named in the queue (`notes.txt → web-2:/tmp`).
    pub(super) fn start(
        &mut self,
        plan: CopyPlan,
        policy: ConflictPolicy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let transfers = self.core.transfers.clone();
        let place = self.place_name(&plan.target, cx);
        let titles: Vec<String> = (plan.items.iter())
            .map(|item| format!("{} → {place}", item.name))
            .collect();
        let specs = plan.specs(policy);
        let target = plan.target;
        self.notice = None;
        let work = async move {
            let mut started = Vec::with_capacity(specs.len());
            for spec in specs {
                started.push(transfers.start(spec).await);
            }
            Ok(started)
        };
        self.runtime.run_in(
            window,
            cx,
            work,
            move |this, result: KResult<Vec<KResult<TransferId>>>, window, cx| {
                let results = result.unwrap_or_else(|error| vec![Err(error)]);
                for (started, title) in results.into_iter().zip(titles) {
                    this.started(started, title, &target, window, cx);
                }
                cx.notify();
            },
        );
    }

    /// Remembers a started transfer and names it in the queue.
    fn started(
        &mut self,
        started: KResult<TransferId>,
        title: String,
        target: &CopyTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = match started {
            Ok(id) => id,
            Err(error) => {
                self.notice = Some(Notice::error(&error));
                return;
            }
        };
        self.started.insert(id, target.clone());
        self.queue
            .update(cx, |queue, cx| queue.set_title(id, title, cx));
        // It may have finished before its id came back to us.
        if let Some(progress) = self.core.transfers.status(id) {
            self.transfer_changed(id, &progress.state, window, cx);
        }
    }

    /// A transfer started here finished: refresh the pane that shows its target (a failed or
    /// cancelled copy changed nothing worth showing).
    pub(super) fn transfer_changed(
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

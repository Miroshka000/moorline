//! Copies between the panes: which names exist at the target, then start or ask first.

use super::copy_plan::{CopyPlan, CopyProblem, CopyTarget, DraggedFiles};
use super::drag::with_local_kinds;
use super::pane_fs::PaneFs;
use super::panel::SftpPanel;
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::core::Core;
use moorline_api::sftp::ConflictPolicy;
use moorline_api::{KError, KResult};
use rust_i18n::t;
use std::collections::HashSet;

impl SftpPanel {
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

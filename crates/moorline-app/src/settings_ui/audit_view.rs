use crate::approvals::escape_hidden;
use crate::hosts::HostDirectory;
use crate::services::{EventHub, HubEvent, Services};
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Task,
    Window, div, prelude::FluentBuilder as _,
};
use gpui_component::button::Button;
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::model::{AuditEntry, AuditOutcome};
use moorline_api::store::AuditVerification;
use rust_i18n::t;

/// Records per page of the journal.
const PAGE: usize = 50;

/// Settings → Agents → journal: the newest audit records (agent calls and the user's
/// permission changes) and a check of the HMAC chain.
pub struct AuditView {
    directory: Entity<HostDirectory>,
    entries: Vec<AuditEntry>,
    has_more: bool,
    verification: Option<String>,
    _loading: Option<Task<()>>,
    _events: Subscription,
}

impl AuditView {
    /// The journal, loading the newest page now and after every new record.
    pub fn new(directory: Entity<HostDirectory>, cx: &mut Context<Self>) -> Self {
        let hub = Services::global(cx).events.clone();
        let events = cx.subscribe(&hub, |this, _: Entity<EventHub>, event: &HubEvent, cx| {
            if matches!(
                event,
                HubEvent::Core(CoreEvent::AuditAppended(_)) | HubEvent::Resync
            ) {
                this.load(None, cx);
            }
        });
        let mut view = Self {
            directory,
            entries: Vec::new(),
            has_more: false,
            verification: None,
            _loading: None,
            _events: events,
        };
        view.load(None, cx);
        view
    }

    /// The newest page, or the page before `before_seq` appended to what is shown.
    fn load(&mut self, before_seq: Option<u64>, cx: &mut Context<Self>) {
        let core = Services::core(cx);
        let page = Services::call(cx, async move { core.audit.tail(PAGE, before_seq).await });
        self._loading = Some(cx.spawn(async move |this, cx| {
            let loaded = page.await;
            let _gone = this.update(cx, |this, cx| {
                match loaded {
                    Ok(page) => {
                        this.has_more = page.len() == PAGE;
                        if before_seq.is_some() {
                            this.entries.extend(page);
                        } else {
                            this.entries = page;
                        }
                    }
                    Err(error) => tracing::debug!(%error, "audit log unavailable"),
                }
                cx.notify();
            });
        }));
    }

    fn verify(&mut self, cx: &mut Context<Self>) {
        let core = Services::core(cx);
        let check = Services::call(cx, async move { core.audit.verify().await });
        self._loading = Some(cx.spawn(async move |this, cx| {
            let result: KResult<AuditVerification> = check.await;
            let _gone = this.update(cx, |this, cx| {
                this.verification = Some(verification_text(result));
                cx.notify();
            });
        }));
    }

    fn render_entry(&self, entry: &AuditEntry, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let directory = self.directory.read(cx);
        let record = &entry.record;
        let hosts = record
            .hosts
            .iter()
            .map(|id| {
                directory
                    .host(*id)
                    .map_or_else(|| id.to_string(), |host| escape_hidden(&host.label))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let refused = !matches!(
            record.outcome,
            AuditOutcome::Ok | AuditOutcome::ApprovedByUser
        );
        h_flex()
            .gap_3()
            .py_1()
            .text_xs()
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(record.at.format("%Y-%m-%d %H:%M:%S").to_string()),
            )
            .child(div().flex_none().child(escape_hidden(&record.client)))
            .child(div().flex_none().child(escape_hidden(&record.tool)))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(hosts),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .child(escape_hidden(&record.args_summary)),
            )
            .child(
                div()
                    .flex_none()
                    .when(refused, |cell| cell.text_color(theme.danger))
                    .child(outcome_text(&record.outcome)),
            )
            .into_any_element()
    }
}

impl Render for AuditView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = self
            .entries
            .iter()
            .map(|entry| self.render_entry(entry, cx))
            .collect();
        let last_seq = self.entries.last().map(|entry| entry.seq);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("audit-verify")
                            .label(t!("audit.verify").into_owned())
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.verify(cx))),
                    )
                    .when_some(self.verification.clone(), |row, text| {
                        row.child(div().text_sm().child(text))
                    }),
            )
            .when(rows.is_empty(), |list| {
                list.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(t!("audit.empty").into_owned()),
                )
            })
            .children(rows)
            .when(self.has_more, |list| {
                list.child(
                    Button::new("audit-more")
                        .label(t!("audit.more").into_owned())
                        .small()
                        .on_click(cx.listener(move |this, _, _, cx| this.load(last_seq, cx))),
                )
            })
    }
}

/// How a call ended, in the UI's words.
pub fn outcome_text(outcome: &AuditOutcome) -> String {
    match outcome {
        AuditOutcome::Ok => t!("audit.ok"),
        AuditOutcome::Error { .. } => t!("audit.error"),
        AuditOutcome::DeniedByPolicy => t!("audit.denied_by_policy"),
        AuditOutcome::DeniedByUser => t!("audit.denied_by_user"),
        AuditOutcome::ApprovedByUser => t!("audit.approved"),
        AuditOutcome::ApprovalTimedOut => t!("audit.timed_out"),
        AuditOutcome::Cancelled => t!("audit.cancelled"),
    }
    .into_owned()
}

/// The result of the chain check, in the UI's words.
pub fn verification_text(result: KResult<AuditVerification>) -> String {
    match result {
        Ok(AuditVerification::Intact { entries }) => t!("audit.intact", entries = entries),
        Ok(AuditVerification::BrokenAt { seq }) => t!("audit.broken", seq = seq),
        Ok(AuditVerification::Truncated {
            expected_last_seq,
            found_last_seq,
        }) => t!(
            "audit.truncated",
            expected = expected_last_seq,
            found = found_last_seq
        ),
        Err(error) => t!("audit.verify_failed", error = error),
    }
    .into_owned()
}

use super::{journal_row, journal_titles, verification_text};
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::services::{EventHub, HubEvent, Services};
use gpui::{
    AnimationExt as _, AnyElement, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Styled, Subscription, Task, Window,
    container_query, div, prelude::FluentBuilder as _, px, relative,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::model::AuditEntry;
use moorline_api::store::AuditVerification;
use moorline_ui_panels::look::{LINE_WIDTH, bar_note, page_bar, soft_scroll, text_button};
use rust_i18n::t;
use std::time::Duration;

/// Records per page of the journal.
const PAGE: usize = 50;
/// From this width on a record is one line in columns.
const ROOM_FOR_COLUMNS: Pixels = px(820.);
/// How long the checked chain takes to run down the page.
const CHAIN_RUN: Duration = Duration::from_millis(700);

/// What the check of the chain said.
struct Checked {
    text: String,
    intact: bool,
    /// Counts the checks, so the chain runs down the page anew after each.
    run: usize,
}

/// The journal page: the newest audit records (agent calls and the user's permission changes) and
/// a check that nobody edited them.
pub struct JournalView {
    directory: Entity<HostDirectory>,
    entries: Vec<AuditEntry>,
    loaded: bool,
    has_more: bool,
    checked: Option<Checked>,
    focus: FocusHandle,
    _loading: Option<Task<()>>,
    /// On its own: a check must not drop a page that is on its way.
    _checking: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl Focusable for JournalView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl JournalView {
    /// The journal, loading the newest page now and after every new record; `directory` names the
    /// hosts of each record.
    pub fn new(directory: Entity<HostDirectory>, cx: &mut Context<Self>) -> Self {
        let hub = Services::global(cx).events.clone();
        let subscriptions = [
            cx.subscribe(&hub, |this, _: Entity<EventHub>, event: &HubEvent, cx| {
                if matches!(
                    event,
                    HubEvent::Core(CoreEvent::AuditAppended(_)) | HubEvent::Resync
                ) {
                    this.load(None, cx);
                }
            }),
            cx.subscribe(&directory, |_, _, _: &DirectoryChanged, cx| cx.notify()),
        ];
        let mut view = Self {
            directory,
            entries: Vec::new(),
            loaded: false,
            has_more: false,
            checked: None,
            focus: cx.focus_handle(),
            _loading: None,
            _checking: None,
            _subscriptions: subscriptions,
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
                this.loaded = true;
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
        self._checking = Some(cx.spawn(async move |this, cx| {
            let result: KResult<AuditVerification> = check.await;
            let _gone = this.update(cx, |this, cx| {
                this.checked = Some(Checked {
                    intact: matches!(result, Ok(AuditVerification::Intact { .. })),
                    text: verification_text(result),
                    run: this.checked.as_ref().map_or(0, |checked| checked.run + 1),
                });
                cx.notify();
            });
        }));
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let verify = text_button("audit-verify", t!("audit.verify").into_owned())
            .on_click(cx.listener(|this, _, _, cx| this.verify(cx)));
        let danger = cx.theme().danger;
        let result = self.checked.as_ref().map(|checked| {
            bar_note(checked.text.clone(), cx).when(!checked.intact, |note| note.text_color(danger))
        });
        page_bar(cx).child(verify).children(result)
    }

    fn render_entries(&self, columns: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<AnyElement> = (self.entries.iter())
            .map(|entry| journal_row(entry, columns, self.directory.read(cx), cx))
            .collect();
        let empty = rows.is_empty() && self.loaded;
        let last_seq = self.entries.last().map(|entry| entry.seq);
        let records = v_flex()
            .relative()
            .w_full()
            .children(rows)
            .children(self.render_chain(cx));
        let more = text_button("audit-more", t!("audit.more").into_owned())
            .ghost()
            .on_click(cx.listener(move |this, _, _, cx| this.load(last_seq, cx)));
        let nothing = div()
            .p_3()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(t!("audit.empty").into_owned());
        v_flex()
            .size_full()
            .when(columns && !empty, |page| page.child(journal_titles(cx)))
            .child(soft_scroll(
                div()
                    .id("journal-entries")
                    .flex_1()
                    .min_h_0()
                    .child(records)
                    .when(empty, |list| list.child(nothing))
                    .when(self.has_more, |list| list.child(div().p_3().child(more))),
            ))
    }

    /// Every record hangs on the one before it. After a check the line that holds them runs down
    /// the page: green when nothing was touched, red when something was.
    fn render_chain(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let checked = self.checked.as_ref()?;
        let theme = cx.theme();
        let color = if checked.intact {
            theme.success
        } else {
            theme.danger
        };
        let run = gpui::Animation::new(CHAIN_RUN).with_easing(gpui::ease_in_out);
        let line = div()
            .absolute()
            .left_0()
            .top_0()
            .w(LINE_WIDTH)
            .bg(color)
            .with_animation(("audit-chain", checked.run), run, |line, share| {
                line.h(relative(share))
            });
        Some(line)
    }
}

impl Render for JournalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let entries = container_query(move |size, _, cx| {
            let columns = size.width >= ROOM_FOR_COLUMNS;
            view.update(cx, |view, cx| view.render_entries(columns, cx))
        });
        v_flex()
            .id("journal")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .child(self.render_bar(cx))
            .child(div().flex_1().min_h_0().w_full().child(entries))
    }
}

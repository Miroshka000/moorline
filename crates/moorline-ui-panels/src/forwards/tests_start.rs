//! PAN-1: a saved forward started from the panel runs once, under its vault id, against a
//! manager that (like `moorline-forward`) connects the host on `open` and starts the host's
//! saved `auto_start` forwards when it comes online.

use super::ForwardsPanel;
use super::form::ForwardType;
use crate::test_support::{
    click, enter_tokio, init, on_tokio, open, primary, set_text, wait_until,
};
use async_trait::async_trait;
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::forward::{ForwardInfo, ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::ssh::{ConnectOptions, SessionLease};
use moorline_testkit::FakeCore;
use moorline_testkit::FakeForwardManager;
use moorline_testkit::fixtures::ids;
use std::sync::{Arc, Mutex};

/// The fake forward manager plus what the real one does around it: `open` connects the host
/// (and keeps the session), and a host that comes online starts its saved `auto_start` forwards.
struct AutostartForwards {
    fake: Arc<FakeForwardManager>,
    core: Core,
    leases: Mutex<Vec<SessionLease>>,
}

impl AutostartForwards {
    fn install(core: &mut Core) {
        let fake = Arc::new(FakeForwardManager::new(
            core.hosts.clone(),
            core.events.clone(),
        ));
        let manager = Arc::new(Self {
            fake,
            core: core.clone(),
            leases: Mutex::default(),
        });
        let follower = Arc::clone(&manager);
        let mut events = core.events.subscribe();
        on_tokio(async move {
            tokio::spawn(async move {
                while let Ok(event) = events.recv().await {
                    if let CoreEvent::SessionState {
                        host,
                        state: SessionState::Connected,
                        ..
                    } = event
                    {
                        follower.autostart(host).await;
                    }
                }
            });
        });
        core.forwards = manager;
    }

    async fn autostart(&self, host: HostId) {
        let saved = self.core.hosts.forwards().await.unwrap();
        for (id, spec) in saved {
            let listed = self.fake.list().iter().any(|info| info.id == id);
            if spec.host == host && spec.auto_start && !listed {
                let bound_port = self.fake.insert_listening(id, spec);
                let state = ForwardState::Listening { bound_port };
                let _no_listener = self
                    .core
                    .events
                    .send(CoreEvent::ForwardState { forward: id, state });
            }
        }
    }
}

#[async_trait]
impl ForwardManager for AutostartForwards {
    async fn open(&self, spec: ForwardSpec) -> KResult<ForwardId> {
        let options = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = self.core.sessions.connect(spec.host, options).await?;
        self.leases.lock().unwrap().push(lease);
        self.fake.open(spec).await
    }

    async fn close(&self, id: ForwardId) -> KResult<()> {
        self.fake.close(id).await
    }

    fn list(&self) -> Vec<ForwardInfo> {
        self.fake.list()
    }
}

fn panel(cx: &mut TestAppContext) -> (Core, Entity<ForwardsPanel>, &mut VisualTestContext) {
    init(cx);
    let mut core = FakeCore::builder().build().core;
    AutostartForwards::install(&mut core);
    let for_view = core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        ForwardsPanel::new(for_view, None, window, cx)
    });
    wait_until(cx, "the saved forwards", |cx| {
        view.read_with(cx, |view, _| view.rows.len() == 2)
    });
    (core, view, cx)
}

/// Waits until a forward of `host` listens, then until nothing else changes; returns them all.
fn listening(cx: &mut VisualTestContext, core: &Core, host: HostId) -> Vec<ForwardInfo> {
    wait_until(cx, "a forward listens", |_| {
        core.forwards
            .list()
            .iter()
            .any(|info| info.spec.host == host)
    });
    std::thread::sleep(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    core.forwards.list()
}

#[gpui::test]
fn starting_a_saved_auto_start_forward_runs_it_once_under_its_id(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (core, view, cx) = panel(cx);
    let postgres = view.read_with(cx, |view, _| {
        let mut rows = view.rows.iter();
        rows.position(|r| r.saved == Some(ids::POSTGRES_TUNNEL))
    });
    click(cx, &format!("forward-start-{}", postgres.unwrap()));
    let live = listening(cx, &core, ids::DB_1);
    let ids: Vec<ForwardId> = live.iter().map(|info| info.id).collect();
    assert_eq!(
        ids,
        vec![ids::POSTGRES_TUNNEL],
        "one forward, the saved one"
    );
    wait_until(cx, "the row runs", |cx| {
        view.read_with(cx, |view, _| {
            view.rows.len() == 2 && view.rows.iter().any(|r| r.is_running())
        })
    });
    assert!(view.read_with(cx, |view, _| view.notice.is_none()));
}

#[gpui::test]
fn a_new_auto_start_forward_runs_once_under_its_saved_id(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (core, view, cx) = panel(cx);
    view.update_in(cx, |view, window, cx| window.focus(&view.focus, cx));
    cx.simulate_keystrokes(&primary("n"));
    let (host, inputs, form_id) = view.read_with(cx, |view, _| {
        let form = view.form.as_ref().unwrap();
        let inputs = [&form.bind_port, &form.target_host, &form.target_port];
        (form.host.clone(), inputs.map(Clone::clone), form.id)
    });
    host.update_in(cx, |select, window, cx| {
        select.set_selected_value(&ids::WEB_1, window, cx)
    });
    for (input, text) in inputs.iter().zip(["18090", "127.0.0.1", "8080"]) {
        set_text(cx, input, text);
    }
    view.update(cx, |view, _| {
        let form = view.form.as_mut().unwrap();
        form.kind = ForwardType::Local;
        form.auto_start = true;
    });
    click(cx, "forward-submit");
    let live = listening(cx, &core, ids::WEB_1);
    let ids: Vec<ForwardId> = live.iter().map(|info| info.id).collect();
    assert_eq!(ids, vec![form_id], "one forward, under the saved id");
    wait_until(cx, "the form closes", |cx| {
        view.read_with(cx, |view, _| view.form.is_none())
    });
}

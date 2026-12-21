//! The forwards panel on the fake core: saved and running rows, start, stop, add, delete, and a
//! start that fails.

use super::ForwardsPanel;
use super::form::{ForwardField, ForwardType};
use crate::test_support::{
    click, draw_both_themes, enter_tokio, init, on_tokio, open, primary, set_text, wait_until,
};
use async_trait::async_trait;
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardManager, ForwardSpec};
use moorline_api::ids::ForwardId;
use moorline_api::{KError, KResult};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;
use std::sync::Arc;

fn panel(cx: &mut TestAppContext, core: Core) -> (Entity<ForwardsPanel>, &mut VisualTestContext) {
    init(cx);
    let (view, cx) = open(cx, move |window, cx| {
        ForwardsPanel::new(core, None, window, cx)
    });
    wait_until(cx, "the saved forwards", |cx| {
        view.read_with(cx, |view, _| view.rows.len() == 2)
    });
    (view, cx)
}

fn running(cx: &mut VisualTestContext, view: &Entity<ForwardsPanel>, label: &str) -> bool {
    view.read_with(cx, |view, _| {
        view.rows
            .iter()
            .find(|row| row.spec.label.as_deref() == Some(label))
            .is_some_and(|row| row.is_running())
    })
}

/// Ctrl+N with the panel focused, like the user opens the form.
fn open_form(cx: &mut VisualTestContext, view: &Entity<ForwardsPanel>) {
    view.update_in(cx, |view, window, cx| window.focus(&view.focus, cx));
    cx.simulate_keystrokes(&primary("n"));
    assert!(view.read_with(cx, |view, _| view.form.is_some()));
}

/// A local forward from `port` to 127.0.0.1:8080 on `web-1`, named `label`.
fn fill_form(cx: &mut VisualTestContext, view: &Entity<ForwardsPanel>, port: &str, label: &str) {
    let (host, inputs) = view.read_with(cx, |view, _| {
        let form = view.form.as_ref().unwrap();
        let inputs = [
            &form.bind_port,
            &form.target_host,
            &form.target_port,
            &form.label,
        ];
        (form.host.clone(), inputs.map(Clone::clone))
    });
    host.update_in(cx, |select, window, cx| {
        select.set_selected_value(&ids::WEB_1, window, cx)
    });
    for (input, text) in inputs.iter().zip([port, "127.0.0.1", "8080", label]) {
        set_text(cx, input, text);
    }
    view.update(cx, |view, _| {
        view.form.as_mut().unwrap().kind = ForwardType::Local
    });
}

/// Saved forwards named `label`.
fn saved_named(core: &Core, label: &'static str) -> Vec<(ForwardId, ForwardSpec)> {
    let store = core.hosts.clone();
    let saved = on_tokio(async move { store.forwards().await }).unwrap();
    (saved.into_iter())
        .filter(|(_, spec)| spec.label.as_deref() == Some(label))
        .collect()
}

#[gpui::test]
fn saved_forwards_show_whether_they_run_and_toggle(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = FakeCore::builder().build();
    let (view, cx) = panel(cx, fake.core.clone());
    assert!(running(cx, &view, "postgres"), "auto-started with the host");
    assert!(!running(cx, &view, "socks"));
    let socks = view.read_with(cx, |view, _| {
        let row = view
            .rows
            .iter()
            .position(|r| r.spec.label.as_deref() == Some("socks"));
        row.unwrap()
    });
    click(cx, &format!("forward-start-{socks}"));
    wait_until(cx, "socks runs", |cx| running(cx, &view, "socks"));
    let postgres = view.read_with(cx, |view, _| {
        let row = view
            .rows
            .iter()
            .position(|r| r.saved == Some(ids::POSTGRES_TUNNEL));
        row.unwrap()
    });
    click(cx, &format!("forward-stop-{postgres}"));
    wait_until(cx, "postgres stops", |cx| !running(cx, &view, "postgres"));
    assert_eq!(
        view.read_with(cx, |view, _| view.rows.len()),
        2,
        "stopped forwards stay listed"
    );
}

#[gpui::test]
fn a_new_forward_is_checked_saved_started_and_deleted(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = FakeCore::builder().build();
    let (view, cx) = panel(cx, fake.core.clone());
    open_form(cx, &view);
    click(cx, "forward-submit");
    let errors = view.read_with(cx, |view, _| view.form.as_ref().unwrap().errors.clone());
    assert!(errors.contains(&ForwardField::Host) && errors.contains(&ForwardField::BindPort));
    draw_both_themes(cx);
    fill_form(cx, &view, "18080", "p10-web");
    cx.simulate_keystrokes(&primary("s"));
    wait_until(cx, "the new forward runs", |cx| {
        running(cx, &view, "p10-web")
    });
    assert!(view.read_with(cx, |view, _| view.form.is_none()));
    let saved = saved_named(&fake.core, "p10-web");
    let [(id, spec)] = saved.as_slice() else {
        panic!("saved once: {saved:?}");
    };
    assert_eq!(spec.host, ids::WEB_1);
    assert!(matches!(
        spec.kind,
        ForwardKind::Local {
            bind_port: 18080,
            target_port: 8080,
            ..
        }
    ));
    let place = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            view.rows.iter().position(|row| row.saved == Some(*id))
        })
    };
    // It runs before the list has read it back from the vault.
    wait_until(cx, "the saved forward in the list", |cx| {
        place(cx).is_some()
    });
    let index = place(cx).unwrap();
    click(cx, &format!("forward-delete-{index}"));
    click(cx, &format!("forward-delete-{index}-yes"));
    wait_until(cx, "the forward is gone", |cx| {
        view.read_with(cx, |view, _| {
            view.rows
                .iter()
                .all(|r| r.spec.label.as_deref() != Some("p10-web"))
        })
    });
}

/// A forward manager whose listeners never start: the port is taken.
struct PortTaken;

#[async_trait]
impl ForwardManager for PortTaken {
    async fn open(&self, _: ForwardSpec) -> KResult<ForwardId> {
        Err(KError::Io("127.0.0.1:18081: address already in use".into()))
    }

    async fn close(&self, id: ForwardId) -> KResult<()> {
        Err(KError::NotFound(format!("forward {id}")))
    }

    fn list(&self) -> Vec<ForwardInfo> {
        Vec::new()
    }
}

#[gpui::test]
fn trying_again_after_a_failed_start_saves_the_forward_once(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = FakeCore::builder().build();
    let mut core = fake.core.clone();
    core.forwards = Arc::new(PortTaken);
    let (view, cx) = panel(cx, core);
    open_form(cx, &view);
    fill_form(cx, &view, "18081", "p10-busy");
    for attempt in 1..=2 {
        click(cx, "forward-submit");
        wait_until(cx, "the failed start", |cx| {
            view.read_with(cx, |view, _| {
                view.notice.is_some() && view.form.as_ref().is_some_and(|f| !f.submitting)
            })
        });
        let saved = saved_named(&fake.core, "p10-busy");
        assert_eq!(saved.len(), 1, "attempt {attempt}: {saved:?}");
    }
    assert!(
        view.read_with(cx, |view, _| view.form.is_some()),
        "the form stays open"
    );
}

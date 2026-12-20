//! The docker panel on the fake core: lists, logs, confirmed actions, a host without docker.

use super::DockerPanel;
use super::command::{self, LOG_LINES};
use super::view::{Danger, DockerTab};
use crate::test_support::{draw_both_themes, enter_tokio, init, open, wait_until};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::agent::ContainerAction;
use moorline_api::ids::HostId;
use moorline_api::shell::DockerName;
use moorline_testkit::fixtures::ids;
use moorline_testkit::{CannedOutput, FakeCore};

const PS: &str = r#"{"ID":"3f2a9c01b7d4","Names":"shop-web-1","Image":"ghcr.io/acme/shop:1.4.2","State":"running","Status":"Up 3 hours","Ports":"0.0.0.0:8080->80/tcp","Labels":"com.docker.compose.project=shop"}
{"ID":"a91b4e7f0c12","Names":"web-1-migrate","Image":"ghcr.io/acme/shop:1.4.2","State":"exited","Status":"Exited (0) 2 days ago","Ports":"","Labels":""}"#;
const IMAGES: &str = r#"{"ID":"sha256:4b1f9a2c","Repository":"ghcr.io/acme/shop","Tag":"1.4.2","Size":"182MB","CreatedAt":"2026-12-18 14:02:11 +0000 UTC"}"#;

fn panel(
    cx: &mut TestAppContext,
    host: HostId,
) -> (FakeCore, Entity<DockerPanel>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let answer =
        |command: String, output: CannedOutput| fake.exec.set(Some(ids::WEB_1), &command, output);
    answer(
        command::list_containers().unwrap(),
        CannedOutput::stdout(PS),
    );
    answer(
        command::list_images().unwrap(),
        CannedOutput::stdout(IMAGES),
    );
    let web = DockerName::new("shop-web-1").unwrap();
    answer(
        command::logs(&web, LOG_LINES).unwrap(),
        CannedOutput::stdout("GET / 200\n"),
    );
    // The daemon's answer proves the exact command line went out.
    answer(
        command::container_action(&ContainerAction::Stop, &web).unwrap(),
        CannedOutput::stderr("Error response from daemon: p10 stop answer\n", 1),
    );
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        DockerPanel::new(core, host, window, cx)
    });
    (fake, view, cx)
}

#[gpui::test]
fn containers_and_images_are_listed_and_logs_shown(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_until(cx, "the lists", |cx| {
        view.read_with(cx, |view, _| {
            view.containers.len() == 2 && view.images.len() == 1
        })
    });
    let project = view.read_with(cx, |view, _| view.containers[0].compose_project.clone());
    assert_eq!(project.as_deref(), Some("shop"));
    view.update(cx, |view, cx| view.show_logs("shop-web-1".into(), cx));
    wait_until(cx, "the logs", |cx| {
        view.read_with(cx, |view, _| {
            view.logs
                .as_ref()
                .is_some_and(|logs| logs.text == "GET / 200\n")
        })
    });
    draw_both_themes(cx);
    view.update(cx, |view, cx| view.set_tab(DockerTab::Images, cx));
    draw_both_themes(cx);
    assert_eq!(view.read_with(cx, |view, _| view.row_count()), 1);
}

#[gpui::test]
fn stopping_a_container_asks_first(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_until(cx, "the lists", |cx| {
        view.read_with(cx, |view, _| view.containers.len() == 2)
    });
    view.update(cx, |view, cx| {
        view.container_action("shop-web-1".into(), ContainerAction::Stop, false, cx)
    });
    assert!(matches!(
        view.read_with(cx, |view, _| view.danger.clone()),
        Some(Danger::Container {
            action: ContainerAction::Stop,
            ..
        })
    ));
    draw_both_themes(cx);
    view.update(cx, |view, cx| {
        view.container_action("shop-web-1".into(), ContainerAction::Stop, true, cx)
    });
    wait_until(cx, "the daemon's answer to the stop", |cx| {
        view.read_with(cx, |view, _| {
            view.notice
                .as_ref()
                .is_some_and(|notice| notice.text.contains("p10 stop answer"))
        })
    });
    assert!(view.read_with(cx, |view, _| view.danger.is_none()));
}

#[gpui::test]
fn a_host_without_docker_says_so(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::DB_1);
    wait_until(cx, "the missing docker", |cx| {
        view.read_with(cx, |view, _| view.missing)
    });
    assert!(view.read_with(cx, |view, _| view.notice.is_none()));
}

#[gpui::test]
fn names_from_the_server_never_reach_a_command_unchecked(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_until(cx, "the lists", |cx| {
        view.read_with(cx, |view, _| view.containers.len() == 2)
    });
    view.update(cx, |view, cx| {
        view.container_action("x; reboot".into(), ContainerAction::Start, false, cx)
    });
    let notice = view.read_with(cx, |view, _| view.notice.clone());
    assert!(
        notice.is_some(),
        "an invalid name is refused before anything runs"
    );
}

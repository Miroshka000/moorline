//! The docker panel on the fake core, driven by clicks: lists, logs, confirmed actions, pulling
//! and removing images, a host without docker (and docker arriving later).

use super::DockerPanel;
use super::command::{self, LOG_LINES};
use super::view::Danger;
use crate::common::NoticeKind;
use crate::test_support::{click, draw_both_themes, enter_tokio, init, open, wait_until};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::agent::ContainerAction;
use moorline_api::ids::HostId;
use moorline_api::shell::{DockerName, ImageRef};
use moorline_testkit::fixtures::ids;
use moorline_testkit::{CannedOutput, FakeCore};

const PS: &str = r#"{"ID":"3f2a9c01b7d4","Names":"shop-web-1","Image":"ghcr.io/acme/shop:1.4.2","State":"running","Status":"Up 3 hours","Ports":"0.0.0.0:8080->80/tcp","Labels":"com.docker.compose.project=shop"}
{"ID":"a91b4e7f0c12","Names":"web-1-migrate","Image":"ghcr.io/acme/shop:1.4.2","State":"exited","Status":"Exited (0) 2 days ago","Ports":"","Labels":""}"#;
const IMAGES: &str = r#"{"ID":"sha256:4b1f9a2c","Repository":"ghcr.io/acme/shop","Tag":"1.4.2","Size":"182MB","CreatedAt":"2026-12-18 14:02:11 +0000 UTC"}"#;
const PULLED: &str = "nginx:1.29";

/// Teaches `host` the panel's commands; the daemon's error answers prove the exact command line
/// went out.
fn seed_docker(fake: &FakeCore, host: HostId) {
    let answer = |command: String, output| fake.exec.set(Some(host), &command, output);
    answer(
        command::list_containers().unwrap(),
        CannedOutput::stdout(PS),
    );
    answer(
        command::list_images().unwrap(),
        CannedOutput::stdout(IMAGES),
    );
    let web = DockerName::new("shop-web-1").unwrap();
    let logs = command::logs(&web, LOG_LINES).unwrap();
    answer(logs, CannedOutput::stdout("GET / 200\n"));
    let stop = command::container_action(&ContainerAction::Stop, &web).unwrap();
    let daemon = |what: &str| format!("Error response from daemon: {what}\n");
    answer(stop, CannedOutput::stderr(daemon("p10 stop answer"), 1));
    let pull = command::pull_image(&ImageRef::new(PULLED).unwrap()).unwrap();
    answer(
        pull,
        CannedOutput::stdout("Status: Downloaded newer image\n"),
    );
    let shop = ImageRef::new("ghcr.io/acme/shop:1.4.2").unwrap();
    let rmi = command::remove_image(&shop).unwrap();
    answer(rmi, CannedOutput::stderr(daemon("p10 rmi answer"), 1));
}

fn panel(
    cx: &mut TestAppContext,
    host: HostId,
) -> (FakeCore, Entity<DockerPanel>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    seed_docker(&fake, ids::WEB_1);
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        DockerPanel::new(core, host, window, cx)
    });
    (fake, view, cx)
}

fn wait_for_lists(cx: &mut VisualTestContext, view: &Entity<DockerPanel>) {
    wait_until(cx, "the lists", |cx| {
        view.read_with(cx, |view, _| {
            view.containers.len() == 2 && view.images.len() == 1
        })
    });
}

fn wait_for_notice(cx: &mut VisualTestContext, view: &Entity<DockerPanel>, text: &str) {
    wait_until(cx, text, |cx| {
        view.read_with(cx, |view, _| {
            view.notice.as_ref().is_some_and(|n| n.text.contains(text))
        })
    });
}

#[gpui::test]
fn containers_and_images_are_listed_and_logs_shown(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_for_lists(cx, &view);
    let project = view.read_with(cx, |view, _| view.containers[0].compose_project.clone());
    assert_eq!(project.as_deref(), Some("shop"));
    click(cx, "container-logs-0");
    wait_until(cx, "the logs", |cx| {
        view.read_with(cx, |view, _| {
            view.logs
                .as_ref()
                .is_some_and(|logs| logs.text == "GET / 200\n")
        })
    });
    draw_both_themes(cx);
    click(cx, "docker-tab-images");
    draw_both_themes(cx);
    assert_eq!(view.read_with(cx, |view, _| view.row_count()), 1);
}

#[gpui::test]
fn stopping_a_container_asks_first(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_for_lists(cx, &view);
    click(cx, "container-Stop-0");
    assert!(matches!(
        view.read_with(cx, |view, _| view.danger.clone()),
        Some(Danger::Container {
            action: ContainerAction::Stop,
            ..
        })
    ));
    draw_both_themes(cx);
    click(cx, "docker-danger-yes");
    wait_for_notice(cx, &view, "p10 stop answer");
    assert!(view.read_with(cx, |view, _| view.danger.is_none()));
}

#[gpui::test]
fn images_are_pulled_and_removed_from_the_images_tab(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_for_lists(cx, &view);
    click(cx, "docker-tab-images");
    let input = view.read_with(cx, |view, _| view.pull_input.clone());
    input.update_in(cx, |input, window, cx| input.focus(window, cx));
    cx.simulate_input(PULLED);
    click(cx, "image-pull");
    wait_until(cx, "the pull", |cx| {
        view.read_with(cx, |view, _| {
            !view.loading
                && view
                    .notice
                    .as_ref()
                    .is_some_and(|n| n.kind == NoticeKind::Info && !n.text.contains(PULLED))
        })
    });
    click(cx, "image-remove-0");
    assert!(matches!(
        view.read_with(cx, |view, _| view.danger.clone()),
        Some(Danger::RemoveImage(image)) if image == "ghcr.io/acme/shop:1.4.2"
    ));
    click(cx, "docker-danger-yes");
    wait_for_notice(cx, &view, "p10 rmi answer");
}

#[gpui::test]
fn a_host_without_docker_says_so_until_docker_appears(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, cx) = panel(cx, ids::DB_1);
    wait_until(cx, "the missing docker", |cx| {
        view.read_with(cx, |view, _| view.missing)
    });
    assert!(view.read_with(cx, |view, _| view.notice.is_none()));
    draw_both_themes(cx);
    // Docker is installed, but the user may not talk to its daemon: both lists say so.
    let denied = "permission denied while trying to connect to the docker daemon";
    for list in [command::list_containers(), command::list_images()] {
        let answer = CannedOutput::stderr(format!("{denied}\n"), 1);
        fake.exec.set(Some(ids::DB_1), &list.unwrap(), answer);
    }
    click(cx, "docker-refresh");
    wait_for_notice(cx, &view, denied);
    assert!(
        !view.read_with(cx, |view, _| view.missing),
        "docker answered"
    );
    seed_docker(&fake, ids::DB_1);
    click(cx, "docker-refresh");
    wait_for_lists(cx, &view);
    assert!(!view.read_with(cx, |view, _| view.missing));
}

#[gpui::test]
fn names_from_the_server_never_reach_a_command_unchecked(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_for_lists(cx, &view);
    view.update(cx, |view, cx| {
        view.container_action("x; reboot".into(), ContainerAction::Start, false, cx)
    });
    let notice = view.read_with(cx, |view, _| view.notice.clone());
    assert!(
        notice.is_some(),
        "an invalid name is refused before anything runs"
    );
}

#[gpui::test]
fn a_name_that_is_not_an_image_keeps_what_was_typed(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx, ids::WEB_1);
    wait_for_lists(cx, &view);
    click(cx, "docker-tab-images");
    let input = view.read_with(cx, |view, _| view.pull_input.clone());
    input.update_in(cx, |input, window, cx| input.focus(window, cx));
    cx.simulate_input("nginx; reboot");
    click(cx, "image-pull");
    let typed = input.read_with(cx, |input, _| input.value().to_string());
    assert_eq!(typed, "nginx; reboot", "the text stays to be fixed");
    let notice = view.read_with(cx, |view, _| view.notice.clone()).unwrap();
    assert_eq!(notice.kind, NoticeKind::Error, "{notice:?}");
}

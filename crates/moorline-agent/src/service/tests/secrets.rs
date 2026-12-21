//! Secrets stay hidden whatever piece of a file or an output the model asks for: a cursor it
//! picks itself, a page or chunk edge inside a value, bytes that are not UTF-8.

use super::hosts_exec::wait_job;
use super::rig::Rig;
use crate::output::REDACTED;
use moorline_api::agent::{DEFAULT_RESULT_BYTES, ToolName};
use moorline_testkit::ScriptedApprover;
use moorline_testkit::fixtures::ids;
use serde_json::{Value, json};

/// Parts of the fake secrets below that must never show.
const LEAKS: &[&str] = &[
    "hunter",
    "nter2",
    "er2job",
    "s3cr3t",
    "cr3t@",
    "0123456789abcdef",
    "uvwxyzAB",
];

fn leaked(text: &str) -> Option<&'static str> {
    let shown = text.replace(REDACTED, "");
    LEAKS.iter().copied().find(|part| shown.contains(part))
}

async fn read_at(rig: &Rig, path: &str, cursor: &str) -> Value {
    let req = json!({"host": "web-1", "path": path, "cursor": cursor, "max_lines": 2});
    rig.call("t", ToolName::FsRead, req).await.unwrap()
}

#[tokio::test]
async fn no_cursor_into_a_file_shows_part_of_a_secret() {
    let rig = Rig::new();
    let path = "/home/deploy/app/.env.local";
    let file = "APP=web\nDB_PASSWORD=hunter2\nDATABASE_URL=postgres://app:s3cr3t@db/app\n\
                GITHUB_TOKEN=ghp_0123456789abcdefghijklmnopqrstuvwxyzAB\nPORT=80\n";
    rig.fake
        .fs_world
        .write_file(ids::WEB_1, path, file.as_bytes().to_vec())
        .unwrap();
    for at in 0..file.len() {
        let page = read_at(&rig, path, &format!("{at}:0")).await;
        let content = page["content"].as_str().unwrap();
        assert_eq!(leaked(content), None, "cursor {at}: {content:?}");
    }
}

#[tokio::test]
async fn a_page_that_is_not_utf8_is_not_sent_as_base64_with_a_secret() {
    let rig = Rig::new();
    let path = "/home/deploy/app/latin1.env";
    let file = b"NAME=caf\xe9\nDB_PASSWORD=hunter2\n".to_vec();
    rig.fake
        .fs_world
        .write_file(ids::WEB_1, path, file)
        .unwrap();
    let page = read_at(&rig, path, "0:0").await;
    assert_eq!(page["is_base64"], false, "{page}");
    assert_eq!(leaked(page["content"].as_str().unwrap()), None, "{page}");
    assert!(page["sha256"].is_null());
}

/// Runs `cat` with `input` as a job on a host that needs no approval, and waits for its end.
async fn cat_job(rig: &Rig, input: &str) -> Value {
    let exec =
        json!({"host": "staging", "command": "cat", "stdin": input, "background_after_secs": 0});
    let started = rig.call("t", ToolName::Exec, exec).await.unwrap();
    let job = started["job"].clone();
    wait_job(rig, "t", &job).await;
    job
}

async fn stdout_from(rig: &Rig, job: &Value, from: usize) -> Value {
    let req = json!({"job": job, "stdout_from": from});
    rig.call("t", ToolName::JobStatus, req).await.unwrap()
}

#[tokio::test]
async fn no_cursor_into_a_job_shows_part_of_a_secret() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let input = "start\nDB_PASSWORD=hunter2job\nend\n";
    let job = cat_job(&rig, input).await;
    for from in 0..input.len() {
        let status = stdout_from(&rig, &job, from).await;
        let text = status["stdout"].as_str().unwrap();
        assert_eq!(leaked(text), None, "from {from}: {text:?}");
    }
}

#[tokio::test]
async fn a_chunk_edge_inside_a_value_hides_both_halves() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let pad = "x".repeat(DEFAULT_RESULT_BYTES - 15);
    let input = format!("{pad}\nDB_PASSWORD=hunter2job\nnext line\n");
    let job = cat_job(&rig, &input).await;
    let first = stdout_from(&rig, &job, 0).await;
    let next = first["stdout_next"].as_u64().unwrap() as usize;
    assert!(next < input.len(), "the output takes two chunks");
    let second = stdout_from(&rig, &job, next).await;
    for chunk in [&first, &second] {
        let text = chunk["stdout"].as_str().unwrap();
        assert_eq!(
            leaked(text),
            None,
            "{}",
            &text[text.len().saturating_sub(80)..]
        );
    }
    assert!(second["stdout"].as_str().unwrap().ends_with("next line\n"));
}

#[tokio::test]
async fn the_fixture_env_file_shows_no_part_of_its_password_from_any_cursor() {
    let rig = Rig::new();
    let path = "/home/deploy/app/.env";
    let size = read_at(&rig, path, "0:0").await["total_size"]
        .as_u64()
        .unwrap();
    for at in 0..size {
        let page = read_at(&rig, path, &format!("{at}:0")).await;
        let content = page["content"].as_str().unwrap();
        assert_eq!(leaked(content), None, "cursor {at}: {content:?}");
    }
}

#[tokio::test]
async fn compose_config_hides_the_values_it_fills_in() {
    let rig = Rig::new();
    let yaml = "services:\n  db:\n    environment:\n      POSTGRES_PASSWORD: hunter2\n      \
                POSTGRES_USER: app\n    image: postgres:16\n";
    rig.answer(
        &[
            "/bin/sh",
            "-c",
            "cd -- \"$1\" && shift && exec \"$@\"",
            "sh",
            "/srv/www",
            "docker",
            "compose",
            "config",
        ],
        moorline_testkit::CannedOutput::stdout(yaml),
    );
    let req = json!({"host": "web-1", "project_dir": "/srv/www", "action": "config"});
    let done = rig.call("t", ToolName::DockerCompose, req).await.unwrap();
    let stdout = done["stdout"].as_str().unwrap();
    assert_eq!(leaked(stdout), None, "{stdout}");
    assert!(stdout.contains("POSTGRES_USER: app") && stdout.contains(REDACTED));
}

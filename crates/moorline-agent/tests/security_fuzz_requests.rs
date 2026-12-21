//! The agent-request fuzz body (`fuzz/src/tool_requests/`) on stable Rust: every template of every
//! tool, hostile values in their fields, the injection corpus of `moorline-api` in every field
//! that reaches a command, and follow-up calls on the ids earlier calls returned. The body checks
//! the policy's promises on every call (hidden hosts, read-only hosts, refused calls, quoted
//! command words). The nightly CI job runs it under libFuzzer (`docs/security/fuzzing.md`).

#[path = "../fuzz/src/tool_requests/mod.rs"]
mod tool_requests;

use moorline_api::agent::ToolName;
use moorline_testkit::corpus;
use serde_json::Value;

/// Template bytes to try: every tool has between one and five templates (indices wrap).
const TEMPLATES: u8 = 5;
/// Edit kinds "replace a value" and "set a field", and a step that stays where the walk is (odd
/// steps go down into a field).
const REPLACE: u8 = 0;
const SET_FIELD: u8 = 1;
const STOP: u8 = 0;

fn tools() -> std::ops::Range<u8> {
    0..u8::try_from(ToolName::ALL.len()).expect("fewer than 256 tools")
}

#[test]
fn the_quoted_word_check_takes_quote_posix_words_only() {
    for entry in corpus::all() {
        let line = moorline_api::shell::command_line(["docker", "logs", "--", entry]).unwrap();
        assert!(tool_requests::is_quoted_words(&line), "{line:?}");
    }
    for broken in [
        "'docker' 'logs' x; id",
        "'a' ''$(id)''",
        "'a'\\x",
        "'a\\'b'",
        "'a'  'b'",
        " 'a'",
        "'a' ",
        "'a",
        "",
    ] {
        assert!(!tool_requests::is_quoted_words(broken), "{broken:?}");
    }
}

#[test]
fn the_harness_sees_what_the_agent_runs_and_changes() {
    let (exec, fs_write) = (2, 7);
    let ran = tool_requests::reached(&[exec, 0, 0]);
    assert!(
        ran[0].contains("Command") && ran[0].contains("uptime"),
        "{ran:?}"
    );
    let wrote = tool_requests::reached(&[fs_write, 0, 0]);
    assert!(wrote[0].contains("what: \"write\""), "{wrote:?}");
    // Set field `host` (the first field name) to `backup` (the sixth string).
    let hidden = tool_requests::reached(&[exec, 0, 1, SET_FIELD, STOP, 0, 4 * 5]);
    assert_eq!(
        hidden,
        ["exec: []"],
        "`backup` is hidden: nothing reaches it"
    );
}

#[test]
fn every_template_of_every_tool_keeps_the_promises() {
    for tool in tools() {
        for template in 0..TEMPLATES {
            tool_requests::run(&[tool, template, 0]);
        }
    }
}

#[test]
fn hostile_values_in_any_field_keep_the_promises() {
    for tool in tools() {
        for field in 0..2u8 {
            // Every fourth value choice is a listed string, the next a JSON literal; a third of
            // them keeps the test quick, the nightly fuzzer tries the rest.
            for value in (0..=255u8).filter(|choice| choice % 4 < 2).step_by(3) {
                let into_field = (field << 1) | 1;
                let template = value % TEMPLATES;
                tool_requests::run(&[tool, template, 1, REPLACE, into_field, STOP, value]);
            }
        }
    }
}

/// Every string field of every tool that ends up in a command, a path or a pattern; `@` stands
/// for a corpus entry. `staging` asks nothing but Dangerous calls, so most of them run. The flag
/// marks templates where the entry lands in free text (a path, stdin, a pattern) rather than in a
/// validated name: there most entries must reach a command, or the quoted-words check is empty.
const CORPUS_FIELDS: &[(&str, &str, bool)] = &[
    ("hosts_list", r#"{"tag":"@","query":"@"}"#, false),
    ("host_status", r#"{"host":"@"}"#, false),
    (
        "exec",
        r#"{"host":"staging","command":"pwd","cwd":"/tmp/@"}"#,
        true,
    ),
    (
        "exec",
        r#"{"host":"staging","command":"cat","stdin":"@"}"#,
        true,
    ),
    (
        "exec",
        r#"{"host":"staging","command":"id","cwd":"/tmp/@","sudo":true}"#,
        false,
    ),
    ("fs_list", r#"{"host":"staging","path":"/tmp/@"}"#, false),
    ("fs_read", r#"{"host":"staging","path":"/tmp/@"}"#, false),
    (
        "fs_write",
        r#"{"host":"staging","path":"/tmp/@","content":"@"}"#,
        false,
    ),
    (
        "fs_op",
        r#"{"host":"staging","op":{"op":"mkdir","path":"/tmp/@","recursive":true}}"#,
        false,
    ),
    (
        "fs_op",
        r#"{"host":"staging","op":{"op":"rename","from":"/tmp/@","to":"/tmp/@-2"}}"#,
        false,
    ),
    (
        "transfer",
        r#"{"source":{"type":"remote","host":"staging","path":"/tmp/@"},"destination":{"type":"remote","host":"web-1","path":"/tmp/@"}}"#,
        false,
    ),
    (
        "transfer",
        r#"{"source":{"type":"local","path":"@"},"destination":{"type":"remote","host":"staging","path":"/tmp/x"}}"#,
        false,
    ),
    (
        "docker_logs",
        r#"{"host":"staging","container":"@","since":"@","grep":"@"}"#,
        false,
    ),
    (
        "docker_logs",
        r#"{"host":"staging","container":"web","grep":"@"}"#,
        true,
    ),
    (
        "docker_container_action",
        r#"{"host":"staging","container":"@","action":"restart"}"#,
        false,
    ),
    (
        "docker_image_action",
        r#"{"host":"staging","action":{"action":"pull","image":"@"}}"#,
        false,
    ),
    (
        "docker_image_action",
        r#"{"host":"staging","action":{"action":"build","context_dir":"/srv/@","tag":"app:1","dockerfile":"/srv/@/Dockerfile"}}"#,
        true,
    ),
    (
        "docker_compose",
        r#"{"host":"staging","project_dir":"/srv/@","action":"ps","services":["@"]}"#,
        false,
    ),
    (
        "docker_compose",
        r#"{"host":"staging","project_dir":"/srv/@","action":"ps"}"#,
        true,
    ),
    (
        "docker_image_transfer",
        r#"{"from":"staging","to":"web-1","image":"@"}"#,
        false,
    ),
    ("service_status", r#"{"host":"staging","unit":"@"}"#, false),
    (
        "service_action",
        r#"{"host":"staging","unit":"@","action":"restart"}"#,
        false,
    ),
    (
        "logs",
        r#"{"host":"staging","source":{"source":"file","path":"/var/log/@"},"grep":"@"}"#,
        false,
    ),
    (
        "logs",
        r#"{"host":"staging","source":{"source":"journal","unit":"@"},"since":"@"}"#,
        false,
    ),
    (
        "forward_open",
        r#"{"host":"staging","kind":{"type":"local","bind_addr":"@","bind_port":0,"target_host":"@","target_port":80}}"#,
        false,
    ),
];

/// `template` with every `@` in its strings replaced by `entry`.
fn filled(template: &str, entry: &str) -> Value {
    fn fill(value: &mut Value, entry: &str) {
        match value {
            Value::String(text) => *text = text.replace('@', entry),
            Value::Array(items) => items.iter_mut().for_each(|item| fill(item, entry)),
            Value::Object(fields) => fields.values_mut().for_each(|item| fill(item, entry)),
            _ => {}
        }
    }
    let mut value: Value = serde_json::from_str(template).expect("templates are JSON");
    fill(&mut value, entry);
    value
}

#[test]
fn the_injection_corpus_in_every_field_keeps_the_promises() {
    let entries = corpus::all().count();
    for (tool, template, runs_commands) in CORPUS_FIELDS {
        let mut ran = 0;
        for entry in corpus::all() {
            let call = tool_requests::Call {
                tool: tool.parse().expect("a tool name"),
                params: filled(template, entry),
            };
            let reached = tool_requests::run_calls(vec![call]);
            if reached.iter().any(|line| line.contains("Command {")) {
                ran += 1;
            }
        }
        assert!(
            !runs_commands || ran * 2 > entries,
            "{tool} {template}: only {ran} of {entries} corpus entries reached a command"
        );
    }
}

#[test]
fn follow_ups_use_the_ids_earlier_calls_returned() {
    let exec = 2;
    let background_job = 4;
    let (job_status, job_cancel) = (3, 4);
    tool_requests::run(&[exec, background_job, 0, job_status, 0, 0, job_cancel, 0, 0]);
    let (forward_open, forward_close) = (21, 23);
    tool_requests::run(&[forward_open, 0, 0, forward_close, 0, 0]);
    tool_requests::run(&[forward_open, 1, 0, forward_close, 1, 0]);
    let (transfer, transfer_status) = (9, 10);
    for template in 0..3 {
        tool_requests::run(&[transfer, template, 0, transfer_status, 0, 0]);
    }
}

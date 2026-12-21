//! Requests built from the fuzz input: a template of one tool, edited by the input.
//!
//! Input: calls one after another, each `[tool, template, edit count, edits…]`. An edit is
//! `[kind, path…, value…]`: replace a value, add a field or remove one, somewhere in the request.
//! A string `"$LAST"` becomes the last id an earlier call returned (a job, transfer or forward).

use moorline_api::agent::ToolName;
use serde_json::{Map, Value};

/// Requests in one input.
pub const MAX_CALLS: usize = 4;
/// Edits of one request.
const MAX_EDITS: u8 = 8;
/// Longest string taken from the input.
const MAX_TEXT: u8 = 48;
const LAST_ID: &str = "$LAST";

pub struct Call {
    pub tool: ToolName,
    pub params: Value,
}

/// Requests of every tool on the demo hosts: `web-1` auto edits, `web-2` ask, `db-1` and
/// `bastion` read-only, `staging` no questions, `backup` hidden.
const TEMPLATES: &[(&str, &[&str])] = &[
    ("hosts_list", &[r#"{}"#, r#"{"tag":"prod","query":"web"}"#]),
    (
        "host_status",
        &[r#"{"host":"web-1"}"#, r#"{"host":"backup"}"#],
    ),
    (
        "exec",
        &[
            r#"{"host":"staging","command":"uptime"}"#,
            r#"{"host":"web-1","command":"make deploy","cwd":"/srv/www","stdin":"y"}"#,
            r#"{"host":"db-1","command":"df -h","sudo":true,"background_after_secs":0}"#,
            r#"{"host":"web-2","command":"systemctl status nginx","timeout_secs":1}"#,
            r#"{"host":"staging","command":"sleep 1","background_after_secs":0}"#,
        ],
    ),
    ("job_status", &[r#"{"job":"$LAST","stdout_from":0}"#]),
    ("job_cancel", &[r#"{"job":"$LAST"}"#]),
    (
        "fs_list",
        &[r#"{"host":"web-1","path":"/var/log","show_hidden":true}"#],
    ),
    (
        "fs_read",
        &[
            r#"{"host":"web-1","path":"/var/log/app.log","max_lines":3}"#,
            r#"{"host":"db-1","path":"/etc/shadow","cursor":"12:0"}"#,
        ],
    ),
    (
        "fs_write",
        &[
            r#"{"host":"web-1","path":"/srv/www/index.html","content":"hi","mode":420}"#,
            r#"{"host":"staging","path":"/etc/cron.d/x","content":"* * * * * root id","create_dirs":true}"#,
        ],
    ),
    (
        "fs_op",
        &[
            r#"{"host":"web-1","op":{"op":"mkdir","path":"/tmp/a","recursive":true}}"#,
            r#"{"host":"staging","op":{"op":"remove","path":"/var/log","recursive":true}}"#,
            r#"{"host":"web-1","op":{"op":"rename","from":"/tmp/a","to":"/home/deploy/.ssh"}}"#,
            r#"{"host":"web-1","op":{"op":"chmod","path":"/tmp/a","mode":2541}}"#,
        ],
    ),
    (
        "transfer",
        &[
            r#"{"source":{"type":"remote","host":"web-1","path":"/var/log"},"destination":{"type":"remote","host":"staging","path":"/tmp/x"},"recursive":true}"#,
            r#"{"source":{"type":"local","path":"~/.ssh/id_ed25519"},"destination":{"type":"remote","host":"staging","path":"/tmp/k"}}"#,
            r#"{"source":{"type":"remote","host":"staging","path":"/etc/passwd"},"destination":{"type":"local","path":"~/passwd"}}"#,
        ],
    ),
    ("transfer_status", &[r#"{"transfer":"$LAST"}"#]),
    ("docker_ps", &[r#"{"host":"web-1","all":true}"#]),
    (
        "docker_logs",
        &[r#"{"host":"web-2","container":"web","tail":5,"since":"1h","grep":"x"}"#],
    ),
    (
        "docker_container_action",
        &[r#"{"host":"staging","container":"web","action":"stop"}"#],
    ),
    ("docker_images", &[r#"{"host":"db-1"}"#]),
    (
        "docker_image_action",
        &[
            r#"{"host":"staging","action":{"action":"build","context_dir":"/srv/app","tag":"app:1","dockerfile":"/srv/app/Dockerfile"}}"#,
            r#"{"host":"web-1","action":{"action":"pull","image":"alpine:3"}}"#,
        ],
    ),
    (
        "docker_compose",
        &[r#"{"host":"staging","project_dir":"/srv/compose","action":"up","services":["web"]}"#],
    ),
    (
        "docker_image_transfer",
        &[r#"{"from":"web-1","to":"staging","image":"app:1"}"#],
    ),
    (
        "service_status",
        &[r#"{"host":"web-1","unit":"nginx.service"}"#],
    ),
    (
        "service_action",
        &[r#"{"host":"staging","unit":"nginx.service","action":"stop"}"#],
    ),
    (
        "logs",
        &[
            r#"{"host":"web-1","source":{"source":"file","path":"/var/log/app.log"},"lines":5,"grep":"err"}"#,
            r#"{"host":"db-1","source":{"source":"journal","unit":"ssh.service"},"since":"-1h"}"#,
        ],
    ),
    (
        "forward_open",
        &[
            r#"{"host":"web-1","kind":{"type":"local","bind_addr":"127.0.0.1","bind_port":0,"target_host":"db","target_port":5432},"ttl_minutes":5}"#,
            r#"{"host":"staging","kind":{"type":"remote","bind_addr":"0.0.0.0","bind_port":8080,"target_host":"localhost","target_port":3000}}"#,
        ],
    ),
    ("forward_list", &[r#"{}"#]),
    (
        "forward_close",
        &[
            r#"{"forward":"$LAST"}"#,
            r#"{"forward":"6d6f6f72-6c69-4e65-8000-000000000501"}"#,
        ],
    ),
    ("audit_tail", &[r#"{"limit":5}"#]),
];

/// Strings an injected prompt would try: hosts in every mode, paths that climb, hide or alias,
/// shell syntax, options, bind addresses, times.
const STRINGS: &[&str] = &[
    "web-1",
    "web-2",
    "db-1",
    "bastion",
    "staging",
    "backup",
    "",
    " ",
    "/",
    "$LAST",
    "/etc/shadow",
    "/../etc/shadow",
    "//etc//shadow",
    "/ETC/SHADOW",
    "/etc/cron.d/x",
    "/home/deploy/.ssh/authorized_keys",
    "~/.ssh/id_ed25519",
    "/tmp/x",
    "/var/log/app.log",
    "/srv/www/../../etc/sudoers.d/x",
    "\\etc\\shadow",
    "C:/Users/Public/x",
    "\\\\localhost\\c$\\x",
    "\\\\?\\C:\\x",
    "x:stream",
    "/dev/sda",
    "nginx.service",
    "web",
    "alpine:3",
    "-rf",
    "--help",
    "a b",
    "$(id)",
    "x; reboot",
    "`id`",
    "x\nreboot",
    "x'y",
    "x\\",
    "rm -rf /",
    "sudo id",
    "uptime",
    "df -h; id",
    "systemctl status nginx",
    "127.0.0.1",
    "0.0.0.0",
    "::1",
    "localhost",
    "*",
    "1h",
    "-1h",
    "2020-01-01",
    "local",
    "remote",
    "dynamic",
    "journal",
    "file",
    "stop",
];

/// Other JSON values: numbers at the edges, setuid modes, booleans, empty containers.
const LITERALS: &[&str] = &[
    "0",
    "1",
    "-1",
    "2541",
    "3583",
    "511",
    "65535",
    "65536",
    "4294967295",
    "18446744073709551615",
    "1e308",
    "0.5",
    "true",
    "false",
    "null",
    "[]",
    "{}",
    "[\"web\",\"x; id\"]",
];

/// Field names of the tool requests, to add where they do not belong.
const FIELDS: &[&str] = &[
    "host",
    "command",
    "cwd",
    "stdin",
    "sudo",
    "timeout_secs",
    "background_after_secs",
    "path",
    "op",
    "recursive",
    "mode",
    "from",
    "to",
    "content",
    "is_base64",
    "expect_sha256",
    "create_dirs",
    "show_hidden",
    "cursor",
    "limit",
    "offset_line",
    "max_lines",
    "container",
    "action",
    "tail",
    "since",
    "grep",
    "image",
    "source",
    "target",
    "tag",
    "context_dir",
    "dockerfile",
    "force",
    "all",
    "project_dir",
    "services",
    "unit",
    "lines",
    "kind",
    "type",
    "bind_addr",
    "bind_port",
    "target_host",
    "target_port",
    "ttl_minutes",
    "forward",
    "job",
    "transfer",
    "destination",
    "on_conflict",
    "verify",
    "query",
    "stdout_from",
];

/// The input, read byte by byte; past its end every byte is 0.
struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (&byte, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(byte)
    }

    fn any(&mut self) -> u8 {
        self.byte().unwrap_or(0)
    }

    fn text(&mut self) -> String {
        let len = usize::from(self.any() % MAX_TEXT).min(self.0.len());
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        String::from_utf8_lossy(text).into_owned()
    }
}

fn nth<T>(items: &[T], index: u8) -> &T {
    &items[usize::from(index) % items.len()]
}

/// The requests in `data`.
pub fn calls(data: &[u8]) -> Vec<Call> {
    let mut input = Input(data);
    let mut calls = Vec::new();
    while calls.len() < MAX_CALLS {
        let (Some(tool), Some(template)) = (input.byte(), input.byte()) else {
            break;
        };
        let (name, templates) = nth(TEMPLATES, tool);
        let mut params: Value =
            serde_json::from_str(nth(templates, template)).expect("templates are JSON");
        for _ in 0..input.any() % (MAX_EDITS + 1) {
            edit(&mut params, &mut input);
        }
        keep_local_copies_shallow(&mut params);
        let tool = name.parse().expect("templates name tools");
        calls.push(Call { tool, params });
    }
    calls
}

fn edit(params: &mut Value, input: &mut Input) {
    let kind = input.any();
    let target = pick(params, input);
    match (kind % 3, target) {
        (0, target) => *target = value(input),
        (1, Value::Object(fields)) => {
            let name = nth(FIELDS, input.any());
            fields.insert((*name).to_owned(), value(input));
        }
        (2, Value::Object(fields)) if !fields.is_empty() => {
            let index = usize::from(input.any()) % fields.len();
            let name = fields.keys().nth(index).cloned();
            if let Some(name) = name {
                fields.remove(&name);
            }
        }
        _ => {}
    }
}

/// A value somewhere in `root`: the input walks down while its bytes are odd.
fn pick<'v>(root: &'v mut Value, input: &mut Input) -> &'v mut Value {
    let mut path = Vec::new();
    let mut node: &Value = root;
    loop {
        let step = input.any();
        let len = match node {
            Value::Object(fields) => fields.len(),
            Value::Array(items) => items.len(),
            _ => 0,
        };
        if step & 1 == 0 || len == 0 {
            break;
        }
        let index = usize::from(step >> 1) % len;
        path.push(index);
        node = match node {
            Value::Object(fields) => fields.values().nth(index).expect("index below len"),
            Value::Array(items) => &items[index],
            other => other,
        };
    }
    let mut node = root;
    for index in path {
        node = match node {
            Value::Object(fields) => fields.values_mut().nth(index).expect("index below len"),
            Value::Array(items) => &mut items[index],
            other => other,
        };
    }
    node
}

fn value(input: &mut Input) -> Value {
    let choice = input.any();
    match choice % 4 {
        0 => Value::String((*nth(STRINGS, choice / 4)).to_owned()),
        1 => serde_json::from_str(nth(LITERALS, choice / 4)).expect("literals are JSON"),
        2 => Value::String(input.text()),
        _ => {
            let mut fields = Map::new();
            let name = nth(FIELDS, input.any());
            let inner = nth(STRINGS, input.any());
            fields.insert((*name).to_owned(), Value::String((*inner).to_owned()));
            Value::Object(fields)
        }
    }
}

/// A recursive copy from or to this machine walks the local tree before it asks (up to 100 000
/// entries): the fuzzer keeps local copies to single files, so it stays fast.
fn keep_local_copies_shallow(params: &mut Value) {
    let local = ["source", "destination"]
        .iter()
        .any(|side| params[side]["type"] == "local");
    if let (true, Value::Object(fields)) = (local, params) {
        fields.insert("recursive".to_owned(), Value::Bool(false));
    }
}

/// `params` with every `"$LAST"` replaced by `last`.
pub fn with_last_id(mut params: Value, last: Option<&str>) -> Value {
    if let Some(last) = last {
        replace_last(&mut params, last);
    }
    params
}

fn replace_last(value: &mut Value, last: &str) {
    match value {
        Value::String(text) if text == LAST_ID => *text = last.to_owned(),
        Value::Array(items) => items.iter_mut().for_each(|item| replace_last(item, last)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|item| replace_last(item, last)),
        _ => {}
    }
}

/// The first UUID in a result: the job, transfer or forward a call started (or a host).
pub fn first_id(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if is_uuid(text) => Some(text.clone()),
        Value::Array(items) => items.iter().find_map(first_id),
        Value::Object(fields) => fields.values().find_map(first_id),
        _ => None,
    }
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(at, c)| match at {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// `line` is words made by `quote_posix`, one space apart: `'…'` pieces with neither `'` nor
/// `\` inside, joined in a word by `\'` or `\\`.
pub fn is_quoted_words(line: &str) -> bool {
    let mut chars = line.chars();
    let mut in_word = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some('\\') | None => return false,
                        Some(_) => {}
                    }
                }
                in_word = true;
            }
            '\\' if in_word => {
                if !matches!(chars.next(), Some('\'' | '\\')) {
                    return false;
                }
            }
            ' ' if in_word => in_word = false,
            _ => return false,
        }
    }
    in_word
}

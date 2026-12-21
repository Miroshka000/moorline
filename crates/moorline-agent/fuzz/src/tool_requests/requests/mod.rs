//! Requests built from the fuzz input: a template of one tool, edited by the input.
//!
//! Input: calls one after another, each `[tool, template, edit count, edits…]`. An edit is
//! `[kind, path…, value…]`: replace a value, add a field or remove one, somewhere in the request.
//! A string `"$LAST"` becomes the last id an earlier call returned (a job, transfer or forward).

mod edits;
mod ids;
mod input;
mod quoted;
mod templates;
mod vocabulary;

pub use ids::*;
pub use quoted::*;

use input::{Input, nth};
use moorline_api::agent::ToolName;
use serde_json::Value;
use templates::TEMPLATES;

/// Requests in one input.
pub const MAX_CALLS: usize = 4;
/// Edits of one request.
const MAX_EDITS: u8 = 8;

/// One tool request.
pub struct Call {
    pub tool: ToolName,
    pub params: Value,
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
            edits::edit(&mut params, &mut input);
        }
        keep_local_copies_shallow(&mut params);
        let tool = name.parse().expect("templates name tools");
        calls.push(Call { tool, params });
    }
    calls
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

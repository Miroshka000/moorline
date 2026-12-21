use super::input::{Input, nth};
use super::vocabulary::{FIELDS, LITERALS, STRINGS};
use serde_json::{Map, Value};

/// One edit taken from the input: replace a value, add a field or remove one.
pub(super) fn edit(params: &mut Value, input: &mut Input) {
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

/// A listed string, a JSON literal, raw input text, or a one-field object.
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

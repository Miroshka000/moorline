use serde_json::Value;

/// Stands for the last id an earlier call returned.
const LAST_ID: &str = "$LAST";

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

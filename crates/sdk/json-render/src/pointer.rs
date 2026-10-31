//! JSON Pointer (RFC 6901) reads and writes over a state model or a spec, as json-render's own
//! `getByPath`, `addByPath`, `setByPath` and `removeByPath` do, and the RFC 6902 patch ops.
use serde_json::{Map, Value};

pub fn segments(path: &str) -> Vec<String> {
    let trimmed = path.strip_prefix('/').unwrap_or(path);
    if trimmed.is_empty() {
        return Vec::new();
    }
    trimmed
        .split('/')
        .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
        .collect()
}

fn is_index(segment: &str) -> bool {
    !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit())
}

fn dense_index(len: usize, segment: &str) -> Option<usize> {
    let index = segment
        .parse::<usize>()
        .ok()
        .filter(|_| is_index(segment))?;
    (index <= len).then_some(index)
}

pub fn get<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = root;
    for segment in segments(path) {
        current = match current {
            Value::Object(map) => map.get(&segment)?,
            Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// How a write lands at an array index: inserted before it, or in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    /// insert at the index, as `add` does
    Add,
    /// replace what is at the index, as `replace` and `setState` do
    Set,
}

fn container(wants_array: bool) -> Value {
    match wants_array {
        true => Value::Array(Vec::new()),
        false => Value::Object(Map::new()),
    }
}

fn is_container(value: &Value) -> bool {
    matches!(value, Value::Object(_) | Value::Array(_))
}

fn child_slot<'a>(
    current: &'a mut Value,
    segment: &str,
    wants_array: bool,
) -> Option<&'a mut Value> {
    let slot = match current {
        Value::Array(items) => {
            let index = dense_index(items.len(), segment)?;
            if index == items.len() {
                items.push(container(wants_array));
            }
            &mut items[index]
        }
        Value::Object(map) => map
            .entry(segment.to_owned())
            .or_insert_with(|| container(wants_array)),
        _ => return None,
    };
    if !is_container(slot) {
        *slot = container(wants_array);
    }
    Some(slot)
}

pub fn write(root: &mut Value, path: &str, value: Value, mode: Write) {
    let segments = segments(path);
    let Some((last, parents)) = segments.split_last() else {
        return;
    };
    if !is_container(root) {
        *root = Value::Object(Map::new());
    }
    let mut current = root;
    for (at, segment) in parents.iter().enumerate() {
        let next = segments[at + 1].as_str();
        let wants_array = next == "-" || is_index(next);
        current = match child_slot(current, segment, wants_array) {
            Some(slot) => slot,
            None => return,
        };
    }
    match current {
        Value::Array(items) if last == "-" => items.push(value),
        Value::Array(items) => {
            let Some(index) = dense_index(items.len(), last) else {
                return;
            };
            let replaces = mode == Write::Set;
            let within = index < items.len();
            match replaces {
                true if within => items[index] = value,
                _ => items.insert(index, value),
            }
        }
        Value::Object(map) => {
            map.insert(last.clone(), value);
        }
        _ => {}
    }
}

pub fn remove(root: &mut Value, path: &str) -> Option<Value> {
    let segments = segments(path);
    let (last, parents) = segments.split_last()?;
    let mut current = root;
    for segment in parents {
        current = match current {
            Value::Object(map) => map.get_mut(segment)?,
            Value::Array(items) => items.get_mut(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    match current {
        Value::Object(map) => map.remove(last),
        Value::Array(items) => {
            let index = last
                .parse::<usize>()
                .ok()
                .filter(|index| *index < items.len())?;
            Some(items.remove(index))
        }
        _ => None,
    }
}

pub fn is_patch(value: &Value) -> bool {
    let has_op = value.get("op").is_some_and(Value::is_string);
    let has_path = value.get("path").is_some_and(Value::is_string);
    has_op & has_path
}

pub fn apply(target: &mut Value, patch: &Value) -> Result<(), String> {
    let op = patch.get("op").and_then(Value::as_str).unwrap_or_default();
    let path = patch
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let value = || patch.get("value").cloned().unwrap_or(Value::Null);
    let from = patch.get("from").and_then(Value::as_str);
    match op {
        "add" => write(target, path, value(), Write::Add),
        "replace" => write(target, path, value(), Write::Set),
        "remove" => {
            remove(target, path);
        }
        "move" => {
            let Some(from) = from else { return Ok(()) };
            let moved = get(target, from).cloned().unwrap_or(Value::Null);
            remove(target, from);
            write(target, path, moved, Write::Add);
        }
        "copy" => {
            let Some(from) = from else { return Ok(()) };
            let copied = get(target, from).cloned().unwrap_or(Value::Null);
            write(target, path, copied, Write::Add);
        }
        "test" => {
            let holds = get(target, path).is_some_and(|actual| *actual == value());
            if !holds {
                return Err(format!("test failed at {path}"));
            }
        }
        other => return Err(format!("unknown op {other}")),
    }
    Ok(())
}

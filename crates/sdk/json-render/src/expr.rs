//! Dynamic values (`$state`, `$bindState`, `$bindItem`, `$item`, `$index`, `$cond`, `$template`
//! and the directives) and visibility conditions, resolved against the state model and an item.
use serde_json::{Map, Number, Value};

use crate::pointer;

/// Where a value is read: inside a repeat, its item, its index and the item's state path; and
/// whether what is drawn there opens no link and sends no op (`Spec::withheld`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pub item: Option<Value>,
    pub index: Option<usize>,
    pub base: Option<String>,
    pub withheld: bool,
}

pub fn read(state: &Value, path: &str) -> Value {
    pointer::get(state, path).cloned().unwrap_or(Value::Null)
}

fn item_field(scope: &Scope, field: &str) -> Value {
    let Some(item) = &scope.item else {
        return Value::Null;
    };
    let whole = matches!(field, "" | "/");
    match whole {
        true => item.clone(),
        false => pointer::get(item, field).cloned().unwrap_or(Value::Null),
    }
}

fn index_of(scope: &Scope) -> Value {
    scope.index.map(Value::from).unwrap_or(Value::Null)
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

pub fn to_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

pub fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

pub fn figure(figure: f64) -> Value {
    let whole = figure.fract() == 0.0;
    let fits = figure.abs() < 9.0e15;
    match whole & fits {
        true => Value::from(figure as i64),
        false => Number::from_f64(figure)
            .map(Value::Number)
            .unwrap_or(Value::Null),
    }
}

pub fn resolve(value: &Value, state: &Value, scope: &Scope) -> Value {
    match value {
        Value::Object(map) => resolve_object(map, state, scope),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| resolve(item, state, scope))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn resolve_object(map: &Map<String, Value>, state: &Value, scope: &Scope) -> Value {
    let text = |key: &str| map.get(key).and_then(Value::as_str);
    if let Some(path) = text("$state").or(text("$bindState")) {
        return read(state, path);
    }
    if let Some(field) = text("$item").or(text("$bindItem")) {
        return item_field(scope, field);
    }
    if map.contains_key("$index") {
        return index_of(scope);
    }
    if let Some(condition) = map.get("$cond") {
        let branch = match holds(condition, state, scope) {
            true => "$then",
            false => "$else",
        };
        return map
            .get(branch)
            .map(|value| resolve(value, state, scope))
            .unwrap_or(Value::Null);
    }
    if let Some(template) = text("$template") {
        return Value::String(interpolate(template, state, scope));
    }
    if let Some(value) = crate::directives::resolve(map, state, scope) {
        return value;
    }
    if map.contains_key("$computed") {
        return Value::Null;
    }
    Value::Object(
        map.iter()
            .map(|(key, value)| (key.clone(), resolve(value, state, scope)))
            .collect(),
    )
}

pub fn interpolate(template: &str, state: &Value, scope: &Scope) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = after[..end].trim();
        let value = match name.starts_with('/') {
            true => read(state, name),
            false => {
                let from_item = item_field(scope, name);
                match from_item {
                    Value::Null => read(state, &format!("/{name}")),
                    found => found,
                }
            }
        };
        out.push_str(&to_text(&value));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

pub fn bindings(props: &Map<String, Value>, scope: &Scope) -> Map<String, Value> {
    props
        .iter()
        .filter_map(|(name, value)| {
            let map = value.as_object()?;
            let state = map.get("$bindState").and_then(Value::as_str);
            let item = map.get("$bindItem").and_then(Value::as_str);
            let path = match (state, item) {
                (Some(path), _) => path.to_owned(),
                (None, Some(field)) => item_path(scope, field)?,
                (None, None) => return None,
            };
            Some((name.clone(), Value::String(path)))
        })
        .collect()
}

pub fn item_path(scope: &Scope, field: &str) -> Option<String> {
    Some(pointer::within(scope.base.as_deref()?, field))
}

pub fn resolve_param(value: &Value, state: &Value, scope: &Scope) -> Value {
    match pointer::row_field(value) {
        Some(field) => item_path(scope, field)
            .map(Value::String)
            .unwrap_or(Value::Null),
        None => resolve(value, state, scope),
    }
}

pub fn same(left: &Value, right: &Value) -> bool {
    match (number(left).filter(|_| left.is_number()), right.as_f64()) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

pub fn holds(condition: &Value, state: &Value, scope: &Scope) -> bool {
    match condition {
        Value::Null => true,
        Value::Bool(flag) => *flag,
        Value::Array(all) => all.iter().all(|one| holds(one, state, scope)),
        Value::Object(map) => {
            if let Some(Value::Array(all)) = map.get("$and") {
                return all.iter().all(|one| holds(one, state, scope));
            }
            if let Some(Value::Array(any)) = map.get("$or") {
                return any.iter().any(|one| holds(one, state, scope));
            }
            single(map, state, scope)
        }
        _ => false,
    }
}

fn single(map: &Map<String, Value>, state: &Value, scope: &Scope) -> bool {
    let text = |key: &str| map.get(key).and_then(Value::as_str);
    let source = (
        text("$state"),
        text("$item"),
        map.contains_key("$index"),
        map.get("$value"),
    );
    let subject = match source {
        (Some(path), _, _, _) => read(state, path),
        (None, Some(field), _, _) => item_field(scope, field),
        (None, None, true, _) => index_of(scope),
        (None, None, false, Some(value)) => resolve(value, state, scope),
        (None, None, false, None) => return false,
    };
    let operand = |key: &str| map.get(key).map(|value| resolve(value, state, scope));
    let ordered = |key: &str, test: fn(f64, f64) -> bool| {
        let pair = number(&subject).zip(operand(key).as_ref().and_then(number));
        pair.is_some_and(|(left, right)| test(left, right))
    };
    let outcome = if let Some(value) = operand("eq") {
        same(&subject, &value)
    } else if let Some(value) = operand("neq") {
        !same(&subject, &value)
    } else if map.contains_key("gt") {
        ordered("gt", |left, right| left > right)
    } else if map.contains_key("gte") {
        ordered("gte", |left, right| left >= right)
    } else if map.contains_key("lt") {
        ordered("lt", |left, right| left < right)
    } else if map.contains_key("lte") {
        ordered("lte", |left, right| left <= right)
    } else {
        truthy(&subject)
    };
    let negated = map.get("not") == Some(&Value::Bool(true));
    outcome != negated
}

pub fn uses_item(condition: &Value) -> bool {
    match condition {
        Value::Object(map) => {
            let names_item = map.contains_key("$item") | map.contains_key("$index");
            names_item | map.values().any(uses_item)
        }
        Value::Array(all) => all.iter().any(uses_item),
        _ => false,
    }
}

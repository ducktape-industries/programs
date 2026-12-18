//! The form checks json-render 0.24.0 builds in (`required`, `email`, `url`, `numeric`,
//! `minLength`, `maxLength`, `min`, `max`, `pattern`, `matches`, `equalTo`, `lessThan`,
//! `greaterThan`, `requiredIf`), run on a field's value with their args already resolved.
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::expr::{number, same, to_text, truthy};

static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^\s@]+@[^\s@]+\.[^\s@]+$").expect("the email pattern"));
static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*://[^\s]+$").expect("the url pattern"));

pub const KNOWN: [&str; 14] = [
    "required",
    "email",
    "url",
    "numeric",
    "minLength",
    "maxLength",
    "min",
    "max",
    "pattern",
    "matches",
    "equalTo",
    "lessThan",
    "greaterThan",
    "requiredIf",
];

fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

fn arg<'a>(args: &'a Value, name: &str) -> Option<&'a Value> {
    args.get(name)
}

pub fn passes(kind: &str, value: &Value, args: &Value) -> bool {
    match kind {
        "required" => return filled(value),
        "requiredIf" => {
            let wanted = arg(args, "field").is_some_and(truthy);
            return !wanted | filled(value);
        }
        _ => {}
    }
    if !filled(value) {
        return true;
    }
    let text = to_text(value);
    let length = text.chars().count() as f64;
    let bound = |name: &str| arg(args, name).and_then(number);
    let other = arg(args, "other").cloned().unwrap_or(Value::Null);
    let ordered = |test: fn(f64, f64) -> bool| match number(value).zip(number(&other)) {
        Some((left, right)) => test(left, right),
        None => false,
    };
    match kind {
        "email" => EMAIL.is_match(text.trim()),
        "url" => URL.is_match(text.trim()),
        "numeric" => number(value).is_some(),
        "minLength" => bound("min").is_none_or(|min| length >= min),
        "maxLength" => bound("max").is_none_or(|max| length <= max),
        "min" => bound("min").is_none_or(|min| number(value).is_some_and(|value| value >= min)),
        "max" => bound("max").is_none_or(|max| number(value).is_some_and(|value| value <= max)),
        "pattern" => arg(args, "pattern")
            .and_then(Value::as_str)
            .and_then(|pattern| Regex::new(pattern).ok())
            .is_none_or(|pattern| pattern.is_match(&text)),
        "matches" | "equalTo" => same(value, &other) | (to_text(&other) == text),
        "lessThan" => ordered(|left, right| left < right),
        "greaterThan" => ordered(|left, right| left > right),
        _ => true,
    }
}

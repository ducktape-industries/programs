//! A value of a description (`program.describe`) as one line of text.
use crate::design;
use crate::methods::Value;

pub fn text(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Account(number) => format!("account {number}"),
        Value::Key(bytes) | Value::Hash(bytes) => design::preview(bytes),
        Value::Program(name) => name.clone(),
        Value::Amount { value, decimals } => amount(*value, *decimals),
        Value::Time(millis) => design::day(*millis),
        Value::Bytes { len, preview } => format!("{len} bytes: {}", design::preview(preview)),
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(text).collect();
            items.join(", ")
        }
        Value::Op { op, .. } => text(&Value::bytes(op)),
    }
}

fn amount(value: u128, decimals: u8) -> String {
    let width = usize::from(decimals);
    match 10u128.checked_pow(u32::from(decimals)) {
        Some(scale) if decimals > 0 => format!("{}.{:0width$}", value / scale, value % scale),
        _ => value.to_string(),
    }
}

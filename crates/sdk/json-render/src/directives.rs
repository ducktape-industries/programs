//! json-render's prebuilt directives (`@json-render/directives`): `$format`, `$math`, `$concat`,
//! `$count`, `$truncate`, `$pluralize`, `$join` and `$t`, each resolving its inputs first, so they
//! nest inside-out over `$state` and over each other.
use serde_json::{Map, Number, Value};

use crate::expr::{self, Scope};

const NAMES: &[&str] = &[
    "$format",
    "$math",
    "$concat",
    "$count",
    "$truncate",
    "$pluralize",
    "$join",
    "$t",
];

pub(crate) fn resolve(map: &Map<String, Value>, state: &Value, scope: &Scope) -> Option<Value> {
    let name = NAMES.iter().copied().find(|name| map.contains_key(*name))?;
    let field = |key: &str| {
        map.get(key)
            .map(|value| expr::resolve(value, state, scope))
            .unwrap_or(Value::Null)
    };
    let head = field(name);
    let resolved = match name {
        "$format" => formatted(
            &expr::to_text(&head),
            &field("value"),
            &field("currency"),
            &field("notation"),
        ),
        "$math" => math(&expr::to_text(&head), &field("a"), &field("b")),
        "$concat" => Value::String(listed(&head).iter().map(expr::to_text).collect()),
        "$count" => count(&head),
        "$truncate" => truncate(&expr::to_text(&head), &field("length"), &field("suffix")),
        "$pluralize" => pluralize(&head, &field("one"), &field("other"), &field("zero")),
        "$join" => join(&head, &field("separator")),
        _ => translate(&expr::to_text(&head), &field("params")),
    };
    Some(resolved)
}

fn listed(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn figure_of(value: &Value) -> f64 {
    expr::number(value).unwrap_or(0.0)
}

fn number_value(figure: f64) -> Value {
    let whole = figure.fract() == 0.0;
    let fits = figure.abs() < 9.0e15;
    match whole & fits {
        true => Value::from(figure as i64),
        false => Number::from_f64(figure)
            .map(Value::Number)
            .unwrap_or(Value::Null),
    }
}

fn math(operation: &str, a: &Value, b: &Value) -> Value {
    let (a, b) = (figure_of(a), figure_of(b));
    let divides = b != 0.0;
    let out = match operation {
        "add" => a + b,
        "subtract" => a - b,
        "multiply" => a * b,
        "divide" if divides => a / b,
        "mod" if divides => a % b,
        "divide" | "mod" => 0.0,
        "min" => a.min(b),
        "max" => a.max(b),
        "round" => (a + 0.5).floor(),
        "floor" => a.floor(),
        "ceil" => a.ceil(),
        "abs" => a.abs(),
        _ => return Value::Null,
    };
    number_value(out)
}

pub(crate) fn grouped(digits: &str) -> String {
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        let from_end = digits.len() - at;
        if (at > 0) & from_end.is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn fixed(figure: f64, digits: usize, keep_zeros: bool) -> String {
    let written = format!("{:.*}", digits, figure.abs());
    let (whole, fraction) = written.split_once('.').unwrap_or((written.as_str(), ""));
    let fraction = match keep_zeros {
        true => fraction,
        false => fraction.trim_end_matches('0'),
    };
    let is_zero = written.chars().all(|digit| matches!(digit, '0' | '.'));
    let sign = match (figure < 0.0) & !is_zero {
        true => "-",
        false => "",
    };
    match fraction.is_empty() {
        true => format!("{sign}{}", grouped(whole)),
        false => format!("{sign}{}.{fraction}", grouped(whole)),
    }
}

fn currency(figure: f64, code: &str) -> String {
    let code = match code.trim() {
        "" => "USD".to_owned(),
        named => named.to_uppercase(),
    };
    let (symbol, digits) = match code.as_str() {
        "USD" => ("$", 2),
        "EUR" => ("€", 2),
        "GBP" => ("£", 2),
        "JPY" => ("¥", 0),
        "KRW" => ("₩", 0),
        "CNY" => ("CN¥", 2),
        "INR" => ("₹", 2),
        "CAD" => ("CA$", 2),
        "AUD" => ("A$", 2),
        _ => ("", 2),
    };
    let amount = fixed(figure.abs(), digits, true);
    let sign = match figure < 0.0 {
        true => "-",
        false => "",
    };
    match symbol.is_empty() {
        true => format!("{sign}{code}\u{a0}{amount}"),
        false => format!("{sign}{symbol}{amount}"),
    }
}

fn compact(figure: f64) -> String {
    let units = [(1.0e12, "T"), (1.0e9, "B"), (1.0e6, "M"), (1.0e3, "K")];
    let (scaled, unit) = units
        .iter()
        .find(|(size, _)| figure.abs() >= *size)
        .map_or((figure, ""), |(size, unit)| (figure / size, *unit));
    let digits = match scaled.abs() < 10.0 {
        true => 1,
        false => 0,
    };
    format!("{}{unit}", fixed(scaled, digits, false))
}

fn civil(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_from_march + 2) / 5 + 1) as u32;
    let month = match month_from_march < 10 {
        true => month_from_march + 3,
        false => month_from_march - 9,
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn written_date(text: &str) -> Option<(i64, u32, u32)> {
    let mut parts = text.trim().get(..10)?.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let in_calendar = (1..=12).contains(&month) & (1..=31).contains(&day);
    in_calendar.then_some((year, month, day))
}

fn date(value: &Value) -> Option<String> {
    let (year, month, day) = match value {
        Value::Number(millis) => civil(millis.as_f64()?.div_euclid(86_400_000.0) as i64),
        Value::String(text) => written_date(text)?,
        _ => return None,
    };
    Some(format!("{month}/{day}/{year}"))
}

fn formatted(kind: &str, value: &Value, currency_code: &Value, notation: &Value) -> Value {
    let figure = expr::number(value);
    let text = match kind {
        "currency" => figure.map(|figure| currency(figure, &expr::to_text(currency_code))),
        "number" => figure.map(|figure| match notation.as_str() {
            Some("compact") => compact(figure),
            _ => fixed(figure, 3, false),
        }),
        "percent" => figure.map(|figure| format!("{}%", fixed(figure * 100.0, 0, false))),
        "date" => date(value),
        _ => None,
    };
    Value::String(text.unwrap_or_else(|| expr::to_text(value)))
}

fn count(value: &Value) -> Value {
    let length = match value {
        Value::Array(items) => items.len(),
        Value::String(text) => text.chars().count(),
        _ => 0,
    };
    Value::from(length)
}

fn truncate(text: &str, length: &Value, suffix: &Value) -> Value {
    let length = expr::number(length).map_or(100, |length| length.max(0.0) as usize);
    let suffix = match suffix {
        Value::Null => "...".to_owned(),
        given => expr::to_text(given),
    };
    let cut = text.chars().count() > length;
    match cut {
        true => Value::String(text.chars().take(length).chain(suffix.chars()).collect()),
        false => Value::String(text.to_owned()),
    }
}

fn pluralize(count: &Value, one: &Value, other: &Value, zero: &Value) -> Value {
    let counted = figure_of(count);
    let said = match (counted == 0.0, zero.is_null(), counted == 1.0) {
        (true, false, _) => expr::to_text(zero),
        (_, _, true) => format!("1 {}", expr::to_text(one)),
        _ => format!(
            "{} {}",
            expr::to_text(&number_value(counted)),
            expr::to_text(other)
        ),
    };
    Value::String(said)
}

fn join(items: &Value, separator: &Value) -> Value {
    let separator = match separator {
        Value::Null => ", ".to_owned(),
        given => expr::to_text(given),
    };
    let texts: Vec<String> = listed(items).iter().map(expr::to_text).collect();
    Value::String(texts.join(&separator))
}

fn translate(key: &str, params: &Value) -> Value {
    let mut said = String::new();
    let mut rest = key;
    while let Some(start) = rest.find("{{") {
        said.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            said.push_str(&rest[start..]);
            return Value::String(said);
        };
        let name = after[..end].trim();
        match params.get(name) {
            Some(value) => said.push_str(&expr::to_text(value)),
            None => said.push_str(&rest[start..start + end + 4]),
        }
        rest = &after[end + 2..];
    }
    said.push_str(rest);
    Value::String(said)
}

//! What a page of the first day draws live: json-render's screens (crates/sdk/json-render), built from
//! the few parts these pages use. An element that reads an answer opens no link and sends no op, nor
//! does anything under it, so a link or a button stands beside what is read, never within it.

use serde_json::{Value, json};

/// Both halves of whether something is so.
pub struct Whether {
    pub so: Value,
    pub not: Value,
}

impl Whether {
    fn of(so: Value) -> Self {
        let mut not = so.clone();
        not["not"] = json!(true);
        Self { so, not }
    }

    /// Whether what stands at `path` holds something: a word, a number above none, a true.
    pub fn there(path: &str) -> Self {
        Self::of(read(path))
    }

    /// Whether an answer that may be none stands at `path`, whatever it is.
    pub fn answered(path: &str) -> Self {
        Self::of(json!({ "$state": path, "neq": null }))
    }

    pub fn is(path: &str, word: &str) -> Self {
        Self::of(json!({ "$state": path, "eq": word }))
    }

    pub fn above(path: &str, number: u64) -> Self {
        Self::of(json!({ "$state": path, "gt": number }))
    }

    pub fn holds_any(path: &str) -> Self {
        Self::holds_above(path, 0)
    }

    pub fn holds_above(path: &str, number: u64) -> Self {
        Self::of(json!({ "$value": counted(path), "gt": number }))
    }
}

fn counted(path: &str) -> Value {
    json!({ "$count": read(path) })
}

pub fn read(path: &str) -> Value {
    json!({ "$state": path })
}

pub fn asked(program: &str, query: Value, at: &str) -> Value {
    json!({ "program": program, "query": query, "at": at })
}

fn element(kind: &str, props: Value, children: Vec<Value>) -> Value {
    json!({ "type": kind, "props": props, "children": children })
}

pub fn fence(queries: Value, parts: Vec<Value>) -> String {
    let screen = json!({ "queries": queries, "root": column("lg", parts) });
    as_is!("```json-render\n{}\n```", screen)
}

pub fn column(gap: &str, parts: Vec<Value>) -> Value {
    let props = json!({ "direction": "vertical", "gap": gap });
    element(as_is!("Stack"), props, parts)
}

pub fn when(condition: impl Into<Value>, mut part: Value) -> Value {
    part["visible"] = condition.into();
    part
}

pub fn text(words: impl Into<Value>) -> Value {
    let words: Value = words.into();
    element(as_is!("Text"), json!({ "text": words }), Vec::new())
}

pub fn quiet(words: &str) -> Value {
    let props = json!({ "text": words, "variant": "muted" });
    element(as_is!("Text"), props, Vec::new())
}

pub fn link(label: &str, href: &str) -> Value {
    let props = json!({ "label": label, "href": href });
    element(as_is!("Link"), props, Vec::new())
}

fn icon(name: &str, color: &str) -> Value {
    let props = json!({ "name": name, "color": color });
    element(as_is!("Icon"), props, Vec::new())
}

/// One line of the list, ticked while it is `done`.
pub fn line(done: &Whether, title: &str, parts: Vec<Value>) -> Value {
    let props = json!({ "text": title, "level": "h4" });
    let title = element(as_is!("Heading"), props, Vec::new());
    let beside = vec![
        when(done.so.clone(), icon("CircleCheck", "success")),
        when(done.not.clone(), icon(as_is!("Circle"), "muted")),
        column("sm", std::iter::once(title).chain(parts).collect()),
    ];
    let props = json!({ "direction": "horizontal", "gap": "md", "align": "start" });
    element(as_is!("Stack"), props, beside)
}

/// How a thing stands, over both presses. A press that stood only while it is of use would read an answer,
/// and would send nothing, so both stand, neither before the other, and the words say which one is.
pub fn switch(title: &str, mut stands: Vec<Value>, presses: [Press<'_>; 2]) -> Value {
    let side_by_side = json!({ "direction": "horizontal", "gap": "sm" });
    let presses = presses.map(button).into();
    stands.push(element(as_is!("Stack"), side_by_side, presses));
    let props = json!({ "title": title });
    element(as_is!("Card"), props, vec![column("sm", stands)])
}

pub fn metric(label: &str, value: Value) -> Value {
    let props = json!({ "label": label, "value": value });
    element(as_is!("Metric"), props, Vec::new())
}

pub fn table(columns: &[&str], rows: &str) -> Value {
    let props = json!({ "columns": columns, "rows": read(rows) });
    element(as_is!("Table"), props, Vec::new())
}

/// What one press asks its reader to send, on a card that says it first.
pub struct Press<'a> {
    pub label: &'a str,
    pub variant: &'a str,
    pub program: &'a str,
    pub op: Value,
    pub title: &'a str,
    pub message: &'a str,
}

pub fn button(press: Press<'_>) -> Value {
    let Press {
        label,
        variant,
        program,
        op,
        title,
        message,
    } = press;
    let props = json!({ "label": label, "variant": variant });
    let mut button = element(as_is!("Button"), props, Vec::new());
    button["on"] = json!({ "press": {
        "action": "op",
        "params": { "program": program, "op": op },
        "confirm": { "title": title, "message": message },
    }});
    button
}

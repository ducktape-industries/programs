//! A JSON text cut off mid-stream, read as the value it has reached so far: an open string value
//! is closed where it stops, and whatever follows the last whole value is left out.
use serde_json::Value;

#[derive(Clone, Copy)]
struct Frame {
    closer: char,
    expects_key: bool,
}

fn closers(frames: &[Frame]) -> String {
    frames.iter().rev().map(|frame| frame.closer).collect()
}

pub fn complete(text: &str) -> Option<Value> {
    if let Ok(value) = serde_json::from_str(text) {
        return Some(value);
    }
    let mut stack: Vec<Frame> = Vec::new();
    let mut cut: Option<(usize, Vec<Frame>)> = None;
    let mut in_string = false;
    let mut string_is_key = false;
    let mut escaped = false;
    for (at, ch) in text.char_indices() {
        if in_string {
            match (escaped, ch) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => {
                    in_string = false;
                    if !string_is_key {
                        cut = Some((at + 1, stack.clone()));
                    }
                }
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                string_is_key = stack
                    .last()
                    .is_some_and(|frame| frame.closer == '}' && frame.expects_key);
            }
            '{' | '[' => {
                let object = ch == '{';
                stack.push(Frame {
                    closer: if object { '}' } else { ']' },
                    expects_key: object,
                });
                cut = Some((at + 1, stack.clone()));
            }
            '}' | ']' => {
                stack.pop();
                cut = Some((at + 1, stack.clone()));
            }
            ':' => {
                if let Some(frame) = stack.last_mut() {
                    frame.expects_key = false;
                }
            }
            ',' => {
                cut = Some((at, stack.clone()));
                if let Some(frame) = stack.last_mut() {
                    frame.expects_key = frame.closer == '}';
                }
            }
            _ => {}
        }
    }
    let attempt = match (in_string, string_is_key) {
        (true, true) => None,
        (true, false) => {
            let open = match escaped {
                true => &text[..text.len() - 1],
                false => text,
            };
            Some(format!("{open}\"{}", closers(&stack)))
        }
        (false, _) => {
            let body = text.trim_end().trim_end_matches(',');
            Some(format!("{body}{}", closers(&stack)))
        }
    };
    if let Some(value) = attempt.and_then(|attempt| serde_json::from_str(&attempt).ok()) {
        return Some(value);
    }
    let (at, frames) = cut?;
    serde_json::from_str(&format!("{}{}", &text[..at], closers(&frames))).ok()
}

//! Review-history windows keep small change results intact and resume oversized review bodies.
use ::program::{Error, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use store::PageRequest;

use super::ChangeArgs;
use text_reads::WHOLE_UP_TO;
use tool_answers::page;

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Window {
    repo: String,
    number: u64,
    after: Option<String>,
    limit: Option<u64>,
    index: usize,
    offset: usize,
}

impl Window {
    pub(super) fn read(args: &ChangeArgs) -> Result<Self, Error> {
        let Some(cursor) = &args.cursor else {
            return Ok(Self {
                repo: args.repo.clone(),
                number: args.number,
                after: None,
                limit: args.limit,
                index: 0,
                offset: 0,
            });
        };
        let bytes = abi::unhex(cursor).ok_or_else(|| invalid("invalid review cursor"))?;
        let window: Self =
            serde_json::from_slice(&bytes).map_err(|_| invalid("invalid review cursor"))?;
        let matches_change = window.repo == args.repo && window.number == args.number;
        if !matches_change {
            return Err(invalid("review cursor belongs to another change"));
        }
        Ok(window)
    }

    pub(super) fn page(&self) -> Result<PageRequest, Error> {
        let mut asked = page(&self.after)?;
        asked.limit = self.limit;
        Ok(asked)
    }

    fn next(&self, count: usize, following: &Value, end: usize, bytes: usize) -> Value {
        let mut next = self.clone();
        next.offset = end;
        if end == bytes {
            next.index += 1;
            next.offset = 0;
        }
        if next.index == count {
            let Some(after) = following.as_str() else {
                return Value::Null;
            };
            next.after = Some(after.to_owned());
            next.index = 0;
        }
        json!(abi::hex(json!(next).to_string().as_bytes()))
    }
}

impl Window {
    fn candidate(&self, value: &Value, rows: &[Value], following: &Value, end: usize) -> Value {
        let mut answer = value.clone();
        let mut review = rows[self.index].clone();
        let body = review["body"].as_str().unwrap_or_default();
        let bytes = body.len();
        let shown = body[self.offset..end].to_owned();
        let partial = self.offset != 0 || end != bytes;
        if partial {
            review["body_offset"] = json!(self.offset);
            review["body_bytes"] = json!(bytes);
        }
        review["body"] = json!(shown);
        if let Some(items) = answer["reviews"].as_array_mut() {
            items.push(review);
        }
        answer["next"] = self.next(rows.len(), following, end, bytes);
        answer
    }

    pub(super) fn reply(
        mut self,
        mut value: Value,
        following: Value,
        whole: bool,
    ) -> Result<Value, Error> {
        let rows = value["reviews"]
            .as_array()
            .cloned()
            .ok_or_else(|| invalid("missing reviews"))?;
        value["reviews"] = json!([]);
        value["next"] = Value::Null;
        let budget =
            value.to_string().len() - value["reviews"].to_string().len() + WHOLE_UP_TO as usize;
        if self.index > rows.len() {
            return Err(invalid("review cursor is past this page"));
        }
        while self.index < rows.len() {
            let body = rows[self.index]["body"].as_str().unwrap_or_default();
            if !body.is_char_boundary(self.offset) {
                return Err(invalid("review cursor is not a body byte boundary"));
            }
            let answer = self.candidate(&value, &rows, &following, body.len());
            let fits = answer.to_string().len() <= budget;
            let include_review = whole || fits;
            if include_review {
                value = answer;
                self.index += 1;
                self.offset = 0;
                continue;
            }
            let has_reviews = value["reviews"]
                .as_array()
                .is_some_and(|items| !items.is_empty());
            if has_reviews {
                return Ok(value);
            }
            let mut low = self.offset;
            let mut high = body.len();
            while low < high {
                let middle = low + (high - low).div_ceil(2);
                let mut end = middle;
                while !body.is_char_boundary(end) {
                    end -= 1;
                }
                let answer = self.candidate(&value, &rows, &following, end);
                if answer.to_string().len() <= budget {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            while !body.is_char_boundary(low) {
                low -= 1;
            }
            if low == self.offset {
                return Err(invalid(
                    "review metadata leaves no room for a body slice; request whole explicitly",
                ));
            }
            return Ok(self.candidate(&value, &rows, &following, low));
        }
        Ok(value)
    }
}

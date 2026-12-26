//! The lines said of the thing a conversation is about, newest first, as that thing's own program
//! keeps them (`link_said`): asked of any program by its name for them, and none of one that keeps
//! no such lines.
use serde_json::Value;
use store::said::{Line, QUERY};
use view::Paged;
use view::host::Page;
use view::prelude::*;
use view::schema::{self, Unanswered, Unread};

use crate::record::State;

const PAGE: u64 = 40;

pub(crate) type Lines = Paged<Line, State>;

fn read(reply: &Value) -> Option<Page<Line>> {
    let page = reply.get(QUERY)?;
    let items = page.get("items")?.as_array()?.iter();
    let items = items.filter_map(|line| serde_json::from_value(line.clone()).ok());
    let next = page.get("next").filter(|next| !next.is_null());
    Some((items.collect(), next.map(|next| next.to_string().into())))
}

async fn page(host: Host, link: String, after: Option<Vec<u8>>) -> Result<Page<Line>, Error> {
    let none = (Vec::new(), None);
    let Ok(link) = ducklink::Link::parse(&link) else {
        return Ok(none);
    };
    let interface = match schema::read_for(&host, &link.program, QUERY).await {
        Ok(interface) => interface,
        Err(Unread::Refused(refusal)) => return Err(refusal),
        Err(_) => return Ok(none),
    };
    let after: Option<Value> = after.and_then(|after| serde_json::from_slice(&after).ok());
    let page = serde_json::json!({ "after": after, "limit": PAGE });
    let query = serde_json::json!({ QUERY: { "path": link.tail, "page": page } });
    match schema::ask_listing(&host, &link.program, &interface, &query).await {
        Ok(reply) => Ok(read(&reply).unwrap_or(none)),
        Err(Unanswered::Unfit(_)) => Ok(none),
        Err(unanswered) => Err(unanswered.into()),
    }
}

pub(crate) fn lines(link: String, cx: &mut Context<State>) -> Lines {
    let ask = move |reading: &view::Reading, after| page(reading.host(), link.clone(), after);
    let lines = Paged::new(ask, |record: &mut State| record.lines.as_mut(), cx);
    lines.on_moved(State::retold)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_does_not_read_leaves_the_others_and_a_null_cursor_ends_them() {
        let line = serde_json::json!({ "seq": 4, "by": 21, "time": 90, "text": "Built it." });
        let page = |next: Value| {
            let page = serde_json::json!({ "items": [line, null], "next": next, "height": 3 });
            read(&serde_json::json!({ QUERY: page })).expect("a page")
        };
        let (lines, next) = page(Value::Null);
        let said: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!((said, next), (vec!["Built it."], None));
        let (_, next) = page(serde_json::json!([4, 90]));
        assert_eq!(next, Some(b"[4,90]".to_vec()));
        assert_eq!(read(&serde_json::json!({ "other": {} })), None);
    }
}

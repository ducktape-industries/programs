//! Whether the program of a `duck://` link offers a reader something to do there (`link_actions`), asked
//! in that program's own interface: what a view that shows the link asks before it opens the thing in place.
use ::program::preview::LINK_ACTIONS;
use ducklink::Link;
use serde_json::{Value, json};
use view::Host;
use view::schema::{self, Unanswered};

/// The host or the program refused the read, or its answer did not read.
#[derive(Clone, Copy, Debug)]
pub struct Unread;

pub async fn offers_something(host: &Host, link: &str, reader: u64) -> Result<bool, Unread> {
    let Ok(link) = Link::parse(link) else {
        return Ok(false);
    };
    let program = link.program.as_str();
    let interface = schema::read_for(host, program, LINK_ACTIONS).await;
    let interface = interface.map_err(|_| Unread)?;
    let asked = json!({ LINK_ACTIONS: {"path": link.tail, "reader": reader} });
    let reply = match schema::ask(host, program, &interface, &asked).await {
        Ok(reply) => reply,
        Err(Unanswered::Unfit(_)) => return Ok(false),
        Err(Unanswered::Refused(_) | Unanswered::Illegible(_)) => return Err(Unread),
    };
    let offered = reply.get(LINK_ACTIONS).and_then(Value::as_array);
    Ok(offered.is_some_and(|actions| !actions.is_empty()))
}

//! Another program's interface and answers for the chat features that read them, by `view::schema`.
use std::rc::Rc;

use borsh_json::Interface;
use serde_json::json;
use view::Host;
use view::design;
use view::schema::{self, Unanswered};

pub(crate) async fn read(host: &Host, program: &str) -> Result<Rc<Interface>, String> {
    let interface = schema::read(host, program).await;
    interface.map_err(|unread| design::unread(program, &unread))
}

/// The host or the program refused the read, or its answer did not read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Failed;

/// What a program answers a query worded by its interface; none where it has no such query.
pub(crate) async fn ask(
    host: &Host,
    program: &str,
    query: &str,
    asked: serde_json::Value,
) -> Result<Option<serde_json::Value>, Failed> {
    let interface = schema::read_for(host, program, query).await;
    let interface = interface.map_err(|_| Failed)?;
    match schema::ask(host, program, &interface, &json!({ query: asked })).await {
        Ok(reply) => Ok(Some(reply)),
        Err(Unanswered::Unfit(_)) => Ok(None),
        Err(Unanswered::Refused(_) | Unanswered::Illegible(_)) => Err(Failed),
    }
}

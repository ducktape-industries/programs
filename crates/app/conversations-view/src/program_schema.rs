//! Destination interfaces shared by program-backed chat features (`view::schema`), worded as
//! chat says why one did not read.
use crate::words;
use borsh_json::Interface;
use std::rc::Rc;
use view::Host;
use view::design;
use view::methods::{Call, NamedQuery};
use view::schema::Unread;

pub(crate) async fn read(host: &Host, program: &str) -> Result<Rc<Interface>, String> {
    view::schema::read(host, program)
        .await
        .map_err(|unread| match unread {
            Unread::Refused(refusal) => {
                words::widget_code_unread(program, &design::sentence(&refusal))
            }
            Unread::NoProgram => words::widget_no_program(program),
            Unread::NoCode => words::widget_no_code(program),
            Unread::NoSchema => words::widget_no_schema(program),
            Unread::BadSchema => words::widget_bad_schema(program),
        })
}

/// The host or the program refused the read, or its answer did not read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Failed;

/// What a program answers a query worded by its interface; none where it has no such query.
pub(crate) async fn ask(
    host: &Host,
    program: &str,
    query: &serde_json::Value,
) -> Result<Option<serde_json::Value>, Failed> {
    let interface = read(host, program).await.map_err(|_| Failed)?;
    let Ok(body) = interface.encode_query(query) else {
        return Ok(None);
    };
    let asked = Call {
        target: program.to_owned(),
        body,
    };
    let bytes = host.ask::<NamedQuery>(asked).await.map_err(|_| Failed)?;
    let reply = interface.decode_reply(&bytes).map_err(|_| Failed)?;
    Ok(Some(reply))
}

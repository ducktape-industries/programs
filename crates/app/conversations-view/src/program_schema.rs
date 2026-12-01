//! Destination interfaces shared by program-backed chat features (`view::schema`), worded as
//! chat says why one did not read.
use crate::words;
use borsh_json::Interface;
use std::rc::Rc;
use view::Host;
use view::design;
pub(crate) use view::schema::Schemas;
use view::schema::Unread;

pub(crate) async fn read(
    host: &Host,
    program: &str,
    schemas: &Schemas,
) -> Result<Rc<Interface>, String> {
    view::schema::read(host, program, schemas)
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

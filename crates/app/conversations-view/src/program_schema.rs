//! Another program's interface for the chat features that read it, by `view::schema`.
use std::rc::Rc;

use borsh_json::Interface;
use view::Host;
use view::design;
use view::schema;

pub(crate) async fn read(host: &Host, program: &str) -> Result<Rc<Interface>, String> {
    let interface = schema::read(host, program).await;
    interface.map_err(|unread| design::unread(program, &unread))
}

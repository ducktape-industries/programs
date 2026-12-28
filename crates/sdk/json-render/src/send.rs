//! An op a reader approved on a spec, written by its program's schema and sent as the reader
//! (`NamedSubmit`), and how it ended, told to the screen that asked.
use std::rc::Rc;

use view::design;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;
use view::{Ended, Host};

use crate::draw::{OpRequest, Submit};
use crate::surface::Surface;

pub(crate) fn sending(surface: &Entity<Surface>) -> Submit {
    let surface = surface.clone();
    Rc::new(move |request: OpRequest, _: &mut Window, app: &mut App| {
        deliver(request, surface.clone(), app);
    })
}

fn deliver(request: OpRequest, surface: Entity<Surface>, app: &mut App) {
    let host = app.host();
    app.spawn(async move |cx| {
        let sent = send_op(&host, &request).await;
        let sent_to = || say!(sent_to_program, program = request.program);
        surface.update(cx, |surface, cx| {
            match sent {
                Ok(ended) => {
                    surface.ended(&request, &ended);
                    surface.tell(design::ended(&ended).unwrap_or_else(sent_to));
                }
                Err(unwritten) => {
                    surface.offer_again(&request);
                    surface.tell(unwritten);
                }
            }
            surface.keep(&host);
            cx.notify();
        });
    })
    .detach();
}

/// Sends `request` and says how it ended, or why it could not be written for its program.
async fn send_op(host: &Host, request: &OpRequest) -> Result<Ended, String> {
    let program = &request.program;
    let interface = view::schema::read(host, program)
        .await
        .map_err(|unread| design::unread(program, &unread))?;
    let body = interface
        .encode_op(&request.op)
        .map_err(|fault| fault.to_string())?;
    let call = Call {
        target: program.clone(),
        body,
    };
    let answer = host.ask::<NamedSubmit>(call).await;
    Ok(host.ended(program, answer).await)
}

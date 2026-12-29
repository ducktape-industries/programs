//! An op of a spec, written by its program's schema: what its program says it does, told to the card
//! that asks for it, and once the reader approved it, sent as them (`NamedSubmit`), and how it ended,
//! told to the screen that asked.
use std::rc::Rc;

use view::design;
use view::methods::{Call, Description, NamedSubmit};
use view::prelude::*;
use view::{Ended, Host};

use crate::draw::{Describe, OpRequest, Submit};
use crate::surface::{Shows, Surface};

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
        let sent_to = || {
            let program = design::program_name(&request.program);
            say!(sent_to_program, program)
        };
        surface.update(cx, |surface, cx| {
            match sent {
                Ok(ended) => {
                    surface.ended(&request, &ended);
                    if !ended.is_declined() {
                        surface.tell(design::ended(&ended).unwrap_or_else(sent_to));
                    }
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

pub(crate) fn describing(surface: &Entity<Surface>) -> Describe {
    let surface = surface.clone();
    Rc::new(move |request: OpRequest, app: &mut App| {
        let (host, surface) = (app.host(), surface.clone());
        surface.update(app, |surface, _| surface.show_op(&request, &Shows::Asked));
        app.spawn(async move |cx| {
            let shows = match described(&host, &request).await {
                Some(said) => Shows::Told(said),
                None => Shows::Written,
            };
            surface.update(cx, |surface, cx| {
                surface.show_op(&request, &shows);
                cx.notify();
            });
        })
        .detach();
    })
}

async fn described(host: &Host, request: &OpRequest) -> Option<Description> {
    let body = written(host, request).await.ok()?;
    let said = view::described::op(host, &request.program, body, None).await;
    said.ok().flatten()
}

/// The op's bytes as its program reads them, or why they could not be written.
async fn written(host: &Host, request: &OpRequest) -> Result<Vec<u8>, String> {
    let program = &request.program;
    let interface = view::schema::read(host, program)
        .await
        .map_err(|unread| design::unread(program, &unread))?;
    interface
        .encode_op(&request.op)
        .map_err(|fault| fault.to_string())
}

/// Sends `request` and says how it ended, or why it could not be written for its program.
async fn send_op(host: &Host, request: &OpRequest) -> Result<Ended, String> {
    let program = &request.program;
    let call = Call {
        target: program.clone(),
        body: written(host, request).await?,
    };
    let answer = host.ask::<NamedSubmit>(call).await;
    Ok(host.ended(program, answer).await)
}

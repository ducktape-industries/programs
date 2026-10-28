//! Specs in messages: a `spec` or `json-render` block drawn by json-render as it streams, and the
//! op a reader approves on one, written by the program's schema and sent as the reader.
use std::rc::Rc;

use json_render::{Hooks, OpRequest, Surface, Surfaces};
use view::design::Ladder;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;

use crate::Chat;

#[derive(Default)]
pub(crate) struct Specs {
    surfaces: Surfaces,
    schemas: crate::program_schema::Schemas,
}

pub(crate) fn draw(
    chat: &Chat,
    key: &str,
    source: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> AnyElement {
    let surface = chat.specs.surfaces.get(key);
    let hooks = hooks(&surface, cx);
    json_render::render(&surface, key, source, ladder, theme, &hooks, cx)
}

fn hooks(surface: &Surface, cx: &mut Context<Chat>) -> Hooks {
    let chat = cx.weak_entity();
    let surface = surface.clone();
    let submit = move |op: OpRequest, _: &mut Window, app: &mut App| {
        let surface = surface.clone();
        let _ = chat.update(app, |chat, cx| chat.send_spec_op(op, surface, cx));
    };
    Hooks {
        submit: Some(Rc::new(submit)),
    }
}

pub(crate) fn revision(chat: &Chat, message_id: &str) -> u64 {
    let under = format!("chat-message-{message_id}-");
    chat.specs.surfaces.revision_under(&under)
}

impl Chat {
    fn send_spec_op(&mut self, request: OpRequest, surface: Surface, cx: &mut Context<Self>) {
        let host = cx.host();
        let schemas = self.specs.schemas.clone();
        let program = request.program.clone();
        let send = async move {
            let interface = crate::program_schema::read(&host, &request.program, &schemas).await;
            let body = interface.and_then(|interface| {
                interface
                    .encode_op(&request.op)
                    .map_err(|fault| fault.to_string())
            });
            let sent = match body {
                Ok(body) => {
                    let call = Call {
                        target: request.program.clone(),
                        body,
                    };
                    let answer = host.ask::<NamedSubmit>(call).await;
                    design::failure(&answer).map_or(Ok(()), Err)
                }
                Err(why) => Err(why),
            };
            Ok::<_, Error>(sent)
        };
        cx.land(send, move |_, sent, cx| {
            let said = match sent {
                Ok(Ok(())) => format!("Sent to {program}."),
                Ok(Err(why)) => why,
                Err(refusal) => design::sentence(&refusal),
            };
            surface.tell(said);
            cx.notify();
        })
        .detach();
    }
}

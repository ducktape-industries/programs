//! Specs in messages: a `spec` or `json-render` block drawn by json-render as it streams, and the
//! op a reader approves on one, written by the program's schema and sent as the reader.
use std::collections::BTreeMap;
use std::rc::Rc;

use json_render::{Hooks, OpRequest, Settled, Surface, Surfaces};
use view::design::Ladder;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;

use crate::Conversation;

pub(crate) type Kept = BTreeMap<String, BTreeMap<String, bool>>;

#[derive(Default)]
pub(crate) struct Specs {
    surfaces: Surfaces,
    schemas: crate::program_schema::Schemas,
    pub(crate) settled_kept: Option<String>,
}

impl Specs {
    pub(crate) fn keep(&self, kept: Kept) {
        for (key, settled) in kept {
            let settled = settled.into_iter().map(|(asked, approved)| {
                let settled = match approved {
                    true => Settled::Approved,
                    false => Settled::Cancelled,
                };
                (asked, settled)
            });
            self.surfaces.get(&key).keep_settled(settled);
        }
    }

    pub(crate) fn kept(&self) -> Kept {
        let surfaces = self.surfaces.settled().into_iter();
        surfaces
            .map(|(key, settled)| {
                let approved = settled
                    .into_iter()
                    .map(|(asked, settled)| (asked, settled == Settled::Approved));
                (key, approved.collect())
            })
            .collect()
    }
}

pub(crate) fn draw(
    chat: &Conversation,
    key: &str,
    source: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let surface = chat.specs.surfaces.get(key);
    let hooks = hooks(&surface, cx);
    json_render::render(&surface, key, source, ladder, theme, &hooks, cx)
}

fn hooks(surface: &Surface, cx: &mut Context<Conversation>) -> Hooks {
    let chat = cx.weak_entity();
    let keeps = chat.clone();
    let surface = surface.clone();
    let submit = move |op: OpRequest, _: &mut Window, app: &mut App| {
        let surface = surface.clone();
        let _ = chat.update(app, |chat, cx| chat.send_spec_op(op, surface, cx));
    };
    let settled = move |app: &mut App| {
        let _ = keeps.update(app, |chat, cx| chat.save_settled(cx));
    };
    Hooks {
        submit: Some(Rc::new(submit)),
        settled: Some(Rc::new(settled)),
    }
}

pub(crate) fn revision(chat: &Conversation, message_id: &str) -> u64 {
    let under = format!("chat-message-{message_id}-");
    chat.specs.surfaces.revision_under(&under)
}

impl Conversation {
    fn send_spec_op(&mut self, request: OpRequest, surface: Surface, cx: &mut Context<Self>) {
        let host = cx.host();
        let schemas = self.specs.schemas.clone();
        let program = request.program.clone();
        let asked = request.clone();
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
        cx.land(send, move |chat, sent, cx| {
            let delivered = matches!(sent, Ok(Ok(())));
            let said = match sent {
                Ok(Ok(())) => format!("Sent to {program}."),
                Ok(Err(why)) => why,
                Err(refusal) => design::sentence(&refusal),
            };
            surface.sent(&asked, delivered);
            surface.tell(said);
            chat.save_settled(cx);
            cx.notify();
        })
        .detach();
    }
}

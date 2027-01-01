//! An op of a spec, written by its program's schema: what its program says it does, told to the card
//! that asks for it, and once the reader approved it, sent as them (`NamedSubmit`), and how it ended,
//! told to the screen that asked.
use std::rc::Rc;

use confirming_trait::{Sending, Words, in_language};
use futures::StreamExt as _;
use view::design;
use view::methods::{Call, Description, Field, HostSession, NamedSubmit, Value};
use view::prelude::*;
use view::sentence::spoken;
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

/// What its program says the op changes now, as the app's own card has it, and what the op holds where the
/// program says nothing of it or not all.
async fn described(host: &Host, request: &OpRequest) -> Option<Description> {
    let body = written(host, request).await.ok()?;
    let words = worded(host, &request.program, body.clone()).await;
    if let Some(words) = words.as_ref().filter(|words| words.is_whole) {
        return Some(told(words));
    }
    let holds = view::described::op(host, &request.program, body, None).await;
    let holds = holds.ok().flatten();
    let Some(words) = words else {
        return holds;
    };
    let mut said = told(&words);
    said.fields
        .extend(holds.into_iter().flat_map(|holds| holds.fields));
    Some(said)
}

/// None from a program that has no words for the op, as most have none for most ops.
async fn worded(host: &Host, program: &str, op: Vec<u8>) -> Option<Words> {
    let session = host.subscribe::<HostSession>(()).next().await;
    let sending = Sending {
        op,
        by: session.and_then(Result::ok)?.account,
        once_approved: false,
        block_time: None,
    };
    let asked = confirming_trait::ask::Words(sending);
    let said = host.query_of(program, asked).await.ok()?;
    in_language(&said, spoken().language()).cloned()
}

fn told(words: &Words) -> Description {
    let line = |label: &str, value: &str| Field {
        label: label.to_owned(),
        value: Value::Text(value.to_owned()),
    };
    let follows = words.follows.iter().map(|sentence| line("", sentence));
    let facts = words.facts.iter();
    let facts = facts.map(|fact| line(&fact.label, &fact.value));
    Description {
        title: words.title.clone(),
        fields: follows.chain(facts).collect(),
    }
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

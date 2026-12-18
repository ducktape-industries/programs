//! An op a reader approved on a spec, written by its program's schema and sent as the reader
//! (`NamedSubmit`), and the hooks a host view draws a spec with to send it and keep what settled.
use std::rc::Rc;

use view::Host;
use view::design;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;
use view::schema::Unread;

use crate::draw::{Hooks, OpRequest};
use crate::surface::Surface;

pub fn sending<V: View>(
    surface: &Surface,
    keep: impl Fn(&mut V, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> Hooks {
    let view = cx.weak_entity();
    let hears = view.clone();
    let surface = surface.clone();
    let keeps = keep.clone();
    let submit = move |request: OpRequest, _: &mut Window, app: &mut App| {
        let surface = surface.clone();
        let keep = keep.clone();
        let _ = view.update(app, |_, cx| deliver(request, surface, keep, cx));
    };
    let settled = move |app: &mut App| {
        let _ = hears.update(app, |view, cx| keeps(view, cx));
    };
    Hooks {
        submit: Some(Rc::new(submit)),
        settled: Some(Rc::new(settled)),
    }
}

fn deliver<V: View>(
    request: OpRequest,
    surface: Surface,
    keep: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let host = cx.host();
    let asked = request.clone();
    let sending = async move { Ok::<_, Error>(send_op(&host, &request).await) };
    cx.land(sending, move |view, sent, cx| {
        let delivered = matches!(sent, Ok(Ok(())));
        let said = match sent {
            Ok(Ok(())) => format!("Sent to {}.", asked.program),
            Ok(Err(why)) => why,
            Err(refusal) => design::sentence(&refusal),
        };
        surface.sent(&asked, delivered);
        surface.tell(said);
        keep(view, cx);
        cx.notify();
    })
    .detach();
}

pub async fn send_op(host: &Host, request: &OpRequest) -> Result<(), String> {
    let program = &request.program;
    let interface = view::schema::read(host, program)
        .await
        .map_err(|unread| unread_words(program, unread))?;
    let body = interface
        .encode_op(&request.op)
        .map_err(|fault| fault.to_string())?;
    let call = Call {
        target: program.clone(),
        body,
    };
    let answer = host.ask::<NamedSubmit>(call).await;
    design::failure(&answer).map_or(Ok(()), Err)
}

fn unread_words(program: &str, unread: Unread) -> String {
    match unread {
        Unread::Refused(refusal) => {
            format!("Reading {program}’s code: {}", design::sentence(&refusal))
        }
        Unread::NoProgram => format!("This network runs no program called {program}."),
        Unread::NoCode => format!("This node doesn’t hold {program}’s code."),
        Unread::NoSchema => {
            format!("{program}’s code carries no schema, so this op can’t be written for it.")
        }
        Unread::BadSchema => format!("{program}’s schema doesn’t read."),
    }
}

//! What is typed to follow a feed, or to change where and how often one is read.
use view::design::{self, Kind};
use view::prelude::*;

use super::Look;
use super::parts::{column, pressed, refused, verbs};
use crate::Feeds;
use crate::act::{EVERY, Form};
use crate::words;

pub(super) fn title(form: &Form) -> &'static str {
    match form.of {
        Some(_) => say!(change_a_feed),
        None => say!(follow_a_feed),
    }
}

pub(super) fn page(view: &Feeds, form: &Form, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let submit = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.send_form(cx));
    let url = Input::new("feed-url", &form.url, say!(address))
        .placeholder("https://")
        .required(true)
        .on_submit(submit);
    let url = design::field(url, ladder, theme)
        .label(say!(address))
        .caption(say!(address_of_what));
    let send = match form.of {
        Some(_) => say!(change),
        None => say!(follow),
    };
    let sends = pressed(cx, |view, cx| view.send_form(cx));
    let sends = design::button("feed-send", send, ladder, theme, sends)
        .kind(Kind::Primary)
        .enabled(form.is_whole())
        .busy(view.is_busy());
    let cancel = pressed(cx, |view, cx| view.close_form(cx));
    let cancel = design::button("feed-cancel", say!(cancel), ladder, theme, cancel);
    let heading = design::heading("feed-form-title", title(form), 1, theme);
    let of = form.of.clone().map(|name| design::quiet(name, theme));
    column(look)
        .when(!look.alone, |page| page.child(heading))
        .children(of)
        .child(url)
        .when(form.of.is_none(), |page| page.child(name(form, look, cx)))
        .child(how_often(form, look, cx))
        .child(design::quiet(say!(everyone_can_read_it), theme))
        .children(refused(view, look))
        .child(verbs(look).child(sends).child(cancel.kind(Kind::Quiet)))
        .into_any_element()
}

fn name(form: &Form, look: Look, cx: &mut Context<Feeds>) -> impl IntoElement + use<> {
    let submit = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.send_form(cx));
    let name = Input::new("feed-name", &form.name, say!(name))
        .required(true)
        .on_submit(submit);
    design::field(name, look.ladder, look.theme)
        .label(say!(name))
        .caption(say!(name_is_a_path))
}

/// A feed that is read by another measure than those offered shows none picked, and keeps its own.
fn how_often(form: &Form, look: Look, cx: &mut Context<Feeds>) -> impl IntoElement + use<> {
    let (ladder, theme) = (look.ladder, look.theme);
    let picks = cx.processor(|view: &mut Feeds, at: usize, _, cx| {
        if let Some(every) = EVERY.get(at) {
            view.looks_every(*every, cx);
        }
    });
    let picked = EVERY.iter().position(|every| *every == form.every);
    let choices = EVERY.map(|every| {
        let id = ElementId::from(SharedString::from(format!("feed-every-{every}")));
        (id, SharedString::from(words::offered(every)))
    });
    let label = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(say!(how_often));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(label)
        .child(design::segmented(
            "feed-every",
            say!(how_often),
            ladder,
            theme,
            picked,
            choices,
            picks,
        ))
}

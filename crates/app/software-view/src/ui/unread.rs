//! What of the page could not be read, each part with its own way to read it again: the rest of the
//! page stands without it, and a part being read again keeps its words, so nothing under them moves (README).
use view::prelude::*;
use view::{Div, Stateful};

use super::On;
use crate::shelf::Offering;
use crate::{Software, is_on_its_way};

pub const READING: &str = "Reading";

pub struct Part {
    pub name: &'static str,
    pub words: String,
    pub is_read_again: bool,
    pub reads_again: fn(&mut Software, &mut Context<Software>),
}

pub fn again(on: On, part: Part, cx: &mut Context<Software>) -> Stateful<Div> {
    if part.is_read_again {
        return design::refused_again(part.name, part.words, on.ladder, on.theme).flex_shrink_0();
    }
    let reads_again = part.reads_again;
    let retry =
        cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| reads_again(view, cx));
    design::refused(part.name, part.words, on.ladder, on.theme, retry).flex_shrink_0()
}

pub fn reading(name: &str, on: On) -> Stateful<Div> {
    let facts = design::coming(format!("{name}-reading"), READING, on.ladder, on.theme).inset();
    let facts = facts.facts(design::placeholder::ROWS).build();
    facts.flex_shrink_0()
}

pub fn parts(on: On, cx: &mut Context<Software>) -> Vec<Stateful<Div>> {
    let On { shelf, view, .. } = on;
    let offers = match &shelf.offering {
        Offering::Unread(refusal) => Some(refusal),
        Offering::Apps | Offering::Nothing => None,
    };
    let offered = offers.map(|refusal| Part {
        name: "apps-offered",
        words: unread("What this node offers could not be read", refusal),
        is_read_again: is_on_its_way(&view.catalog),
        reads_again: Software::reread_catalog,
    });
    let sent = shelf.sent_unread.as_ref().map(|refusal| Part {
        name: "apps-sent",
        words: unread("What other networks sent could not be read", refusal),
        is_read_again: is_on_its_way(&view.sent),
        reads_again: Software::reread_sent,
    });
    let planned = shelf.pack.unread.as_ref().map(|refusal| Part {
        name: "apps-planned",
        words: unread(
            "What is planned here could not be read, so no app can be added or updated",
            refusal,
        ),
        is_read_again: is_on_its_way(&view.plan),
        reads_again: Software::reread_plan,
    });
    let followed = shelf.senders_unread.as_ref().map(|refusal| Part {
        name: "apps-followed",
        words: unread("Whose updates come here could not be read", refusal),
        is_read_again: is_on_its_way(&view.senders),
        reads_again: Software::reread_senders,
    });
    let each = [offered, sent, planned, followed].into_iter().flatten();
    each.map(|part| again(on, part, cx)).collect()
}

fn unread(what: &str, refusal: &Error) -> String {
    format!("{what}: {}", design::sentence(refusal))
}

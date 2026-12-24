//! What of the page could not be read, each part with its own way to read it again: the rest of the
//! page stands without it (README).
use view::prelude::*;
use view::{Div, Stateful};

use super::On;
use crate::Apps;
use crate::shelf::Offering;

type ReadsAgain = fn(&mut Apps, &mut Context<Apps>);

fn part(
    on: On,
    (name, words, refusal): (&str, &str, &Error),
    reads_again: ReadsAgain,
    cx: &mut Context<Apps>,
) -> Stateful<Div> {
    let retry = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| reads_again(view, cx));
    let words = format!("{words}: {}", design::sentence(refusal));
    design::refused(name, words, on.ladder, on.theme, retry).flex_shrink_0()
}

pub fn parts(on: On, cx: &mut Context<Apps>) -> Vec<Stateful<Div>> {
    let shelf = on.shelf;
    let offers = match &shelf.offering {
        Offering::Unread(refusal) => Some(refusal),
        Offering::Apps | Offering::Nothing => None,
    };
    let each: [(&str, &str, Option<&Error>, ReadsAgain); 4] = [
        (
            "apps-offered",
            "What this node offers could not be read",
            offers,
            Apps::reread_catalog,
        ),
        (
            "apps-sent",
            "What other networks sent could not be read",
            shelf.sent_unread.as_ref(),
            Apps::reread_sent,
        ),
        (
            "apps-planned",
            "What is planned here could not be read, so no app can be added or updated",
            shelf.pack.unread.as_ref(),
            Apps::reread_plan,
        ),
        (
            "apps-followed",
            "Whose updates come here could not be read",
            shelf.following_unread.as_ref(),
            Apps::reread_following,
        ),
    ];
    let mut lines = Vec::new();
    for (name, words, refusal, reads_again) in each {
        let line = refusal.map(|refusal| part(on, (name, words, refusal), reads_again, cx));
        lines.extend(line);
    }
    lines
}

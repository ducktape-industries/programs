//! What waits on an app whose update came from a release channel: what it changes, and going on with
//! it, or who reviews it first (README).
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::words::{NOT_YOURS_TO_RELEASE, UNTIL_THEN, around};
use super::{On, danger, group, heading, problems};
use crate::channel::{Stands, Update};
use crate::{Apps, Busy};

const HELD: &str = "The new code would break apps that run here, so it is held.";

fn facts(on: On, update: &Update) -> Div {
    let release = design::grouped(update.release);
    let from = format!("{} · release {release}", update.channel);
    group()
        .child(design::fact(
            "What changes",
            update.note.clone(),
            on.ladder,
            on.theme,
        ))
        .child(design::fact("From", from, on.ladder, on.theme))
}

fn review(on: On, update: &Update) -> Div {
    let title = on.shelf.title(&update.app);
    let whose = match (update.yours, update.reviewer.as_deref()) {
        (true, _) => "You review it, and it updates once you apply it.".to_owned(),
        (false, Some(name)) => {
            format!("{name} reviews it, and {title} updates once {name} applies it.")
        }
        (false, None) => {
            format!(
                "Whoever holds release's name reviews it, and {title} updates once they apply it."
            )
        }
    };
    group()
        .child(heading("In review", on))
        .child(design::quiet(HELD, on.theme))
        .child(design::quiet(format!("{whose} {UNTIL_THEN}"), on.theme))
}

fn stands_words(on: On, stands: &Stands) -> Div {
    let quiet = |words: &'static str| design::quiet(words, on.theme);
    match stands {
        Stands::Failed(why) => danger(format!("Fetching its code failed: {why}"), on),
        Stands::Refused(why) => danger(format!("The network refused it: {why}"), on),
        Stands::NotLanded(why) => danger(format!("It did not update: {why}"), on),
        Stands::Fetching => quiet("Its new code is being fetched."),
        Stands::Setting => quiet("Its new code is here, and its update is being scheduled."),
        Stands::ReadyToSet => quiet("Its new code is here. Whoever holds its name schedules it."),
        Stands::Waits | Stands::Lands(_) | Stands::Review(_) => {
            quiet("Updating fetches the new code and schedules it.")
        }
    }
}

fn go(on: On, update: &Update, cx: &mut Context<Apps>) -> Option<Div> {
    if !update.goes_by_the_reader() {
        return None;
    }
    let has_failed = matches!(
        update.stands,
        Stands::Failed(_) | Stands::Refused(_) | Stands::NotLanded(_)
    );
    let label = match has_failed {
        true => "Try again",
        false => "Update",
    };
    let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.go(cx));
    let verb = design::button("apps-update", label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Going));
    Some(div().flex().child(verb))
}

pub fn groups(on: On, app: &str, cx: &mut Context<Apps>) -> Vec<Div> {
    let Some(update) = on.shelf.released(app) else {
        return Vec::new();
    };
    let facts = facts(on, update);
    match &update.stands {
        Stands::Review(_) => vec![facts, review(on, update)],
        Stands::Lands(at) => {
            let head = heading(format!("Updates {}", around(on, *at)), on);
            let lands = group()
                .child(head)
                .child(design::quiet(UNTIL_THEN, on.theme));
            vec![facts, lands]
        }
        stands => {
            let is_anothers = update.waits && !update.yours;
            let anothers = is_anothers.then(|| design::quiet(NOT_YOURS_TO_RELEASE, on.theme));
            let goes_by_vote_here = on.shelf.packed(app).is_some();
            let says = (!goes_by_vote_here).then(|| stands_words(on, stands));
            let facts = facts
                .children(says)
                .children(anothers)
                .children(problems(on.view.said(&[Busy::Going]), on))
                .children(go(on, update, cx));
            vec![facts]
        }
    }
}

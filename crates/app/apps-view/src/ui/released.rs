//! What a followed network sent for an app: what it changes, why it was not put on by itself, and
//! having it brought here where its bytes are not here yet, or stopping that (README).
use release_contract::LinkId;
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::words::{NOT_YOURS_TO_FETCH, UNTIL_THEN, when};
use super::{On, group, heading, unread, went};
use crate::channel::{Stands, Update};
use crate::{Apps, Busy, pack};

const HELD: &str =
    "It was not installed by itself, because the new code may not fit what runs here.";
const BROUGHT_FIRST: &str = "Updating brings it here first. It is put on by the press after that.";
const GOES_ON_BY_ITSELF: &str = "Updating brings it here, and it is then put on by itself.";
const CHANGES_SETTINGS: &str = "It also changes the app's own settings, which this page does not do. Whoever holds the app's name puts it on.";

pub fn numbered(n: u64) -> String {
    format!("release {}", design::grouped(n))
}

pub fn from_words(on: On, link: LinkId, channel: &str, n: u64) -> String {
    let release = numbered(n);
    match on.shelf.sender(link, channel) {
        Some(sender) => format!("{sender} · {release}"),
        None => release,
    }
}

fn facts(on: On, update: &Update) -> Div {
    let from = from_words(on, update.link, &update.channel, update.release);
    let changes = (!update.note.is_empty()).then(|| {
        let note = update.note.clone();
        design::fact("What changes", note, on.ladder, on.theme)
    });
    group()
        .children(changes)
        .child(design::fact("From", from, on.ladder, on.theme))
}

fn trouble(on: On, update: &Update) -> Option<Div> {
    let still_waits = on.shelf.pack.stands(&update.app) == pack::Stands::Differs;
    let words = match &update.stands {
        Stands::Refused(why) => unread(
            "apps-update-refused",
            format!("The network refused it: {why}"),
            on,
        ),
        Stands::NotLanded(why) => unread(
            "apps-update-refused",
            format!("It did not update: {why}"),
            on,
        ),
        Stands::Review(_) => design::quiet(HELD, on.theme),
        _ => return None,
    };
    still_waits.then_some(words)
}

fn stands_words(on: On, update: &Update) -> Option<Div> {
    let quiet = |words: &'static str| Some(design::quiet(words, on.theme));
    match &update.stands {
        Stands::Failed(why) => Some(unread(
            "apps-fetch-failed",
            format!("Bringing it here failed: {why}"),
            on,
        )),
        Stands::Fetching => quiet("Its new code is being brought here."),
        Stands::Setting => quiet("Its new code is here, and its update is being scheduled."),
        Stands::Waits if update.changes_settings => quiet(CHANGES_SETTINGS),
        Stands::Waits => quiet(match on.shelf.goes_on_by_itself(update) {
            true => GOES_ON_BY_ITSELF,
            false => BROUGHT_FIRST,
        }),
        Stands::ReadyToSet | Stands::Refused(_) | Stands::NotLanded(_) | Stands::Review(_) => {
            quiet(CHANGES_SETTINGS)
        }
        Stands::Lands(_) => None,
    }
}

fn fetch(on: On, update: &Update, cx: &mut Context<Apps>) -> Option<Div> {
    if !update.is_the_readers_to_fetch() {
        return None;
    }
    let label = match &update.stands {
        Stands::Failed(_) => "Try again",
        _ => "Update",
    };
    let arrival = update.arrival;
    let pressed = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.fetch(vec![arrival], false, cx);
    });
    let verb = design::button("apps-update", label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Fetching { all: false }));
    Some(div().flex().child(verb))
}

fn stop(on: On, update: &Update, cx: &mut Context<Apps>) -> Option<Div> {
    if !update.is_the_readers_to_stop() {
        return None;
    }
    let arrival = update.arrival;
    let pressed = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.stop_fetching(arrival, cx);
    });
    let (id, label) = ("apps-stop-fetching", "Stop fetching");
    let verb = design::button(id, label, on.ladder, on.theme, pressed)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Stopping));
    Some(div().flex().child(verb))
}

pub fn groups(on: On, app: &str, cx: &mut Context<Apps>) -> Vec<Div> {
    let Some(update) = on.shelf.released(app) else {
        return Vec::new();
    };
    let facts = facts(on, update);
    if update.is_here {
        return vec![facts.children(trouble(on, update))];
    }
    let lands = match &update.stands {
        Stands::Lands(at) => Some(
            group()
                .child(heading(format!("Updates {}", when(on, *at)), on))
                .child(design::quiet(UNTIL_THEN, on.theme)),
        ),
        _ => None,
    };
    let is_anothers = update.waits_to_be_fetched() && !update.yours;
    let anothers = is_anothers.then(|| design::quiet(NOT_YOURS_TO_FETCH, on.theme));
    let said = went(on, &[Busy::Fetching { all: false }, Busy::Stopping]);
    let facts = facts
        .children(stands_words(on, update))
        .children(anothers)
        .children(said)
        .children(fetch(on, update, cx))
        .children(stop(on, update, cx));
    [facts].into_iter().chain(lands).collect()
}

//! What a followed network sent for an app: what it changes, why it was not put on by itself, and
//! having it brought here where its bytes are not here yet, or stopping that (README).
use release_contract::LinkId;
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::words::when;
use super::{On, group, heading, unread, verb, went};
use crate::channel::{Stands, Update};
use crate::{Busy, Software, pack};

pub fn numbered(n: u64) -> String {
    say!(release_n, n)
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
        design::fact(say!(what_changes), note, on.ladder, on.theme)
    });
    group()
        .children(changes)
        .child(design::fact(say!(from), from, on.ladder, on.theme))
}

fn trouble(on: On, update: &Update) -> Option<Div> {
    let still_waits = on.shelf.pack.stands(&update.app) == pack::Stands::Differs;
    let words = match &update.stands {
        Stands::Refused(why) => {
            unread("apps-update-refused", say!(network_refused_it_why, why), on)
        }
        Stands::NotLanded(_) if on.shelf.pack.did_not_change(&update.app).is_some() => {
            return None;
        }
        Stands::NotLanded(why) => {
            unread("apps-update-refused", say!(it_did_not_update_why, why), on)
        }
        Stands::Review(_) => design::quiet(say!(it_was_not_installed_by), on.theme),
        _ => return None,
    };
    still_waits.then_some(words)
}

fn stands_words(on: On, update: &Update) -> Option<Div> {
    let quiet = |words: &'static str| Some(design::quiet(words, on.theme));
    match &update.stands {
        Stands::Failed(why) => Some(unread(
            "apps-fetch-failed",
            say!(bringing_it_here_failed_why, why),
            on,
        )),
        Stands::Fetching => quiet(say!(its_new_code_is_being)),
        Stands::Setting => quiet(say!(its_new_code_is_here)),
        Stands::Waits if update.changes_settings => quiet(say!(it_also_changes_apps_own)),
        Stands::Waits => quiet(match on.shelf.goes_on_by_itself(update) {
            true => say!(its_new_code_comes_here),
            false => say!(its_new_code_has_to),
        }),
        Stands::ReadyToSet | Stands::Refused(_) | Stands::NotLanded(_) | Stands::Review(_) => {
            quiet(say!(it_also_changes_apps_own))
        }
        Stands::Lands(_) => None,
    }
}

fn fetch(on: On, update: &Update, cx: &mut Context<Software>) -> Option<Div> {
    if !update.is_the_readers_to_fetch() {
        return None;
    }
    let label = match &update.stands {
        Stands::Failed(_) => say!(try_again),
        _ => say!(bring_it_here),
    };
    let arrival = update.arrival;
    let pressed = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| {
        view.fetch(arrival, cx);
    });
    let id = ("apps-fetch", label.to_owned());
    Some(verb(on, id, Kind::Primary, Busy::Fetching, pressed))
}

fn stop(on: On, update: &Update, cx: &mut Context<Software>) -> Option<Div> {
    if !update.is_the_readers_to_stop() {
        return None;
    }
    let arrival = update.arrival;
    let pressed = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| {
        view.stop_fetching(arrival, cx);
    });
    let id = ("apps-stop-fetching", say!(stop_fetching).to_owned());
    Some(verb(on, id, Kind::Outline, Busy::Stopping, pressed))
}

pub fn groups(on: On, app: &str, cx: &mut Context<Software>) -> Vec<Div> {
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
                .child(heading(
                    "apps-head-updates",
                    say!(updates_at, at = when(on, *at)),
                    on,
                ))
                .child(design::quiet(say!(until_then_it_runs_as), on.theme)),
        ),
        _ => None,
    };
    let is_anothers = update.waits_to_be_fetched() && !update.yours;
    let anothers =
        is_anothers.then(|| design::quiet(say!(whoever_this_network_tells_of), on.theme));
    let said = went(on, &[Busy::Fetching, Busy::Stopping]);
    let facts = facts
        .children(stands_words(on, update))
        .children(anothers)
        .children(fetch(on, update, cx))
        .children(stop(on, update, cx))
        .children(said);
    [facts].into_iter().chain(lands).collect()
}

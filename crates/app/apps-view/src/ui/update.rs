//! An app whose code differs from the pack's: what updates with it, what the network newly allows,
//! when it comes or how its votes stand, and its buttons.
use std::collections::BTreeMap;

use hosting_view::{ON_A_NODE, Row};
use programs_contract::Op;
use schedule_view::Way;
use view::Div;
use view::design::Kind;
use view::methods::catalog::Offered;
use view::prelude::*;

use super::detail::{NOT_ON_A_NODE, checked};
use super::words::{UNTIL_THEN, around, counted, joined, many};
use super::{On, danger, group, heading, problems, warning};
use crate::pack::{Checked, Next, Pack, Stands};
use crate::{Apps, Busy, old_page, web_app};

const BEFORE: &str = "Updating first checks that the new code fits what runs here. If more has to change than this app, you are asked once more.";
const THE_OLD_PAGE: &str =
    "This page adds, updates and takes back every app, so the old one, which could only add, goes.";
const WEB_APP_GOES_UP: &str = "The web app goes up as soon as the vote passes.";
const DOES_NOT_FIT: &str = "The new code does not fit what runs here, so nothing was scheduled.";

fn together_words(checked: Option<&Checked>, app: &str) -> &'static str {
    let goes_later = checked.is_some_and(|checked| checked.goes_after_programs(app));
    match goes_later {
        true => "Updates first",
        false => "Updates together",
    }
}

fn together(on: On, checked: &Checked, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let others = checked.apps.iter().filter(|(id, _)| id != app);
    let others = others.filter_map(|(id, _)| pack.offer(id));
    let each = others.map(|offer| {
        let is_added = !on.shelf.runs(&offer.id);
        let words = match is_added {
            true => format!("{}, added new", offer.summary),
            false => offer.summary.clone(),
        };
        design::fact(offer.title.clone(), words, on.ladder, on.theme)
    });
    let each: Vec<Div> = each.collect();
    let head = heading(together_words(Some(checked), app), on);
    (!each.is_empty()).then(|| group().child(head).children(each))
}

fn until_then(on: On, app: &str, moves: usize) -> String {
    let is_voted_back = on.shelf.pack.have_voted_to_take_back(app);
    let several = design::grouped(moves as u64);
    match (is_voted_back, moves) {
        (false, 0 | 1) => UNTIL_THEN.to_owned(),
        (false, _) => format!(
            "These {several} apps change together then. Until then everything runs as it does now."
        ),
        (true, 0 | 1) => "Your vote to take it back is in. It still updates then unless other validators take it back here too.".to_owned(),
        (true, _) => "Your vote to take them back is in. They still update then unless other validators take them back here too.".to_owned(),
    }
}

fn move_words(on: On, offer: &Offered, next: &Next, lands_at: Option<u64>) -> String {
    let (pack, app) = (&on.shelf.pack, offer.id.as_str());
    let goes_next = next.sends().contains(&app);
    if goes_next {
        let votes = match next {
            Next::Send { at, .. } if app != web_app::ID => pack.votes_at(app, *at),
            _ => pack.web_votes(),
        };
        let counted = votes.map(|votes| counted(votes, pack.needed));
        return counted.unwrap_or_else(|| "next".to_owned());
    }
    match (pack.stands(app), pack.votes_to_take_back(app)) {
        (Stands::Lands(_), Some(votes)) => format!(
            "{} of {} to take it back",
            design::grouped(votes),
            many(pack.needed as usize, "vote", "votes")
        ),
        (Stands::Lands(at), None) if Some(at) == lands_at => offer.summary.clone(),
        (Stands::Lands(at), None) => format!("updates {}", around(on, at)),
        (Stands::Gathering { votes, .. }, _) => counted(votes, pack.needed),
        (Stands::Same | Stands::NotOffered, _) => "runs the new code".to_owned(),
        (Stands::Differs | Stands::OtherwiseNamed, _) => "waits".to_owned(),
    }
}

fn moving(on: On, app: &str, listed: &[&Offered], next: &Next) -> Div {
    let pack = &on.shelf.pack;
    let lands_at = match pack.stands(app) {
        Stands::Lands(at) => Some(at),
        _ => None,
    };
    let comes = match app {
        old_page::ID => "Goes",
        _ => "Updates",
    };
    let head = match (lands_at, pack.stands(app)) {
        (Some(at), _) => format!("{comes} {}", around(on, at)),
        (None, Stands::Gathering { .. }) => "Waiting for votes".to_owned(),
        _ => together_words(checked(on, app), app).to_owned(),
    };
    let with_it = listed.iter();
    let with_it = with_it.filter(|offer| pack.stands(&offer.id) == pack.stands(app));
    let says = lands_at.map(|_| until_then(on, app, with_it.count()));
    let has_votes = pack.votes_to_take_back(app).is_some();
    let is_alone = listed.len() == 1 && lands_at.is_some() && !has_votes;
    let rows = listed.iter().filter(|_| !is_alone).map(|offer| {
        let words = move_words(on, offer, next, lands_at);
        design::fact(offer.title.clone(), words, on.ladder, on.theme)
    });
    group()
        .child(heading(head, on))
        .children(says.map(|words| design::quiet(words, on.theme)))
        .children(rows)
}

fn allows(on: On, asks: &BTreeMap<String, Row>) -> Div {
    let (ladder, theme) = (on.ladder, on.theme);
    let (title, does) = match on.shelf.pack.voices.is_empty() {
        true => (
            NOT_ON_A_NODE,
            "Only the validators' vote allows that, and until it does, this does not work:",
        ),
        false => (
            "Newly allowed on a node",
            "Updating also votes to allow it:",
        ),
    };
    let lead = format!("{ON_A_NODE} The new code does more there. {does}");
    let each = asks.iter().map(|(app, row)| {
        let asks = div().flex().flex_col().children(row.asks());
        let asks = asks.children(row.unnamed());
        design::fact(on.shelf.title(app).to_owned(), asks, ladder, theme)
    });
    group()
        .child(heading(title, on))
        .child(design::quiet(lead, theme))
        .children(each)
}

fn refused(on: On, checked: &Checked, cx: &mut Context<Apps>) -> Div {
    let asked = checked.asked.clone();
    let again = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let verb = design::button("apps-try-again", "Try again", on.ladder, on.theme, again)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Checking));
    let breaks = checked.breaks.iter().cloned();
    group()
        .child(danger(DOES_NOT_FIT, on))
        .children(breaks.map(|why| design::quiet(why, on.theme)))
        .child(div().flex().child(verb))
}

fn cast_words(on: On, listed: &[&Offered]) -> Option<String> {
    let listed: Vec<&str> = listed.iter().map(|offer| offer.id.as_str()).collect();
    let pack = &on.shelf.pack;
    let at = pack.clock.at(pack.cast(&listed)?);
    Some(format!(
        "A vote already cast cannot be withdrawn: it can still pass before {at}."
    ))
}

fn after_programs_words(on: On, checked: &Checked) -> Option<String> {
    let programs = on.shelf.title(programs_contract::PROGRAM);
    Some(match checked.after_programs.as_slice() {
        [] => return None,
        [app] => {
            let app = on.shelf.title(app);
            format!(
                "{app} goes after {programs}: the {programs} this network runs now may refuse a change made for the new one. Update {app} once {programs} has landed."
            )
        }
        apps => format!(
            "{} more apps go after {programs}: the {programs} this network runs now may refuse changes made for the new one. Update them once {programs} has landed.",
            design::grouped(apps.len() as u64)
        ),
    })
}

fn checked_words(pack: &Pack, steps: &[(Op, Way)]) -> String {
    let fits = match steps.len() {
        1 => "Checked: the new code fits what runs.".to_owned(),
        several => format!(
            "Checked: the new code fits what runs, once these {} apps update together.",
            design::grouped(several as u64)
        ),
    };
    let them = match steps.len() {
        1 => "it",
        2 => "both",
        _ => "all of them",
    };
    let is_voted = steps.iter().any(|(_, way)| *way == Way::Vote);
    let passes_alone = pack.voices.len() as u64 >= pack.needed;
    let by = match (is_voted, passes_alone) {
        (false, _) if steps.len() == 1 => "You hold its name.".to_owned(),
        (false, _) => "You hold their names.".to_owned(),
        (true, true) => format!("Your validator vote updates {them}."),
        (true, false) => format!(
            "It takes {}, and this casts yours.",
            many(pack.needed as usize, "validator vote", "validator votes")
        ),
    };
    format!("{fits} {by}")
}

fn next_words(on: On, is_started: bool, next: &Next) -> Option<String> {
    let pack = &on.shelf.pack;
    let words = match next {
        Next::Nothing => return None,
        Next::NotYours(apps) => {
            let names: Vec<&str> = apps.iter().map(|app| on.shelf.title(app)).collect();
            format!(
                "You cannot update {}: its holder or the validators' vote does.",
                joined(&names)
            )
        }
        Next::NeedsBulk(apps) => format!(
            "These {} apps update together, all of them or none. This network can do that from protocol {}, so its validators vote that first. Then update them here.",
            design::grouped(*apps as u64),
            abi::version::Version::Bulk as u64
        ),
        Next::Votes(at) => format!(
            "Your votes are in. Other validators vote by updating the same apps here before {}.",
            pack.clock.at(*at)
        ),
        Next::WebAppVoted => {
            "Your vote is in. The web app goes up once enough other validators update it here."
                .to_owned()
        }
        Next::VoteWebApp(_) => WEB_APP_GOES_UP.to_owned(),
        Next::Send { .. } if next.sends() == [old_page::ID] => THE_OLD_PAGE.to_owned(),
        Next::Send { at, .. } if is_started => {
            format!("What is left updates together {}.", around(on, *at))
        }
        Next::Send { steps, .. } => checked_words(pack, steps),
    };
    Some(match next {
        Next::Send { web: Some(_), .. } => format!("{words} {WEB_APP_GOES_UP}"),
        _ => words,
    })
}

fn sends_label(on: On, sends: &[&str], app: &str) -> String {
    match sends {
        [old_page::ID] if app == old_page::ID => "Remove".to_owned(),
        [old_page::ID] => format!("Remove {}", on.shelf.title(old_page::ID)),
        [app] => format!("Update {}", on.shelf.title(app)),
        many => format!("Update {} apps", design::grouped(many.len() as u64)),
    }
}

pub fn take_back(on: On, app: &str, cx: &mut Context<Apps>) -> Option<AnyElement> {
    let cancels = on.shelf.pack.take_back(&on.view.reader, app);
    if cancels.is_empty() {
        return None;
    }
    let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.take_back(cx));
    let verb = design::button("apps-take-back", "Take back", on.ladder, on.theme, pressed)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::TakingBack));
    Some(verb.into_any_element())
}

fn start(on: On, app: &str, cx: &mut Context<Apps>) -> AnyElement {
    let label = match app {
        old_page::ID => "Remove",
        _ => "Update",
    };
    let asked = vec![app.to_owned()];
    let pressed = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let verb = design::button("apps-update", label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Checking));
    verb.into_any_element()
}

fn send(on: On, sends: &[&str], app: &str, cx: &mut Context<Apps>) -> AnyElement {
    let label = sends_label(on, sends, app);
    let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.update(cx));
    let verb = design::button("apps-update-checked", label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Updating));
    verb.into_any_element()
}

fn waits_for_a_check(pack: &Pack, app: &str) -> bool {
    match pack.stands(app) {
        Stands::Differs => true,
        Stands::Gathering { .. } => pack.offer(app).is_some_and(|offer| !pack.voted(offer)),
        _ => false,
    }
}

fn acts(
    on: On,
    app: &str,
    listed: Option<&[&Offered]>,
    next: &Next,
    cx: &mut Context<Apps>,
) -> Option<Div> {
    let (view, theme) = (on.view, on.theme);
    let checked = checked(on, app);
    let is_unchecked = checked.is_none() && waits_for_a_check(&on.shelf.pack, app);
    let before = match app {
        old_page::ID => THE_OLD_PAGE,
        _ => BEFORE,
    };
    let before = is_unchecked.then(|| design::quiet(before, theme));
    let words = next_words(on, listed.is_some(), next).map(|words| match next {
        Next::NeedsBulk(_) | Next::Votes(_) | Next::WebAppVoted => warning(words, on),
        _ => design::quiet(words, theme),
    });
    let after_programs = checked.and_then(|checked| after_programs_words(on, checked));
    let cast = listed.and_then(|listed| cast_words(on, listed));
    let quiet = after_programs.into_iter().chain(cast);
    let said = view.said(&[Busy::Checking, Busy::Updating, Busy::TakingBack]);
    let sends = next.sends();
    let start = is_unchecked.then(|| start(on, app, cx));
    let send = (!sends.is_empty()).then(|| send(on, &sends, app, cx));
    let verbs = start.into_iter().chain(send);
    let verbs: Vec<AnyElement> = verbs.chain(take_back(on, app, cx)).collect();
    let words = before.into_iter().chain(words);
    let words = words.chain(quiet.map(|words| design::quiet(words, theme)));
    let words: Vec<Div> = words.chain(problems(said, on)).collect();
    let has_nothing_to_say = words.is_empty() && verbs.is_empty();
    if has_nothing_to_say {
        return None;
    }
    let verbs = (!verbs.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .gap(design::space::SM)
            .children(verbs)
    });
    Some(group().children(words).children(verbs))
}

pub fn groups(on: On, app: &str, cx: &mut Context<Apps>) -> Vec<Div> {
    let shelf = on.shelf;
    if shelf.packed(app).is_none() {
        return Vec::new();
    }
    let pack = &shelf.pack;
    let checked = checked(on, app);
    if let Some(broken) = checked.filter(|checked| !checked.breaks.is_empty()) {
        return vec![refused(on, broken, cx)];
    }
    let next = checked.map_or(Next::Nothing, |checked| pack.next(checked));
    let listed = pack.listed_with(app, checked);
    let is_started = listed.iter().any(|offer| pack.is_moving(&offer.id));
    let first = match is_started {
        true => Some(moving(on, app, &listed, &next)),
        false => checked.and_then(|checked| together(on, checked, app)),
    };
    let asks = checked.and_then(|checked| pack.asks_with(checked));
    let asks = asks.map(|asks| allows(on, asks));
    let started = is_started.then_some(listed.as_slice());
    let acts = acts(on, app, started, &next, cx);
    first.into_iter().chain(asks).chain(acts).collect()
}

//! An app whose code differs from the pack's: what updates with it, what the network newly allows,
//! when it comes or how its votes stand, and its buttons.
use std::collections::{BTreeMap, BTreeSet};

use hosting_view::{ON_A_NODE, Row};
use programs_contract::Op;
use schedule_view::Way;
use view::Div;
use view::design::Kind;
use view::methods::catalog::Offered;
use view::prelude::*;

use super::detail::{NOT_ON_A_NODE, checked};
use super::words::{UNTIL_THEN, counted, joined, many, when};
use super::{On, danger, group, heading, problems, warning};
use crate::by_vote::Goes;
use crate::pack::{Asked, Checked, Next, Pack, Stands};
use crate::{Apps, Busy, core_row, old_page};

const BEFORE: &str = "Updating first checks that the new code fits what runs here. If more has to change than this app, you are asked once more.";
const THE_OLD_PAGE: &str =
    "This page adds, updates and takes back every app, so the old one, which could only add, goes.";
const DOES_NOT_FIT: &str =
    "The new code does not fit what runs here, so this app stays on the code it runs.";
const COMPUTERS_RESTART: &str = "the network pauses for a moment while each computer restarts into the new version, then goes on by itself.";
const OLDER_COMPUTERS_STOP: &str =
    "A computer still on an older version stops following it until it is updated.";

fn together_words(checked: Option<&Checked>, app: &str) -> &'static str {
    let goes_later = checked.is_some_and(|checked| checked.later.contains_key(app));
    match goes_later {
        true => "Updates first",
        false => "Updates together",
    }
}

fn together(on: On, checked: &Checked, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let goes_apart = pack.by_vote(app).is_some() && !checked.later.contains_key(app);
    let others = checked.apps.iter().filter(|(id, _)| id != app);
    let others = others.filter(|(id, _)| !goes_apart && pack.by_vote(id).is_none());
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

fn until_then(on: On, app: &str, at: u64, moves: usize) -> String {
    let is_voted_back = on.shelf.pack.have_voted_to_take_back(app);
    let several = design::grouped(moves as u64);
    match (is_voted_back, moves) {
        (false, 0 | 1) => UNTIL_THEN.to_owned(),
        (false, _) if !on.shelf.pack.is_ahead(at) => format!(
            "Each of these {several} apps changes once the network is ready for it. Until then it runs as it does now."
        ),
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
            Next::Send { at: Some(at), .. } if pack.by_vote(app).is_none() => {
                pack.votes_at(app, *at)
            }
            _ => pack.ballot_votes(app),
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
        (Stands::Lands(at), None) => format!("updates {}", when(on, at)),
        (Stands::Gathering { votes, .. }, _) => counted(votes, pack.needed),
        (Stands::Same | Stands::NotOffered, _) => "runs the new code".to_owned(),
        (Stands::Moving, _) => "its computers restart into it".to_owned(),
        (Stands::Differs | Stands::Elsewhere | Stands::Unread | Stands::OtherwiseNamed, _) => {
            "waits".to_owned()
        }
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
        (Some(at), _) => format!("{comes} {}", when(on, at)),
        (None, Stands::Gathering { .. }) => "Waiting for votes".to_owned(),
        _ => together_words(checked(on, app), app).to_owned(),
    };
    let with_it = listed.iter();
    let with_it = with_it.filter(|offer| pack.stands(&offer.id) == pack.stands(app));
    let says = lands_at.map(|at| until_then(on, app, at, with_it.count()));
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

fn stays_behind(on: On, app: &str, why: &[String], cx: &mut Context<Apps>) -> Div {
    let asked = Asked::App(app.to_owned());
    let again = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let verb = design::button("apps-try-again", "Try again", on.ladder, on.theme, again)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(is_checking(on));
    let why = why.iter().cloned();
    group()
        .child(danger(DOES_NOT_FIT, on))
        .children(why.map(|why| design::quiet(why, on.theme)))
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

fn why_it_waits(first: &str, waits: usize) -> &'static str {
    match (first, waits) {
        (programs_contract::PROGRAM, 1) => "may refuse a change made for the new one",
        (programs_contract::PROGRAM, _) => "may refuse changes made for the new one",
        _ => "does not know the vote for it yet",
    }
}

fn later_words(on: On, checked: &Checked) -> Vec<String> {
    let firsts: BTreeSet<&String> = checked.later.values().collect();
    let each = firsts.into_iter().map(|first| {
        let later = checked.later.iter().filter(|(_, after)| *after == first);
        let apps: Vec<&str> = later.map(|(app, _)| on.shelf.title(app)).collect();
        let why = why_it_waits(first, apps.len());
        let first = on.shelf.title(first);
        let (goes, them) = match apps.as_slice() {
            [app] => (format!("{app} goes"), (*app).to_owned()),
            apps => {
                let count = design::grouped(apps.len() as u64);
                (format!("{count} more apps go"), "them".to_owned())
            }
        };
        format!(
            "{goes} after {first}: the {first} this network runs now {why}. Update {them} once {first} has landed."
        )
    });
    each.collect()
}

fn left_behind_words(on: On, checked: &Checked) -> Option<String> {
    let apps = checked.unfit.keys().map(|app| on.shelf.title(app));
    let apps: Vec<&str> = apps.collect();
    Some(match apps.as_slice() {
        [] => return None,
        [app] => {
            format!("{app} stays behind: it does not fit what runs here, and its pane says why.")
        }
        apps => format!(
            "{} stay behind: they do not fit what runs here, and their panes say why.",
            joined(apps)
        ),
    })
}

fn goes_up_words(pack: &Pack, goes: &Goes) -> String {
    let passes_alone = pack.voices.len() as u64 >= pack.needed;
    match (goes, passes_alone) {
        (Goes::Web(_), true) => "The web app goes up at once.".to_owned(),
        (Goes::Web(_), false) => "The web app goes up as soon as the vote passes.".to_owned(),
        (Goes::Core { .. }, true) => format!("When you update, {COMPUTERS_RESTART}"),
        (Goes::Core { .. }, false) => {
            format!("Once enough validators have updated it here, {COMPUTERS_RESTART}")
        }
        (Goes::Version { .. }, true) => format!(
            "When you update, the network moves to the newest version by itself a little later. {OLDER_COMPUTERS_STOP}"
        ),
        (Goes::Version { .. }, false) => format!(
            "Once enough validators have updated it here, the network moves to the newest version. {OLDER_COMPUTERS_STOP}"
        ),
    }
}

fn before_words(on: On, app: &str) -> String {
    let pack = &on.shelf.pack;
    let goes = pack.by_vote(app).filter(|item| item.after.is_none());
    match goes.and_then(|item| item.goes.as_ref()) {
        Some(goes) => goes_up_words(pack, goes),
        None if app == old_page::ID => THE_OLD_PAGE.to_owned(),
        None => BEFORE.to_owned(),
    }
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

fn one_at_a_time_words(on: On, apps: usize) -> String {
    let together = format!(
        "These {} apps update together, all of them or none.",
        design::grouped(apps as u64)
    );
    match on.shelf.pack.by_vote(core_row::ID) {
        Some(_) => format!(
            "{together} This network can do that once {} is updated. Update that alone first.",
            on.shelf.title(core_row::ID)
        ),
        None => format!(
            "{together} This network can do that from protocol {}, so its validators vote that first. Then update them here.",
            abi::version::Version::Bulk as u64
        ),
    }
}

fn next_words(on: On, is_started: bool, next: &Next) -> Option<String> {
    let pack = &on.shelf.pack;
    let named = |apps: &[String]| {
        let names: Vec<&str> = apps.iter().map(|app| on.shelf.title(app)).collect();
        joined(&names)
    };
    Some(match next {
        Next::Nothing => return None,
        Next::NotYours(apps) => format!(
            "You cannot update {}: its holder or the validators' vote does.",
            named(apps)
        ),
        Next::NeedsBulk(apps) => one_at_a_time_words(on, *apps),
        Next::Votes(at) => format!(
            "Your votes are in. Other validators vote by updating the same apps here before {}.",
            pack.clock.at(*at)
        ),
        Next::Voted(apps) => format!(
            "Your vote is in. It takes effect once enough other validators update {} here.",
            named(apps)
        ),
        Next::Send { .. } if next.sends() == [old_page::ID] => THE_OLD_PAGE.to_owned(),
        Next::Send { steps, at, beside } => {
            let schedules = at.map(|at| match is_started {
                true => format!("What is left updates together {}.", when(on, at)),
                false => checked_words(pack, steps),
            });
            let goes_up = beside
                .iter()
                .filter_map(|(id, _)| pack.by_vote(id)?.goes.as_ref());
            let goes_up = goes_up.map(|goes| goes_up_words(pack, goes));
            let words: Vec<String> = schedules.into_iter().chain(goes_up).collect();
            words.join(" ")
        }
    })
}

fn sends_label(on: On, sends: &[&str], app: &str) -> String {
    match sends {
        [old_page::ID] if app == old_page::ID => "Remove".to_owned(),
        [old_page::ID] => format!("Remove {}", on.shelf.title(old_page::ID)),
        [app] => format!("Update {}", on.shelf.title(app)),
        many_more if many_more.contains(&core_row::ID) => format!(
            "Update {} and {}",
            on.shelf.title(core_row::ID),
            many(many_more.len() - 1, "app", "apps")
        ),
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
    let asked = Asked::App(app.to_owned());
    let pressed = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let verb = design::button("apps-update", label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(is_checking(on));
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

fn is_checking(on: On) -> bool {
    matches!(on.view.busy, Some(Busy::Checking | Busy::Bringing { .. }))
}

fn bringing_words(on: On, app: &str) -> Option<String> {
    let Some(Busy::Bringing { done, of }) = on.view.busy else {
        return None;
    };
    (app == core_row::ID).then(|| {
        format!(
            "Bringing the new version onto the network: {} of {}.",
            design::grouped(done as u64),
            many(of, "file", "files")
        )
    })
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
    let before = is_unchecked.then(|| design::quiet(before_words(on, app), theme));
    let words = next_words(on, listed.is_some(), next).map(|words| match next {
        Next::NeedsBulk(_) | Next::Votes(_) | Next::Voted(_) => warning(words, on),
        _ => design::quiet(words, theme),
    });
    let later = checked.map(|checked| later_words(on, checked));
    let left_behind = checked.and_then(|checked| left_behind_words(on, checked));
    let cast = listed.and_then(|listed| cast_words(on, listed));
    let quiet = later.into_iter().flatten().chain(left_behind);
    let quiet = quiet.chain(cast).chain(bringing_words(on, app));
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

fn unplanned(on: On, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let refusal = pack.unread.as_ref()?;
    let why = design::sentence(refusal);
    let words = format!("Whether it can be updated could not be read: {why}");
    (pack.stands(app) == Stands::Unread).then(|| danger(words, on))
}

pub fn groups(on: On, app: &str, cx: &mut Context<Apps>) -> Vec<Div> {
    if let Some(unplanned) = unplanned(on, app) {
        return vec![unplanned];
    }
    let shelf = on.shelf;
    let stands = shelf.packed(app);
    let has_nothing_to_press = matches!(stands, None | Some(Stands::Moving | Stands::Elsewhere));
    if has_nothing_to_press {
        return Vec::new();
    }
    let pack = &shelf.pack;
    let checked = checked(on, app);
    if let Some(why) = checked.and_then(|checked| checked.unfit.get(app)) {
        return vec![stays_behind(on, app, why, cx)];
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

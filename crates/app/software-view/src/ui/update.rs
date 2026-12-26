//! An app that is not on the newest version here: what updates with it, what the network newly allows,
//! the vote that brings it or its start, and a change already to come with taking that back.
use std::collections::{BTreeMap, BTreeSet};

use hosting_view::{ON_A_NODE, Row};
use program::schema::judge::{NoWayBack, Reason};
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::detail::checked;
use super::undo::goes_back_to;
use super::unread::Part;
use super::words::{UNTIL_THEN, joined, when};
use super::{On, danger, group, heading, unread, verb, vote, warning, went};
use crate::linked;
use crate::pack::{Asked, BEGIN_NEWER_RULES, Checked, Stands, TakeBack};
use crate::undo::why_not;
use crate::{Busy, Place, Software, has_nothing_yet, old_page, web_app};

const FITS_FIRST: &str = "The new code is checked against what runs here first. If more has to change than this app, you are asked once more.";
const THE_OLD_PAGE: &str =
    "This page adds, updates and takes back every app, so the old one, which could only add, goes.";
const DOES_NOT_FIT: &str =
    "The new code does not fit what runs here, so this app stays on the code it runs.";
const STAYS_ON_THE_NEWER: &str =
    "The version before cannot come back, so this app stays on the code it runs.";
const THE_NODES_WEB_APP: &str = "It comes with the ducktape this node runs: if that ducktape is an old one, so is this web app.";
const VOTE_BACK: &str = "In a vote to take it back";
const NOT_UPDATED: &str = "It was not updated, and runs as it did before.";
const NOT_ADDED: &str = "It was not added.";

fn together(on: On, checked: &Checked, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let head = match checked.later.contains_key(app) {
        true => "Updates first",
        false => "Updates together",
    };
    let others = checked.apps.iter().filter(|id| *id != app);
    let others = others.filter_map(|id| pack.offer(id));
    let each = others.map(|offer| {
        let words = match on.shelf.runs(&offer.id) {
            true => offer.summary.clone(),
            false => format!("{}, added new", offer.summary),
        };
        design::fact(offer.title.clone(), words, on.ladder, on.theme)
    });
    let each: Vec<Div> = each.collect();
    (!each.is_empty()).then(|| group().child(heading(head, on)).children(each))
}

fn waits_words(on: On, app: &str) -> Option<String> {
    let firsts = on.shelf.pack.waits_for(app);
    let firsts: Vec<&str> = firsts.into_iter().map(|id| on.shelf.title(id)).collect();
    Some(match firsts.as_slice() {
        [] => return None,
        [first] => format!(
            "It changes once {first} has. If {first} stays on its old version, so does this."
        ),
        firsts => format!(
            "It changes once {} have. If one of them stays on its old version, so does this.",
            joined(firsts)
        ),
    })
}

fn as_one_words(on: On, set: &BTreeSet<String>) -> String {
    let apps: Vec<&str> = set.iter().map(|app| on.shelf.title(app)).collect();
    let (all, one, stay) = match apps.len() {
        2 => ("both", "either", "both"),
        _ => ("all", "one of them", "all of them"),
    };
    format!(
        "{} need each other, so {all} change at once. If {one} cannot start its new version, {stay} stay as they are.",
        joined(&apps)
    )
}

/// The app's last change was refused, and why.
pub fn did_not_change(on: On, app: &str) -> Option<Div> {
    let why = on.shelf.pack.did_not_change(app)?;
    let titled = why.split(' ').map(|word| {
        let id = word.trim_end_matches([',', ':', '.', ';']);
        let after = &word[id.len()..];
        let is_plain_word = !id.contains('/');
        match is_plain_word {
            true => word.to_owned(),
            false => format!("{}{after}", on.shelf.title(id)),
        }
    });
    let titled: Vec<String> = titled.collect();
    let says = match on.shelf.runs(app) {
        true => NOT_UPDATED,
        false => NOT_ADDED,
    };
    let why = design::quiet(format!("Why: {}", titled.join(" ")), on.theme);
    let says = danger(says, on).id("apps-did-not-change");
    Some(group().child(design::alerted(says)).child(why))
}

/// Who made the change to come, and taking it back while it has not happened.
pub fn taking_back(on: On, app: &str, cx: &mut Context<Software>) -> Div {
    let pack = &on.shelf.pack;
    let made = pack.coming(app).map(|coming| {
        let by = pack.made_by(coming);
        design::fact("Made by", by, on.ladder, on.theme)
    });
    let open = pack.vote_back(app);
    let open = open.map(|open| vote::open(on, VOTE_BACK, open, pack.needed));
    let press = pack.take_back(&on.view.reader, app).map(|next| match next {
        TakeBack::Own(_) => {
            let pressed =
                cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.take_back(cx));
            let id = ("apps-take-back", "Take back".to_owned());
            verb(on, id, Kind::Outline, Busy::TakingBack, pressed)
        }
        TakeBack::Asks(_) => vote::start(
            on,
            ("apps-take-back", "Start a vote to take it back"),
            Kind::Outline,
            Busy::TakingBack,
            Software::take_back,
            cx,
        ),
    });
    group()
        .children(made)
        .children(open)
        .children(went(on, &[Busy::TakingBack]))
        .children(press)
}

/// The update is decided and lands at a block.
fn lands(on: On, app: &str, at: u64, cx: &mut Context<Software>) -> Div {
    let pack = &on.shelf.pack;
    let comes = match (app, goes_back_to(on, app)) {
        (old_page::ID, _) => "Goes".to_owned(),
        (_, Some(to)) => format!("Goes back to {to}"),
        (_, None) => "Updates".to_owned(),
    };
    let listed = pack.listed_with(app, None);
    let is_alone = listed.len() < 2;
    let says = match is_alone {
        true => UNTIL_THEN.to_owned(),
        false => format!(
            "These {} apps change together then. Until then everything runs as it does now.",
            design::grouped(listed.len() as u64)
        ),
    };
    let as_one = pack.lands_as_one(app).map(|set| as_one_words(on, &set));
    let says = [says].into_iter().chain(as_one);
    let says = says.chain(waits_words(on, app));
    let rows = listed.iter().filter(|_| !is_alone).map(|offer| {
        let words = match pack.stands(&offer.id) {
            Stands::Lands(other) if other != at => format!("updates {}", when(on, other)),
            _ => offer.summary.clone(),
        };
        design::fact(offer.title.clone(), words, on.ladder, on.theme)
    });
    group()
        .child(heading(format!("{comes} {}", when(on, at)), on))
        .children(says.map(|words| design::quiet(words, on.theme)))
        .children(rows)
        .child(taking_back(on, app, cx))
}

/// A change to come that is not to the version offered here.
fn changes_otherwise(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let coming = on.shelf.pack.coming(app)?;
    let does = coming.does.unwrap_or("Changes to another version");
    let head = format!("{does} {}", when(on, coming.at));
    Some(
        group()
            .child(heading(head, on))
            .child(design::quiet(UNTIL_THEN, on.theme))
            .child(taking_back(on, app, cx)),
    )
}

fn in_a_vote(on: On, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let open = vote::open(on, "In a vote", pack.vote_for(app)?, pack.needed);
    let to = goes_back_to(on, app).map(|to| format!("The vote is to go back to {to}."));
    let to = to.map(|words| design::quiet(words, on.theme));
    Some(open.children(to))
}

pub fn allows(on: On, asks: &BTreeMap<String, Row>) -> Div {
    let (ladder, theme) = (on.ladder, on.theme);
    let lead = format!(
        "{ON_A_NODE} The new code does more there. Whoever approves the vote allows it too:"
    );
    let each = asks.iter().map(|(app, row)| {
        let asks = div().flex().flex_col().children(row.asks());
        let asks = asks.children(row.unnamed());
        design::fact(on.shelf.title(app).to_owned(), asks, ladder, theme)
    });
    group()
        .child(heading("Newly allowed on a node", on))
        .child(design::quiet(lead, theme))
        .children(each)
}

fn stays_behind(on: On, app: &str, why: &[Reason], cx: &mut Context<Software>) -> Div {
    let asked = Asked::App(app.to_owned());
    let again = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let again = verb(
        on,
        ("apps-try-again", "Try again".to_owned()),
        Kind::Primary,
        Busy::Checking,
        again,
    );
    let begins_rules = why.iter().any(|why| why.says == BEGIN_NEWER_RULES);
    let to_the_core = begins_rules.then(|| {
        let pressed = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| {
            view.select(Place::Core, cx);
        });
        let id = ("apps-to-the-core", "Open Core".to_owned());
        verb(on, id, Kind::Outline, Busy::AskingForTheCore, pressed)
    });
    let why = why.iter().map(|why| why.says.clone());
    let stays = match on.shelf.pack.goes_back(app) {
        true => STAYS_ON_THE_NEWER,
        false => DOES_NOT_FIT,
    };
    group()
        .child(design::alerted(danger(stays, on).id("apps-does-not-fit")))
        .children(why.map(|why| design::quiet(why, on.theme)))
        .children(to_the_core)
        .child(again)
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
            "{goes} after {first}: the {first} this network runs now {why}. Start a vote for {them} once {first} has changed."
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

fn may_be_older_words(on: On, apps: &[&str], app: Option<&str>) -> Option<String> {
    let older = apps.iter().copied();
    let older: Vec<&str> = older.filter(|id| on.shelf.may_be_older(id)).collect();
    let (these, them) = match older.as_slice() {
        [] => return None,
        [one] if Some(*one) == app => ("This".to_owned(), "it"),
        [one] => (on.shelf.title(one).to_owned(), "it"),
        several => {
            let named: Vec<&str> = several.iter().map(|id| on.shelf.title(id)).collect();
            (joined(&named), "them")
        }
    };
    Some(format!(
        "{these} may be older than what runs here: the network that sent {them} does not say it ever released that on this channel. An older version may not read what a newer one wrote."
    ))
}

fn for_good_words(on: On, checked: Option<&Checked>, app: Option<&str>) -> Vec<String> {
    let checked = checked.map(|checked| &checked.for_good);
    let own = app.and_then(|app| {
        let shown = on.view.shown(app).and_then(|read| read.as_ref().ok());
        let read = shown.and_then(|shown| shown.for_good.as_ref());
        let judged = checked.and_then(|for_good| for_good.get(app));
        Some(why_not(on.shelf.title(app), judged.or(read)?, false))
    });
    let others = checked.into_iter().flatten();
    let others = others.filter(|(id, _)| Some(id.as_str()) != app);
    let others: Vec<(&String, &NoWayBack)> = others.collect();
    let others = match others.as_slice() {
        several @ [_, _, ..] => {
            let named: Vec<&str> = several.iter().map(|(id, _)| on.shelf.title(id)).collect();
            vec![format!(
                "The updates of {} cannot be undone. Each app's own page says why.",
                joined(&named)
            )]
        }
        one => {
            let words = one.iter().map(|(id, why)| {
                let words = why_not(on.shelf.title(id), why, false);
                on.shelf.pack.why(id, &words)
            });
            words.collect()
        }
    };
    own.into_iter().chain(others).collect()
}

/// What whoever starts the vote should know of `apps` beyond their names: `app` is the one whose pane
/// says it, none where the pane is about everything new.
pub fn notes(on: On, checked: Option<&Checked>, apps: &[&str], app: Option<&str>) -> Vec<Div> {
    let pack = &on.shelf.pack;
    let older = may_be_older_words(on, apps, app).map(|words| warning(words, on));
    let sets = checked.map(|checked| pack.as_one(&checked.after));
    let as_one = sets.iter().flatten().map(|set| as_one_words(on, set));
    let gives = apps.iter().flat_map(|app| {
        let shown = on.view.shown(app).and_then(|read| read.as_ref().ok());
        let judged = checked.map(|checked| &checked.every_link);
        let every_link = judged.or(shown.map(|shown| &shown.every_link));
        linked::words(pack, &every_link.cloned().unwrap_or_default(), app)
    });
    let quiet = as_one.chain(gives);
    let quiet = quiet.chain(for_good_words(on, checked, app));
    let quiet = quiet.map(|words| design::quiet(words, on.theme));
    older.into_iter().chain(quiet).collect()
}

fn before_words(on: On, app: &str) -> Option<&'static str> {
    let is_the_nodes = !on.shelf.pack.is_brought(app);
    match app {
        old_page::ID => Some(THE_OLD_PAGE),
        web_app::ID if is_the_nodes => Some(THE_NODES_WEB_APP),
        web_app::ID => None,
        _ => Some(FITS_FIRST),
    }
}

/// The start of the vote for one app: judged first, and asked at once where nothing more comes of it
/// than was shown.
fn starts(on: On, app: &str, cx: &mut Context<Software>) -> Div {
    let pack = &on.shelf.pack;
    let checked = checked(on, app);
    let left = checked
        .map(|checked| pack.left(checked))
        .unwrap_or_default();
    let goes: Vec<&str> = match left.is_empty() {
        true => vec![app],
        false => left.iter().map(|offer| offer.id.as_str()).collect(),
    };
    let notes = notes(on, checked, &goes, Some(app));
    let quiet = |words: String| design::quiet(words, on.theme);
    let group = group().children(notes);
    let said = went(on, &[Busy::Checking, Busy::Updating]);
    let stays = checked.map(|checked| {
        let behind = left_behind_words(on, checked);
        later_words(on, checked).into_iter().chain(behind)
    });
    let stays = stays.into_iter().flatten().map(quiet);
    let only_waits = checked.is_some_and(|checked| checked.later.contains_key(app));
    if only_waits && left.is_empty() {
        return group.children(stays).children(said);
    }
    if left.is_empty() {
        let asked = Asked::App(app.to_owned());
        let start = vote::start(
            on,
            ("apps-update", "Start a vote"),
            Kind::Primary,
            Busy::Checking,
            move |view, cx| view.check(asked.clone(), cx),
            cx,
        );
        let before = before_words(on, app).map(|words| quiet(words.to_owned()));
        return group.children(before).children(said).child(start);
    }
    let label = match goes.as_slice() {
        [one] if *one == app => "Start a vote".to_owned(),
        [one] => format!("Start a vote for {}", on.shelf.title(one)),
        several => format!(
            "Start a vote for {} apps",
            design::grouped(several.len() as u64)
        ),
    };
    let start = vote::start(
        on,
        ("apps-update-checked", &label),
        Kind::Primary,
        Busy::Updating,
        Software::update,
        cx,
    );
    group.children(stays).children(said).child(start)
}

fn unplanned(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let pack = &on.shelf.pack;
    let refusal = pack.unread.as_ref()?;
    let why = design::sentence(refusal);
    let words = format!("Whether it can be updated could not be read: {why}");
    let is_unread = pack.stands(app) == Stands::Unread;
    is_unread.then(|| match on.one_page {
        true => {
            let part = Part {
                name: "apps-plan",
                words,
                is_read_again: has_nothing_yet(&on.view.plan),
                reads_again: Software::reread_plan,
            };
            div().child(unread::again(on, part, cx))
        }
        false => unread("apps-plan-unread", words, on),
    })
}

pub fn groups(on: On, app: &str, cx: &mut Context<Software>) -> Vec<Div> {
    if let Some(unplanned) = unplanned(on, app, cx) {
        return vec![unplanned];
    }
    let (shelf, pack) = (on.shelf, &on.shelf.pack);
    if shelf.changes_otherwise(app) {
        return changes_otherwise(on, app, cx).into_iter().collect();
    }
    if shelf.packed(app).is_none() {
        return Vec::new();
    }
    let checked = checked(on, app);
    if let Some(why) = checked.and_then(|checked| checked.unfit.get(app)) {
        return vec![stays_behind(on, app, why, cx)];
    }
    let other = pack.other_vote(app);
    let other = other.map(|vote| vote::other(on, &[shelf.title(app)], vote, pack.needed));
    match pack.stands(app) {
        Stands::Lands(at) => vec![lands(on, app, at, cx)],
        Stands::InAVote => in_a_vote(on, app).into_iter().chain(other).collect(),
        _ => {
            let together = checked.and_then(|checked| together(on, checked, app));
            let asks = checked.and_then(|checked| pack.asks_with(checked));
            let asks = asks.map(|asks| allows(on, asks));
            let starts = starts(on, app, cx);
            let before = together.into_iter().chain(asks).chain(other);
            before.chain([starts]).collect()
        }
    }
}

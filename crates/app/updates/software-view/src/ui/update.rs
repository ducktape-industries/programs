//! An app that is not on the newest version here: what updates with it, what the network newly allows,
//! the vote that brings it or its start, and a change already to come with taking that back.
use std::collections::{BTreeMap, BTreeSet};

use computers_view::Row;
use program::schema::judge::{NoWayBack, Reason};
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::detail::checked;
use super::undo::goes_back_to;
use super::unread::Part;
use super::vote::{Act, Way};
use super::words::{joined, when};
use super::{On, danger, group, heading, own, unread, verb, vote, warning, went};
use crate::linked;
use crate::pack::{Asked, Checked, Stands, TakeBack};
use crate::undo::why_not;
use crate::{Busy, Place, Software, is_on_its_way, old_page, web_app};

fn together(on: On, checked: &Checked, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let head = match checked.later.contains_key(app) {
        true => say!(updates_first),
        false => say!(updates_together),
    };
    let others = checked.apps.iter().filter(|id| *id != app);
    let others = others.filter_map(|id| pack.offer(id));
    let each = others.map(|offer| {
        let app = pack.words(&offer.id);
        let words = match on.shelf.runs(&offer.id) {
            true => app.summary.to_owned(),
            false => say!(summary_added_new, summary = app.summary),
        };
        design::fact(app.title.to_owned(), words, on.ladder, on.theme)
    });
    let each: Vec<Div> = each.collect();
    (!each.is_empty()).then(|| {
        group()
            .child(heading("apps-head-together", head, on))
            .children(each)
    })
}

fn waits_words(on: On, app: &str) -> Option<String> {
    let firsts = on.shelf.pack.waits_for(app);
    let firsts: Vec<&str> = firsts.into_iter().map(|id| on.shelf.title(id)).collect();
    Some(match firsts.as_slice() {
        [] => return None,
        [first] => say!(it_changes_once_first_has, first),
        firsts => say!(it_changes_once_firsts_have, firsts = joined(firsts)),
    })
}

fn as_one_words(on: On, set: &BTreeSet<String>) -> String {
    let apps: Vec<&str> = set.iter().map(|app| on.shelf.title(app)).collect();
    match apps.as_slice() {
        [one, other] => say!(two_apps_need_each_other, one, other),
        apps => say!(apps_need_each_other_so, apps = joined(apps)),
    }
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
        true => say!(it_was_not_updated_and),
        false => say!(it_was_not_added),
    };
    let why = design::quiet(say!(why_titled, titled = titled.join(" ")), on.theme);
    let says = danger(says, on).id("apps-did-not-change");
    Some(group().child(design::alerted(says)).child(why))
}

/// Who made the change to come, and taking it back while it has not happened.
pub fn taking_back(on: On, app: &str, cx: &mut Context<Software>) -> Div {
    let pack = &on.shelf.pack;
    let made = pack.coming(app).map(|coming| {
        let by = pack.made_by(coming);
        design::fact(say!(made_by), by, on.ladder, on.theme)
    });
    let open = pack.vote_back(app);
    let open = open.map(|open| vote::open(on, say!(in_vote_to_take_it), open, pack.needed));
    let press = pack.take_back(&on.view.reader, app).map(|next| match next {
        TakeBack::Own(_) => {
            let pressed =
                cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.take_back(cx));
            let id = ("apps-take-back", say!(take_back).to_owned());
            verb(on, id, Kind::Outline, Busy::TakingBack, pressed)
        }
        TakeBack::Asks(_) => vote::start(
            on,
            ("apps-take-back", say!(start_vote_to_take_it)),
            Kind::Outline,
            Busy::TakingBack,
            Software::take_back,
            cx,
        ),
    });
    group()
        .children(made)
        .children(open)
        .children(press)
        .children(went(on, &[Busy::TakingBack]))
}

/// The update is decided and lands at a block.
fn lands(on: On, app: &str, at: u64, cx: &mut Context<Software>) -> Div {
    let pack = &on.shelf.pack;
    let comes = match (app, goes_back_to(on, app)) {
        (old_page::ID, _) => say!(goes).to_owned(),
        (_, Some(to)) => say!(goes_back_to_to, to),
        (_, None) => say!(updates).to_owned(),
    };
    let listed = pack.listed_with(app);
    let is_alone = listed.len() < 2;
    let says = match is_alone {
        true => say!(until_then_it_runs_as).to_owned(),
        false => say!(these_listed_apps_change_together, listed = listed.len()),
    };
    let as_one = pack.lands_as_one(app).map(|set| as_one_words(on, &set));
    let says = [says].into_iter().chain(as_one);
    let says = says.chain(waits_words(on, app));
    let rows = listed.iter().filter(|_| !is_alone).map(|offer| {
        let app = pack.words(&offer.id);
        let words = match pack.stands(&offer.id) {
            Stands::Lands(other) if other != at => say!(updates_other, other = when(on, other)),
            _ => app.summary.to_owned(),
        };
        design::fact(app.title.to_owned(), words, on.ladder, on.theme)
    });
    group()
        .child(heading(
            "apps-head-comes",
            format!("{comes} {}", when(on, at)),
            on,
        ))
        .children(own::comes_from(on, app))
        .children(says.map(|words| design::quiet(words, on.theme)))
        .children(rows)
        .child(taking_back(on, app, cx))
}

/// A change to come that is not to the version offered here.
fn changes_otherwise(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let coming = on.shelf.pack.coming(app)?;
    let does = coming.does.unwrap_or(say!(changes_to_another_version));
    let head = say!(does_at, does, at = when(on, coming.at));
    Some(
        group()
            .child(heading("apps-head-comes", head, on))
            .child(design::quiet(say!(until_then_it_runs_as), on.theme))
            .child(taking_back(on, app, cx)),
    )
}

fn in_a_vote(on: On, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let open = vote::open(on, say!(in_vote), pack.vote_for(app)?, pack.needed);
    let to = goes_back_to(on, app).map(|to| say!(vote_is_to_go_back, to));
    let to = to.map(|words| design::quiet(words, on.theme));
    Some(open.children(own::comes_from(on, app)).children(to))
}

pub fn allows(on: On, asks: &BTreeMap<String, Row>) -> Div {
    let (ladder, theme) = (on.ladder, on.theme);
    let lead = say!(whoever_approves_vote_allows_this);
    let each = asks.iter().map(|(app, row)| {
        let asks = div().flex().flex_col().children(row.asks());
        let asks = asks.children(row.unnamed());
        design::fact(on.shelf.title(app).to_owned(), asks, ladder, theme)
    });
    group()
        .child(heading(
            "apps-head-newly-allowed",
            say!(newly_allowed_on_node),
            on,
        ))
        .child(design::quiet(lead, theme))
        .children(each)
}

pub fn stays_behind(
    on: On,
    app: &str,
    why: &[Reason],
    beside: Option<Div>,
    cx: &mut Context<Software>,
) -> Div {
    let asked = Asked::App(app.to_owned());
    let again = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let again = verb(
        on,
        ("apps-try-again", say!(try_again).to_owned()),
        Kind::Primary,
        Busy::Checking,
        again,
    );
    let to_the_core = on.view.needs_rules(app).then(|| {
        let pressed = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| {
            view.select(Place::Core, cx);
        });
        let id = ("apps-to-the-core", say!(open_core).to_owned());
        verb(on, id, Kind::Outline, Busy::AskingForTheCore, pressed)
    });
    let presses = div().flex().flex_wrap().gap(design::space::SM);
    let presses = presses.children(to_the_core).child(again).children(beside);
    let why = why.iter().map(|why| why.says.clone());
    let stays = match on.shelf.pack.goes_back(app) {
        true => say!(version_before_cannot_come_back),
        false => say!(new_code_does_not_fit),
    };
    group()
        .child(design::alerted(danger(stays, on).id("apps-does-not-fit")))
        .children(why.map(|why| design::quiet(why, on.theme)))
        .child(presses)
}

fn later_words(on: On, checked: &Checked) -> Vec<String> {
    let firsts: BTreeSet<&String> = checked.later.values().collect();
    let each = firsts.into_iter().map(|first| {
        let later = checked.later.iter().filter(|(_, after)| *after == first);
        let apps: Vec<&str> = later.map(|(app, _)| on.shelf.title(app)).collect();
        let first = on.shelf.title(first);
        match apps.as_slice() {
            [app] => say!(app_goes_after_first_refuses, app, first),
            apps => say!(apps_go_after_first_refuses, count = apps.len(), first),
        }
    });
    each.collect()
}

fn left_behind_words(on: On, checked: &Checked) -> Option<String> {
    let apps = checked.unfit.keys().map(|app| on.shelf.title(app));
    let apps: Vec<&str> = apps.collect();
    Some(match apps.as_slice() {
        [] => return None,
        [app] => {
            say!(app_stays_behind_it_does, app)
        }
        apps => say!(apps_stay_behind_they_do, apps = joined(apps)),
    })
}

fn may_be_older_words(on: On, apps: &[&str], app: Option<&str>) -> Option<String> {
    let older = apps.iter().copied();
    let older: Vec<&str> = older.filter(|id| on.shelf.may_be_older(id)).collect();
    Some(match older.as_slice() {
        [] => return None,
        [one] if Some(*one) == app => say!(this_may_be_older_than).to_owned(),
        several => {
            let named: Vec<&str> = several.iter().map(|id| on.shelf.title(id)).collect();
            say!(
                these_may_be_older_than,
                these = joined(&named),
                count = named.len()
            )
        }
    })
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
            vec![say!(updates_of_named_cannot_be, named = joined(&named))]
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
    let looks_again = checked.and_then(|checked| pack.looks_again(checked));
    let looks_again = looks_again.map(|page| on.shelf.title(&page.id));
    let looks_again = looks_again.map(|page| say!(new_page_looks_again, page));
    let quiet = as_one.chain(gives).chain(looks_again);
    let quiet = quiet.chain(for_good_words(on, checked, app));
    let quiet = quiet.map(|words| design::quiet(words, on.theme));
    older.into_iter().chain(quiet).collect()
}

fn before_words(on: On, app: &str) -> Option<&'static str> {
    let is_the_nodes = !on.shelf.pack.is_brought(app);
    match app {
        old_page::ID => Some(say!(this_page_adds_updates_and)),
        web_app::ID if is_the_nodes => Some(say!(it_comes_with_ducktape_this)),
        web_app::ID => None,
        _ => Some(say!(new_code_is_checked_against)),
    }
}

/// The start of the change of one app: judged first, and made or asked for at once where nothing more
/// comes of it than was shown.
pub fn starts(on: On, app: &str, way: Way, cx: &mut Context<Software>) -> Div {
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
        return group.children(stays).children(way.beside).children(said);
    }
    let own_label = match way.is_alone {
        true => say!(update),
        false => say!(start_a_vote),
    };
    if left.is_empty() {
        let asked = Asked::App(app.to_owned());
        let act = Act {
            named: ("apps-update", own_label),
            kind: Kind::Primary,
            busy: Busy::Checking,
        };
        let checks = move |view: &mut Software, cx: &mut Context<Software>| {
            view.check(asked.clone(), cx);
        };
        let start = vote::makes(on, way, act, checks, cx);
        let before = before_words(on, app).map(|words| quiet(words.to_owned()));
        return group.children(before).child(start).children(said);
    }
    let label = match goes.as_slice() {
        [one] if *one == app => own_label.to_owned(),
        [one] => say!(start_vote_for_one, one = on.shelf.title(one)),
        several => say!(start_vote_for_several_apps, several = several.len()),
    };
    let act = Act {
        named: ("apps-update-checked", &label),
        kind: Kind::Primary,
        busy: Busy::Updating,
    };
    let start = vote::makes(on, way, act, Software::update, cx);
    group.children(stays).child(start).children(said)
}

fn unplanned(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let pack = &on.shelf.pack;
    let refusal = pack.unread.as_ref()?;
    let why = design::sentence(refusal);
    let words = say!(whether_it_can_be_updated, why);
    let is_unread = pack.stands(app) == Stands::Unread;
    is_unread.then(|| match on.one_page {
        true => {
            let part = Part {
                name: "apps-plan",
                words,
                is_read_again: is_on_its_way(&on.view.plan),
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
    if let Some(why) = on.view.unfit(app) {
        return vec![stays_behind(on, app, why, None, cx)];
    }
    let checked = checked(on, app);
    let other = pack.other_vote(app);
    let other = other.map(|vote| vote::other(on, &[shelf.title(app)], vote, pack.needed));
    match pack.stands(app) {
        Stands::Lands(at) => vec![lands(on, app, at, cx)],
        Stands::InAVote => in_a_vote(on, app).into_iter().chain(other).collect(),
        _ => {
            let together = checked.and_then(|checked| together(on, checked, app));
            let asks = checked.and_then(|checked| pack.asks_with(checked));
            let asks = asks.map(|asks| allows(on, asks));
            let starts = starts(on, app, Way::default(), cx);
            let before = together.into_iter().chain(asks).chain(other);
            before.chain([starts]).collect()
        }
    }
}

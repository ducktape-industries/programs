//! An app whose code differs from the pack's: what updates with it, what the network newly allows,
//! when it comes or how its votes stand, and its buttons.
use std::collections::{BTreeMap, BTreeSet};

use crosspond_contract::is_protocol_role;
use hosting_view::{ON_A_NODE, Row};
use program::schema::judge::{NoWayBack, Reason};
use programs_contract::Op;
use schedule_view::Way;
use view::Div;
use view::design::Kind;
use view::methods::catalog::Offered;
use view::prelude::*;

use super::detail::{NOT_ON_A_NODE, checked};
use super::undo::goes_back_to;
use super::unread::Part;
use super::words::{UNTIL_THEN, counted, joined, many, when};
use super::{On, danger, group, heading, to_network_settings, unread, warning, went};
use crate::pack::{Asked, BEGIN_NEWER_RULES, Checked, Next, Pack, Stands};
use crate::undo::why_not;
use crate::{Apps, Busy, has_nothing_yet, old_page, web_app};

const BEFORE: &str = "Updating first checks that the new code fits what runs here. If more has to change than this app, you are asked once more.";
const THE_OLD_PAGE: &str =
    "This page adds, updates and takes back every app, so the old one, which could only add, goes.";
const DOES_NOT_FIT: &str =
    "The new code does not fit what runs here, so this app stays on the code it runs.";
const STAYS_ON_THE_NEWER: &str =
    "The version before cannot come back, so this app stays on the code it runs.";
const BEFORE_AN_UNDO: &str = "Undoing first checks that the version before still fits what runs here. What was written since is kept.";
const THE_NODES_WEB_APP: &str = "It comes with the ducktape this node runs: if that ducktape is an old one, so is this web app.";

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
        (Stands::Differs | Stands::Unread | Stands::OtherwiseNamed, _) => "waits".to_owned(),
    }
}

fn moving(on: On, app: &str, listed: &[&Offered], next: &Next) -> Div {
    let pack = &on.shelf.pack;
    let lands_at = match pack.stands(app) {
        Stands::Lands(at) => Some(at),
        _ => None,
    };
    let goes_back = goes_back_to(on, app);
    let comes = match (app, &goes_back) {
        (old_page::ID, _) => "Goes".to_owned(),
        (_, Some(to)) => format!("Goes back to {to}"),
        (_, None) => "Updates".to_owned(),
    };
    let head = match (lands_at, pack.stands(app)) {
        (Some(at), _) => format!("{comes} {}", when(on, at)),
        (None, Stands::Gathering { .. }) => "Waiting for votes".to_owned(),
        _ => together_words(checked(on, app), app).to_owned(),
    };
    let with_it = listed.iter();
    let with_it = with_it.filter(|offer| pack.stands(&offer.id) == pack.stands(app));
    let says = lands_at.map(|at| until_then(on, app, at, with_it.count()));
    let to_undo = goes_back.filter(|_| lands_at.is_none());
    let to_undo = to_undo.map(|to| format!("The votes are to go back to {to}."));
    let says = says.into_iter().chain(to_undo).chain(waits_words(on, app));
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

fn stays_behind(on: On, app: &str, why: &[Reason], cx: &mut Context<Apps>) -> Div {
    let asked = Asked::App(app.to_owned());
    let again = cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let verb = design::button("apps-try-again", "Try again", on.ladder, on.theme, again)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(is_checking(on));
    let begins_rules = why.iter().any(|why| why.says == BEGIN_NEWER_RULES);
    let settings = begins_rules.then(|| to_network_settings("apps-rules", on));
    let why = why.iter().map(|why| why.says.clone());
    let stays = match on.shelf.pack.goes_back(app) {
        true => STAYS_ON_THE_NEWER,
        false => DOES_NOT_FIT,
    };
    group()
        .child(design::alerted(danger(stays, on).id("apps-does-not-fit")))
        .children(why.map(|why| design::quiet(why, on.theme)))
        .children(settings.flatten())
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

fn sent<'a>(on: On<'a>, app: &'a str) -> Vec<&'a str> {
    match checked(on, app) {
        Some(checked) => checked.apps.iter().map(|(id, _)| id.as_str()).collect(),
        None => vec![app],
    }
}

const REACHED_THERE_TOO: &str = "Every linked network that reaches it now will reach it there too.";

fn takes_on_words(on: On, app: &str) -> Vec<String> {
    let sent = sent(on, app).into_iter();
    let takes = sent.map(|id| (id, on.shelf.pack.takes_on(id)));
    let takes = takes.filter(|(_, roles)| !roles.is_empty());
    let says = takes.map(|(id, roles)| {
        let roles: Vec<&str> = roles.iter().map(String::as_str).collect();
        let (role, it) = match roles.as_slice() {
            [_] => ("role", "it"),
            _ => ("roles", "them"),
        };
        let says = format!(
            "{} takes on the {} {role} too. No app here fills {it} yet.",
            on.shelf.title(id),
            joined(&roles)
        );
        match roles.iter().any(|role| is_protocol_role(role)) {
            true => format!("{says} {REACHED_THERE_TOO}"),
            false => says,
        }
    });
    says.collect()
}

fn may_be_older_words(on: On, app: &str) -> Option<String> {
    let sent = sent(on, app).into_iter();
    let sent: Vec<&str> = sent.filter(|id| on.shelf.may_be_older(id)).collect();
    let (these, them) = match sent.as_slice() {
        [] => return None,
        [one] if *one == app => ("This".to_owned(), "it"),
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

fn for_good_words(on: On, app: &str) -> Vec<String> {
    let checked = checked(on, app).map(|checked| &checked.for_good);
    let shown = on.view.shown(app).and_then(|read| read.as_ref().ok());
    let read = shown.and_then(|shown| shown.for_good.as_ref());
    let own = checked.and_then(|for_good| for_good.get(app)).or(read);
    let own = own.map(|why| why_not(on.shelf.title(app), why, false));
    let others = checked.into_iter().flatten().filter(|(id, _)| *id != app);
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

fn goes_up_words(pack: &Pack) -> String {
    let up = match pack.voices.len() as u64 >= pack.needed {
        true => "The web app goes up at once.",
        false => "The web app goes up as soon as the vote passes.",
    };
    match pack.is_brought(web_app::ID) {
        true => up.to_owned(),
        false => format!("{up} {THE_NODES_WEB_APP}"),
    }
}

fn before_words(on: On, app: &str) -> String {
    let pack = &on.shelf.pack;
    let goes_up = pack.by_vote(app).is_some_and(|web| web.goes.is_some());
    match app {
        _ if goes_up => goes_up_words(pack),
        old_page::ID => THE_OLD_PAGE.to_owned(),
        app if pack.goes_back(app) => BEFORE_AN_UNDO.to_owned(),
        _ => BEFORE.to_owned(),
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

fn one_at_a_time_words(apps: usize) -> String {
    format!(
        "These {} apps update together, all of them or none. This network can do that from protocol {}, which its validators begin in Network settings. Then update them here.",
        design::grouped(apps as u64),
        abi::version::Version::Bulk as u64
    )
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
        Next::NeedsBulk(apps) => one_at_a_time_words(*apps),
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
            let goes_up = beside.iter().map(|_| goes_up_words(pack));
            let words: Vec<String> = schedules.into_iter().chain(goes_up).collect();
            words.join(" ")
        }
    })
}

fn sends_label(on: On, sends: &[&str], app: &str) -> String {
    match sends {
        [old_page::ID] if app == old_page::ID => "Remove".to_owned(),
        [old_page::ID] => format!("Remove {}", on.shelf.title(old_page::ID)),
        [app] if on.shelf.pack.goes_back(app) => format!("Undo {}", on.shelf.title(app)),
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
        _ if on.shelf.pack.goes_back(app) => "Undo",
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
    on.view.busy == Some(Busy::Checking)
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
    let theme = on.theme;
    let checked = checked(on, app);
    let is_unchecked = checked.is_none() && waits_for_a_check(&on.shelf.pack, app);
    let before = is_unchecked.then(|| design::quiet(before_words(on, app), theme));
    let words_of_next = next_words(on, listed.is_some(), next).map(|words| {
        let line = match next {
            Next::NeedsBulk(_) | Next::Votes(_) | Next::Voted(_) => warning(words, on),
            _ => design::quiet(words, theme),
        };
        div().child(design::announced(line.id("apps-next")))
    });
    let says_what_it_brings = is_unchecked || !next.sends().is_empty();
    let may_be_older = may_be_older_words(on, app).filter(|_| says_what_it_brings);
    let may_be_older = may_be_older.map(|words| warning(words, on));
    let takes_on = takes_on_words(on, app).into_iter();
    let takes_on = takes_on.filter(|_| says_what_it_brings);
    let for_good = for_good_words(on, app).into_iter();
    let for_good = for_good.filter(|_| says_what_it_brings);
    let takes_on = takes_on.chain(for_good);
    let takes_on = takes_on.map(|words| design::quiet(words, theme));
    let later = checked.map(|checked| later_words(on, checked));
    let left_behind = checked.and_then(|checked| left_behind_words(on, checked));
    let cast = listed.and_then(|listed| cast_words(on, listed));
    let quiet = later.into_iter().flatten().chain(left_behind);
    let quiet = quiet.chain(cast);
    let said = went(on, &[Busy::Checking, Busy::Updating, Busy::TakingBack]);
    let sends = next.sends();
    let start = is_unchecked.then(|| start(on, app, cx));
    let send = (!sends.is_empty()).then(|| send(on, &sends, app, cx));
    let verbs = start.into_iter().chain(send);
    let verbs: Vec<AnyElement> = verbs.chain(take_back(on, app, cx)).collect();
    let words = may_be_older.into_iter().chain(takes_on);
    let words = words.chain(before).chain(words_of_next);
    let words = words.chain(quiet.map(|words| design::quiet(words, theme)));
    let words: Vec<Div> = words.chain(said).collect();
    let is_too_old = matches!(next, Next::NeedsBulk(_));
    let settings = is_too_old.then(|| to_network_settings("apps-protocol", on));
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
    let group = group().children(words).children(settings.flatten());
    Some(group.children(verbs))
}

fn unplanned(on: On, app: &str, cx: &mut Context<Apps>) -> Option<Div> {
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
                reads_again: Apps::reread_plan,
            };
            div().child(unread::again(on, part, cx))
        }
        false => unread("apps-plan-unread", words, on),
    })
}

pub fn groups(on: On, app: &str, cx: &mut Context<Apps>) -> Vec<Div> {
    if let Some(unplanned) = unplanned(on, app, cx) {
        return vec![unplanned];
    }
    let shelf = on.shelf;
    if shelf.packed(app).is_none() {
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

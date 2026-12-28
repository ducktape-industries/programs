//! An app the network does not run yet: what adding it takes, whose it is to add, the button, and
//! once it is scheduled when it starts and taking it back.
use schedule_view::Whose;
use view::Div;
use view::design::Kind;
use view::methods::catalog::Offered;
use view::prelude::*;

use super::unread::Part;
use super::update::taking_back;
use super::words::{joined, many, when};
use super::{On, group, heading, under_way, unread, verb, vote, went};
use crate::adding::{is_the_readers, listed_with, needs_by_another_name};
use crate::linked::every_link_words;
use crate::picked::Shown;
use crate::{Busy, Software};

const AT_FOUNDING: &str = "A new name without a namespace has to name its owner, so it is added when a network is founded.";

fn has(adds: &[(String, Whose)], whose: Whose) -> bool {
    adds.iter().any(|(_, each)| *each == whose)
}

fn who(on: On, adds: &[(String, Whose)]) -> (&'static str, &'static str) {
    if has(adds, Whose::AtFounding) {
        return ("Nobody now", "a new name comes only at founding");
    }
    match (is_the_readers(adds), on.shelf.pack.voting.here()) {
        (true, _) => ("You", "you hold its name"),
        (false, None) => ("The validators", "by a vote anyone here can start"),
        (false, Some(_)) => ("The validators", "each by a press on this page"),
    }
}

fn titles<'a>(on: On<'a>, adds: &'a [(String, Whose)]) -> Vec<&'a str> {
    adds.iter().map(|(id, _)| on.shelf.title(id)).collect()
}

fn figures(on: On, app: &Offered, shown: Option<&Shown>) -> Div {
    let On {
        shelf,
        ladder,
        theme,
        ..
    } = on;
    let figure = |id: &'static str, label: &'static str, value: SharedString| {
        design::figure(id, label, value, ladder, theme)
    };
    let is_missing = |need: &&String| {
        let runs = shelf.runs(need);
        let offer = shelf.pack.offer(need);
        offer.map_or(!runs, |offer| {
            schedule_view::lacks(offer, runs, &shelf.pack.roles)
        })
    };
    let missing = app.needs.iter().filter(is_missing);
    let missing: Vec<&str> = missing.map(|need| shelf.title(need)).collect();
    let mut needs = app.needs.iter();
    let is_otherwise_named = needs.any(|need| shelf.pack.runs_otherwise_named(need).is_some());
    let note = match is_otherwise_named {
        true => "not by the name it asks for",
        false => "not running yet",
    };
    let needs = match missing.is_empty() {
        true => figure("app-needs", "Needs", "Nothing more".into()),
        false => figure("app-needs", "Needs", joined(&missing).into()).note(note),
    };
    let mut cells = vec![needs.into_any_element()];
    if let Some(shown) = shown {
        let names = titles(on, &shown.adds);
        let count = many(names.len(), "app", "apps");
        let (whom, why) = who(on, &shown.adds);
        let runs = format!("In {}", shelf.pack.clock.takes(programs_contract::NOTICE));
        let known = [
            figure("app-adds", "Adds", count.into()).note(joined(&names)),
            figure("app-who", "Who adds it", whom.into()).note(why),
            figure("app-runs", "Runs", runs.into()).note("after it is added"),
        ];
        cells.extend(known.map(IntoElement::into_any_element));
    }
    design::figures(cells, ladder)
}

fn landing(on: On, app: &Offered, starts: u64, cx: &mut Context<Software>) -> Div {
    let (pack, ladder, theme) = (&on.shelf.pack, on.ladder, on.theme);
    let landing = listed_with(pack, &app.id);
    let is_alone = landing.len() == 1;
    let each = landing.iter().filter(|_| !is_alone);
    let each = each.map(|(each, at)| {
        let words = match (*at == starts, on.shelf.runs(&each.id)) {
            (true, _) => each.summary.clone(),
            (false, false) => format!("starts {}", when(on, *at)),
            (false, true) => format!("updates {}", when(on, *at)),
        };
        design::fact(each.title.clone(), words, ladder, theme)
    });
    group()
        .child(heading(format!("Starts {}", when(on, starts)), on))
        .children(each)
        .child(taking_back(on, &app.id, cx))
}

fn stays_with_another(on: On, shown: &Shown) -> Vec<Div> {
    let adds = shown.adds.iter();
    let roles = adds.filter_map(|(id, _)| Some(&on.shelf.pack.offer(id)?.roles));
    let goes_on = |role: &String| {
        let mut filled = on.shelf.pack.roles.iter();
        let (_, program) = filled.find(|(name, _)| name == role)?;
        let program = on.shelf.title(program);
        let words = format!("{program} goes on filling the {role} role.");
        Some(design::quiet(words, on.theme))
    };
    roles.flatten().filter_map(goes_on).collect()
}

fn waits_for_its_name((need, runs): (&str, &Offered)) -> String {
    let (title, here) = (&runs.title, &runs.id);
    format!(
        "It needs {title} as {need}, and this network runs that as {here}. It can be added once both names are the same."
    )
}

fn act(on: On, app: &Offered, shown: &Shown, cx: &mut Context<Software>) -> Div {
    let theme = on.theme;
    let otherwise = needs_by_another_name(&on.shelf.pack, &app.id);
    if !otherwise.is_empty() {
        let each = otherwise.into_iter().map(waits_for_its_name);
        return group().children(each.map(|words| design::quiet(words, theme)));
    }
    if has(&shown.adds, Whose::AtFounding) {
        return group().child(design::quiet(AT_FOUNDING, theme));
    }
    let titles = joined(&titles(on, &shown.adds));
    let press = match is_the_readers(&shown.adds) {
        true => {
            let add = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.add(cx));
            let id = ("apps-add", format!("Add {titles}"));
            let verb = verb(on, id, Kind::Primary, Busy::Adding, add);
            group().child(verb).children(under_way(on, Busy::Adding))
        }
        false => {
            let label = format!("Start a vote to add {titles}");
            let id = ("apps-add", label.as_str());
            vote::start(on, id, Kind::Primary, Busy::Adding, Software::add, cx)
        }
    };
    let reached = shown.adds.iter();
    let reached =
        reached.filter_map(|(id, _)| every_link_words(&on.shelf.pack, &shown.every_link, id));
    group()
        .children(went(on, &[Busy::Adding]))
        .children(stays_with_another(on, shown))
        .children(reached.map(|words| design::quiet(words, theme)))
        .child(press)
}

fn unread_line(why: &str, on: On, cx: &mut Context<Software>) -> Div {
    let part = Part {
        name: "apps-adds",
        words: why.to_owned(),
        is_read_again: on.view.picked.is_tried(),
        reads_again: Software::reread_picked,
    };
    div().child(unread::again(on, part, cx))
}

pub fn groups(on: On, app: &str, cx: &mut Context<Software>) -> Vec<Div> {
    let pack = &on.shelf.pack;
    let offer = pack.offer(app).filter(|_| !on.shelf.runs(app));
    let Some(offer) = offer else {
        return Vec::new();
    };
    if let Some(vote) = pack.vote_for(app) {
        return vec![vote::open(on, "In a vote to add it", vote, pack.needed)];
    }
    let shown = on.view.shown(app);
    if let Some(starts) = pack.lands_at(app) {
        let unread = shown.and_then(|shown| shown.as_ref().err());
        let unread = unread.map(|why| unread_line(why, on, cx));
        let landing = landing(on, offer, starts, cx);
        return [landing].into_iter().chain(unread).collect();
    }
    let shown = match shown {
        Some(Ok(shown)) => shown,
        Some(Err(unread)) => {
            return vec![figures(on, offer, None), unread_line(unread, on, cx)];
        }
        None => {
            let reading = unread::reading("apps-pane", on);
            return vec![figures(on, offer, None), group().child(reading)];
        }
    };
    vec![figures(on, offer, Some(shown)), act(on, offer, shown, cx)]
}

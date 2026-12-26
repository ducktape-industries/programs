//! Operations: a row for each open vote, and what the picked one would change, who agreed, and what
//! the reader can do about it.
use valset_contract::{Done, Motion};
use view::design::Kind;
use view::prelude::*;
use view::{Div, Stateful};
use vote_view::open::Person;
use vote_view::ui::{YOURS, agreed, approves, unasked};

use super::list::{self, Row, State};
use super::{Elsewhere, On, Pane, fact, group, heading, opens, quiet, verbs, vote};
use crate::network::Validator;
use crate::passed::Passed;
use crate::votes::{Line, Vote};
use crate::{Busy, Operations, Place, words};

const NONE: &str = "No vote is open";
const WHERE_ONE_STARTS: &str = "What this network runs, and how it is set, changes by a vote of its validators. Anyone here can start one: for new versions in Software, for the rest in Network settings.";
const OVER: &str = "It passed, or it was taken back.";
const TOO_OLD: &str = "This page is from before this vote, so it cannot say what it does. Update Operations in Software before you approve it.";
const BY_EACH: &str = "Nobody is asked for this one: a validator can agree only from its own computer, once that computer runs the new version. Run this command there.";
const ONCE_RULES_BEGIN: &str = "The validators are asked once the network's new rules begin.";

fn asked_by(on: On, vote: &Vote) -> Option<(&'static str, String)> {
    let asked = vote.open.request.as_ref();
    let asked = asked.map(|request| ("Asked by", request.by.name.clone()));
    let started = || {
        let who = on.network.started(vote)?;
        Some(("Started by", who.person().to_owned()))
    };
    asked.or_else(started)
}

fn state(on: On, vote: &Vote) -> State {
    let agreed = agreed(vote.open.voters.len(), on.network.needed);
    match vote.open.waits_on(on.view.reader.account) {
        true => State::marked(agreed),
        false => State::plain(agreed),
    }
}

fn row(on: On, vote: &Vote) -> Row {
    let by = asked_by(on, vote);
    Row {
        place: Place::Vote(vote.open.id.clone()),
        icon: None,
        title: words::title(&words::lines(on.network, vote)),
        note: by
            .map(|(by, who)| format!("{by} {who}"))
            .unwrap_or_default(),
        state: state(on, vote),
    }
}

pub fn side(on: On, chosen: Option<&Place>, cx: &mut Context<Operations>) -> Stateful<Div> {
    let rows: Vec<Row> = on.network.votes.iter().map(|vote| row(on, vote)).collect();
    let none = rows
        .is_empty()
        .then(|| quiet(NONE, on).p(design::space::BLOCK));
    list::side(on, chosen, vec![(None, rows)], cx).children(none)
}

pub fn none_open(on: On) -> Stateful<Div> {
    let id = "network-no-votes";
    design::empty_state(id, "vote", NONE, WHERE_ONE_STARTS, on.ladder, on.theme)
        .children(opens(on, Elsewhere::Software))
}

fn until(on: On) -> String {
    let network = on.network;
    let until = match network.validators.len() as u64 {
        1 => "its one validator agrees".to_owned(),
        validators => format!(
            "{} of the {} validators agree",
            design::grouped(network.needed),
            design::grouped(validators)
        ),
    };
    format!("Nothing changes until {until}. Leaving it alone keeps the network as it is.")
}

/// Has the validators' people asked: for a vote cast before anyone was, or once more after some
/// declined and nobody is left to answer.
fn asks(on: On, vote: &Vote, motion: &Motion, cx: &mut Context<Operations>) -> Option<AnyElement> {
    on.view.reader.account?;
    let (label, note) = match &vote.open.request {
        None => ("Ask the validators", String::new()),
        Some(request) => {
            let was_declined = !request.declined.is_empty();
            let is_over = was_declined & request.waits_on.is_empty();
            is_over.then(|| ("Ask them again", request.note.clone()))?
        }
    };
    let id = format!("network-ask-{}", vote.open.id);
    Some(vote::press(
        on,
        (id, label),
        Kind::Outline,
        (motion.clone(), note),
        cx,
    ))
}

fn takes_back(
    on: On,
    vote: &Vote,
    motion: &Motion,
    cx: &mut Context<Operations>,
) -> Option<AnyElement> {
    let is_in = vote.open.has_a_vote_of(&on.network.voices);
    let motion = motion.clone();
    is_in.then(|| {
        let pressed = cx.listener(move |view: &mut Operations, _: &ClickEvent, _, cx| {
            view.take_back(motion.clone(), cx);
        });
        let id = ElementId::Name(format!("network-take-back-{}", vote.open.id).into());
        design::button(id, "Take back my vote", on.ladder, on.theme, pressed)
            .kind(Kind::Outline)
            .enabled(on.view.busy.is_none())
            .busy(on.view.busy == Some(Busy::TakingBack))
            .into_any_element()
    })
}

/// What a vote nobody can be asked about says in place of a press, the command it is cast by.
fn by_each(on: On, vote: &Vote, cx: &Context<Operations>) -> Option<Div> {
    let command = vote_view::command(&vote.vouches()?);
    let id = format!("network-command-{}", vote.open.id);
    let line = design::value_to_copy(id, "this command", command, on.ladder, on.theme)
        .mono()
        .copies(&on.view.answers, |view| &mut view.answers, cx);
    Some(group().child(quiet(BY_EACH, on)).child(line))
}

fn about(on: On, vote: &Vote, lines: &[Line], cx: &mut Context<Operations>) -> Div {
    let by = asked_by(on, vote).map(|(by, who)| fact(by, who, on));
    let does = match lines {
        [one] if !one.detail.is_empty() => Some(quiet(one.detail.clone(), on)),
        _ => None,
    };
    let top = group()
        .children(does)
        .child(quiet(until(on), on))
        .children(by);
    let Some(motion) = vote.open.read() else {
        return top
            .child(quiet(TOO_OLD, on))
            .children(opens(on, Elsewhere::Software));
    };
    let is_the_readers = vote.open.waits_on(on.view.reader.account);
    let request = vote.open.request.as_ref();
    let is_answered = |people: &[Person]| people.is_empty();
    let waits_for_rules = vote.open.voters.is_empty()
        & request.is_some_and(|each| is_answered(&each.waits_on) & is_answered(&each.declined));
    let command = by_each(on, vote, cx);
    let nobody = unasked(&vote.open, vote::shown(on)).filter(|_| command.is_none());
    let asks = match command.is_some() {
        true => None,
        false => asks(on, vote, &motion, cx),
    };
    top.children(is_the_readers.then(|| quiet(YOURS, on)))
        .children(waits_for_rules.then(|| quiet(ONCE_RULES_BEGIN, on)))
        .children(command)
        .child(
            verbs()
                .children(approves(&vote.open, vote::shown(on)))
                .children(asks)
                .children(takes_back(on, vote, &motion, cx)),
        )
        .children(nobody)
}

/// What whoever asked wrote for the ones who approve: anyone may ask, so it stands as their words.
fn says(on: On, vote: &Vote) -> Option<Div> {
    let request = vote.open.request.as_ref()?;
    let lines = request.note.lines().map(str::trim);
    let lines: Vec<Div> = lines
        .filter(|line| !line.is_empty())
        .map(|line| quiet(line.to_owned(), on))
        .collect();
    let head = heading(format!("{} says", request.by.name), on);
    (!lines.is_empty()).then(|| group().child(head).children(lines))
}

fn change(on: On, line: &Line) -> Div {
    let detail = (!line.detail.is_empty()).then(|| quiet(line.detail.clone(), on));
    let title = div().text_type(on.ladder.body).child(line.title.clone());
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(title)
        .children(detail)
}

fn listed(on: On, head: &'static str, lines: &[Line]) -> Option<Div> {
    let each = lines.iter().map(|line| change(on, line));
    let head = heading(head, on);
    (lines.len() > 1).then(|| group().child(head).children(each))
}

fn answer(vote: &Vote, validator: &Validator) -> &'static str {
    let request = vote.open.request.as_ref();
    let is_among = |people: &[Person]| {
        let mut people = people.iter();
        people.any(|person| Some(person.account) == validator.who.votes_by)
    };
    if vote.open.voters.contains(&validator.key) {
        return "Agreed";
    }
    if request.is_some_and(|request| is_among(&request.declined)) {
        return "Declined";
    }
    if vote.open.unasked.contains(&validator.key) {
        return "Nobody to ask";
    }
    match request.is_some_and(|request| is_among(&request.waits_on)) {
        true => "Asked",
        false => "Not asked",
    }
}

fn validator(on: On, vote: &Vote, validator: &Validator) -> Stateful<Div> {
    let On { ladder, theme, .. } = on;
    let who = &validator.who;
    let person = match on.network.voices.contains(&validator.key) {
        true => format!("{} (you)", who.person()),
        false => who.person().to_owned(),
    };
    let computer = who.manager.as_ref().map(|_| who.name.clone());
    let computer = computer.map(|computer| design::row_caption(computer, ladder, theme));
    let words = design::row_words(design::row_title(person, ladder, theme)).children(computer);
    let answer = State::plain(answer(vote, validator));
    let key = abi::hex(&validator.key);
    let id = format!("network-answer-{key}");
    let row = ElementId::Name(format!("network-validator-{key}").into());
    design::row(row, ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .child(words)
        .child(answer.shown(ElementId::Name(id.into()), on))
}

fn validators(on: On, vote: &Vote) -> Vec<Stateful<Div>> {
    let each = on.network.validators.iter();
    let each = each.map(|each| validator(on, vote, each));
    let count = design::grouped(on.network.validators.len() as u64);
    let head = list::head(on, "Validators").aria_level(3).child(count);
    [head].into_iter().chain(each).collect()
}

/// What became of a vote that is open no more.
fn over(on: On, passed: Option<&Passed>) -> Pane {
    let Some(passed) = passed else {
        return Pane {
            state: None,
            sections: vec![group().child(quiet(OVER, on))],
            rows: Vec::new(),
        };
    };
    let not_done = passed.not_done(on.network);
    let state = match passed.done {
        Done::UnderWay => State::plain("Under way"),
        Done::Whole => State::plain("Passed"),
        Done::InPart => State::marked("Passed in part"),
        Done::Nothing => State::marked("Nothing done"),
    };
    let at = format!(
        "It passed on {} at {}.",
        design::day(passed.at),
        design::clock(passed.at)
    );
    let asked_by = passed.asked_by.clone();
    let first = group()
        .child(quiet(at, on))
        .children(asked_by.map(|who| fact("Asked by", who, on)));
    let left_out = not_done.iter().map(|line| change(on, line));
    let left_out = (!not_done.is_empty()).then(|| {
        let head = heading("What was left out", on);
        group().child(head).children(left_out)
    });
    let was_for = words::lines(on.network, &passed.vote);
    let was_for = was_for.into_iter().map(|line| Line {
        detail: String::new(),
        ..line
    });
    let was_for: Vec<Line> = was_for.collect();
    let rest = [left_out, listed(on, "What it was for", &was_for)];
    Pane {
        state: Some(state),
        sections: std::iter::once(first)
            .chain(rest.into_iter().flatten())
            .collect(),
        rows: Vec::new(),
    }
}

pub fn pane(on: On, id: &str, cx: &mut Context<Operations>) -> Pane {
    let Some(vote) = on.network.vote(id) else {
        return over(on, on.network.passed(id));
    };
    let lines = words::lines(on.network, vote);
    let first = about(on, vote, &lines, cx);
    let rest = [says(on, vote), listed(on, "What it changes", &lines)]
        .into_iter()
        .flatten();
    let sections = std::iter::once(first).chain(rest);
    Pane {
        state: Some(state(on, vote)),
        sections: sections.collect(),
        rows: validators(on, vote),
    }
}

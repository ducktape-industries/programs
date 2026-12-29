//! Operations: a row for each open vote, and what the picked one would change, who agreed, and what
//! the reader can do about it.
use valset_contract::{Done, Motion};
use view::design::Kind;
use view::prelude::*;
use view::{Div, Stateful};
use vote_view::open::Person;
use vote_view::ui::{WAITS_FOR_ITS_COMPUTER, YOURS, agreed, approves, stops_with, unasked};

use super::list::{self, Row, State};
use super::{Elsewhere, On, Pane, fact, group, heading, opens, quiet, verbs, vote};
use crate::network::Validator;
use crate::passed::Passed;
use crate::votes::{Line, Vote};
use crate::{Busy, Operations, Place, words};

const NONE: Words = crate::sentences::no_vote_is_open;
const OVER: Words = crate::sentences::it_passed_or_it_was;

fn asked_by(on: On, vote: &Vote) -> Option<(&'static str, String)> {
    let asked = vote.open.request.as_ref();
    let asked = asked.map(|request| (say!(asked_by), request.by.name.clone()));
    let started = || {
        let who = on.network.started(vote)?;
        Some((say!(started_by), who.person().to_owned()))
    };
    asked.or_else(started)
}

fn waits_for_its_computer(on: On, vote: &Vote) -> bool {
    vote.open.waits_for_its_computer(on.network.needed)
}

fn state(on: On, vote: &Vote) -> State {
    if waits_for_its_computer(on, vote) {
        return State::plain(say!(passed_waiting));
    }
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
    design::empty_state(
        id,
        "vote",
        NONE,
        say!(what_this_network_runs_and),
        on.ladder,
        on.theme,
    )
    .children(opens(on, Elsewhere::Software))
}

fn until(on: On, vote: &Vote) -> String {
    if waits_for_its_computer(on, vote) {
        return WAITS_FOR_ITS_COMPUTER.said().to_owned();
    }
    let network = on.network;
    let until = match network.validators.len() as u64 {
        1 => say!(its_one_validator_agrees).to_owned(),
        validators => say!(
            needed_of_validators_validators_agree,
            needed = network.needed,
            validators
        ),
    };
    say!(nothing_changes_until_until_leaving, until)
}

/// Has the validators' people asked: for a vote cast before anyone was, or once more after some
/// declined and nobody is left to answer.
fn asks(on: On, vote: &Vote, motion: &Motion, cx: &mut Context<Operations>) -> Option<AnyElement> {
    on.view.reader.account?;
    let (label, note) = match &vote.open.request {
        None => (say!(ask_validators), String::new()),
        Some(request) => {
            let was_declined = !request.declined.is_empty();
            let is_over = was_declined & request.waits_on.is_empty();
            is_over.then(|| (say!(ask_them_again), request.note.clone()))?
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
        design::button(id, say!(take_back_my_vote), on.ladder, on.theme, pressed)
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
    let line = design::value_to_copy(id, say!(this_command), command, on.ladder, on.theme)
        .mono()
        .copies(&on.view.answers, |view| &mut view.answers, cx);
    Some(
        group()
            .child(quiet(say!(nobody_is_asked_for_this), on))
            .child(line),
    )
}

/// That the network then stops with one computer away, where the vote as a whole leaves so few validators.
fn stops(on: On, vote: &Vote) -> Option<Div> {
    let validators = on.network.validators.iter();
    let validators: Vec<Vec<u8>> = validators.map(|each| each.key.clone()).collect();
    let left = valset_contract::stops_after(&validators, &vote.open.read()?)?;
    Some(quiet(stops_with(left), on))
}

fn about(on: On, vote: &Vote, lines: &[Line], cx: &mut Context<Operations>) -> Div {
    let by = asked_by(on, vote).map(|(by, who)| fact(by, who, on));
    let does = match lines {
        [one] if !one.detail.is_empty() => Some(quiet(one.detail.clone(), on)),
        _ => None,
    };
    let top = group()
        .children(does)
        .children(stops(on, vote))
        .child(quiet(until(on, vote), on))
        .children(by);
    let Some(motion) = vote.open.read() else {
        return top
            .child(quiet(say!(this_page_is_from_before), on))
            .children(opens(on, Elsewhere::Software));
    };
    let is_the_readers = vote.open.waits_on(on.view.reader.account);
    let request = vote.open.request.as_ref();
    let is_answered = |people: &[Person]| people.is_empty();
    let nobody_is_asked_yet = vote.open.voters.is_empty()
        & request.is_some_and(|each| is_answered(&each.waits_on) & is_answered(&each.declined));
    let command = by_each(on, vote, cx);
    let asks_nobody = command.is_some() | waits_for_its_computer(on, vote);
    let nobody = unasked(&vote.open, vote::shown(on)).filter(|_| !asks_nobody);
    let asks = match asks_nobody {
        true => None,
        false => asks(on, vote, &motion, cx),
    };
    top.children(is_the_readers.then(|| quiet(YOURS, on)))
        .children(nobody_is_asked_yet.then(|| quiet(asked_once(on, &motion), on)))
        .children(command)
        .child(
            verbs()
                .children(approves(&vote.open, vote::shown(on)))
                .children(asks)
                .children(takes_back(on, vote, &motion, cx)),
        )
        .children(nobody)
}

/// Every vote waits for rules that are decided and begin later, and one for further rules then for the
/// validators' computers.
fn asked_once(on: On, motion: &Motion) -> &'static str {
    let height = on.network.clock.height;
    match motion {
        Motion::Begin(begin) if begin.previous.from <= height => {
            say!(validators_are_asked_once_enough)
        }
        _ => say!(validators_are_asked_once_networks),
    }
}

/// What whoever asked wrote for the ones who approve: anyone may ask, so it stands as their words.
fn says(on: On, vote: &Vote) -> Option<Div> {
    let request = vote.open.request.as_ref()?;
    let lines = request.note.lines().map(str::trim);
    let lines: Vec<Div> = lines
        .filter(|line| !line.is_empty())
        .map(|line| quiet(line.to_owned(), on))
        .collect();
    let head = heading(
        "network-head-says",
        say!(name_says, name = request.by.name),
        on,
    );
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

fn listed(on: On, (id, head): (&'static str, &'static str), lines: &[Line]) -> Option<Div> {
    let each = lines.iter().map(|line| change(on, line));
    let head = heading(id, head, on);
    (lines.len() > 1).then(|| group().child(head).children(each))
}

fn answer(vote: &Vote, validator: &Validator) -> &'static str {
    let request = vote.open.request.as_ref();
    let is_among = |people: &[Person]| {
        let mut people = people.iter();
        people.any(|person| Some(person.account) == validator.who.votes_by)
    };
    if vote.open.voters.contains(&validator.key) {
        return say!(agreed);
    }
    if request.is_some_and(|request| is_among(&request.declined)) {
        return say!(declined);
    }
    if vote.open.unasked.contains(&validator.key) {
        return say!(nobody_to_ask);
    }
    match request.is_some_and(|request| is_among(&request.waits_on)) {
        true => say!(asked),
        false => say!(not_asked),
    }
}

fn validator(on: On, vote: &Vote, validator: &Validator) -> Stateful<Div> {
    let On { ladder, theme, .. } = on;
    let who = &validator.who;
    let person = match on.network.voices.contains(&validator.key) {
        true => say!(who_you, who = who.person()),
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
    let head = list::head(on, ("network-group-validators", say!(validators)))
        .aria_level(3)
        .child(count);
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
        Done::UnderWay => State::plain(say!(under_way)),
        Done::Whole => State::plain(say!(passed)),
        Done::InPart => State::marked(say!(passed_in_part)),
        Done::Nothing => State::marked(say!(nothing_done)),
    };
    let at = say!(
        it_passed_on_at_at,
        at = design::day(passed.at),
        passed = design::clock(passed.at)
    );
    let asked_by = passed.asked_by.clone();
    let first = group()
        .child(quiet(at, on))
        .children(asked_by.map(|who| fact(say!(asked_by), who, on)));
    let left_out = not_done.iter().map(|line| change(on, line));
    let left_out = (!not_done.is_empty()).then(|| {
        let head = heading("network-head-left-out", say!(what_was_left_out), on);
        group().child(head).children(left_out)
    });
    let was_for = words::lines(on.network, &passed.vote);
    let was_for = was_for.into_iter().map(|line| Line {
        detail: String::new(),
        ..line
    });
    let was_for: Vec<Line> = was_for.collect();
    let rest = [
        left_out,
        listed(
            on,
            ("network-head-was-for", say!(what_it_was_for)),
            &was_for,
        ),
    ];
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
    let rest = [
        says(on, vote),
        listed(on, ("network-head-changes", say!(what_it_changes)), &lines),
    ]
    .into_iter()
    .flatten();
    let sections = std::iter::once(first).chain(rest);
    Pane {
        state: Some(state(on, vote)),
        sections: sections.collect(),
        rows: validators(on, vote),
    }
}

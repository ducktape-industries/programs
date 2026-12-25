//! Asking the people who vote to approve a change, and how that request stands (README, "Asking").
use valset_contract::Motion;
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::{Elsewhere, On, fact, group, opens, quiet};
use crate::network::Network;
use crate::request::{Person, Request};
use crate::words::joined;
use crate::{Busy, NetworkSettings};

const WAITS_ON_YOU: &str = "This waits for your approval.";

/// Who has to approve before a change passes, as the start of a sentence.
pub fn once_approved(network: &Network) -> String {
    let needed = design::grouped(network.needed);
    match network.validators.as_slice() {
        [_] if network.votes_here() => "Once you approve".to_owned(),
        [validator] => format!("Once {} approves", validator.who.person()),
        several => format!(
            "Once {needed} of the {} validators approve",
            design::grouped(several.len() as u64)
        ),
    }
}

fn named(people: &[Person], reader: Option<u64>) -> String {
    let people = people
        .iter()
        .map(|person| match Some(person.account) == reader {
            true => "You".to_owned(),
            false => person.name.clone(),
        });
    joined(&people.collect::<Vec<_>>())
}

/// A vote on the network's software as this page takes a reader to it: by a request, never by a press.
pub struct Approval<'a> {
    pub ask_id: String,
    pub take_back_id: String,
    pub request: Option<&'a Request>,
    /// The motion the reader's own vote is in for.
    pub voted: Option<Motion>,
}

impl Approval<'_> {
    /// How asking for the vote stands, and the press that asks where nobody's answer is waited for.
    pub fn shown(
        self,
        on: On,
        press: (&'static str, Kind),
        ask: impl Fn(&mut NetworkSettings, &mut Context<NetworkSettings>) + 'static,
        cx: &mut Context<NetworkSettings>,
    ) -> Div {
        let stands = self.request.map(|request| stands(on, request));
        let waits = self.request.is_some_and(Request::waits);
        let asks = (!waits).then(|| asks(on, self.ask_id, press, ask, cx));
        let voted = self
            .voted
            .map(|motion| voted(on, self.take_back_id, motion, cx));
        let shown = [stands, voted, asks.flatten()];
        group().children(shown.into_iter().flatten())
    }
}

fn voted(on: On, id: String, motion: Motion, cx: &mut Context<NetworkSettings>) -> Div {
    let busy = on.view.busy;
    let back = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        view.take_back(vec![motion.clone()], cx);
    });
    let id = ElementId::Name(id.into());
    let back = design::button(id, "Take back my vote", on.ladder, on.theme, back)
        .kind(Kind::Outline)
        .enabled(busy.is_none())
        .busy(busy == Some(Busy::TakingBack));
    let words = quiet("Your vote is in.", on);
    group().child(words).child(div().flex().child(back))
}

fn stands(on: On, request: &Request) -> Div {
    let reader = on.view.reader.account;
    let waits_on_the_reader = request.waits_on(reader);
    let asks_others = request.waits() && !(waits_on_the_reader && request.waits_on.len() == 1);
    let asked = asks_others.then(|| fact("Asked", named(&request.waits_on, reader), on));
    let declined = (!request.declined.is_empty())
        .then(|| fact("Declined", named(&request.declined, reader), on));
    let answers = waits_on_the_reader.then(|| {
        group()
            .child(quiet(WAITS_ON_YOU, on))
            .children(opens(on, Elsewhere::Approvals))
    });
    group().children(asked).children(declined).children(answers)
}

fn asks(
    on: On,
    id: String,
    (label, kind): (&'static str, Kind),
    ask: impl Fn(&mut NetworkSettings, &mut Context<NetworkSettings>) + 'static,
    cx: &mut Context<NetworkSettings>,
) -> Option<Div> {
    on.view.reader.account?;
    let is_going = matches!(on.view.busy, Some(Busy::Asking | Busy::Bringing { .. }));
    let pressed = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        ask(view, cx);
    });
    let id = ElementId::Name(id.into());
    let verb = design::button(id, label, on.ladder, on.theme, pressed)
        .kind(kind)
        .enabled(on.view.busy.is_none())
        .busy(is_going);
    Some(div().flex().child(verb))
}

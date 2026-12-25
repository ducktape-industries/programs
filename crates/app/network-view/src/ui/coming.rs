//! A change to what the network runs that is decided and still to land: who made it, when it lands,
//! and the vote that takes it back.
use view::Div;
use view::prelude::*;

use super::vote;
use super::{On, around, fact, group, quiet, waits_for};
use crate::NetworkSettings;
use crate::schedule;

const LANDED: &str = "It landed, or it was taken back.";
pub const ONCE_READY: &str = "Once the network is ready for it";
const TAKES_BACK: &str = "Until it lands, the validators can take it back.";

pub fn sections(on: On, at: u64, program: &str, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    let schedule = match waits_for(&on.view.schedule, on, NetworkSettings::read_schedule, cx) {
        Ok(schedule) => schedule,
        Err(waits) => return vec![waits],
    };
    let Some(change) = schedule.change(at, program) else {
        return vec![quiet(LANDED, on)];
    };
    let motion = schedule::takes_back(change);
    let mut votes = on.network.votes.iter();
    let vote = votes.find(|vote| vote.motion.as_ref() == Some(&motion));
    let lands = match schedule.is_due(change) {
        true => ONCE_READY.to_owned(),
        false => around(on, at),
    };
    let facts = group()
        .child(fact("App", program.to_owned(), on))
        .child(fact("Made by", schedule.by(change), on))
        .child(fact("Lands", lands, on))
        .child(quiet(TAKES_BACK, on));
    if let Some(vote) = vote {
        return vec![facts, vote::titled(on, vote, cx)];
    }
    let label = match vote::verb(on) {
        "Change" => "Take it back",
        _ => "Propose taking it back",
    };
    let id = format!("coming-{program}");
    let about = schedule::words(&change.change);
    vec![facts.children(vote::verbs(
        on,
        &id,
        vec![motion],
        (label, &about),
        [false, false],
        cx,
    ))]
}

//! Writes on their way, each heard to its end whatever page stands by then: from the chain, where the
//! node gave no answer. A form holds the `Sent` it waits for, so an end is said on the form that sent
//! it while that is in sight, and in the notice, with what was asked, once it is not.
use std::rc::Rc;

use harness_contract::Op;
use view::Ended;
use view::bulk;
use view::methods::{BulkStep, Bulked, Interface};
use view::prelude::*;

use crate::Screen;

pub(crate) struct Sent {
    /// What was asked for, as "Renaming Scout".
    pub(crate) doing: String,
    pub(crate) from: Screen,
    /// What harness was asked, where presses for other asks stand beside the one pressed.
    pub(crate) asks: Option<Op>,
}

impl Sent {
    pub(crate) fn notice(&self, problem: &str) -> String {
        format!("{}. {problem}", self.doing)
    }
}

/// Whether the form that waits is the one that sent it, which then waits no more.
pub(crate) fn ends(waits: &mut Option<Rc<Sent>>, sent: &Rc<Sent>) -> bool {
    waits.take_if(|held| Rc::ptr_eq(held, sent)).is_some()
}

/// An op a press on a page or its menu sent, which the page says is being done.
pub(crate) struct Act {
    pub(crate) sent: Rc<Sent>,
    /// Whether it is, or the app still asks the reader about it.
    pub(crate) is_under_way: bool,
}

/// Why nothing came of what was asked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Undone {
    /// The reader declined it on the app's own card, so no form or notice tells them of it.
    Declined,
    Because(String),
}

impl Undone {
    pub(crate) fn why(self) -> Option<String> {
        match self {
            Undone::Declined => None,
            Undone::Because(why) => Some(why),
        }
    }
}

impl From<String> for Undone {
    fn from(why: String) -> Undone {
        Undone::Because(why)
    }
}

pub(crate) async fn op<P: Interface>(host: &Host, op: P::Op) -> Result<Vec<u8>, Undone> {
    let answer = host.ask::<Submit<P>>(op).await;
    output(host.ended(P::NAME, answer).await, "")
}

/// An op of a role's trait, to the program that fills the role.
pub(crate) async fn by_trait<A: program::Act>(host: &Host, act: A) -> Result<Vec<u8>, Undone> {
    output(host.act(act).await, "")
}

/// An op of a trait, to a program that implements it.
pub(crate) async fn to<A: program::Act>(
    host: &Host,
    program: &str,
    act: A,
) -> Result<Vec<u8>, Undone> {
    let answer = host.send_to(program, act).await;
    output(host.ended(program, answer).await, "")
}

/// Sends the steps as one, and says how they ended.
pub(crate) async fn steps(host: &Host, steps: Vec<BulkStep>) -> Ended {
    let program = steps.first().map(|step| step.target.clone());
    let answer = bulk::send(host, steps).await.map(Bulked::submitted);
    host.ended(&program.unwrap_or_default(), answer).await
}

/// The outputs as the network keeps them: one a step, encoded together. `doubted` is said besides
/// where nobody can tell whether they ran.
pub(crate) fn output(ended: Ended, doubted: &str) -> Result<Vec<u8>, Undone> {
    if ended.is_declined() {
        return Err(Undone::Declined);
    }
    let said = design::ended(&ended).unwrap_or_default();
    match ended {
        Ended::Applied(output) => Ok(output),
        Ended::Unknown => Err(format!("{said} {doubted}").trim_end().to_owned().into()),
        Ended::Refused(_) | Ended::Unsent(_) | Ended::Lost => Err(said.into()),
    }
}

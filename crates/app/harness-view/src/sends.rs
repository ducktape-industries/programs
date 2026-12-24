//! Writes on their way, each heard to its end whatever page stands by then: from the chain, where the
//! node gave no answer. A form holds the `Sent` it waits for, so an end is said on the form that sent
//! it while that is in sight, and in the notice, with what was asked, once it is not.
use std::rc::Rc;

use view::Ended;
use view::bulk;
use view::methods::{BulkStep, Bulked, Interface};
use view::prelude::*;

use crate::Screen;

pub(crate) struct Sent {
    /// What was asked for, as "Renaming Scout".
    pub(crate) doing: String,
    pub(crate) from: Screen,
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

pub(crate) async fn op<P: Interface>(host: &Host, op: P::Op) -> Result<Vec<u8>, String> {
    let answer = host.ask::<Submit<P>>(op).await;
    output(host.ended(P::NAME, answer).await, "")
}

/// Sends the steps as one, and answers the outputs as the network keeps them: one a step, encoded
/// together. `doubted` is said besides where nobody can tell whether they ran.
pub(crate) async fn steps(
    host: &Host,
    steps: Vec<BulkStep>,
    doubted: &str,
) -> Result<Vec<u8>, String> {
    let program = steps.first().map(|step| step.target.clone());
    let answer = bulk::send(host, steps).await.map(Bulked::submitted);
    let ended = host.ended(&program.unwrap_or_default(), answer).await;
    output(ended, doubted)
}

fn output(ended: Ended, doubted: &str) -> Result<Vec<u8>, String> {
    let said = design::ended(&ended).unwrap_or_default();
    match ended {
        Ended::Applied(output) => Ok(output),
        Ended::Unknown => Err(format!("{said}{doubted}")),
        Ended::Refused(_) | Ended::Unsent(_) | Ended::Lost => Err(said),
    }
}

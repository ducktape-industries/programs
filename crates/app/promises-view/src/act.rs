//! What the view sends, each ending in the words of a refusal.
use promises_contract::{Contract, Op, TaskId};
use view::methods::{Submit, Submitted};
use view::prelude::*;

fn done(answer: Result<Submitted, Error>) -> Result<(), String> {
    match answer {
        Ok(Submitted::Applied { .. }) => Ok(()),
        answer => Err(design::failure(&answer).unwrap_or_default()),
    }
}

pub(crate) async fn send(host: Host, op: Op) -> Result<(), String> {
    done(host.ask::<Submit<Contract>>(op).await)
}

pub(crate) async fn take(host: Host, task: TaskId, account: u64) -> Result<(), String> {
    let op = task_contract::Op::Assign {
        task,
        owner: Some(account),
    };
    done(host.ask::<Submit<task_contract::Contract>>(op).await)
}

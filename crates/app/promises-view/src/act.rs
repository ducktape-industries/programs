//! What the view sends, each ending in the words of a refusal.
use promises_contract::{Contract, Op};
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::KeptAt;

fn done(answer: Result<Submitted, Error>) -> Result<(), String> {
    match answer {
        Ok(Submitted::Applied { .. }) => Ok(()),
        answer => Err(design::failure(&answer).unwrap_or_default()),
    }
}

pub(crate) async fn send(host: Host, op: Op) -> Result<(), String> {
    done(host.ask::<Submit<Contract>>(op).await)
}

pub(crate) async fn take(host: Host, task: KeptAt, account: u64) -> Result<(), String> {
    let takes = tasks_trait::act::Assign {
        task: task.number,
        owner: Some(account),
    };
    done(host.send_to(&task.kept_by, takes).await)
}

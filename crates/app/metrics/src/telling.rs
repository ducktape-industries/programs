//! That figures were read, announced at the address of each that somebody listens at, in a run of its own,
//! so that whoever hears of it undoes no reading.
use ::program::{Error, ExecCtx};
use scheduler_contract::run_apart;
use subscriptions_trait::{Announced, announcement, is_heard};

use crate::READ;

pub(crate) fn read(ctx: &ExecCtx, figures: &[String]) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    let mut addresses = Vec::new();
    for figure in figures {
        let address = ducklink::path(&program, &[figure.as_str()]);
        let Some(address) = address else {
            continue;
        };
        if is_heard(ctx, address.clone(), None)? {
            addresses.push(address);
        }
    }
    if addresses.is_empty() {
        return Ok(());
    }
    let read = Announced {
        addresses,
        kind: READ.to_owned(),
        by: None,
        text: "Read again".to_owned(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    };
    if let Some((subscriptions, announce)) = announcement(ctx, read) {
        run_apart(ctx, subscriptions, announce);
    }
    Ok(())
}

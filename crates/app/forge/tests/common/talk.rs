//! conversations as forge meets it: it keeps every op forge sends, so a test reads what was told.
use conversations::{Address, Notice};
use program::{Error, ExecCtx, QueryCtx};
use store::Item;

use super::*;

const HEARD: Item<Vec<conversations::Op>> = Item::new("heard");

pub struct Talk;

impl Program for Talk {
    const NAME: &'static str = conversations::PROGRAM;
    type Op = conversations::Op;
    type Query = ();
    type Reply = Vec<conversations::Op>;

    fn execute(ctx: &ExecCtx, op: conversations::Op) -> Result<(), Error> {
        ctx.sent_by(forge::PROGRAM)?;
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(op);
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<conversations::Op>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

pub fn heard(sandbox: &MemorySandbox) -> Vec<conversations::Op> {
    sandbox.chain.query(conversations::PROGRAM, &()).unwrap()
}

pub struct Told {
    pub at: Address,
    pub message_id: String,
    pub notice: Notice,
    pub by: Option<Principal>,
    pub text: Option<String>,
}

pub fn told(ops: &[conversations::Op]) -> Vec<Told> {
    let notified = ops.iter().filter_map(|op| match op {
        conversations::Op::Notify {
            at,
            message_id,
            notice,
            by,
            text,
        } => Some(Told {
            at: at.clone(),
            message_id: message_id.clone(),
            notice: notice.clone(),
            by: by.clone(),
            text: text.clone(),
        }),
        _ => None,
    });
    notified.collect()
}

//! The subscriptions role as forge-ci meets it: it keeps what forge-ci announces, in order.
use program::{ExecCtx, Program, QueryCtx};
use subscriptions_contract::{Announced, Op};

use super::Error;

const SAID: store::Item<Vec<Announced>> = store::Item::new("said");

pub struct Listener;

impl Program for Listener {
    const NAME: &'static str = subscriptions_contract::PROGRAM;
    type Op = Op;
    type Query = ();
    type Reply = Vec<Announced>;

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let by_ci = ctx.env().sending_program()? == forge_ci::PROGRAM;
        if let (true, Op::Announce(announced)) = (by_ci, op) {
            let mut said = SAID.get(ctx)?.unwrap_or_default();
            said.push(announced);
            SAID.put(ctx, &said);
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announced>, Error> {
        Ok(SAID.get(ctx)?.unwrap_or_default())
    }
}

impl super::World {
    pub fn announced(&self) -> Vec<Announced> {
        let role = subscriptions_contract::PROGRAM;
        self.chain.query(role, &()).unwrap()
    }
}

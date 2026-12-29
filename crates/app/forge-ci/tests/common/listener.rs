//! The subscriptions role as forge-ci meets it: it keeps what forge-ci announces, in order.
use program::{ExecCtx, Program, ProgramId, QueryCtx};
use subscriptions_trait::{Announced, NAME as ROLE};

use super::Error;

const SAID: store::Item<Vec<Announced>> = store::Item::new("said");

pub struct Listener;

impl Program for Listener {
    const NAME: &'static str = ROLE;
    type Op = ();
    type Query = ();
    type Reply = Vec<Announced>;
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Listener: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announced>, Error> {
        Ok(SAID.get(ctx)?.unwrap_or_default())
    }
}

impl subscriptions_trait::Subscriptions for Listener {
    fn announce(
        ctx: &ExecCtx,
        announced: subscriptions_trait::Announced,
        _: Option<Vec<u64>>,
    ) -> Result<(), Error> {
        if ctx.env().sending_program()? == forge_ci::PROGRAM {
            let mut said = SAID.get(ctx)?.unwrap_or_default();
            said.push(announced);
            SAID.put(ctx, &said);
        }
        Ok(())
    }

    fn subscribe(
        _: &ExecCtx,
        _: subscriptions_trait::Place,
        _: subscriptions_trait::Hears,
    ) -> Result<(), Error> {
        Ok(())
    }

    fn unsubscribe(_: &ExecCtx, _: subscriptions_trait::Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(true)
    }
}

impl super::World {
    pub fn announced(&self) -> Vec<Announced> {
        self.chain.query(ROLE, &()).unwrap()
    }
}

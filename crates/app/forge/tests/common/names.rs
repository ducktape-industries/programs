//! The programs role as far as forge asks it for an op only its name's holder sends: who holds
//! forge's name, the account the last op named.
use program::{Error, ExecCtx, Program, QueryCtx, code};

const HOLDER: store::Item<u64> = store::Item::new("holder");

pub struct Names;

impl Program for Names {
    const NAME: &'static str = "programs";
    type Op = u64;
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn execute(ctx: &ExecCtx, holder: u64) -> Result<(), Error> {
        HOLDER.put(ctx, &holder);
        Ok(())
    }

    fn query(
        ctx: &QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, Error> {
        let programs_contract::Query::Owner(_) = query else {
            return Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's programs role answers only Owner, not {query:?}"),
            ));
        };
        Ok(programs_contract::Reply::Owner {
            height: 0,
            holder: HOLDER.get(ctx)?.map(programs_contract::Holder::Account),
        })
    }
}

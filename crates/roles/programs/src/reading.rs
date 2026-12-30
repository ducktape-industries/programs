//! Which names a read list keeps from whoever a question is answered for: the account a key signs as, or
//! the one a program names in its query. The chain, and a program asking for itself, see every name.
use ::program::{Error, Origin, ProgramId, QueryCtx};
use access_role::{Reader, ask};
use identity_role::ReadingAccount as _;

pub fn unread(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    let env = ctx.env();
    let reader = match (&env.origin, ctx.reads_for()) {
        (Origin::Signed(key), _) => Reader::Key(key.clone()),
        (Origin::Program(_), Some(_)) => match ctx.reading()?.account() {
            Some(account) => Reader::Account(account),
            None => Reader::Key(Vec::new()),
        },
        (Origin::Root, _) | (Origin::Program(_), None) => return Ok(Vec::new()),
    };
    if env.roles.get(abi::role::ACCESS).is_none() {
        return Ok(Vec::new());
    }
    Ok(ctx.ask_role(ask::Readable { reader })?.unread)
}

//! What other programs of the network ask email by a trait: the words of the notices it reports, what a
//! mailbox is called and who reads it, for whoever keeps its conversation, its policy or its key, and the
//! letters they have sent in words a person approved. What a card says of an op is `confirming.rs`.
use std::future::Future;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, Principal, ProgramId, QueryCtx};
use ahead_trait::Ahead;
use email_trait::{Allowed, Asking, Letter, Sealing};
use notifier_trait::{Change, Drawn, Notifier};
use resource_trait::{Access, Described, Resources, To, What};

use crate::program::Email;
use crate::{Op, apps, asked, discussed, notices};

impl email_trait::Email for Email {
    fn send(ctx: &ExecCtx, letter: Letter) -> Result<(), Error> {
        asked::send(ctx, letter)
    }

    fn ask_to_allow(
        ctx: &Ctx,
        asking: Asking,
    ) -> impl Future<Output = Result<Option<u64>, Error>> + 'static {
        apps::ask(ctx.clone(), asking)
    }

    fn sealing(ctx: &QueryCtx, from: &str) -> Result<Option<Sealing>, Error> {
        asked::sealing(ctx, from)
    }

    fn allowed(
        ctx: &QueryCtx,
        program: &ProgramId,
        from: &str,
        words: &str,
    ) -> Result<Option<Allowed>, Error> {
        apps::allowed(ctx, program, from, words)
    }
}

impl Ahead for Email {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        matches!(op, Op::AllowApp { .. })
    }
}

impl Notifier for Email {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        notices::drawn(ctx, change)
    }
}

impl Resources for Email {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        discussed::access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        _to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        discussed::admits(ctx, kind, id, who)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        discussed::describe(ctx, what)
    }
}

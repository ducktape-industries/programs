//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx};
use ahead_trait::Ahead;
use subscriber_trait::{Announcement, Subscriber};

use crate::hearing::{self, hear_mls};
use crate::keys::{self, Next};
use crate::state::NAMES;
use crate::{Op, PROGRAM, Query, ROLE, Reply, answers, openers, owing};

const ASKED: &[&str] = &[subscriptions_trait::NAME, mls_contract::ROLE];

pub struct Encryption;

impl Subscriber for Encryption {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        hearing::heard(ctx, &activity)
    }
}

fn is_a_devices(op: &Op) -> bool {
    match op {
        Op::NewKey { .. } | Op::Copies { .. } | Op::CopyFailed { .. } | Op::Bring { .. } => true,
        Op::Create { .. } | Op::Openers { .. } | Op::CarryOn => false,
    }
}

impl Ahead for Encryption {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        is_a_devices(op)
    }
}

impl Program for Encryption {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[ROLE];
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Encryption: ahead_trait, subscriber_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: ASKED,
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, &[]);
        moves::land(ctx, ASKED, &Op::CarryOn, hear_mls)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, &[], upgrade.from)?;
        moves::land(ctx, ASKED, &Op::CarryOn, hear_mls)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if is_a_devices(&op) {
            identity_contract::in_person(ctx)?;
        }
        match op {
            Op::Create { kind, id, openers } => openers::create(ctx, kind, id, openers),
            Op::Openers {
                kind,
                id,
                joined,
                left,
            } => openers::change(ctx, kind, id, joined, left),
            Op::NewKey {
                thing,
                over,
                public,
                copies,
                back,
            } => {
                let next = Next {
                    over,
                    public,
                    copies,
                    back,
                };
                keys::new_key(ctx, &thing, next)
            }
            Op::Copies {
                thing,
                version,
                copies,
                back,
            } => keys::copies(ctx, &thing, version, copies, back),
            Op::CopyFailed { thing, version } => keys::copy_failed(ctx, &thing, version),
            Op::Bring {
                thing,
                name,
                sealed,
            } => keys::bring(ctx, &thing, name, sealed),
            Op::CarryOn => {
                moves::after_landing(ctx, ASKED, &Op::CarryOn, hear_mls)?;
                owing::go_on(ctx)
            }
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Key { thing } => Reply::Key(answers::key(ctx, &thing)?),
            Query::Openers { thing, page } => Reply::Openers(answers::openers(ctx, &thing, &page)?),
            Query::Versions { thing, page } => {
                Reply::Versions(answers::versions(ctx, &thing, &page)?)
            }
            Query::Brought { thing, page } => Reply::Brought(answers::brought(ctx, &thing, &page)?),
            Query::Owed { page } => Reply::Owed(answers::owed(ctx, &page)?),
            Query::Things { page } => Reply::Things(answers::things(ctx, &page)?),
        })
    }
}

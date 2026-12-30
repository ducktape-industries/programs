//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx};
use ahead_trait::Ahead;
use subscriber_trait::{Announcement, Subscriber};

use crate::hearing::{self, hear_identity};
use crate::{Op, PROGRAM, Query, ROLE, Reply, devices, keys, place, standing};

const ASKED: &[&str] = &[subscriptions_trait::NAME];

pub struct Mls;

impl Subscriber for Mls {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        hearing::heard(ctx, &activity)
    }
}

/// Whether an op brings what a device made: whoever had it sent as somebody else would know the secret.
fn is_a_devices(op: &Op) -> bool {
    match op {
        Op::Offer { .. }
        | Op::Found { .. }
        | Op::Commit { .. }
        | Op::Seal { .. }
        | Op::SealToWords { .. } => true,
        Op::CarryOn => false,
    }
}

impl Ahead for Mls {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        is_a_devices(op)
    }
}

impl Program for Mls {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[ROLE];
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Mls: ahead_trait, subscriber_trait));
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
        moves::land(ctx, ASKED, &Op::CarryOn, hear_identity)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, &[], upgrade.from)?;
        moves::land(ctx, ASKED, &Op::CarryOn, hear_identity)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if is_a_devices(&op) {
            identity_contract::in_person(ctx)?;
        }
        match op {
            Op::Offer {
                last_resort,
                key_packages,
            } => devices::offer(ctx, last_resort, key_packages),
            Op::Found { generation, key } => devices::found(ctx, generation, key),
            Op::Commit {
                commit,
                welcome,
                key,
            } => devices::commit(ctx, commit, welcome, key),
            Op::Seal {
                version,
                under,
                sealed,
            } => keys::seal(ctx, version, under, sealed),
            Op::SealToWords {
                words,
                version,
                sealed,
            } => keys::seal_to_words(ctx, words, version, sealed),
            Op::CarryOn => moves::after_landing(ctx, ASKED, &Op::CarryOn, hear_identity),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Keys { accounts } => Reply::Keys(keys::answered(ctx, &accounts)?),
            Query::Stand { keys } => Reply::Stand(keys::stand(ctx, &keys)?),
            Query::Group { account } => Reply::Group(standing::group(ctx, account)?),
            Query::Commits {
                account,
                generation,
                from,
                limit,
            } => {
                let place = place(account);
                Reply::Commits(mls_groups::commits(ctx, &place, generation, from, limit)?)
            }
            Query::Welcome {
                account,
                generation,
                epoch,
            } => Reply::Welcome(mls_groups::welcome(
                ctx,
                &place(account),
                generation,
                epoch,
            )?),
            Query::Packages { devices } => Reply::Packages(standing::packages(ctx, &devices)?),
            Query::AtEpoch {
                account,
                generation,
                epoch,
            } => Reply::AtEpoch(standing::at_epoch(ctx, account, (generation, epoch))?),
            Query::Versions { account, page } => {
                Reply::Versions(standing::versions(ctx, account, &page)?)
            }
            Query::Words {
                words,
                account,
                page,
            } => Reply::Words(standing::words(ctx, words, account, &page)?),
            Query::WordsToSeal {
                account,
                device,
                page,
            } => Reply::WordsToSeal(standing::words_to_seal(ctx, account, device, page)?),
        })
    }
}

//! The program: one match over every op and one over every query, each handed to its rule, and what
//! an op or a query of a vault or an ask is refused with.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};
use abi::role::halo::Capability;

use crate::copies::{copy, hand, put};
use crate::following::follow;
use crate::noticed::words;
use crate::readers::{may_read, offer, offered, offered_to, shared, withdraw};
use crate::rules::{create, refs, relabel, remove, secret, set_access};
use crate::state::{NAMES, OWED_AT};
use crate::vault::{deleted, deleting, dropped, left, moved, values_of, waiting_for};
use crate::{Op, PROGRAM, Query, Reply, SealingKey, keys, standing, waiting};

const NO_VAULT: &str = "no vault keeps a secret's value any more, and this came from an app or a command made for one: a value is sealed on the device it is put in on, to the devices of its readers, which the newest app's Secrets screen and `ducktape-sealed secret put` do";
const NO_ASKS: &str = "nobody asks for a secret's value any more, and this came from an app or a command that did: whoever its owner let read it has a copy that their own devices open, with the newest app's Secrets screen or `ducktape-sealed secret get`";

pub struct Secrets;

impl Program for Secrets {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Secrets: notifier_trait, placed_trait, subscriber_trait));
    const LANDS_AFTER: &'static [&'static str] = &["halo"];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] =
        &[crate::state::SECRETS.owned(sentence::in_each!(crate::sentences::secrets))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[notifications_trait::NAME, subscriptions_trait::NAME],
        halo: Some(Halo {
            grants: &[Capability::Secrets, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Secrets",
        says: "Moves the passwords and keys people stored here out to their own devices.",
        works_for: WorksFor::Unasked,
    });
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::upgrade::begins(ctx)
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::begins(ctx)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    #[allow(deprecated)]
    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(ctx)?;
        if secrets_contract::counts(&op) {
            identity_role::by_guard(ctx)?;
        }
        match op {
            Op::Create {
                name,
                kind,
                label,
                access,
            } => create(ctx, (ctx.sender_account()?, name), kind, label, access),
            Op::SetAccess { name, access } => {
                set_access(ctx, (ctx.sender_account()?, name), access)
            }
            Op::Relabel { name, label } => relabel(ctx, (ctx.sender_account()?, name), label),
            Op::Remove { name } => remove(ctx, (ctx.sender_account()?, name)),
            Op::Offer { name, accounts } => offer(ctx, (ctx.sender_account()?, name), &accounts),
            Op::Withdraw { name, accounts } => {
                withdraw(ctx, (ctx.sender_account()?, name), &accounts)
            }
            Op::SetKey {
                account_key,
                public,
                signature,
            } => {
                let key = SealingKey {
                    account_key,
                    public,
                    signature,
                };
                keys::set(ctx, key)
            }
            Op::Put { name, over, copies } => put(ctx, (ctx.sender_account()?, name), over, copies),
            Op::Hand {
                owner,
                name,
                value,
                copies,
            } => hand(ctx, (owner, name), value, copies),
            Op::Follow { owner, name } => follow(ctx, &(owner, name)),
            Op::Announced(activity) => {
                subscriber_trait::handed(ctx)?;
                waiting::announced(ctx, &activity)
            }
            Op::TellOwners { account, after } => waiting::tell_owners(ctx, account, after),
            Op::Moved {
                owner,
                name,
                value,
                copies,
            } => moved(ctx, (owner, name), value, copies),
            Op::LostValues { values } => dropped(ctx, values),
            Op::Deleted { node, values } => deleted(ctx, node, values),
            Op::Lost { node, .. } => left(ctx, node),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Store { .. }
            | Op::Held { .. }
            | Op::HeldValues { .. }
            | Op::Dropped { .. }
            | Op::UntakenValues { .. }
            | Op::Unplaced { .. }
            | Op::Register => Err(invalid(NO_VAULT)),
            Op::Ask { .. }
            | Op::Approve { .. }
            | Op::Decline { .. }
            | Op::Answer { .. }
            | Op::Unanswerable { .. }
            | Op::Close { .. } => Err(invalid(NO_ASKS)),
        }
    }

    #[allow(deprecated)]
    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Ref { owner, name } => Reply::Ref(secret(ctx, &(owner, name))?),
            Query::Refs { owner, page } => Reply::Refs(refs(ctx, owner, &page)?),
            Query::Offered { account, page } => Reply::Offered(offered(ctx, account, &page)?),
            Query::OfferedTo { owner, name, page } => {
                Reply::OfferedTo(offered_to(ctx, &(owner, name), &page)?)
            }
            Query::Shared { account, page } => Reply::Shared(shared(ctx, account, &page)?),
            Query::MayRead {
                owner,
                name,
                account,
            } => Reply::MayRead(may_read(ctx, &(owner, name), account)?),
            Query::Keys { accounts } => Reply::Keys(keys::answered(ctx, &accounts)?),
            Query::Copy {
                owner,
                name,
                reader,
            } => Reply::Copy(copy(ctx, &(owner, name), reader)?),
            Query::Standing { owner, name, page } => {
                Reply::Standing(standing::standing(ctx, &(owner, name), &page)?)
            }
            Query::Owed { account, page } => Reply::Owed(standing::owed_by(ctx, account, &page)?),
            Query::OwedAt { account } => Reply::OwedAt(OWED_AT.get(ctx, &account)?),
            Query::KeptAs => Reply::KeptAs(keys::kept_as(ctx)?),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Words(words(ctx, &change.0)?.map(Box::new))
            }
            Query::Sealed { node, page } => Reply::Waiting(waiting_for(ctx, node, &page)?),
            Query::Values { node, page } => Reply::Values(values_of(ctx, node, &page)?),
            Query::Deleting { node, page } => Reply::Values(deleting(ctx, node, &page)?),
            Query::Vault
            | Query::Holder { .. }
            | Query::HeldBy { .. }
            | Query::Stored { .. }
            | Query::Waiting { .. }
            | Query::Value { .. }
            | Query::Unplaced { .. } => return Err(invalid(NO_VAULT)),
            Query::Ask { .. }
            | Query::Asks { .. }
            | Query::OpenAsks { .. }
            | Query::AsksOf { .. } => return Err(invalid(NO_ASKS)),
        })
    }
}

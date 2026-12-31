//! The program (its name and types, which a view names it by) and its
//! dispatch: every op and every query, each handed to its function in
//! `rules.rs` or `queries.rs`.
use ::program::requires::Requires;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::queries;
use crate::rules::{
    admit, after_leaving, decline, end, invite, join, join_from, knock, leave, leave_from,
    leave_here, run_out, start, start_at, start_in, start_public, still_rung, take_out, turn_away,
    waiting,
};
use crate::{Ask, Op, PROGRAM, Query, Reply, seconds};

pub struct Huddle;

impl Program for Huddle {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Huddle: calls_trait, notifier_trait, subscriber_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[messaging_trait::NAME],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        // a call is between accounts: a key that holds none calls no one
        let me = || ctx.sender_account();
        let now = seconds(&ctx.env());
        match op {
            Op::Start { call, invited } => start(ctx, me()?, call, invited, now),
            Op::StartPublic { call, title } => start_public(ctx, me()?, call, title, now),
            Op::Invite { call, accounts } => invite(ctx, me()?, call, accounts, now),
            Op::Join { call } => join(ctx, me()?, call, None),
            Op::JoinThrough { call, node } => join(ctx, me()?, call, Some(node)),
            Op::Leave { call } => {
                let who = me()?;
                leave(ctx, who, call.clone(), now)?;
                ctx.set_return_data(abi::encode(&after_leaving(ctx, who, &call)?));
                Ok(())
            }
            Op::Decline { call } => decline(ctx, me()?, call),
            Op::End { call } => end(ctx, me()?, call, now),
            Op::Knock { call } => knock(ctx, me()?, call, now),
            Op::Admit { call, account } => admit(ctx, me()?, call, account, now),
            Op::TurnAway { call, account } => turn_away(ctx, me()?, call, account),
            Op::StartIn {
                call,
                place,
                invited,
            } => start_in(ctx, me()?, call, place, invited, now),
            Op::RunOut {
                call,
                account,
                asking,
                height,
            } => run_out(ctx, call, account, Ask { asking, height }),
            Op::TakeOut { call, account } => take_out(ctx, me()?, call, account, now),
            Op::Announced(activity) => {
                subscriber_trait::handed(ctx)?;
                crate::heard::announced(ctx, activity, now)
            }
            Op::LeaveHere { call } => leave_here(ctx, me()?, call, now),
            Op::JoinFrom { call, node, window } => join_from(ctx, me()?, call, node, window),
            Op::LeaveFrom { call, window } => leave_from(ctx, me()?, call, window, now),
            Op::StartAt { call, at, invited } => start_at(ctx, me()?, call, at, invited, now),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
        }
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::PublicRooms { page } => Reply::PublicRooms(queries::public_rooms(ctx, &page)?),
            Query::PublicRoom { id } => Reply::PublicRoom(queries::public_room(ctx, &id)?),
            Query::Call { id } => Reply::Call(queries::call(ctx, &id)?),
            Query::Mine { account } => Reply::Calls(queries::mine(ctx, account)?),
            Query::Ringing { account } => Reply::Calls(queries::ringing(ctx, account)?),
            Query::Knocks { call } => Reply::Knocks(queries::knocks_at(ctx, &call)?),
            Query::Doors { account } => Reply::Doors(queries::doors(ctx, account)?),
            Query::LetIn { account } => Reply::Calls(queries::let_in(ctx, account)?),
            Query::CallsOf {
                account,
                which,
                page,
            } => Reply::CallsOf(queries::calls_of(ctx, account, which, &page)?),
            Query::DoorsOf { account, page } => {
                Reply::DoorsOf(queries::doors_of(ctx, account, &page)?)
            }
            Query::AtDoor { call } => Reply::AtDoor(waiting(ctx, &call)?),
            Query::KnockOf { call, account } => {
                Reply::KnockOf(queries::knock_of(ctx, &call, account)?)
            }
            Query::StillRung { call } => Reply::StillRung(still_rung(ctx, &call)?),
            Query::InPlace { place } => Reply::Placed(queries::in_place(ctx, &place)?),
            Query::InChannels { channels } => {
                Reply::LiveChannels(queries::in_channels(ctx, channels)?)
            }
            Query::HeldAt { call } => Reply::HeldAt(queries::held_at(ctx, &call)?),
            Query::OnAt { at } => Reply::There(queries::on_at(ctx, at)?),
            Query::HeldOn { call } => Reply::There(queries::held_on(ctx, &call)?),
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    queries::label(ctx, path)
                })?)
            }
            Query::LinkProgress(ask) => Reply::LinkProgress(::store::progress::answer(
                ctx,
                ask,
                |path| queries::progress(ctx, path),
                |progress| queries::look(ctx, progress),
            )?),
            Query::Discussable { .. } => Reply::Discussable(None),
            Query::Label { kind, id } => Reply::Label(crate::told::label(ctx, &kind, &id)?),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Words(crate::told::words(ctx, &change.0)?.map(Box::new))
            }
        })
    }
}

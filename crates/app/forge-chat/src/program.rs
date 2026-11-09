//! The program: forge watched from `init`, then one match over every op and one over every query,
//! each handed to its rule; a change event goes to the change's own room, then to its mirror.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, Reply as Wanted};

use crate::rooms::{index, room_changes};
use crate::rules::{
    branch_room, mirrored, reporters_of, room_of, rules_of, set_reporters, set_rules, status_room,
    watched,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct ForgeChat;

impl Program for ForgeChat {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        let watch = forge::Op::Watch {
            deliver: crate::watching(),
        };
        ctx.emit(forge::PROGRAM, &watch, Wanted::None);
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Watched(event) => {
                ctx.env().sent_by(forge::PROGRAM)?;
                crate::own::watched(ctx, &event)?;
                watched(ctx, event)
            }
            Op::SetRules { rules } => set_rules(ctx, rules),
            Op::SetReporters { reporters } => set_reporters(ctx, reporters),
            Op::IndexRooms { limit } => index(ctx, limit),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::own::replied(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Rules => Reply::Rules(rules_of(ctx)?),
            Query::Room { repo, n } => Reply::Room(room_of(ctx, repo, n)?),
            Query::Mirrored { page } => Reply::Mirrored(mirrored(ctx, &page)?),
            Query::Reporters => Reply::Reporters(reporters_of(ctx)?),
            Query::RoomChanges { rooms, page } => {
                Reply::RoomChanges(room_changes(ctx, rooms, &page)?)
            }
            Query::OwnRoom { repo, n } => Reply::OwnRoom(crate::own::room(ctx, &repo, n)?),
            Query::ChangeOfRoom { room } => {
                Reply::ChangeOfRoom(crate::own::change_of_room(ctx, &room)?)
            }
            Query::BranchRoom { branch } => Reply::BranchRoom(branch_room(ctx, &branch)?),
            Query::StatusRoom {
                repo,
                commit,
                reporter,
            } => Reply::StatusRoom(status_room(ctx, &repo, &commit, &reporter)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(ForgeChat);

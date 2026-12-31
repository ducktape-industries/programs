//! The program: every op and every query, each handed to its rule.

use ::program::schema::Anyone;
use ::program::tools::Tools;
use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, Need, Outcome, Program, QueryCtx, decoded,
};
use abi::carrier;
use notifier_trait::{Change, Drawn, PanelRow, PanelsFor};

use crate::changed::{self, Changed};
use crate::commands;
use crate::coordinators::{coordinators, found, name, open_by_link, opens_by_link};
use crate::counts;
use crate::does::{does, does_there};
use crate::gave;
use crate::logs;
use crate::older;
use crate::open_slots::newest;
use crate::place::{open_machine, place, place_within, send_work, set_terms, takes_call, unplace};
use crate::placements::{
    answered, asking, beside, claim, describe, follow, grants, grants_of, hears, held_slots,
    hosting, lacks, leave, machine, node, nodes, nodes_of, optional, other_key, placed_slot,
    placement, placements, placers, ran, register, register_invited, renamed, running, set_grants,
    set_optional, set_placers_of, slot_of, slots, slots_of, start_again, take_out, tell_unrunnable,
    told_lacks, told_runs, unlist, unrunnable, writes,
};
use crate::read;
use crate::rules::{admit_lane_writer, close, init, lane, lanes, open, set};
use crate::share;
use crate::{Coordinators, Genesis, Op, PROGRAM, Query, Reply, TERMS};

pub struct Halo;

impl Program for Halo {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::HALO];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const LANDS_AFTER: &'static [&'static str] =
        &["ducktape-industries/metrics", "ducktape-industries/model"];
    const ENDS: &'static str = crate::tools::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    const ASKS: ::program::implements::Traits = ::program::asks!();
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(
        ::program::implements!(Halo: ahead_trait, followed_trait, notifier_trait, subscriber_trait),
    );

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn anyone() -> Anyone {
        Anyone {
            queries: &["Node"],
            rows: Vec::new(),
        }
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        let mut rest = params;
        let genesis =
            <Genesis as borsh::BorshDeserialize>::deserialize(&mut rest).map_err(|error| {
                ::program::invalid(format!("halo's Genesis does not decode: {error}"))
            })?;
        init(ctx, genesis)?;
        moves::founded(ctx, crate::upgrade::MOVES);
        counts::are_by_name(ctx);
        crate::surplus::hear(ctx)?;
        match rest.is_empty() {
            true => Ok(()),
            false => found(ctx, decoded::<Coordinators>(PROGRAM, "Coordinators", rest)?),
        }
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        renamed(ctx, from, to)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::surplus::answered(ctx, id.seq, outcome)?;
        answered(ctx, id.seq, outcome)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        crate::surplus::hear(ctx)?;
        crate::upgrade::landed(ctx, upgrade.from)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let by_the_node_itself = matches!(
            op,
            Op::Register { .. }
                | Op::RegisterInvited { .. }
                | Op::Leave
                | Op::Unplace { .. }
                | Op::Lacks { .. }
                | Op::Lends { .. }
                | Op::LogRead { .. }
                | Op::TakeOut { .. }
                | Op::Beside { .. }
        );
        if !by_the_node_itself {
            ctx.signed_by_an_account()?;
        }
        if halo_contract::counts(&op) {
            identity_role::by_guard(ctx)?;
        }
        crate::surplus::before(ctx, &op)?;
        match op {
            Op::Open { name, cap } => {
                admit_lane_writer(ctx, &name)?;
                open(ctx, name, cap)
            }
            Op::Set { name, cap, enabled } => {
                admit_lane_writer(ctx, &name)?;
                set(ctx, name, cap, enabled)
            }
            Op::Close { name } => {
                admit_lane_writer(ctx, &name)?;
                close(ctx, name)
            }
            Op::Register { owner } => register(ctx, owner),
            Op::RegisterInvited {
                name,
                invite,
                proof,
            } => register_invited(ctx, name, invite, proof),
            Op::Leave => leave(ctx),
            Op::Unplace { id } => unplace(ctx, id),
            Op::Claim { node } => claim(ctx, node),
            Op::PlaceOn {
                node,
                program,
                folder,
            } => older::place_on(ctx, node, program, folder),
            Op::PlaceFor {
                node,
                program,
                callers,
            } => older::place_for(ctx, node, program, callers),
            Op::ForOwners { .. } => Ok(()),
            Op::LendTo { add, remove } => older::lend_to(ctx, add, remove),
            Op::Place {
                node,
                program,
                does,
                callers,
            } => place(ctx, node, program, does, callers),
            Op::PlaceWithin {
                node,
                program,
                gives,
                callers,
            } => place_within(ctx, node, program, &gives, callers),
            Op::TakeBack {
                node,
                program,
                takes,
            } => gave::take_back(ctx, node, program, &takes),
            Op::OpenMachine { node, open } => open_machine(ctx, node, open),
            Op::SendWork {
                node,
                program,
                sends,
            } => send_work(ctx, node, program, sends),
            Op::Terms { id, terms } => set_terms(ctx, id, terms.unwrap_or_default()),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Optional { program, grants } => set_optional(ctx, program, grants),
            Op::Grants { program, grants } => set_grants(ctx, program, grants),
            Op::Allow { .. } | Op::ChangeAllowed { .. } => older::allow(),
            Op::Attach { node, attached } => older::attach(ctx, node, attached),
            Op::PlacersOf { program, policy } => set_placers_of(ctx, program, policy),
            Op::Unlist { node } => unlist(ctx, node),
            Op::TakeOut { node } => take_out(ctx, node),
            Op::Beside { key } => beside(ctx, key),
            Op::Coordinators { list } => name(ctx, list),
            Op::Hears { lost } => hears(ctx, lost),
            Op::Lacks { grants } => lacks(ctx, grants),
            Op::Follow { program } => follow(ctx, program),
            Op::AllowProgram {
                node,
                program,
                add,
                remove,
            } => older::allow_program(ctx, node, program, add, remove),
            Op::ApproveCommand {
                node,
                program,
                name,
                command,
            } => commands::approve(ctx, node, program, name, command, None),
            Op::ApproveCommandThatReaches {
                node,
                program,
                name,
                command,
                reaches,
            } => commands::approve(ctx, node, program, name, command, Some(reaches)),
            Op::TakeBackCommand {
                node,
                program,
                name,
            } => commands::take_back(ctx, node, program, name),
            Op::ChangeTerms {
                id,
                add_labels,
                remove_labels,
                reserved,
                add_callers,
                remove_callers,
            } => {
                let labels = Changed::new(add_labels, remove_labels);
                let callers = Changed::new(add_callers, remove_callers);
                changed::terms(ctx, id, labels, reserved, callers)
            }
            Op::ChangeGrants {
                program,
                add,
                remove,
            } => changed::grants(ctx, program, add, remove),
            Op::ChangeOptional {
                program,
                add,
                remove,
            } => changed::optional(ctx, program, add, remove),
            Op::Permit {
                program,
                add,
                optional,
            } => changed::permit(ctx, program, add, optional),
            Op::ChangeCoordinators { add, remove } => crate::coordinators::change(ctx, add, remove),
            Op::OpenByLink { through } => open_by_link(ctx, through),
            Op::StartAgain { node } => start_again(ctx, node),
            Op::LimitUse { node, to } => share::limit(ctx, node, &to),
            Op::Lends { most } => share::lends(ctx, &most),
            Op::ReadLog {
                node,
                program,
                before,
                lines,
            } => logs::read(ctx, node, program, before, lines),
            Op::LogRead { ask, read } => logs::told(ctx, ask, read),
            Op::AnswerLogAsk { node, ask, lets } => logs::answer(ctx, (node, ask), lets),
            Op::ChangeLogReaders { node, add, remove } => {
                logs::change_readers(ctx, node, add, remove)
            }
        }
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        match act {
            carrier::Act::Halo(carrier::halo::Act::Register { owner }) => register(ctx, owner),
            carrier::Act::Halo(carrier::halo::Act::Unplace { id }) => unplace(ctx, id),
            carrier::Act::Halo(carrier::halo::Act::Describe { accepts }) => describe(ctx, accepts),
            carrier::Act::Halo(carrier::halo::Act::Unrunnable { id, code, why }) => {
                tell_unrunnable(ctx, id, code, why)
            }
            carrier::Act::Halo(carrier::halo::Act::Runs(told)) => told_runs(ctx, told),
            other => Err(::program::carrier_unasked(&other)),
        }
    }

    fn carrier_access(_ctx: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Halo(_) => Ok(Vec::new()),
            other => Err(::program::carrier_unasked(other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        use carrier::halo::{Answer, Listed, Read};
        let answer = match read {
            carrier::Read::Halo(Read::Lanes) => Answer::Lanes(lanes(ctx)?),
            carrier::Read::Halo(Read::Node { key }) => {
                Answer::Node(node(ctx, &key)?.map(|node| Listed {
                    owner: node.owner,
                    asks: node.asks,
                }))
            }
            carrier::Read::Halo(Read::Placements { node, after, limit }) => {
                let (placements, next) = placements(ctx, node, after, limit)?;
                Answer::Placements { placements, next }
            }
            carrier::Read::Halo(Read::Slots { node, after, limit }) => {
                let (slots, next) = slots(ctx, node, after, limit)?;
                Answer::Slots { slots, next }
            }
            carrier::Read::Halo(Read::Held { node, after, limit }) => {
                let (slots, next) = held_slots(ctx, node, after, limit)?;
                Answer::Held { slots, next }
            }
            carrier::Read::Halo(Read::Coordinators) => Answer::Coordinators(coordinators(ctx)?),
            carrier::Read::Halo(Read::Runs { key }) => Answer::Runs(ran(ctx, &key)?),
            other => return Err(::program::carrier_unasked(&other)),
        };
        Ok(carrier::Answer::Halo(answer))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Lanes => Reply::Lanes(lanes(ctx)?),
            Query::Lane { name } => Reply::Lane(lane(ctx, &name)?),
            Query::Nodes { after, limit } => {
                let (nodes, next) = nodes(ctx, after, limit)?;
                Reply::Nodes {
                    height: ctx.env().height,
                    nodes,
                    next,
                }
            }
            Query::Node { key } => Reply::Node(node(ctx, &key)?),
            Query::Placements { node, after, limit } => {
                let (placements, next) = placements(ctx, node, after, limit)?;
                Reply::Placements {
                    height: ctx.env().height,
                    placements,
                    next,
                }
            }
            Query::Placement { id } => Reply::Placement(placement(ctx, id)?),
            Query::NodesOf {
                owner,
                after,
                limit,
            } => {
                let (nodes, next) = nodes_of(ctx, owner, after, limit)?;
                Reply::Nodes {
                    height: ctx.env().height,
                    nodes,
                    next,
                }
            }
            Query::Asking {
                account,
                after,
                limit,
            } => {
                let (nodes, next) = asking(ctx, account, after, limit)?;
                Reply::Asking {
                    height: ctx.env().height,
                    nodes,
                    next,
                }
            }
            Query::Lacks { key } => Reply::Lacks(told_lacks(ctx, &key)?),
            Query::Lent { node } => Reply::Lent(share::lent(ctx, &node)?),
            Query::Does { node, after, limit } => {
                let (programs, next) = does(ctx, node, after, limit)?;
                Reply::Does {
                    height: ctx.env().height,
                    programs,
                    next,
                }
            }
            Query::DoesThere { node, program } => Reply::DoesThere(does_there(ctx, node, program)?),
            Query::Takes { id, labels, caller } => {
                Reply::Takes(takes_call(ctx, id, &labels, caller)?)
            }
            Query::ForOwners { .. } => Reply::ForOwners(Some(false)),
            Query::LentTo {
                owner,
                after,
                limit,
            } => {
                let (accounts, next) = crate::older::lent_to(ctx, owner, after, limit)?;
                Reply::LentTo {
                    height: ctx.env().height,
                    accounts,
                    next,
                }
            }
            Query::May { node, after, limit } => {
                let (programs, next) = crate::may::listed(ctx, node, after, limit)?;
                Reply::May {
                    height: ctx.env().height,
                    programs,
                    next,
                }
            }
            Query::Commands { node, after, limit } => {
                let (commands, next) = commands::listed(ctx, node, after, limit)?;
                Reply::Commands {
                    height: ctx.env().height,
                    commands,
                    next,
                }
            }
            Query::Terms { id } => Reply::Terms(TERMS.get(ctx, &id)?),
            Query::Machine { key } => Reply::Machine(machine(ctx, &key)?),
            Query::Optional { program } => Reply::Optional(optional(ctx, &program)?),
            Query::Grants { program } => Reply::Grants(grants(ctx, &program)?),
            Query::Hosting { key } => Reply::Hosting(hosting(ctx, &key)?),
            Query::PlacersOf { after, limit } => {
                let (placers, next) = placers(ctx, after, limit)?;
                Reply::PlacersOf {
                    height: ctx.env().height,
                    placers,
                    next,
                }
            }
            Query::GrantsOf { after, limit } => {
                let (grants, next) = grants_of(ctx, after, limit)?;
                Reply::GrantsOf {
                    height: ctx.env().height,
                    grants,
                    next,
                }
            }
            Query::SlotsOf {
                program,
                after,
                limit,
            } => {
                let (placements, next) = slots_of(ctx, program, after, limit)?;
                Reply::SlotsOf {
                    height: ctx.env().height,
                    placements,
                    next,
                }
            }
            Query::SlotOf { program, node } => Reply::SlotOf(slot_of(ctx, program, node)?),
            Query::OpenSlot { program } => Reply::OpenSlot(newest(ctx, program)?),
            Query::PlacedSlot { program, node } => {
                Reply::PlacedSlot(placed_slot(ctx, program, node)?)
            }
            Query::Beside { key } => Reply::Beside(other_key(ctx, &key)?),
            Query::Coordinators => Reply::Coordinators(coordinators(ctx)?),
            Query::OpensByLink => Reply::OpensByLink(opens_by_link(ctx)?),
            Query::Writes { key } => Reply::Writes(writes(ctx, &key)?),
            Query::Unrunnable { node, after, limit } => {
                let (slots, next) = unrunnable(ctx, node, after, limit)?;
                Reply::Unrunnable {
                    height: ctx.env().height,
                    slots,
                    next,
                }
            }
            Query::Slots {
                program,
                node,
                taking,
                after,
                limit,
            } => {
                let (slots, next) = read::slots(ctx, program, node, taking, after, limit)?;
                Reply::Slots { slots, next }
            }
            Query::Permits { programs, node } => {
                Reply::Permits(read::permits(ctx, programs, node)?)
            }
            Query::Computers {
                which,
                after,
                limit,
            } => {
                let (computers, next) = read::computers(ctx, which, after, limit)?;
                Reply::Computers { computers, next }
            }
            Query::Logs { node } => Reply::Logs(logs::logs(ctx, node)?),
            Query::Running { after, limit } => {
                let (running, next) = running(ctx, after, limit)?;
                Reply::Running {
                    height: ctx.env().height,
                    running,
                    next,
                }
            }
        })
    }
}

impl ahead_trait::Ahead for Halo {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        logs::waits_for_its_sender(op)
    }
}

impl notifier_trait::Notifier for Halo {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(logs::words(ctx, change)?.map(Drawn::from))
    }

    fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
        logs::asks(ctx, of)
    }
}

//! The program: every op and every query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Need, Program, QueryCtx, decoded};
use abi::carrier;

use crate::placements::{
    allow, attach, claim, code, codes, describe, grants, grants_of, hosting, leave, machine,
    migrate, node, nodes, nodes_of, optional, place_on, placement, placements, placers, register,
    renamed, retired_placers, running, set_code, set_grants, set_optional, set_placers_of,
    set_terms, slot_of, slots, slots_of, terms, unplace,
};
use crate::rules::{admit_lane_writer, close, init, lane, lanes, open, set};
use crate::{Genesis, Op, PROGRAM, Query, Reply};

pub struct Halo;

impl Program for Halo {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        init(ctx, decoded::<Genesis>(PROGRAM, "Genesis", params)?)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        renamed(ctx, from, to)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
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
            Op::Leave => leave(ctx),
            Op::Unplace { id } => unplace(ctx, id),
            Op::Code { program, code } => set_code(ctx, program, code),
            Op::Claim { node } => claim(ctx, node),
            Op::PlaceOn {
                node,
                program,
                folder,
            } => place_on(ctx, node, program, folder),
            Op::Placers { .. } => retired_placers(),
            Op::Terms { id, terms } => set_terms(ctx, id, terms),
            Op::Migrate { limit } => migrate(ctx, limit),
            Op::Optional { program, grants } => set_optional(ctx, program, grants),
            Op::Grants { program, grants } => set_grants(ctx, program, grants),
            Op::Allow { node, grants } => allow(ctx, node, grants),
            Op::Attach { node, attached } => attach(ctx, node, attached),
            Op::PlacersOf { program, policy } => set_placers_of(ctx, program, policy),
        }
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        match act {
            carrier::Act::Halo(carrier::halo::Act::Register { owner }) => register(ctx, owner),
            carrier::Act::Halo(carrier::halo::Act::Unplace { id }) => unplace(ctx, id),
            carrier::Act::Halo(carrier::halo::Act::Describe { accepts }) => describe(ctx, accepts),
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
            carrier::Read::Halo(Read::Running { node, after, limit }) => {
                let (running, next) = running(ctx, node, after, limit)?;
                Answer::Running { running, next }
            }
            carrier::Read::Halo(Read::Slots { node, after, limit }) => {
                let (slots, next) = slots(ctx, node, after, limit)?;
                Answer::Slots { slots, next }
            }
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
            Query::Code { program } => Reply::Code(code(ctx, &program)?),
            Query::Terms { id } => Reply::Terms(terms(ctx, id)?),
            Query::Machine { key } => Reply::Machine(machine(ctx, &key)?),
            Query::Codes { after, limit } => {
                let (codes, next) = codes(ctx, after, limit)?;
                Reply::Codes {
                    height: ctx.env().height,
                    codes,
                    next,
                }
            }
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
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Halo);

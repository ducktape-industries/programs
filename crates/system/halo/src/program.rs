//! The program: every op and every query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Need, Program, QueryCtx, decoded};
use abi::carrier;

use crate::placements::{
    claim, code, leave, listening, node, nodes, nodes_of, place, placement, placements, register,
    set_code, unplace,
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
            Op::Place {
                node,
                program,
                code,
                grants,
                folder,
                listen,
            } => place(ctx, node, program, code, grants, folder, listen),
            Op::Unplace { id } => unplace(ctx, id),
            Op::Code { program, code } => set_code(ctx, program, code),
            Op::Claim { node } => claim(ctx, node),
        }
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        match act {
            carrier::Act::Halo(carrier::halo::Act::Register { owner }) => register(ctx, owner),
            carrier::Act::Halo(carrier::halo::Act::Unplace { id }) => unplace(ctx, id),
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
            Query::Listening { id } => Reply::Listening(listening(ctx, id)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Halo);

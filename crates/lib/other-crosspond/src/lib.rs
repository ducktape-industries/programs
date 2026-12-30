//! A second program in the role `crosspond`, for tests: a link is one record, with the network it leads to,
//! the roles here that take what comes over it and every packet that went. The validators' vote ties two
//! networks and says what the other one answered, so no computer carries anything and nothing is proved. It
//! implements the trait `crosspond` too, and shares nothing with the crosspond program but the role and the
//! trait.
mod by_trait;
mod lines;
mod packets;
#[cfg(test)]
mod tests;

use abi::carrier::crosspond::{Link, LinkId};
use abi::{NetworkId, Refusal, carrier};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_role::{Contract, Holder, Listed, Reply, Status};
use program::implements::Implements;
use program::tools::Tools;
use program::{Error, ExecCtx, LeftOut, MessageId, Outcome, Program, QueryCtx};

/// What the role is asked, but for the features this program leaves out, and two ops of its own.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(role = crosspond_role::Op, ends = at_once)]
    Close { link: LinkId } = 2,
    #[tool_op(role = crosspond_role::Op, ends = later, returns = u64)]
    Send {
        to: LinkId,
        port: String,
        op: Vec<u8>,
        deadline: Option<u64>,
    } = 4,
    #[tool_op(role = crosspond_role::Op, ends = at_once)]
    CloseAll = 68,
    #[tool_op(role = crosspond_role::Op, ends = at_once)]
    OpenLike { role: String, like: Vec<String> } = 71,
    /// The vote links this network with another that agreed to it.
    #[tool_op(ends = at_once, returns = LinkId, description = "Link this network with another, once its owners agreed to it: network is the other's id, name what it calls itself, peer the number it gives this link there, and takes names the roles here that take what comes over it. It answers the link's number here. The validators' vote alone.", example = tie)]
    Tie {
        network: NetworkId,
        name: String,
        peer: LinkId,
        takes: Vec<String>,
    } = 128,
    /// The vote says what the other network answered to a packet.
    #[tool_op(ends = at_once, description = "Say what a linked network answered to the packet seq that went over link: the bytes its program returned, or its refusal. Whoever waited hears it. The validators' vote alone.", example = answered)]
    Answered {
        link: LinkId,
        seq: u64,
        result: Result<Vec<u8>, Refusal>,
    } = 129,
}

fn tie() -> Op {
    Op::Tie {
        network: [0x22; 32],
        name: "harbor".into(),
        peer: 1,
        takes: vec!["mail".into()],
    }
}

fn answered() -> Op {
    Op::Answered {
        link: 1,
        seq: 1,
        result: Ok(Vec::new()),
    }
}

/// What the role is asked, but for the features this program leaves out.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Exchange)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Link(Option<Link>))]
    #[tool_query(role = crosspond_role::Query)]
    Link { link: LinkId } = 0,
    #[ask(Reply::Status(Option<Status>))]
    #[tool_query(role = crosspond_role::Query)]
    Status { to: LinkId, seq: u64 } = 3,
    #[ask(Reply::Holder(Holder))]
    #[tool_query(role = crosspond_role::Query)]
    Holder = 9,
    #[ask(Reply::Linked { links: Vec<LinkId>, next: Option<LinkId> })]
    #[tool_query(role = crosspond_role::Query)]
    To {
        network: NetworkId,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 14,
    #[ask(Reply::Links { links: Vec<Listed>, next: Option<LinkId> })]
    #[tool_query(role = crosspond_role::Query)]
    Links {
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 41,
}

pub struct Exchange;

impl Program for Exchange {
    const NAME: &'static str = "exchange";
    const FILLS: &'static [&'static str] = &[abi::role::CROSSPOND];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [program::schema::Table] = lines::TABLES;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Exchange: crosspond_trait));
    const LEAVES_OUT: &'static [LeftOut] = &[
        LeftOut::of::<Contract>("cards"),
        LeftOut::of::<Contract>("offered"),
        LeftOut::of::<Contract>("meeting"),
        LeftOut::of::<Contract>("untold"),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    /// Its params are this network's id.
    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        let home: NetworkId = abi::decode(params).map_err(program::kernel::error_from)?;
        lines::HOME.put(ctx, &home);
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Send {
                to,
                port,
                op,
                deadline,
            } => {
                let from = ctx.sender_account()?;
                let packet = packets::Packet::new(port, op, from, deadline, None);
                let seq = packets::send(ctx, to, packet)?;
                ctx.set_return_data(abi::encode(&seq));
                Ok(())
            }
            Op::Close { link } => lines::close(ctx, link),
            Op::CloseAll => lines::close_all(ctx),
            Op::OpenLike { role, like } => lines::open_like(ctx, role, like),
            Op::Tie {
                network,
                name,
                peer,
                takes,
            } => lines::tie(ctx, network, name, peer, takes),
            Op::Answered { link, seq, result } => packets::answered(ctx, link, seq, result),
        }
    }

    /// What whoever waited refuses to hear undoes nothing.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Link { link } => Reply::Link(lines::link(ctx, link)?),
            Query::Status { to, seq } => Reply::Status(packets::status(ctx, to, seq)?),
            Query::Holder => Reply::Holder(Holder::Vote),
            Query::To {
                network,
                after,
                limit,
            } => {
                let (links, next) = lines::to(ctx, network, after, limit)?;
                Reply::Linked { links, next }
            }
            Query::Links { after, limit } => {
                let (links, next) = lines::listed(ctx, after, limit)?;
                Reply::Links { links, next }
            }
        })
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        use carrier::crosspond::{Answer, Read};
        let answer = match read {
            carrier::Read::Crosspond(Read::Link { link }) => Answer::Link(lines::link(ctx, link)?),
            carrier::Read::Crosspond(Read::To {
                network,
                after,
                limit,
            }) => {
                let (links, next) = lines::to(ctx, network, after, limit)?;
                Answer::Linked { links, next }
            }
            other => return Err(program::carrier_unasked(&other)),
        };
        Ok(carrier::Answer::Crosspond(answer))
    }
}

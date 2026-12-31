//! A second program in the role `halo`, for tests: a computer is one record, with whose it is, what its
//! halo said and all that each program has there, and a program is one more, with what the vote lets it do.
//! Whatever a halo proves, and what is looked up by an owner, a program or a slot, is written out of those
//! two as they change. Only its owner has a program work on a computer. It shares nothing with the halo
//! program but the role.
mod answers;
mod computers;
mod lanes;
mod rows;
#[cfg(test)]
mod tests;
mod works;

use abi::carrier;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_role::{
    ApprovedCommand, Call, Callers, Capability, Class, Command, Computer, Coordinator,
    Coordinators, Grants, Lane, Node, Open, Permitted, Placed, Removed, Reply, Which, Working,
};
use program::implements::Implements;
use program::tools::Tools;
use program::{Error, ExecCtx, LeftOut, MessageId, Need, Outcome, Program, QueryCtx};

/// What the role is asked, but for the features this program leaves out, and one op of its own.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(role = halo_role::Op, ends = at_once)]
    Open { name: String, cap: Class } = 0,
    #[tool_op(role = halo_role::Op, ends = at_once)]
    Claim { node: Vec<u8> } = 8,
    #[tool_op(role = halo_role::Op, ends = at_once, returns = Removed)]
    TakeOut { node: Vec<u8> } = 33,
    #[tool_op(role = halo_role::Op, ends = at_once)]
    RegisterInvited {
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    } = 35,
    #[tool_op(role = halo_role::Op, ends = at_once, returns = Removed)]
    ApproveCommand {
        node: Vec<u8>,
        program: String,
        name: String,
        command: Command,
    } = 41,
    #[tool_op(role = halo_role::Op, ends = at_once, returns = Placed)]
    Place {
        node: Vec<u8>,
        program: String,
        does: Vec<Capability>,
        callers: Callers,
    } = 45,
    #[tool_op(role = halo_role::Op, ends = at_once)]
    Permit {
        program: String,
        add: Grants,
        optional: Vec<Capability>,
    } = 48,
    /// The vote names the coordinators, which the role asks and leaves to the program how they come.
    #[tool_op(ends = at_once, description = "Name the coordinators the network's computers meet at, the whole list: each a node key and the host:port it takes halo links on over UDP. The validators' vote alone.", example = meet_at)]
    MeetAt { list: Vec<Coordinator> } = 128,
}

fn meet_at() -> Op {
    Op::MeetAt {
        list: vec![Coordinator {
            key: vec![0x21; 32],
            at: "halo.example.org:9470".into(),
        }],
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
#[ask(Yard)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Lane(Option<Lane>))]
    #[tool_query(role = halo_role::Query)]
    Lane { name: String } = 1,
    #[ask(Reply::Node(Option<Node>))]
    #[tool_query(role = halo_role::Query)]
    Node { key: Vec<u8> } = 3,
    #[ask(Reply::Coordinators(Coordinators))]
    #[tool_query(role = halo_role::Query)]
    Coordinators = 18,
    #[ask(Reply::OpensByLink(Vec<Vec<u8>>))]
    #[tool_query(role = halo_role::Query)]
    OpensByLink = 38,
    #[ask(Reply::Commands { height: u64, commands: Vec<Open<ApprovedCommand>>, next: Option<(String, String)> })]
    #[tool_query(role = halo_role::Query)]
    Commands {
        node: Vec<u8>,
        after: Option<(String, String)>,
        limit: Option<u32>,
    } = 39,
    #[ask(Reply::Slots { slots: Vec<Open<Working>>, next: Option<Vec<u8>> })]
    #[tool_query(role = halo_role::Query)]
    Slots {
        program: String,
        node: Option<Vec<u8>>,
        taking: Option<Call>,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    } = 42,
    #[ask(Reply::Permits(Vec<Option<Open<Permitted>>>))]
    #[tool_query(role = halo_role::Query)]
    Permits {
        programs: Vec<String>,
        node: Option<Vec<u8>>,
    } = 43,
    #[ask(Reply::Computers { computers: Vec<Open<Computer>>, next: Option<Vec<u8>> })]
    #[tool_query(role = halo_role::Query)]
    Computers {
        which: Which,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    } = 44,
}

pub struct Yard;

impl Program for Yard {
    const NAME: &'static str = "yard";
    const FILLS: &'static [&'static str] = &[abi::role::HALO];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [program::schema::Table] = rows::TABLES;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Yard: followed_trait));
    const LEAVES_OUT: &'static [LeftOut] = &[
        LeftOut::of::<halo_role::Contract>("giving"),
        LeftOut::of::<halo_role::Contract>("leaving"),
        LeftOut::of::<halo_role::Contract>("beside"),
        LeftOut::of::<halo_role::Contract>("lacking"),
        LeftOut::of::<halo_role::Contract>("lending"),
        LeftOut::of::<halo_role::Contract>("reaching"),
        LeftOut::of::<halo_role::Contract>("logs"),
    ];

    fn anyone() -> program::schema::Anyone {
        program::schema::Anyone {
            queries: &["Node"],
            rows: Vec::new(),
        }
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Open { name, cap } => lanes::open(ctx, name, cap),
            Op::Claim { node } => computers::claim(ctx, &node),
            Op::TakeOut { node } => computers::take_out(ctx, &node),
            Op::RegisterInvited {
                name,
                invite,
                proof,
            } => computers::register_invited(ctx, name, invite, proof),
            Op::ApproveCommand {
                node,
                program,
                name,
                command,
            } => works::approve_command(ctx, &node, program, name, command),
            Op::Place {
                node,
                program,
                does,
                callers,
            } => works::place(ctx, &node, program, does, callers),
            Op::Permit {
                program,
                add,
                optional,
            } => works::permit(ctx, program, add, optional),
            Op::MeetAt { list } => computers::meet_at(ctx, list),
        }
    }

    /// Identity may have no account for a computer's key, and the computer is listed or gone all the same.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        works::renamed(ctx, from, to)
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        use carrier::halo::Act;
        match act {
            carrier::Act::Halo(Act::Register { owner }) => computers::register(ctx, owner),
            carrier::Act::Halo(Act::Unplace { id }) => works::stops(ctx, id),
            carrier::Act::Halo(Act::Describe { accepts }) => computers::describe(ctx, accepts),
            carrier::Act::Halo(Act::Unrunnable { id, code, .. }) => works::cannot(ctx, id, code),
            carrier::Act::Halo(Act::Runs(runs)) => computers::runs(ctx, runs),
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn carrier_access(_: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Halo(_) => Ok(Vec::new()),
            other => Err(program::carrier_unasked(other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        match read {
            carrier::Read::Halo(read) => Ok(carrier::Answer::Halo(answers::a_halo(ctx, read)?)),
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        answers::whoever_asks(ctx, query)
    }
}

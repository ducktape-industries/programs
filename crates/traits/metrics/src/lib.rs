//! The `metrics` trait: how the figures a program tells of itself went over time, as whoever reads and
//! keeps them says it. Which figures those are, each program says by the trait `figures`.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;
use program::{Error, ExecCtx, ProgramId, QueryCtx};

program::within!("metrics");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The shortest step a line is told in, in milliseconds.
pub const SHORTEST_STEP: u64 = 5 * 60_000;

/// One thing a figure counts: the program that tells the figure, its own word for it, and the thing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Series {
    pub program: ProgramId,
    pub figure: String,
    pub thing: String,
}

/// Nothing is done here: a figure is read and kept without being asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How each of `series` went between two times, in milliseconds: its value in each `step`, oldest
    /// first, and none where nothing was read, which is no zero. Refused `not_found` where a figure is
    /// not known here, such as one nothing was read of yet.
    #[ask(Reply::Lines(Vec<Vec<Option<u64>>>))]
    Lines {
        series: Vec<Series>,
        from: u64,
        to: u64,
        step: u64,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    /// A line for each of the series asked for, in their order.
    Lines(Vec<Vec<Option<u64>>>) = 0,
}

pub trait Metrics {
    fn lines(
        ctx: &QueryCtx,
        series: Vec<Series>,
        from: u64,
        to: u64,
        step: u64,
    ) -> Result<Vec<Vec<Option<u64>>>, Error>;
}

pub fn take<P: Metrics>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<P: Metrics>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Lines {
            series,
            from,
            to,
            step,
        } => P::lines(ctx, series, from, to, step).map(Reply::Lines),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

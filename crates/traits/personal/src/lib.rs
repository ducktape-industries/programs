//! The `personal` trait: what a program implements so one account may keep its resources for itself
//! alone. The program that fills the `hierarchy` role asks whether a resource is one account's
//! before it is kept, and tells whom it is kept for since. `keeping` is what such a program keeps of
//! that, and whom it then lets read and change each resource.
pub mod keeping;

pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask_of, call_of};
use program::{Error, ExecCtx, ProgramId, QueryCtx, unauthorized};

program::within!("personal", of_an_address);

/// The role whose program alone asks and tells.
pub const ASKED_BY: &str = hierarchy_trait::NAME;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// From now on the resource is kept for this account alone, or for none.
    Kept {
        resource: String,
        owner: Option<AccountNumber>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether the account made the resource, holds it itself and nobody else has changed it.
    Alone {
        resource: String,
        account: AccountNumber,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Alone(bool) = 0,
}

/// `resource` is the rest of a resource's address, after its program.
pub trait Personal {
    fn is_alone(ctx: &QueryCtx, resource: &str, account: AccountNumber) -> Result<bool, Error>;

    fn kept(ctx: &ExecCtx, resource: &str, owner: Option<AccountNumber>) -> Result<(), Error>;
}

pub fn take<P: Personal>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    by_the_hierarchy(ctx)?;
    let Op::Kept { resource, owner } = op;
    P::kept(ctx, &resource, owner)
}

pub fn answer<P: Personal>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    by_the_hierarchy(ctx)?;
    let Query::Alone { resource, account } = query;
    P::is_alone(ctx, &resource, account).map(Reply::Alone)
}

pub fn is_by_the_hierarchy(ctx: &QueryCtx) -> Result<bool, Error> {
    match hierarchy_trait::seated(ctx) {
        Some(seat) => ctx.sent_by_program(&seat),
        None => Ok(false),
    }
}

pub fn by_the_hierarchy(ctx: &QueryCtx) -> Result<(), Error> {
    match is_by_the_hierarchy(ctx)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only the {ASKED_BY} role asks and tells {} whom its resources are kept for",
            ctx.env().program
        ))),
    }
}

pub fn is_alone(
    ctx: &QueryCtx,
    program: &ProgramId,
    resource: String,
    account: AccountNumber,
) -> Result<bool, Error> {
    let query = Query::Alone { resource, account };
    let Reply::Alone(is_alone) = ask_of::<Op>(ctx, program.clone(), &query)?;
    Ok(is_alone)
}

pub fn kept(ctx: &ExecCtx, program: ProgramId, resource: String, owner: Option<AccountNumber>) {
    call_of(ctx, program, &Op::Kept { resource, owner });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

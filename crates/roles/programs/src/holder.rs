//! Who holds a name, and so changes what runs under it, and whom to ask for it.
use core::fmt;

use ::program::{AccountNumber, Error, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::AsksAccount as _;
use ownership_role::{GroupId, Party, acts_for};

/// Who holds a name: who, beside the vote, changes what runs under it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Holder {
    Vote,
    Account(AccountNumber),
    /// Several accounts, any of which acts as the holder.
    Accounts(Vec<AccountNumber>),
    /// An ownership group, any account of which acts as the holder.
    Group(GroupId),
    /// The first account this key joins, which may be made later than the name is given and stays its
    /// holder once the key leaves it.
    Key(Vec<u8>),
}

impl fmt::Display for Holder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vote => f.write_str("the validators' vote"),
            Self::Account(account) => f.write_str(&one_of(&[*account])),
            Self::Accounts(accounts) => f.write_str(&one_of(accounts)),
            Self::Group(group) => write!(f, "an account ownership group {group} lists"),
            Self::Key(_) => f.write_str("the first account its holder's key makes or joins"),
        }
    }
}

pub fn holds(ctx: &QueryCtx, holder: &Holder, account: AccountNumber) -> Result<bool, Error> {
    match holder {
        Holder::Vote => Ok(false),
        Holder::Account(held) => Ok(*held == account),
        Holder::Accounts(held) => Ok(held.contains(&account)),
        Holder::Group(group) => acts_for(ctx, &Party::Group(*group), account),
        Holder::Key(_) => Ok(false),
    }
}

pub fn one_of(accounts: &[AccountNumber]) -> String {
    match accounts {
        [account] => format!("account {account}"),
        accounts => {
            let listed: Vec<String> = accounts.iter().map(u64::to_string).collect();
            format!("one of the accounts {}", listed.join(", "))
        }
    }
}

pub fn asked_of_accounts(ctx: &QueryCtx, accounts: &[AccountNumber]) -> String {
    let mut signers = Vec::new();
    let mut nobody = Vec::new();
    for account in accounts {
        match ctx.why_nobody_signs(*account) {
            Ok(Some(why)) => nobody.push(why),
            _ => signers.push(*account),
        }
    }
    match signers.is_empty() {
        true => nobody.join(". "),
        false => ctx.env().ask_to_sign(&one_of(&signers), "this op"),
    }
}

/// For what the validators' vote does too. The accounts' own ask comes last wherever one of them
/// signs, since the last is the one its reader sends on.
pub fn asked_of_accounts_or_the_vote(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    by_vote: &str,
) -> String {
    let asked = asked_of_accounts(ctx, accounts);
    let nobody_signs =
        |account: &AccountNumber| matches!(ctx.why_nobody_signs(*account), Ok(Some(_)));
    match accounts.iter().all(nobody_signs) {
        true => format!("{asked}. {by_vote}"),
        false => format!("{by_vote}. {asked}"),
    }
}

pub fn asked_of_the_holder(ctx: &QueryCtx, holder: &Holder) -> String {
    match holder {
        Holder::Account(account) => asked_of_accounts(ctx, &[*account]),
        Holder::Accounts(accounts) => asked_of_accounts(ctx, accounts),
        Holder::Group(_) => ctx.env().ask_to_sign(&holder.to_string(), "this op"),
        Holder::Key(_) => format!("{holder} is not there yet, so nobody signs for it"),
        Holder::Vote => ctx.env().ask_the_voters("this op as their vote"),
    }
}

pub(crate) fn who_may(ctx: &QueryCtx, name: &str, holder: Option<&Holder>, what: &str) -> String {
    let env = ctx.env();
    let program = &env.program;
    let by_vote = env.ask_the_vote();
    match holder {
        None => format!(
            "only an account that holds the name {name} or the validators' vote {what}, and {program} sees nobody who holds it: Roster of the programs role lists the names that run, and a new name is held by the account that sets it first. {by_vote}"
        ),
        Some(Holder::Vote) => {
            format!("only the validators' vote, which holds the name {name}, {what}. {by_vote}")
        }
        Some(key @ Holder::Key(_)) => format!(
            "only the validators' vote {what} for now: the name {name} is for {key}, and there is none yet. {by_vote}"
        ),
        Some(held) => {
            let asks = match held {
                Holder::Account(account) => {
                    asked_of_accounts_or_the_vote(ctx, &[*account], &by_vote)
                }
                Holder::Accounts(accounts) => {
                    asked_of_accounts_or_the_vote(ctx, accounts, &by_vote)
                }
                held => format!("{by_vote}. {}", asked_of_the_holder(ctx, held)),
            };
            format!(
                "only {held}, which holds the name {name}, or the validators' vote {what}. {asks}"
            )
        }
    }
}

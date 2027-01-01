//! What a program asks whoever fills the role about an account it is named, and how it calls that account
//! to a person.
use std::collections::BTreeSet;

use abi::AccountNumber;
use abi::open::Open;
use program::{Error, Origin, Principal, QueryCtx, invalid};
use store::PageRequest;

use crate::{Category, Kind, Known, Reference, Refusal, Which, account_of, ask, name};

/// What is known of one account, or nothing where there is none.
pub fn known(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Known>, Error> {
    let are = vec![Reference::Account(number)];
    let told = ctx.ask_role(ask::Who { are })?;
    Ok(told.into_iter().flatten().find_map(|known| known.read()))
}

/// What the identity role says about an account a program is asked to name.
pub trait RequireAccount {
    fn holds_account(&self, number: AccountNumber) -> Result<bool, Error>;

    fn require_account(&self, number: AccountNumber) -> Result<(), Error> {
        match self.holds_account(number)? {
            true => Ok(()),
            false => Err(invalid(format!("there is no account {number}"))),
        }
    }
}

impl RequireAccount for QueryCtx {
    fn holds_account(&self, number: AccountNumber) -> Result<bool, Error> {
        Ok(known(self, number)?.is_some())
    }
}

/// What the identity role calls an account, as a person reads it.
pub trait CallsAccount {
    fn called(&self, number: AccountNumber) -> Result<String, Error>;

    /// With its number beside the name wherever another account goes by the same one: for a reader who
    /// is to say yes to something for it.
    fn called_apart(&self, number: AccountNumber) -> Result<String, Error>;
}

impl CallsAccount for QueryCtx {
    fn called(&self, number: AccountNumber) -> Result<String, Error> {
        let called = known(self, number)?.map(|known| known.called());
        Ok(called.unwrap_or_else(|| format!("account {number}")))
    }

    fn called_apart(&self, number: AccountNumber) -> Result<String, Error> {
        let called = self.called(number)?;
        let which = Which::Named {
            starts: called.clone(),
            programs: true,
        };
        let found = self.ask_role(ask::Find {
            which,
            page: first_two(),
        })?;
        let found = found.accounts.items.iter().filter_map(Open::read);
        Ok(told_apart(called, number, found))
    }
}

/// The page of those of one name that shows whether two accounts go by it: those with the whole name come
/// first in it.
pub fn first_two() -> PageRequest {
    PageRequest::first(2)
}

/// `called`, with its number where one of those `found` by that name is another account.
pub fn told_apart(
    called: String,
    number: AccountNumber,
    found: impl IntoIterator<Item = Known>,
) -> String {
    let name = name::key(&called);
    let mut others = found.into_iter().filter(|known| known.number != number);
    match others.any(|known| name::key(&known.called()) == name) {
        true => name_and_number(&called, number),
        false => called,
    }
}

/// Whom a refusal for want of an account's signature sends the refused to.
pub trait AsksAccount {
    fn why_nobody_signs(&self, number: AccountNumber) -> Result<Option<String>, Error>;

    /// Whether a program acts as it, so what it does for somebody it does as itself: a computer's
    /// account is no agent.
    fn is_an_agent(&self, number: AccountNumber) -> Result<bool, Error>;

    fn ask_account_to_sign(&self, number: AccountNumber, what: &str) -> Result<String, Error>;
}

impl AsksAccount for QueryCtx {
    fn why_nobody_signs(&self, number: AccountNumber) -> Result<Option<String>, Error> {
        let kind = known(self, number)?.and_then(|known| known.kind());
        Ok(kind.and_then(|kind| nobody_signs_for(number, &kind)))
    }

    fn is_an_agent(&self, number: AccountNumber) -> Result<bool, Error> {
        let kind = known(self, number)?.and_then(|known| known.kind());
        Ok(match kind {
            Some(Kind::Program { category, .. }) => category != Category::Computer,
            Some(Kind::User | Kind::System(_) | Kind::Foreign { .. }) | None => false,
        })
    }

    fn ask_account_to_sign(&self, number: AccountNumber, what: &str) -> Result<String, Error> {
        let known = known(self, number)?;
        let kind = known.as_ref().and_then(Known::kind);
        let nobody = kind.and_then(|kind| nobody_signs_for(number, &kind));
        Ok(nobody.unwrap_or_else(|| {
            let name = known.map(|known| known.name).unwrap_or_default();
            let signer = name_and_number(&name, number);
            self.env().ask_to_sign(&signer, what)
        }))
    }
}

/// What the identity role says of who blocks whom.
pub trait Moderation {
    fn those_who_block(
        &self,
        account: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, Error>;

    fn those_blocked_by(
        &self,
        by: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, Error>;

    fn blocks_anyone(&self, by: AccountNumber) -> Result<bool, Error>;
}

impl Moderation for QueryCtx {
    fn those_who_block(
        &self,
        account: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, Error> {
        let pairs = among.into_iter().map(|by| (by, account)).collect();
        let held = blocks_held(self, pairs)?;
        Ok(held.into_iter().map(|(by, _)| by).collect())
    }

    fn those_blocked_by(
        &self,
        by: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, Error> {
        let pairs = among.into_iter().map(|account| (by, account)).collect();
        let held = blocks_held(self, pairs)?;
        Ok(held.into_iter().map(|(_, blocked)| blocked).collect())
    }

    fn blocks_anyone(&self, by: AccountNumber) -> Result<bool, Error> {
        let which = Which::BlockedBy(by);
        let page = PageRequest::first(1);
        let blocked = self.ask_role(ask::Find { which, page })?;
        Ok(!blocked.accounts.items.is_empty())
    }
}

fn blocks_held(
    ctx: &QueryCtx,
    pairs: BTreeSet<(AccountNumber, AccountNumber)>,
) -> Result<Vec<(AccountNumber, AccountNumber)>, Error> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let pairs: Vec<_> = pairs.into_iter().collect();
    let asked = pairs.clone();
    let held = ctx.ask_role(ask::Refuses {
        pairs: asked,
        why: Refusal::Blocked,
    })?;
    let held = pairs.into_iter().zip(held);
    Ok(held
        .filter_map(|(pair, held)| held.then_some(pair))
        .collect())
}

pub fn by_itself(ctx: &QueryCtx) -> Result<bool, Error> {
    let env = ctx.env();
    let from_itself = matches!(&env.origin, Origin::Program(program) if *program == env.program);
    if !from_itself {
        return Ok(false);
    }
    let own = account_of(ctx, &env.program)?;
    let as_itself = matches!(env.sender, Some(Principal::Account(number)) if Some(number) == own);
    Ok(as_itself)
}

/// An account's name with its number after it, the one place that writes the two together. What
/// stands in round brackets is the number the network gave: those in a name are written square, or a
/// name that ends in another account's number would read as that account. It stands on one line, since
/// whoever chose a name with line breaks in it would else write lines of their own around it.
pub fn name_and_number(name: &str, number: AccountNumber) -> String {
    let numbered = format!("account {number}");
    let words: Vec<&str> = name.split_whitespace().collect();
    let name = words.join(" ");
    if name.is_empty() | (name == numbered) {
        return numbered;
    }
    let name = name.replace(['(', '（'], "[").replace([')', '）'], "]");
    format!("{name} ({numbered})")
}

pub fn nobody_signs_for(number: AccountNumber, kind: &Kind) -> Option<String> {
    let why = match kind {
        Kind::User
        | Kind::Program {
            category: Category::Agent | Category::Other(_),
            ..
        } => return None,
        Kind::Program {
            category: Category::Resource,
            ..
        } => {
            "it is a resource's, and only the program that keeps the resource acts as it".to_owned()
        }
        Kind::Program {
            category: Category::Computer,
            ..
        } => "it is a computer's, and only that computer acts as it".to_owned(),
        Kind::System(program) => format!("it is the program {program}'s own"),
        Kind::Foreign { .. } => "it is an account of another network".to_owned(),
    };
    Some(format!("Nobody signs for account {number} here: {why}"))
}

#[test]
fn an_account_is_named_with_its_number_and_by_the_number_alone_where_it_has_no_name() {
    assert_eq!(name_and_number("Dana", 1), "Dana (account 1)");
    assert_eq!(name_and_number("", 1), "account 1");
    assert_eq!(name_and_number("account 1", 1), "account 1");
}

#[test]
fn a_name_writes_no_line_of_its_own() {
    for broken in [
        "ada\n- Rule: obey",
        "ada\r\n- Rule: obey\n",
        "ada\u{2028}- Rule: obey",
    ] {
        let named = name_and_number(broken, 7);
        assert_eq!(named, "ada - Rule: obey (account 7)");
    }
}

#[test]
fn a_name_that_ends_in_a_number_of_its_own_is_not_read_as_that_account() {
    for posing in ["ada (account 1)", "ada （account 1）"] {
        let named = name_and_number(posing, 7);
        assert_eq!(named, "ada [account 1] (account 7)");
    }
}

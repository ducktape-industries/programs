//! A second program in the role `encryption`, for tests: its openers' devices agree on each key among
//! themselves, nowhere on the chain, and one of them says here that they did, so nothing is sealed to an
//! account and no device owes another anything. It shares nothing with the encryption program but the role.
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use encryption_role::{
    AccountNumber, Brought, CopyState, Key, NAME, Opener, PageRequest, Public, Query, ROLE, Reply,
    Resource, Sealed,
};
use identity_role::ReadingAccount as _;
use program::schema::Table;
use program::tools::Tools;
use program::{Error, ExecCtx, Program, ProgramId, QueryCtx, invalid, not_found, unauthorized};
use store::Map;

pub const SCHEME: &str = "agreed-1";

type Thing = (ProgramId, String, String);

const THINGS: Map<Thing, Kept> = Map::new("things/");

/// A thing: each account that opens it, with whether it was there as the newest key was agreed on.
#[derive(Clone, Debug, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Kept {
    opens: BTreeMap<AccountNumber, bool>,
    version: u32,
    is_current: bool,
    public: Vec<u8>,
    brought: Vec<Brought>,
}

/// What the role is asked, and two ops of this program's own.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(role = encryption_role::Op, ends = at_once)]
    Create {
        kind: String,
        id: String,
        openers: Vec<AccountNumber>,
    } = 0,
    #[tool_op(role = encryption_role::Op, ends = at_once)]
    Openers {
        kind: String,
        id: String,
        joined: Vec<AccountNumber>,
        left: Vec<AccountNumber>,
    } = 1,
    /// Those who open a thing agreed on its next key.
    #[tool_op(ends = at_once, description = "From one who opens the thing: its openers agreed on its next key, and public is that key's public half.", example = agreed)]
    Agreed { thing: Resource, public: Vec<u8> } = 128,
    /// One of them brings a key from before.
    #[tool_op(ends = at_once, description = "From one who opens the thing: a key its texts were under before it had one here, by the name its program gave it, sealed under the newest.", example = bring)]
    Bring {
        thing: Resource,
        name: String,
        sealed: Sealed,
    } = 129,
}

fn agreed() -> Op {
    Op::Agreed {
        thing: encryption_role::examples::mailbox(),
        public: vec![1; 32],
    }
}

fn bring() -> Op {
    Op::Bring {
        thing: encryption_role::examples::mailbox(),
        name: "key/2".to_owned(),
        sealed: Sealed {
            version: 1,
            bytes: vec![2; 48],
        },
    }
}

fn of(named: Resource) -> Thing {
    (named.program, named.kind, named.id)
}

fn own(ctx: &ExecCtx, kind: String, id: String) -> Result<Thing, Error> {
    if kind.is_empty() | id.is_empty() | id.contains('/') {
        return Err(invalid("a thing has a kind and an id with no slash in it"));
    }
    Ok((ctx.env().sending_program()?, kind, id))
}

fn there(ctx: &QueryCtx, thing: &Thing) -> Result<Kept, Error> {
    let none = || not_found("nobody made this thing here");
    THINGS.get(ctx, thing)?.ok_or_else(none)
}

fn opened(ctx: &ExecCtx, thing: &Thing) -> Result<(Kept, AccountNumber), Error> {
    let (kept, by) = (there(ctx, thing)?, ctx.sender_account()?);
    match kept.opens.contains_key(&by) {
        true => Ok((kept, by)),
        false => Err(unauthorized("only one who opens a thing says this of it")),
    }
}

fn create(ctx: &ExecCtx, thing: Thing, openers: Vec<AccountNumber>) -> Result<(), Error> {
    let version = THINGS.get(ctx, &thing)?.map_or(0, |was| was.version);
    let anew = Kept {
        version,
        opens: openers
            .into_iter()
            .map(|account| (account, false))
            .collect(),
        ..Kept::default()
    };
    THINGS.put(ctx, &thing, &anew);
    Ok(())
}

fn change(
    ctx: &ExecCtx,
    thing: Thing,
    joined: Vec<AccountNumber>,
    left: Vec<AccountNumber>,
) -> Result<(), Error> {
    if joined.iter().any(|account| left.contains(account)) {
        return Err(invalid("nobody comes and goes in one change"));
    }
    let mut kept = there(ctx, &thing)?;
    for account in left {
        let had_it = kept.opens.remove(&account).is_some();
        kept.is_current &= !had_it;
    }
    for account in joined {
        kept.opens.entry(account).or_insert(false);
    }
    THINGS.put(ctx, &thing, &kept);
    Ok(())
}

fn read(ctx: &QueryCtx, thing: &Thing) -> Result<Option<Kept>, Error> {
    let Some(kept) = THINGS.get(ctx, thing)? else {
        return Ok(None);
    };
    let is_its_program = ctx.env().sending_program().is_ok_and(|by| by == thing.0);
    let opens = |account: AccountNumber| kept.opens.contains_key(&account);
    match is_its_program || ctx.reading()?.account().is_some_and(opens) {
        true => Ok(Some(kept)),
        false => Err(unauthorized("only those who open a thing read this of it")),
    }
}

/// The program that fills the role here.
pub struct Circle;

impl Program for Circle {
    const NAME: &'static str = "circle";
    const FILLS: &'static [&'static str] = &[ROLE];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[THINGS.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Create { kind, id, openers } => create(ctx, own(ctx, kind, id)?, openers),
            Op::Openers {
                kind,
                id,
                joined,
                left,
            } => change(ctx, own(ctx, kind, id)?, joined, left),
            Op::Agreed { thing, public } => {
                let thing = of(thing);
                let (mut kept, _) = opened(ctx, &thing)?;
                kept.opens.values_mut().for_each(|has_it| *has_it = true);
                kept.version += 1;
                kept.is_current = true;
                kept.public = public;
                THINGS.put(ctx, &thing, &kept);
                Ok(())
            }
            Op::Bring {
                thing,
                name,
                sealed,
            } => {
                let thing = of(thing);
                let (mut kept, by) = opened(ctx, &thing)?;
                if name.len() > NAME {
                    return Err(invalid(format!("a name has {NAME} bytes at most")));
                }
                kept.brought.push(Brought { name, by, sealed });
                THINGS.put(ctx, &thing, &kept);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let listing = |thing: &Resource, page: PageRequest| {
            page.listing(ctx, PageRequest::scope_of(&thing.key()))
        };
        Ok(match query {
            Query::Key { thing } => {
                let thing = of(thing);
                let kept = THINGS.get(ctx, &thing)?;
                Reply::Key(kept.map(|kept| Key {
                    version: kept.version,
                    is_current: kept.is_current,
                    bound_to: thing.0,
                    public: (kept.version > 0).then(|| Public {
                        scheme: SCHEME.to_owned(),
                        key: kept.public,
                    }),
                }))
            }
            Query::Openers { thing, page } => {
                let listing = listing(&thing, page)?;
                let Some(kept) = read(ctx, &of(thing))? else {
                    return Ok(Reply::Openers(None));
                };
                let opener = |(account, has_it)| Opener {
                    account,
                    state: match has_it {
                        true => CopyState::Opens,
                        false => CopyState::NoCopy,
                    },
                };
                let openers: Vec<Opener> = kept.opens.into_iter().map(opener).collect();
                Reply::Openers(Some(listing.slice(&openers)?.into()))
            }
            Query::Brought { thing, page } => {
                let listing = listing(&thing, page)?;
                let kept = read(ctx, &of(thing))?.unwrap_or_default();
                Reply::Brought(listing.slice(&kept.brought)?.into())
            }
        })
    }
}

pub fn knows_none(ctx: &ExecCtx) {
    for (thing, _) in THINGS.all(ctx).expect("its own rows read") {
        THINGS.remove(ctx, &thing);
    }
}

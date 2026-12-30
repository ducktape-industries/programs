//! A second program in the `hierarchy` role, for tests: it puts a network's things on named shelves, a
//! thing on one at most, no shelf in another and nothing under a thing, all in order of their names. It
//! shares nothing with the Workspace but the trait, so what a program whose things are arranged, or kept
//! for one account, does beside it, it does beside any program that fills the role.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use hierarchy_trait::{
    Child, Fate, Folder, Hierarchy, Leaving, Level, Listed, Made, PageRequest, PageResponse, Place,
    Sends, Sits, Stands, Step, Which,
};
use identity_role::ReadingAccount as _;
use program::{Error, ExecCtx, Program, QueryCtx, invalid, not_found, stale, unauthorized};
use store::Item;

const SHELVES: Item<Vec<Shelf>> = Item::new("shelves");
const THINGS: Item<Vec<Thing>> = Item::new("things");

#[derive(Clone, BorshSerialize, BorshDeserialize)]
struct Shelf {
    number: u64,
    name: String,
    description: String,
    owner: Option<AccountNumber>,
}

#[derive(Clone, BorshSerialize, BorshDeserialize)]
struct Thing {
    address: String,
    members: Vec<AccountNumber>,
    shelf: Option<u64>,
    is_gone: bool,
}

pub struct Shelves;

/// The one op of its own: it takes a shelf down, and what stood on it stands on none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TakesDown(pub u64);

impl Program for Shelves {
    const NAME: &'static str = "shelves";
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Shelves: hierarchy_trait));
    type Op = TakesDown;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, TakesDown(number): TakesDown) -> Result<(), Error> {
        let by = ctx.sender_account()?;
        may_change(by, shelf(ctx, number)?.owner)?;
        for thing in things(ctx)? {
            if thing.shelf == Some(number) {
                puts(ctx, &thing.address, None)?;
            }
        }
        let mut shelves = shelves(ctx)?;
        shelves.retain(|shelf| shelf.number != number);
        SHELVES.put(ctx, &shelves);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn shelves(ctx: &QueryCtx) -> Result<Vec<Shelf>, Error> {
    Ok(SHELVES.get(ctx)?.unwrap_or_default())
}

fn things(ctx: &QueryCtx) -> Result<Vec<Thing>, Error> {
    Ok(THINGS.get(ctx)?.unwrap_or_default())
}

fn shelf(ctx: &QueryCtx, number: u64) -> Result<Shelf, Error> {
    let found = shelves(ctx)?
        .into_iter()
        .find(|shelf| shelf.number == number);
    found.ok_or_else(|| not_found(format!("there is no shelf {number}")))
}

fn owner_of(ctx: &QueryCtx, number: Option<u64>) -> Result<Option<AccountNumber>, Error> {
    match number {
        Some(number) => Ok(shelf(ctx, number)?.owner),
        None => Ok(None),
    }
}

fn is_of(address: &str, whole: &str) -> bool {
    let beneath = address.strip_prefix(whole);
    beneath.is_some_and(|beneath| beneath.is_empty() || beneath.starts_with('/'))
}

fn of_the_teller(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let teller = ctx.env().sending_program()?;
    match ducklink::program_of(address) == Some(teller) {
        true => Ok(()),
        false => Err(unauthorized(format!("{address} is another program's"))),
    }
}

fn may_change(by: AccountNumber, owner: Option<AccountNumber>) -> Result<(), Error> {
    match owner.is_none_or(|owner| owner == by) {
        true => Ok(()),
        false => Err(unauthorized("the shelf is another account's alone")),
    }
}

/// The program a thing is of, and the rest of its address.
fn parted(address: &str) -> Result<(String, String), Error> {
    let program = ducklink::program_of(address);
    let parted = program.and_then(|program| {
        let whole = ducklink::path(&program, &[])?;
        let rest = address.strip_prefix(&whole)?.strip_prefix('/')?.to_owned();
        Some((program, rest))
    });
    parted.ok_or_else(|| invalid(format!("{address} names nothing of a program")))
}

fn puts(ctx: &ExecCtx, address: &str, on: Option<u64>) -> Result<(), Error> {
    let mut things = things(ctx)?;
    let thing = things.iter_mut().find(|thing| thing.address == address);
    let thing = thing.ok_or_else(|| not_found(format!("nobody told of {address}")))?;
    let was = std::mem::replace(&mut thing.shelf, on);
    THINGS.put(ctx, &things);
    let owner = owner_of(ctx, on)?;
    if owner_of(ctx, was)? != owner {
        let (program, rest) = parted(address)?;
        personal_trait::kept(ctx, program, rest, owner);
    }
    Ok(())
}

/// The shelf that what it is made under stands on, which its maker may put things on.
fn beside(ctx: &ExecCtx, made: &Made) -> Result<Option<u64>, Error> {
    let Some(under) = &made.under else {
        return Ok(None);
    };
    let above = things(ctx)?
        .into_iter()
        .find(|thing| is_of(under, &thing.address));
    let on = above.and_then(|above| above.shelf);
    let owner = owner_of(ctx, on)?;
    match made.by {
        Some(by) => may_change(by, owner).map(|()| on),
        None => Ok(on.filter(|_| owner.is_none())),
    }
}

fn set_gone(ctx: &ExecCtx, address: &str, is_gone: bool) -> Result<(), Error> {
    of_the_teller(ctx, address)?;
    let mut things = things(ctx)?;
    for thing in things.iter_mut() {
        if is_of(&thing.address, address) {
            thing.is_gone = is_gone;
        }
    }
    THINGS.put(ctx, &things);
    Ok(())
}

fn step(shelf: Shelf) -> Step {
    Step::Folder {
        folder: shelf.number,
        position: shelf.name.clone().into_bytes(),
        name: shelf.name,
    }
}

impl Hierarchy for Shelves {
    fn made(ctx: &ExecCtx, made: Vec<Made>) -> Result<(), Error> {
        for made in made {
            of_the_teller(ctx, &made.address)?;
            let mut things = things(ctx)?;
            let known = things
                .iter_mut()
                .find(|thing| thing.address == made.address);
            if let Some(known) = known {
                known.members = made.members;
                known.is_gone = false;
                THINGS.put(ctx, &things);
                continue;
            }
            let on = beside(ctx, &made)?;
            things.push(Thing {
                address: made.address.clone(),
                members: made.members,
                shelf: None,
                is_gone: false,
            });
            THINGS.put(ctx, &things);
            puts(ctx, &made.address, on)?;
        }
        Ok(())
    }

    fn ended(ctx: &ExecCtx, addresses: Vec<String>) -> Result<(), Error> {
        let mut ended = addresses.iter();
        ended.try_for_each(|address| set_gone(ctx, address, true))
    }

    fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) -> Result<(), Error> {
        let mut things = things(ctx)?;
        for (from, to) in moves {
            of_the_teller(ctx, &from)?;
            of_the_teller(ctx, &to)?;
            for thing in things
                .iter_mut()
                .filter(|thing| is_of(&thing.address, &from))
            {
                thing.address.replace_range(..from.len(), &to);
            }
        }
        THINGS.put(ctx, &things);
        Ok(())
    }

    fn told_all(_: &ExecCtx) -> Result<(), Error> {
        Ok(())
    }

    fn brought_back(ctx: &ExecCtx, address: String) -> Result<(), Error> {
        set_gone(ctx, &address, false)
    }

    fn file(ctx: &ExecCtx, child: Child, place: Place, shown: bool) -> Result<(), Error> {
        let by = ctx.sender_account()?;
        let Child::Resource(address) = child else {
            return Err(invalid("a shelf stands in no other"));
        };
        let on = match place {
            Place::Folders(names) => {
                let name = names.join(" / ");
                let named = shelves(ctx)?.into_iter().find(|shelf| shelf.name == name);
                Some(match named {
                    Some(shelf) => shelf.number,
                    None => stands_up(ctx, name, String::new(), None)?,
                })
            }
            Place::Under {
                above: Some(Child::Folder(number)),
                ..
            } => Some(number),
            Place::Under { .. } => return Err(invalid("a thing stands on a shelf or on none")),
            Place::Out => None,
        };
        let thing = things(ctx)?
            .into_iter()
            .find(|thing| thing.address == address);
        let was = owner_of(ctx, thing.and_then(|thing| thing.shelf))?;
        let will = owner_of(ctx, on)?;
        may_change(by, was)?;
        may_change(by, will)?;
        let is_shown_unasked = was.is_some() && will.is_none() && !shown;
        if is_shown_unasked {
            return Err(stale(format!("everyone would read {address} there")));
        }
        if let Some(owner) = will.filter(|_| was.is_none()) {
            let (program, rest) = parted(&address)?;
            if !personal_trait::is_alone(ctx, &program, rest, owner)? {
                return Err(unauthorized(format!("{address} is not yours alone")));
            }
        }
        puts(ctx, &address, on)
    }

    fn word(
        ctx: &ExecCtx,
        folder: Which,
        name: Option<String>,
        description: Option<String>,
    ) -> Result<(), Error> {
        let by = ctx.sender_account()?;
        let number = match folder {
            Which::New {
                within: Some(_), ..
            } => return Err(invalid("a shelf stands in no other")),
            Which::New { within: None, kept } => {
                let name = name.ok_or_else(|| invalid("a new shelf has a name"))?;
                let owner = kept.then_some(by);
                return stands_up(ctx, name, description.unwrap_or_default(), owner).map(drop);
            }
            Which::Folder(number) => number,
        };
        let mut worded = shelf(ctx, number)?;
        may_change(by, worded.owner)?;
        if let Some(name) = name {
            worded.name = name;
        }
        if let Some(description) = description {
            worded.description = description;
        }
        let mut shelves = shelves(ctx)?;
        shelves.retain(|shelf| shelf.number != number);
        shelves.push(worded);
        SHELVES.put(ctx, &shelves);
        Ok(())
    }

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error> {
        let things = things(ctx)?;
        let kept = addresses.iter().map(|address| {
            let thing = things.iter().find(|thing| is_of(address, &thing.address));
            owner_of(ctx, thing.and_then(|thing| thing.shelf))
        });
        kept.collect()
    }

    fn located(ctx: &QueryCtx, children: Vec<Child>) -> Result<Vec<Stands>, Error> {
        let reading = ctx.reading()?;
        let mut shelves = shelves(ctx)?;
        shelves.retain(|shelf| reading.sees(shelf.owner));
        let things = things(ctx)?;
        let numbered = |number: u64| shelves.iter().find(|shelf| shelf.number == number).cloned();
        let stands = children.into_iter().map(|child| {
            let address = match child {
                Child::Folder(number) => {
                    return numbered(number).map_or(Stands::Nowhere, |shelf| {
                        Stands::At(Sits {
                            within: Vec::new(),
                            position: shelf.name.into_bytes(),
                        })
                    });
                }
                Child::Resource(address) => address,
            };
            let mut there = things.iter().filter(|thing| !thing.is_gone);
            let Some(thing) = there.find(|thing| thing.address == address) else {
                return Stands::Nowhere;
            };
            match thing.shelf {
                None if thing.members.is_empty() => Stands::Loose,
                None => Stands::Nowhere,
                Some(number) => numbered(number).map_or(Stands::Nowhere, |shelf| {
                    Stands::At(Sits {
                        within: vec![step(shelf)],
                        position: address.into_bytes(),
                    })
                }),
            }
        });
        Ok(stands.collect())
    }

    fn beneath(
        ctx: &QueryCtx,
        levels: Vec<Level>,
        page: PageRequest,
    ) -> Result<Vec<PageResponse<Listed>>, Error> {
        let reading = ctx.reading()?;
        let mut shelves = shelves(ctx)?;
        shelves.retain(|shelf| reading.sees(shelf.owner));
        shelves.sort_by(|one, other| one.name.cmp(&other.name));
        let mut things = things(ctx)?;
        things.retain(|thing| !thing.is_gone);
        things.sort_by(|one, other| one.address.cmp(&other.address));
        let those = |listed: &dyn Fn(&Thing) -> bool| {
            let listed = things.iter().filter(|thing| listed(thing));
            listed
                .map(|thing| Listed::Resource(thing.address.clone()))
                .collect::<Vec<_>>()
        };
        let listed = levels.into_iter().map(|level| {
            let scope = PageRequest::scope_of(&level);
            let listed = match level {
                Level::Top => shelves.iter().cloned().map(folder).collect(),
                Level::Under(Child::Resource(_)) => Vec::new(),
                Level::Under(Child::Folder(number)) => {
                    let is_seen = shelves.iter().any(|shelf| shelf.number == number);
                    those(&|thing| is_seen && thing.shelf == Some(number))
                }
                Level::Loose(program) => those(&|thing| {
                    let is_loose = thing.shelf.is_none() && thing.members.is_empty();
                    is_loose && ducklink::program_of(&thing.address).as_ref() == Some(&program)
                }),
                Level::Few(account) => {
                    let is_asker = reading.sees(Some(account));
                    those(&|thing| is_asker && thing.members.contains(&account))
                }
            };
            page.listing(ctx, scope)?.slice(&listed)
        });
        listed.collect()
    }

    fn emptying(
        ctx: &QueryCtx,
        folder: u64,
        by: AccountNumber,
        page: PageRequest,
    ) -> Result<PageResponse<Leaving>, Error> {
        may_change(by, shelf(ctx, folder)?.owner)?;
        let on_it = things(ctx)?
            .into_iter()
            .filter(|thing| thing.shelf == Some(folder));
        let mut leaving: Vec<Leaving> = on_it
            .map(|thing| Leaving {
                child: Child::Resource(thing.address),
                fate: Fate::Stays,
                with_all: None,
                alone: Some(Vec::new()),
            })
            .collect();
        let takes_down = Sends {
            program: ctx.env().program.clone(),
            payload: abi::encode(&TakesDown(folder)),
        };
        leaving.push(Leaving {
            child: Child::Folder(folder),
            fate: Fate::Gone,
            with_all: Some(vec![takes_down.clone()]),
            alone: Some(vec![takes_down]),
        });
        page.listing(ctx, PageRequest::scope_of(&folder))?
            .slice(&leaving)
    }
}

fn stands_up(
    ctx: &ExecCtx,
    name: String,
    description: String,
    owner: Option<AccountNumber>,
) -> Result<u64, Error> {
    let mut shelves = shelves(ctx)?;
    let number = shelves.iter().map(|shelf| shelf.number).max().unwrap_or(0) + 1;
    shelves.push(Shelf {
        number,
        name,
        description,
        owner,
    });
    SHELVES.put(ctx, &shelves);
    Ok(number)
}

fn folder(shelf: Shelf) -> Listed {
    Listed::Folder(Folder {
        folder: shelf.number,
        name: shelf.name,
        description: shelf.description,
        kept: shelf.owner.is_some(),
    })
}

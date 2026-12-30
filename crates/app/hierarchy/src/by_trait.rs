//! What the workspace does for the other programs of its network through the `hierarchy` trait: it
//! takes what each says of its own resources and answers whom one is kept for; and for the screens that
//! show resources: where each sits, what sits under it, and filing one.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx};
use hierarchy_trait::{Made, PageRequest, PageRows, Place, Sits, Step};

use crate::keep::{self, told_by_trait};
use crate::names::{Kept, shown};
use crate::program::Hierarchy;
use crate::rules::{self, Above};
use crate::{Child, Filing, Op, Parent, Placed, Registration, Spot};

/// The ops that register these, in their order. Those that follow one another go in one, so their
/// program is asked once how all of them stand.
fn registering(made: Vec<Made>) -> Vec<Op> {
    let mut ops = Vec::new();
    for made in made {
        let Made {
            address,
            members,
            under,
            by,
        } = made;
        let under = under.map(Parent::Entry);
        if let Some(by) = by.filter(|_| members.is_empty()) {
            ops.push(Op::RegisterMade {
                address,
                by,
                parent: under.unwrap_or(Parent::Top),
            });
            continue;
        }
        let registration = Registration {
            address,
            members,
            under,
        };
        match ops.last_mut() {
            Some(Op::Register { resources }) => resources.push(registration),
            _ => ops.push(Op::Register {
                resources: vec![registration],
            }),
        }
    }
    ops
}

fn file_in(ctx: &ExecCtx, address: String, folders: Vec<String>) -> Result<(), Error> {
    for filed in Kept::of(ctx).asked(std::slice::from_ref(&address))? {
        let owner = keep::kept(ctx, &Child::Entry(filed.clone()))?;
        let Some(owner) = owner else { continue };
        if rules::keeper_along(ctx, owner, &folders)? != Some(owner) {
            return Err(keep::everyone_would_read(ctx, &filed)?);
        }
    }
    Hierarchy::execute(ctx, Op::FileByPath { address, folders })
}

fn spot(spot: hierarchy_trait::Spot) -> Spot {
    use hierarchy_trait::Spot as Asked;
    match spot {
        Asked::Last => Spot::Last,
        Asked::Before(sibling) => Spot::Before(Child::Entry(sibling)),
        Asked::After(sibling) => Spot::After(Child::Entry(sibling)),
    }
}

fn step(ctx: &QueryCtx, above: Above) -> Result<Step, Error> {
    Ok(match above {
        Above::Folder(folder) => Step::Folder {
            folder: folder.id,
            name: folder.name,
            position: folder.position,
        },
        Above::Entry(address) => Step::Resource(shown(ctx, address)?),
    })
}

fn sits(ctx: &QueryCtx, filed: &str) -> Result<Option<Sits>, Error> {
    let Some((within, position)) = rules::located(ctx, filed)? else {
        return Ok(None);
    };
    let within = within.into_iter().map(|above| step(ctx, above));
    Ok(Some(Sits {
        within: within.collect::<Result<_, _>>()?,
        position,
    }))
}

fn filing(address: String, place: Place) -> Op {
    match place {
        Place::Folders(folders) => Op::FileByPath { address, folders },
        Place::Under {
            address: above,
            spot: at,
        } => Op::FileKept {
            filings: vec![Filing {
                address,
                parent: Parent::Entry(above),
                spot: spot(at),
            }],
        },
        Place::Out => Op::UnfileKept {
            addresses: vec![address],
        },
    }
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use hierarchy_trait::Op as Asked;
    Some(match Called::opened::<Asked, Asked>(op)? {
        Asked::File { address, place } => crate::describe(&filing(address, place)),
        asked => describe::of(&asked),
    })
}

impl hierarchy_trait::Hierarchy for Hierarchy {
    fn made(ctx: &ExecCtx, made: Vec<Made>) -> Result<(), Error> {
        told_by_trait(ctx)?;
        let mut ops = registering(made).into_iter();
        ops.try_for_each(|op| Hierarchy::execute(ctx, op))
    }

    fn ended(ctx: &ExecCtx, addresses: Vec<String>) -> Result<(), Error> {
        told_by_trait(ctx)?;
        Hierarchy::execute(ctx, Op::End { addresses })
    }

    fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) -> Result<(), Error> {
        told_by_trait(ctx)?;
        Hierarchy::execute(ctx, Op::Moved { moves })
    }

    fn told_all(ctx: &ExecCtx) -> Result<(), Error> {
        told_by_trait(ctx)?;
        Hierarchy::execute(ctx, Op::RegistersAll)
    }

    fn brought_back(ctx: &ExecCtx, address: String) -> Result<(), Error> {
        told_by_trait(ctx)?;
        Hierarchy::execute(ctx, Op::BringBack { address })
    }

    fn file(ctx: &ExecCtx, address: String, place: Place) -> Result<(), Error> {
        match place {
            Place::Folders(folders) => file_in(ctx, address, folders),
            place => Hierarchy::execute(ctx, filing(address, place)),
        }
    }

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error> {
        let stored = Kept::of(ctx).asked(&addresses)?;
        let kept = stored
            .into_iter()
            .map(|address| keep::kept(ctx, &Child::Entry(address)));
        kept.collect()
    }

    fn located(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<Sits>>, Error> {
        let stored = Kept::of(ctx).asked(&addresses)?;
        stored.iter().map(|filed| sits(ctx, filed)).collect()
    }

    fn holds(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<bool>, Error> {
        let holding = rules::holding(ctx, &Kept::of(ctx).asked(&addresses)?)?;
        Ok(holding.into_iter().map(|(_, holds)| holds).collect())
    }

    fn beneath(
        ctx: &QueryCtx,
        address: String,
        page: PageRequest,
    ) -> Result<PageRows<String>, Error> {
        let under = Kept::of(ctx).parent(Parent::Entry(address))?;
        let level = rules::level(ctx, &under, &page)?;
        let entries = level.items.into_iter().filter_map(|placed| match placed {
            Placed::Entry(entry) => Some(shown(ctx, entry.address)),
            Placed::Folder(_) => None,
        });
        Ok(PageRows {
            items: entries.collect::<Result<_, _>>()?,
            next: level.next,
        })
    }
}

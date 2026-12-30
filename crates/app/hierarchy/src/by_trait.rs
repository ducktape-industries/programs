//! What the workspace does for the other programs of its network through the `hierarchy` trait: it
//! takes what each says of its own resources and answers whom one is kept for; and for the screens that
//! show the tree: where each thing stands, what each level lists, filing one, and a folder made, worded
//! and emptied.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx, invalid};
use hierarchy_trait::{
    Child as Asked, Leaving, Level, Listed, Made, PageRequest, PageResponse, Place, Sits, Stands,
    Step, Which,
};

use crate::emptying::emptying;
use crate::keep::{self, told_by_trait};
use crate::names::{Kept, shown};
use crate::program::Hierarchy;
use crate::registered::{are_ungrouped, personal, ungrouped};
use crate::rules::{self, Above};
use crate::state::KEPT_FOLDERS;
use crate::{Child, Filing, FolderId, Op, Parent, Placed, Registration, Spot};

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

/// Refused where others would read by it what `address` is kept from them as.
fn stays_unread(ctx: &ExecCtx, address: &str, folders: &[String]) -> Result<(), Error> {
    for filed in Kept::of(ctx).asked(&[address.to_owned()])? {
        let owner = keep::kept(ctx, &Child::Entry(filed.clone()))?;
        let Some(owner) = owner else { continue };
        if rules::keeper_along(ctx, owner, folders)? != Some(owner) {
            return Err(keep::everyone_would_read(ctx, &filed)?);
        }
    }
    Ok(())
}

fn child(child: Asked) -> Child {
    match child {
        Asked::Folder(folder) => Child::Folder(folder),
        Asked::Resource(address) => Child::Entry(address),
    }
}

fn parent(above: Option<Asked>) -> Parent {
    match above {
        None => Parent::Top,
        Some(Asked::Folder(folder)) => Parent::Folder(folder),
        Some(Asked::Resource(address)) => Parent::Entry(address),
    }
}

fn spot(spot: hierarchy_trait::Spot) -> Spot {
    use hierarchy_trait::Spot as At;
    match spot {
        At::First => Spot::First,
        At::Last => Spot::Last,
        At::Before(sibling) => Spot::Before(child(sibling)),
        At::After(sibling) => Spot::After(child(sibling)),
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

fn stands(ctx: &QueryCtx, asked: &Child) -> Result<Stands, Error> {
    if let Some((within, position)) = rules::located(ctx, asked)? {
        let within = within.into_iter().map(|above| step(ctx, above));
        return Ok(Stands::At(Sits {
            within: within.collect::<Result<_, _>>()?,
            position,
        }));
    }
    let is_loose = match asked {
        Child::Folder(_) => false,
        Child::Entry(filed) => are_ungrouped(ctx, std::slice::from_ref(filed)) == [true],
    };
    Ok(match is_loose {
        true => Stands::Loose,
        false => Stands::Nowhere,
    })
}

fn moving(folder: FolderId, place: Place) -> Result<Op, Error> {
    let inside = |parent| {
        invalid(format!(
            "workspace folder {folder} does not go {parent}: a folder sits at the top or in another folder"
        ))
    };
    let Place::Under { above, spot: at } = place else {
        return Err(inside("out of the workspace, nor along names"));
    };
    let parent = match above {
        None => None,
        Some(Asked::Folder(above)) => Some(above),
        Some(Asked::Resource(_)) => return Err(inside("under a resource")),
    };
    Ok(Op::MoveFolder {
        folder,
        parent,
        spot: spot(at),
    })
}

/// The op of this program's own that does what filing by the trait asks.
fn filing(filed: Asked, place: Place, is_shown: bool) -> Result<Op, Error> {
    let address = match filed {
        Asked::Folder(folder) => return moving(folder, place),
        Asked::Resource(address) => address,
    };
    let filings = |above, at| {
        vec![Filing {
            address: address.clone(),
            parent: parent(above),
            spot: spot(at),
        }]
    };
    Ok(match (place, is_shown) {
        (Place::Folders(folders), _) => Op::FileByPath { address, folders },
        (Place::Under { above, spot }, true) => Op::File {
            filings: filings(above, spot),
        },
        (Place::Under { above, spot }, false) => Op::FileKept {
            filings: filings(above, spot),
        },
        (Place::Out, true) => Op::Unfile {
            addresses: vec![address],
        },
        (Place::Out, false) => Op::UnfileKept {
            addresses: vec![address],
        },
    })
}

/// The ops of this program's own that word a folder.
fn wording(
    folder: Which,
    name: Option<String>,
    description: Option<String>,
) -> Result<Vec<Op>, Error> {
    let (within, is_kept) = match folder {
        Which::New { within, kept } => (within, kept),
        Which::Folder(folder) => {
            let renamed = name.map(|name| Op::RenameFolder { folder, name });
            let described = description.map(|description| Op::DescribeFolder {
                folder,
                description,
            });
            return Ok(renamed.into_iter().chain(described).collect());
        }
    };
    let name = name.ok_or_else(|| invalid("a folder that is made has a name"))?;
    let description = description.unwrap_or_default();
    Ok(vec![match (within, is_kept) {
        (Some(_), true) => return Err(invalid("a Personal Workspace is made at the top")),
        (None, true) => Op::CreateKept {
            name,
            description,
            spot: Spot::Last,
        },
        (parent, false) => Op::CreateFolder {
            name,
            description,
            parent,
            spot: Spot::Last,
        },
    }])
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use hierarchy_trait::Op as Sent;
    let sent = Called::opened::<Sent, Sent>(op)?;
    let own = match sent.clone() {
        Sent::File {
            child,
            place,
            shown,
        } => filing(child, place, shown).ok(),
        Sent::Word {
            folder,
            name,
            description,
        } => {
            let words = wording(folder, name, description).ok();
            words.and_then(|ops| <[Op; 1]>::try_from(ops).ok().map(|[op]| op))
        }
        Sent::Made(_) | Sent::Ended(_) | Sent::Moved(_) | Sent::ToldAll | Sent::BroughtBack(_) => {
            None
        }
    };
    Some(match own {
        Some(own) => crate::describe(&own),
        None => describe::of(&sent),
    })
}

fn leaving(leaving: crate::Leaving) -> Leaving {
    Leaving {
        child: match leaving.child {
            Child::Folder(folder) => Asked::Folder(folder),
            Child::Entry(address) => Asked::Resource(address),
        },
        fate: leaving.fate,
        with_all: leaving.with_all,
        alone: leaving.alone,
    }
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

    fn file(ctx: &ExecCtx, child: Asked, place: Place, shown: bool) -> Result<(), Error> {
        let op = filing(child, place, shown)?;
        if let (Op::FileByPath { address, folders }, false) = (&op, shown) {
            stays_unread(ctx, address, folders)?;
        }
        Hierarchy::execute(ctx, op)
    }

    fn word(
        ctx: &ExecCtx,
        folder: Which,
        name: Option<String>,
        description: Option<String>,
    ) -> Result<(), Error> {
        let mut words = wording(folder, name, description)?.into_iter();
        words.try_for_each(|op| Hierarchy::execute(ctx, op))
    }

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error> {
        let stored = Kept::of(ctx).asked(&addresses)?;
        let kept = stored
            .into_iter()
            .map(|address| keep::kept(ctx, &Child::Entry(address)));
        kept.collect()
    }

    fn located(ctx: &QueryCtx, children: Vec<Asked>) -> Result<Vec<Stands>, Error> {
        let children: Vec<Child> = children.into_iter().map(child).collect();
        let stored = Kept::of(ctx).asked_children(&children)?;
        stored.iter().map(|asked| stands(ctx, asked)).collect()
    }

    fn beneath(
        ctx: &QueryCtx,
        levels: Vec<Level>,
        page: PageRequest,
    ) -> Result<Vec<PageResponse<Listed>>, Error> {
        let kept = Kept::of(ctx);
        let listed = levels.into_iter().map(|level| match level {
            Level::Top => listed_under(ctx, &Parent::Top, &page),
            Level::Under(Asked::Folder(folder)) => {
                listed_under(ctx, &Parent::Folder(folder), &page)
            }
            Level::Under(Asked::Resource(address)) => {
                listed_under_a_resource(ctx, &kept.asked(&[address])?, &page)
            }
            Level::Loose(program) => {
                resources(ctx, ungrouped(ctx, &kept.program(program)?, &page)?)
            }
            Level::Few(account) => resources(ctx, personal(ctx, account, &page)?),
        });
        listed.collect()
    }

    fn emptying(
        ctx: &QueryCtx,
        folder: u64,
        by: AccountNumber,
        page: PageRequest,
    ) -> Result<PageResponse<Leaving>, Error> {
        Ok(emptying(ctx, folder, by, &page)?.map(leaving))
    }
}

fn resources(
    ctx: &QueryCtx,
    addresses: PageResponse<String>,
) -> Result<PageResponse<Listed>, Error> {
    addresses.try_map(|address| shown(ctx, address).map(Listed::Resource))
}

/// Nothing under one that holds nothing, or that is not for the asker to read.
fn listed_under_a_resource(
    ctx: &QueryCtx,
    asked: &[String],
    page: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    let mut holding = rules::holding(ctx, asked)?.into_iter();
    match holding.find_map(|(above, holds)| holds.then_some(above)) {
        Some(above) => listed_under(ctx, &Parent::Entry(above), page),
        None => Ok(PageResponse {
            items: Vec::new(),
            next: None,
            height: ctx.env().height,
        }),
    }
}

fn listed_under(
    ctx: &QueryCtx,
    above: &Parent,
    page: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    rules::level(ctx, above, page)?.try_map(|placed| {
        Ok(match placed {
            Placed::Entry(entry) => Listed::Resource(shown(ctx, entry.address)?),
            Placed::Folder(row) => Listed::Folder(hierarchy_trait::Folder {
                kept: KEPT_FOLDERS.has(ctx, &row.id),
                folder: row.id,
                name: row.name,
                description: row.description,
            }),
        })
    })
}

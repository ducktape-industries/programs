//! The one edge an address crosses. It comes in under the id its program's rows are kept under,
//! whichever of that program's ids it was written with, and goes out under the id the program runs
//! as now, so a program's rename writes two rows here however many entries name it.
use std::cell::RefCell;
use std::collections::BTreeMap;

use ::program::{Error, ProgramId, QueryCtx};
use store::Renamed;

use crate::address;
use crate::{Arrival, Child, Entry, Filing, Op, Parent, Placed, Registration, Spot, Step};

pub(crate) const NAMES: Renamed = Renamed::new("program-name/");

/// What an op or a query names, as the rows name it.
pub(crate) struct Kept<'a> {
    ctx: &'a QueryCtx,
    read: RefCell<BTreeMap<ProgramId, ProgramId>>,
}

impl<'a> Kept<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Kept<'a> {
        Kept {
            ctx,
            read: RefCell::default(),
        }
    }

    pub(crate) fn program(&self, program: ProgramId) -> Result<ProgramId, Error> {
        if let Some(kept) = self.read.borrow().get(&program) {
            return Ok(kept.clone());
        }
        let kept = NAMES.stored(self.ctx, &self.ctx.runs_as(&program)?)?;
        self.read.borrow_mut().insert(program, kept.clone());
        Ok(kept)
    }

    fn address(&self, written: String) -> Result<String, Error> {
        let read = address::read(&written)?;
        let kept = self.program(read.program.clone())?;
        if kept == read.program {
            return Ok(written);
        }
        address::spelled(&kept, &read.rest).ok_or_else(|| address::refused(&written))
    }

    fn addresses(&self, written: Vec<String>) -> Result<Vec<String>, Error> {
        written.into_iter().map(|one| self.address(one)).collect()
    }

    fn asked_one(&self, asked: &str) -> Result<String, Error> {
        match address::read(asked) {
            Ok(_) => self.address(asked.to_owned()),
            Err(_) => Ok(asked.to_owned()),
        }
    }

    pub(crate) fn asked(&self, addresses: &[String]) -> Result<Vec<String>, Error> {
        let kept = |asked: &String| self.asked_one(asked);
        addresses.iter().map(kept).collect()
    }

    pub(crate) fn asked_children(&self, children: &[Child]) -> Result<Vec<Child>, Error> {
        let kept = |asked: &Child| match asked {
            Child::Entry(address) => self.asked_one(address).map(Child::Entry),
            other => Ok(other.clone()),
        };
        children.iter().map(kept).collect()
    }

    pub(crate) fn parent(&self, parent: Parent) -> Result<Parent, Error> {
        Ok(match parent {
            Parent::Entry(holder) => Parent::Entry(self.address(holder)?),
            other => other,
        })
    }

    fn child(&self, child: Child) -> Result<Child, Error> {
        Ok(match child {
            Child::Entry(sibling) => Child::Entry(self.address(sibling)?),
            other => other,
        })
    }

    fn spot(&self, spot: Spot) -> Result<Spot, Error> {
        Ok(match spot {
            Spot::After(sibling) => Spot::After(self.child(sibling)?),
            Spot::Before(sibling) => Spot::Before(self.child(sibling)?),
            other => other,
        })
    }

    fn filing(&self, filing: Filing) -> Result<Filing, Error> {
        Ok(Filing {
            address: self.address(filing.address)?,
            parent: self.parent(filing.parent)?,
            spot: self.spot(filing.spot)?,
        })
    }

    fn registration(&self, registration: Registration) -> Result<Registration, Error> {
        let under = registration.under.map(|under| self.parent(under));
        Ok(Registration {
            address: self.address(registration.address)?,
            members: registration.members,
            under: under.transpose()?,
        })
    }

    pub(crate) fn op(&self, op: Op) -> Result<Op, Error> {
        Ok(match op {
            Op::CreateFolder {
                name,
                description,
                parent,
                spot,
            } => Op::CreateFolder {
                name,
                description,
                parent,
                spot: self.spot(spot)?,
            },
            Op::CreateKept {
                name,
                description,
                spot,
            } => Op::CreateKept {
                name,
                description,
                spot: self.spot(spot)?,
            },
            Op::MoveFolder {
                folder,
                parent,
                spot,
            } => Op::MoveFolder {
                folder,
                parent,
                spot: self.spot(spot)?,
            },
            Op::File { filings } => {
                let filings = filings.into_iter().map(|filing| self.filing(filing));
                Op::File {
                    filings: filings.collect::<Result<_, _>>()?,
                }
            }
            Op::FileKept { filings } => {
                let filings = filings.into_iter().map(|filing| self.filing(filing));
                Op::FileKept {
                    filings: filings.collect::<Result<_, _>>()?,
                }
            }
            Op::Unfile { addresses } => Op::Unfile {
                addresses: self.addresses(addresses)?,
            },
            Op::UnfileKept { addresses } => Op::UnfileKept {
                addresses: self.addresses(addresses)?,
            },
            Op::FileByPath { address, folders } => Op::FileByPath {
                address: self.address(address)?,
                folders,
            },
            Op::Register { resources } => {
                let resources = resources.into_iter().map(|one| self.registration(one));
                Op::Register {
                    resources: resources.collect::<Result<_, _>>()?,
                }
            }
            Op::RegisterMade {
                address,
                by,
                parent,
            } => Op::RegisterMade {
                address: self.address(address)?,
                by,
                parent: self.parent(parent)?,
            },
            Op::End { addresses } => Op::End {
                addresses: self.addresses(addresses)?,
            },
            Op::Sweep { program, page } => Op::Sweep {
                program: self.program(program)?,
                page,
            },
            Op::Moved { moves } => {
                let moves = moves
                    .into_iter()
                    .map(|(from, to)| Ok((self.address(from)?, self.address(to)?)));
                Op::Moved {
                    moves: moves.collect::<Result<_, Error>>()?,
                }
            }
            other => other,
        })
    }
}

pub(crate) fn shown(ctx: &QueryCtx, kept: String) -> Result<String, Error> {
    let Ok(read) = address::read(&kept) else {
        return Ok(kept);
    };
    let now = NAMES.now(ctx, &read.program)?;
    if now == read.program {
        return Ok(kept);
    }
    address::spelled(&now, &read.rest).ok_or_else(|| address::refused(&kept))
}

pub(crate) fn shown_parent(ctx: &QueryCtx, parent: Parent) -> Result<Parent, Error> {
    Ok(match parent {
        Parent::Entry(kept) => Parent::Entry(shown(ctx, kept)?),
        other => other,
    })
}

pub(crate) fn shown_placed(ctx: &QueryCtx, placed: Placed) -> Result<Placed, Error> {
    Ok(match placed {
        Placed::Entry(entry) => Placed::Entry(Entry {
            address: shown(ctx, entry.address)?,
            parent: shown_parent(ctx, entry.parent)?,
            ..entry
        }),
        other => other,
    })
}

pub(crate) fn shown_steps(ctx: &QueryCtx, steps: Vec<Step>) -> Result<Vec<Step>, Error> {
    let shown_step = |step| {
        Ok(match step {
            Step::Entry(kept) => Step::Entry(shown(ctx, kept)?),
            other => other,
        })
    };
    steps.into_iter().map(shown_step).collect()
}

pub(crate) fn shown_arrival(ctx: &QueryCtx, arrival: Arrival) -> Result<Arrival, Error> {
    Ok(Arrival {
        address: shown(ctx, arrival.address)?,
        ..arrival
    })
}

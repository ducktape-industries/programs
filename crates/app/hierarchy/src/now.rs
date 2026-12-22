//! Every address an op or query names, read under the id its program runs as now (the programs
//! role's renames), so an address written with a former id after its rename lands on the one key
//! the rename moved that program's entries to.
use ::program::{Error, QueryCtx};
use programs_contract::renames::{ReadRenames as _, Renames};

use crate::address;
use crate::{Child, Filing, Op, Parent, Registration, Spot};

pub(crate) struct Now(Renames);

impl Now {
    pub(crate) fn read(ctx: &QueryCtx) -> Result<Now, Error> {
        Ok(Now(ctx.renames(ctx.env().height)?))
    }

    fn address(&self, written: String) -> Result<String, Error> {
        let read = address::read(&written)?;
        let Some(now) = self.0.moved(&read.program) else {
            return Ok(written);
        };
        address::spelled(now, &read.rest).ok_or_else(|| address::refused(&written))
    }

    fn addresses(&self, written: Vec<String>) -> Result<Vec<String>, Error> {
        written.into_iter().map(|one| self.address(one)).collect()
    }

    fn asked_one(&self, asked: &str) -> String {
        match self.address(asked.to_owned()) {
            Ok(now) => now,
            Err(_) => asked.to_owned(),
        }
    }

    pub(crate) fn asked(&self, addresses: &[String]) -> Vec<String> {
        let now = |asked: &String| self.asked_one(asked);
        addresses.iter().map(now).collect()
    }

    pub(crate) fn asked_children(&self, children: &[Child]) -> Vec<Child> {
        let now = |asked: &Child| match asked {
            Child::Entry(address) => Child::Entry(self.asked_one(address)),
            other => other.clone(),
        };
        children.iter().map(now).collect()
    }

    pub(crate) fn program(&self, program: String) -> String {
        self.0.id(&program)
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
            Op::Unfile { addresses } => Op::Unfile {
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
                program: self.program(program),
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

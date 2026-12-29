//! What the workspace does for the other programs of its network through the `hierarchy` trait: it
//! takes what each says of its own resources, and answers whom a resource is kept for.
use ::program::{AccountNumber, Error, ExecCtx, Program, QueryCtx};
use hierarchy_trait::Made;

use crate::keep::{self, told_by_trait};
use crate::names::Kept;
use crate::program::Hierarchy;
use crate::{Child, Op, Parent, Registration};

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

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error> {
        let stored = Kept::of(ctx).asked(&addresses)?;
        let kept = stored
            .into_iter()
            .map(|address| keep::kept(ctx, &Child::Entry(address)));
        kept.collect()
    }
}

//! What the network's screens, whichever program they are of, ask and do by the `profile` trait. An op
//! goes the way of the program's own, so whoever it turns away is turned away here too.
use ::program::implements::Called;
use ::program::{Error, ExecCtx, Program, QueryCtx};
use profile_trait::{GroupId, Kind, LinkId, Picture, Spoken, Value, Wording};
use store::{PageRequest, PageRows};

use crate::program::{Profile, owners, taken};
use crate::{Op, linked, rules, words};

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use profile_trait::Op as Asked;
    let op = match Called::opened::<Asked, Asked>(op)? {
        Asked::Set { name, value } => Op::Set { name, value },
        Asked::Clear { name } => Op::Clear { name },
    };
    Some(crate::describe(&op))
}

impl profile_trait::Profile for Profile {
    fn set(ctx: &ExecCtx, name: String, value: Value) -> Result<(), Error> {
        Profile::execute(ctx, Op::Set { name, value })
    }

    fn clear(ctx: &ExecCtx, name: String) -> Result<(), Error> {
        Profile::execute(ctx, Op::Clear { name })
    }

    fn entries(ctx: &QueryCtx, names: Vec<String>) -> Result<Vec<Option<Value>>, Error> {
        let entries = rules::entries(ctx, names)?.into_iter();
        Ok(entries.map(|(_, entry)| Some(entry?.value)).collect())
    }

    fn kinds(_: &QueryCtx) -> Result<Vec<(String, Kind)>, Error> {
        Ok(taken())
    }

    fn owners(ctx: &QueryCtx) -> Result<Option<GroupId>, Error> {
        owners(ctx)
    }

    fn linked_logos(ctx: &QueryCtx, links: Vec<LinkId>) -> Result<Vec<Option<Picture>>, Error> {
        let logos = linked::logos(ctx, links)?.into_iter();
        Ok(logos.map(|(_, logo)| logo?.shown).collect())
    }

    fn spoken(
        ctx: &QueryCtx,
        languages: Vec<String>,
        own: Vec<String>,
        of: Vec<String>,
    ) -> Result<Spoken, Error> {
        words::spoken(ctx, &languages, &own, of)
    }

    fn said(
        ctx: &QueryCtx,
        language: String,
        of: String,
        page: PageRequest,
    ) -> Result<PageRows<Wording>, Error> {
        words::said(ctx, language, of, &page).map(PageRows::from)
    }
}

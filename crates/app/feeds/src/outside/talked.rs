//! The conversation about a thing outside: everyone reads it and posts there for as long as something links
//! the thing, and it keeps no threads. The person who brought the thing in hears it. An agent that did
//! hears only what tags it, since it may link things all day.
use ::program::{Error, QueryCtx};
use identity_role::AsksAccount as _;
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Principal, Readers, Resources, To,
    What, is_of_this_network,
};

use super::kept::{TALKS, THINGS, ThingPath, settled, title};
use super::linking::talk;
use crate::{Feeds, Path, WEB, web};

fn talked_about(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<ThingPath>, Error> {
    match kind == WEB {
        true => TALKS.get(ctx, &id.to_owned()),
        false => Ok(None),
    }
}

impl Resources for Feeds {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        let path = talked_about(ctx, kind, id)?;
        let row = path.map(|path| THINGS.get(ctx, &path)).transpose()?;
        let Some(row) = row.flatten() else {
            return Ok(None);
        };
        let level = match ctx.is_an_agent(row.by)? {
            true => Level::Mentions,
            false => Level::All,
        };
        Ok(Some(Access {
            readers: Readers::Anyone,
            posting: Posting::Asked,
            hearing: Some(Hearing {
                owner: Some(row.by),
                level,
            }),
            apart: false,
            threads: false,
            tells_around: false,
            rules: None,
        }))
    }

    /// Asked for each writer, so that nobody posts at a thing nothing links any more, whoever was told of
    /// it last.
    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        let is_linked = talked_about(ctx, kind, id)?.is_some();
        Ok(match (is_linked, to) {
            (false, _) => Vec::new(),
            (true, To::BeNamed) => who.into_iter().filter(is_of_this_network).collect(),
            (true, To::Post | To::TakePart | To::Answer) => who,
        })
    }

    /// Where the thing of a link is talked about is known before anything links it, so whoever links it first
    /// hears that talk from its first word.
    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let path = match what {
            What::Object { kind, id, part } if part.is_empty() => talked_about(ctx, &kind, &id)?,
            What::Object { .. } | What::Item { .. } => None,
            What::Link { tail } => match Path::read(&tail) {
                Path::Thing(path) => Some(settled(ctx, path).0),
                Path::Feeds | Path::Feed(_) | Path::Entry { .. } => None,
            },
        };
        let Some(path) = path else {
            return Ok(None);
        };
        let label = match THINGS.has(ctx, &path) {
            true => Some(Label {
                title: title(ctx, &path)?,
                path: path.split('/').map(str::to_owned).collect(),
            }),
            false => None,
        };
        let program = &ctx.env().program;
        Ok(Some(Described {
            at: Address::of(web(program, &talk(ctx, &path))),
            seq: None,
            label,
        }))
    }
}

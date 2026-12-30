//! What the network's screens, whichever program they are of, ask by the `profile` trait.
use ::program::{Error, QueryCtx};
use profile_trait::{Has, LinkId, Picture, Said, Screen, Value};
use store::PageRequest;

use crate::program::Profile;
use crate::{linked, rules, words};

impl profile_trait::Profile for Profile {
    fn entries(ctx: &QueryCtx, names: Vec<String>) -> Result<Vec<Option<Value>>, Error> {
        let entries = rules::entries(ctx, names)?.into_iter();
        Ok(entries.map(|(_, entry)| Some(entry?.value)).collect())
    }

    fn linked_logos(ctx: &QueryCtx, links: Vec<LinkId>) -> Result<Vec<Option<Picture>>, Error> {
        let logos = linked::logos(ctx, links)?.into_iter();
        Ok(logos.map(|(_, logo)| logo?.shown).collect())
    }

    fn said(
        ctx: &QueryCtx,
        screen: Screen,
        has: Option<Has>,
        page: PageRequest,
    ) -> Result<Said, Error> {
        words::said_on(ctx, screen, has, &page)
    }
}

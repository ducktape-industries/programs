//! What links a conversation's messages from outside it: each program that keeps such links answers
//! for its own as they are read. One that does not answer is left out, so none hides another's.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized};
use abi::open::Open;
use ducklink::Link;
use store::{Map, PageRequest, PageRows, Set};

use crate::names::Names;
use crate::{Address, Between, Linking, Tags};

pub const LINKING: Map<String, Tags> = Map::new("linking/");
pub const KEEPERS: Set<String> = Set::new("links-kept/");

pub(crate) fn keeps(ctx: &ExecCtx, keeps: bool) -> Result<(), Error> {
    let Some(program) = crate::opened::program_of(ctx)? else {
        return Err(unauthorized("KeepsLinks comes from a program, as itself"));
    };
    match keeps {
        true => KEEPERS.insert(ctx, &program.to_string()),
        false => KEEPERS.remove(ctx, &program.to_string()),
    }
    Ok(())
}

pub(crate) fn at(
    ctx: &QueryCtx,
    mut at: Address,
    between: &[Between],
    page: &PageRequest,
) -> Result<PageRows<Open<Linking>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&(&at, between)))?;
    Names::current(ctx).address(&mut at)?;
    let keepers = crate::asked::keepers_of_links(ctx)?
        .into_iter()
        .map(|program| (program, ()));
    let told = listing.each(keepers, |program, (), page| {
        let nothing = PageRows {
            items: Vec::new(),
            next: None,
        };
        let answered = crate::asked::links(ctx, program, &at, between, page);
        let mut told = answered.unwrap_or(nothing);
        told.items = its_own(ctx, program, between, told.items)?;
        Ok(told)
    })?;
    Ok(told.into())
}

fn its_own(
    ctx: &QueryCtx,
    program: &str,
    between: &[Between],
    told: Vec<Open<Linking>>,
) -> Result<Vec<Open<Linking>>, Error> {
    let here = crate::quoted::this_chain(ctx);
    let named_now = crate::names::current(ctx, program)?;
    let is_its_own = |link: &str| {
        Link::parse(link)
            .is_ok_and(|link| here.as_ref() == Some(&link.chain) && link.program == named_now)
    };
    let is_asked = |root: u64| between.iter().any(|asked| asked.holds(root));
    let is_shown = |linking: &Open<Linking>| {
        (linking.read()).is_some_and(|read| is_asked(read.root) && is_its_own(&read.link))
    };
    Ok(told.into_iter().filter(is_shown).collect())
}

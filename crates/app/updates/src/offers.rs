//! The apps that ducktape offers and this network does not have, each with the link Software opens at it:
//! all of them, or, for links_found, those a text finds, by their titles first and then by what they are
//! for. It knows those that were offered as this program was built; the page lists what the reader's own
//! node offers now.
use ::program::{Error, QueryCtx, invalid, unexpected_reply};
use abi::open::Open;
use programs_contract::{Query as ProgramsQuery, Reply as ProgramsReply};
use store::found::{FoundBy, FoundLink};
use store::{PageRequest, PageResponse};
use words::Budget;

use crate::Offer;

include!(concat!(env!("OUT_DIR"), "/offered.rs"));

type App = (&'static str, &'static str, &'static str);

pub(crate) fn offered(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<Offer>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"offered"))?;
    let offers = not_here(ctx, OFFERED)?.into_iter().flatten();
    listing.slice(&offers.map(Open::from).collect::<Vec<_>>())
}

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let terms = words::search_terms(typed);
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", &terms)))?;
    let budget = &mut Budget::of_a_page();
    let mut holds = |text: &str| wanted.held_by(&words::fold(text), budget);
    let found = OFFERED.iter().filter_map(|&app| {
        let (_, title, does) = app;
        match (holds(title), holds(&format!("{title}\n{does}"))) {
            (true, _) => Some((app, FoundBy::Name)),
            (false, true) => Some((app, FoundBy::Words)),
            (false, false) => None,
        }
    });
    let mut found: Vec<(App, FoundBy)> = found.collect();
    found.sort_by_key(|(_, by)| *by != FoundBy::Name);
    let (apps, by): (Vec<App>, Vec<FoundBy>) = found.into_iter().unzip();
    let links = not_here(ctx, &apps)?.into_iter().zip(by);
    let links = links.filter_map(|(offer, by)| {
        let offer = offer?;
        let yet = match offer.coming {
            false => "Not here yet: Software adds it",
            true => "On its way here: Software shows it",
        };
        let (name, beside) = match by {
            FoundBy::Name => (offer.title, offer.does),
            _ => (words::from_the_word_found(&offer.does, &terms), offer.title),
        };
        Some(FoundLink {
            address: offer.address,
            name,
            beside: format!("{beside} · {yet}"),
            by,
        })
    });
    listing.slice(&links.collect::<Vec<_>>())
}

/// What is offered of each of `apps`, in their order: none of one that runs here or stands listed.
fn not_here(ctx: &QueryCtx, apps: &[App]) -> Result<Vec<Option<Offer>>, Error> {
    if apps.is_empty() {
        return Ok(Vec::new());
    }
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ProgramsQuery::Standing {
        names: apps.iter().map(|(id, ..)| (*id).to_owned()).collect(),
        at_height: ctx.env().height,
    };
    let standing = match ctx.query::<ProgramsQuery, ProgramsReply>(&programs, &asked)? {
        ProgramsReply::Standing(standing) => standing,
        other => return Err(unexpected_reply(&programs, "Standing", &other)),
    };
    let offers = apps
        .iter()
        .zip(standing)
        .map(|(&(id, title, does), stands)| {
            let is_here = stands.program.is_some() || stands.view.is_some();
            let steps: Vec<&str> = id.split('/').collect();
            let address = ducklink::path(&ctx.env().program, &steps).filter(|_| !is_here)?;
            Some(Offer {
                address,
                title: title.to_owned(),
                does: does.to_owned(),
                coming: !stands.waits.is_empty(),
            })
        });
    Ok(offers.collect())
}

//! What links_found answers: the apps that ducktape offers and this network does not have, by their titles
//! first and then by what they are for, each as the link Software opens at that app. It knows those that
//! were offered as this program was built; the page lists what the reader's own node offers now.
use ::program::{Error, QueryCtx, invalid, unexpected_reply};
use programs_contract::{Query as ProgramsQuery, Reply as ProgramsReply, Standing};
use store::found::{FoundBy, FoundLink};
use store::{PageRequest, PageResponse};
use words::Budget;

include!(concat!(env!("OUT_DIR"), "/offered.rs"));

struct Offer {
    id: &'static str,
    title: &'static str,
    does: &'static str,
    by: FoundBy,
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
    let offers = OFFERED.iter().filter_map(|&(id, title, does)| {
        let by = match (holds(title), holds(&format!("{title}\n{does}"))) {
            (true, _) => FoundBy::Name,
            (false, true) => FoundBy::Words,
            (false, false) => return None,
        };
        Some(Offer {
            id,
            title,
            does,
            by,
        })
    });
    let mut offers: Vec<Offer> = offers.collect();
    offers.sort_by_key(|offer| offer.by != FoundBy::Name);
    let program = &ctx.env().program;
    let links = offers.iter().zip(standing(ctx, &offers)?);
    let links = links.filter_map(|(offer, stands)| {
        let is_here = stands.program.is_some() || stands.view.is_some();
        let yet = match stands.waits.is_empty() {
            true => "Not here yet: Software adds it",
            false => "On its way here: Software shows it",
        };
        let steps: Vec<&str> = offer.id.split('/').collect();
        let address = ducklink::path(program, &steps).filter(|_| !is_here)?;
        let (name, beside) = match offer.by {
            FoundBy::Name => (offer.title.to_owned(), offer.does),
            _ => (words::from_the_word_found(offer.does, &terms), offer.title),
        };
        Some(FoundLink {
            address,
            name,
            beside: format!("{beside} · {yet}"),
            by: offer.by,
        })
    });
    listing.slice(&links.collect::<Vec<_>>())
}

fn standing(ctx: &QueryCtx, offers: &[Offer]) -> Result<Vec<Standing>, Error> {
    if offers.is_empty() {
        return Ok(Vec::new());
    }
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ProgramsQuery::Standing {
        names: offers.iter().map(|offer| offer.id.to_owned()).collect(),
        at_height: ctx.env().height,
    };
    match ctx.query::<ProgramsQuery, ProgramsReply>(&programs, &asked)? {
        ProgramsReply::Standing(standing) => Ok(standing),
        other => Err(unexpected_reply(&programs, "Standing", &other)),
    }
}

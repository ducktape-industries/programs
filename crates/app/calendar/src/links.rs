//! The links an event holds: duck:// ones into any program, and plain web addresses. A thing is known by its
//! address, the path its own program says every link into it belongs to, so an event that links a comment on
//! a task is about the task.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, invalid};
use ducklink::Link;
use messaging_trait::this_chain;
use store::standings::Standing;

const DUCK: &str = "duck://";
const WEB: [&str; 2] = ["https://", "http://"];

/// As long as a web address may be.
const LONGEST: usize = 2_000;

/// A link as it is kept, each in the one spelling it has.
pub(crate) fn checked(link: &str) -> Result<String, Error> {
    let link = link.trim();
    if link.starts_with(DUCK) {
        let read = Link::parse(link).map_err(|why| invalid(why.sentence))?;
        return Ok(read.to_string());
    }
    let is_of_the_web = WEB
        .iter()
        .any(|scheme| link.starts_with(scheme) && link.len() > scheme.len());
    let is_whole = !link.contains(char::is_whitespace) && link.len() <= LONGEST;
    match is_of_the_web && is_whole {
        true => Ok(link.to_owned()),
        false => Err(invalid(format!(
            "{link:?} is no link: give a duck:// link, or a web address that starts https://"
        ))),
    }
}

/// The path that a duck:// link leads to.
pub(crate) fn address(link: &str) -> Option<String> {
    let link = Link::parse(link).ok()?;
    spelled(&link.program, &link.tail)
}

fn spelled(program: &str, path: &[String]) -> Option<String> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(program, &path)
}

/// Paths by the program each is of.
pub(crate) fn by_program<'a>(
    addresses: impl IntoIterator<Item = &'a String>,
) -> BTreeMap<String, Vec<Vec<String>>> {
    let mut paths: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for address in addresses {
        if let Some((program, path)) = ducklink::parts(address).filter(|(_, path)| !path.is_empty())
        {
            let of_it = paths.entry(program).or_default();
            if !of_it.contains(&path) {
                of_it.push(path);
            }
        }
    }
    paths
}

fn is_of_this_network(ctx: &QueryCtx, link: &str) -> bool {
    let Ok(link) = Link::parse(link) else {
        return false;
    };
    this_chain(ctx).is_none_or(|here| here == link.chain)
}

/// The addresses of the things that these links lead to on this network. A program that says nothing of a
/// path of its own has the path itself be the thing.
pub(crate) fn things(ctx: &QueryCtx, links: &[String]) -> Result<Vec<String>, Error> {
    let mut named = Vec::new();
    for link in links.iter().filter(|link| is_of_this_network(ctx, link)) {
        let Some(address) = address(link) else {
            continue;
        };
        named.extend(subscriber_trait::canonical(ctx, &address)?);
    }
    let mut things = Vec::new();
    for (program, paths) in by_program(&named) {
        let said = store::things::asked_each(ctx, &program, paths.clone()).unwrap_or_default();
        for path in paths {
            let thing = said.iter().find(|(of, _)| *of == path);
            let thing = thing.map(|(_, thing)| thing.path.clone());
            let thing = thing.filter(|thing| !thing.is_empty()).unwrap_or(path);
            things.extend(spelled(&program, &thing));
        }
    }
    things.sort();
    things.dedup();
    Ok(things)
}

/// The link of the thing that has to be done, or none where an empty one takes it off.
pub(crate) fn of_a_thing(ctx: &QueryCtx, link: &str) -> Result<Option<String>, Error> {
    let link = link.trim();
    if link.is_empty() {
        return Ok(None);
    }
    let read = Link::parse(link).map_err(|why| {
        invalid(format!(
            "with is the duck:// link of the thing that has to be done: {}",
            why.sentence
        ))
    })?;
    let link = read.to_string();
    if !is_of_this_network(ctx, &link) {
        return Err(invalid(format!(
            "with is a thing of this network, which says when it is over, and {link} is another's: put it in links"
        )));
    }
    let things = things(ctx, std::slice::from_ref(&link))?;
    let named = things.first().and_then(|thing| {
        let chain = read.chain.authority();
        ducklink::on_chain(&chain, thing)
    });
    Ok(Some(named.unwrap_or(link)))
}

/// How the things at these addresses stand, by the address, each as its own program says. One that says
/// nothing of a thing has it never end.
pub(crate) fn standings<'a>(
    ctx: &QueryCtx,
    addresses: impl IntoIterator<Item = &'a String>,
) -> BTreeMap<String, Standing> {
    let mut standings = BTreeMap::new();
    for (program, paths) in by_program(addresses) {
        let stood = store::standings::asked_each(ctx, &program, paths).unwrap_or_default();
        for (path, standing) in stood {
            if let Some((address, standing)) = spelled(&program, &path).zip(standing) {
                standings.insert(address, standing);
            }
        }
    }
    standings
}

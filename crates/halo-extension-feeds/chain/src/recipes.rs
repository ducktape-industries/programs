//! How an address is read: by the recipe somebody names, else by the first that takes it, of those
//! taught here before those every network has, else by what it answers. A taught recipe is under the
//! hosts it is for, so an address asks those of its own host alone.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};
use abi::AccountNumber;

use crate::recipe::ADDRESS;
use crate::state::{AT_HOST, RECIPES};
use crate::{Holes, Recipe, Taught, host_of, known};

const ANY_HOST: &str = "*";

#[derive(Default)]
pub(crate) struct Found {
    pub recipe: Option<Recipe>,
    pub taught_by: Option<AccountNumber>,
    pub holes: Holes,
}

fn whole(address: &str) -> Holes {
    vec![(ADDRESS.to_owned(), address.to_owned())]
}

fn plain_forms() -> [Recipe; 3] {
    [known::calendar(), known::rss(), known::atom()]
}

fn is_every_networks(name: &str) -> bool {
    let mut every = known::services().into_iter().chain(plain_forms());
    every.any(|recipe| recipe.name == name)
}

fn called(ctx: &QueryCtx, name: &str) -> Result<(Recipe, Option<AccountNumber>), Error> {
    if let Some(taught) = RECIPES.get(ctx, &name.to_owned())? {
        return Ok((taught.recipe, Some(taught.by)));
    }
    let mut every = known::services().into_iter().chain(plain_forms());
    let found = every.find(|recipe| recipe.name == name);
    found.map(|recipe| (recipe, None)).ok_or_else(|| {
        not_found(format!(
            "no recipe here is called {name}: Recipes lists those taught here and Common those every network has"
        ))
    })
}

pub(crate) fn for_address(
    ctx: &QueryCtx,
    address: &str,
    named: Option<String>,
) -> Result<Found, Error> {
    let Some(name) = named else {
        return taking(ctx, address);
    };
    let (recipe, taught_by) = called(ctx, &name)?;
    let holes = match recipe.addresses.is_empty() {
        true => whole(address),
        false => recipe.takes(address).ok_or_else(|| {
            invalid(format!(
                "{name} reads {}, and {address} is none of those",
                recipe.addresses.join(", ")
            ))
        })?,
    };
    Ok(Found {
        recipe: Some(recipe),
        taught_by,
        holes,
    })
}

fn taking(ctx: &QueryCtx, address: &str) -> Result<Found, Error> {
    for host in [host_of(address), ANY_HOST.to_owned()] {
        for (_, name) in AT_HOST.scan(ctx, AT_HOST.prefix_of(&host))? {
            let Some(taught) = RECIPES.get(ctx, &name)? else {
                continue;
            };
            if let Some(holes) = taught.recipe.takes(address) {
                return Ok(Found {
                    recipe: Some(taught.recipe),
                    taught_by: Some(taught.by),
                    holes,
                });
            }
        }
    }
    let mut services = known::services().into_iter();
    let found = services.find_map(|recipe| recipe.takes(address).map(|holes| (recipe, holes)));
    Ok(match found {
        Some((recipe, holes)) => Found {
            recipe: Some(recipe),
            taught_by: None,
            holes,
        },
        None => Found {
            holes: whole(address),
            ..Found::default()
        },
    })
}

fn hosts(recipe: &Recipe) -> BTreeSet<String> {
    let mut hosts = BTreeSet::new();
    for address in &recipe.addresses {
        let host = host_of(address);
        hosts.insert(match host.contains('{') {
            true => ANY_HOST.to_owned(),
            false => host,
        });
    }
    hosts
}

fn taught_by_the_sender(ctx: &ExecCtx, name: &String) -> Result<Option<Taught>, Error> {
    let by = ctx.sender_account()?;
    let taught = RECIPES.get(ctx, name)?;
    if let Some(taught) = taught.as_ref().filter(|taught| taught.by != by) {
        return Err(unauthorized(format!(
            "account {} taught {name} and alone replaces it or takes it away: teach yours under another name. {}",
            taught.by,
            ctx.env().ask_to_sign("them", "this op")
        )));
    }
    Ok(taught)
}

pub(crate) fn teach(ctx: &ExecCtx, recipe: Recipe) -> Result<(), Error> {
    if let Some(lacking) = recipe.lacks() {
        return Err(invalid(lacking));
    }
    if recipe.addresses.is_empty() {
        return Err(invalid(
            "a recipe says how people write the addresses it reads, like https://github.com/{owner}/{repo}/issues",
        ));
    }
    if is_every_networks(&recipe.name) {
        return Err(invalid(format!(
            "every network has a recipe called {}: teach yours under another name",
            recipe.name
        )));
    }
    let name = recipe.name.clone();
    if let Some(taught) = taught_by_the_sender(ctx, &name)? {
        taken_from_its_hosts(ctx, &taught.recipe);
    }
    for host in hosts(&recipe) {
        AT_HOST.insert(ctx, &(host, name.clone()));
    }
    let taught = Taught {
        recipe,
        by: ctx.sender_account()?,
        time: ctx.env().time,
    };
    RECIPES.put(ctx, &name, &taught);
    Ok(())
}

fn taken_from_its_hosts(ctx: &ExecCtx, recipe: &Recipe) {
    for host in hosts(recipe) {
        AT_HOST.remove(ctx, &(host, recipe.name.clone()));
    }
}

pub(crate) fn forget(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    let Some(taught) = taught_by_the_sender(ctx, &name)? else {
        return Err(not_found(format!(
            "nobody taught this network a recipe called {name}"
        )));
    };
    taken_from_its_hosts(ctx, &taught.recipe);
    RECIPES.remove(ctx, &name);
    Ok(())
}

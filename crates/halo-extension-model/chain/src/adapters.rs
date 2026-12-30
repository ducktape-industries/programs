//! Which program adapts each AI provider here, and what it is asked. By default it is the one of
//! model's own publisher, `<publisher>/model-adapter-<provider>`, where whoever holds model's name holds
//! its name too. The network's owners turn on any other, with the code they read, so that one updated by
//! somebody else waits for them again.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, Error, ExecCtx, QueryCtx, invalid, unexpected_reply, wrong_state};
use abi::open::{Later, Open};
use abi::role::halo::MAX_PAGE;
use contract::address::{is_outside, origin, same_server};
use contract::{Adapter, AdapterOf, Chosen, Needs, WayIn};
use identity_contract::AsksAccount as _;
use model_adapter_trait::{self as model_adapter, About, Entry, Way};
use programs_contract::{Query as Programs, Reply as Told, Running, holder_of};
use store::{Map, PageRequest, PageResponse};

use crate::ACCOUNTS;

pub(crate) const CHOSEN: Map<String, Chosen> = Map::new("adapter/");
const NAMED: &str = "model-adapter-";

/// The start of the name every adapter of model's own publisher has.
fn own_names(ctx: &QueryCtx) -> String {
    match ctx.env().program.rsplit_once('/') {
        Some((publisher, _)) => format!("{publisher}/{NAMED}"),
        None => NAMED.to_owned(),
    }
}

fn programs(ctx: &QueryCtx, asked: &Programs) -> Result<Told, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    ctx.query(programs, asked)
}

fn code_of(ctx: &QueryCtx, program: &str) -> Result<Option<BlobId>, Error> {
    match programs(ctx, &Programs::Program(program.to_owned()))? {
        Told::Program { entry, .. } => Ok(entry.map(|entry| entry.code)),
        other => Err(unexpected_reply("programs", "Program", &other)),
    }
}

fn held_as_model_is(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let holder = holder_of(ctx, &ctx.env().program)?;
    Ok(holder.is_some() && holder == holder_of(ctx, program)?)
}

/// The program that adapts a provider and the code it runs, or why none does.
pub(crate) fn of(ctx: &QueryCtx, provider: &str) -> Result<Result<Chosen, String>, Error> {
    let chosen = CHOSEN.get(ctx, &provider.to_owned())?;
    let (program, read) = match chosen {
        Some(chosen) => (chosen.program, Some(chosen.code)),
        None => (format!("{}{provider}", own_names(ctx)), None),
    };
    let Some(runs) = code_of(ctx, &program)? else {
        return Ok(Err(format!(
            "no program of this network calls {provider}: {program} would, and does not run here"
        )));
    };
    if read.as_ref() == Some(&runs) || held_as_model_is(ctx, &program)? {
        let code = runs;
        return Ok(Ok(Chosen { program, code }));
    }
    Ok(Err(format!(
        "{program} calls {provider} once whoever holds {} holds it too (programs' Own), or a member of the owners group turns on the code it runs now, {}, with Adapt",
        ctx.env().program,
        abi::hex(runs.digest())
    )))
}

/// What the program that adapts a provider says of it. One that can't be read is as none, so that the
/// others are still offered.
pub(crate) fn about(ctx: &QueryCtx, provider: &str) -> Result<Option<About>, Error> {
    let adapter = of(ctx, provider)?.ok();
    Ok(adapter.and_then(|adapter| model_adapter::about(ctx, adapter.program).ok()?))
}

/// What people call a provider, and its own word where nothing here says.
pub(crate) fn name_of(ctx: &QueryCtx, provider: &str) -> Result<String, Error> {
    Ok(about(ctx, provider)?.map_or_else(|| provider.to_owned(), |about| about.name))
}

pub(crate) fn ways(about: &About) -> Vec<Way> {
    about.ways.iter().filter_map(Open::read).collect()
}

fn running(ctx: &QueryCtx) -> Result<Vec<Running>, Error> {
    let mut running = Vec::new();
    let mut page = PageRequest::first(u64::from(MAX_PAGE));
    loop {
        let rows = match programs(ctx, &Programs::Programs { page: page.clone() })? {
            Told::Running(rows) => rows,
            other => return Err(unexpected_reply("programs", "Programs", &other)),
        };
        running.extend(rows.items);
        match rows.next {
            Some(next) => page.after = Some(next),
            None => return Ok(running),
        }
    }
}

/// The providers a program adapts or was turned on for, those the network has an account of first.
pub(crate) fn providers(ctx: &QueryCtx) -> Result<Vec<String>, Error> {
    let own = own_names(ctx);
    let mut providers: BTreeSet<String> = running(ctx)?
        .iter()
        .filter_map(|running| Some(running.program.strip_prefix(&own)?.to_owned()))
        .collect();
    providers.extend(CHOSEN.all(ctx)?.into_iter().map(|(provider, _)| provider));
    let with_an_account = with_an_account(ctx)?;
    let mut providers: Vec<String> = providers.into_iter().collect();
    providers.sort_by_key(|provider| !with_an_account.contains(provider));
    Ok(providers)
}

pub(crate) fn with_an_account(ctx: &QueryCtx) -> Result<BTreeSet<String>, Error> {
    let accounts = ACCOUNTS.all(ctx)?.into_iter();
    Ok(accounts.map(|((provider, _), _)| provider).collect())
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<Adapter>>, Error> {
    let mut adapters = Vec::new();
    for provider in providers(ctx)? {
        let (program, off) = match of(ctx, &provider)? {
            Ok(adapter) => (Some(adapter.program), None),
            Err(why) => (None, Some(why)),
        };
        let about = about(ctx, &provider)?;
        adapters.push(Adapter {
            name: about.as_ref().map(|about| about.name.clone()),
            ways: about.iter().flat_map(ways).map(way_in).collect(),
            product: Later(about.as_ref().map(|about| about.product.clone())),
            naming: Later(about.and_then(|about| about.naming)),
            provider,
            program,
            off,
        });
    }
    let (items, next) =
        crate::ways::page_of(adapters, page, |adapter| abi::encode(&adapter.provider))?;
    Ok(PageResponse {
        height: ctx.env().height,
        items: items.iter().map(Open::of).collect(),
        next,
    })
}

fn way_in(way: Way) -> WayIn {
    WayIn {
        needs: needs_of(&way.entry),
        id: way.id,
        address: way.base,
    }
}

fn needs_of(entry: &Entry) -> Needs {
    match entry {
        Entry::Nothing => Needs::Nothing,
        Entry::Key(_) => Needs::Key,
        Entry::Plan(_) => Needs::SignIn,
    }
}

pub(crate) fn asked_as(ctx: &QueryCtx, provider: &str) -> Result<AdapterOf, Error> {
    Ok(match of(ctx, provider)? {
        Ok(Chosen { program, code }) => AdapterOf::Runs { program, code },
        Err(why) => AdapterOf::Nobody(why),
    })
}

/// Turns on the program an owner names, as the code they read, or with none leaves the provider to
/// the one of model's own publisher.
pub(crate) fn turned_on(
    ctx: &ExecCtx,
    provider: &str,
    chosen: Option<Chosen>,
) -> Result<(), Error> {
    let Some(chosen) = chosen else {
        CHOSEN.remove(ctx, &provider.to_owned());
        return Ok(());
    };
    let program = &chosen.program;
    match code_of(ctx, program)? {
        Some(runs) if runs == chosen.code => {}
        Some(runs) => {
            return Err(wrong_state(format!(
                "{program} runs {} now, not the code you name: read that one first",
                abi::hex(runs.digest())
            )));
        }
        None => {
            return Err(::program::not_found(format!(
                "no program {program} runs on this network"
            )));
        }
    }
    let about = model_adapter::about(ctx, program.clone())?.ok_or_else(|| {
        invalid(format!(
            "{program} was built after this model, which can't read what it says of its provider"
        ))
    })?;
    if about.provider != provider {
        return Err(invalid(format!(
            "{program} calls {}, not {provider}",
            about.provider
        )));
    }
    CHOSEN.put(ctx, &provider.to_owned(), &chosen);
    Ok(())
}

/// The provider an address is of, by the ways every adapter here says, for an account added without
/// naming one.
pub(crate) fn provider_at(ctx: &QueryCtx, base: &str) -> Result<String, Error> {
    let mut called = Vec::new();
    for provider in providers(ctx)? {
        let about = about(ctx, &provider)?;
        for theirs in about.iter().flat_map(ways).filter_map(|way| way.base) {
            if same_server(&theirs, base) {
                return Ok(provider);
            }
            called.extend(origin(&theirs));
        }
    }
    called.sort();
    called.dedup();
    Err(invalid(format!(
        "{base} is no provider's: an account calls one of {}. Join adds an account of a server of your own",
        called.join(", ")
    )))
}

/// Refuses an account at an address its provider's adapter does not call: its key would go there. An
/// address inside the computer that calls it is that computer's owner's to say, whatever the adapter
/// says, and so is any the adapter leaves open, since it may be one.
pub(crate) fn calls(ctx: &ExecCtx, provider: &str, base: &str, node: &[u8]) -> Result<(), Error> {
    if let Err(why) = of(ctx, provider)? {
        return Err(wrong_state(why));
    }
    let ways: Vec<Way> = about(ctx, provider)?.iter().flat_map(ways).collect();
    if origin(base).is_none() {
        return Err(invalid(format!(
            "{base} is no server's address: it is said like https://api.example.com/v1"
        )));
    }
    let theirs: Vec<&str> = ways.iter().filter_map(|way| way.base.as_deref()).collect();
    let is_theirs = theirs.iter().any(|theirs| same_server(theirs, base));
    if is_theirs && is_outside(base) {
        return Ok(());
    }
    if !is_theirs && ways.iter().all(|way| way.base.is_some()) {
        return Err(invalid(format!(
            "an account of {provider} calls {}, not {base}",
            theirs.join(" or ")
        )));
    }
    let owner = halo_queue::owner_of(ctx, node)?;
    if ctx.sender_account()? != owner {
        return Err(::program::unauthorized(format!(
            "account {owner}, whose computer {} is, says which server is called from it. {}",
            abi::hex(node),
            ctx.ask_account_to_sign(owner, "this op")?
        )));
    }
    Ok(())
}

/// Refuses code that would leave an account of the network with no program to call its provider.
pub(crate) fn every_account_is_called(ctx: &QueryCtx) -> Result<(), Error> {
    for provider in with_an_account(ctx)? {
        if let Err(why) = of(ctx, &provider)? {
            return Err(wrong_state(format!(
                "this network has an account of {provider}, and this model calls no provider itself: {why}"
            )));
        }
    }
    Ok(())
}

/// Why the calls of each provider go nowhere, asked once a provider.
#[derive(Default)]
pub(crate) struct Off(BTreeMap<String, Option<String>>);

impl Off {
    pub(crate) fn why(&mut self, ctx: &QueryCtx, provider: &str) -> Result<Option<String>, Error> {
        if let Some(why) = self.0.get(provider) {
            return Ok(why.clone());
        }
        let why = of(ctx, provider)?.err();
        self.0.insert(provider.to_owned(), why.clone());
        Ok(why)
    }
}

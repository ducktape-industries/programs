//! Which program adapts each AI provider here, and what it is asked: by default
//! `<publisher>/model-adapter-<provider>` of model's own publisher, and otherwise the one an owner of the
//! network turned on (`crates/lib/adapter-rule`).
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, invalid, wrong_state};
use abi::open::{Later, Open};
use adapter_rule::Stands;
use contract::address::{is_at, is_outside, is_served_by, origin};
use contract::sign_in::takes;
use contract::{Adapter, AdapterOf, Chosen, Needs, WayIn};
use identity_role::AsksAccount as _;
use model_adapter_trait::{self as model_adapter, About, Entry, Way};
use store::{Map, PageRequest, PageResponse};

use crate::ACCOUNTS;

pub(crate) const CHOSEN: Map<String, Chosen> = Map::new("adapter/");
const FAMILY: &str = "model-adapter-";

/// The program that is to adapt a provider, and the code of it an owner turned on, if one did.
fn meant(ctx: &QueryCtx, provider: &str) -> Result<(ProgramId, Option<BlobId>), Error> {
    let chosen = CHOSEN.get(ctx, &provider.to_owned())?;
    Ok(match chosen {
        Some(chosen) => (chosen.program, Some(chosen.code)),
        None => (adapter_rule::own(ctx, FAMILY, provider), None),
    })
}

/// The program that adapts a provider and the code it runs, or why none does.
pub(crate) fn of(ctx: &QueryCtx, provider: &str) -> Result<Result<Chosen, String>, Error> {
    let (program, read) = meant(ctx, provider)?;
    Ok(
        match adapter_rule::stands(ctx, FAMILY, &program, read.as_ref())? {
            Stands::On(code) => Ok(Chosen { program, code }),
            Stands::Gone => Err(format!(
                "no program of this network calls {provider}: {program} would, and does not run here"
            )),
            Stands::Unread(runs) => Err(format!(
                "{program} calls {provider} once whoever holds {} holds it too (programs' Own), or a member of the owners group turns on the code it runs now, {}, with Adapt",
                ctx.env().program,
                abi::hex(runs.digest())
            )),
        },
    )
}

/// What the program that adapts a provider says of it. One that can't be read is as none, so that the
/// others are still offered.
pub(crate) fn about(ctx: &QueryCtx, provider: &str) -> Result<Option<About>, Error> {
    let adapter = of(ctx, provider)?.ok();
    Ok(adapter.and_then(|adapter| model_adapter::about(ctx, adapter.program).ok()?))
}

/// What a program says of the provider it adapts, whether or not it is on here. None: no program runs
/// under that name, or it adapts none.
pub(crate) fn named(ctx: &QueryCtx, program: &str) -> Result<Option<About>, Error> {
    if ctx.code_of(program)?.is_none() {
        return Ok(None);
    }
    Ok(model_adapter::about(ctx, program.to_owned()).ok().flatten())
}

/// The word a provider's accounts are kept under, of one that is named by it or by the program that adapts
/// it. An error is why a turn that names that program goes to nobody: another is to adapt the provider here.
pub(crate) fn word_of(ctx: &QueryCtx, provider: String) -> Result<Result<String, String>, Error> {
    let Some(About { provider: word, .. }) = named(ctx, &provider)? else {
        return Ok(Ok(provider));
    };
    let (program, _) = meant(ctx, &word)?;
    Ok(match program == provider {
        true => Ok(word),
        false => Err(format!(
            "{word} is called by {program} here, and not by {provider}: a member of the owners group turns that one on with Adapt, or the settings name the other"
        )),
    })
}

/// What people call a provider, and its own word where nothing here says.
pub(crate) fn name_of(ctx: &QueryCtx, provider: &str) -> Result<String, Error> {
    Ok(about(ctx, provider)?.map_or_else(|| provider.to_owned(), |about| about.name))
}

pub(crate) fn ways(about: &About) -> Vec<Way> {
    let ways = about.ways.iter().filter_map(Open::read);
    ways.filter(takes).collect()
}

/// The providers a program adapts or was turned on for, those the network has an account of first.
pub(crate) fn providers(ctx: &QueryCtx) -> Result<Vec<String>, Error> {
    let own = adapter_rule::own_words(ctx, FAMILY)?;
    let mut providers: BTreeSet<String> = own.into_iter().collect();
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
        Entry::Key(_) | Entry::KeyAt(_) => Needs::Key,
        Entry::Plan(_) | Entry::KeyPage(_) => Needs::SignIn,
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
    adapter_rule::runs_as_read(ctx, program, &chosen.code)?;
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
/// naming one: the one whose address it is, else the one whose server it is on.
pub(crate) fn provider_at(ctx: &QueryCtx, base: &str) -> Result<String, Error> {
    let mut called = Vec::new();
    for provider in providers(ctx)? {
        let about = about(ctx, &provider)?;
        let theirs = about.iter().flat_map(ways).filter_map(|way| way.base);
        called.extend(theirs.map(|theirs| (theirs, provider.clone())));
    }
    let who = |has: fn(&str, &str) -> bool| -> BTreeSet<&str> {
        let theirs = called.iter().filter(|(theirs, _)| has(theirs, base));
        theirs.map(|(_, provider)| provider.as_str()).collect()
    };
    let mut of = who(is_at);
    if of.is_empty() {
        of = who(is_served_by);
    }
    let mut of = of.into_iter();
    match (of.next(), of.next()) {
        (Some(provider), None) => Ok(provider.to_owned()),
        (Some(one), Some(other)) => Err(invalid(format!(
            "{base} is {one}'s and {other}'s alike: Join adds an account of the provider it names"
        ))),
        (None, _) => {
            let called: BTreeSet<&str> = called.iter().map(|(theirs, _)| theirs.as_str()).collect();
            let called: Vec<&str> = called.into_iter().collect();
            Err(invalid(format!(
                "{base} is no provider's: an account calls one of {}. Join adds an account of a server of your own",
                called.join(", ")
            )))
        }
    }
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
    let is_theirs = theirs.iter().any(|theirs| is_served_by(theirs, base));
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

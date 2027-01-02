//! The programs that know a coding agent each, one for each product. One of acp's own publisher,
//! `<publisher>/acp-adapter-<product>`, is on as it runs, and any other once an owner of the network
//! turned it on (`crates/lib/agents/adapter-rule`). An agent's settings name one, so nothing here chooses among
//! them: a person is told here how to set its product up, and the computer an agent runs on reads here
//! which code to ask, and how the sign-ins begin that it takes out of what is said.
use std::collections::BTreeSet;

use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, invalid, unauthorized, wrong_state};
use abi::open::Open;
use acp_adapter_trait::{self as adapter, About, Reads, SHORTEST_LINE, files_in_a_line};
use adapter_rule::Stands;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_role::Command;
use store::Map;

use crate::{Adapter, Choice, PageRequest, PageResponse, SERVER, SetUp, Tried, commands};

/// What an owner said of an adapter.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Chosen {
    /// The code of it they read, and none where they turned it off.
    on: Option<BlobId>,
    /// How its product's sign-ins began by then. They are left out of what is said while it is off, too.
    sign_ins: Vec<String>,
}

pub(crate) const CHOSEN: Map<ProgramId, Chosen> = Map::new("adapter/");
pub const FAMILY: &str = "acp-adapter-";
/// Fewer letters begin too much that is no sign-in.
const LEAST_OF_A_SIGN_IN: usize = 4;

/// The code a program adapts as now, or why it is off.
fn code_of(
    ctx: &QueryCtx,
    program: &str,
    chosen: Option<&Chosen>,
) -> Result<Result<BlobId, String>, Error> {
    if chosen.is_some_and(|chosen| chosen.on.is_none()) {
        return Ok(Err(format!(
            "an owner of the network turned {program} off, and turns it on again with Adapt"
        )));
    }
    let read = chosen.and_then(|chosen| chosen.on.as_ref());
    Ok(match adapter_rule::stands(ctx, FAMILY, program, read)? {
        Stands::On(code) => Ok(code),
        Stands::Gone => Err(format!(
            "{program} does not run here. Somebody adds it like any app (updates' guide, ## Add an app)"
        )),
        Stands::Unread(runs) => Err(format!(
            "{program} is off until a member of the owners group reads the code it runs now, {}, and turns it on with Adapt",
            abi::hex(runs.digest())
        )),
    })
}

/// The rows here that say what owners chose of adapters, for a computer that follows them.
pub fn chosen_rows() -> Vec<u8> {
    CHOSEN.key(&())
}

fn about(ctx: &QueryCtx, program: &str) -> Result<About, String> {
    match adapter::about(ctx, program.to_owned()) {
        Ok(Some(about)) => Ok(about),
        Ok(None) => Err(format!(
            "{program} was built after this acp, which can't read what it says of its product"
        )),
        Err(error) => Err(format!(
            "{program} does not say what it knows: {}",
            error.message
        )),
    }
}

/// A program as an adapter. One that is off says nothing of its product, since nobody's word stands for
/// what it would say.
pub(crate) fn named(ctx: &QueryCtx, program: &str) -> Result<Adapter, Error> {
    let chosen = CHOSEN.get(ctx, &program.to_owned())?;
    let on = match code_of(ctx, program, chosen.as_ref())? {
        Ok(code) => about(ctx, program).map(|about| (code, about)),
        Err(why) => Err(why),
    };
    let kept = chosen.map(|chosen| chosen.sign_ins).unwrap_or_default();
    let off = Adapter {
        program: program.to_owned(),
        code: None,
        product: None,
        name: None,
        maker: None,
        terms: None,
        tried: None,
        files: Vec::new(),
        sign_ins: kept,
        off: None,
    };
    let (code, about) = match on {
        Ok(on) => on,
        Err(why) => {
            return Ok(Adapter {
                off: Some(why),
                ..off
            });
        }
    };
    let mut sign_ins = about.sign_ins;
    sign_ins.retain(|begins| begins.len() >= LEAST_OF_A_SIGN_IN);
    Ok(Adapter {
        code: Some(code),
        product: Some(about.product),
        name: Some(about.name),
        maker: Some(about.maker),
        terms: Some(about.terms),
        tried: about.tried.map(|tried| Tried {
            version: tried.version,
            systems: tried.systems,
        }),
        files: about.files,
        sign_ins,
        ..off
    })
}

/// The files that an agent's models read whole, by the word of the adapter that knows its product: the one its
/// settings name, or, where they name acp itself, the one that knows what its person approved. Where nobody
/// says it, they are taken to read none: an adapter that names none, one that is off, an agent nobody here
/// knows, and where nobody says whose it is. An agent that is handed a file it can't read has its talk filled
/// with letters or its turn broken off, and one that is told in words can still say so.
pub(crate) fn reads(
    ctx: &QueryCtx,
    provider: &str,
    stands: Option<&commands::Stands>,
) -> Result<Open<Reads>, Error> {
    let is_named = provider != ctx.env().program;
    let adapter = match stands {
        _ if is_named => Some(provider),
        Some(commands::Stands::AnyOf { adapter, .. }) => adapter.as_deref(),
        Some(
            commands::Stands::At(_) | commands::Stands::Awaits(_) | commands::Stands::Refused(_),
        )
        | None => None,
    };
    let said = match adapter {
        Some(program) => said(ctx, program)?.and_then(|about| about.reads.0),
        None => None,
    };
    Ok(said.unwrap_or_else(|| {
        Open::of(&Reads {
            media: Vec::new(),
            most: files_in_a_line(SHORTEST_LINE),
            how: None,
        })
    }))
}

/// What an adapter knows of its product, while it is on.
fn said(ctx: &QueryCtx, program: &str) -> Result<Option<About>, Error> {
    let chosen = CHOSEN.get(ctx, &program.to_owned())?;
    let is_on = code_of(ctx, program, chosen.as_ref())?.is_ok();
    Ok(is_on.then(|| about(ctx, program).ok()).flatten())
}

fn programs(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    let own = adapter_rule::own_words(ctx, FAMILY)?;
    let own = own.iter().map(|word| adapter_rule::own(ctx, FAMILY, word));
    let chosen = CHOSEN.all(ctx)?.into_iter().map(|(program, _)| program);
    let every: BTreeSet<ProgramId> = own.chain(chosen).collect();
    Ok(every.into_iter().collect())
}

pub(crate) fn every(ctx: &QueryCtx) -> Result<Vec<Adapter>, Error> {
    let programs = programs(ctx)?;
    programs.iter().map(|program| named(ctx, program)).collect()
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<Adapter>>, Error> {
    let listing = page.listing(ctx, CHOSEN.key(&()))?;
    let page = listing.slice(&programs(ctx)?)?;
    page.try_map(|program| Ok(Open::of(&named(ctx, &program)?)))
}

pub(crate) fn set_up(ctx: &QueryCtx, program: &str, folder: String) -> Result<Open<SetUp>, Error> {
    if let Some(why) = named(ctx, program)?.off {
        return Err(wrong_state(format!(
            "{why}. Adapters lists those this network knows"
        )));
    }
    let set_up = adapter::set_up(ctx, program.to_owned(), folder, SERVER.to_owned())?;
    let set_up = set_up.ok_or_else(|| {
        wrong_state(format!(
            "{program} was built after this acp, which can't read how its product is set up"
        ))
    })?;
    Ok(Open::of(&SetUp {
        install: set_up.install,
        sign_in: set_up.sign_in,
        command: Command {
            file: set_up.file,
            words: set_up.words,
            parts: set_up.parts,
            sha256: None,
            folder: set_up.folder,
            connect: set_up.connect,
        },
    }))
}

fn by_an_owner(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(group) = ownership_role::network_owners(ctx)? else {
        return Err(wrong_state(
            "no owners group is named, a member of which turns an adapter on or off: ownership's NameOwners names the network's",
        ));
    };
    let sender = ctx.sender_account()?;
    if ownership_role::acts_for(ctx, &ownership_role::Party::Group(group), sender)? {
        return Ok(());
    }
    Err(unauthorized(format!(
        "a member of owners group {group} alone turns an adapter on or off. {}",
        ownership_role::asked_of_a_member(ctx, group, "this op")?
    )))
}

pub(crate) fn adapt(ctx: &ExecCtx, program: &ProgramId, choice: Choice) -> Result<(), Error> {
    by_an_owner(ctx)?;
    let chosen = match choice {
        Choice::AsPublished => {
            CHOSEN.remove(ctx, program);
            return Ok(());
        }
        Choice::Off => Chosen {
            on: None,
            sign_ins: named(ctx, program)?.sign_ins,
        },
        Choice::On { code } => {
            adapter_rule::runs_as_read(ctx, program, &code)?;
            let sign_ins = about(ctx, program).map_err(invalid)?.sign_ins;
            let short = sign_ins
                .iter()
                .find(|begins| begins.len() < LEAST_OF_A_SIGN_IN);
            if let Some(short) = short {
                return Err(invalid(format!(
                    "{program} says that a sign-in begins with {short:?}, and too much that is none begins so: it takes {LEAST_OF_A_SIGN_IN} letters or more"
                )));
            }
            Chosen {
                on: Some(code),
                sign_ins,
            }
        }
    };
    CHOSEN.put(ctx, program, &chosen);
    Ok(())
}

/// An owner's word goes on to stand for a program that got another name.
pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let from = from.to_owned();
    if let Some(chosen) = CHOSEN.get(ctx, &from)? {
        CHOSEN.remove(ctx, &from);
        CHOSEN.put(ctx, &to.to_owned(), &chosen);
    }
    Ok(())
}

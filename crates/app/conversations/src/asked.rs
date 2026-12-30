//! What a resource's program is asked: by the traits `resource` and `written`, and by the tags it
//! registered where it was built before them. A program that keeps a conversation's sealed groups with
//! this one says who reads there by those tags too (`shares_the_keeping`).
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use resource_trait::{Described, To, What};
use store::{Map, PageRequest, PageRows};

use crate::linking::{KEEPERS, LINKING};
use crate::state::{
    HEARING, HOOKS, LINK_PLACES, MANNERS, MEMBERSHIP, NAMING, PART_LABELS, PLACES_OF, SEALINGS,
    SWITCHES, Sealing, WRITTEN,
};
use crate::{
    Access, Address, Between, Hearing, Hooks, Label, Linked, Linking, Op, Part, Resource, Switch,
    Tags,
};

/// How what is said at a resource goes, as its program answered it with who reads there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Manner {
    pub threads: bool,
    pub tells_around: bool,
}

pub(crate) struct Answered {
    pub access: Access,
    pub manner: Option<Manner>,
}

pub(crate) fn hands_none_over(program: &str) -> Error {
    wrong_state(format!(
        "{program} hands over messages it kept itself, and conversations takes none over any more: it keeps those of every program as they are written, so leave `hand` null"
    ))
}

pub(crate) fn register(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let Some(program) = crate::opened::program_of(ctx)? else {
        return Err(unauthorized(
            "what answers for a program's resources is registered by the program, as itself",
        ));
    };
    let program = program.to_string();
    match op {
        Op::Register { hooks } => {
            if hooks.hand.is_some() {
                return Err(hands_none_over(&program));
            }
            if hooks.told.is_none() {
                WRITTEN.remove(ctx, &program);
            }
            HOOKS.put(ctx, &program, &hooks);
        }
        Op::RegisterHearing { hearing } => HEARING.put(ctx, &program, &hearing),
        Op::RegisterMembers { members } => MEMBERSHIP.put(ctx, &program, &members),
        Op::RegisterNaming { naming } => NAMING.put(ctx, &program, &naming),
        Op::RegisterWritten { written } => WRITTEN.put(ctx, &program, &written),
        Op::RegisterPartLabel { part_label } => PART_LABELS.put(ctx, &program, &part_label),
        Op::RegisterPlaceOf { place_of } => PLACES_OF.put(ctx, &program, &place_of),
        Op::RegisterLinkPlace { link_place } => LINK_PLACES.put(ctx, &program, &link_place),
        Op::RegisterLinking { linking } => LINKING.put(ctx, &program, &linking),
        Op::RegisterSealing { sealed_only, news } => {
            SEALINGS.put(ctx, &program, &Sealing { sealed_only, news });
        }
        Op::Switch { switch, on } => SWITCHES.put(ctx, &(program, switch), &on),
        other => return Err(invalid(format!("{other:?} registers nothing"))),
    }
    Ok(())
}

fn now(ctx: &QueryCtx, program: &str) -> Result<ProgramId, Error> {
    crate::names::current(ctx, program)
}

/// The resource by the name its program has now; none for one of this program's own, which it does
/// not ask itself about.
fn elsewhere(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Resource>, Error> {
    let program = now(ctx, &resource.program)?;
    let is_elsewhere = program != ctx.env().program;
    Ok(is_elsewhere.then(|| Resource::new(&program, &resource.kind, &resource.id)))
}

fn hooks(ctx: &QueryCtx, program: &str) -> Result<Option<Hooks>, Error> {
    HOOKS.get(ctx, &program.to_owned())
}

fn shares_the_keeping(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let shares = hooks(ctx, program)?.map(|hooks| hooks.told.is_some());
    Ok(match shares {
        Some(false) => SEALINGS.has(ctx, &program.to_owned()),
        Some(true) => true,
        None => false,
    })
}

/// The op a program built before the trait `written` is told of a write by, and in which words.
pub(crate) enum Told {
    ByWritten(u8),
    ByTold(u8),
}

pub(crate) fn told_by(ctx: &QueryCtx, program: &str) -> Result<Option<Told>, Error> {
    if let Some(tag) = WRITTEN.get(ctx, &program.to_owned())? {
        return Ok(Some(Told::ByWritten(tag)));
    }
    let told = hooks(ctx, program)?.and_then(|hooks| hooks.told);
    Ok(told.map(Told::ByTold))
}

/// As [`discussable`], with whether the program is to be told of the writes there: what is kept of a
/// resource until its program says that it changed.
pub(crate) fn kept(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Answered>, Error> {
    let Some(mut said) = discussable(ctx, resource)? else {
        return Ok(None);
    };
    if told_by(ctx, &resource.program)?.is_none() {
        said.access.hears_posts = match elsewhere(ctx, resource)? {
            Some(resource) => written_trait::hears(ctx, &resource)?,
            None => false,
        };
    }
    Ok(Some(said))
}

pub(crate) fn by_tags<T: BorshDeserialize>(
    ctx: &QueryCtx,
    program: &str,
    tags: &Tags,
    fields: Vec<u8>,
    name: &str,
) -> Result<T, Error> {
    let mut request = vec![tags.query];
    request.extend(fields);
    let answer = ctx.query_raw(now(ctx, program)?, request)?;
    match answer.split_first() {
        Some((tag, rest)) if *tag == tags.reply => abi::decode::<T>(rest)
            .map_err(|_| invalid(format!("{program} answered {name} in another shape"))),
        _ => Err(invalid(format!(
            "{program} answered {name} with another reply"
        ))),
    }
}

fn registered<T: BorshDeserialize>(
    ctx: &QueryCtx,
    program: &str,
    table: Map<String, Tags>,
    fields: Vec<u8>,
    name: &str,
) -> Result<Option<T>, Error> {
    match table.get(ctx, &program.to_owned())? {
        Some(tags) => by_tags(ctx, program, &tags, fields, name).map(Some),
        None => Ok(None),
    }
}

fn access(
    ctx: &QueryCtx,
    resource: &Resource,
) -> Result<Option<Option<resource_trait::Access>>, Error> {
    match elsewhere(ctx, resource)? {
        Some(resource) => resource_trait::access_said(ctx, &resource),
        None => Ok(None),
    }
}

fn admits(
    ctx: &QueryCtx,
    resource: &Resource,
    to: To,
    who: Vec<Principal>,
) -> Result<Option<Vec<Principal>>, Error> {
    match elsewhere(ctx, resource)? {
        Some(resource) => resource_trait::admits(ctx, &resource, to, who),
        None => Ok(None),
    }
}

pub(crate) fn discussable(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Answered>, Error> {
    let program = &resource.program;
    if !shares_the_keeping(ctx, program)?
        && let Some(said) = access(ctx, resource)?
    {
        return Ok(said.map(|said| Answered {
            manner: Some(Manner {
                threads: said.threads,
                tells_around: said.tells_around,
            }),
            access: said.into(),
        }));
    }
    let Some(hooks) = hooks(ctx, program)? else {
        return Err(not_found(format!(
            "{program} answers for no resources of its own, so nothing is said at one: a post there is refused"
        )));
    };
    let fields = abi::encode(&(&resource.kind, &resource.id));
    let access: Option<Access> = by_tags(ctx, program, &hooks.discussable, fields, "discussable")?;
    Ok(access.map(|access| Answered {
        access,
        manner: None,
    }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    resource: &Resource,
    sender: &Principal,
) -> Result<bool, Error> {
    let who = vec![sender.clone()];
    if let Some(said) = admits(ctx, resource, To::Post, who)? {
        return Ok(said.contains(sender));
    }
    match hooks(ctx, &resource.program)?.and_then(|hooks| hooks.may_post) {
        Some(tags) => {
            let fields = abi::encode(&(&resource.kind, &resource.id, sender));
            by_tags(ctx, &resource.program, &tags, fields, "may_post")
        }
        None => Ok(false),
    }
}

/// Those of the accounts the resource's program lets take part there, or be named; none outside
/// where it was built with no word on it.
fn those_let(
    ctx: &QueryCtx,
    root_key: &str,
    to: To,
    accounts: Vec<AccountNumber>,
) -> Result<Option<Vec<AccountNumber>>, Error> {
    let Some(resource) = Resource::of_key(crate::address::resource_key(root_key)) else {
        return Ok(None);
    };
    let who = accounts.iter().copied().map(Principal::Account).collect();
    let said = admits(ctx, &resource, to, who)?;
    let said: Option<Vec<AccountNumber>> = match said {
        Some(said) => Some(said.iter().filter_map(Principal::account).collect()),
        None => {
            let table = match to {
                To::BeNamed => NAMING,
                To::TakePart | To::Post | To::Answer => MEMBERSHIP,
            };
            let fields = abi::encode(&(&resource.kind, &resource.id, &accounts));
            registered(ctx, &resource.program, table, fields, "members")?
        }
    };
    let kept = |said: Vec<AccountNumber>| {
        (accounts.into_iter())
            .filter(|account| said.contains(account))
            .collect()
    };
    Ok(said.map(kept))
}

/// Of the accounts asked, those that take part in the resource: each, where its program says none.
pub(crate) fn members(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let said = those_let(ctx, root_key, To::TakePart, accounts.clone())?;
    Ok(said.unwrap_or(accounts))
}

/// Of the accounts asked, those a message there may name: this network's own, where its program
/// says none.
pub(crate) fn nameable(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let said = those_let(ctx, root_key, To::BeNamed, accounts.clone())?;
    Ok(said.unwrap_or_else(|| {
        (accounts.into_iter())
            .filter(|account| !crate::foreign::is_foreign(*account))
            .collect()
    }))
}

pub(crate) fn hearing(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Hearing>, Error> {
    if let Some(said) = access(ctx, resource)? {
        return Ok(said.and_then(|access| access.hearing));
    }
    let fields = abi::encode(&(&resource.kind, &resource.id));
    Ok(registered(ctx, &resource.program, HEARING, fields, "hearing")?.flatten())
}

fn described(
    ctx: &QueryCtx,
    program: &str,
    what: What,
) -> Result<Option<Option<Described>>, Error> {
    let program = now(ctx, program)?;
    if program == ctx.env().program {
        return Ok(None);
    }
    resource_trait::describe(ctx, &program, what)
}

pub(crate) fn label(
    ctx: &QueryCtx,
    resource: &Resource,
    part: &[Part],
) -> Result<Option<Label>, Error> {
    let what = What::Object {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
        part: part.to_vec(),
    };
    if let Some(said) = described(ctx, &resource.program, what)? {
        return Ok(said.and_then(|said| said.label));
    }
    if !part.is_empty() {
        let fields = abi::encode(&(&resource.kind, &resource.id, part));
        return Ok(
            registered(ctx, &resource.program, PART_LABELS, fields, "part label")?.flatten(),
        );
    }
    match hooks(ctx, &resource.program)?.and_then(|hooks| hooks.label) {
        Some(tags) => {
            let fields = abi::encode(&(&resource.kind, &resource.id));
            by_tags(ctx, &resource.program, &tags, fields, "label")
        }
        None => Ok(None),
    }
}

/// Where an object of a program is talked about, by the program's name here.
pub(crate) fn place_of(ctx: &QueryCtx, object: &Resource) -> Result<Option<Address>, Error> {
    let what = What::Object {
        kind: object.kind.clone(),
        id: object.id.clone(),
        part: Vec::new(),
    };
    if let Some(said) = described(ctx, &object.program, what)? {
        return of_its_own(ctx, &object.program, said.map(|said| said.at));
    }
    let fields = abi::encode(&(&object.kind, &object.id));
    let place = registered(ctx, &object.program, PLACES_OF, fields, "place")?.flatten();
    of_its_own(ctx, &object.program, place)
}

fn of_its_own(
    ctx: &QueryCtx,
    program: &str,
    place: Option<Address>,
) -> Result<Option<Address>, Error> {
    let Some(mut at) = place else {
        return Ok(None);
    };
    crate::names::Names::stored(ctx).address(&mut at)?;
    Ok((at.resource.program == program).then_some(at))
}

/// The place the rest of a link of a program's names, and the message there if it names one.
pub(crate) fn link(
    ctx: &QueryCtx,
    program: &str,
    tail: &[String],
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let program = &crate::names::stored(ctx, program)?.to_string();
    let what = What::Link {
        tail: tail.to_vec(),
    };
    if let Some(said) = described(ctx, program, what)? {
        let Some(Described { at, seq, .. }) = said else {
            return Ok(None);
        };
        return Ok(of_its_own(ctx, program, Some(at))?.map(|at| (at, seq)));
    }
    let fields = abi::encode(&tail);
    let place = registered(ctx, program, LINK_PLACES, fields.clone(), "link place")?.flatten();
    if let Some(at) = of_its_own(ctx, program, place)? {
        return Ok(Some((at, None)));
    }
    let Some(tags) = hooks(ctx, program)?.and_then(|hooks| hooks.link) else {
        return Ok(None);
    };
    let named: Option<Linked> = by_tags(ctx, program, &tags, fields, "link")?;
    Ok(named.map(|linked| {
        let at = Address::of(Resource::new(program, &linked.kind, &linked.id));
        (at, linked.seq)
    }))
}

fn manner_key(resource: &Resource) -> (String, String) {
    (resource.program.clone(), resource.key())
}

pub(crate) fn keep_manner(ctx: &ExecCtx, resource: &Resource, manner: Option<&Manner>) {
    if let Some(manner) = manner {
        MANNERS.put(ctx, &manner_key(resource), manner);
    }
}

pub(crate) fn forget_manner(ctx: &ExecCtx, resource: &Resource) {
    MANNERS.remove(ctx, &manner_key(resource));
}

fn is_on(manner: &Manner, switch: Switch) -> bool {
    match switch {
        Switch::Threads => manner.threads,
        Switch::NotifyParent => manner.tells_around,
    }
}

fn turned(ctx: &QueryCtx, program: &str, switch: Switch) -> Result<Option<bool>, Error> {
    SWITCHES.get(ctx, &(program.to_owned(), switch))
}

pub(crate) fn has(ctx: &QueryCtx, resource: &Resource, switch: Switch) -> Result<bool, Error> {
    if let Some(manner) = MANNERS.get(ctx, &manner_key(resource))? {
        return Ok(is_on(&manner, switch));
    }
    let turned = turned(ctx, &resource.program, switch)?;
    Ok(turned.unwrap_or(switch.default_on()))
}

/// What a program turned on for all its resources; for one that answers by the trait, as one of
/// them has it.
pub(crate) fn switches(ctx: &QueryCtx, program: &str) -> Result<Vec<(Switch, bool)>, Error> {
    let one = MANNERS.prefix_of(&program.to_owned()).limit(1);
    let of_one = MANNERS.scan(ctx, one)?.into_iter().next();
    let mut switches = Vec::new();
    for switch in Switch::ALL {
        let on = match &of_one {
            Some((_, manner)) => is_on(manner, switch),
            None => turned(ctx, program, switch)?.unwrap_or(switch.default_on()),
        };
        switches.push((switch, on));
    }
    Ok(switches)
}

pub(crate) fn keepers_of_links(ctx: &QueryCtx) -> Result<Vec<String>, Error> {
    let registered = LINKING.all(ctx)?.into_iter().map(|(program, _)| program);
    let mut keepers: Vec<String> = KEEPERS.all(ctx)?.into_iter().chain(registered).collect();
    keepers.sort();
    keepers.dedup();
    Ok(keepers)
}

pub(crate) fn links(
    ctx: &QueryCtx,
    program: &str,
    at: &Address,
    between: &[Between],
    page: &PageRequest,
) -> Result<PageRows<Open<Linking>>, Error> {
    let (asked, stretches) = (at.clone(), between.to_vec());
    let said = resource_trait::links(ctx, &now(ctx, program)?, asked, stretches, page.clone())?;
    if let Some(said) = said {
        return Ok(said);
    }
    let fields = abi::encode(&(at, between, page));
    let told = registered(ctx, program, LINKING, fields, "linking")?;
    Ok(told.unwrap_or(PageRows {
        items: Vec::new(),
        next: None,
    }))
}

//! Which resources have conversations: the hooks each program registered, the access its program
//! told for a resource as its conversation was made or retold, who follows each, and the posts
//! told back to a program that hears them.
use ::program::{
    Error, ExecCtx, Origin, Principal, ProgramId, QueryCtx, Reply as Answer, already_exists,
    invalid, not_found, unauthorized,
};

use crate::state::{
    ACCESS, FOLLOWED, FOLLOWING, HANDING, HOOKS, LINK_PLACES, MESSAGE_IDS, PART_LABELS, PLACES_OF,
    POST_WATCHERS, SEALINGS, SWITCHES, Sealing, WRITTEN,
};
use crate::{
    Access, AccountNumber, Address, Hooks, NewsTold, Posted, Posting, Readers, Resource, Switch,
    Tags, Written,
};

fn access_key(root_key: &str) -> String {
    crate::address::resource_key(root_key).to_owned()
}

pub(crate) fn program_of(ctx: &ExecCtx) -> Result<Option<ProgramId>, Error> {
    match &ctx.env().origin {
        Origin::Program(program) => crate::names::stored(ctx, program).map(Some),
        Origin::Root | Origin::Signed(_) => Ok(None),
    }
}

pub(crate) fn register(ctx: &ExecCtx, hooks: Hooks) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized("Register comes from a program, as itself"));
    };
    match hooks.hand {
        Some(_) => HANDING.insert(ctx, &program.to_string()),
        None => HANDING.remove(ctx, &program.to_string()),
    }
    HOOKS.put(ctx, &program.to_string(), &hooks);
    Ok(())
}

pub(crate) fn register_part_label(ctx: &ExecCtx, part_label: Tags) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterPartLabel comes from a program, as itself",
        ));
    };
    PART_LABELS.put(ctx, &program.to_string(), &part_label);
    Ok(())
}

pub(crate) fn place_label(ctx: &QueryCtx, at: &Address) -> Result<Option<crate::Label>, Error> {
    let part = at.timeline();
    if part.is_empty() {
        return label(ctx, &at.resource);
    }
    let Some(tags) = PART_LABELS.get(ctx, &at.resource.program)? else {
        return Ok(None);
    };
    let fields = abi::encode(&(
        at.resource.kind.clone(),
        at.resource.id.clone(),
        part.to_vec(),
    ));
    ask(ctx, &at.resource.program, &tags, fields, "part label")
}

pub(crate) fn register_place_of(ctx: &ExecCtx, place_of: Tags) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterPlaceOf comes from a program, as itself",
        ));
    };
    PLACES_OF.put(ctx, &program.to_string(), &place_of);
    Ok(())
}

fn place_of(ctx: &QueryCtx, object: &Resource) -> Result<Option<Address>, Error> {
    let Some(tags) = PLACES_OF.get(ctx, &object.program)? else {
        return Ok(None);
    };
    let fields = abi::encode(&(object.kind.clone(), object.id.clone()));
    let place = ask(ctx, &object.program, &tags, fields, "place")?;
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

pub(crate) fn register_link_place(ctx: &ExecCtx, link_place: Tags) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterLinkPlace comes from a program, as itself",
        ));
    };
    LINK_PLACES.put(ctx, &program.to_string(), &link_place);
    Ok(())
}

fn link_place(ctx: &QueryCtx, program: &str, tail: &[String]) -> Result<Option<Address>, Error> {
    let program = crate::names::stored(ctx, program)?;
    let Some(tags) = LINK_PLACES.get(ctx, &program)? else {
        return Ok(None);
    };
    let fields = abi::encode(&tail.to_vec());
    let place = ask(ctx, &program, &tags, fields, "link place")?;
    of_its_own(ctx, &program, place)
}

pub(crate) fn register_sealing(ctx: &ExecCtx, sealed_only: Tags, news: u8) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterSealing comes from a program, as itself",
        ));
    };
    SEALINGS.put(ctx, &program.to_string(), &Sealing { sealed_only, news });
    Ok(())
}

pub(crate) fn takes_sealed_alone(ctx: &QueryCtx, root_key: &str) -> Result<bool, Error> {
    let kept_to_peers =
        access(ctx, root_key)?.is_some_and(|access| matches!(access.readers, Readers::Peers(_)));
    match Resource::of_key(root_key).filter(|_| kept_to_peers) {
        Some(resource) => sealed_only(ctx, &resource),
        None => Ok(false),
    }
}

pub(crate) fn sealed_only(ctx: &QueryCtx, resource: &Resource) -> Result<bool, Error> {
    let Some(sealing) = SEALINGS.get(ctx, &resource.program)? else {
        return Ok(false);
    };
    let fields = abi::encode(&(resource.kind.clone(), resource.id.clone()));
    ask(
        ctx,
        &resource.program,
        &sealing.sealed_only,
        fields,
        "sealed only",
    )
}

pub(crate) fn tell_news(ctx: &ExecCtx, resource: &Resource, told: &NewsTold) -> Result<(), Error> {
    let Some(sealing) = SEALINGS.get(ctx, &resource.program)? else {
        return Err(::program::wrong_state(format!(
            "{} registered no sealing, so nothing sealed in its conversations crosses to another network",
            resource.program
        )));
    };
    let payload = [vec![sealing.news], abi::encode(told)].concat();
    ctx.emit_raw(
        crate::names::current(ctx, &resource.program)?,
        payload,
        Answer::None,
    );
    Ok(())
}

pub(crate) fn group_named(ctx: &QueryCtx, root_key: &str) -> Result<Vec<u8>, Error> {
    let resource = Resource::of_key(root_key)
        .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
    let named = discussable(ctx, &resource)?.and_then(|access| access.group);
    Ok(named.unwrap_or_else(|| crate::group_id(&ctx.env().chain_id, root_key)))
}

pub(crate) fn switch(ctx: &ExecCtx, switch: Switch, on: bool) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized("Switch comes from a program, as itself"));
    };
    SWITCHES.put(ctx, &(program.to_string(), switch), &on);
    Ok(())
}

pub(crate) fn is_on(ctx: &QueryCtx, program: &str, switch: Switch) -> Result<bool, Error> {
    let turned = SWITCHES.get(ctx, &(program.to_owned(), switch))?;
    Ok(turned.unwrap_or(switch.default_on()))
}

pub(crate) fn switches(ctx: &QueryCtx, program: &str) -> Result<Vec<(Switch, bool)>, Error> {
    let mut switches = Vec::new();
    for switch in Switch::ALL {
        switches.push((switch, is_on(ctx, program, switch)?));
    }
    Ok(switches)
}

pub(crate) fn may_thread(ctx: &QueryCtx, root_key: &str, thread: Option<u64>) -> Result<(), Error> {
    let Some(resource) = Resource::of_key(root_key) else {
        return Ok(());
    };
    let is_a_reply = thread.is_some();
    if !is_a_reply {
        return Ok(());
    }
    if is_on(ctx, &resource.program, Switch::Threads)? {
        return Ok(());
    }
    Err(invalid(format!(
        "{} takes no thread replies: post in the conversation itself, with no message in the anchor",
        resource.program
    )))
}

pub(crate) fn unclaimed(ctx: &QueryCtx, message_id: &str) -> Result<(), Error> {
    if MESSAGE_IDS.has(ctx, &message_id.to_owned()) {
        return Err(already_exists(format!(
            "message {message_id} stands already, so nothing was posted: if it is this very post, it landed before (MessageById reads it), and another takes a new message id"
        )));
    }
    for program in HANDING.all(ctx)? {
        let Some(hand) = hooks(ctx, &program)?.hand else {
            continue;
        };
        let fields = abi::encode(&message_id.to_owned());
        if ask::<bool>(ctx, &program, &hand.holds, fields, "holds")? {
            return Err(already_exists(format!(
                "message {message_id} is still {program}'s, which is handing its history over: choose a new message id"
            )));
        }
    }
    Ok(())
}

pub(crate) fn from_its_program(ctx: &ExecCtx, resource: &Resource) -> Result<(), Error> {
    match ctx.sent_by_program(&resource.program)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only {} writes this, for its own resources",
            resource.program
        ))),
    }
}

fn hooks(ctx: &QueryCtx, program: &str) -> Result<Hooks, Error> {
    HOOKS.get(ctx, &program.to_owned())?.ok_or_else(|| {
        not_found(format!(
            "{program} has registered no discussable resources: a post there is refused"
        ))
    })
}

pub(crate) fn ask<T: borsh::BorshDeserialize>(
    ctx: &QueryCtx,
    program: &str,
    tags: &Tags,
    fields: Vec<u8>,
    name: &str,
) -> Result<T, Error> {
    let mut request = vec![tags.query];
    request.extend(fields);
    let answer = ctx.query_raw(crate::names::current(ctx, program)?, request)?;
    match answer.split_first() {
        Some((tag, rest)) if *tag == tags.reply => abi::decode::<T>(rest)
            .map_err(|_| invalid(format!("{program} answered {name} in another shape"))),
        _ => Err(invalid(format!(
            "{program} answered {name} with another reply"
        ))),
    }
}

fn discussable(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Access>, Error> {
    let hooks = hooks(ctx, &resource.program)?;
    let fields = abi::encode(&(resource.kind.clone(), resource.id.clone()));
    ask(
        ctx,
        &resource.program,
        &hooks.discussable,
        fields,
        "discussable",
    )
}

pub(crate) fn opened(ctx: &ExecCtx, root_key: &str) -> Result<Access, Error> {
    if let Some(access) = ACCESS.get(ctx, &access_key(root_key))? {
        return Ok(access);
    }
    let resource = Resource::of_key(root_key)
        .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
    let Some(access) = discussable(ctx, &resource)? else {
        return Err(not_found(format!(
            "{} has no {} {}: LinkedAt answers the address a duck:// link names",
            resource.program, resource.kind, resource.id
        )));
    };
    ACCESS.put(ctx, &access_key(root_key), &access);
    Ok(access)
}

pub(crate) fn linked(
    ctx: &QueryCtx,
    program: &str,
    tail: &[String],
) -> Result<Option<(Resource, Option<u64>)>, Error> {
    let Some(hooks) = HOOKS.get(ctx, &crate::names::stored(ctx, program)?)? else {
        return Ok(None);
    };
    let Some(tags) = hooks.link else {
        return Ok(None);
    };
    let named: Option<crate::Linked> =
        ask(ctx, program, &tags, abi::encode(&tail.to_vec()), "link")?;
    Ok(named.map(|linked| (Resource::new(program, &linked.kind, &linked.id), linked.seq)))
}

pub(crate) fn named(ctx: &QueryCtx, link: &str) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Ok(link) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    let here = crate::quoted::this_chain(ctx);
    if here.as_ref() != Some(&link.chain) {
        return Ok(None);
    }
    if ctx.same_program(&link.program, crate::PROGRAM)? {
        let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
        return Ok(crate::link::of(&tail));
    }
    if let Some(at) = link_place(ctx, &link.program, &link.tail)? {
        return Ok(Some((at, None)));
    }
    let named = linked(ctx, &link.program, &link.tail)?;
    Ok(named.map(|(resource, seq)| (Address::of(resource), seq)))
}

pub(crate) fn discussed_at(
    ctx: &QueryCtx,
    link: &str,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Some((mut at, message)) = named(ctx, link)? else {
        return Ok(None);
    };
    let Some(seq) = message else {
        return Ok(Some((at, None)));
    };
    crate::names::Names::stored(ctx).address(&mut at)?;
    let Some(said) = crate::state::stored(ctx, &(at.resource.key(), seq))? else {
        return Ok(None);
    };
    let place = crate::discussion::of(ctx, &said.row())?.place();
    Ok(place.map(|place| (place, message)))
}

pub(crate) fn told(ctx: &QueryCtx, root_key: &str) -> Result<Option<Access>, Error> {
    ACCESS.get(ctx, &access_key(root_key))
}

pub(crate) fn access(ctx: &QueryCtx, root_key: &str) -> Result<Option<Access>, Error> {
    if let Some(access) = told(ctx, root_key)? {
        return Ok(Some(access));
    }
    let Some(resource) = Resource::of_key(root_key) else {
        return Ok(None);
    };
    if !HOOKS.has(ctx, &resource.program) {
        return Ok(None);
    }
    discussable(ctx, &resource)
}

pub(crate) fn retell(ctx: &ExecCtx, kind: String, id: String) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "Retell comes from a resource's program, as itself",
        ));
    };
    let resource = Resource {
        program: program.to_string(),
        kind,
        id,
    };
    resource.check()?;
    let root_key = resource.key();
    match discussable(ctx, &resource)? {
        Some(access) => {
            crate::sealed::stays_with_its_readers(ctx, &root_key, &access)?;
            ACCESS.put(ctx, &root_key, &access);
            crate::leases::vacate_who_may_not_post(ctx, &root_key)?;
        }
        None => {
            ACCESS.remove(ctx, &root_key);
        }
    }
    access_changed(ctx, resource, None)?;
    crate::live::refresh(ctx, &root_key)
}

fn access_changed(
    ctx: &ExecCtx,
    mut resource: Resource,
    account: Option<AccountNumber>,
) -> Result<(), Error> {
    let root_key = resource.key();
    crate::names::Names::current(ctx).resource(&mut resource)?;
    let said = crate::watchers::Said {
        root_key,
        thread: None,
        kind: crate::ACCESS_KIND,
        by: None,
        text: "who may post here may have changed".to_owned(),
        event: abi::encode(&crate::AccessChanged { resource, account }),
    };
    crate::watchers::announce_sealed_or_not(ctx, said)
}

pub(crate) fn may_post(ctx: &ExecCtx, root_key: &str, sender: &Principal) -> Result<(), Error> {
    opened(ctx, root_key)?;
    admits(ctx, root_key, sender)
}

pub(crate) fn admits(ctx: &QueryCtx, root_key: &str, sender: &Principal) -> Result<(), Error> {
    let Some(access) = ACCESS.get(ctx, &access_key(root_key))? else {
        return Err(not_found(format!("{root_key} has no conversation yet")));
    };
    if access.moving {
        return Err(::program::wrong_state(format!(
            "{root_key} is still moving its history over: it takes posts once that lands"
        )));
    }
    let resource = Resource::of_key(root_key)
        .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
    match access.posting {
        Posting::Anyone => Ok(()),
        Posting::Closed => Err(::program::wrong_state(format!(
            "{} {} {} takes no posts now, until its own program opens it again",
            resource.program, resource.kind, resource.id
        ))),
        Posting::Asked => {
            let hooks = hooks(ctx, &resource.program)?;
            let Some(tags) = hooks.may_post else {
                return Err(invalid(format!(
                    "{} asks who posts but registered no may_post",
                    resource.program
                )));
            };
            let fields = abi::encode(&(resource.kind.clone(), resource.id.clone(), sender.clone()));
            match ask::<bool>(ctx, &resource.program, &tags, fields, "may_post")? {
                true => Ok(()),
                false => Err(unauthorized(format!(
                    "{} says you may not post in {} {}. {}",
                    resource.program,
                    resource.kind,
                    resource.id,
                    ctx.env().ask_to_sign(
                        &format!("whoever owns the {}", resource.kind),
                        &format!(
                            "the op of {} that lets you in, where it has one",
                            resource.program
                        )
                    )
                ))),
            }
        }
    }
}

pub(crate) fn announce_post(
    ctx: &ExecCtx,
    root_key: &str,
    mut posted: Posted,
) -> Result<(), Error> {
    crate::names::Names::current(ctx).resource(&mut posted.resource)?;
    let by = match (&posted.author, posted.notice) {
        (Principal::Account(account), false) => Some(*account),
        _ => None,
    };
    let event = abi::encode(&posted);
    crate::watchers::tell(ctx, &POST_WATCHERS, &event)?;
    let said = crate::watchers::Said {
        root_key: root_key.to_owned(),
        thread: posted.thread,
        kind: crate::POSTED_KIND,
        by,
        text: format!("message {} posted", posted.seq),
        event,
    };
    crate::watchers::announce(ctx, said)
}

pub(crate) fn register_written(ctx: &ExecCtx, written: u8) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterWritten comes from a program, as itself",
        ));
    };
    WRITTEN.put(ctx, &program.to_string(), &written);
    Ok(())
}

pub(crate) fn tell_program(ctx: &ExecCtx, root_key: &str, written: Written) -> Result<(), Error> {
    let Some(access) = ACCESS.get(ctx, &access_key(root_key))? else {
        return Ok(());
    };
    if !access.hears_posts {
        return Ok(());
    }
    let Some(resource) = Resource::of_key(root_key) else {
        return Ok(());
    };
    let Some(payload) = heard_as(ctx, &resource.program, written)? else {
        return Ok(());
    };
    ctx.emit_raw(
        crate::names::current(ctx, &resource.program)?,
        payload,
        Answer::None,
    );
    Ok(())
}

fn heard_as(ctx: &QueryCtx, program: &str, written: Written) -> Result<Option<Vec<u8>>, Error> {
    let (tag, heard) = match WRITTEN.get(ctx, &program.to_owned())? {
        Some(tag) => (Some(tag), Some(abi::encode(&written))),
        None => (
            hooks(ctx, program)?.told,
            written.told().map(|told| abi::encode(&told)),
        ),
    };
    Ok(tag
        .zip(heard)
        .map(|(tag, heard)| [vec![tag], heard].concat()))
}

pub(crate) fn follow(
    ctx: &ExecCtx,
    sender: &Principal,
    resource: &Resource,
    account: AccountNumber,
    following: bool,
) -> Result<(), Error> {
    resource.check()?;
    let root_key = resource.key();
    let access = opened(ctx, &root_key)?;
    let by_program = from_its_program(ctx, resource).is_ok();
    let by_self = matches!(sender, Principal::Account(number) if *number == account);
    let kept_to_members = access.posting == Posting::Asked || access.group.is_some();
    let for_itself_where_anyone_posts = by_self && !kept_to_members;
    if !by_program && !for_itself_where_anyone_posts {
        return Err(unauthorized(
            "you follow for yourself where anyone posts; a resource's program follows for anyone in it",
        ));
    }
    match following {
        true => {
            followed_by(ctx, &root_key, account);
            if by_program {
                crate::sealed::seated(ctx, &root_key, &Principal::Account(account))?;
            }
        }
        false => {
            FOLLOWING.remove(ctx, &(root_key.clone(), account));
            FOLLOWED.remove(ctx, &(account, root_key.clone()));
            crate::sealed::unseated(ctx, &root_key, account)?;
            if kept_to_members {
                let account = Principal::Account(account);
                crate::leases::vacate(ctx, &root_key, |holder| *holder == account)?;
            }
            if by_program {
                access_changed(ctx, resource.clone(), Some(account))?;
            }
        }
    }
    crate::live::followed(ctx, &root_key, account, following)
}

pub(crate) fn followed_by(ctx: &ExecCtx, root_key: &str, account: AccountNumber) {
    FOLLOWING.insert(ctx, &(access_key(root_key), account));
    FOLLOWED.insert(ctx, &(account, access_key(root_key)));
}

pub(crate) fn peers(ctx: &QueryCtx, root_key: &str) -> Result<Option<Vec<AccountNumber>>, Error> {
    Ok(ACCESS
        .get(ctx, &access_key(root_key))?
        .and_then(|access| match access.readers {
            Readers::Peers(peers) => Some(peers),
            Readers::Anyone => None,
        }))
}

pub(crate) fn follows(ctx: &QueryCtx, root_key: &str, account: AccountNumber) -> bool {
    FOLLOWING.has(ctx, &(access_key(root_key), account))
}

fn told_of(ctx: &QueryCtx, resource: &Resource) -> Result<Option<String>, Error> {
    if resource.program != ctx.env().program {
        return Ok(Some(resource.key()));
    }
    let said = MESSAGE_IDS.get(ctx, &resource.id)?;
    Ok(said.map(|(root_key, _)| root_key))
}

pub(crate) fn shown<T>(
    ctx: &QueryCtx,
    reader: &crate::reader::Reader,
    resource: &Resource,
    told: Option<T>,
) -> Result<Option<T>, Error> {
    if resource.program == ctx.env().program && resource.kind == crate::attributed::REPORT {
        return Ok(match told {
            Some(told) if reader.operates(ctx)? => Some(told),
            _ => None,
        });
    }
    let (Some(told), Some(root_key)) = (told, told_of(ctx, resource)?) else {
        return Ok(None);
    };
    Ok(reader.may_read(ctx, &root_key)?.then_some(told))
}

pub(crate) fn place_shown(
    ctx: &QueryCtx,
    reader: &crate::reader::Reader,
    object: &Resource,
) -> Result<Option<Address>, Error> {
    let Some(at) = place_of(ctx, object)? else {
        return Ok(None);
    };
    let resource = at.resource.clone();
    shown(ctx, reader, &resource, Some(at))
}

pub(crate) fn label(ctx: &QueryCtx, resource: &Resource) -> Result<Option<crate::Label>, Error> {
    if resource.program == ctx.env().program {
        return match resource.kind.as_str() {
            crate::attributed::MESSAGE => message_label(ctx, &resource.id),
            crate::attributed::REPORT => crate::reports::label(ctx, &resource.id),
            _ => Ok(None),
        };
    }
    let Some(tags) = HOOKS
        .get(ctx, &resource.program)?
        .and_then(|hooks| hooks.label)
    else {
        return Ok(None);
    };
    let fields = abi::encode(&(resource.kind.clone(), resource.id.clone()));
    ask(ctx, &resource.program, &tags, fields, "label")
}

fn message_label(ctx: &QueryCtx, message_id: &str) -> Result<Option<crate::Label>, Error> {
    let Some((root_key, seq)) = MESSAGE_IDS.get(ctx, &message_id.to_owned())? else {
        return Ok(None);
    };
    let Some(mut at) = crate::Address::of_root_key(&root_key) else {
        return Ok(None);
    };
    let Some(named) = label(ctx, &at.resource)? else {
        return Ok(None);
    };
    crate::names::Names::current(ctx).address(&mut at)?;
    Ok(Some(crate::Label {
        title: named.title,
        path: crate::link::path(&at, Some(seq)),
    }))
}

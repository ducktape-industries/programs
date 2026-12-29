//! Which resources have conversations: the access its program told for a resource as its
//! conversation was made or changed, who follows each, and the posts told back to a program that
//! hears them.
use ::program::{
    Error, ExecCtx, Origin, Principal, ProgramId, QueryCtx, Reply as Answer, already_exists, code,
    invalid, not_found, unauthorized,
};

use crate::asked::{self, Answered, by_tags};
use crate::state::{
    ACCESS, FOLLOWED, FOLLOWING, HANDING, HOOKS, MESSAGE_IDS, POST_WATCHERS, SEALINGS, WRITTEN,
};
use crate::{
    Access, AccountNumber, Address, NewsTold, Posted, Posting, Readers, Resource, Switch, Written,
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

pub(crate) fn place_label(ctx: &QueryCtx, at: &Address) -> Result<Option<crate::Label>, Error> {
    let part = at.timeline();
    if part.is_empty() {
        return label(ctx, &at.resource);
    }
    asked::label(ctx, &at.resource, part)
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
    by_tags(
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
    let named = asked::discussable(ctx, &resource)?.and_then(|said| said.access.group);
    Ok(named.unwrap_or_else(|| crate::group_id(&ctx.env().chain_id, root_key)))
}

pub(crate) fn may_thread(ctx: &QueryCtx, root_key: &str, thread: Option<u64>) -> Result<(), Error> {
    let Some(resource) = Resource::of_key(root_key) else {
        return Ok(());
    };
    let is_a_reply = thread.is_some();
    if !is_a_reply {
        return Ok(());
    }
    if asked::has(ctx, &resource, Switch::Threads)? {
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
        let Some(hand) = HOOKS.get(ctx, &program)?.and_then(|hooks| hooks.hand) else {
            continue;
        };
        let fields = abi::encode(&message_id.to_owned());
        if by_tags::<bool>(ctx, &program, &hand.holds, fields, "holds")? {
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

pub(crate) fn opened(ctx: &ExecCtx, root_key: &str) -> Result<Access, Error> {
    if let Some(access) = ACCESS.get(ctx, &access_key(root_key))? {
        return Ok(access);
    }
    let resource = Resource::of_key(root_key)
        .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
    let Some(said) = asked::discussable(ctx, &resource)? else {
        return Err(not_found(format!(
            "{} has no {} {}: LinkedAt answers the address a duck:// link names",
            resource.program, resource.kind, resource.id
        )));
    };
    ACCESS.put(ctx, &access_key(root_key), &said.access);
    asked::keep_manner(ctx, &resource, said.manner.as_ref());
    Ok(said.access)
}

pub(crate) fn named(ctx: &QueryCtx, link: &str) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Ok(link) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    let here = crate::quoted::this_chain(ctx);
    if here.as_ref() != Some(&link.chain) {
        return Ok(None);
    }
    if ctx.same_program(&link.program, &ctx.env().program)? {
        let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
        return Ok(crate::link::of(&tail));
    }
    asked::link(ctx, &link.program, &link.tail)
}

pub(crate) fn discussed_at(
    ctx: &QueryCtx,
    link: &str,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    placed(ctx, named(ctx, link)?)
}

/// Where a message named by its seq is said: the thread it opens or stands in.
pub(crate) fn placed(
    ctx: &QueryCtx,
    named: Option<(Address, Option<u64>)>,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Some((mut at, message)) = named else {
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
    match asked::discussable(ctx, &resource) {
        Ok(said) => Ok(said.map(|said| said.access)),
        Err(refusal) if refusal.code == code::NOT_FOUND => Ok(None),
        Err(refusal) => Err(refusal),
    }
}

pub(crate) fn retell(ctx: &ExecCtx, kind: String, id: String) -> Result<(), Error> {
    let Some(program) = program_of(ctx)? else {
        return Err(unauthorized(
            "Retell comes from a resource's program, as itself",
        ));
    };
    access_told(ctx, Resource::new(&program, &kind, &id))
}

/// What the resource's program answers of who reads and posts there changed.
pub(crate) fn access_told(ctx: &ExecCtx, resource: Resource) -> Result<(), Error> {
    resource.check()?;
    let root_key = resource.key();
    match asked::discussable(ctx, &resource)? {
        Some(Answered { access, manner }) => {
            crate::sealed::stays_with_its_readers(ctx, &root_key, &access)?;
            ACCESS.put(ctx, &root_key, &access);
            asked::keep_manner(ctx, &resource, manner.as_ref());
            crate::leases::vacate_who_may_not_post(ctx, &root_key)?;
        }
        None => {
            ACCESS.remove(ctx, &root_key);
            asked::forget_manner(ctx, &resource);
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
        Posting::Asked => match asked::may_post(ctx, &resource, sender)? {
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
        },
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
            HOOKS
                .get(ctx, &program.to_owned())?
                .and_then(|hooks| hooks.told),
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
    let Some(at) = asked::place_of(ctx, object)? else {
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
    asked::label(ctx, resource, &[])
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

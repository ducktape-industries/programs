//! What each network may use here, one list by that network's id. Every op that lets a role in or
//! shuts it changes that list, and only here: the links to the network then hear or stop hearing the
//! role, the programs that keep something by network are told, the other end is told its list anew, and
//! what this one's people were asked about it is over. A list stands whether a link does or not, so a
//! link opened later finds it.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};

use super::{asking, carriage, link, open_links, standing, steward, welcome};
use crate::announced;
use crate::connect::allows_key;
use crate::queries::{newest_confirmed, position};
use crate::state::{
    ALLOWS, CHOSEN, CLOSING, HEARING, LINKS, REFUSED, THEIRS, WELCOMES, WRITTEN_AT, written_now,
};
use crate::{Allows, Answer, EveryLink, LinkId, NetworkId, OpenedBy, Position, is_protocol_role};

pub(crate) fn allows(ctx: &QueryCtx, network: &NetworkId) -> Result<Allows, Error> {
    Ok(ALLOWS.get(ctx, network)?.unwrap_or_default())
}

fn by_answer(answer: Option<Answer>) -> Option<OpenedBy> {
    match answer? {
        Answer::Named => Some(OpenedBy::Name),
        Answer::Door => Some(OpenedBy::Door),
        Answer::Declined | Answer::Other(_) => None,
    }
}

/// What opens `role` to a link: its network's list, or the role's own program, which takes every link.
/// Nothing does for a closed one, nor for any while they all close.
pub(crate) fn opened_by(ctx: &QueryCtx, id: LinkId, role: &str) -> Result<Option<OpenedBy>, Error> {
    let Some(row) = LINKS.get(ctx, &id)? else {
        return Ok(None);
    };
    if row.closed || CLOSING.get(ctx)?.is_some() {
        return Ok(None);
    }
    match by_answer(allows(ctx, &row.network)?.answer(role)) {
        Some(by) => Ok(Some(by)),
        None => Ok(carriage::to_every_link(ctx, role)?.map(|_| OpenedBy::Program)),
    }
}

/// Refuses a run that would let somebody in while every link closes.
pub(super) fn linking(ctx: &QueryCtx) -> Result<(), Error> {
    match CLOSING.get(ctx)? {
        None => Ok(()),
        Some(()) => Err(wrong_state(
            "this network is closing every link it has, one a block: say what another may do here once that is over",
        )),
    }
}

/// Every role has a program here that fills it, or an answer from when it had one: a mistyped name
/// would let nothing in, and nobody would hear of it.
pub(super) fn known(ctx: &QueryCtx, list: &Allows, roles: &[String]) -> Result<(), Error> {
    let filled = |role: &str| ctx.env().roles.get(role).is_some();
    let unknown = roles
        .iter()
        .find(|role| list.answer(role).is_none() && !filled(role));
    match unknown {
        None => Ok(()),
        Some(role) => Err(invalid(format!(
            "no program here fills {role}: Usable lists the roles a network can be let use here"
        ))),
    }
}

/// The network has a list from its first link on, an empty one where it may use nothing.
pub(super) fn begins(ctx: &ExecCtx, id: LinkId, network: NetworkId) -> Result<(), Error> {
    let Some(list) = ALLOWS.get(ctx, &network)? else {
        ALLOWS.put(ctx, &network, &Allows::default());
        written_now(ctx, allows_key(&network));
        return Ok(());
    };
    for role in list.open().filter(|role| is_protocol_role(role)) {
        HEARING.insert(ctx, &(id, role.to_owned()));
    }
    Ok(())
}

pub(super) fn changed(ctx: &ExecCtx, network: NetworkId, after: Allows) -> Result<(), Error> {
    let before = ALLOWS.get(ctx, &network)?;
    if before.as_ref() != Some(&after) {
        written(ctx, network, &before.unwrap_or_default(), &after)?;
    }
    asking::answered(ctx, network)
}

fn written(
    ctx: &ExecCtx,
    network: NetworkId,
    before: &Allows,
    after: &Allows,
) -> Result<(), Error> {
    ALLOWS.put(ctx, &network, after);
    written_now(ctx, allows_key(&network));
    let links = open_links(ctx, network)?;
    let roles: BTreeSet<&str> = before.open().chain(after.open()).collect();
    for role in roles {
        let was = by_answer(before.answer(role));
        let is = by_answer(after.answer(role));
        if was == is {
            continue;
        }
        for id in &links {
            hears(ctx, *id, role, was, is);
        }
        announced::lets(ctx, network, role, is);
    }
    for id in links {
        standing::tell_anew(ctx, id)?;
    }
    Ok(())
}

fn hears(ctx: &ExecCtx, id: LinkId, role: &str, was: Option<OpenedBy>, is: Option<OpenedBy>) {
    if !is_protocol_role(role) {
        return;
    }
    let key = (id, role.to_owned());
    match (was, is) {
        (None, Some(_)) => HEARING.insert(ctx, &key),
        (Some(_), None) => HEARING.remove(ctx, &key),
        _ => {}
    }
}

/// Lets a network this one names use roles here, and one it kept out ask again.
pub(super) fn named(ctx: &ExecCtx, network: &NetworkId, list: &mut Allows, roles: &[String]) {
    REFUSED.remove(ctx, network);
    WRITTEN_AT.remove(ctx, &crate::connect::refused_key(network));
    for role in roles {
        list.say(role, Answer::Named);
    }
}

/// Lets a network this one connects with use these roles and no other. What its program takes from every
/// link stays as it is, since no list shuts that.
pub(super) fn named_alone(
    ctx: &ExecCtx,
    network: &NetworkId,
    list: &mut Allows,
    roles: &[String],
) -> Result<(), Error> {
    let stood: Vec<String> = list.open().map(str::to_owned).collect();
    for role in stood.iter().filter(|role| !roles.contains(role)) {
        if carriage::to_every_link(ctx, role)?.is_none() {
            shuts(ctx, network, list, role);
        }
    }
    named(ctx, network, list, roles);
    Ok(())
}

fn shuts(ctx: &ExecCtx, network: &NetworkId, list: &mut Allows, role: &str) {
    WELCOMES.remove(ctx, &(*network, role.to_owned()));
    list.say(role, Answer::Declined);
}

pub(super) fn take(
    ctx: &ExecCtx,
    network: NetworkId,
    role: String,
    op: Option<Vec<u8>>,
) -> Result<(), Error> {
    linking(ctx)?;
    let mut list = allows(ctx, &network)?;
    let had = list.lets(&role) || carriage::to_every_link(ctx, &role)?.is_some();
    let key = (network, role.clone());
    match op.filter(|_| !had) {
        Some(op) => WELCOMES.put(ctx, &key, &op),
        None => WELCOMES.remove(ctx, &key),
    }
    named(ctx, &network, &mut list, &[role]);
    changed(ctx, network, list)?;
    match newest_confirmed(ctx, network)? {
        Some(id) => welcomed(ctx, id, network),
        None => Ok(()),
    }
}

/// Greets a network over a link whose other end is known, once for each role it was given a greeting
/// with and that no link of its has had.
pub(super) fn welcomed(ctx: &ExecCtx, id: LinkId, network: NetworkId) -> Result<(), Error> {
    for (key, op) in WELCOMES.scan(ctx, WELCOMES.prefix_of(&network))? {
        WELCOMES.remove(ctx, &key);
        welcome(ctx, id, &key.1, &op);
    }
    Ok(())
}

pub(super) fn stop_taking(ctx: &ExecCtx, network: NetworkId, role: &str) -> Result<(), Error> {
    may_be_shut(ctx, role)?;
    let mut list = allows(ctx, &network)?;
    shuts(ctx, &network, &mut list, role);
    changed(ctx, network, list)
}

fn may_be_shut(ctx: &QueryCtx, role: &str) -> Result<(), Error> {
    match carriage::to_every_link(ctx, role)? {
        None => Ok(()),
        Some(EveryLink { program, .. }) => Err(wrong_state(format!(
            "{program} takes {role} from every linked network by its own code, so nothing shuts one of them out of it but closing the link to it: decide to part"
        ))),
    }
}

/// Names exactly the networks of these links for a role. One the door let in for it stays.
pub(crate) fn port(ctx: &ExecCtx, role: String, from: Vec<LinkId>) -> Result<(), Error> {
    steward(ctx)?;
    linking(ctx)?;
    let mut to = BTreeSet::new();
    for id in from {
        let row = link(ctx, id)?;
        if row.closed {
            return Err(wrong_state(format!(
                "link {id} is closed: send Port again with the open links alone"
            )));
        }
        to.insert(row.network);
    }
    let lists = ALLOWS.all(ctx)?.into_iter();
    let left_out: Vec<_> = lists
        .filter(|(network, list)| {
            list.answer(&role) == Some(Answer::Named) && !to.contains(network)
        })
        .collect();
    if !left_out.is_empty() {
        may_be_shut(ctx, &role)?;
    }
    for (network, mut list) in left_out {
        shuts(ctx, &network, &mut list, &role);
        changed(ctx, network, list)?;
    }
    for network in to {
        let mut list = allows(ctx, &network)?;
        list.say(&role, Answer::Named);
        changed(ctx, network, list)?;
    }
    Ok(())
}

/// Lets every network that may use one of the roles `like` use `role` too, each as it may use that
/// one, and whoever the door lets in from now on.
pub(crate) fn open_like(ctx: &ExecCtx, role: String, like: Vec<String>) -> Result<(), Error> {
    steward(ctx)?;
    linking(ctx)?;
    if like.is_empty() {
        return Err(invalid(
            "like names no role: give one or more whose networks are to use the new one",
        ));
    }
    let mut from_all = false;
    for one in &like {
        from_all |= carriage::to_every_link(ctx, one)?.is_some();
    }
    for (network, mut list) in ALLOWS.all(ctx)? {
        let says = |answer| like.iter().any(|one| list.answer(one) == Some(answer));
        let linked = from_all && !open_links(ctx, network)?.is_empty();
        let answer = match (says(Answer::Named) || linked, says(Answer::Door)) {
            (true, _) => Answer::Named,
            (false, true) => Answer::Door,
            (false, false) => continue,
        };
        if !list.lets(&role) {
            list.say(&role, answer);
            changed(ctx, network, list)?;
        }
    }
    match position(ctx)? {
        Position::Open {
            mut roles,
            greeting,
        } if roles.iter().any(|one| like.contains(one)) => {
            roles.push(role);
            super::deciding::stands(ctx, Position::Open { roles, greeting })
        }
        _ => Ok(()),
    }
}

/// Forgets what a network may use here and what it said it lets this one use. Whoever keeps something
/// by network is told each role it had is shut.
pub(super) fn forget(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    if let Some(list) = ALLOWS.get(ctx, &network)? {
        ALLOWS.remove(ctx, &network);
        WRITTEN_AT.remove(ctx, &allows_key(&network));
        for role in list.open() {
            announced::lets(ctx, network, role, None);
        }
    }
    THEIRS.remove(ctx, &network);
    CHOSEN.remove(ctx, &network);
    for (key, _) in WELCOMES.scan(ctx, WELCOMES.prefix_of(&network))? {
        WELCOMES.remove(ctx, &key);
    }
    Ok(())
}

/// What the other network lets this one use, as it proved it at `height`. The first list that comes
/// over a link this network's people opened themselves asks them nothing: they said then which roles
/// it may use, so what else it lets this one use they have turned down already.
pub(super) fn heard(
    ctx: &ExecCtx,
    network: NetworkId,
    height: u64,
    theirs: Allows,
) -> Result<(), Error> {
    let newer = THEIRS
        .get(ctx, &network)?
        .is_none_or(|(kept, _)| height > kept);
    if !newer {
        return Ok(());
    }
    THEIRS.put(ctx, &network, &(height, theirs));
    if !CHOSEN.has(ctx, &network) {
        return asking::look(ctx, network);
    }
    CHOSEN.remove(ctx, &network);
    let unasked = asking::wanted(ctx, &network)?;
    if unasked.is_empty() {
        return Ok(());
    }
    let mut list = allows(ctx, &network)?;
    for role in &unasked {
        list.say(role, Answer::Declined);
    }
    changed(ctx, network, list)
}

//! Each op's rule: publishing and sending a channel's releases, following another network's channels,
//! and walking each arrived release to its end: installed by release where its channel is automatic,
//! else left for a person to install, and moved by what programs and valset announce of it.
use ::program::schema::{CALLS_SECTION, SECTION as SCHEMA_SECTION, judge};
use ::program::{
    AccountNumber, Error, ExecCtx, Interface, MessageId, Outcome, ProgramId, QueryCtx,
    Reply as Wanted, code, instead, invalid, is_name, not_found, unauthorized, unexpected_reply,
    wrong_state,
};
use ::program::{answers, requires};
use std::collections::{BTreeMap, BTreeSet};

use awaits_contract::{Ending, Ends as _, Unhindered, WorkWent};
use borsh::BorshDeserialize;
use crosspond_contract::{Carried, Carrying, Delivery, LINKED_KIND, Link, LinkId, NetworkId};
use identity_contract::RequireAccount as _;
use notifications_contract::{
    Actor, Change as Told, Noted, Object, Reason, Report, Strength, Words, WordsAsk, for_the_seat,
};
use programs_contract::{
    Before, Change, ChangeEnded, ENDED_KIND, Entry, Holder, NOTICE, Pending as Due, SCHEDULED_KIND,
    Scheduled, Standing, Step, View, Why, name_at,
};
use protocol::Peer;
use release_protocol::{Answer, Arrival as Taken, Code, Issued, Params, Released, What};
use scheduler_contract::{RunRefused, When, again_next_block, run_apart};
use store::{KeyCodec, PageRequest, PageResponse, Set};
use subscriptions_contract::Announcement;
use valset_contract::protocol::{Activation, Core};
use valset_contract::{Adopted, Motion, web};

use crate::checksum;
use crate::composing::Met;
use crate::state::{
    ANSWERS, ARRIVALS, ASKING, AUTO, Brought, CAUGHT_UP_TO, FOLLOWS, GOING, HEARD, HEARS, HELD_FOR,
    ISSUED, ISSUED_CHECKSUMS, LANDS, LATEST, NEWEST, NEXT_ARRIVAL, NEXT_IN, NOTES, ORIGINS,
    PENDING, PUBLISHED, Pending, SENT_TO, SOURCES, SUBSCRIBERS, TOLD_GO, WANTED, WANTED_AUTO,
    Waiting,
};
use crate::{
    Answered, Arrival, Fetch, Follow, Following, Newest, Note, OBJECT, Op, Origin, Published, Ring,
    STABLE, Source, State, Took, UPDATES, bundles, coming, composing, wanted,
};

pub(crate) const PAGE: u64 = crosspond_contract::MAX_PAGE as u64;

pub(crate) const TAG_OF_ANNOUNCED: &[u8] = &[15];

const TO_BE_LET: &str = "Updates from a network this one follows then go in by themselves, with nobody here looking at each one first. Until this passes they come and wait, though they were set to go in by themselves.";

pub(crate) fn channel_name(channel: &str) -> Result<(), Error> {
    if is_name(channel) {
        return Ok(());
    }
    Err(invalid(format!(
        "{channel:?} is no channel name: 1..=64 of [a-z0-9_-]. A channel is named after no app: it carries every app a network shares to each network that follows it, and {STABLE} is the one everybody is meant to follow"
    )))
}

pub(crate) fn release_holder(ctx: &QueryCtx, what: &str) -> Result<(), Error> {
    let release = ctx.env().program.clone();
    programs_contract::by_the_vote_or_the_holder_of(ctx, &release, what)
}

pub(crate) fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(not_found("release holds no account of its own")),
        other => Err(unexpected_reply(&identity, "OfProgram", &other)),
    }
}

fn crosspond(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(abi::role::CROSSPOND)?.clone())
}

fn link_row(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = crosspond(ctx)?;
    match ctx.query::<Query, Reply>(&crosspond, &Query::Link { link })? {
        Reply::Link(row) => Ok(row),
        other => Err(unexpected_reply(&crosspond, "Link", &other)),
    }
}

pub(crate) fn open(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    Ok(link_row(ctx, link)?.is_some_and(|row| !row.closed))
}

/// Every link to `network`, open or closed.
pub(crate) fn links_to(ctx: &QueryCtx, network: NetworkId) -> Result<Vec<LinkId>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = crosspond(ctx)?;
    let mut to_it = Vec::new();
    let mut after = None;
    loop {
        let to = Query::To {
            network,
            after,
            limit: None,
        };
        let (links, next) = match ctx.query::<Query, Reply>(&crosspond, &to)? {
            Reply::Linked { links, next } => (links, next),
            other => return Err(unexpected_reply(&crosspond, "To", &other)),
        };
        to_it.extend(links);
        if next.is_none() {
            return Ok(to_it);
        }
        after = next;
    }
}

/// The open link to follow `network` over: the one its channel is followed over already, else one
/// whose other end is known, over which packets go.
pub(crate) fn link_to_follow_over(
    ctx: &QueryCtx,
    network: NetworkId,
    channel: &str,
) -> Result<Option<LinkId>, Error> {
    let mut known = None;
    for link in links_to(ctx, network)? {
        let Some(row) = link_row(ctx, link)?.filter(|row| !row.closed) else {
            continue;
        };
        if FOLLOWS.has(ctx, &(link, channel.to_owned())) {
            return Ok(Some(link));
        }
        if row.peer.is_some() {
            known = known.or(Some(link));
        }
    }
    Ok(known)
}

fn still_sends(ctx: &QueryCtx, source: &(LinkId, String)) -> Result<bool, Error> {
    Ok(FOLLOWS.has(ctx, source) && open(ctx, source.0)?)
}

fn from_crosspond(ctx: &QueryCtx) -> Result<(), Error> {
    let crosspond = crosspond(ctx)?;
    ctx.sent_by(&crosspond)
}

fn told_prefix(whole: &Op, tail: usize) -> Vec<u8> {
    let whole = abi::encode(whole);
    whole[..whole.len() - tail].to_vec()
}

fn unknown_delivery() -> Delivery {
    Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    }
}

fn unknown_carried() -> Carried {
    Carried {
        request: 0,
        blob: crate::BlobId::Sha256([0; 32]),
        state: Carrying::Open,
    }
}

fn answered_told(link: LinkId, channel: &str) -> Vec<u8> {
    let unknown = unknown_delivery();
    let tail = abi::encode(&unknown).len();
    let whole = Op::Answered {
        link,
        channel: channel.to_owned(),
        delivery: unknown,
    };
    told_prefix(&whole, tail)
}

fn taken_told(link: LinkId, released: &Released) -> Vec<u8> {
    let unknown = unknown_delivery();
    let tail = abi::encode(&unknown).len();
    let whole = Op::Taken {
        channel: released.channel.clone(),
        link,
        n: released.n,
        delivery: unknown,
    };
    told_prefix(&whole, tail)
}

fn origin_told_as(arrival: u64, code: crate::BlobId) -> Vec<u8> {
    let unknown = unknown_delivery();
    let tail = abi::encode(&unknown).len();
    let whole = Op::OriginTold {
        arrival,
        code,
        delivery: unknown,
    };
    told_prefix(&whole, tail)
}

fn carried_told(arrival: u64) -> Vec<u8> {
    let unknown = unknown_carried();
    let tail = abi::encode(&unknown).len();
    told_prefix(
        &Op::Carried {
            arrival,
            carried: unknown,
        },
        tail,
    )
}

fn published_line(channel: &str, n: u64) -> String {
    format!("published/{channel}/{n:020}/")
}

fn arrival_line(n: u64) -> String {
    format!("arrival/{n:020}/")
}

fn blob_line(line: String, blob: &crate::BlobId) -> Vec<u8> {
    let mut line = line.into_bytes();
    line.extend(abi::encode(blob));
    line
}

fn at_held_length(ctx: &QueryCtx, code: &mut Code) -> Result<(), Error> {
    let held = ctx.blob_stat(code.blob).ok_or_else(|| {
        let blob = abi::hex(code.blob.digest());
        not_found(format!(
            "blob {blob} is not held here: publish code this network runs, or a blob put on it first"
        ))
    })?;
    code.len = held.len;
    Ok(())
}

fn codes(what: &mut What) -> Vec<&mut Code> {
    match what {
        What::Program { code, .. } | What::View { code, .. } | What::Web { code } => vec![code],
        What::Core { platforms, .. } => platforms
            .iter_mut()
            .flat_map(|platform| [&mut platform.node, &mut platform.halo])
            .collect(),
    }
}

fn blob_ids(what: &What) -> Vec<crate::BlobId> {
    what.blobs().into_iter().map(|code| code.blob).collect()
}

pub(crate) struct Publishing {
    pub(crate) channel: String,
    pub(crate) what: What,
    pub(crate) note: String,
    pub(crate) source: Option<String>,
    pub(crate) tag: Option<String>,
}

pub(crate) fn publish(ctx: &ExecCtx, publishing: Publishing) -> Result<(), Error> {
    let Publishing {
        channel,
        mut what,
        note,
        source,
        tag,
    } = publishing;
    channel_name(&channel)?;
    let publishes = format!("publishes {}", what.subject());
    match &what {
        What::Program { name, code, .. } | What::View { name, code } => {
            programs_contract::by_the_vote_or_the_holder_of(ctx, name, &publishes)?;
            programs_contract::held_code(ctx, code.blob)?;
        }
        What::Core { .. } => release_holder(ctx, &publishes)?,
        What::Web { code } => {
            release_holder(ctx, &publishes)?;
            web::held_archive(ctx, code.blob)?;
        }
    }
    for code in codes(&mut what) {
        at_held_length(ctx, code)?;
    }
    let subject = what.subject();
    let replaced = NEWEST.get(ctx, &(channel.clone(), subject.clone()))?;
    let newest = match replaced {
        Some(newest) => PUBLISHED.get(ctx, &(channel.clone(), newest))?,
        None => None,
    };
    let carries_it = newest.filter(|newest| blob_ids(&newest.released.what) == blob_ids(&what));
    if let Some(standing) = carries_it {
        let asked = Released {
            channel,
            n: standing.released.n,
            what,
            note,
            source,
            tag,
        };
        if standing.released != asked {
            return Err(carried_already(&standing));
        }
        ctx.set_return_data(abi::encode(&asked.n));
        return Ok(());
    }
    let n = NEXT_IN.get(ctx, &channel)?.unwrap_or(1);
    NEXT_IN.put(ctx, &channel, &(n + 1));
    for blob in blob_ids(&what) {
        ctx.blob_hold_on(blob, blob_line(published_line(&channel, n), &blob))?;
    }
    if let Some(newest) = replaced {
        supersede_published(ctx, &channel, newest)?;
    }
    let released = Released {
        channel: channel.clone(),
        n,
        what,
        note,
        source,
        tag,
    };
    keep_notes(ctx, &released);
    index_codes(ctx, &released)?;
    checksum::issue(ctx, &released)?;
    let by = ctx
        .env()
        .sender
        .as_ref()
        .and_then(::program::Principal::account);
    let published = Published {
        released,
        by: by.filter(|_| ctx.env().authority().is_err()),
        height: ctx.env().height,
        replaced,
        superseded: false,
    };
    PUBLISHED.put(ctx, &(channel.clone(), n), &published);
    NEWEST.put(ctx, &(channel.clone(), subject), &n);
    SENT_TO.put(ctx, &(channel.clone(), n), &None);
    send(ctx, channel, n)?;
    ctx.set_return_data(abi::encode(&n));
    Ok(())
}

fn carried_already(standing: &Published) -> Error {
    let Published {
        released,
        by,
        height,
        ..
    } = standing;
    let who = match by {
        Some(account) => format!("account {account}"),
        None => "the validators' vote".to_owned(),
    };
    ::program::already_exists(format!(
        "release {} of {} carries this {} already: {who} published it at block {height} with another note, params, source or tag",
        released.n,
        released.channel,
        released.what.subject()
    ))
}

fn supersede_published(ctx: &ExecCtx, channel: &str, n: u64) -> Result<(), Error> {
    let key = (channel.to_owned(), n);
    let Some(mut published) = PUBLISHED.get(ctx, &key)? else {
        return Ok(());
    };
    published.superseded = true;
    PUBLISHED.put(ctx, &key, &published);
    SENT_TO.remove(ctx, &key);
    ISSUED_CHECKSUMS.remove(ctx, &key);
    ctx.blob_release_lines(published_line(channel, n));
    Ok(())
}

fn index_codes(ctx: &ExecCtx, released: &Released) -> Result<(), Error> {
    for blob in blob_ids(&released.what) {
        let key = (abi::encode(&blob), released.channel.clone());
        let last = ISSUED.get(ctx, &key)?.unwrap_or_default();
        ISSUED.put(ctx, &key, &last.max(released.n));
    }
    Ok(())
}

pub(crate) fn index_published(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let page = PUBLISHED.range(ctx, page)?;
    for (_, published) in page.items {
        index_codes(ctx, &published.released)?;
    }
    Ok(page.next)
}

fn keep_notes(ctx: &ExecCtx, released: &Released) {
    let note = Note {
        channel: released.channel.clone(),
        n: released.n,
        note: released.note.clone(),
        source: released.source.clone(),
        tag: released.tag.clone(),
    };
    for blob in blob_ids(&released.what) {
        NOTES.put(ctx, &abi::encode(&blob), &note);
    }
}

fn offer_and_tell(
    ctx: &ExecCtx,
    link: LinkId,
    published: &Published,
    account: AccountNumber,
) -> Result<(), Error> {
    let told = checksum::told(ctx, link, &published.released)?;
    let crosspond = crosspond(ctx)?;
    let offered = published
        .released
        .what
        .blobs()
        .into_iter()
        .map(|code| (code.blob, code.len))
        .collect();
    let offer = crosspond_contract::Op::Offer {
        link,
        port: <release_protocol::Op as protocol::Protocol>::ROLE.to_owned(),
        blobs: offered,
    };
    ctx.emit(crosspond.clone(), &offer, Wanted::None);
    if let Some(replaced) = published.replaced {
        withdraw_replaced(ctx, link, &published.released, replaced)?;
    }
    let answered = taken_told(link, &published.released);
    release_protocol::send(ctx, link, &told, account, Some(answered))?;
    Ok(())
}

pub(crate) fn taken(
    ctx: &ExecCtx,
    channel: String,
    link: LinkId,
    n: u64,
    delivery: Delivery,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let Some(published) = PUBLISHED.get(ctx, &(channel.clone(), n))? else {
        return Ok(());
    };
    let taken = match delivery.result.map(|bytes| abi::decode::<Answer>(&bytes)) {
        Ok(Ok(Answer::Arrival(taken))) => Ok(taken.into()),
        Ok(Ok(other)) => Err(format!("it answered {other:?} to a release")),
        Ok(Err(refusal)) | Err(refusal) => Err(refusal.sentence),
    };
    keep_answer(ctx, link, &published.released, taken)
}

fn keep_answer(
    ctx: &ExecCtx,
    link: LinkId,
    released: &Released,
    taken: Result<Took, String>,
) -> Result<(), Error> {
    let subject = released.what.subject();
    let key = (released.channel.clone(), link, subject.clone());
    let newer = ANSWERS
        .get(ctx, &key)?
        .is_some_and(|kept| kept.n > released.n);
    if newer {
        return Ok(());
    }
    let answered = Answered {
        link,
        subject,
        n: released.n,
        height: ctx.env().height,
        taken,
    };
    ANSWERS.put(ctx, &key, &answered);
    Ok(())
}

fn unsubscribe(ctx: &ExecCtx, channel: &str, link: LinkId) {
    SUBSCRIBERS.remove(ctx, &(channel.to_owned(), link));
    CAUGHT_UP_TO.remove(ctx, &(channel.to_owned(), link));
}

fn withdraw_replaced(
    ctx: &ExecCtx,
    link: LinkId,
    released: &Released,
    replaced: u64,
) -> Result<(), Error> {
    let Some(older) = PUBLISHED.get(ctx, &(released.channel.clone(), replaced))? else {
        return Ok(());
    };
    let carried_now = blob_ids(&released.what);
    let gone: Vec<_> = blob_ids(&older.released.what)
        .into_iter()
        .filter(|blob| !carried_now.contains(blob))
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    let withdraw = crosspond_contract::Op::Withdraw {
        link,
        port: <release_protocol::Op as protocol::Protocol>::ROLE.to_owned(),
        blobs: gone,
    };
    ctx.emit(crosspond(ctx)?, &withdraw, Wanted::None);
    Ok(())
}

pub(crate) fn send(ctx: &ExecCtx, channel: String, n: u64) -> Result<(), Error> {
    let key = (channel.clone(), n);
    let Some(after) = SENT_TO.get(ctx, &key)? else {
        return Ok(());
    };
    let Some(published) = PUBLISHED.get(ctx, &key)? else {
        return Err(not_found(format!("no release {n} of {channel}")));
    };
    let links = followers_after(ctx, &channel, after)?;
    let account = own_account(ctx)?;
    for link in &links {
        match open(ctx, *link)? {
            true => offer_and_tell(ctx, *link, &published, account)?,
            false => unsubscribe(ctx, &channel, *link),
        }
    }
    let full = links.len() as u64 == PAGE;
    match links.last() {
        Some(last) if full => {
            SENT_TO.put(ctx, &key, &Some(*last));
            again_next_block(ctx, &Op::Send { channel, n })
        }
        _ => {
            SENT_TO.remove(ctx, &key);
            bundles::send_bundle(ctx, channel)
        }
    }
}

/// The next page of the networks that follow a channel, after the last one of the page before.
pub(crate) fn followers_after(
    ctx: &QueryCtx,
    channel: &str,
    after: Option<LinkId>,
) -> Result<Vec<LinkId>, Error> {
    let channel = channel.to_owned();
    let mut range = SUBSCRIBERS.prefix_of(&channel).limit(PAGE);
    if let Some(after) = after {
        range = range.after(SUBSCRIBERS.key(&(channel, after)));
    }
    let links = SUBSCRIBERS.scan(ctx, range)?.into_iter();
    Ok(links.map(|(_, link)| link).collect())
}

pub(crate) fn catch_up(ctx: &ExecCtx, channel: String, link: LinkId) -> Result<(), Error> {
    let key = (channel.clone(), link);
    let Some(after) = CAUGHT_UP_TO.get(ctx, &key)? else {
        return Ok(());
    };
    if !open(ctx, link)? {
        unsubscribe(ctx, &channel, link);
        return Ok(());
    }
    let mut range = NEWEST.prefix_of(&channel).limit(PAGE);
    if let Some(after) = after {
        range = range.after(NEWEST.key(&(channel.clone(), after)));
    }
    let newest = NEWEST.scan(ctx, range)?;
    let account = own_account(ctx)?;
    for (_, n) in &newest {
        if let Some(published) = PUBLISHED.get(ctx, &(channel.clone(), *n))? {
            offer_and_tell(ctx, link, &published, account)?;
        }
    }
    let full = newest.len() as u64 == PAGE;
    match newest.last() {
        Some(((_, subject), _)) if full => {
            CAUGHT_UP_TO.put(ctx, &key, &Some(subject.clone()));
            again_next_block(ctx, &Op::CatchUp { channel, link })
        }
        _ => {
            CAUGHT_UP_TO.remove(ctx, &key);
            bundles::tell_newest(ctx, link, &channel, account)
        }
    }
}

pub(crate) fn from_their_release(peer: &Peer, what: &str) -> Result<(), Error> {
    if peer.speaks_for_its_network {
        return Ok(());
    }
    let role = <release_protocol::Op as protocol::Protocol>::ROLE;
    Err(unauthorized(format!(
        "link {} {what} only through the program filling {role} there, not by a plain Send from its account {}",
        peer.link, peer.account
    )))
}

pub(crate) fn followed(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
    from_their_release(peer, "follows a channel here")?;
    channel_name(&channel)?;
    SUBSCRIBERS.insert(ctx, &(channel.clone(), peer.link));
    CAUGHT_UP_TO.put(ctx, &(channel.clone(), peer.link), &None);
    catch_up(ctx, channel, peer.link)
}

pub(crate) fn unfollowed(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
    from_their_release(peer, "stops following a channel here")?;
    unsubscribe(ctx, &channel, peer.link);
    Ok(())
}

pub(crate) struct Subscribing {
    pub(crate) link: LinkId,
    pub(crate) channel: String,
    pub(crate) auto: bool,
    pub(crate) ring: Option<AccountNumber>,
}

pub(crate) fn follow(ctx: &ExecCtx, following: Subscribing) -> Result<(), Error> {
    let key = (following.link, following.channel.clone());
    let turns_on = following.auto && !AUTO.has(ctx, &key);
    may_follow(ctx, &following.channel, following.ring, turns_on)?;
    Unhindered(ctx).ending(Ending::later(&key, None))?;
    begin_to_follow(ctx, following)
}

pub(crate) fn may_follow(
    ctx: &QueryCtx,
    channel: &str,
    ring: Option<AccountNumber>,
    turns_on: bool,
) -> Result<(), Error> {
    channel_name(channel)?;
    rings_an_account(ctx, ring)?;
    if turns_on {
        by_the_vote_alone(ctx)?;
    }
    release_holder(ctx, "follows a channel")
}

pub(crate) fn begin_to_follow(ctx: &ExecCtx, following: Subscribing) -> Result<(), Error> {
    let Subscribing {
        link,
        channel,
        auto,
        ring,
    } = following;
    let follow = Follow {
        link,
        channel: channel.clone(),
        auto: auto || AUTO.has(ctx, &(link, channel.clone())),
        ring,
        state: Following::Asking,
    };
    keep_follow(ctx, &follow)?;
    ask(
        ctx,
        link,
        &channel,
        release_protocol::Op::Follow {
            channel: channel.clone(),
        },
    )
}

fn keep_follow(ctx: &ExecCtx, follow: &Follow) -> Result<(), Error> {
    let key = (follow.link, follow.channel.clone());
    keep_automatic(ctx, &AUTO, &key, follow.auto)?;
    FOLLOWS.put(ctx, &key, follow);
    Ok(())
}

/// Keeps whether a channel of `channels`, the followed ones (`AUTO`) or those still wanted
/// (`WANTED_AUTO`), is automatic.
pub(crate) fn keep_automatic<K: KeyCodec>(
    ctx: &ExecCtx,
    channels: &Set<K>,
    key: &K,
    auto: bool,
) -> Result<(), Error> {
    let turns_on = auto && !channels.has(ctx, key);
    let had_one = has_an_automatic_channel(ctx)?;
    match auto {
        true => channels.insert(ctx, key),
        false => channels.remove(ctx, key),
    }
    let has_one = has_an_automatic_channel(ctx)?;
    if has_one != had_one {
        let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
        ctx.emit(programs, &lets_release_update(ctx, has_one)?, Wanted::None);
    }
    match turns_on {
        true => ask_to_be_let(ctx),
        false => Ok(()),
    }
}

/// What release asks of programs, or gives back, as itself; as the vote it is what lets it.
fn lets_release_update(ctx: &QueryCtx, may: bool) -> Result<programs_contract::Op, Error> {
    let account = own_account(ctx)?;
    Ok(programs_contract::Op::LetUpdate { account, may })
}

fn vote_to_let_it(ctx: &QueryCtx) -> Result<Motion, Error> {
    let lets_it = lets_release_update(ctx, true)?;
    Ok(Motion::Role {
        role: abi::role::PROGRAMS.to_owned(),
        op: abi::encode(&lets_it),
    })
}

fn is_let(ctx: &QueryCtx) -> Result<bool, Error> {
    programs_contract::may_update(ctx, own_account(ctx)?)
}

/// An automatic channel installs nothing before a vote lets release update what runs, so whoever
/// votes here is asked for it. Where that vote comes in the same frame, valset takes the request back.
fn ask_to_be_let(ctx: &ExecCtx) -> Result<(), Error> {
    if is_let(ctx)? {
        return Ok(());
    }
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let ask = valset_contract::Op::Ask {
        motion: vote_to_let_it(ctx)?,
        note: TO_BE_LET.to_owned(),
    };
    ctx.emit(valset, &ask, Wanted::Wanted);
    Ok(())
}

fn by_the_vote_alone(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let second = match is_let(ctx)? {
        true => "",
        false => {
            " It installs once a second vote lets release update what runs, which release itself asks of whoever votes as this one counts."
        }
    };
    Err(unauthorized(format!(
        "only the validators' vote turns a channel automatic: what it sends is then installed with nobody here looking.{second} {}",
        env.ask_the_vote()
    )))
}

fn rings_an_account(ctx: &QueryCtx, ring: Option<AccountNumber>) -> Result<(), Error> {
    match ring {
        Some(account) if !ctx.holds_account(account)? => Err(invalid(format!(
            "ring is account {account}, and there is none: name the account to tell of what waits and what stopped, or null to tell nobody"
        ))),
        _ => Ok(()),
    }
}

fn follow_at(ctx: &QueryCtx, key: &(LinkId, String)) -> Result<Option<Follow>, Error> {
    let follow = FOLLOWS.get(ctx, key)?;
    Ok(follow.map(|follow| Follow {
        auto: AUTO.has(ctx, key),
        ..follow
    }))
}

fn has_an_automatic_channel(ctx: &QueryCtx) -> Result<bool, Error> {
    let followed = AUTO.scan(ctx, AUTO.prefix_of(&()).limit(1))?;
    let wanted = WANTED_AUTO.scan(ctx, WANTED_AUTO.prefix_of(&()).limit(1))?;
    Ok(!(followed.is_empty() && wanted.is_empty()))
}

fn ask(ctx: &ExecCtx, link: LinkId, channel: &str, op: release_protocol::Op) -> Result<(), Error> {
    let account = own_account(ctx)?;
    release_protocol::send(ctx, link, &op, account, Some(answered_told(link, channel)))?;
    Ok(())
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    link: LinkId,
    channel: String,
    delivery: Delivery,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let key = (link, channel);
    let Some(mut follow) = follow_at(ctx, &key)? else {
        return Ok(());
    };
    let answer = match delivery.result {
        Ok(bytes) => abi::decode::<Answer>(&bytes).map_err(|refusal| refusal.sentence),
        Err(refusal) => Err(refusal.sentence),
    };
    match (&follow.state, answer) {
        (Following::Asking | Following::Following, Ok(Answer::Following)) => {
            follow.state = Following::Following;
            keep_follow(ctx, &follow)?;
            follow_ended(
                ctx,
                &follow,
                WorkWent::Done,
                "answered: it follows".to_owned(),
            )
        }
        (_, Ok(other)) => refuse_follow(ctx, follow, format!("it answered {other:?} out of turn")),
        (_, Err(why)) => refuse_follow(ctx, follow, why),
    }
}

fn refuse_follow(ctx: &ExecCtx, mut follow: Follow, why: String) -> Result<(), Error> {
    let refused = format!("refused: {why}");
    follow.state = Following::Refused { why };
    keep_follow(ctx, &follow)?;
    follow_ended(ctx, &follow, WorkWent::Failed, refused)
}

fn follow_ended(ctx: &ExecCtx, follow: &Follow, went: WorkWent, how: String) -> Result<(), Error> {
    let Follow { link, channel, .. } = follow;
    let outcome = awaits_contract::WorkEnd {
        went,
        said: format!("following {channel} over link {link} was {how}"),
        link: None,
        data: None,
    };
    Unhindered(ctx).end(&(*link, channel.clone()), outcome)
}

pub(crate) fn unfollow(ctx: &ExecCtx, link: LinkId, channel: String) -> Result<(), Error> {
    release_holder(ctx, "stops following a channel")?;
    let key = (link, channel.clone());
    let Some(follow) = FOLLOWS.get(ctx, &key)? else {
        return Ok(());
    };
    FOLLOWS.remove(ctx, &key);
    follow_ended(ctx, &follow, WorkWent::Withdrawn, "taken back".to_owned())?;
    keep_automatic(ctx, &AUTO, &key, false)?;
    coming::unfollowed(ctx, &key)?;
    if !open(ctx, link)? {
        return Ok(());
    }
    let account = own_account(ctx)?;
    let op = release_protocol::Op::Unfollow { channel };
    release_protocol::send(ctx, link, &op, account, None)?;
    Ok(())
}

pub(crate) fn settings(
    ctx: &ExecCtx,
    (link, channel): (LinkId, String),
    auto: Option<bool>,
    ring: Option<Ring>,
) -> Result<(), Error> {
    let key = (link, channel.clone());
    let Some(mut follow) = follow_at(ctx, &key)? else {
        return Err(not_found(format!(
            "this network follows no {channel} over link {link}"
        )));
    };
    let auto = auto.unwrap_or(follow.auto);
    let ring = match ring {
        None => follow.ring,
        Some(Ring::Nobody) => None,
        Some(Ring::Account(account)) => {
            rings_an_account(ctx, Some(account))?;
            Some(account)
        }
    };
    if auto && !follow.auto {
        by_the_vote_alone(ctx)?;
    }
    release_holder(ctx, "sets how a followed channel applies")?;
    follow.auto = auto;
    follow.ring = ring;
    keep_follow(ctx, &follow)
}

pub(crate) fn source(
    ctx: &ExecCtx,
    subject: String,
    link: LinkId,
    channel: String,
) -> Result<(), Error> {
    release_holder(ctx, "names where a subject takes its releases from")?;
    if !FOLLOWS.has(ctx, &(link, channel.clone())) {
        return Err(not_found(format!(
            "this network follows no {channel} over link {link}"
        )));
    }
    let moved = source_of(ctx, &subjects_of(ctx, &subject)?)? != Some((link, channel.clone()));
    set_source(ctx, subject, link, channel.clone())?;
    if !moved {
        return Ok(());
    }
    let again = release_protocol::Op::Follow {
        channel: channel.clone(),
    };
    ask(ctx, link, &channel, again)
}

fn set_source(ctx: &ExecCtx, subject: String, link: LinkId, channel: String) -> Result<(), Error> {
    for known_as in subjects_of(ctx, &subject)? {
        SOURCES.remove(ctx, &known_as);
        HEARD.remove(ctx, &known_as);
    }
    SOURCES.put(ctx, &subject, &(link, channel));
    Ok(())
}

fn source_of(ctx: &QueryCtx, subjects: &[String]) -> Result<Option<(LinkId, String)>, Error> {
    for subject in subjects {
        if let Some(source) = SOURCES.get(ctx, subject)? {
            return Ok(Some(source));
        }
    }
    Ok(None)
}

fn has_heard_newer(ctx: &QueryCtx, subjects: &[String], n: u64) -> Result<bool, Error> {
    for subject in subjects {
        let heard = HEARD.get(ctx, subject)?;
        if heard.is_some_and(|heard| heard > n) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn subjects_of(ctx: &QueryCtx, subject: &str) -> Result<Vec<String>, Error> {
    let Some((kind, name)) = subject.split_once(':') else {
        return Ok(vec![subject.to_owned()]);
    };
    let names = names_of(ctx, name)?.into_iter();
    Ok(names.map(|name| format!("{kind}:{name}")).collect())
}

fn names_of(ctx: &QueryCtx, name: &str) -> Result<Vec<ProgramId>, Error> {
    Ok(programs_contract::standing_under(ctx, name, where_a_set_lands(ctx))?.names)
}

pub(crate) fn where_a_set_lands(ctx: &QueryCtx) -> u64 {
    ctx.env().height + NOTICE
}

pub(crate) fn standing_of(
    ctx: &QueryCtx,
    what: &What,
    at_height: u64,
) -> Result<Option<Standing>, Error> {
    let (What::Program { name, .. } | What::View { name, .. }) = what else {
        return Ok(None);
    };
    let standing = programs_contract::standing_under(ctx, name, at_height)?;
    Ok(Some(standing))
}

pub(crate) fn code_under(
    ctx: &QueryCtx,
    what: &What,
    standing: Option<&Standing>,
) -> Result<Option<crate::BlobId>, Error> {
    Ok(match what {
        What::Program { .. } => {
            let runs = standing.and_then(|standing| standing.program.as_ref());
            runs.map(|entry| entry.code)
        }
        What::View { .. } => {
            let lists = standing.and_then(|standing| standing.view.as_ref());
            lists.map(|view| view.view)
        }
        What::Web { .. } => served_web(ctx)?,
        What::Core { .. } => None,
    })
}

pub(crate) fn served_web(ctx: &QueryCtx) -> Result<Option<crate::BlobId>, Error> {
    let served = of_valset(ctx, valset_contract::ask::Web)?;
    Ok(served.map(|web| web.archive))
}

pub(crate) fn of_valset<A>(ctx: &QueryCtx, asked: A) -> Result<A::Reply, Error>
where
    A: ::program::Ask,
    A::Program: Interface<Query = valset_contract::Query, Reply = valset_contract::Reply>,
{
    let env = ctx.env();
    let valset = env.role(abi::role::VALIDATORS)?;
    let asked: valset_contract::Query = asked.into();
    A::answer(ctx.query(valset.as_str(), &asked)?).ok_or_else(|| {
        let another = format!("{valset} answered {asked:?} with another question's reply");
        Error::new(code::UNEXPECTED_REPLY, another)
    })
}

pub(crate) fn in_force(ctx: &QueryCtx) -> Result<Option<Activation>, Error> {
    let height = ctx.env().height;
    of_valset(ctx, valset_contract::ask::ProtocolAt { height })
}

fn runs_already(ctx: &QueryCtx, what: &What, code: Option<crate::BlobId>) -> Result<bool, Error> {
    if !matches!(what, What::Core { .. }) {
        return Ok(code.is_some_and(|code| blob_ids(what) == [code]));
    }
    let Some(Activation { version, .. }) = in_force(ctx)? else {
        return Ok(false);
    };
    let core = of_valset(ctx, valset_contract::ask::Core { version })?;
    Ok(core.is_some_and(|core| brings(&core, what)))
}

fn brings(core: &Core, what: &What) -> bool {
    let binaries = core.platforms.iter();
    let binaries: Vec<crate::BlobId> = binaries
        .flat_map(|platform| [platform.node.blob, platform.halo.blob])
        .collect();
    blob_ids(what).iter().all(|blob| binaries.contains(blob))
}

fn supersede_arrival(ctx: &ExecCtx, older: &mut Arrival) -> Result<(), Error> {
    if older.state == State::Held {
        return Ok(());
    }
    TOLD_GO.remove(ctx, &older.n);
    ctx.blob_release_lines(arrival_line(older.n));
    let ended = matches!(
        older.state,
        State::Scheduled { .. } | State::Landed | State::Superseded
    );
    if ended {
        return Ok(());
    }
    end_fetches(ctx, older)?;
    move_to(ctx, older, State::Superseded)
}

fn in_hand(state: &State) -> bool {
    !matches!(
        state,
        State::Failed { .. }
            | State::Withdrawn
            | State::Superseded
            | State::SetRefused { .. }
            | State::NotLanded { .. }
    )
}

pub(crate) fn released(ctx: &ExecCtx, peer: &Peer, released: Released) -> Result<Taken, Error> {
    from_their_release(peer, "tells releases here")?;
    let key = (peer.link, released.channel.clone());
    if !FOLLOWS.has(ctx, &key) {
        return Err(unauthorized(format!(
            "this network follows no {} over link {}",
            released.channel, peer.link
        )));
    }
    let standing = standing_of(ctx, &released.what, where_a_set_lands(ctx))?;
    let runs = code_under(ctx, &released.what, standing.as_ref())?;
    let by_vote = is_the_votes(&released.what);
    if runs.is_none() && !by_vote {
        return Ok(Taken::NotRunning);
    }
    let subject = released.what.subject();
    let subjects = subjects_of(ctx, &subject)?;
    let source = source_of(ctx, &subjects)?;
    let followed_source = match &source {
        Some(source) => still_sends(ctx, source)?,
        None => false,
    };
    if !followed_source {
        set_source(ctx, subject.clone(), peer.link, released.channel.clone())?;
    } else if source != Some(key.clone()) {
        return Ok(Taken::NotSource);
    }
    keep_origins(ctx, peer.link, &released)?;
    let heard_newer = has_heard_newer(ctx, &subjects, released.n)?;
    if heard_newer {
        return Ok(Taken::AlreadyHave);
    }
    HEARD.put(ctx, &subject, &released.n);
    let blobs = blob_ids(&released.what);
    for known_as in &subjects {
        let Some(latest) = LATEST.get(ctx, known_as)? else {
            continue;
        };
        let mut kept = arrival(ctx, latest)?;
        let same_code = blob_ids(&kept.released.what) == blobs;
        let is_in_hand = same_code && in_hand(&kept.state);
        let taken_already = is_in_hand && still_sends(ctx, &came_from(&kept))?;
        if taken_already {
            return Ok(Taken::AlreadyHave);
        }
        supersede_arrival(ctx, &mut kept)?;
        LATEST.remove(ctx, known_as);
    }
    if runs_already(ctx, &released.what, runs)? {
        return Ok(Taken::AlreadyHave);
    }
    let n = NEXT_ARRIVAL.get(ctx)?.unwrap_or(1);
    NEXT_ARRIVAL.put(ctx, &(n + 1));
    let fetches = released
        .what
        .blobs()
        .into_iter()
        .map(|code| Fetch {
            code,
            request: None,
            held: false,
        })
        .collect();
    let mut arrived = Arrival {
        n,
        link: peer.link,
        released,
        height: ctx.env().height,
        fetches,
        state: State::Announced,
        revision: 0,
    };
    LATEST.put(ctx, &subject, &n);
    if let Some(replaces) = runs.filter(|_| !by_vote) {
        let origin = origin_of(ctx, peer.link, replaces)?;
        if !is_said(origin.as_ref(), &arrived) {
            ask_what_it_replaces(ctx, &arrived, replaces)?;
        }
    }
    coming::begins(ctx, &key)?;
    request_bytes(ctx, &mut arrived)?;
    Ok(Taken::Announced)
}

fn keep_origins(ctx: &ExecCtx, link: LinkId, released: &Released) -> Result<(), Error> {
    for blob in blob_ids(&released.what) {
        let mut issued = match origin_of(ctx, link, blob)? {
            Some(Origin::Released(issued)) => issued,
            _ => Vec::new(),
        };
        issued.retain(|issued| issued.channel != released.channel);
        issued.push(Issued {
            channel: released.channel.clone(),
            n: released.n,
        });
        keep_origin(ctx, link, blob, Origin::Released(issued));
    }
    Ok(())
}

fn keep_origin(ctx: &ExecCtx, link: LinkId, code: crate::BlobId, origin: Origin) {
    ORIGINS.put(ctx, &(link, abi::encode(&code)), &origin);
}

pub(crate) fn origin_of(
    ctx: &QueryCtx,
    link: LinkId,
    code: crate::BlobId,
) -> Result<Option<Origin>, Error> {
    ORIGINS.get(ctx, &(link, abi::encode(&code)))
}

pub(crate) fn ask_what_it_replaces(
    ctx: &ExecCtx,
    arrived: &Arrival,
    code: crate::BlobId,
) -> Result<(), Error> {
    let ask = release_protocol::Op::Origins { codes: vec![code] };
    let told = origin_told_as(arrived.n, code);
    release_protocol::send(ctx, arrived.link, &ask, own_account(ctx)?, Some(told))?;
    ASKING.insert(ctx, &arrived.n);
    Ok(())
}

pub(crate) fn origin_told(
    ctx: &ExecCtx,
    n: u64,
    code: crate::BlobId,
    delivery: Delivery,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    ASKING.remove(ctx, &n);
    let arrived = arrival(ctx, n)?;
    let known = origin_of(ctx, arrived.link, code)?;
    if !is_said(known.as_ref(), &arrived) {
        keep_origin(ctx, arrived.link, code, said_of_one(delivery));
    }
    let waited_for_it = arrived.state == State::Requesting && has_what_it_asked_for(ctx, &arrived);
    match waited_for_it {
        true => held(ctx, arrived),
        false => Ok(()),
    }
}

fn is_said(origin: Option<&Origin>, arrived: &Arrival) -> bool {
    match origin {
        Some(Origin::Never) => true,
        Some(released) => released.on(&arrived.released.channel).is_some(),
        None => false,
    }
}

fn has_what_it_asked_for(ctx: &QueryCtx, arrived: &Arrival) -> bool {
    let all_held = arrived.fetches.iter().all(|fetch| fetch.held);
    let goes_unanswered = TOLD_GO.has(ctx, &arrived.n);
    let is_answered = goes_unanswered || !ASKING.has(ctx, &arrived.n);
    all_held && is_answered
}

fn said_of_one(delivery: Delivery) -> Origin {
    let answer = match delivery.result {
        Ok(bytes) => abi::decode::<Answer>(&bytes).map_err(|refusal| refusal.sentence),
        Err(refusal) => Err(refusal.sentence),
    };
    match answer {
        Ok(Answer::Origins(said)) => match said.as_slice() {
            [issued] if issued.is_empty() => Origin::Never,
            [issued] => Origin::Released(issued.clone()),
            _ => Origin::Unsaid {
                why: format!("asked about one code, it answered about {}", said.len()),
            },
        },
        Ok(other) => Origin::Unsaid {
            why: format!("it answered {other:?} out of turn"),
        },
        Err(why) => Origin::Unsaid { why },
    }
}

pub(crate) fn own_releases(
    ctx: &ExecCtx,
    peer: &Peer,
    codes: Vec<crate::BlobId>,
) -> Result<Vec<Vec<Issued>>, Error> {
    from_their_release(peer, "asks which release a code is")?;
    within_a_page(&codes)?;
    if !moves::are_done(ctx, crate::upgrade::MOVES)? {
        return Err(wrong_state(
            "the releases of its earlier builds are not listed by code yet",
        ));
    }
    let own = |code: &crate::BlobId| {
        let range = ISSUED.prefix_of(&abi::encode(code)).limit(PAGE);
        let issued = ISSUED.scan(ctx, range)?.into_iter();
        let issued = issued.map(|((_, channel), n)| Issued { channel, n });
        Ok(issued.collect())
    };
    codes.iter().map(own).collect()
}

pub(crate) fn origins(
    ctx: &QueryCtx,
    link: LinkId,
    codes: Vec<crate::BlobId>,
) -> Result<Vec<Option<Origin>>, Error> {
    within_a_page(&codes)?;
    codes
        .into_iter()
        .map(|code| origin_of(ctx, link, code))
        .collect()
}

pub(crate) fn may_be_older(arrived: &Arrival, origin: Origin) -> Option<judge::Reason> {
    let released = &arrived.released;
    let number = origin.on(&released.channel);
    let came_before = number.is_some_and(|n| n < released.n);
    match origin {
        Origin::Released(_) if came_before => None,
        Origin::Released(issued) => {
            let is = issued.iter();
            let is: Vec<_> = is
                .map(|issued| format!("release {} of its channel {}", issued.n, issued.channel))
                .collect();
            Some(judge::Reason::says(format!(
                "What runs here is {}, so this one may be older.",
                is.join(" and ")
            )))
        }
        Origin::Never => Some(judge::Reason::says(
            "The network it came from never released what runs here, so nobody knows which of the two is newer.",
        )),
        Origin::Unsaid { why } => Some(judge::Reason::says(format!(
            "The network it came from does not say whether it released what runs here, so nobody knows which of the two is newer: {why}."
        ))),
    }
}

pub(crate) fn was_undone(
    ctx: &QueryCtx,
    what: &What,
    standing: Option<&Standing>,
) -> Result<Option<judge::Reason>, Error> {
    let (Some(standing), What::Program { code, .. } | What::View { code, .. }) = (standing, what)
    else {
        return Ok(None);
    };
    let before = programs_contract::before(ctx, standing.names.clone())?;
    let took_it_back = |before: Before| before.undone && before.code == code.blob;
    let was_undone = before.into_iter().flatten().any(took_it_back);
    Ok(was_undone
        .then(|| judge::Reason::says("It was undone here, so it does not go in again by itself.")))
}

pub(crate) fn is_the_votes(what: &What) -> bool {
    matches!(what, What::Core { .. } | What::Web { .. })
}

pub(crate) fn arrival(ctx: &QueryCtx, n: u64) -> Result<Arrival, Error> {
    ARRIVALS
        .get(ctx, &n)?
        .ok_or_else(|| not_found(format!("no arrived release {n}")))
}

fn follow_of(ctx: &QueryCtx, arrived: &Arrival) -> Result<Option<Follow>, Error> {
    follow_at(ctx, &came_from(arrived))
}

pub(crate) fn came_from(arrived: &Arrival) -> (LinkId, String) {
    (arrived.link, arrived.released.channel.clone())
}

fn is_automatic(ctx: &QueryCtx, arrived: &Arrival) -> bool {
    AUTO.has(ctx, &came_from(arrived))
}

fn request_bytes(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    let crosspond = crosspond(ctx)?;
    for fetch in arrived.fetches.iter_mut().filter(|fetch| !fetch.held) {
        fetch.request = None;
    }
    move_to(ctx, arrived, State::Requesting)?;
    for fetch in arrived.fetches.iter().filter(|fetch| !fetch.held) {
        let request = crosspond_contract::Op::Request {
            link: arrived.link,
            port: <release_protocol::Op as protocol::Protocol>::ROLE.to_owned(),
            blob: fetch.code.blob,
            len: fetch.code.len,
            told: Some(carried_told(arrived.n)),
        };
        let id = ctx.emit(crosspond.clone(), &request, Wanted::Wanted);
        let pending = Pending::Request {
            arrival: arrived.n,
            blob: fetch.code.blob,
        };
        PENDING.put(ctx, &id.seq, &pending);
    }
    Ok(())
}

fn end_fetches(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    for fetch in arrived.fetches.iter_mut().filter(|fetch| !fetch.held) {
        if let Some(request) = fetch.request.take() {
            cancel_unless_ended(ctx, request)?;
        }
    }
    Ok(())
}

fn cancel_unless_ended(ctx: &ExecCtx, request: u64) -> Result<(), Error> {
    ctx.emit(
        crosspond(ctx)?,
        &crosspond_contract::Op::Cancel { request },
        Wanted::Wanted,
    );
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(pending) = PENDING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    PENDING.remove(ctx, &id.seq);
    match (pending, outcome) {
        (Pending::Request { arrival: n, blob }, Outcome::Applied { output }) => {
            let request: u64 = abi::decode(output).map_err(::program::kernel::error_from)?;
            let mut arrived = arrival(ctx, n)?;
            let open = arrived.state == State::Requesting;
            let Some(fetch) = arrived
                .fetches
                .iter_mut()
                .find(|fetch| fetch.code.blob == blob)
            else {
                return Ok(());
            };
            if !open {
                return cancel_unless_ended(ctx, request);
            }
            fetch.request = Some(request);
            ARRIVALS.put(ctx, &n, &arrived);
            Ok(())
        }
        (Pending::Request { arrival: n, .. }, Outcome::Rejected(refused)) => fail(
            ctx,
            arrival(ctx, n)?,
            format!("crosspond refused the request: {}", refused.message),
        ),
        (Pending::Set { arrival: n }, outcome) => set_taken(ctx, n, outcome),
        (Pending::Judge { .. }, Outcome::Applied { .. }) => Ok(()),
        (Pending::Judge { arrival: n }, Outcome::Rejected(refused)) => {
            not_judged(ctx, n, refused.message.clone())
        }
        (Pending::Ask { link, channel }, outcome) => coming::asked(ctx, (link, channel), outcome),
    }
}

fn set_taken(ctx: &ExecCtx, n: u64, outcome: &Outcome) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    if arrived.state != State::Held {
        return Ok(());
    }
    if let Outcome::Rejected(refused) = outcome {
        let why = refused.message.clone();
        return set_stands(ctx, &mut arrived, State::SetRefused { why });
    }
    let standing = standing_of(ctx, &arrived.released.what, ctx.env().height)?;
    if stands_there(ctx, &mut arrived, standing.as_ref())? {
        return Ok(());
    }
    let why = "programs took it and answers no change that brings it".to_owned();
    set_stands(ctx, &mut arrived, State::NotLanded { why })
}

fn stands_there(
    ctx: &ExecCtx,
    arrived: &mut Arrival,
    standing: Option<&Standing>,
) -> Result<bool, Error> {
    let waits = standing.into_iter().flat_map(|standing| &standing.waits);
    let brings_it = waits
        .into_iter()
        .find(|due| carries(arrived, due.change.code()));
    if let Some(due) = brings_it {
        lands_at(ctx, arrived, due)?;
        return Ok(true);
    }
    let runs = code_under(ctx, &arrived.released.what, standing)?;
    let runs_it = runs_already(ctx, &arrived.released.what, runs)?;
    if runs_it {
        runs_now(ctx, arrived)?;
    }
    Ok(runs_it)
}

fn carries(arrived: &Arrival, code: Option<crate::BlobId>) -> bool {
    code.is_some_and(|code| blob_ids(&arrived.released.what) == [code])
}

fn lands_at(ctx: &ExecCtx, arrived: &mut Arrival, due: &Due) -> Result<(), Error> {
    let name = due.change.program().to_owned();
    let brought = Brought {
        arrival: arrived.n,
        by: due.by,
    };
    LANDS.put(ctx, &(due.height, name), &brought);
    let lands = State::Scheduled { at: due.height };
    match arrived.state == lands {
        true => Ok(()),
        false => set_stands(ctx, arrived, lands),
    }
}

fn runs_now(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    end_fetches(ctx, arrived)?;
    set_stands(ctx, arrived, State::Landed)
}

fn set_stands(ctx: &ExecCtx, arrived: &mut Arrival, state: State) -> Result<(), Error> {
    if is_newest(ctx, arrived)? {
        return move_to(ctx, arrived, state);
    }
    ctx.blob_release_lines(arrival_line(arrived.n));
    let state = match state {
        State::SetRefused { .. } | State::NotLanded { .. } | State::ReadyToSet => State::Superseded,
        stands => stands,
    };
    move_to(ctx, arrived, state)
}

fn is_newest(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    let newest = LATEST.get(ctx, &arrived.released.what.subject())?;
    Ok(newest == Some(arrived.n))
}

fn yet_to_hear(ctx: &QueryCtx) -> Result<Option<[ProgramId; 3]>, Error> {
    let env = ctx.env();
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(None);
    };
    let programs = env.role(abi::role::PROGRAMS)?.clone();
    let valset = env.role(abi::role::VALIDATORS)?.clone();
    let hears = [seat, programs, valset];
    let hears_them = HEARS.get(ctx)?.as_ref() == Some(&hears);
    Ok((!hears_them).then_some(hears))
}

pub(crate) fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    if yet_to_hear(ctx)?.is_some() {
        let begin = Op::Hear { after: None };
        run_apart(ctx, ctx.env().program.clone(), abi::encode(&begin));
    }
    Ok(())
}

fn hear_of(ctx: &ExecCtx, seat: &ProgramId, announces: &ProgramId) -> Result<(), Error> {
    let address = ducklink::path(announces, &[])
        .ok_or_else(|| invalid(format!("{announces} has no duck:// address")))?;
    let subscribe = subscriptions_contract::Op::Subscribe {
        address,
        deliver: TAG_OF_ANNOUNCED.to_vec(),
    };
    ctx.emit(seat.clone(), &subscribe, Wanted::None);
    Ok(())
}

pub(crate) fn hear_of_links(ctx: &ExecCtx) -> Result<(), Error> {
    let seat = subscriptions_contract::seated(ctx.env()).ok_or_else(|| {
        wrong_state(
            "nothing fills the subscriptions role here, so release would never hear that the network is linked: Follow its channel over the link once there is one",
        )
    })?;
    hear_of(ctx, &seat, &crosspond(ctx)?)
}

pub(crate) fn begin_to_hear(ctx: &ExecCtx, after: Option<String>) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(hears) = yet_to_hear(ctx)? else {
        return Ok(());
    };
    let [seat, programs, valset] = &hears;
    for announces in [programs, valset] {
        hear_of(ctx, seat, announces)?;
    }
    let waits_for_a_link = !WANTED.scan(ctx, WANTED.prefix_of(&()).limit(1))?.is_empty();
    if waits_for_a_link {
        hear_of(ctx, seat, &crosspond(ctx)?)?;
    }
    let (newest, more) = newest_after(ctx, after)?;
    for unheard in newest {
        settle(ctx, unheard)?;
    }
    match more {
        Some(after) => again_next_block(ctx, &Op::Hear { after: Some(after) }),
        None => {
            HEARS.put(ctx, &hears);
            Ok(())
        }
    }
}

pub(crate) fn announced(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let from_the_role = match subscriptions_contract::seated(ctx.env()) {
        Some(seat) => ctx.sent_by(&seat).is_ok(),
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands release an activity",
        ));
    }
    let announcer = activity.program();
    let fills = |role: &str| ctx.env().roles.get(role) == announcer.as_ref();
    if fills(abi::role::PROGRAMS) {
        return change_moved(ctx, activity);
    }
    if fills(abi::role::VALIDATORS) {
        return vote_adopted(ctx, &event_of(activity)?);
    }
    if fills(abi::role::CROSSPOND) && activity.kind == LINKED_KIND {
        return wanted::linked(ctx, event_of(activity)?);
    }
    Ok(())
}

fn event_of<T: BorshDeserialize>(activity: &Announcement) -> Result<T, Error> {
    abi::decode(&activity.event).map_err(::program::kernel::error_from)
}

fn change_moved(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    match activity.kind.as_str() {
        SCHEDULED_KIND => change_scheduled(ctx, &event_of(activity)?)?,
        ENDED_KIND => change_ended(ctx, &event_of(activity)?)?,
        _ => return Ok(()),
    }
    let addresses = activity.addresses.iter();
    judge_callers(ctx, addresses.filter_map(|address| name_at(address)))
}

fn change_scheduled(ctx: &ExecCtx, due: &Due) -> Result<(), Error> {
    let code = due.change.code();
    for mut arrived in newest_under(ctx, due.change.program())? {
        if carries(&arrived, code) {
            scheduled(ctx, &mut arrived, due)?;
        }
    }
    Ok(())
}

fn change_ended(ctx: &ExecCtx, ended: &ChangeEnded) -> Result<(), Error> {
    let key = (ended.height, ended.program.clone());
    let Some(brought) = LANDS.get(ctx, &key)? else {
        return lands_unasked(ctx, &ended.program);
    };
    LANDS.remove(ctx, &key);
    let mut arrived = arrival(ctx, brought.arrival)?;
    match &ended.unlanded {
        None => landed(ctx, &mut arrived),
        Some(why) => did_not_land(ctx, &mut arrived, &brought, ended, why),
    }
}

fn lands_unasked(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    for mut arrived in newest_under(ctx, name)? {
        let what = &arrived.released.what;
        let standing = standing_of(ctx, what, ctx.env().height)?;
        let runs = code_under(ctx, what, standing.as_ref())?;
        if carries(&arrived, runs) {
            landed(ctx, &mut arrived)?;
        }
    }
    Ok(())
}

fn newest_under(ctx: &QueryCtx, name: &str) -> Result<Vec<Arrival>, Error> {
    let mut newest = Vec::new();
    for name in names_of(ctx, name)? {
        for subject in [format!("program:{name}"), format!("view:{name}")] {
            if let Some(n) = LATEST.get(ctx, &subject)? {
                newest.push(arrival(ctx, n)?);
            }
        }
    }
    Ok(newest)
}

fn scheduled(ctx: &ExecCtx, arrived: &mut Arrival, due: &Due) -> Result<(), Error> {
    match &arrived.state {
        State::Requesting
        | State::Held
        | State::Scheduled { .. }
        | State::Landed
        | State::Superseded => Ok(()),
        State::Announced
        | State::Failed { .. }
        | State::Withdrawn
        | State::ReadyToSet
        | State::SetRefused { .. }
        | State::NotLanded { .. }
        | State::Review { .. } => lands_at(ctx, arrived, due),
    }
}

fn landed(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    match arrived.state {
        State::Landed | State::Superseded => Ok(()),
        _ => runs_now(ctx, arrived),
    }
}

fn did_not_land(
    ctx: &ExecCtx,
    arrived: &mut Arrival,
    brought: &Brought,
    ended: &ChangeEnded,
    why: &Why,
) -> Result<(), Error> {
    let at = ended.height;
    if arrived.state != (State::Scheduled { at }) {
        return Ok(());
    }
    let standing = standing_of(ctx, &arrived.released.what, ctx.env().height)?;
    if stands_there(ctx, arrived, standing.as_ref())? {
        return Ok(());
    }
    let is_releases_own = brought.by == Some(own_account(ctx)?);
    let state = match why {
        Why::Cancelled { .. } if !is_releases_own => State::ReadyToSet,
        why => State::NotLanded {
            why: reads_why(why, &ended.program),
        },
    };
    set_stands(ctx, arrived, state)
}

fn judge_callers(ctx: &ExecCtx, moved: impl Iterator<Item = ProgramId>) -> Result<(), Error> {
    let mut asked_again = BTreeSet::new();
    for callee in moved {
        for held in HELD_FOR.scan(ctx, HELD_FOR.prefix_of(&callee).limit(PAGE))? {
            HELD_FOR.remove(ctx, &held);
            let arrived = arrival(ctx, held.1)?;
            match coming::waits_for_the_vote(&arrived) {
                true => {
                    asked_again.insert(came_from(&arrived));
                }
                false => judge_next_block(ctx, held.1)?,
            }
        }
    }
    for key in asked_again {
        coming::ask_once_whole(ctx, key)?;
    }
    Ok(())
}

/// What is held for programs it calls may install beside them under newer rules, or by new code here.
pub(crate) fn judge_the_held(ctx: &ExecCtx) -> Result<(), Error> {
    let held = HELD_FOR.scan(ctx, HELD_FOR.prefix_of(&()).limit(PAGE))?;
    let held: BTreeSet<u64> = held.into_iter().map(|(_, arrival)| arrival).collect();
    for n in held {
        if !coming::waits_for_the_vote(&arrival(ctx, n)?) {
            judge_next_block(ctx, n)?;
        }
    }
    Ok(())
}

fn vote_adopted(ctx: &ExecCtx, adopted: &Adopted) -> Result<(), Error> {
    let subject = match adopted {
        Adopted::Web(_) => "web",
        Adopted::Core(_) => "core",
        Adopted::Rules(_) => {
            coming::rules_began(ctx)?;
            return judge_the_held(ctx);
        }
    };
    let Some(newest) = LATEST.get(ctx, &subject.to_owned())? else {
        return Ok(());
    };
    let mut arrived = arrival(ctx, newest)?;
    let is_it = match adopted {
        Adopted::Web(served) => carries(&arrived, Some(served.archive)),
        Adopted::Core(core) => brings(core, &arrived.released.what),
        Adopted::Rules(_) => false,
    };
    match is_it {
        true => landed(ctx, &mut arrived),
        false => Ok(()),
    }
}

pub(crate) fn set_ended(ctx: &ExecCtx, n: u64, ended: ChangeEnded) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::PROGRAMS)?)?;
    let mut arrived = arrival(ctx, n)?;
    let at = ended.height;
    if arrived.state != (State::Scheduled { at }) {
        return Ok(());
    }
    let Some(why) = ended.unlanded else {
        return runs_now(ctx, &mut arrived);
    };
    let why = reads_why(&why, &ended.program);
    set_stands(ctx, &mut arrived, State::NotLanded { why })
}

fn reads_why(why: &Why, program: &str) -> String {
    match why {
        Why::Refused(refusal) => refusal.sentence.clone(),
        Why::Cancelled { by: Some(account) } => {
            format!("account {account} cancelled it before it landed")
        }
        Why::Cancelled { by: None } => "the validators' vote cancelled it before it landed".into(),
        Why::Overruled => format!("the validators' vote changed {program} instead"),
    }
}

pub(crate) fn settle(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    let goes_on_or_ended = matches!(
        arrived.state,
        State::Requesting | State::Held | State::Landed | State::Superseded
    );
    if goes_on_or_ended {
        return Ok(());
    }
    let standing = standing_of(ctx, &arrived.released.what, ctx.env().height)?;
    if stands_there(ctx, &mut arrived, standing.as_ref())? {
        return Ok(());
    }
    match arrived.state {
        State::Scheduled { .. } => set_stands(ctx, &mut arrived, State::ReadyToSet),
        _ => Ok(()),
    }
}

fn fail(ctx: &ExecCtx, mut arrived: Arrival, why: String) -> Result<(), Error> {
    if arrived.state != State::Requesting {
        return Ok(());
    }
    end_fetches(ctx, &mut arrived)?;
    move_to(ctx, &mut arrived, State::Failed { why })
}

pub(crate) fn carried(ctx: &ExecCtx, n: u64, carried: Carried) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let mut arrived = arrival(ctx, n)?;
    if arrived.state != State::Requesting {
        return Ok(());
    }
    let asked = Some(carried.request);
    let Some(fetch) = arrived
        .fetches
        .iter_mut()
        .find(|fetch| fetch.request == asked)
    else {
        return Ok(());
    };
    match carried.state {
        Carrying::Received => {
            fetch.request = None;
            let kept = ctx.blob_hold_on(carried.blob, blob_line(arrival_line(n), &carried.blob));
            if let Err(refused) = kept {
                let why = format!("its bytes could not be kept: {}", refused.message);
                return fail(ctx, arrived, why);
            }
            fetch.held = true;
            if !has_what_it_asked_for(ctx, &arrived) {
                ARRIVALS.put(ctx, &n, &arrived);
                return Ok(());
            }
            held(ctx, arrived)
        }
        Carrying::Failed { why } => {
            fetch.request = None;
            fail(ctx, arrived, why)
        }
        Carrying::Open | Carrying::Claimed { .. } | Carrying::Cancelled => Ok(()),
    }
}

fn held(ctx: &ExecCtx, mut arrived: Arrival) -> Result<(), Error> {
    move_to(ctx, &mut arrived, State::Held)?;
    judge_next_block(ctx, arrived.n)
}

fn judge_next_block(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        let why = "nothing fills the scheduler role, which runs its judging".to_owned();
        return not_judged(ctx, n, why);
    };
    let judges = scheduler_contract::Op::ScheduleTold {
        when: When::Height(env.height + 1),
        target: env.program.clone(),
        payload: abi::encode(&Op::Judge { arrival: n }),
        told: RunRefused::told_as(|refused| Op::JudgeRefused {
            arrival: n,
            refused,
        }),
    };
    let id = ctx.emit(scheduler.clone(), &judges, Wanted::Wanted);
    PENDING.put(ctx, &id.seq, &Pending::Judge { arrival: n });
    Ok(())
}

pub(crate) fn judge_refused(ctx: &ExecCtx, n: u64, refused: RunRefused) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::SCHEDULER)?)?;
    not_judged(ctx, n, refused.refusal.sentence)
}

fn not_judged(ctx: &ExecCtx, n: u64, why: String) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    let is_to_be_judged = matches!(arrived.state, State::Held | State::Review { .. });
    if !is_to_be_judged {
        return Ok(());
    }
    TOLD_GO.remove(ctx, &n);
    set_stands(ctx, &mut arrived, State::SetRefused { why })
}

pub(crate) fn judge(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let mut arrived = arrival(ctx, n)?;
    let is_newest = is_newest(ctx, &arrived)?;
    match arrived.state {
        State::Held if is_newest => place(ctx, arrived),
        State::Held => {
            TOLD_GO.remove(ctx, &n);
            ctx.blob_release_lines(arrival_line(n));
            move_to(ctx, &mut arrived, State::Superseded)
        }
        State::Review { .. } if installs_itself(ctx, &arrived) => place(ctx, arrived),
        _ => Ok(()),
    }
}

fn installs_itself(ctx: &QueryCtx, arrived: &Arrival) -> bool {
    is_automatic(ctx, arrived) || TOLD_GO.has(ctx, &arrived.n)
}

fn place(ctx: &ExecCtx, mut arrived: Arrival) -> Result<(), Error> {
    keep_notes(ctx, &arrived.released);
    let told_go = TOLD_GO.has(ctx, &arrived.n);
    let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
    let standing = standing.as_ref();
    if stands_there(ctx, &mut arrived, standing)? {
        TOLD_GO.remove(ctx, &arrived.n);
        return Ok(());
    }
    if is_the_votes(&arrived.released.what) {
        return waits_for_a_set(ctx, &mut arrived);
    }
    let is_told_and_may = told_go && set_of(ctx, standing, &arrived)?.is_some();
    match (is_told_and_may, is_automatic(ctx, &arrived)) {
        (true, _) => apply_unless_held(ctx, standing, arrived, Vec::new()),
        (false, true) => install_unasked(ctx, standing, arrived),
        (false, false) => waits_for_a_set(ctx, &mut arrived),
    }
}

fn waits_for_a_set(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    TOLD_GO.remove(ctx, &arrived.n);
    move_to(ctx, arrived, State::ReadyToSet)
}

fn install_unasked(
    ctx: &ExecCtx,
    standing: Option<&Standing>,
    mut arrived: Arrival,
) -> Result<(), Error> {
    let what = &arrived.released.what;
    let Some(over) = code_under(ctx, what, standing)? else {
        return apply_unless_held(ctx, standing, arrived, Vec::new());
    };
    if origin_of(ctx, arrived.link, over)?.is_none() {
        ask_what_it_replaces(ctx, &arrived, over)?;
    }
    match origin_of(ctx, arrived.link, over)? {
        Some(origin) => {
            let may_be_older = may_be_older(&arrived, origin);
            let undone = was_undone(ctx, what, standing)?;
            let doubts = may_be_older.into_iter().chain(undone).collect();
            apply_unless_held(ctx, standing, arrived, doubts)
        }
        None => move_to(ctx, &mut arrived, State::Requesting),
    }
}

/// Why a release is held for review, each reason with the callee it is about, and over what code.
struct Unfit {
    reasons: Vec<(Option<ProgramId>, judge::Reason)>,
    over: crate::BlobId,
}

fn apply_unless_held(
    ctx: &ExecCtx,
    standing: Option<&Standing>,
    mut arrived: Arrival,
    doubts: Vec<judge::Reason>,
) -> Result<(), Error> {
    let unfit = review(ctx, standing, &arrived.released.what, doubts)?;
    let Some(Unfit { reasons, over }) = unfit else {
        return apply(ctx, standing, arrived, None);
    };
    let waits_only_for_callees = reasons.iter().all(|(callee, _)| callee.is_some());
    let programs_lands_them_as_one = programs_contract::land_as_one(ctx).unwrap_or(false);
    let may_go = programs_lands_them_as_one && set_of(ctx, standing, &arrived)?.is_some();
    if waits_only_for_callees && may_go {
        let together = composing::fit_only_together(ctx, &arrived)?;
        if !together.is_empty() {
            return apply_together(ctx, together);
        }
    }
    let mut why = Vec::new();
    for (callee, reason) in reasons {
        if let Some(callee) = callee {
            HELD_FOR.insert(ctx, &(callee, arrived.n));
        }
        why.push(reason.to_string());
    }
    let review = State::Review {
        why: why.join(" "),
        over,
    };
    let is_told = arrived.state == review;
    match is_told {
        true => Ok(()),
        false => move_to(ctx, &mut arrived, review),
    }
}

fn review(
    ctx: &QueryCtx,
    standing: Option<&Standing>,
    what: &What,
    doubts: Vec<judge::Reason>,
) -> Result<Option<Unfit>, Error> {
    let Some(over) = code_under(ctx, what, standing)? else {
        return Ok(None);
    };
    let mut reasons: Vec<_> = doubts.into_iter().map(|why| (None, why)).collect();
    if let What::Program { code, .. } = what {
        let live_interface = section(ctx, over, SCHEMA_SECTION);
        let released_interface = section(ctx, code.blob, SCHEMA_SECTION);
        let breaks = judge::breaks(live_interface, released_interface, "the released code");
        reasons.extend(breaks.into_iter().map(|why| (None, why)));
        let met = met(ctx, code.blob, &BTreeMap::new())?.into_iter();
        reasons.extend(met.filter_map(|met| Some((met.callee, met.now?))));
    }
    Ok((!reasons.is_empty()).then_some(Unfit { reasons, over }))
}

/// The releases for `callee` that are held here and that release may Set once they fit.
pub(crate) fn held_under(ctx: &QueryCtx, callee: &str) -> Result<Vec<Arrival>, Error> {
    let mut held = newest_under(ctx, callee)?;
    held.retain(|arrived| {
        matches!(arrived.state, State::Review { .. }) && installs_itself(ctx, arrived)
    });
    let mut may_go = Vec::new();
    for arrived in held {
        if is_releases_to_set(ctx, &arrived)? {
            may_go.push(arrived);
        }
    }
    Ok(may_go)
}

/// How new code meets each program it calls, one it does not reach here left out. `brought` is the
/// code an update puts in the place of others at the same time.
pub(crate) fn met(
    ctx: &QueryCtx,
    code: crate::BlobId,
    brought: &BTreeMap<ProgramId, crate::BlobId>,
) -> Result<Vec<Met>, Error> {
    let unmet = |why| Met {
        callee: None,
        now: Some(why),
        then: None,
    };
    let unchecked = |why| Ok(vec![unmet(judge::Reason::unchecked(why))]);
    let calls = match judge::calls(section(ctx, code, CALLS_SECTION), "the released code") {
        Ok(calls) => calls,
        Err(why) => return unchecked(why),
    };
    let needs = match judge::needs(section(ctx, code, requires::SECTION), "the released code") {
        Ok(needs) => needs,
        Err(why) => return unchecked(why),
    };
    let filled_by = |role: &str| ctx.env().roles.get(role).map(ToString::to_string);
    let callees: Vec<_> = calls
        .iter()
        .map(|(named, built_against)| (named, built_against, judge::callee(named, filled_by)))
        .collect();
    let needed: Vec<ProgramId> = needs
        .iter()
        .flat_map(|needs| needs.programs.clone())
        .collect();
    let called = callees
        .iter()
        .filter_map(|(_, _, callee)| callee.as_ref().ok());
    let names = needed.iter().chain(called).cloned().collect();
    let standing = programs_contract::standing(ctx, names, where_a_set_lands(ctx))?;
    let (needed, called) = standing.split_at(needed.len());
    let lacks_one = needed.iter().any(|standing| standing.program.is_none());
    let mut called = called.iter();
    let mut found = Vec::new();
    for (named, built_against, callee) in callees {
        let stops = judge::stops(named, needs.as_ref(), lacks_one);
        let callee = match callee {
            Ok(callee) => callee,
            Err(why) => {
                found.extend(stops.then(|| unmet(why)));
                continue;
            }
        };
        let standing = called.next();
        let runs = standing.and_then(|standing| standing.program.as_ref());
        let judged = stops | runs.is_some();
        if judged {
            let runs_as = standing.and_then(|standing| standing.names.first());
            let runs_as = runs_as.unwrap_or(&callee);
            let meets = |code: Option<crate::BlobId>| {
                let runs = code.map(|code| runs_of(ctx, code));
                let unmet = judge::meets(&callee, built_against, runs);
                unmet.map(|unmet| unmet.reason(runs_as))
            };
            found.push(Met {
                callee: Some(runs_as.clone()),
                now: meets(runs.map(|entry| entry.code)),
                then: brought.get(runs_as).map(|code| meets(Some(*code))),
            });
        }
    }
    Ok(found)
}

pub(crate) fn comes_after(ctx: &QueryCtx, code: crate::BlobId) -> Result<Vec<ProgramId>, Error> {
    let calls = judge::calls(section(ctx, code, CALLS_SECTION), "the released code");
    let needs = judge::needs(section(ctx, code, requires::SECTION), "the released code");
    let (Ok(calls), Ok(needs)) = (calls, needs) else {
        return Ok(Vec::new());
    };
    let filled_by = |role: &str| ctx.env().roles.get(role).map(ToString::to_string);
    let mut called: BTreeMap<ProgramId, (bool, &Vec<u8>)> = BTreeMap::new();
    for (named, built_against) in &calls {
        if let Ok(callee) = judge::callee(named, filled_by) {
            let stops = judge::stops(named, needs.as_ref(), false);
            called.insert(callee, (stops, built_against));
        }
    }
    let names = called.keys().cloned().collect();
    let standing = programs_contract::standing(ctx, names, ctx.env().height)?;
    let waiting = called.into_iter().zip(standing);
    let waiting = waiting.filter(|(_, standing)| !standing.waits.is_empty());
    let mut after = Vec::new();
    for ((callee, (stops, built_against)), standing) in waiting {
        let runs = standing.program.as_ref();
        let judged = stops | runs.is_some();
        let code = runs.map(|entry| runs_of(ctx, entry.code));
        let fits_only_later = judged && judge::meets(&callee, built_against, code).is_some();
        if fits_only_later {
            after.push(runs.map_or(callee, |entry| entry.program.clone()));
        }
    }
    Ok(after)
}

fn runs_of(ctx: &QueryCtx, code: crate::BlobId) -> judge::Runs {
    judge::Runs {
        interface: section(ctx, code, SCHEMA_SECTION),
        answers: section(ctx, code, answers::SECTION),
    }
}

pub(crate) fn section(ctx: &QueryCtx, code: crate::BlobId, name: &str) -> judge::Read {
    ::program::section::read(ctx, code, name).map_err(|error| error.message)
}

fn set_of(
    ctx: &QueryCtx,
    standing: Option<&Standing>,
    arrived: &Arrival,
) -> Result<Option<(Change, crate::BlobId)>, Error> {
    let Some((change, over)) = change_of(ctx, standing, &arrived.released.what) else {
        return Ok(None);
    };
    let may = may_set(ctx, arrived, change.program())?;
    Ok(may.then_some((change, over)))
}

/// The change that puts a release's code under what runs, and the code it goes over; none where it
/// changes more than code, which a person has to choose.
pub(crate) fn change_of(
    ctx: &QueryCtx,
    standing: Option<&Standing>,
    what: &What,
) -> Option<(Change, crate::BlobId)> {
    let gives_a_role = !takes_on(ctx, what).is_empty();
    if gives_a_role {
        return None;
    }
    let runs = standing.and_then(|standing| standing.program.as_ref());
    let lists = standing.and_then(|standing| standing.view.as_ref());
    match what {
        What::Program {
            code,
            params: Params::Kept,
            ..
        } => runs.map(|runs| {
            let entry = Entry {
                code: code.blob,
                ..runs.clone()
            };
            (Change::Set(entry), runs.code)
        }),
        What::View { code, .. } => lists.map(|lists| {
            let view = View {
                view: code.blob,
                ..lists.clone()
            };
            (Change::SetView(view), lists.view)
        }),
        _ => None,
    }
}

fn takes_on(ctx: &QueryCtx, what: &What) -> Vec<String> {
    let What::Program { code, .. } = what else {
        return Vec::new();
    };
    let stated = section(ctx, code.blob, requires::SECTION);
    let stated = judge::needs(stated, "the released code").ok().flatten();
    let fills = stated.map(|stated| stated.fills).unwrap_or_default();
    let is_unfilled = |role: &String| ctx.env().roles.get(role).is_none();
    fills.into_iter().filter(is_unfilled).collect()
}

fn may_set(ctx: &QueryCtx, arrived: &Arrival, name: &str) -> Result<bool, Error> {
    let own = own_account(ctx)?;
    Ok(is_automatic(ctx, arrived) && programs_contract::may_set(ctx, name, own)?)
}

fn is_releases_to_set(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
    Ok(set_of(ctx, standing.as_ref(), arrived)?.is_some())
}

fn apply(
    ctx: &ExecCtx,
    standing: Option<&Standing>,
    mut arrived: Arrival,
    reviewed_over: Option<crate::BlobId>,
) -> Result<(), Error> {
    let Some((change, over)) = set_of(ctx, standing, &arrived)? else {
        return waits_for_a_set(ctx, &mut arrived);
    };
    TOLD_GO.remove(ctx, &arrived.n);
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let expected = Some(reviewed_over.unwrap_or(over));
    let after = match &arrived.released.what {
        What::Program { code, .. } => comes_after(ctx, code.blob)?,
        _ => Vec::new(),
    };
    let scheduled = programs_contract::Op::ScheduleAfter {
        scheduled: Scheduled {
            height: where_a_set_lands(ctx),
            change,
        },
        expected,
        after,
    };
    if arrived.state != State::Held {
        move_to(ctx, &mut arrived, State::Held)?;
    }
    let id = ctx.emit(programs, &scheduled, Wanted::Wanted);
    PENDING.put(ctx, &id.seq, &Pending::Set { arrival: arrived.n });
    Ok(())
}

/// Sets releases that need each other. None is Set without the rest: programs refusing one refuses
/// this whole judging, which `JudgeRefused` then tells.
fn apply_together(ctx: &ExecCtx, together: Vec<(Arrival, Step)>) -> Result<(), Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let height = where_a_set_lands(ctx);
    let own = own_account(ctx)?;
    for (mut arrived, step) in together {
        TOLD_GO.remove(ctx, &arrived.n);
        let due = Due {
            height,
            change: step.change.clone(),
            by: Some(own),
        };
        let scheduled = programs_contract::Op::ScheduleAfter {
            scheduled: Scheduled {
                height,
                change: step.change,
            },
            expected: step.expected,
            after: step.after,
        };
        ctx.emit(programs.clone(), &scheduled, Wanted::None);
        lands_at(ctx, &mut arrived, &due)?;
    }
    Ok(())
}

fn may_answer(ctx: &QueryCtx, arrived: &Arrival, what: &str) -> Result<(), Error> {
    let sender = ctx
        .env()
        .sender
        .as_ref()
        .and_then(::program::Principal::account);
    if gives_go(ctx, arrived, sender, false)? {
        return Ok(());
    }
    release_holder(ctx, what)
}

fn gives_go(
    ctx: &QueryCtx,
    arrived: &Arrival,
    account: Option<AccountNumber>,
    holds_release: bool,
) -> Result<bool, Error> {
    if holds_release {
        return Ok(true);
    }
    let ring = follow_of(ctx, arrived)?.and_then(|follow| follow.ring);
    Ok(ring.is_some_and(|ring| account == Some(ring)))
}

fn holds_release(ctx: &QueryCtx, account: Option<AccountNumber>) -> Result<bool, Error> {
    let release = ctx.env().program.clone();
    match account {
        Some(account) => programs_contract::holder_lists(ctx, &release, account),
        None => Ok(false),
    }
}

pub(crate) fn go(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let arrived = arrival(ctx, n)?;
    if let Some(whose) = someone_elses_set(ctx, &arrived)? {
        return Err(wrong_state(whose));
    }
    may_answer(ctx, &arrived, "applies an arrived release")?;
    if arrived.state == State::Landed {
        return Unhindered(ctx).ending(Ending::Now);
    }
    GOING.ending(&Unhindered(ctx), &[n], None)?;
    if let State::Review { over, .. } = arrived.state {
        let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
        return apply(ctx, standing.as_ref(), arrived, Some(over));
    }
    if !takes_go(ctx, &arrived)? {
        return Err(wrong_state(format!(
            "arrived release {n} is {:?}: a go takes one announced, failed, withdrawn, held for review, whose Set was refused or did not land, one that has its bytes and waits only to hear what it replaces, or one ready where release may Set its name itself",
            arrived.state
        )));
    }
    take_go(ctx, arrived)
}

// No go puts in a release whose name release may not Set: whose Set it is, and which one.
fn someone_elses_set(ctx: &QueryCtx, arrived: &Arrival) -> Result<Option<String>, Error> {
    let (name, set, code) = match &arrived.released.what {
        What::Program {
            name,
            code,
            params: Params::Changed,
        } => (
            name,
            "Set, with params of your own since the publisher changed theirs,",
            code,
        ),
        What::Program { name, code, .. } => (name, "Set", code),
        What::View { name, code } => (name, "SetView", code),
        What::Core { .. } | What::Web { .. } => return Ok(None),
    };
    if arrived.state != State::ReadyToSet || is_releases_to_set(ctx, arrived)? {
        return Ok(None);
    }
    let gives = takes_on(ctx, &arrived.released.what);
    if !gives.is_empty() {
        return Ok(Some(format!(
            "arrived release {} is fetched and ready, and no go gives a program a role: this code of {name} takes on {}, which only the validators' vote gives. Update {name} on the Software page, which asks for that vote",
            arrived.n,
            gives.join(" and ")
        )));
    }
    let Some(holder) = programs_contract::holder_of(ctx, name)? else {
        return Ok(None);
    };
    let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
    let ask = match change_of(ctx, standing.as_ref(), &arrived.released.what) {
        Some((change, over)) => ask_for_the_set(ctx, &holder, change, over)?,
        None => format!(
            "The rest and expected are as {name} runs now, which Program of programs answers, and only {holder} may send it"
        ),
    };
    Ok(Some(format!(
        "arrived release {} is fetched and ready, and a go puts in only what release itself may Set: {name} is for {holder} to change. That op is ScheduleOverIn of programs, with blocks {NOTICE}: a {set} of {name} to code {}. {ask}",
        arrived.n,
        abi::hex(code.blob.digest())
    )))
}

fn ask_for_the_set(
    ctx: &QueryCtx,
    holder: &Holder,
    change: Change,
    over: crate::BlobId,
) -> Result<String, Error> {
    let set = programs_contract::Op::ScheduleOverIn {
        blocks: NOTICE,
        change,
        expected: Some(over),
    };
    let env = ctx.env();
    if *holder == Holder::Vote {
        return Ok(env.ask_to_vote_instead(abi::role::PROGRAMS, &abi::encode(&set)));
    }
    let programs = env.role(abi::role::PROGRAMS)?;
    Ok(env.ask_to_sign(
        &holder.to_string(),
        &instead(programs, &[abi::encode(&set)]),
    ))
}

fn takes_go(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    Ok(is_under_way(ctx, arrived) || waits_for_go(ctx, arrived)?)
}

fn is_under_way(ctx: &QueryCtx, arrived: &Arrival) -> bool {
    match &arrived.state {
        State::Requesting => TOLD_GO.has(ctx, &arrived.n),
        State::Held | State::Scheduled { .. } => true,
        State::Announced
        | State::Failed { .. }
        | State::Withdrawn
        | State::SetRefused { .. }
        | State::NotLanded { .. }
        | State::ReadyToSet
        | State::Landed
        | State::Superseded
        | State::Review { .. } => false,
    }
}

fn take_go(ctx: &ExecCtx, mut arrived: Arrival) -> Result<(), Error> {
    if let State::Scheduled { .. } = arrived.state {
        return Ok(());
    }
    TOLD_GO.insert(ctx, &arrived.n);
    let all_held = arrived.fetches.iter().all(|fetch| fetch.held);
    let is_fetching = arrived.state == State::Requesting && !all_held;
    let its_judging_reads_it = is_fetching || arrived.state == State::Held;
    if its_judging_reads_it {
        return Ok(());
    }
    match all_held {
        true => held(ctx, arrived),
        false => request_bytes(ctx, &mut arrived),
    }
}

fn waits_for_go(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    Ok(match &arrived.state {
        State::Announced
        | State::Failed { .. }
        | State::Withdrawn
        | State::SetRefused { .. }
        | State::NotLanded { .. } => true,
        State::ReadyToSet => is_releases_to_set(ctx, arrived)?,
        State::Requesting => arrived.fetches.iter().all(|fetch| fetch.held),
        State::Held
        | State::Scheduled { .. }
        | State::Landed
        | State::Superseded
        | State::Review { .. } => false,
    })
}

pub(crate) fn go_latest(ctx: &ExecCtx, after: Option<String>) -> Result<(), Error> {
    let (newest, more) = newest_after(ctx, after)?;
    let mut going = Vec::new();
    for n in newest {
        let arrived = arrival(ctx, n)?;
        if !takes_go(ctx, &arrived)? {
            continue;
        }
        let answers = may_answer(ctx, &arrived, "applies an arrived release").is_ok();
        if !answers {
            continue;
        }
        going.push(arrived);
    }
    let numbers: Vec<u64> = going.iter().map(|arrived| arrived.n).collect();
    GOING.ending(&Unhindered(ctx), &numbers, None)?;
    for arrived in going {
        take_go(ctx, arrived)?;
    }
    ctx.set_return_data(abi::encode(&more));
    Ok(())
}

fn over(ctx: &ExecCtx, arrived: &Arrival) -> Result<(), Error> {
    let went = match &arrived.state {
        State::Landed => WorkWent::Done,
        State::SetRefused { .. } | State::NotLanded { .. } | State::Failed { .. } => {
            WorkWent::Failed
        }
        State::Withdrawn | State::Superseded => WorkWent::Withdrawn,
        State::Announced
        | State::Requesting
        | State::Held
        | State::Scheduled { .. }
        | State::ReadyToSet
        | State::Review { .. } => return Ok(()),
    };
    let of = of_what(&arrived.released.what);
    let said = match (&arrived.state, reads(arrived)) {
        (_, Some((_, stands))) => format!("the new release of {of}: {stands}"),
        (State::Withdrawn, None) => format!("fetching the new release of {of} was called off"),
        (_, None) => format!("a newer release of {of} took the place of this one"),
    };
    let outcome = awaits_contract::WorkEnd {
        went,
        said,
        link: None,
        data: None,
    };
    GOING.over(&Unhindered(ctx), &arrived.n, outcome)?;
    Ok(())
}

fn newest_after(
    ctx: &QueryCtx,
    after: Option<String>,
) -> Result<(Vec<u64>, Option<String>), Error> {
    let mut range = LATEST.prefix_of(&()).limit(PAGE + 1);
    if let Some(after) = &after {
        range = range.after(LATEST.key(after));
    }
    let mut subjects = LATEST.scan(ctx, range)?;
    let goes_on = subjects.len() as u64 > PAGE;
    subjects.truncate(PAGE as usize);
    let last = subjects.last().map(|(subject, _)| subject.clone());
    let newest = subjects.into_iter().map(|(_, n)| n).collect();
    Ok((newest, last.filter(|_| goes_on)))
}

pub(crate) fn withdraw(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    may_answer(ctx, &arrived, "withdraws an arrived release's fetch")?;
    if arrived.state == State::Withdrawn {
        return Ok(());
    }
    if arrived.state != State::Requesting {
        return Err(wrong_state(format!(
            "arrived release {n} is {:?}: only one being fetched is withdrawn",
            arrived.state
        )));
    }
    end_fetches(ctx, &mut arrived)?;
    move_to(ctx, &mut arrived, State::Withdrawn)
}

pub(crate) fn puts_code_alone(what: &What) -> bool {
    matches!(
        what,
        What::View { .. }
            | What::Program {
                params: Params::Kept,
                ..
            }
    )
}

fn own_strength(arrived: &Arrival, is_automatic: bool) -> Option<Strength> {
    match &arrived.state {
        State::ReadyToSet if coming::waits_for_the_vote(arrived) => None,
        State::Announced
        | State::Failed { .. }
        | State::ReadyToSet
        | State::SetRefused { .. }
        | State::NotLanded { .. }
        | State::Review { .. } => Some(Strength::Alert),
        State::Scheduled { .. } | State::Landed => is_automatic.then_some(Strength::Present),
        State::Requesting | State::Held | State::Withdrawn | State::Superseded => None,
    }
}

pub(crate) fn move_to(ctx: &ExecCtx, arrived: &mut Arrival, state: State) -> Result<(), Error> {
    arrived.state = state;
    arrived.revision += 1;
    ARRIVALS.put(ctx, &arrived.n, arrived);
    let follow = follow_of(ctx, arrived)?;
    let is_automatic = follow.as_ref().is_some_and(|follow| follow.auto);
    let strength = own_strength(arrived, is_automatic);
    let ring = follow.and_then(|follow| follow.ring);
    let told = Telling {
        object: Object::new(OBJECT, arrived.n.to_string())?,
        revision: arrived.revision,
        recipient: ring,
        reads: reads(arrived).filter(|_| strength.is_some()),
        strength,
    };
    tell(ctx, told)?;
    over(ctx, arrived)?;
    coming::moved(ctx, arrived)
}

struct Telling {
    object: Object,
    revision: u64,
    recipient: Option<AccountNumber>,
    reads: Option<(String, String)>,
    strength: Option<Strength>,
}

fn tell(ctx: &ExecCtx, told: Telling) -> Result<(), Error> {
    let Some(notifications) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let Telling {
        object,
        revision,
        recipient,
        reads,
        strength,
    } = told;
    let relations = recipient
        .zip(reads)
        .into_iter()
        .map(|(recipient, (title, body))| Noted {
            recipient,
            reason: Reason::Result,
            detail: format!("{title}. {body}").into_bytes(),
            strength,
        })
        .collect();
    let report = Report {
        object,
        revision,
        actor: Actor::Program(ctx.env().program.clone()),
        relations,
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(
        |change| crate::Query::Words { change },
        &crate::Reply::Words(None),
    )?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    run_apart(ctx, notifications, abi::encode(&op));
    Ok(())
}

/// Ends the notice an earlier build kept of how many releases of a channel wait: the validators are
/// asked for their votes in its place.
pub(crate) fn tell_no_more(ctx: &ExecCtx, waiting: &Waiting) -> Result<(), Error> {
    let Some(one) = waiting.arrivals.first() else {
        return Ok(());
    };
    let (link, channel) = came_from(&arrival(ctx, *one)?);
    let told = Telling {
        object: Object::new(UPDATES, format!("{link}-{channel}"))?,
        revision: waiting.revision + 1,
        recipient: None,
        reads: None,
        strength: None,
    };
    tell(ctx, told)
}

/// Counts what earlier builds kept waiting, and fetches what they left unfetched for a go.
pub(crate) fn gather_kept(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let page = LATEST.range(ctx, page)?;
    for (_, n) in page.items {
        let mut arrived = arrival(ctx, n)?;
        let is_unfetched = arrived.state == State::Announced;
        match is_unfetched && still_sends(ctx, &came_from(&arrived))? {
            true => request_bytes(ctx, &mut arrived)?,
            false => coming::moved(ctx, &arrived)?,
        }
    }
    Ok(page.next)
}

/// Release shows its arrivals nowhere itself, so its notices open nothing and are filed nowhere.
pub(crate) fn words(ctx: &QueryCtx, change: &Told) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    let said = match object.kind() {
        OBJECT => arrival_words(ctx, object.id())?,
        _ => None,
    };
    Ok(said.map(|(title, body)| Words {
        title,
        body,
        link: None,
        filed: None,
        leave: None,
        waits: false,
    }))
}

fn arrival_words(ctx: &QueryCtx, id: &str) -> Result<Option<(String, String)>, Error> {
    let Ok(n) = id.parse::<u64>() else {
        return Ok(None);
    };
    let arrived = ARRIVALS.get(ctx, &n)?;
    Ok(arrived.as_ref().and_then(reads))
}

fn of_what(what: &What) -> String {
    match what {
        What::Program { name, .. } => name.clone(),
        What::View { name, .. } => format!("{name}'s view"),
        What::Core { .. } => "the network's core".to_owned(),
        What::Web { .. } => "the web app".to_owned(),
    }
}

fn reads(arrived: &Arrival) -> Option<(String, String)> {
    let what = of_what(&arrived.released.what);
    let by_vote = is_the_votes(&arrived.released.what);
    let stands = match &arrived.state {
        State::Announced => "It waits for your go, and is fetched once you give it".to_owned(),
        State::Review { why, .. } => format!("It waits for your review. {why}"),
        State::Scheduled { at } => format!("It lands at block {at}"),
        State::Landed if by_vote => "The validators' vote took it up".to_owned(),
        State::Landed => "It runs now".to_owned(),
        State::SetRefused { why } => format!("It could not be applied: {why}"),
        State::NotLanded { why } => format!("It was scheduled and did not land: {why}"),
        State::ReadyToSet if by_vote => {
            "It is fetched and waits for the validators' vote".to_owned()
        }
        State::ReadyToSet => {
            "It is fetched, and changes more than code: it waits for you to choose it".to_owned()
        }
        State::Failed { why } => {
            format!("It could not be fetched, and your go tries it again: {why}")
        }
        State::Requesting | State::Held | State::Withdrawn | State::Superseded => return None,
    };
    Some((format!("A new release of {what}"), stands))
}

pub(crate) fn published(
    ctx: &QueryCtx,
    channel: String,
    page: &PageRequest,
) -> Result<PageResponse<Published>, Error> {
    Ok(PUBLISHED
        .range_of(ctx, &channel, &page.bounded(PAGE))?
        .map(|(_, published)| published))
}

pub(crate) fn subscribers(
    ctx: &QueryCtx,
    channel: String,
    page: &PageRequest,
) -> Result<PageResponse<LinkId>, Error> {
    Ok(SUBSCRIBERS
        .range_of(ctx, &channel, &page.bounded(PAGE))?
        .map(|(_, link)| link))
}

pub(crate) fn followable(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<LinkId>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = crosspond(ctx)?;
    let listing = page.bounded(PAGE).listing(ctx, b"followable".to_vec())?;
    let after = (listing.after())
        .map(|bytes| <[u8; 8]>::try_from(bytes).map(LinkId::from_be_bytes))
        .transpose()
        .map_err(|_| invalid("a cursor of links is a link's number"))?;
    let asked = Query::Takes {
        role: crate::ROLE.to_owned(),
        after,
        limit: u32::try_from(listing.limit()).ok(),
    };
    let (links, next) = match ctx.query::<Query, Reply>(&crosspond, &asked)? {
        Reply::Linked { links, next } => (links, next),
        other => return Err(unexpected_reply(&crosspond, "Takes", &other)),
    };
    let mut takes_follows = Vec::with_capacity(links.len());
    for link in links {
        let speaks = protocol::common::<release_protocol::Op>(ctx, link)?.is_some();
        if speaks {
            takes_follows.push(link);
        }
    }
    Ok(listing.page(takes_follows, next.map(|link| link.to_be_bytes().to_vec())))
}

pub(crate) fn follows(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Follow>, Error> {
    let mut page = FOLLOWS
        .range(ctx, &page.bounded(PAGE))?
        .map(|(_, follow)| follow);
    for follow in &mut page.items {
        follow.auto = AUTO.has(ctx, &(follow.link, follow.channel.clone()));
        if !open(ctx, follow.link)? {
            follow.state = Following::LinkClosed;
        }
    }
    Ok(page)
}

pub(crate) fn answers(
    ctx: &QueryCtx,
    channel: String,
    page: &PageRequest,
) -> Result<PageResponse<Answered>, Error> {
    Ok(ANSWERS
        .range_of(ctx, &channel, &page.bounded(PAGE))?
        .map(|(_, answered)| answered))
}

pub(crate) fn sources(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Source>, Error> {
    Ok(SOURCES
        .range(ctx, &page.bounded(PAGE))?
        .map(|(subject, (link, channel))| Source {
            subject,
            link,
            channel,
        }))
}

pub(crate) fn arrivals(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Arrival>, Error> {
    Ok(ARRIVALS
        .range(ctx, &page.bounded(PAGE))?
        .map(|(_, arrived)| arrived))
}

pub(crate) fn latest(
    ctx: &QueryCtx,
    page: &PageRequest,
    asker: Option<AccountNumber>,
) -> Result<PageResponse<Newest>, Error> {
    let subjects = LATEST.range(ctx, &page.bounded(PAGE))?;
    let holds = holds_release(ctx, asker)?;
    let mut items = Vec::with_capacity(subjects.items.len());
    for (_, n) in subjects.items {
        let arrival = arrival(ctx, n)?;
        let waits_for_go = waits_for_go(ctx, &arrival)?;
        let gives_go = gives_go(ctx, &arrival, asker, holds)?;
        items.push(Newest {
            arrival,
            waits_for_go,
            gives_go,
        });
    }
    Ok(PageResponse {
        height: subjects.height,
        items,
        next: subjects.next,
    })
}

fn within_a_page(codes: &[crate::BlobId]) -> Result<(), Error> {
    if codes.len() <= crate::CODES_AT_ONCE {
        return Ok(());
    }
    Err(invalid(format!(
        "ask for at most {} codes at once, not {}",
        crate::CODES_AT_ONCE,
        codes.len()
    )))
}

pub(crate) fn notes(ctx: &QueryCtx, codes: Vec<crate::BlobId>) -> Result<Vec<Option<Note>>, Error> {
    within_a_page(&codes)?;
    codes
        .iter()
        .map(|code| NOTES.get(ctx, &abi::encode(code)))
        .collect()
}

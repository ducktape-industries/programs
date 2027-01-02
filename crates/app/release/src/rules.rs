//! Each op's rule: publishing a channel's releases, which `telling` tells its followers, following
//! another network's channels, and walking each arrived release to its end: installed by release
//! where its channel is automatic, else by a person, and moved by what programs and valset announce.
use ::program::schema::{Callee, judge};
use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, NetworkId, Outcome, ProgramId, QueryCtx,
    Reply as Wanted, instead, invalid, is_name, not_found, unauthorized, wrong_state,
};
use std::collections::BTreeSet;

use awaits_role::{Ending, Ends as _, Unhindered, WorkEnd, WorkWent};
use borsh::BorshDeserialize;
use crosspond_contract::lets::{LET_KIND, Let, NETWORK, let_use};
use crosspond_trait::{
    CLOSED_KIND, Carried, Carrying, Delivery, LINKED_KIND, LinkId, Which, by_the_links_keeper,
    is_open, needs_role_open,
};
use identity_role::RequireAccount as _;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change as Told, Filed, Object, Reason, Words};
use programs_role::{
    Came, Change, ChangeEnded, ENDED_KIND, Entry, Holder, LET_UPDATE_KIND, NOTICE, Pending as Due,
    SCHEDULED_KIND, Step, UnderName, View, Which as Changes, Why, name_at, named, named_under,
};
use protocol::Peer;
use release_protocol::{Answer, Arrival as Taken, Code, Issued, Params, Released, What};
use scheduler_role::{RunRefused, When, again_next_block, run_apart};
use store::{KeyCodec, PageRequest, PageResponse, Set};
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place};
use validators_role::protocol::Core;
use validators_role::{ADOPTED_KIND, Adopted, Motion, web};

use crate::checksum;
use crate::codes::{self, Call, Codes};
use crate::composing::{Beside, Met, Together};
use crate::newer_rules::{Needed, ask_to_begin, newest_needed, waits_for_rules};
use crate::state::{
    ANSWERS, ARRIVALS, ASKING, AUTO, Brought, COMES_WITH, FOLLOWS, GOING, HEARD, HEARS, HELD_FOR,
    ISSUED, ISSUED_CHECKSUMS, LANDS, LATEST, NEWEST, NEXT_ARRIVAL, NEXT_IN, NOTES, ORIGINS,
    PENDING, PUBLISHED, Pending, SOURCES, SUBSCRIBERS, Sent, TOLD_GO, WANTED, WANTED_AUTO, Waiting,
};
use crate::upgrade::{CODES_BY_CHANNEL, has_walked};
use crate::{
    Answered, Arrival, Fetch, Follow, Following, Newest, Note, OBJECT, Op, Origin, Published, Ring,
    STABLE, Source, State, UPDATES, along, coming, composing, core_here, telling, wanted,
};

pub(crate) const PAGE: u64 = crosspond_trait::MAX_PAGE as u64;

const TO_BE_LET: &str = "Updates from a workspace this one follows then go in by themselves, with nobody here looking at each one first. Until this passes they come and wait, though they were set to go in by themselves.";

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
    programs_role::by_the_vote_or_the_holder_of(ctx, &release, what)
}

pub(crate) fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    let own = identity_role::account_of(ctx, &ctx.env().program)?;
    own.ok_or_else(|| not_found("release holds no account of its own"))
}

pub(crate) const PORT: &str = <release_protocol::Op as protocol::Protocol>::ROLE;

/// The open link to follow `network` over: the one its channel is followed over already, else one
/// whose other end is known, over which packets go.
pub(crate) fn link_to_follow_over(
    ctx: &QueryCtx,
    network: NetworkId,
    channel: &str,
) -> Result<Option<LinkId>, Error> {
    let mut known = None;
    for link in crosspond_trait::links_to(ctx, network)? {
        let Some(row) = crosspond_trait::link(ctx, link)?.filter(|row| !row.closed) else {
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
    Ok(FOLLOWS.has(ctx, source) && is_open(ctx, source.0)?)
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

pub(crate) fn told_as(with: impl FnOnce(Delivery) -> Op) -> Vec<u8> {
    let unknown = unknown_delivery();
    let tail = abi::encode(&unknown).len();
    told_prefix(&with(unknown), tail)
}

fn answered_told(link: LinkId, channel: &str) -> Vec<u8> {
    told_as(|delivery| Op::Answered {
        link,
        channel: channel.to_owned(),
        delivery,
    })
}

fn origin_told_as(arrival: u64, code: crate::BlobId) -> Vec<u8> {
    told_as(|delivery| Op::OriginTold {
        arrival,
        code,
        delivery,
    })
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

pub(crate) fn blob_ids(what: &What) -> Vec<crate::BlobId> {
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
            programs_role::by_the_vote_or_the_holder_of(ctx, name, &publishes)?;
            programs_role::held_code(ctx, code.blob)?;
        }
        What::Core { .. } => {
            release_holder(ctx, &publishes)?;
            names_its_commit(source.as_deref())?;
        }
        What::Web { code } => {
            release_holder(ctx, &publishes)?;
            web::held_archive(ctx, code.blob)?;
        }
    }
    for code in codes(&mut what) {
        at_held_length(ctx, code)?;
    }
    telling::every_follower_has_its_place(ctx)?;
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
    telling::carry_release(ctx, &channel, n, replaced)?;
    telling::send(ctx, channel, n)?;
    ctx.set_return_data(abi::encode(&n));
    Ok(())
}

/// A follower tells by it whether its computers run a core already, and whether that is an older one.
fn names_its_commit(source: Option<&str>) -> Result<(), Error> {
    match source.and_then(release_protocol::commit_in) {
        Some(_) => Ok(()),
        None => Err(invalid(
            "a core is published with the commit it was built from: give source as its duck:// address, which ends in /commit/<its full id>",
        )),
    }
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
    ISSUED_CHECKSUMS.remove(ctx, &key);
    ctx.blob_release_lines(published_line(channel, n));
    Ok(())
}

fn index_codes(ctx: &ExecCtx, released: &Released) -> Result<(), Error> {
    for code in released.known_by() {
        let key = (abi::encode(&code), released.channel.clone());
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

pub(crate) struct Subscribing {
    pub(crate) link: LinkId,
    pub(crate) channel: String,
    pub(crate) auto: bool,
    pub(crate) ring: Option<AccountNumber>,
}

pub(crate) fn follow(ctx: &ExecCtx, following: Subscribing) -> Result<(), Error> {
    needs_role_open(ctx, following.link, PORT)?;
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
    let was_automatic = AUTO.has(ctx, &key);
    keep_automatic(ctx, &AUTO, &key, follow.auto)?;
    FOLLOWS.put(ctx, &key, follow);
    match (was_automatic, follow.auto) {
        (false, true) => judge_what_waited(ctx, &key),
        (true, false) => judge_what_it_held(ctx, &key),
        _ => Ok(()),
    }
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
    if turns_on {
        run_apart(ctx, ctx.env().program.clone(), abi::encode(&Op::AskToBeLet));
    }
    Ok(())
}

/// What release asks of programs, or gives back, as itself; as the vote it is what lets it.
fn lets_release_update(ctx: &QueryCtx, may: bool) -> Result<programs_role::Op, Error> {
    let account = own_account(ctx)?;
    Ok(programs_role::Op::LetUpdate { account, may })
}

fn vote_to_let_it(ctx: &QueryCtx) -> Result<Motion, Error> {
    let lets_it = lets_release_update(ctx, true)?;
    Ok(Motion::Role {
        role: abi::role::PROGRAMS.to_owned(),
        op: abi::encode(&lets_it),
    })
}

fn is_let(ctx: &QueryCtx) -> Result<bool, Error> {
    programs_role::may_update(ctx, own_account(ctx)?)
}

/// An automatic channel installs nothing before a vote lets release update what runs, so whoever
/// votes here is asked for it. The vote that turned the channel on may let release in the same frame,
/// only after that, so release asks a block later and rings nobody for what is decided by then.
pub(crate) fn ask_to_be_let(ctx: &ExecCtx) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let nothing_to_ask = is_let(ctx)? || !has_an_automatic_channel(ctx)?;
    if nothing_to_ask {
        return Ok(());
    }
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let ask = validators_role::Op::Propose {
        motion: vote_to_let_it(ctx)?,
        note: TO_BE_LET.to_owned(),
        from: None,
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
            " It installs once a second vote lets release update what runs, which release itself asks of whoever votes once this one counts. To have both asked at once, send the one request this program's guide has under ## Turning updates on."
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

pub(crate) fn ask(
    ctx: &ExecCtx,
    link: LinkId,
    channel: &str,
    op: release_protocol::Op,
) -> Result<(), Error> {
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
    by_the_links_keeper(ctx)?;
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
    let outcome = WorkEnd {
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
    along::forget(ctx, &key)?;
    judge_what_it_held(ctx, &key)?;
    if !crosspond_trait::is_open(ctx, link)? {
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

/// What waits for the vote is release's to Set once the channel is automatic, but for what may be older
/// than what runs: that is asked for in a vote of its own, and stays there.
fn judge_what_waited(ctx: &ExecCtx, channel: &(LinkId, String)) -> Result<(), Error> {
    for n in coming::waiting(ctx, channel)? {
        let arrived = arrival(ctx, n)?;
        let is_held = matches!(arrived.state, State::Review { .. });
        if is_held {
            coming::leaves_what_waits(ctx, &arrived)?;
            judge_next_block(ctx, n)?;
            continue;
        }
        let stays =
            is_the_votes(&arrived.released.what) || may_be_older_than_what_runs(ctx, &arrived)?;
        if !stays {
            held(ctx, arrived)?;
        }
    }
    Ok(())
}

/// What each automatic channel left to the vote may be release's to Set now: the vote let it, or its own
/// code takes more than the one before.
fn judge_what_each_waited_for(ctx: &ExecCtx) -> Result<(), Error> {
    for channel in AUTO.all(ctx)? {
        judge_what_waited(ctx, &channel)?;
    }
    Ok(())
}

fn may_be_older_than_what_runs(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    let what = &arrived.released.what;
    let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
    let Some(over) = code_under(ctx, what, standing.as_ref())? else {
        return Ok(false);
    };
    let origin = origin_of(ctx, arrived.link, over)?;
    Ok(origin.is_some_and(|origin| may_be_older(arrived, origin).is_some()))
}

/// What release held while it was to Set it is the vote's to put in once the channel is by hand.
fn judge_what_it_held(ctx: &ExecCtx, channel: &(LinkId, String)) -> Result<(), Error> {
    for (_, n) in LATEST.all(ctx)? {
        let arrived = arrival(ctx, n)?;
        let is_held = matches!(arrived.state, State::Review { .. });
        let is_judged_anew = is_held && came_from(&arrived) == *channel;
        if is_judged_anew {
            judge_next_block(ctx, n)?;
        }
    }
    Ok(())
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
    Ok(named_under(ctx, name, Some(where_a_set_lands(ctx)))?.names)
}

pub(crate) fn where_a_set_lands(ctx: &QueryCtx) -> u64 {
    ctx.env().height + NOTICE
}

pub(crate) fn standing_of(
    ctx: &QueryCtx,
    what: &What,
    at_height: u64,
) -> Result<Option<UnderName>, Error> {
    let (What::Program { name, .. } | What::View { name, .. }) = what else {
        return Ok(None);
    };
    named_under(ctx, name, Some(at_height)).map(Some)
}

pub(crate) fn code_under(
    ctx: &QueryCtx,
    what: &What,
    standing: Option<&UnderName>,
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

/// Each code whose place a release takes and whose age its publisher alone can tell, where `runs` is the
/// code that stands under its name. A web app is asked for whatever it replaces.
pub(crate) fn takes_the_place_of(
    ctx: &QueryCtx,
    released: &Released,
    runs: Option<crate::BlobId>,
) -> Result<BTreeSet<crate::BlobId>, Error> {
    match &released.what {
        What::Core { protocol, .. } => Ok(core_here::as_new_as(ctx, released, *protocol)?.commits),
        What::Web { .. } => Ok(BTreeSet::new()),
        What::Program { .. } | What::View { .. } => Ok(runs.into_iter().collect()),
    }
}

pub(crate) fn served_web(ctx: &QueryCtx) -> Result<Option<crate::BlobId>, Error> {
    let served = validators_role::settings(ctx, None)?.web;
    Ok(served.map(|web| web.archive))
}

fn runs_already(
    ctx: &QueryCtx,
    released: &Released,
    code: Option<crate::BlobId>,
) -> Result<bool, Error> {
    let what = &released.what;
    if !matches!(what, What::Core { .. }) {
        return Ok(code.is_some_and(|code| blob_ids(what) == [code]));
    }
    let chosen = validators_role::settings(ctx, None)?.core;
    let was_chosen = chosen.is_some_and(|core| brings(&core, what));
    Ok(was_chosen || core_here::runs_everywhere(ctx, released)?)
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

/// What a release that is taken finds here.
pub(crate) enum Stands {
    /// The code its app runs, none known of the core.
    Runs(Option<crate::BlobId>),
    /// No such app, and it comes along with an update of this one.
    ComesWith(ProgramId),
}

pub(crate) fn released(ctx: &ExecCtx, peer: &Peer, sent: Sent) -> Result<Taken, Error> {
    let what = &sent.released.what;
    let key = (peer.link, sent.released.channel.clone());
    if !FOLLOWS.has(ctx, &key) {
        return Err(unauthorized(format!(
            "this network follows no {} over link {}",
            key.1, peer.link
        )));
    }
    let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
    let runs = code_under(ctx, what, standing.as_ref())?;
    let stands = match runs.is_some() || is_the_votes(what) {
        true => Some(Stands::Runs(runs)),
        false => along::brought_by(ctx, what)?.map(Stands::ComesWith),
    };
    let Some(stands) = stands else {
        along::turn_down(ctx, peer.link, sent)?;
        return Ok(Taken::NotRunning);
    };
    let taken = take(ctx, peer.link, sent.released, stands)?;
    if taken == Taken::Announced {
        coming::begins(ctx, &key)?;
    }
    Ok(taken)
}

/// Takes a release of a followed channel, and has its bytes fetched where it is new here.
pub(crate) fn take(
    ctx: &ExecCtx,
    link: LinkId,
    mut released: Released,
    stands: Stands,
) -> Result<Taken, Error> {
    let (runs, comes_with) = match stands {
        Stands::Runs(runs) => (runs, None),
        Stands::ComesWith(program) => (None, Some(program)),
    };
    if let (Some(_), What::Program { params, .. }) = (&comes_with, &mut released.what) {
        *params = Params::Kept;
    }
    let key = (link, released.channel.clone());
    let subject = released.what.subject();
    let subjects = subjects_of(ctx, &subject)?;
    let source = source_of(ctx, &subjects)?;
    let followed_source = match &source {
        Some(source) => still_sends(ctx, source)?,
        None => false,
    };
    if !followed_source {
        set_source(ctx, subject.clone(), link, released.channel.clone())?;
    } else if source != Some(key.clone()) {
        return Ok(Taken::NotSource);
    }
    keep_origins(ctx, link, &released)?;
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
        let left_since = comes_with.is_some() && kept.state == State::Landed;
        let is_in_hand = same_code && in_hand(&kept.state) && !left_since;
        let taken_already = is_in_hand && still_sends(ctx, &came_from(&kept))?;
        if taken_already {
            return Ok(Taken::AlreadyHave);
        }
        supersede_arrival(ctx, &mut kept)?;
        LATEST.remove(ctx, known_as);
    }
    if runs_already(ctx, &released, runs)? {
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
        link,
        released,
        height: ctx.env().height,
        fetches,
        state: State::Announced,
        revision: 0,
    };
    LATEST.put(ctx, &subject, &n);
    if let Some(program) = &comes_with {
        COMES_WITH.put(ctx, &n, program);
    }
    for replaces in takes_the_place_of(ctx, &arrived.released, runs)? {
        let origin = origin_of(ctx, link, replaces)?;
        if !is_said(origin.as_ref(), &arrived) {
            ask_what_it_replaces(ctx, &arrived, replaces)?;
        }
    }
    request_bytes(ctx, &mut arrived)?;
    Ok(Taken::Announced)
}

fn keep_origins(ctx: &ExecCtx, link: LinkId, released: &Released) -> Result<(), Error> {
    for code in released.known_by() {
        let mut issued = match origin_of(ctx, link, code)? {
            Some(Origin::Released(issued)) => issued,
            _ => Vec::new(),
        };
        issued.retain(|issued| issued.channel != released.channel);
        issued.push(Issued {
            channel: released.channel.clone(),
            n: released.n,
        });
        keep_origin(ctx, link, code, Origin::Released(issued));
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
    by_the_links_keeper(ctx)?;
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
    codes: Vec<crate::BlobId>,
) -> Result<Vec<Vec<Issued>>, Error> {
    within_a_page(&codes)?;
    if !has_walked(ctx, CODES_BY_CHANNEL)? {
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
            "The workspace it came from never released what runs here, so nobody knows which of the two is newer.",
        )),
        Origin::Unsaid { why } => Some(judge::Reason::says(format!(
            "The workspace it came from does not say whether it released what runs here, so nobody knows which of the two is newer: {why}."
        ))),
    }
}

pub(crate) fn was_undone(what: &What, standing: Option<&UnderName>) -> Option<judge::Reason> {
    let (Some(standing), What::Program { code, .. } | What::View { code, .. }) = (standing, what)
    else {
        return None;
    };
    let before = standing.before.as_ref();
    let was_undone = before.is_some_and(|before| before.undone & (before.code == code.blob));
    was_undone
        .then(|| judge::Reason::says("It was undone here, so it does not go in again by itself."))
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
    for fetch in arrived.fetches.iter_mut().filter(|fetch| !fetch.held) {
        fetch.request = None;
    }
    move_to(ctx, arrived, State::Requesting)?;
    for fetch in arrived.fetches.iter().filter(|fetch| !fetch.held) {
        let wanted = crosspond_trait::Wanted {
            link: arrived.link,
            role: PORT.to_owned(),
            blob: fetch.code.blob,
            len: fetch.code.len,
            told: Some(crosspond_trait::told(|carried| Op::Carried {
                arrival: arrived.n,
                carried,
            })),
        };
        let id = crosspond_trait::try_request(ctx, wanted)?;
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
            crosspond_trait::withdraw_request(ctx, request)?;
        }
    }
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(pending) = PENDING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    PENDING.remove(ctx, &id.seq);
    match (pending, outcome) {
        (Pending::Request { arrival: n, blob }, Outcome::Applied { output }) => {
            let request = crosspond_trait::asked(output)?;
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
                return crosspond_trait::withdraw_request(ctx, request);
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
        (Pending::Ask { link, channel }, outcome) => {
            coming::asked(ctx, (link, channel), None, outcome)
        }
        (
            Pending::AskFor {
                link,
                channel,
                holds,
            },
            outcome,
        ) => coming::asked(ctx, (link, channel), Some(holds), outcome),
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

pub(crate) fn stands_there(
    ctx: &ExecCtx,
    arrived: &mut Arrival,
    standing: Option<&UnderName>,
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
    let runs_it = runs_already(ctx, &arrived.released, runs)?;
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
    let Some(seat) = subscriptions_trait::seated(ctx) else {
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

pub(crate) fn hear_of_networks(ctx: &ExecCtx) -> Result<(), Error> {
    if subscriptions_trait::seated(ctx).is_none() {
        return Err(wrong_state(
            "nothing fills the subscriptions role here, so release would never hear that the network is linked: Follow its channel over the link once there is one",
        ));
    }
    for below in [crosspond_trait::LINK, NETWORK] {
        let at = Place::at_role::<crosspond_trait::Op>(vec![below.to_owned()]);
        subscriptions_trait::subscribe(ctx, at, Hears::All)?;
    }
    Ok(())
}

pub(crate) fn hear_of_networks_it_keeps(ctx: &ExecCtx) -> Result<(), Error> {
    let is_any_wanted = !WANTED.scan(ctx, WANTED.prefix_of(&()).limit(1))?.is_empty();
    let any_follower = SUBSCRIBERS.scan(ctx, SUBSCRIBERS.prefix_of(&()).limit(1))?;
    let keeps_any = is_any_wanted || !any_follower.is_empty();
    match keeps_any && subscriptions_trait::seated(ctx).is_some() {
        true => hear_of_networks(ctx),
        false => Ok(()),
    }
}

pub(crate) fn begin_to_hear(ctx: &ExecCtx, after: Option<String>) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(hears) = yet_to_hear(ctx)? else {
        return Ok(());
    };
    let [_, programs, valset] = &hears;
    for announces in [programs, valset] {
        let address = ducklink::path(announces, &[])
            .ok_or_else(|| invalid(format!("{announces} has no duck:// address")))?;
        subscriptions_trait::subscribe(ctx, address, Hears::All)?;
    }
    hear_of_networks_it_keeps(ctx)?;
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
    let announcer = activity.program();
    let fills = |role: &str| ctx.env().roles.get(role) == announcer.as_ref();
    if fills(abi::role::PROGRAMS) {
        return change_moved(ctx, activity);
    }
    if fills(abi::role::VALIDATORS) && activity.kind == ADOPTED_KIND {
        return vote_adopted(ctx, &event_of(activity)?);
    }
    if fills(abi::role::CROSSPOND) {
        return network_moved(ctx, activity);
    }
    Ok(())
}

fn network_moved(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    match activity.kind.as_str() {
        LINKED_KIND => wanted::linked(ctx, crosspond_trait::known(&activity.event)?),
        CLOSED_KIND => telling::link_closed(ctx, crosspond_trait::closed(&activity.event)?),
        LET_KIND => what_is_let_changed(ctx, let_use(&activity.event)?),
        _ => Ok(()),
    }
}

fn what_is_let_changed(ctx: &ExecCtx, change: Let) -> Result<(), Error> {
    if change.role != crate::ROLE {
        return Ok(());
    }
    telling::what_is_let_changed(ctx, &change)?;
    wanted::what_is_let_changed(ctx, change)
}

fn event_of<T: BorshDeserialize>(activity: &Announcement) -> Result<T, Error> {
    abi::decode(&activity.event).map_err(::program::kernel::error_from)
}

fn change_moved(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    match activity.kind.as_str() {
        SCHEDULED_KIND => change_scheduled(ctx, &event_of(activity)?)?,
        ENDED_KIND => change_ended(ctx, &event_of(activity)?)?,
        LET_UPDATE_KIND => return may_update_now(ctx, event_of(activity)?),
        _ => return Ok(()),
    }
    let addresses = activity.addresses.iter();
    judge_callers(ctx, addresses.filter_map(|address| name_at(address)))
}

fn may_update_now(ctx: &ExecCtx, account: AccountNumber) -> Result<(), Error> {
    match account == own_account(ctx)? {
        true => judge_what_each_waited_for(ctx),
        false => Ok(()),
    }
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
    if ended.unlanded.is_none()
        && let Some(code) = replaced_by(ctx, ended)?
    {
        codes::forget(ctx, code)?;
    }
    match LANDS.get(ctx, &key)? {
        Some(brought) => {
            LANDS.remove(ctx, &key);
            let mut arrived = arrival(ctx, brought.arrival)?;
            match &ended.unlanded {
                None => landed(ctx, &mut arrived)?,
                Some(why) => did_not_land(ctx, &mut arrived, &brought, ended, why)?,
            }
        }
        None => lands_unasked(ctx, &ended.program)?,
    }
    for newest in newest_under(ctx, &ended.program)? {
        goes_over_what_runs(ctx, &newest)?;
    }
    Ok(())
}

fn goes_over_what_runs(ctx: &ExecCtx, arrived: &Arrival) -> Result<(), Error> {
    let what = &arrived.released.what;
    let standing = standing_of(ctx, what, ctx.env().height)?;
    let runs = code_under(ctx, what, standing.as_ref())?;
    coming::goes_over_another(ctx, arrived, runs)
}

/// The code whose place a change took as it landed, as programs keeps it, newest first.
fn replaced_by(ctx: &QueryCtx, ended: &ChangeEnded) -> Result<Option<crate::BlobId>, Error> {
    let mut after = None;
    loop {
        let of = Changes::Landed;
        let page = PageRequest { after, limit: None };
        let (_, landed) = ctx.ask_role(programs_role::ask::Changes { of, page })?;
        for landed in landed.items.iter().filter_map(|landed| landed.read()) {
            if landed.height < ended.height {
                return Ok(None);
            }
            let name = landed.change.program();
            let is_it = (landed.height, name) == (ended.height, ended.program.as_str());
            if let (true, Came::Landed { before, .. }) = (is_it, landed.came) {
                return Ok(before);
            }
        }
        let Some(next) = landed.next else {
            return Ok(None);
        };
        after = Some(next);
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

pub(crate) fn newest_under(ctx: &QueryCtx, name: &str) -> Result<Vec<Arrival>, Error> {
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

pub(crate) fn judge_callers(
    ctx: &ExecCtx,
    moved: impl Iterator<Item = ProgramId>,
) -> Result<(), Error> {
    let mut asked_again = BTreeSet::new();
    let roles = &ctx.env().roles;
    let moved = moved.flat_map(|program| {
        let fills = roles.iter().filter(|(_, filled)| **filled == program);
        let fills: Vec<String> = fills.map(|(role, _)| role.to_owned()).collect();
        fills.into_iter().chain([program])
    });
    for callee in moved {
        for held in HELD_FOR.scan(ctx, HELD_FOR.prefix_of(&callee))? {
            HELD_FOR.remove(ctx, &held);
            let arrived = arrival(ctx, held.1)?;
            match coming::is_waiting(ctx, &arrived)? {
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

/// Has each release that a channel brought judged again if it is held for something no release here
/// brings by its name, or if a vote for what does could not be asked for: all but `last`.
pub(crate) fn judge_those_that_lack(
    ctx: &ExecCtx,
    key: &(LinkId, String),
    last: Option<u64>,
) -> Result<(), Error> {
    let was_refused = coming::was_refused(ctx, key)?;
    let mut judged = BTreeSet::new();
    for (lacks, n) in HELD_FOR.all(ctx)? {
        let arrived = arrival(ctx, n)?;
        let is_held =
            matches!(arrived.state, State::Review { .. }) && !coming::is_waiting(ctx, &arrived)?;
        let is_one = is_held && came_from(&arrived) == *key && last != Some(n);
        if is_one && !judged.contains(&n) && (was_refused || !is_brought_by_name(ctx, &lacks)?) {
            judged.insert(n);
        }
    }
    for n in judged {
        judge_next_block(ctx, n)?;
    }
    Ok(())
}

fn is_brought_by_name(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    let is_a_program = |one: &Arrival| matches!(one.released.what, What::Program { .. });
    let brings = newest_under(ctx, name)?;
    Ok(brings
        .iter()
        .any(|one| is_a_program(one) && has_yet_to_go_in(one)))
}

pub(crate) fn has_yet_to_go_in(newest: &Arrival) -> bool {
    !matches!(newest.state, State::Landed | State::Withdrawn)
}

/// What is held for newer rules, or for programs it calls, may install under those that begin.
fn judge_the_held(ctx: &ExecCtx) -> Result<(), Error> {
    let mut judged = BTreeSet::new();
    for held in HELD_FOR.all(ctx)? {
        if !coming::is_waiting(ctx, &arrival(ctx, held.1)?)? {
            HELD_FOR.remove(ctx, &held);
            judged.insert(held.1);
        }
    }
    for n in judged {
        judge_next_block(ctx, n)?;
    }
    Ok(())
}

/// The code of release's own that runs may take what the one before held or left out, so each newest
/// arrival held here is judged again, and what waits for the vote is asked for.
pub(crate) fn judge_what_waits(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let newest = LATEST.range(ctx, page)?;
    for (_, n) in newest.items {
        let arrived = arrival(ctx, n)?;
        let is_held = matches!(arrived.state, State::Review { .. });
        let is_judged_alone = is_held && !coming::is_waiting(ctx, &arrived)?;
        if is_judged_alone {
            judge_next_block(ctx, n)?;
        }
    }
    if newest.next.is_none() {
        judge_what_each_waited_for(ctx)?;
        coming::ask_of_each_channel(ctx)?;
    }
    Ok(newest.next)
}

fn vote_adopted(ctx: &ExecCtx, adopted: &Adopted) -> Result<(), Error> {
    let subject = match adopted {
        Adopted::Web(_) => "web",
        Adopted::Core(_) => "core",
        Adopted::Rules(_) => {
            coming::ask_of_each_channel(ctx)?;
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
    if is_it {
        return landed(ctx, &mut arrived);
    }
    if let Adopted::Core(_) = adopted {
        coming::comes_after_another(ctx, &arrived);
    }
    goes_over_what_runs(ctx, &arrived)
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
        Why::Cancelled { by: None } => "the workspace cancelled it before it landed".into(),
        Why::Overruled => format!("the workspace changed {program} another way instead"),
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
    by_the_links_keeper(ctx)?;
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
    let judges = scheduler_role::Op::Book {
        when: When::Height(env.height + 1),
        target: env.program.clone(),
        payload: abi::encode(&Op::Judge { arrival: n }),
        told: Some(RunRefused::told_as(|refused| Op::JudgeRefused {
            arrival: n,
            refused,
        })),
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
    let is_judged_with_others = coming::is_waiting(ctx, &arrived)?;
    match arrived.state {
        State::Held if is_newest => place(ctx, arrived),
        State::Held => {
            TOLD_GO.remove(ctx, &n);
            ctx.blob_release_lines(arrival_line(n));
            move_to(ctx, &mut arrived, State::Superseded)
        }
        State::Review { .. } if !is_judged_with_others => place(ctx, arrived),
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
    if !is_automatic(ctx, &arrived) {
        return waits_for_a_set(ctx, &mut arrived);
    }
    let judged = codes::judged(ctx, |codes| placed(codes, standing, &arrived, told_go))?;
    let Some(placed) = judged else {
        return judge_next_block(ctx, arrived.n);
    };
    match placed {
        Placed::OnceKnown(over) => {
            ask_what_it_replaces(ctx, &arrived, over)?;
            match origin_of(ctx, arrived.link, over)? {
                Some(_) => place(ctx, arrived),
                None => move_to(ctx, &mut arrived, State::Requesting),
            }
        }
        Placed::Alone(set) => apply(ctx, arrived, set),
        Placed::Together(steps) => apply_together(ctx, steps),
        Placed::ByTheVote(arrivals) => go_by_the_vote(ctx, arrivals),
        Placed::Waits => waits_for_a_set(ctx, &mut arrived),
        Placed::Held(held) => hold(ctx, arrived, held),
    }
}

fn waits_for_a_set(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    TOLD_GO.remove(ctx, &arrived.n);
    let was_held = matches!(arrived.state, State::Review { .. });
    match was_held && puts_code_alone(&arrived.released.what) {
        true => coming::join_what_waits(ctx, std::slice::from_ref(arrived)),
        false => move_to(ctx, arrived, State::ReadyToSet),
    }
}

/// Leaves arrivals of one channel to one vote, each with what it `brings`. What is held here for one of
/// them is judged again, since it may be what that one needs.
fn go_by_the_vote(ctx: &ExecCtx, arrivals: Vec<(Arrival, Vec<String>)>) -> Result<(), Error> {
    let mut brought = Vec::new();
    let mut were_held = Vec::new();
    for (mut arrived, brings) in arrivals {
        if coming::is_waiting(ctx, &arrived)? {
            continue;
        }
        TOLD_GO.remove(ctx, &arrived.n);
        brought.extend(brings);
        match arrived.state {
            State::Review { .. } => were_held.push(arrived),
            _ => move_to(ctx, &mut arrived, State::ReadyToSet)?,
        }
    }
    coming::join_what_waits(ctx, &were_held)?;
    judge_callers(ctx, brought.into_iter())
}

/// Why a release is held for review, each reason with the program whose word has it judged again, a
/// callee it is about, the role that one is yet to fill, or the validators' own for newer rules, and over
/// what code.
struct Unfit {
    reasons: Vec<Holds>,
    over: crate::BlobId,
}

struct Holds {
    whom: Option<ProgramId>,
    why: judge::Reason,
    ends_with_an_update: bool,
}

impl From<judge::Reason> for Holds {
    fn from(why: judge::Reason) -> Self {
        Holds {
            whom: None,
            why,
            ends_with_an_update: false,
        }
    }
}

/// How a release held only for others comes in beside those that wait here.
enum WayIn {
    /// release Sets them all in one go, in this order.
    Itself(Vec<(Arrival, Step)>),
    /// These need each other or are needed by those that do, and one vote brings them.
    OneVote(Vec<Arrival>),
    /// It would take one vote, which can't be asked for, for this reason.
    NoOneVote(judge::Reason),
    /// It stays held until one it waits for moves.
    NotYet,
}

fn way_in(codes: &Codes<'_>, arrived: &Arrival) -> Result<WayIn, Error> {
    let Together {
        steps,
        need_each_other,
    } = composing::fit_only_together(codes, arrived)?;
    if let Some(steps) = as_release_sets(codes, &steps)? {
        return Ok(WayIn::Itself(steps));
    }
    let mut each_other = steps.clone();
    each_other.retain(|(_, step)| need_each_other.contains(step.change.program()));
    let none_needs_the_vote =
        each_other.is_empty() || as_release_sets(codes, &each_other)?.is_some();
    if none_needs_the_vote {
        return Ok(WayIn::NotYet);
    }
    let came_the_same_way = |one: &Arrival| came_from(one) == came_from(arrived);
    each_other.retain(|(one, _)| !came_the_same_way(one));
    if !each_other.is_empty() {
        let names = each_other.iter();
        let names: Vec<&str> = names.map(|(_, step)| step.change.program()).collect();
        return Ok(WayIn::NoOneVote(judge::Reason::says(format!(
            "It goes in only together with {}, which another channel brings, and each request is for what one channel brings. Somebody here has to say yes to each.",
            names.join(" and ")
        ))));
    }
    let arrivals = steps.into_iter().map(|(one, _)| one);
    Ok(WayIn::OneVote(arrivals.filter(came_the_same_way).collect()))
}

/// What comes of a release of a channel that installs by itself.
enum Placed {
    /// First somebody has to say what the code is that it replaces.
    OnceKnown(crate::BlobId),
    Alone(Setting),
    Together(Vec<(Arrival, Step)>),
    ByTheVote(Vec<(Arrival, Vec<String>)>),
    /// Its Set takes a person.
    Waits,
    Held(Held),
}

struct Held {
    unfit: Unfit,
    /// The apps its code split off, which its channel may have told of.
    split_off: Vec<ProgramId>,
    needs_rules: Option<Needed>,
    goes_on_by_itself: bool,
}

fn placed(
    codes: &Codes<'_>,
    standing: Option<&UnderName>,
    arrived: &Arrival,
    told_go: bool,
) -> Result<Placed, Error> {
    let ctx = codes.ctx;
    let what = &arrived.released.what;
    let set = set_of(codes, standing, arrived)?;
    let is_told_and_may = told_go && set.is_some();
    let over = code_under(ctx, what, standing)?;
    let mut doubts = Vec::new();
    if let Some(over) = over.filter(|_| !is_told_and_may) {
        let Some(origin) = origin_of(ctx, arrived.link, over)? else {
            return Ok(Placed::OnceKnown(over));
        };
        doubts.extend(may_be_older(arrived, origin));
        doubts.extend(was_undone(what, standing));
    }
    let goes_by_the_vote = set.is_none() && puts_code_alone(what);
    if goes_by_the_vote {
        return by_the_vote(codes, vec![arrived.clone()]);
    }
    let Some(mut unfit) = review(codes, standing, what, doubts)? else {
        return Ok(match set {
            Some(set) => Placed::Alone(setting(codes, set)?),
            None => Placed::Waits,
        });
    };
    let waits_only_for_others = unfit.reasons.iter().all(|holds| holds.whom.is_some());
    let mut split_off = Vec::new();
    if waits_only_for_others && set.is_some() {
        match way_in(codes, arrived)? {
            WayIn::Itself(steps) => return Ok(Placed::Together(steps)),
            WayIn::OneVote(arrivals) => return by_the_vote(codes, arrivals),
            WayIn::NoOneVote(why) => unfit.reasons.push(Holds::from(why)),
            WayIn::NotYet => {}
        }
        split_off = along::split_off(codes, arrived)?;
    }
    let needs_rules = match waits_only_for_others {
        true => newest_needed(codes, &[arrived]),
        false => None,
    };
    let goes_on_by_itself = may_yet_go_in(codes, arrived, &unfit.reasons)?
        || unfit.reasons.iter().all(|holds| holds.ends_with_an_update);
    Ok(Placed::Held(Held {
        unfit,
        split_off,
        needs_rules,
        goes_on_by_itself,
    }))
}

fn by_the_vote(codes: &Codes<'_>, arrivals: Vec<Arrival>) -> Result<Placed, Error> {
    let each = arrivals.into_iter().map(|arrived| {
        let brings = composing::brings(codes, &arrived)?;
        Ok((arrived, brings))
    });
    Ok(Placed::ByTheVote(each.collect::<Result<_, Error>>()?))
}

fn hold(ctx: &ExecCtx, mut arrived: Arrival, held: Held) -> Result<(), Error> {
    let brings_more = along::take_up(ctx, &arrived, held.split_off)?;
    if brings_more {
        return judge_next_block(ctx, arrived.n);
    }
    ask_to_begin(ctx, held.needs_rules)?;
    let Unfit { reasons, over } = held.unfit;
    let goes_on_by_itself = held.goes_on_by_itself;
    let takes_no_choice = reasons.iter().all(|holds| holds.whom.is_some());
    let mut why = Vec::new();
    for holds in reasons {
        if let Some(whom) = holds.whom {
            HELD_FOR.insert(ctx, &(whom, arrived.n));
        }
        why.push(holds.why.to_string());
    }
    let review = State::Review {
        why: why.join(" "),
        over,
    };
    let stands = arrived.state == review;
    match (stands, goes_on_by_itself) {
        (true, false) if takes_no_choice => tell_as_it_stands(ctx, &mut arrived),
        (true, _) => Ok(()),
        (false, true) => moves_untold(ctx, &mut arrived, review),
        (false, false) => move_to(ctx, &mut arrived, review),
    }
}

/// Whether nobody has to be told yet of what holds a release of an automatic channel. That one may
/// bring more, and then this is judged again (`coming::settles`), or another release here brings each
/// thing this one lacks: people are asked for that other one, or told what keeps it out.
fn may_yet_go_in(codes: &Codes<'_>, arrived: &Arrival, reasons: &[Holds]) -> Result<bool, Error> {
    let ctx = codes.ctx;
    let lacks = reasons.iter().filter(|holds| !holds.ends_with_an_update);
    let lacks: Option<Vec<&String>> = lacks.map(|holds| holds.whom.as_ref()).collect();
    let Some(lacks) = lacks.filter(|_| is_automatic(ctx, arrived)) else {
        return Ok(false);
    };
    if coming::brings_more(ctx, arrived)? {
        return Ok(true);
    }
    let is_heard_of = |one: &Arrival| Ok(!coming::is_unheard_of(ctx, one)?);
    let brought = composing::brought_by(codes, is_heard_of)?;
    Ok(lacks.into_iter().all(|name| brought.contains(name)))
}

fn review(
    codes: &Codes<'_>,
    standing: Option<&UnderName>,
    what: &What,
    doubts: Vec<judge::Reason>,
) -> Result<Option<Unfit>, Error> {
    let Some(over) = code_under(codes.ctx, what, standing)? else {
        return Ok(None);
    };
    let mut reasons: Vec<Holds> = doubts.into_iter().map(Holds::from).collect();
    if let What::Program { code, .. } = what {
        let breaks = codes.breaks(over, code.blob);
        reasons.extend(breaks.into_iter().map(Holds::from));
        if let Some(why) = waits_for_rules(codes, what)? {
            let validators = codes.ctx.env().role(abi::role::VALIDATORS)?.clone();
            reasons.push(Holds {
                whom: Some(validators),
                why,
                ends_with_an_update: true,
            });
        }
    }
    if let What::Program { code, .. } | What::View { code, .. } = what {
        let runs_as = standing.and_then(|standing| standing.names.first());
        let runs_as = runs_as.map_or("", String::as_str);
        let met = met(codes, runs_as, (code.blob, over), &Beside::default())?.into_iter();
        reasons.extend(met.filter_map(|met| {
            Some(Holds {
                whom: met.callee,
                why: met.now?,
                ends_with_an_update: met.ends_with_an_update,
            })
        }));
    }
    Ok((!reasons.is_empty()).then_some(Unfit { reasons, over }))
}

/// The releases that bring `callee`, a program or a role nobody fills yet, and wait here for others:
/// held until release can Set them, or for the vote.
pub(crate) fn held_under(codes: &Codes<'_>, callee: &str) -> Result<Vec<Arrival>, Error> {
    let ctx = codes.ctx;
    let mut may_go = Vec::new();
    for arrived in newest_under(ctx, callee)? {
        let is_held =
            matches!(arrived.state, State::Review { .. }) && installs_itself(ctx, &arrived);
        let goes_in_itself = is_held && is_releases_to_set(codes, &arrived)?;
        if goes_in_itself || coming::is_waiting(ctx, &arrived)? {
            may_go.push(arrived);
        }
    }
    may_go.extend(coming::waits_to_fill(codes, callee)?);
    Ok(may_go)
}

/// How `code`, put in under `program` over the other, meets each other program it calls, one it does not
/// reach here left out, and what it lands after, beside what an update brings at the same time.
pub(crate) fn met(
    codes: &Codes<'_>,
    program: &str,
    (code, over): (crate::BlobId, crate::BlobId),
    brought: &Beside,
) -> Result<Vec<Met>, Error> {
    let ctx = codes.ctx;
    let unmet = |why| Met {
        callee: None,
        now: Some(why),
        ends_with_an_update: false,
        then: None,
    };
    let unchecked = |why| Ok(vec![unmet(judge::Reason::unchecked(why))]);
    let calls = codes.calls(code);
    let (calls, needs) = match (calls.as_ref(), codes.needs(code)) {
        (Ok(calls), Ok(needs)) => (calls, needs),
        (Err(why), _) => return unchecked(why.clone()),
        (_, Err(why)) => return unchecked(why),
    };
    let filled_by = |role: &str| ctx.env().roles.get(role).map(ToString::to_string);
    let callees: Vec<_> = calls
        .iter()
        .map(|call| (call, judge::callee(&call.callee, filled_by)))
        .collect();
    let needed: Vec<ProgramId> = needs
        .iter()
        .flat_map(|needs| needs.programs.clone())
        .collect();
    let called = callees
        .iter()
        .filter_map(|(_, callee)| callee.as_ref().ok());
    let names = needed.iter().chain(called).cloned().collect();
    let standing = named(ctx, names, Some(where_a_set_lands(ctx)))?;
    let (needed, called) = standing.split_at(needed.len());
    let lacks_one = needed.iter().any(|standing| standing.program.is_none());
    let mut called = called.iter();
    let mut found = along::met(codes, (code, over), brought)?;
    for (call, callee) in callees {
        let stops = call.stops(needs.as_ref(), lacks_one);
        let callee = match callee {
            Ok(callee) => callee,
            Err(why) => {
                found.extend(at_an_empty_role(
                    codes,
                    program,
                    call,
                    stops.then_some(why),
                    brought,
                ));
                continue;
            }
        };
        let standing = called.next();
        let runs = standing.and_then(|standing| standing.program.as_ref());
        let judged = stops | runs.is_some();
        let runs_as = standing.and_then(|standing| standing.names.first());
        let runs_as = runs_as.unwrap_or(&callee);
        if judged && runs_as != program {
            let meets = |code: Option<crate::BlobId>| codes.meets(call, &callee, code);
            let reason = |unmet: judge::Unmet| unmet.reason(runs_as);
            let now = meets(runs.map(|entry| entry.code));
            let then = brought.codes.get(runs_as).map(|code| meets(Some(*code)));
            found.push(Met {
                callee: Some(runs_as.clone()),
                ends_with_an_update: now.as_ref().is_some_and(judge::Unmet::ends_with_an_update),
                now: now.map(reason),
                then: then.map(|unmet| unmet.map(reason)),
            });
        }
    }
    Ok(found)
}

/// How new code of `program` meets a role nobody fills here, but for one it takes itself. `now` is why it
/// can't do without one that does, none where it can.
fn at_an_empty_role(
    codes: &Codes<'_>,
    program: &str,
    call: &Call,
    now: Option<judge::Reason>,
    brought: &Beside,
) -> Option<Met> {
    let Callee::Role(role) = &call.callee else {
        return None;
    };
    let filled_by = brought.seats.get(role);
    if filled_by.is_some_and(|filled_by| filled_by == program) {
        return None;
    }
    let then = filled_by.and_then(|program| {
        let code = brought.codes.get(program)?;
        let unmet = codes.meets(call, program, Some(*code));
        Some(unmet.map(|unmet| unmet.reason(program)))
    });
    let judged = now.is_some() || then.is_some();
    judged.then(|| Met {
        callee: Some(filled_by.unwrap_or(role).clone()),
        now,
        ends_with_an_update: false,
        then,
    })
}

/// The other programs whose changes still to land `change`, over the code `over`, has to land after.
pub(crate) fn comes_after(
    codes: &Codes<'_>,
    change: &Change,
    over: crate::BlobId,
) -> Result<BTreeSet<ProgramId>, Error> {
    let ctx = codes.ctx;
    let Some(code) = change.code() else {
        return Ok(BTreeSet::new());
    };
    let mut after: BTreeSet<ProgramId> =
        (along::scheduled_before(codes, (code, over))?.into_iter()).collect();
    let calls = codes.calls(code);
    let (Ok(calls), Ok(needs)) = (calls.as_ref(), codes.needs(code)) else {
        return Ok(after);
    };
    let filled_by = |role: &str| ctx.env().roles.get(role).map(ToString::to_string);
    let called = calls.iter().filter_map(|call| {
        let callee = judge::callee(&call.callee, filled_by).ok()?;
        Some((callee, (call.stops(needs.as_ref(), false), call)))
    });
    let called: Vec<_> = called.collect();
    let names = called.iter().map(|(callee, _)| callee.clone()).collect();
    let standing = named(ctx, names, None)?;
    let waiting = called.into_iter().zip(standing);
    let waiting = waiting.filter(|(_, standing)| !standing.waits.is_empty());
    for ((callee, (stops, call)), standing) in waiting {
        let runs = standing.program.as_ref();
        let code = runs.map(|entry| entry.code);
        let judged = stops | runs.is_some();
        let fits_only_later = judged && codes.meets(call, &callee, code).is_some();
        let runs_as = runs.map_or(callee, |entry| entry.program.clone());
        if fits_only_later && runs_as != change.program() {
            after.insert(runs_as);
        }
    }
    Ok(after)
}

fn set_of(
    codes: &Codes<'_>,
    standing: Option<&UnderName>,
    arrived: &Arrival,
) -> Result<Option<(Change, crate::BlobId)>, Error> {
    let Some((change, over)) = change_of(codes, standing, &arrived.released.what) else {
        return Ok(None);
    };
    let may = may_set(codes.ctx, arrived, change.program())?;
    Ok(may.then_some((change, over)))
}

/// The change that puts a release's code under what runs, and the code it goes over; none where it
/// changes more than code, which release itself never does.
fn change_of(
    codes: &Codes<'_>,
    standing: Option<&UnderName>,
    what: &What,
) -> Option<(Change, crate::BlobId)> {
    let gives_a_role = !takes_on(codes, what).is_empty();
    match gives_a_role {
        true => None,
        false => code_alone(standing, what),
    }
}

/// As [`change_of`], for the validators to vote on: the seats its code takes on are given with it. An
/// office is a person's to choose.
pub(crate) fn change_by_vote(
    codes: &Codes<'_>,
    standing: Option<&UnderName>,
    what: &What,
) -> Option<(Change, crate::BlobId)> {
    if !takes_seats_alone(codes, what) {
        return change_of(codes, standing, what);
    }
    let (Change::Set(entry), over) = code_alone(standing, what)? else {
        return None;
    };
    let roles = &codes.ctx.env().roles;
    let fills = roles.iter().filter(|(_, filled)| **filled == entry.program);
    let fills = fills.map(|(role, _)| role.to_owned());
    let roles = fills.chain(takes_on(codes, what)).collect();
    Some((Change::Publish { entry, roles }, over))
}

/// The change that adds a program nothing runs under the name of, with the roles its code takes on, and
/// that code. None for a view, which no program's code splits off.
pub(crate) fn new_here(codes: &Codes<'_>, what: &What) -> Option<(Change, crate::BlobId)> {
    let What::Program { name, code, .. } = what else {
        return None;
    };
    let entry = Entry {
        program: name.clone(),
        code: code.blob,
        params: Vec::new(),
    };
    let roles = takes_on(codes, what);
    let change = match roles.is_empty() {
        true => Change::Set(entry),
        false => Change::Publish { entry, roles },
    };
    Some((change, code.blob))
}

pub(crate) fn takes_seats_alone(codes: &Codes<'_>, what: &What) -> bool {
    let What::Program { code, .. } = what else {
        return false;
    };
    let takes = takes_on(codes, what);
    !takes.is_empty() && takes.iter().all(|role| codes.takes_a_seat(code.blob, role))
}

fn code_alone(standing: Option<&UnderName>, what: &What) -> Option<(Change, crate::BlobId)> {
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

pub(crate) fn takes_on(codes: &Codes<'_>, what: &What) -> Vec<String> {
    let What::Program { code, .. } = what else {
        return Vec::new();
    };
    let stated = codes.needs(code.blob).ok().flatten();
    let fills = stated.map(|stated| stated.fills).unwrap_or_default();
    let is_unfilled = |role: &String| codes.ctx.env().roles.get(role).is_none();
    fills.into_iter().filter(is_unfilled).collect()
}

fn may_set(ctx: &QueryCtx, arrived: &Arrival, name: &str) -> Result<bool, Error> {
    let own = own_account(ctx)?;
    Ok(is_automatic(ctx, arrived) && programs_role::may_set(ctx, name, own)?)
}

pub(crate) fn is_releases_to_set(codes: &Codes<'_>, arrived: &Arrival) -> Result<bool, Error> {
    let ctx = codes.ctx;
    let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
    Ok(set_of(codes, standing.as_ref(), arrived)?.is_some())
}

/// A Set of release's own: over which code, and after whose changes.
struct Setting {
    change: Change,
    over: crate::BlobId,
    after: Vec<ProgramId>,
}

fn setting(codes: &Codes<'_>, (change, over): (Change, crate::BlobId)) -> Result<Setting, Error> {
    let after = comes_after(codes, &change, over)?;
    Ok(Setting {
        change,
        over,
        after: after.into_iter().collect(),
    })
}

fn apply(ctx: &ExecCtx, mut arrived: Arrival, set: Setting) -> Result<(), Error> {
    TOLD_GO.remove(ctx, &arrived.n);
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let scheduled = scheduling(Step {
        change: set.change,
        expected: Some(set.over),
        after: set.after,
    });
    if arrived.state != State::Held {
        move_to(ctx, &mut arrived, State::Held)?;
    }
    let id = ctx.emit(programs, &scheduled, Wanted::Wanted);
    PENDING.put(ctx, &id.seq, &Pending::Set { arrival: arrived.n });
    Ok(())
}

/// The op that has programs make this one change as soon as it lands any, or refuse it.
fn scheduling(step: Step) -> programs_role::Op {
    programs_role::Op::Schedule {
        blocks: NOTICE,
        changes: vec![step],
    }
}

/// `together` in the order release Sets them in: none where there is nothing, where release may not Set
/// each of them, where programs does not land them all or none, or where it takes them in no order.
fn as_release_sets(
    codes: &Codes<'_>,
    together: &[(Arrival, Step)],
) -> Result<Option<Vec<(Arrival, Step)>>, Error> {
    let lands_them_as_one = programs_role::land_as_one(codes.ctx).unwrap_or(false);
    if together.is_empty() || !lands_them_as_one {
        return Ok(None);
    }
    for (arrived, _) in together {
        if !is_releases_to_set(codes, arrived)? {
            return Ok(None);
        }
    }
    Ok(composing::in_turn(codes, together))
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
        ctx.emit(programs.clone(), &scheduling(step), Wanted::None);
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
        Some(account) => programs_role::holder_lists(ctx, &release, account),
        None => Ok(false),
    }
}

pub(crate) fn go(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    if let Some(whose) = someone_elses_set(ctx, &arrived)? {
        return Err(wrong_state(whose));
    }
    may_answer(ctx, &arrived, "applies an arrived release")?;
    if arrived.state == State::Landed {
        return Unhindered(ctx).ending(Ending::Now);
    }
    GOING.ending(&Unhindered(ctx), &[n], None)?;
    if let State::Review { over, .. } = arrived.state {
        let codes = &Codes::of(ctx);
        if let Some(why) = waits_for_rules(codes, &arrived.released.what)? {
            return Err(wrong_state(format!(
                "no go puts in arrived release {n} yet. {why}"
            )));
        }
        let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
        let Some(set) = set_of(codes, standing.as_ref(), &arrived)? else {
            return waits_for_a_set(ctx, &mut arrived);
        };
        let set = setting(codes, set)?;
        return apply(ctx, arrived, Setting { over, ..set });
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
            "Set, with other params, since this release says its code needs them and its note says which,",
            code,
        ),
        What::Program { name, code, .. } => (name, "Set", code),
        What::View { name, code } => (name, "SetView", code),
        What::Core { .. } => {
            let why = coming::why_held(&arrived.state);
            return Ok(why.map(|why| {
                let stands = asked_for_by_nobody(why);
                format!("no go puts in arrived release {}. {stands}", arrived.n)
            }));
        }
        What::Web { .. } => return Ok(None),
    };
    let codes = &Codes::of(ctx);
    let is_ready = matches!(arrived.state, State::ReadyToSet | State::Review { .. });
    let is_someone_elses = is_ready && !is_releases_to_set(codes, arrived)?;
    if !is_someone_elses {
        return Ok(None);
    }
    let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
    let runs = code_under(ctx, &arrived.released.what, standing.as_ref())?;
    if let Some(with) = COMES_WITH.get(ctx, &arrived.n)?.filter(|_| runs.is_none()) {
        return Ok(Some(format!(
            "arrived release {} is fetched and ready, and no go adds an app: {name} is new here and comes in with the new version of {with}, which did its work itself, by one vote that release asks for. coming says how that stands",
            arrived.n
        )));
    }
    let gives = takes_on(codes, &arrived.released.what);
    if !gives.is_empty() {
        return Ok(Some(format!(
            "arrived release {} is fetched and ready, and no go gives a program a role: this code of {name} takes on {}, which only the validators' vote gives. Update {name} on the Software page, which asks for that vote",
            arrived.n,
            gives.join(" and ")
        )));
    }
    let Some(holder) = programs_role::holder_of(ctx, name)? else {
        return Ok(None);
    };
    let ask = match change_of(codes, standing.as_ref(), &arrived.released.what) {
        Some((change, over)) => ask_for_the_set(ctx, &holder, change, over)?,
        None => format!(
            "The rest and expected are as {name} runs now, which Program of programs answers, and only {holder} may send it"
        ),
    };
    Ok(Some(format!(
        "arrived release {} is fetched and ready, and a go puts in only what release itself may Set: {name} is for {holder} to change. That op is Schedule of programs, with blocks {NOTICE}: a {set} of {name} to code {}. {ask}",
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
    let set = scheduling(Step {
        change,
        expected: Some(over),
        after: Vec::new(),
    });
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
        State::ReadyToSet => is_releases_to_set(&Codes::of(ctx), arrived)?,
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
        State::Review { .. } if is_a_held_core(arrived) => WorkWent::Failed,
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
    let outcome = WorkEnd {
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
    move_to(ctx, &mut arrived, State::Withdrawn)?;
    let standing = standing_of(ctx, &arrived.released.what, where_a_set_lands(ctx))?;
    let names = standing.into_iter().flat_map(|standing| standing.names);
    judge_callers(ctx, names)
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
        State::Review { .. } if is_a_held_core(arrived) => None,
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
    moves(ctx, arrived, state, own_strength)
}

fn moves_untold(ctx: &ExecCtx, arrived: &mut Arrival, state: State) -> Result<(), Error> {
    moves(ctx, arrived, state, |_, _| None)
}

fn moves(
    ctx: &ExecCtx,
    arrived: &mut Arrival,
    state: State,
    strength: impl FnOnce(&Arrival, bool) -> Option<Strength>,
) -> Result<(), Error> {
    let follow = follow_of(ctx, arrived)?;
    let is_automatic = follow.as_ref().is_some_and(|follow| follow.auto);
    arrived.state = state;
    let strength = strength(arrived, is_automatic);
    if strength.is_some() {
        ends_its_notice(ctx, arrived)?;
    }
    arrived.revision += 1;
    ARRIVALS.put(ctx, &arrived.n, arrived);
    let ring = follow.and_then(|follow| follow.ring);
    let told = Telling {
        object: Object::new(OBJECT, arrived.n.to_string())?,
        recipient: ring,
        reads: reads(arrived).filter(|_| strength.is_some()),
        strength,
    };
    tell(ctx, told)?;
    over(ctx, arrived)?;
    coming::moved(ctx, arrived)
}

/// Tells of a release that stands as it did, since nobody may have been told: the role tells once of
/// what stands, however often it is reported.
fn tell_as_it_stands(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    let follow = follow_of(ctx, arrived)?;
    let is_automatic = follow.as_ref().is_some_and(|follow| follow.auto);
    arrived.revision += 1;
    ARRIVALS.put(ctx, &arrived.n, arrived);
    let told = Telling {
        object: Object::new(OBJECT, arrived.n.to_string())?,
        recipient: follow.and_then(|follow| follow.ring),
        reads: reads(arrived),
        strength: own_strength(arrived, is_automatic),
    };
    tell(ctx, told)
}

fn ends_its_notice(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    arrived.revision += 1;
    let told = Telling {
        object: Object::new(OBJECT, arrived.n.to_string())?,
        recipient: None,
        reads: None,
        strength: None,
    };
    tell(ctx, told)
}

struct Telling {
    object: Object,
    recipient: Option<AccountNumber>,
    reads: Option<(String, String)>,
    strength: Option<Strength>,
}

fn tell(ctx: &ExecCtx, told: Telling) -> Result<(), Error> {
    let Telling {
        object,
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
        actor: Actor::Program(ctx.env().program.clone()),
        relations,
    };
    if let Some((notifications, told)) = notifications_trait::reporting(ctx, vec![report]) {
        run_apart(ctx, notifications, told);
    }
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

pub(crate) fn words(ctx: &QueryCtx, change: &Told) -> Result<Option<Words>, Error> {
    let object = &change.source.object;
    let arrived = match (object.kind(), object.id().parse::<u64>()) {
        (OBJECT, Ok(n)) => ARRIVALS.get(ctx, &n)?,
        _ => None,
    };
    let Some(arrived) = arrived else {
        return Ok(None);
    };
    let app = app_of(&arrived.released.what);
    Ok(reads(&arrived).map(|(title, body)| Words {
        title,
        body,
        link: app.and_then(|app| ducklink::path(app, &[])),
        filed: app.map(|app| Filed {
            program: app.to_owned(),
            item: String::new(),
            title: String::new(),
            conversation: None,
        }),
        leave: None,
        waits: false,
    }))
}

fn app_of(what: &What) -> Option<&str> {
    match what {
        What::Program { name, .. } | What::View { name, .. } => Some(name),
        What::Core { .. } | What::Web { .. } => None,
    }
}

fn of_what(what: &What) -> String {
    match what {
        What::Program { name, .. } => name.clone(),
        What::View { name, .. } => format!("{name}'s view"),
        What::Core { .. } => "the workspace's core".to_owned(),
        What::Web { .. } => "the web app".to_owned(),
    }
}

/// How a core that may be older than what runs stands: nobody has anything to do about it.
fn asked_for_by_nobody(why: &str) -> String {
    format!(
        "No vote is asked for it, since it may be older than the core that runs here. {why} The Software page offers the newest one that this workspace's own computer knows of"
    )
}

fn is_a_held_core(arrived: &Arrival) -> bool {
    let is_core = matches!(arrived.released.what, What::Core { .. });
    is_core && coming::why_held(&arrived.state).is_some()
}

fn reads(arrived: &Arrival) -> Option<(String, String)> {
    let what = of_what(&arrived.released.what);
    let by_vote = is_the_votes(&arrived.released.what);
    let stands = match &arrived.state {
        State::Announced => "It waits for your go, and is fetched once you give it".to_owned(),
        State::Review { why, .. } if is_a_held_core(arrived) => asked_for_by_nobody(why),
        State::Review { why, .. } => format!("It waits for your review. {why}"),
        State::Scheduled { .. } => "It goes in by itself soon".to_owned(),
        State::Landed if by_vote => "The workspace approved it and took it up".to_owned(),
        State::Landed => "It runs now".to_owned(),
        State::SetRefused { why } => format!("It could not be applied: {why}"),
        State::NotLanded { why } => format!("It was scheduled and did not land: {why}"),
        State::ReadyToSet if by_vote => {
            "It is fetched and waits for the workspace's approval".to_owned()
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
    let listing = page.bounded(PAGE).listing(ctx, b"followable".to_vec())?;
    let after = (listing.after())
        .map(|bytes| <[u8; 8]>::try_from(bytes).map(LinkId::from_be_bytes))
        .transpose()
        .map_err(|_| invalid("a cursor of links is a link's number"))?;
    let role = crate::ROLE.to_owned();
    let limit = u32::try_from(listing.limit()).ok();
    let heard = crosspond_trait::links(ctx, Which::Heard { role }, after, limit)?;
    let mut takes_follows = Vec::with_capacity(heard.links.len());
    for link in heard.links {
        let speaks = protocol::common::<release_protocol::Op>(ctx, link)?.is_some();
        if speaks {
            takes_follows.push(link);
        }
    }
    Ok(listing.page(
        takes_follows,
        heard.next.map(|link| link.to_be_bytes().to_vec()),
    ))
}

pub(crate) fn follows(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Follow>, Error> {
    let page = FOLLOWS.range(ctx, &page.bounded(PAGE))?;
    page.try_map(|(_, follow)| standing(ctx, follow))
}

pub(crate) fn standing(ctx: &QueryCtx, follow: Follow) -> Result<Follow, Error> {
    let auto = AUTO.has(ctx, &(follow.link, follow.channel.clone()));
    let state = match crosspond_trait::is_open(ctx, follow.link)? {
        true => follow.state,
        false => Following::LinkClosed,
    };
    Ok(Follow {
        auto,
        state,
        ..follow
    })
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

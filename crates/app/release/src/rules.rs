//! Each op's rule: publishing and sending a channel's releases, following another network's
//! channels, and walking each arrived release to its end: installed by release where its channel is
//! automatic, else fetched and left for a person to install.
use ::program::requires;
use ::program::schema::{CALLS_SECTION, SECTION as SCHEMA_SECTION, judge};
use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted, invalid, is_name,
    not_found, unauthorized, unexpected_reply, wrong_state,
};
use crosspond_contract::{Carried, Carrying, Delivery, LinkId};
use notifications_contract::{
    Actor, Change as Told, Noted, Object, Reason, Report, Strength, Words, WordsAsk, for_the_seat,
};
use programs_contract::{Change, ChangeEnded, Entry, NOTICE, View, Why};
use protocol::Peer;
use release_protocol::{Answer, Arrival as Taken, Code, Params, Released, What};
use store::{PageRequest, PageResponse};
use valset_contract::web;

use crate::state::{
    ANSWERS, ARRIVALS, AUTO, CAUGHT_UP_TO, FOLLOWS, HEARD, HELD_FOR, LATEST, NEWEST, NEXT_ARRIVAL,
    NEXT_IN, NOTES, PENDING, PUBLISHED, Pending, SENT_TO, SOURCES, SUBSCRIBERS, TOLD_GO, WAITING,
    Waiting,
};
use crate::{
    Answered, Arrival, Fetch, Follow, Following, Newest, Note, OBJECT, Op, Published, Source,
    State, Took, UPDATES,
};

pub(crate) const PAGE: u64 = crosspond_contract::MAX_PAGE as u64;

fn channel_name(channel: &str) -> Result<(), Error> {
    if is_name(channel) {
        return Ok(());
    }
    Err(invalid(format!(
        "{channel:?} is no channel name: 1..=64 of [a-z0-9_-], since it names notices and keys"
    )))
}

fn release_holder(ctx: &QueryCtx, what: &str) -> Result<(), Error> {
    let release = ctx.env().program.clone();
    programs_contract::by_the_vote_or_the_holder_of(ctx, &release, what)
}

fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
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

fn crosspond(ctx: &QueryCtx) -> Result<::program::ProgramId, Error> {
    Ok(ctx.env().role(abi::role::CROSSPOND)?.clone())
}

fn open(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = crosspond(ctx)?;
    match ctx.query::<Query, Reply>(&crosspond, &Query::Link { link })? {
        Reply::Link(row) => Ok(row.is_some_and(|row| !row.closed)),
        other => Err(unexpected_reply(&crosspond, "Link", &other)),
    }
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

fn landed_told(arrival: u64) -> Vec<u8> {
    let unknown = ChangeEnded {
        height: 0,
        program: String::new(),
        unlanded: None,
    };
    let tail = abi::encode(&unknown).len();
    let whole = Op::SetEnded {
        arrival,
        ended: unknown,
    };
    told_prefix(&whole, tail)
}

fn book(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    book_at(ctx, ctx.env().height + 1, op)
}

fn book_at(ctx: &ExecCtx, height: u64, op: &Op) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let booked = scheduler_contract::Op::Schedule {
        height,
        target: ctx.env().program.clone(),
        payload: abi::encode(op),
    };
    ctx.emit(scheduler, &booked, Wanted::None);
    Ok(())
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

fn held_at_length(ctx: &QueryCtx, code: &Code) -> Result<(), Error> {
    let held = ctx
        .blob_stat(code.blob)
        .is_some_and(|header| header.len == code.len);
    if held {
        return Ok(());
    }
    Err(not_found(format!(
        "{:?} of {} bytes is not held here: publish only prebuilt code held at its length",
        code.blob, code.len
    )))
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
        what,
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
    for code in what.blobs() {
        held_at_length(ctx, &code)?;
    }
    let subject = what.subject();
    let replaced = NEWEST.get(ctx, &(channel.clone(), subject.clone()))?;
    if let Some(newest) = replaced {
        let carried = PUBLISHED
            .get(ctx, &(channel.clone(), newest))?
            .map(|published| blob_ids(&published.released.what));
        if carried == Some(blob_ids(&what)) {
            return Err(::program::already_exists(format!(
                "release {newest} of {channel} carries this {subject} already"
            )));
        }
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

fn supersede_published(ctx: &ExecCtx, channel: &str, n: u64) -> Result<(), Error> {
    let key = (channel.to_owned(), n);
    let Some(mut published) = PUBLISHED.get(ctx, &key)? else {
        return Ok(());
    };
    published.superseded = true;
    PUBLISHED.put(ctx, &key, &published);
    SENT_TO.remove(ctx, &key);
    ctx.blob_release_lines(published_line(channel, n));
    Ok(())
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
    let told = release_protocol::Op::Released(published.released.clone());
    let unread_there = protocol::untold::<release_protocol::Release>(ctx, link, &told)?;
    if let Some(unread) = unread_there {
        return keep_answer(ctx, link, &published.released, Err(unread.message));
    }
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
        port: <release_protocol::Release as protocol::Protocol>::ROLE.to_owned(),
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
        port: <release_protocol::Release as protocol::Protocol>::ROLE.to_owned(),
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
    let mut range = SUBSCRIBERS.prefix_of(&channel).limit(PAGE);
    if let Some(after) = after {
        range = range.after(SUBSCRIBERS.key(&(channel.clone(), after)));
    }
    let links = SUBSCRIBERS.scan(ctx, range)?;
    let account = own_account(ctx)?;
    for (_, link) in &links {
        match open(ctx, *link)? {
            true => offer_and_tell(ctx, *link, &published, account)?,
            false => unsubscribe(ctx, &channel, *link),
        }
    }
    let full = links.len() as u64 == PAGE;
    match links.last() {
        Some((_, last)) if full => {
            SENT_TO.put(ctx, &key, &Some(*last));
            book(ctx, &Op::Send { channel, n })
        }
        _ => {
            SENT_TO.remove(ctx, &key);
            Ok(())
        }
    }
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
            book(ctx, &Op::CatchUp { channel, link })
        }
        _ => {
            CAUGHT_UP_TO.remove(ctx, &key);
            Ok(())
        }
    }
}

fn from_their_release(peer: &Peer, what: &str) -> Result<(), Error> {
    let role = <release_protocol::Release as protocol::Protocol>::ROLE;
    if peer.via.as_deref() == Some(role) {
        return Ok(());
    }
    Err(unauthorized(format!(
        "link {} {what} only through the program filling {role} there, not by a plain Send from its account {}",
        peer.link, peer.account
    )))
}

pub(crate) fn followed(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
    from_their_release(peer, "follows a channel here")?;
    channel_name(&channel)?;
    let heard = protocol::heard::<release_protocol::Release>(ctx, peer.link)?;
    if protocol::chosen::<release_protocol::Release>(&heard).is_none() {
        return Err(Error::new(
            ::program::code::NOT_YET,
            format!(
                "this network has heard no version of the release protocol link {} speaks yet, so it could tell it nothing",
                peer.link
            ),
        ));
    }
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
    let Subscribing {
        link,
        channel,
        auto,
        ring,
    } = following;
    release_holder(ctx, "follows a channel")?;
    channel_name(&channel)?;
    let follow = Follow {
        link,
        channel: channel.clone(),
        auto,
        ring,
        state: Following::Asking,
    };
    keep_follow(ctx, &follow)?;
    tell_what_waits(ctx, link, &channel)?;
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
    keep_automatic(ctx, &key, follow.auto)?;
    FOLLOWS.put(ctx, &key, follow);
    Ok(())
}

fn keep_automatic(ctx: &ExecCtx, key: &(LinkId, String), auto: bool) -> Result<(), Error> {
    let turns_on = auto && !AUTO.has(ctx, key);
    if turns_on {
        by_the_vote_alone(ctx, key)?;
    }
    let had_one = has_an_automatic_channel(ctx)?;
    match auto {
        true => AUTO.insert(ctx, key),
        false => AUTO.remove(ctx, key),
    }
    let has_one = has_an_automatic_channel(ctx)?;
    if has_one == had_one {
        return Ok(());
    }
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asks_or_gives_it_back = programs_contract::Op::LetUpdate {
        account: own_account(ctx)?,
        may: has_one,
    };
    ctx.emit(programs, &asks_or_gives_it_back, Wanted::None);
    Ok(())
}

fn by_the_vote_alone(ctx: &QueryCtx, key: &(LinkId, String)) -> Result<(), Error> {
    ctx.env().authority().map_err(|_| {
        let (link, channel) = key;
        unauthorized(format!(
            "only the validators' vote turns {channel} over link {link} automatic: what it sends is then installed with nobody here looking"
        ))
    })
}

fn follow_at(ctx: &QueryCtx, key: &(LinkId, String)) -> Result<Option<Follow>, Error> {
    let follow = FOLLOWS.get(ctx, key)?;
    Ok(follow.map(|follow| Follow {
        auto: AUTO.has(ctx, key),
        ..follow
    }))
}

fn has_an_automatic_channel(ctx: &QueryCtx) -> Result<bool, Error> {
    let first = AUTO.scan(ctx, AUTO.prefix_of(&()).limit(1))?;
    Ok(!first.is_empty())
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
            keep_follow(ctx, &follow)
        }
        (_, Ok(other)) => refuse_follow(ctx, follow, format!("it answered {other:?} out of turn")),
        (_, Err(why)) => refuse_follow(ctx, follow, why),
    }
}

fn refuse_follow(ctx: &ExecCtx, mut follow: Follow, why: String) -> Result<(), Error> {
    follow.state = Following::Refused { why };
    keep_follow(ctx, &follow)
}

pub(crate) fn unfollow(ctx: &ExecCtx, link: LinkId, channel: String) -> Result<(), Error> {
    release_holder(ctx, "stops following a channel")?;
    let key = (link, channel.clone());
    if FOLLOWS.get(ctx, &key)?.is_none() {
        return Err(not_found(format!(
            "this network follows no {channel} over link {link}"
        )));
    }
    FOLLOWS.remove(ctx, &key);
    keep_automatic(ctx, &key, false)?;
    tell_what_waits(ctx, link, &channel)?;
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
    link: LinkId,
    channel: String,
    auto: bool,
    ring: Option<AccountNumber>,
) -> Result<(), Error> {
    release_holder(ctx, "sets how a followed channel applies")?;
    let key = (link, channel.clone());
    let Some(mut follow) = follow_at(ctx, &key)? else {
        return Err(not_found(format!(
            "this network follows no {channel} over link {link}"
        )));
    };
    follow.auto = auto;
    follow.ring = ring;
    keep_follow(ctx, &follow)?;
    tell_what_waits(ctx, link, &key.1)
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

fn names_of(ctx: &QueryCtx, name: &str) -> Result<Vec<::program::ProgramId>, Error> {
    use programs_contract::{Query, Reply};
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let renames = match ctx.query(&programs, &Query::Renames(ctx.env().height))? {
        Reply::Renames(renames) => renames,
        other => return Err(unexpected_reply(&programs, "Renames", &other)),
    };
    let moved = renames.iter().find(|(from, _)| from == name);
    let runs_as = moved.map_or(name, |(_, to)| to.as_str());
    let before = renames.iter().filter(|(_, to)| to == runs_as);
    let before = before.map(|(from, _)| from.as_str());
    let others = before.chain([runs_as]).filter(|other| *other != name);
    let names = [name].into_iter().chain(others);
    Ok(names.map(str::to_owned).collect())
}

struct Landing {
    programs: Vec<Entry>,
    views: Vec<View>,
}

impl Landing {
    fn at(ctx: &QueryCtx, at_height: u64) -> Result<Landing, Error> {
        use programs_contract::{Query, Reply};
        let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
        let entries = match ctx.query(&programs, &Query::ProgramsAt { at_height })? {
            Reply::Programs(entries) => entries,
            other => return Err(unexpected_reply(&programs, "ProgramsAt", &other)),
        };
        let views = match ctx.query(&programs, &Query::ViewsAt { at_height })? {
            Reply::Views(views) => views,
            other => return Err(unexpected_reply(&programs, "ViewsAt", &other)),
        };
        Ok(Landing {
            programs: entries,
            views,
        })
    }

    fn of_a_set(ctx: &QueryCtx) -> Result<Landing, Error> {
        Landing::at(ctx, ctx.env().height + NOTICE)
    }

    fn program(&self, name: &str) -> Option<&Entry> {
        self.programs.iter().find(|entry| entry.program == name)
    }

    fn view(&self, ctx: &QueryCtx, name: &str) -> Result<Option<&View>, Error> {
        let names = names_of(ctx, name)?;
        Ok(self.views.iter().find(|view| names.contains(&view.name)))
    }

    fn code(&self, ctx: &QueryCtx, what: &What) -> Result<Option<crate::BlobId>, Error> {
        Ok(match what {
            What::Program { name, .. } => {
                let name = runs_as(ctx, name)?;
                self.program(&name).map(|entry| entry.code)
            }
            What::View { name, .. } => self.view(ctx, name)?.map(|view| view.view),
            What::Web { .. } => served_web(ctx)?,
            What::Core { .. } => None,
        })
    }
}

fn runs_as(ctx: &QueryCtx, name: &str) -> Result<::program::ProgramId, Error> {
    use programs_contract::{Query, Reply};
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query::<Query, Reply>(&programs, &Query::Program(name.into()))? {
        Reply::Program { entry, .. } => {
            Ok(entry.map_or_else(|| name.into(), |entry| entry.program))
        }
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
}

fn served_web(ctx: &QueryCtx) -> Result<Option<crate::BlobId>, Error> {
    use valset_contract::{Query, Reply};
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    match ctx.query::<Query, Reply>(&valset, &Query::Web)? {
        Reply::Web(served) => Ok(served.map(|web| web.archive)),
        other => Err(unexpected_reply(&valset, "Web", &other)),
    }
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
    let runs = Landing::of_a_set(ctx)?.code(ctx, &released.what)?;
    let by_vote = matches!(released.what, What::Core { .. } | What::Web { .. });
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
    let runs_already = runs.is_some_and(|code| blobs == [code]);
    if runs_already {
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
    let waits_unfetched = by_vote && !is_automatic(ctx, &arrived);
    match waits_unfetched {
        true => move_to(ctx, &mut arrived, State::Announced)?,
        false => request_bytes(ctx, &mut arrived)?,
    }
    Ok(Taken::Announced)
}

fn arrival(ctx: &QueryCtx, n: u64) -> Result<Arrival, Error> {
    ARRIVALS
        .get(ctx, &n)?
        .ok_or_else(|| not_found(format!("no arrived release {n}")))
}

fn follow_of(ctx: &QueryCtx, arrived: &Arrival) -> Result<Option<Follow>, Error> {
    follow_at(ctx, &came_from(arrived))
}

fn came_from(arrived: &Arrival) -> (LinkId, String) {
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
            port: <release_protocol::Release as protocol::Protocol>::ROLE.to_owned(),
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
        (Pending::Set { arrival: n }, outcome) => set_ended(ctx, n, outcome),
    }
}

fn set_ended(ctx: &ExecCtx, n: u64, outcome: &Outcome) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    if arrived.state != State::Held {
        return Ok(());
    }
    match outcome {
        Outcome::Applied { output } => {
            let at = abi::decode(output).map_err(::program::kernel::error_from)?;
            set_stands(ctx, &mut arrived, State::Scheduled { at })?;
            judge_its_callers(ctx, &arrived)
        }
        Outcome::Rejected(refused) => {
            let why = refused.message.clone();
            set_stands(ctx, &mut arrived, State::SetRefused { why })
        }
    }
}

fn lands_at(ctx: &ExecCtx, arrived: &mut Arrival, at: u64) -> Result<(), Error> {
    let next = ctx.env().height + 1;
    book_at(ctx, at.max(next), &Op::Settle { arrival: arrived.n })?;
    set_stands(ctx, arrived, State::Scheduled { at })?;
    judge_its_callers(ctx, arrived)
}

fn judge_its_callers(ctx: &ExecCtx, arrived: &Arrival) -> Result<(), Error> {
    let What::Program { name, .. } = &arrived.released.what else {
        return Ok(());
    };
    let callee = runs_as(ctx, name)?;
    for held in HELD_FOR.scan(ctx, HELD_FOR.prefix_of(&callee).limit(PAGE))? {
        HELD_FOR.remove(ctx, &held);
        book(ctx, &Op::Settle { arrival: held.1 })?;
    }
    Ok(())
}

fn set_stands(ctx: &ExecCtx, arrived: &mut Arrival, state: State) -> Result<(), Error> {
    let subject = arrived.released.what.subject();
    let newest = LATEST.get(ctx, &subject)? == Some(arrived.n);
    if newest {
        return move_to(ctx, arrived, state);
    }
    ctx.blob_release_lines(arrival_line(arrived.n));
    let state = match state {
        State::SetRefused { .. } | State::NotLanded { .. } | State::ReadyToSet => State::Superseded,
        stands => stands,
    };
    move_to(ctx, arrived, state)
}

pub(crate) fn landed(ctx: &ExecCtx, n: u64, ended: ChangeEnded) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::PROGRAMS)?)?;
    let mut arrived = arrival(ctx, n)?;
    let waits_for_this = arrived.state == State::Scheduled { at: ended.height };
    if !waits_for_this {
        return Ok(());
    }
    let Some(why) = ended.unlanded else {
        set_stands(ctx, &mut arrived, State::Landed)?;
        return judge_its_callers(ctx, &arrived);
    };
    let why = reads_why(why, &ended.program);
    set_stands(ctx, &mut arrived, State::NotLanded { why })
}

fn reads_why(why: Why, program: &str) -> String {
    match why {
        Why::Refused(refusal) => refusal.sentence,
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
    let height = ctx.env().height;
    let runs = Landing::at(ctx, height)?.code(ctx, &arrived.released.what)?;
    let ours = blob_ids(&arrived.released.what);
    let runs_ours = runs.is_some_and(|code| ours == [code]);
    if runs_ours {
        set_stands(ctx, &mut arrived, State::Landed)?;
        return judge_its_callers(ctx, &arrived);
    }
    if let Some(at) = scheduled_at(ctx, &arrived.released.what)? {
        let is_told = arrived.state == State::Scheduled { at };
        if !is_told {
            return lands_at(ctx, &mut arrived, at);
        }
        let is_booked = ctx.sent_by(&ctx.env().program).is_ok();
        let waits_past_its_block = at <= height;
        return match is_booked & waits_past_its_block {
            true => book(ctx, &Op::Settle { arrival: n }),
            false => Ok(()),
        };
    }
    match arrived.state {
        State::Scheduled { at } if at > height => set_stands(ctx, &mut arrived, State::ReadyToSet),
        State::Scheduled { at } => {
            let why = why_not_landed(ctx, &arrived.released.what, at)?;
            set_stands(ctx, &mut arrived, State::NotLanded { why })
        }
        State::Review { .. } => judge_again(ctx, arrived),
        _ => Ok(()),
    }
}

fn scheduled_at(ctx: &QueryCtx, what: &What) -> Result<Option<u64>, Error> {
    use programs_contract::{Query, Reply};
    let names = names_it_sets(ctx, what)?;
    if names.is_empty() {
        return Ok(None);
    }
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let mut page = PageRequest::default();
    loop {
        let waiting = match ctx.query(&programs, &Query::Scheduled { page: page.clone() })? {
            Reply::Scheduled(waiting) => waiting,
            other => return Err(unexpected_reply(&programs, "Scheduled", &other)),
        };
        let mut waits = waiting.items.iter();
        let found = waits.find(|next| puts_it(&names, what, &next.change));
        if let Some(found) = found {
            return Ok(Some(found.height));
        }
        if waiting.next.is_none() {
            return Ok(None);
        }
        page.after = waiting.next;
    }
}

fn why_not_landed(ctx: &QueryCtx, what: &What, at: u64) -> Result<String, Error> {
    use programs_contract::{Query, Reply};
    let names = names_it_sets(ctx, what)?;
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let mut page = PageRequest::default();
    loop {
        let ended = match ctx.query(&programs, &Query::Unlanded { page: page.clone() })? {
            Reply::Unlanded(ended) => ended,
            other => return Err(unexpected_reply(&programs, "Unlanded", &other)),
        };
        let could_be_it = |row: &programs_contract::Unlanded| row.ended.height >= at;
        let goes_on = ended.items.last().is_some_and(could_be_it) & ended.next.is_some();
        let mut rows = ended.items.into_iter();
        let found = rows.find(|row| (row.height == at) & puts_it(&names, what, &row.change));
        if let Some(row) = found {
            return Ok(reads_why(row.why, &row.program));
        }
        if !goes_on {
            return Ok(format!("its name runs other code since block {at}"));
        }
        page.after = ended.next;
    }
}

fn names_it_sets(ctx: &QueryCtx, what: &What) -> Result<Vec<::program::ProgramId>, Error> {
    match what {
        What::Program { name, .. } | What::View { name, .. } => names_of(ctx, name),
        What::Core { .. } | What::Web { .. } => Ok(Vec::new()),
    }
}

fn puts_it(names: &[::program::ProgramId], what: &What, change: &Change) -> bool {
    let is_of_it = names.iter().any(|name| name == change.program());
    let ours = blob_ids(what);
    is_of_it && change.code().is_some_and(|code| ours == [code])
}

fn judge_again(ctx: &ExecCtx, arrived: Arrival) -> Result<(), Error> {
    match is_automatic(ctx, &arrived) {
        true => apply_unless_held(ctx, arrived),
        false => Ok(()),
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
            fetch.held = true;
            fetch.request = None;
            ctx.blob_hold_on(carried.blob, blob_line(arrival_line(n), &carried.blob))?;
            let all_held = arrived.fetches.iter().all(|fetch| fetch.held);
            if !all_held {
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
    keep_notes(ctx, &arrived.released);
    let told_go = TOLD_GO.has(ctx, &arrived.n);
    TOLD_GO.remove(ctx, &arrived.n);
    let is_told_and_may = told_go && is_releases_to_set(ctx, &arrived)?;
    let installs = is_told_and_may || is_automatic(ctx, &arrived);
    match installs {
        true => apply_unless_held(ctx, arrived),
        false => move_to(ctx, &mut arrived, State::ReadyToSet),
    }
}

/// Why a release is held for review, each reason with the callee it is about, and over what code.
struct Unfit {
    reasons: Vec<(Option<::program::ProgramId>, String)>,
    over: crate::BlobId,
}

fn apply_unless_held(ctx: &ExecCtx, mut arrived: Arrival) -> Result<(), Error> {
    let landing = Landing::of_a_set(ctx)?;
    let Some(Unfit { reasons, over }) = review(ctx, &landing, &arrived.released.what)? else {
        return apply(ctx, &landing, arrived, None);
    };
    let mut why = Vec::new();
    for (callee, reason) in reasons {
        if let Some(callee) = callee {
            HELD_FOR.insert(ctx, &(callee, arrived.n));
        }
        why.push(reason);
    }
    let review = State::Review {
        why: why.join("; "),
        over,
    };
    let is_told = arrived.state == review;
    match is_told {
        true => Ok(()),
        false => move_to(ctx, &mut arrived, review),
    }
}

fn review(ctx: &QueryCtx, landing: &Landing, what: &What) -> Result<Option<Unfit>, Error> {
    let What::Program { code, .. } = what else {
        return Ok(None);
    };
    let Some(over) = landing.code(ctx, what)? else {
        return Ok(None);
    };
    let live_interface = section(ctx, over, SCHEMA_SECTION);
    let released_interface = section(ctx, code.blob, SCHEMA_SECTION);
    let breaks = judge::breaks(live_interface, released_interface, "the released code");
    let mut reasons: Vec<_> = breaks.into_iter().map(|why| (None, why)).collect();
    reasons.extend(callees(ctx, landing, code.blob)?);
    Ok((!reasons.is_empty()).then_some(Unfit { reasons, over }))
}

fn callees(
    ctx: &QueryCtx,
    landing: &Landing,
    code: crate::BlobId,
) -> Result<Vec<(Option<::program::ProgramId>, String)>, Error> {
    let calls = match judge::calls(section(ctx, code, CALLS_SECTION), "the released code") {
        Ok(calls) => calls,
        Err(why) => return Ok(vec![(None, why)]),
    };
    let needs = match judge::needs(section(ctx, code, requires::SECTION), "the released code") {
        Ok(needs) => needs,
        Err(why) => return Ok(vec![(None, why)]),
    };
    let mut lacks_one = false;
    for need in needs.iter().flatten() {
        lacks_one |= landing.program(&runs_as(ctx, need)?).is_none();
    }
    let mut found = Vec::new();
    for (named, built_against) in &calls {
        let stops = judge::stops(named, needs.as_deref(), lacks_one);
        let filled_by = |role: &str| ctx.env().roles.get(role).map(ToString::to_string);
        let callee = match judge::callee(named, filled_by) {
            Ok(callee) => callee,
            Err(why) => {
                found.extend(stops.then_some((None, why)));
                continue;
            }
        };
        let runs = landing.program(&callee);
        let judged = stops | runs.is_some();
        if judged {
            let runs = runs.map(|entry| section(ctx, entry.code, SCHEMA_SECTION));
            let unmet = judge::meets(&callee, built_against, runs);
            found.extend(unmet.into_iter().map(|why| (Some(callee.clone()), why)));
        }
    }
    Ok(found)
}

fn section(ctx: &QueryCtx, code: crate::BlobId, name: &str) -> judge::Read {
    ::program::section::read(ctx, code, name).map_err(|error| error.message)
}

fn set_of(
    ctx: &QueryCtx,
    landing: &Landing,
    arrived: &Arrival,
) -> Result<Option<(Change, crate::BlobId)>, Error> {
    let set = match &arrived.released.what {
        What::Program {
            name,
            code,
            params: Params::Kept,
        } => {
            let name = runs_as(ctx, name)?;
            landing.program(&name).map(|runs| {
                let entry = Entry {
                    code: code.blob,
                    ..runs.clone()
                };
                (Change::Set(entry), runs.code)
            })
        }
        What::View { name, code } => landing.view(ctx, name)?.map(|lists| {
            let view = View {
                view: code.blob,
                ..lists.clone()
            };
            (Change::SetView(view), lists.view)
        }),
        _ => None,
    };
    let Some((change, over)) = set else {
        return Ok(None);
    };
    let may = may_set(ctx, arrived, change.program())?;
    Ok(may.then_some((change, over)))
}

fn may_set(ctx: &QueryCtx, arrived: &Arrival, name: &str) -> Result<bool, Error> {
    let own = own_account(ctx)?;
    let is_let_to = is_automatic(ctx, arrived) || programs_contract::holder_lists(ctx, name, own)?;
    Ok(is_let_to && programs_contract::may_set(ctx, name, own)?)
}

fn is_releases_to_set(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    let landing = Landing::of_a_set(ctx)?;
    Ok(set_of(ctx, &landing, arrived)?.is_some())
}

fn apply(
    ctx: &ExecCtx,
    landing: &Landing,
    mut arrived: Arrival,
    reviewed_over: Option<crate::BlobId>,
) -> Result<(), Error> {
    let Some((change, over)) = set_of(ctx, landing, &arrived)? else {
        return move_to(ctx, &mut arrived, State::ReadyToSet);
    };
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let scheduled = programs_contract::Op::ScheduleTold {
        blocks: NOTICE,
        change,
        expected: Some(reviewed_over.unwrap_or(over)),
        told: landed_told(arrived.n),
    };
    move_to(ctx, &mut arrived, State::Held)?;
    let id = ctx.emit(programs, &scheduled, Wanted::Wanted);
    PENDING.put(ctx, &id.seq, &Pending::Set { arrival: arrived.n });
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
    may_answer(ctx, &arrived, "applies an arrived release")?;
    if let State::Review { over, .. } = arrived.state {
        return apply(ctx, &Landing::of_a_set(ctx)?, arrived, Some(over));
    }
    if !waits_for_go(ctx, &arrived)? {
        return Err(wrong_state(format!(
            "arrived release {n} is {:?}: a go takes one announced, failed, withdrawn, held for review, whose Set was refused or did not land, or ready where release may Set its name itself",
            arrived.state
        )));
    }
    start(ctx, arrived)
}

fn start(ctx: &ExecCtx, mut arrived: Arrival) -> Result<(), Error> {
    TOLD_GO.insert(ctx, &arrived.n);
    let all_held = arrived.fetches.iter().all(|fetch| fetch.held);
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
        State::Requesting
        | State::Held
        | State::Scheduled { .. }
        | State::Landed
        | State::Superseded
        | State::Review { .. } => false,
    })
}

pub(crate) fn go_latest(ctx: &ExecCtx, after: Option<String>) -> Result<(), Error> {
    let mut range = LATEST.prefix_of(&()).limit(PAGE + 1);
    if let Some(after) = &after {
        range = range.after(LATEST.key(after));
    }
    let mut subjects = LATEST.scan(ctx, range)?;
    let more = subjects.len() as u64 > PAGE;
    subjects.truncate(PAGE as usize);
    for (_, n) in &subjects {
        let arrived = arrival(ctx, *n)?;
        if !waits_for_go(ctx, &arrived)? {
            continue;
        }
        let answers = may_answer(ctx, &arrived, "applies an arrived release").is_ok();
        if !answers {
            continue;
        }
        start(ctx, arrived)?;
    }
    let last = subjects.last().map(|(subject, _)| subject.clone());
    let next = last.filter(|_| more);
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}

pub(crate) fn withdraw(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    may_answer(ctx, &arrived, "withdraws an arrived release's fetch")?;
    if arrived.state != State::Requesting {
        return Err(wrong_state(format!(
            "arrived release {n} is {:?}: only one being fetched is withdrawn",
            arrived.state
        )));
    }
    end_fetches(ctx, &mut arrived)?;
    move_to(ctx, &mut arrived, State::Withdrawn)
}

fn puts_code_alone(what: &What) -> bool {
    matches!(
        what,
        What::View { .. }
            | What::Program {
                params: Params::Kept,
                ..
            }
    )
}

fn waits_with_the_rest(arrived: &Arrival) -> bool {
    arrived.state == State::ReadyToSet && puts_code_alone(&arrived.released.what)
}

fn own_strength(arrived: &Arrival, is_automatic: bool) -> Option<Strength> {
    match &arrived.state {
        State::ReadyToSet if waits_with_the_rest(arrived) => None,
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

fn move_to(ctx: &ExecCtx, arrived: &mut Arrival, state: State) -> Result<(), Error> {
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
    count_waiting(ctx, arrived)
}

fn count_waiting(ctx: &ExecCtx, arrived: &Arrival) -> Result<(), Error> {
    let key = came_from(arrived);
    let mut waiting = WAITING.get(ctx, &key)?.unwrap_or_default();
    let had_some = !waiting.arrivals.is_empty();
    let is_counted_otherwise = match waits_with_the_rest(arrived) {
        true => waiting.arrivals.insert(arrived.n),
        false => waiting.arrivals.remove(&arrived.n),
    };
    if !is_counted_otherwise {
        return Ok(());
    }
    let has_some = !waiting.arrivals.is_empty();
    WAITING.put(ctx, &key, &waiting);
    match has_some == had_some {
        true => Ok(()),
        false => tell_what_waits(ctx, key.0, &key.1),
    }
}

struct Telling {
    object: Object,
    revision: u64,
    recipient: Option<AccountNumber>,
    reads: Option<(String, String)>,
    strength: Option<Strength>,
}

fn tell(ctx: &ExecCtx, told: Telling) -> Result<(), Error> {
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
    let notifications = ctx.env().role(notifications_contract::ROLE)?.clone();
    let op = notifications_contract::Op::ReportWorded { report, ask };
    ctx.emit(notifications, &op, Wanted::None);
    Ok(())
}

fn tell_what_waits(ctx: &ExecCtx, link: LinkId, channel: &str) -> Result<(), Error> {
    let key = (link, channel.to_owned());
    let Some(mut waiting) = WAITING.get(ctx, &key)? else {
        return Ok(());
    };
    waiting.revision += 1;
    WAITING.put(ctx, &key, &waiting);
    let ring = FOLLOWS.get(ctx, &key)?.and_then(|follow| follow.ring);
    let told = Telling {
        object: Object::new(UPDATES, format!("{link}-{channel}"))?,
        revision: waiting.revision,
        recipient: ring,
        reads: waiting_reads(&waiting),
        strength: Some(Strength::Alert),
    };
    tell(ctx, told)
}

/// Release shows its arrivals nowhere itself, so its notices open nothing and are filed nowhere.
pub(crate) fn words(ctx: &QueryCtx, change: &Told) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    let said = match object.kind() {
        OBJECT => arrival_words(ctx, object.id())?,
        UPDATES => waiting_words(ctx, object.id())?,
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

fn waiting_words(ctx: &QueryCtx, id: &str) -> Result<Option<(String, String)>, Error> {
    let named = id.split_once('-').and_then(|(link, channel)| {
        let link = link.parse::<LinkId>().ok()?;
        Some((link, channel.to_owned()))
    });
    let Some(key) = named else {
        return Ok(None);
    };
    let waiting = WAITING.get(ctx, &key)?.unwrap_or_default();
    Ok(waiting_reads(&waiting))
}

fn waiting_reads(waiting: &Waiting) -> Option<(String, String)> {
    let (title, them) = match waiting.arrivals.len() {
        0 => return None,
        1 => ("1 app update waits for you".to_owned(), "it"),
        many => (format!("{many} app updates wait for you"), "them"),
    };
    Some((title, format!("Update all in Apps installs {them}")))
}

fn arrival_words(ctx: &QueryCtx, id: &str) -> Result<Option<(String, String)>, Error> {
    let Ok(n) = id.parse::<u64>() else {
        return Ok(None);
    };
    let arrived = ARRIVALS.get(ctx, &n)?;
    Ok(arrived.as_ref().and_then(reads))
}

fn reads(arrived: &Arrival) -> Option<(String, String)> {
    let what = match &arrived.released.what {
        What::Program { name, .. } => name.clone(),
        What::View { name, .. } => format!("{name}'s view"),
        What::Core { .. } => "the network's core".to_owned(),
        What::Web { .. } => "the web app".to_owned(),
    };
    let stands = match &arrived.state {
        State::Announced => "It waits for your go in Apps".to_owned(),
        State::Review { why, .. } => format!("It waits for your review in Apps: {why}"),
        State::Scheduled { at } => format!("It lands at block {at}"),
        State::Landed => "It runs now".to_owned(),
        State::SetRefused { why } => format!("It could not be applied: {why}"),
        State::NotLanded { why } => format!("It was scheduled and did not land: {why}"),
        State::ReadyToSet => "It waits for you in Apps".to_owned(),
        State::Failed { why } => format!("It could not be fetched, so try it again in Apps: {why}"),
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
    let mut ports = match ctx.query::<Query, Reply>(&crosspond, &Query::Ports)? {
        Reply::Ports(ports) => ports,
        other => return Err(unexpected_reply(&crosspond, "Ports", &other)),
    };
    let ported = ports.remove(crate::ROLE);
    let listing = page.bounded(PAGE).listing(ctx, b"followable".to_vec())?;
    let mut links = listing.reply(
        ported
            .into_iter()
            .flatten()
            .map(|link| (link.to_be_bytes().to_vec(), link)),
    );
    let mut takes_follows = Vec::with_capacity(links.items.len());
    for link in links.items {
        let heard = protocol::heard::<release_protocol::Release>(ctx, link)?;
        let speaks = protocol::chosen::<release_protocol::Release>(&heard).is_some();
        let takes_a_follow = speaks && open(ctx, link)?;
        if takes_a_follow {
            takes_follows.push(link);
        }
    }
    links.items = takes_follows;
    Ok(links)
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

pub(crate) fn notes(ctx: &QueryCtx, codes: Vec<crate::BlobId>) -> Result<Vec<Option<Note>>, Error> {
    if codes.len() as u64 > PAGE {
        return Err(invalid(format!(
            "ask for at most {PAGE} codes at once, not {}",
            codes.len()
        )));
    }
    codes
        .iter()
        .map(|code| NOTES.get(ctx, &abi::encode(code)))
        .collect()
}

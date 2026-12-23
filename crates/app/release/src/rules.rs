//! Each op's rule: publishing and sending a channel's releases, following another network's
//! channels, and walking each arrived release from Announced to its end.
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
    ANSWERS, ARRIVALS, CAUGHT_UP_TO, FOLLOWS, LATEST, NEWEST, NEXT_ARRIVAL, NEXT_IN, NOTES,
    PENDING, PUBLISHED, Pending, SENT_TO, SOURCES, SUBSCRIBERS, TOLD_GO,
};
use crate::{
    Answered, Arrival, Fetch, Follow, Following, Newest, Note, OBJECT, Op, Published, Source,
    State, Took,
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
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let booked = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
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
    FOLLOWS.put(ctx, &(link, channel.clone()), &follow);
    ask(
        ctx,
        link,
        &channel,
        release_protocol::Op::Follow {
            channel: channel.clone(),
        },
    )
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
    let Some(mut follow) = FOLLOWS.get(ctx, &key)? else {
        return Ok(());
    };
    let answer = match delivery.result {
        Ok(bytes) => abi::decode::<Answer>(&bytes).map_err(|refusal| refusal.sentence),
        Err(refusal) => Err(refusal.sentence),
    };
    match (&follow.state, answer) {
        (Following::Asking | Following::Following, Ok(Answer::Following)) => {
            follow.state = Following::Following;
            FOLLOWS.put(ctx, &key, &follow);
            Ok(())
        }
        (_, Ok(other)) => refuse_follow(ctx, follow, format!("it answered {other:?} out of turn")),
        (_, Err(why)) => refuse_follow(ctx, follow, why),
    }
}

fn refuse_follow(ctx: &ExecCtx, mut follow: Follow, why: String) -> Result<(), Error> {
    follow.state = Following::Refused { why };
    FOLLOWS.put(ctx, &(follow.link, follow.channel.clone()), &follow);
    Ok(())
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
    let Some(mut follow) = FOLLOWS.get(ctx, &key)? else {
        return Err(not_found(format!(
            "this network follows no {channel} over link {link}"
        )));
    };
    follow.auto = auto;
    follow.ring = ring;
    FOLLOWS.put(ctx, &key, &follow);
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
    let moved = SOURCES.get(ctx, &subject)? != Some((link, channel.clone()));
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
    SOURCES.put(ctx, &subject, &(link, channel));
    Ok(())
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

    fn view(&self, name: &str) -> Option<&View> {
        self.views.iter().find(|view| view.name == name)
    }

    fn code(&self, ctx: &QueryCtx, what: &What) -> Result<Option<crate::BlobId>, Error> {
        Ok(match what {
            What::Program { name, .. } => {
                let name = runs_as(ctx, name)?;
                self.program(&name).map(|entry| entry.code)
            }
            What::View { name, .. } => self.view(name).map(|view| view.view),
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

fn supersede_arrival(
    ctx: &ExecCtx,
    older: &mut Arrival,
    ring: Option<AccountNumber>,
) -> Result<(), Error> {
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
    move_to(ctx, older, State::Superseded, ring)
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
    let Some(follow) = FOLLOWS.get(ctx, &key)? else {
        return Err(unauthorized(format!(
            "this network follows no {} over link {}",
            released.channel, peer.link
        )));
    };
    let runs = Landing::of_a_set(ctx)?.code(ctx, &released.what)?;
    let by_vote = matches!(released.what, What::Core { .. } | What::Web { .. });
    if runs.is_none() && !by_vote {
        return Ok(Taken::NotRunning);
    }
    let subject = released.what.subject();
    let source = SOURCES.get(ctx, &subject)?;
    let followed_source = match &source {
        Some(source) => FOLLOWS.has(ctx, source) && open(ctx, source.0)?,
        None => false,
    };
    if !followed_source {
        set_source(ctx, subject.clone(), peer.link, released.channel.clone())?;
    } else if source != Some(key.clone()) {
        return Ok(Taken::NotSource);
    }
    let blobs = blob_ids(&released.what);
    let runs_already = runs.is_some_and(|code| blobs == [code]);
    if runs_already {
        return Ok(Taken::AlreadyHave);
    }
    if let Some(latest) = LATEST.get(ctx, &subject)? {
        let mut older = arrival(ctx, latest)?;
        let same_code = blob_ids(&older.released.what) == blobs;
        let taken_already = same_code && in_hand(&older.state);
        if taken_already {
            return Ok(Taken::AlreadyHave);
        }
        supersede_arrival(ctx, &mut older, follow.ring)?;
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
    if follow.auto {
        request_bytes(ctx, &mut arrived, follow.ring)?;
    } else {
        move_to(ctx, &mut arrived, State::Announced, follow.ring)?;
    }
    Ok(Taken::Announced)
}

fn arrival(ctx: &QueryCtx, n: u64) -> Result<Arrival, Error> {
    ARRIVALS
        .get(ctx, &n)?
        .ok_or_else(|| not_found(format!("no arrived release {n}")))
}

fn ring_of(ctx: &QueryCtx, arrived: &Arrival) -> Result<Option<Follow>, Error> {
    FOLLOWS.get(ctx, &(arrived.link, arrived.released.channel.clone()))
}

fn request_bytes(
    ctx: &ExecCtx,
    arrived: &mut Arrival,
    ring: Option<AccountNumber>,
) -> Result<(), Error> {
    let crosspond = crosspond(ctx)?;
    for fetch in arrived.fetches.iter_mut().filter(|fetch| !fetch.held) {
        fetch.request = None;
    }
    move_to(ctx, arrived, State::Requesting, ring)?;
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
            set_stands(ctx, &mut arrived, State::Scheduled { at })
        }
        Outcome::Rejected(refused) => {
            let why = refused.message.clone();
            set_stands(ctx, &mut arrived, State::SetRefused { why })
        }
    }
}

fn set_stands(ctx: &ExecCtx, arrived: &mut Arrival, state: State) -> Result<(), Error> {
    let ring = ring_of(ctx, arrived)?.and_then(|follow| follow.ring);
    let subject = arrived.released.what.subject();
    let newest = LATEST.get(ctx, &subject)? == Some(arrived.n);
    if newest {
        return move_to(ctx, arrived, state, ring);
    }
    ctx.blob_release_lines(arrival_line(arrived.n));
    let state = match state {
        State::SetRefused { .. } | State::NotLanded { .. } => State::Superseded,
        stands => stands,
    };
    move_to(ctx, arrived, state, ring)
}

pub(crate) fn landed(ctx: &ExecCtx, n: u64, ended: ChangeEnded) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::PROGRAMS)?)?;
    let mut arrived = arrival(ctx, n)?;
    let waits_for_this = arrived.state == State::Scheduled { at: ended.height };
    if !waits_for_this {
        return Ok(());
    }
    let state = match ended.unlanded {
        None => State::Landed,
        Some(Why::Refused(refusal)) => State::NotLanded {
            why: refusal.sentence,
        },
        Some(Why::Cancelled { by: Some(account) }) => State::NotLanded {
            why: format!("account {account} cancelled it before it landed"),
        },
        Some(Why::Cancelled { by: None }) => State::NotLanded {
            why: "the validators' vote cancelled it before it landed".into(),
        },
        Some(Why::Overruled) => State::NotLanded {
            why: format!("the validators' vote changed {} instead", ended.program),
        },
    };
    set_stands(ctx, &mut arrived, state)
}

pub(crate) fn settle(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let mut arrived = arrival(ctx, n)?;
    let height = ctx.env().height;
    let State::Scheduled { at } = arrived.state else {
        return Ok(());
    };
    if height < at {
        return Err(wrong_state(format!(
            "arrived release {n}'s Set lands at {at}, which is after {height}"
        )));
    }
    let runs = Landing::at(ctx, height)?.code(ctx, &arrived.released.what)?;
    let ours = blob_ids(&arrived.released.what);
    let state = match runs {
        Some(code) if ours == [code] => State::Landed,
        Some(code) => State::NotLanded {
            why: format!(
                "{code:?} runs under its name since block {at}: its Set was cancelled, or another change took its place"
            ),
        },
        None => State::NotLanded {
            why: format!("nothing runs under its name since block {at}"),
        },
    };
    set_stands(ctx, &mut arrived, state)
}

fn fail(ctx: &ExecCtx, mut arrived: Arrival, why: String) -> Result<(), Error> {
    if arrived.state != State::Requesting {
        return Ok(());
    }
    end_fetches(ctx, &mut arrived)?;
    let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
    move_to(ctx, &mut arrived, State::Failed { why }, ring)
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
    let follow = ring_of(ctx, &arrived)?;
    let ring = follow.as_ref().and_then(|follow| follow.ring);
    let auto = follow.as_ref().is_some_and(|follow| follow.auto);
    let told_go = TOLD_GO.has(ctx, &arrived.n);
    TOLD_GO.remove(ctx, &arrived.n);
    let landing = Landing::of_a_set(ctx)?;
    if let Some((why, over)) = review(ctx, &landing, &arrived.released.what)? {
        return move_to(ctx, &mut arrived, State::Review { why, over }, ring);
    }
    let applies = auto || told_go;
    if !applies {
        return move_to(ctx, &mut arrived, State::ReadyToSet, ring);
    }
    apply(ctx, &landing, arrived, ring, None)
}

fn review(
    ctx: &QueryCtx,
    landing: &Landing,
    what: &What,
) -> Result<Option<(String, crate::BlobId)>, Error> {
    let What::Program { code, .. } = what else {
        return Ok(None);
    };
    let Some(over) = landing.code(ctx, what)? else {
        return Ok(None);
    };
    let live_interface = section(ctx, over, SCHEMA_SECTION);
    let released_interface = section(ctx, code.blob, SCHEMA_SECTION);
    let mut found: Vec<String> =
        judge::breaks(live_interface, released_interface, "the released code")
            .into_iter()
            .collect();
    found.extend(callees(ctx, landing, code.blob)?);
    Ok(match found.is_empty() {
        true => None,
        false => Some((found.join("; "), over)),
    })
}

fn callees(ctx: &QueryCtx, landing: &Landing, code: crate::BlobId) -> Result<Vec<String>, Error> {
    let calls = match judge::calls(section(ctx, code, CALLS_SECTION), "the released code") {
        Ok(calls) => calls,
        Err(why) => return Ok(vec![why]),
    };
    let needs = match judge::needs(section(ctx, code, requires::SECTION), "the released code") {
        Ok(needs) => needs,
        Err(why) => return Ok(vec![why]),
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
                found.extend(stops.then_some(why));
                continue;
            }
        };
        let runs = landing.program(&callee);
        let judged = stops | runs.is_some();
        if judged {
            let runs = runs.map(|entry| section(ctx, entry.code, SCHEMA_SECTION));
            found.extend(judge::meets(&callee, built_against, runs));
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
    what: &What,
) -> Result<Option<(Change, crate::BlobId)>, Error> {
    let set = match what {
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
        What::View { name, code } => landing.view(name).map(|lists| {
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
    let listed = programs_contract::holder_lists(ctx, change.program(), own_account(ctx)?)?;
    Ok(listed.then_some((change, over)))
}

fn apply(
    ctx: &ExecCtx,
    landing: &Landing,
    mut arrived: Arrival,
    ring: Option<AccountNumber>,
    reviewed_over: Option<crate::BlobId>,
) -> Result<(), Error> {
    let Some((change, over)) = set_of(ctx, landing, &arrived.released.what)? else {
        return move_to(ctx, &mut arrived, State::ReadyToSet, ring);
    };
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let scheduled = programs_contract::Op::ScheduleTold {
        blocks: NOTICE,
        change,
        expected: Some(reviewed_over.unwrap_or(over)),
        told: landed_told(arrived.n),
    };
    move_to(ctx, &mut arrived, State::Held, ring)?;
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
    let ring = ring_of(ctx, arrived)?.and_then(|follow| follow.ring);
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
    let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
    if let State::Review { over, .. } = arrived.state {
        return apply(ctx, &Landing::of_a_set(ctx)?, arrived, ring, Some(over));
    }
    if !waits_for_go(ctx, &arrived)? {
        return Err(wrong_state(format!(
            "arrived release {n} is {:?}: a go takes one announced, failed, withdrawn, held for review, whose Set was refused or did not land, or ready under a name release may Set",
            arrived.state
        )));
    }
    start(ctx, arrived, ring)
}

fn start(ctx: &ExecCtx, mut arrived: Arrival, ring: Option<AccountNumber>) -> Result<(), Error> {
    TOLD_GO.insert(ctx, &arrived.n);
    let all_held = arrived.fetches.iter().all(|fetch| fetch.held);
    match all_held {
        true => held(ctx, arrived),
        false => request_bytes(ctx, &mut arrived, ring),
    }
}

fn waits_for_go(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    Ok(match &arrived.state {
        State::Announced
        | State::Failed { .. }
        | State::Withdrawn
        | State::SetRefused { .. }
        | State::NotLanded { .. } => true,
        State::ReadyToSet => {
            let landing = Landing::of_a_set(ctx)?;
            set_of(ctx, &landing, &arrived.released.what)?.is_some()
        }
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
        let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
        start(ctx, arrived, ring)?;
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
    let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
    move_to(ctx, &mut arrived, State::Withdrawn, ring)
}

fn strength(state: &State) -> Option<Strength> {
    match state {
        State::Announced
        | State::SetRefused { .. }
        | State::NotLanded { .. }
        | State::Failed { .. }
        | State::Review { .. }
        | State::ReadyToSet => Some(Strength::Alert),
        State::Scheduled { .. } | State::Landed => Some(Strength::Present),
        State::Requesting | State::Held | State::Withdrawn | State::Superseded => None,
    }
}

fn move_to(
    ctx: &ExecCtx,
    arrived: &mut Arrival,
    state: State,
    ring: Option<AccountNumber>,
) -> Result<(), Error> {
    arrived.state = state;
    arrived.revision += 1;
    ARRIVALS.put(ctx, &arrived.n, arrived);
    let relations = ring
        .zip(reads(arrived))
        .into_iter()
        .map(|(recipient, (title, body))| Noted {
            recipient,
            reason: Reason::Result,
            detail: format!("{title}. {body}").into_bytes(),
            strength: strength(&arrived.state),
        })
        .collect();
    let report = Report {
        object: Object::new(OBJECT, arrived.n.to_string())?,
        revision: arrived.revision,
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

/// Release shows its arrivals nowhere itself, so its notices open nothing and are filed nowhere.
pub(crate) fn words(ctx: &QueryCtx, change: &Told) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    let named = object.id().parse::<u64>().ok();
    let Some(n) = named.filter(|_| object.kind() == OBJECT) else {
        return Ok(None);
    };
    let arrived = ARRIVALS.get(ctx, &n)?;
    let reads = arrived.as_ref().and_then(reads);
    Ok(reads.map(|(title, body)| Words {
        title,
        body,
        link: None,
        filed: None,
        leave: None,
        waits: false,
    }))
}

fn reads(arrived: &Arrival) -> Option<(String, String)> {
    let what = match &arrived.released.what {
        What::Program { name, .. } => name.clone(),
        What::View { name, .. } => format!("{name}'s view"),
        What::Core { .. } => "the network's core".to_owned(),
        What::Web { .. } => "the web app".to_owned(),
    };
    let waits = match &arrived.state {
        State::Announced => "It waits for your go in Apps".to_owned(),
        State::Review { why, .. } => format!("It waits for your review in Apps: {why}"),
        State::ReadyToSet => "It is fetched, and yours to apply".to_owned(),
        State::Scheduled { at } => format!("It lands at block {at}"),
        State::Landed => "It runs now".to_owned(),
        State::SetRefused { why } => format!("It could not be applied: {why}"),
        State::NotLanded { why } => format!("It was scheduled and did not land: {why}"),
        State::Failed { why } => format!("It could not be fetched: {why}"),
        State::Requesting | State::Held | State::Withdrawn | State::Superseded => return None,
    };
    Some((format!("A new release of {what}"), waits))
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

pub(crate) fn follows(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Follow>, Error> {
    let mut page = FOLLOWS
        .range(ctx, &page.bounded(PAGE))?
        .map(|(_, follow)| follow);
    for follow in &mut page.items {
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

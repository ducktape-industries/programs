//! Each op's rule: publishing and sending a channel's releases, following another network's
//! channels, and walking each arrived release from Announced to its end.
use ::program::schema::{CALLS_SECTION, Callee, Calls, SECTION as SCHEMA_SECTION, diff};
use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted, invalid, is_name,
    not_found, unauthorized, unexpected_reply, wrong_state,
};
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use crosspond_contract::{Carried, Carrying, Delivery, LinkId};
use notifications_contract::{Actor, Noted, Object, Reason, Report, Strength};
use programs::{Change, Entry, NOTICE, View};
use protocol::Peer;
use release_protocol::{Answer, Arrival as Taken, Code, Params, Released, What, program_subject};
use store::{PageRequest, PageResponse};

use crate::state::{
    ARRIVALS, CAUGHT_UP_TO, FOLLOWS, LATEST, NEWEST, NEXT_ARRIVAL, NEXT_IN, NOTES, PENDING,
    PUBLISHED, Pending, SENT_TO, SOURCES, SUBSCRIBERS, TOLD_GO,
};
use crate::{
    Arrival, Fetch, Follow, Following, Newest, Note, OBJECT, Op, Published, Source, State,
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
    programs::by_the_vote_or_the_holder_of(ctx, &release, what)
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
            programs::by_the_vote_or_the_holder_of(ctx, name, &publishes)?;
            programs::held_code(ctx, code.blob)?;
        }
        What::Core { .. } => release_holder(ctx, &publishes)?,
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
    let told = release_protocol::Op::Released(published.released.clone());
    release_protocol::send(ctx, link, &told, account, None)?;
    Ok(())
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
        offer_and_tell(ctx, *link, &published, account)?;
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
    SUBSCRIBERS.remove(ctx, &(channel.clone(), peer.link));
    CAUGHT_UP_TO.remove(ctx, &(channel, peer.link));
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
        (Following::Asking, Ok(Answer::Following)) => {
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
    if FOLLOWS.get(ctx, &(link, channel.clone()))?.is_none() {
        return Err(not_found(format!(
            "this network follows no {channel} over link {link}"
        )));
    }
    set_source(ctx, subject, link, channel)
}

fn set_source(ctx: &ExecCtx, subject: String, link: LinkId, channel: String) -> Result<(), Error> {
    SOURCES.put(ctx, &subject, &(link, channel));
    Ok(())
}

fn live_program(ctx: &QueryCtx, name: &str) -> Result<Option<Entry>, Error> {
    use programs::{Query, Reply};
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query::<Query, Reply>(&programs, &Query::Program(name.into()))? {
        Reply::Program { entry, .. } => Ok(entry),
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
}

fn live_view(ctx: &QueryCtx, name: &str) -> Result<Option<View>, Error> {
    use programs::{Query, Reply};
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = Query::ViewsAt {
        at_height: ctx.env().height,
    };
    match ctx.query::<Query, Reply>(&programs, &asked)? {
        Reply::Views(views) => Ok(views.into_iter().find(|view| view.name == name)),
        other => Err(unexpected_reply(&programs, "ViewsAt", &other)),
    }
}

enum Live {
    NotRunning,
    Runs(Option<crate::BlobId>),
}

fn live(ctx: &QueryCtx, what: &What) -> Result<Live, Error> {
    match what {
        What::Program { name, .. } => Ok(match live_program(ctx, name)? {
            Some(entry) => Live::Runs(Some(entry.code)),
            None => Live::NotRunning,
        }),
        What::View { name, .. } => Ok(match live_view(ctx, name)? {
            Some(view) => Live::Runs(Some(view.view)),
            None => Live::NotRunning,
        }),
        What::Core { .. } => Ok(Live::Runs(None)),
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
    let ended = matches!(older.state, State::Scheduled { .. } | State::Superseded);
    if ended {
        return Ok(());
    }
    end_fetches(ctx, older)?;
    move_to(ctx, older, State::Superseded, ring)
}

fn fetching(state: &State) -> bool {
    !matches!(
        state,
        State::Failed { .. } | State::Withdrawn | State::Superseded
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
    let live = match live(ctx, &released.what)? {
        Live::NotRunning => return Ok(Taken::NotRunning),
        Live::Runs(code) => code,
    };
    let subject = released.what.subject();
    let source = SOURCES.get(ctx, &subject)?;
    let followed_source = match &source {
        Some(source) => FOLLOWS.has(ctx, source),
        None => false,
    };
    if !followed_source {
        set_source(ctx, subject.clone(), peer.link, released.channel.clone())?;
    } else if source != Some(key.clone()) {
        return Ok(Taken::NotSource);
    }
    let blobs = blob_ids(&released.what);
    let live_already = live.is_some_and(|code| blobs == [code]);
    if live_already {
        return Ok(Taken::AlreadyHave);
    }
    if let Some(latest) = LATEST.get(ctx, &subject)? {
        let mut older = arrival(ctx, latest)?;
        let same_code = blob_ids(&older.released.what) == blobs;
        let taken_already = same_code && fetching(&older.state);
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
    move_to(ctx, arrived, State::Requesting, ring)
}

fn end_fetches(ctx: &ExecCtx, arrived: &mut Arrival) -> Result<(), Error> {
    let crosspond = crosspond(ctx)?;
    for fetch in arrived.fetches.iter_mut().filter(|fetch| !fetch.held) {
        if let Some(request) = fetch.request.take() {
            ctx.emit(
                crosspond.clone(),
                &crosspond_contract::Op::Cancel { request },
                Wanted::None,
            );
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
                ctx.emit(
                    crosspond(ctx)?,
                    &crosspond_contract::Op::Cancel { request },
                    Wanted::None,
                );
                return Ok(());
            }
            fetch.request = Some(request);
            ARRIVALS.put(ctx, &n, &arrived);
            Ok(())
        }
        (Pending::Request { arrival: n, .. }, Outcome::Rejected(refused)) => fail(
            ctx,
            n,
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
    let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
    let state = match outcome {
        Outcome::Applied { .. } => State::Scheduled {
            at: ctx.env().height + NOTICE,
        },
        Outcome::Rejected(refused) => State::SetRefused {
            why: refused.message.clone(),
        },
    };
    move_to(ctx, &mut arrived, state, ring)?;
    let subject = arrived.released.what.subject();
    if LATEST.get(ctx, &subject)? != Some(n) {
        ctx.blob_release_lines(arrival_line(n));
    }
    Ok(())
}

fn fail(ctx: &ExecCtx, n: u64, why: String) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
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
    match carried.state {
        Carrying::Received => {
            let Some(fetch) = arrived
                .fetches
                .iter_mut()
                .find(|fetch| fetch.code.blob == carried.blob)
            else {
                return Ok(());
            };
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
        Carrying::Failed { why } => fail(ctx, n, why),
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
    if let Some((why, over)) = review(ctx, &arrived.released.what)? {
        return move_to(ctx, &mut arrived, State::Review { why, over }, ring);
    }
    let applies = auto || told_go;
    if !applies {
        return move_to(ctx, &mut arrived, State::ReadyToSet, ring);
    }
    apply(ctx, arrived, ring, None)
}

fn review(ctx: &QueryCtx, what: &What) -> Result<Option<(String, crate::BlobId)>, Error> {
    let What::Program { name, code, .. } = what else {
        return Ok(None);
    };
    let Some(live) = live_program(ctx, name)? else {
        return Ok(None);
    };
    let mut found: Vec<String> = breaks(ctx, live.code, code.blob).into_iter().collect();
    found.extend(callees(ctx, code.blob)?);
    Ok(match found.is_empty() {
        true => None,
        false => Some((found.join("; "), live.code)),
    })
}

fn breaks(ctx: &QueryCtx, live: crate::BlobId, code: crate::BlobId) -> Option<String> {
    let compared = interface(ctx, live, "the live code").and_then(|was| {
        let is = interface(ctx, code, "the released code")?;
        diff::differences(&was, &is)
            .map_err(|why| format!("the two interfaces could not be compared: {why}"))
    });
    let found = match compared {
        Ok(found) => found,
        Err(why) => return Some(why),
    };
    let breaking: Vec<String> = found
        .iter()
        .filter(|difference| difference.change == diff::Change::Breaking)
        .map(ToString::to_string)
        .collect();
    match breaking.is_empty() {
        true => None,
        false => Some(format!(
            "its code reads the live code's old bytes otherwise: {}",
            breaking.join("; ")
        )),
    }
}

fn callees(ctx: &QueryCtx, code: crate::BlobId) -> Result<Vec<String>, Error> {
    let section = match ::program::section::read(ctx, code, CALLS_SECTION) {
        Ok(Some(section)) => section,
        Ok(None) => {
            return Ok(vec![format!(
                "the released code carries no {CALLS_SECTION} section, so what it calls is unknown"
            )]);
        }
        Err(error) => {
            return Ok(vec![format!(
                "the released code could not be read: {}",
                error.message
            )]);
        }
    };
    let Ok(calls) = abi::decode::<Calls>(&section) else {
        return Ok(vec![format!(
            "its {CALLS_SECTION} section names no programs and interfaces"
        )]);
    };
    let mut found = Vec::new();
    for (callee, view) in &calls {
        found.extend(meets(ctx, callee, view)?);
    }
    Ok(found)
}

fn meets(ctx: &QueryCtx, callee: &Callee, view: &[u8]) -> Result<Option<String>, Error> {
    let callee = match callee {
        Callee::Program(name) => name.clone(),
        Callee::Role(role) => match ctx.env().roles.get(role) {
            Some(program) => program.to_string(),
            None => {
                return Ok(Some(format!(
                    "it calls the role {role}, which no program fills here"
                )));
            }
        },
    };
    let callee = callee.as_str();
    let Some(runs) = runs_when_it_lands(ctx, callee)? else {
        return Ok(Some(format!("it calls {callee}, which does not run here")));
    };
    let Ok(view) = BorshSchemaContainer::try_from_slice(view) else {
        return Ok(Some(format!(
            "the interface of {callee} it was built against is no interface"
        )));
    };
    let met = interface(ctx, runs, &format!("the code {callee} runs")).and_then(|runs| {
        diff::called(&view, &runs)
            .map_err(|why| format!("{callee}'s interface could not be compared: {why}"))
    });
    let met = match met {
        Ok(met) => met,
        Err(why) => return Ok(Some(why)),
    };
    let met: Vec<String> = met.iter().map(ToString::to_string).collect();
    Ok(match met.is_empty() {
        true => None,
        false => Some(format!(
            "it calls {callee}, which runs here otherwise than it was built against: {}",
            met.join("; ")
        )),
    })
}

fn runs_when_it_lands(ctx: &QueryCtx, callee: &str) -> Result<Option<crate::BlobId>, Error> {
    if let Some(n) = LATEST.get(ctx, &program_subject(callee))? {
        let arrived = arrival(ctx, n)?;
        let landing = matches!(arrived.state, State::Held | State::Scheduled { .. });
        let code = match &arrived.released.what {
            What::Program { code, .. } => Some(code.blob),
            _ => None,
        };
        if let (true, Some(code)) = (landing, code) {
            return Ok(Some(code));
        }
    }
    Ok(live_program(ctx, callee)?.map(|live| live.code))
}

fn interface(
    ctx: &QueryCtx,
    code: crate::BlobId,
    whose: &str,
) -> Result<BorshSchemaContainer, String> {
    let section = ::program::section::read(ctx, code, SCHEMA_SECTION)
        .map_err(|error| format!("{whose} could not be read: {}", error.message))?;
    let section = section.ok_or_else(|| format!("{whose} carries no {SCHEMA_SECTION} section"))?;
    BorshSchemaContainer::try_from_slice(&section)
        .map_err(|_| format!("{whose}'s {SCHEMA_SECTION} section is no interface"))
}

fn apply(
    ctx: &ExecCtx,
    mut arrived: Arrival,
    ring: Option<AccountNumber>,
    over: Option<crate::BlobId>,
) -> Result<(), Error> {
    let change = match &arrived.released.what {
        What::Program {
            name,
            code,
            params: Params::Kept,
        } => live_program(ctx, name)?.map(|live| {
            let entry = Entry {
                program: live.program,
                code: code.blob,
                params: live.params,
            };
            (Change::Set(entry), live.code)
        }),
        What::View { name, code } => live_view(ctx, name)?.map(|live| {
            let view = View {
                name: live.name,
                view: code.blob,
            };
            (Change::SetView(view), live.view)
        }),
        _ => None,
    };
    let Some((change, expected)) = change else {
        return move_to(ctx, &mut arrived, State::ReadyToSet, ring);
    };
    let listed = programs::holder_lists(ctx, change.program(), own_account(ctx)?)?;
    if !listed {
        return move_to(ctx, &mut arrived, State::ReadyToSet, ring);
    }
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let scheduled = programs::Op::ScheduleOverIn {
        blocks: NOTICE,
        change,
        expected: Some(over.unwrap_or(expected)),
    };
    let id = ctx.emit(programs, &scheduled, Wanted::Wanted);
    PENDING.put(ctx, &id.seq, &Pending::Set { arrival: arrived.n });
    move_to(ctx, &mut arrived, State::Held, ring)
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
        Some(account) => programs::holder_lists(ctx, &release, account),
        None => Ok(false),
    }
}

pub(crate) fn go(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let mut arrived = arrival(ctx, n)?;
    may_answer(ctx, &arrived, "applies an arrived release")?;
    let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
    if let State::Review { over, .. } = arrived.state {
        return apply(ctx, arrived, ring, Some(over));
    }
    if !waits_for_go(&arrived.state) {
        return Err(wrong_state(format!(
            "arrived release {n} is {:?}: only one announced, failed, withdrawn or held for review is applied",
            arrived.state
        )));
    }
    TOLD_GO.insert(ctx, &n);
    request_bytes(ctx, &mut arrived, ring)
}

fn waits_for_go(state: &State) -> bool {
    matches!(
        state,
        State::Announced | State::Failed { .. } | State::Withdrawn
    )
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
        let mut arrived = arrival(ctx, *n)?;
        if !waits_for_go(&arrived.state) {
            continue;
        }
        let answers = may_answer(ctx, &arrived, "applies an arrived release").is_ok();
        if !answers {
            continue;
        }
        let ring = ring_of(ctx, &arrived)?.and_then(|follow| follow.ring);
        TOLD_GO.insert(ctx, n);
        request_bytes(ctx, &mut arrived, ring)?;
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
        | State::Failed { .. }
        | State::Review { .. } => Some(Strength::Ring),
        State::ReadyToSet => Some(Strength::Alert),
        State::Scheduled { .. } => Some(Strength::Present),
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
    let strength = strength(&arrived.state);
    let told = ring.filter(|_| strength.is_some());
    let relations = told
        .into_iter()
        .map(|recipient| Noted {
            recipient,
            reason: Reason::Result,
            detail: format!("{} {:?}", arrived.released.what.subject(), arrived.state).into_bytes(),
            strength,
        })
        .collect();
    let report = Report {
        object: Object {
            kind: OBJECT.to_owned(),
            id: arrived.n.to_string(),
        },
        revision: arrived.revision,
        actor: Actor::Program(ctx.env().program.clone()),
        relations,
        transfers: Vec::new(),
    };
    let notifications = ctx.env().role(notifications_contract::ROLE)?.clone();
    ctx.emit(
        notifications,
        &notifications_contract::Op::Report(report),
        Wanted::None,
    );
    Ok(())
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
    Ok(FOLLOWS
        .range(ctx, &page.bounded(PAGE))?
        .map(|(_, follow)| follow))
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
        let waits_for_go = waits_for_go(&arrival.state);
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

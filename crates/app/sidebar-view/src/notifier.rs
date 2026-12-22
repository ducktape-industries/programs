//! The one notification stream: for each reader, its notices in the notifications record whose
//! strength tells the person, each handed to the host as `notify.change`, new only as it is made or
//! where, caught up on, it still stands and no device received it; worded as its place's Label.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::Resource;
use huddle_contract::told::{KNOCK, LET_IN, RING};
use notifications_contract::{Change, Kind, Notice, PageRequest, PageResponse, Reason};
use view::methods::{NoticeOfChange, Notification, NotifyChange, RecipientList, refusal};
use view::prelude::*;
use view::{Notifier, store};

use crate::model::{tells, told_the_person};

#[cfg(test)]
mod tests;

pub(crate) fn since_key(account: u64) -> String {
    format!("stream/{account}")
}

fn swept_key(account: u64) -> String {
    format!("stream/{account}/addressed")
}

fn sweep_at_key(account: u64) -> String {
    format!("stream/{account}/addressed-at")
}

/// Sidebar's notifier: one reader per account it tells (the session's, or each `recipient.list` names).
#[derive(Default)]
pub struct SidebarNotices {
    session: Option<u64>,
    recipients: Option<Vec<u64>>,
    readers: BTreeMap<u64, Reader>,
}

/// One reader's place in its notices: the page past it standing on the node, those heard and not
/// handed to the host yet, and the one piece of work out for it.
#[derive(Default)]
struct Reader {
    since: Option<u64>,
    asked: Option<Task<()>>,
    waiting: BTreeMap<u64, Waiting>,
    sweep: Sweep,
    out: Option<(Out, Task<()>)>,
}

/// A notice heard, and whether it was heard in the block that made it: one heard later was made
/// while this device was away.
#[derive(Clone, PartialEq)]
struct Waiting {
    told: Notice,
    followed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Out {
    Starting,
    Wording,
    Sweeping,
    /// Refused: it goes on once what was refused is answered, or gives way to what is heard next.
    Held,
}

/// The once-per-device walk of the relations that stood before they were addressed.
#[derive(Clone, Default, PartialEq)]
enum Sweep {
    At(Option<Vec<u8>>),
    #[default]
    Done,
}

/// Where a reader starts: the place its store keeps, or, on a device that never read, past what
/// stands now, handed over as read.
#[derive(Clone, PartialEq)]
struct Start {
    since: u64,
    first: Option<Vec<NoticeOfChange>>,
    sweep: Sweep,
}

/// The notices heard, worded for the host, oldest first, and the newest change they reach.
#[derive(Clone, PartialEq)]
struct Worded {
    through: u64,
    notices: Vec<NoticeOfChange>,
}

impl Notifier for SidebarNotices {
    const NAME: &'static str = "Sidebar";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Recipient,
        Capability::Chain,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refused) => log_refused(cx, "the session", &refused),
        })
        .detach();
        cx.follow::<RecipientList>((), |notices, recipients, cx| match recipients {
            Ok(recipients) => notices.recipients_changed(recipients, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the recipients", &refused),
        })
        .detach();
        Self::default()
    }
}

impl SidebarNotices {
    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let dropped_link = (session.account == self.session) & !session.connected;
        if dropped_link {
            return;
        }
        self.session = session.account.filter(|_| session.connected);
        self.seat_readers(cx);
    }

    fn recipients_changed(&mut self, recipients: Vec<Session>, cx: &mut Context<Self>) {
        if self.recipients.is_none() {
            self.readers.clear();
        }
        let accounts = recipients.iter().filter_map(|recipient| recipient.account);
        self.recipients = Some(accounts.collect());
        self.seat_readers(cx);
    }

    fn seat_readers(&mut self, cx: &mut Context<Self>) {
        let accounts: BTreeSet<u64> = match &self.recipients {
            Some(recipients) => recipients.iter().copied().collect(),
            None => self.session.into_iter().collect(),
        };
        self.readers.retain(|account, _| accounts.contains(account));
        for account in accounts {
            let placed = (self.readers.get(&account)).is_some_and(|reader| reader.since.is_some());
            if !placed {
                self.start(account, cx);
            }
        }
    }

    fn addressed(&self, account: u64) -> Addressed {
        Addressed {
            account,
            away: self.recipients.is_some(),
        }
    }

    fn start(&mut self, account: u64, cx: &mut Context<Self>) {
        let to = self.addressed(account);
        let starting = cx.keep(
            move |_, reading| started(to.host(reading.host()), account),
            move |notices, start, cx| notices.placed(account, start, cx),
        );
        let reader = Reader {
            out: Some((Out::Starting, starting)),
            ..Reader::default()
        };
        self.readers.insert(account, reader);
    }

    fn placed(&mut self, account: u64, start: Result<Start, Error>, cx: &mut Context<Self>) {
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        let start = match start {
            Ok(start) => start,
            Err(refused) => return log_refused(cx, "where the reader is", &refused),
        };
        reader.out = None;
        reader.since = Some(start.since);
        reader.sweep = start.sweep;
        if let Some(first) = start.first {
            self.hand(account, start.since, first, cx);
        }
        self.ask(account, start.since, cx);
    }

    fn ask(&mut self, account: u64, after: u64, cx: &mut Context<Self>) {
        let to = self.addressed(account);
        let asked = cx.keep(
            move |_, reading| {
                to.host(reading.host())
                    .query(notifications_contract::ask::Notices {
                        recipient: account,
                        after,
                        page: PageRequest::default(),
                    })
            },
            move |notices, page, cx| notices.heard(account, page, cx),
        );
        if let Some(reader) = self.readers.get_mut(&account) {
            reader.asked = Some(asked);
        }
    }

    fn heard(
        &mut self,
        account: u64,
        page: Result<PageResponse<Notice>, Error>,
        cx: &mut Context<Self>,
    ) {
        let page = match page {
            Ok(page) => page,
            Err(refused) => return log_refused(cx, "the reader's notices", &refused),
        };
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        let last = page.items.last().map(|told| told.change.seq);
        let since = reader.since.unwrap_or(0);
        for told in page.items {
            let seq = told.change.seq;
            let followed = told.change.height == page.height;
            if seq > since {
                let waiting = Waiting { told, followed };
                reader.waiting.entry(seq).or_insert(waiting);
            }
        }
        if let Some(after) = last.filter(|_| page.next.is_some()) {
            self.ask(account, after, cx);
        }
        self.read(account, cx);
    }

    fn read(&mut self, account: u64, cx: &mut Context<Self>) {
        let to = self.addressed(account);
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        let out = reader.out.as_ref().map(|(out, _)| *out);
        let heard = !reader.waiting.is_empty();
        let busy = match out {
            Some(Out::Starting | Out::Wording) => true,
            Some(Out::Sweeping) => !heard,
            Some(Out::Held) | None => false,
        };
        if busy {
            return;
        }
        reader.out = match (&reader.sweep, heard) {
            (_, true) => {
                let wording = cx.keep(
                    move |notices, reading| {
                        let waiting = notices.waiting(account);
                        worded(to.host(reading.host()), to, waiting)
                    },
                    move |notices, worded, cx| notices.passed(account, worded, cx),
                );
                Some((Out::Wording, wording))
            }
            (Sweep::At(after), false) => {
                let after = after.clone();
                let sweeping = cx.keep(
                    move |_, reading| sweep_page(to.host(reading.host()), account, after.clone()),
                    move |notices, swept, cx| notices.swept(account, swept, cx),
                );
                Some((Out::Sweeping, sweeping))
            }
            (Sweep::Done, false) => None,
        };
    }

    fn waiting(&self, account: u64) -> Vec<Waiting> {
        let reader = self.readers.get(&account).into_iter();
        reader
            .flat_map(|reader| reader.waiting.values().cloned())
            .collect()
    }

    fn passed(&mut self, account: u64, worded: Result<Worded, Error>, cx: &mut Context<Self>) {
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        match worded {
            Ok(worded) => {
                reader.waiting.retain(|seq, _| *seq > worded.through);
                reader.out = None;
                self.hand(account, worded.through, worded.notices, cx);
                self.read(account, cx);
            }
            Err(refused) => {
                reader.held();
                log_refused(cx, "the reader's changes", &refused);
            }
        }
    }

    fn swept(
        &mut self,
        account: u64,
        swept: Result<(Vec<NoticeOfChange>, Sweep), Error>,
        cx: &mut Context<Self>,
    ) {
        let host = self.addressed(account).host(cx.host());
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        match swept {
            Ok((notices, sweep)) => {
                for notice in notices {
                    host.notify::<NotifyChange>(notice);
                }
                keep_sweep(&host, account, &sweep);
                reader.sweep = sweep;
                reader.out = None;
                self.read(account, cx);
            }
            Err(failed) => {
                reader.held();
                log_sweep_held(&host, &failed);
            }
        }
    }

    fn hand(
        &mut self,
        account: u64,
        through: u64,
        notices: Vec<NoticeOfChange>,
        cx: &mut Context<Self>,
    ) {
        let host = self.addressed(account).host(cx.host());
        if let Some(reader) = self.readers.get_mut(&account) {
            reader.since = Some(through);
        }
        store::set(&host, &since_key(account), Some(&through));
        for notice in notices {
            host.notify::<NotifyChange>(notice);
        }
    }
}

impl Reader {
    fn held(&mut self) {
        if let Some((out, _)) = &mut self.out {
            *out = Out::Held;
        }
    }
}

/// Whom a reader's requests are made for: the session's own account here, or, away, one of the
/// recipients this device sends notices to.
#[derive(Clone, Copy)]
struct Addressed {
    account: u64,
    away: bool,
}

impl Addressed {
    fn host(self, host: Host) -> Host {
        match self.away {
            true => host.for_recipient(self.account),
            false => host,
        }
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &Error) {
    cx.host().log(format!(
        "{}: {what} refused: {refused}",
        SidebarNotices::NAME
    ));
}

async fn started(host: Host, account: u64) -> Result<Start, Error> {
    if let Some(since) = store::get::<u64>(&host, &since_key(account)).await? {
        let sweep = kept_sweep(&host, account).await?;
        return Ok(Start {
            since,
            first: None,
            sweep,
        });
    }
    let standing: Vec<Waiting> = (live_now(&host, account).await?.into_iter())
        .map(|told| Waiting {
            told,
            followed: false,
        })
        .collect();
    let first = wording(&host, false, &standing, &BTreeSet::new()).await?;
    let newest = standing.iter().map(|one| one.told.change.seq).max();
    Ok(Start {
        since: newest.unwrap_or(0),
        first: Some(first),
        sweep: Sweep::Done,
    })
}

async fn worded(host: Host, to: Addressed, waiting: Vec<Waiting>) -> Result<Worded, Error> {
    let untold = untold(&host, to.account, &waiting).await?;
    let notices = wording(&host, !to.away, &waiting, &untold).await?;
    let through = waiting.iter().map(|one| one.told.change.seq).max();
    Ok(Worded {
        through: through.unwrap_or(0),
        notices,
    })
}

async fn wording(
    host: &Host,
    here: bool,
    waiting: &[Waiting],
    untold: &BTreeSet<u64>,
) -> Result<Vec<NoticeOfChange>, Error> {
    let mut notices = Vec::new();
    for Waiting { told, followed } in waiting {
        let seq = told.change.seq;
        let may_raise = *followed || untold.contains(&seq);
        match notice_of(host, *followed && here, told, may_raise, false).await {
            Ok(Some(notice)) => notices.push(notice),
            Ok(None) => {}
            Err(failed) if unanswered(&failed) => return Err(failed),
            Err(refused) => log_passed(host, seq, &refused),
        }
    }
    Ok(notices)
}

async fn untold(host: &Host, account: u64, waiting: &[Waiting]) -> Result<BTreeSet<u64>, Error> {
    let caught_up: Vec<u64> = (waiting.iter())
        .filter(|one| !one.followed && matches!(one.told.change.kind, Kind::Added))
        .map(|one| one.told.change.seq)
        .collect();
    if caught_up.is_empty() {
        return Ok(BTreeSet::new());
    }
    let received = host
        .query(notifications_contract::ask::Received { account })
        .await?;
    let received = received.unwrap_or(0);
    let unreceived = caught_up.into_iter().filter(|seq| *seq > received);
    standing(host, account, unreceived.collect()).await
}

fn log_passed(host: &Host, seq: u64, refused: &Error) {
    let name = SidebarNotices::NAME;
    host.log(format!("{name}: change {seq} passed: {refused}"));
}

async fn kept_sweep(host: &Host, account: u64) -> Result<Sweep, Error> {
    if store::get::<bool>(host, &swept_key(account))
        .await?
        .is_some()
    {
        return Ok(Sweep::Done);
    }
    let at = store::get::<Option<Vec<u8>>>(host, &sweep_at_key(account)).await?;
    Ok(Sweep::At(at.flatten()))
}

async fn sweep_page(
    host: Host,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<(Vec<NoticeOfChange>, Sweep), Error> {
    let read = host
        .query(notifications_contract::ask::LiveNotices {
            recipient: account,
            page: PageRequest { after, limit: None },
        })
        .await?;
    let mut notices = Vec::new();
    for told in &read.items {
        match notice_of(&host, false, told, false, true).await {
            Ok(Some(notice)) => notices.push(notice),
            Ok(None) => {}
            Err(failed) if unanswered(&failed) => return Err(failed),
            Err(refused) => log_passed(&host, told.change.seq, &refused),
        }
    }
    let next = match read.next {
        Some(next) => Sweep::At(Some(next)),
        None => Sweep::Done,
    };
    Ok((notices, next))
}

fn keep_sweep(host: &Host, account: u64, sweep: &Sweep) {
    match sweep {
        Sweep::At(after) => store::set(host, &sweep_at_key(account), Some(after)),
        Sweep::Done => {
            store::set(host, &swept_key(account), Some(&true));
            store::set::<Option<Vec<u8>>>(host, &sweep_at_key(account), None);
        }
    }
}

fn log_sweep_held(host: &Host, held: &Error) {
    let name = SidebarNotices::NAME;
    host.log(format!(
        "{name}: the sweep keeps its place in the standing relations: {held}"
    ));
}

pub(crate) fn unanswered(failed: &Error) -> bool {
    let code = failed.code.as_str();
    let transport = [
        refusal::NOT_CONNECTED,
        refusal::STALE_CONNECTION,
        refusal::SESSION_LOCKED,
        refusal::RPC_CLIENT,
        refusal::NODE_FAILED,
        refusal::HOST_FAULT,
        refusal::REQUEST_CLOSED,
    ];
    let behind = [::error::code::STALE, ::error::code::NOT_YET];
    transport.contains(&code) || behind.contains(&code)
}

async fn live_now(host: &Host, account: u64) -> Result<Vec<Notice>, Error> {
    let page = PageRequest::default();
    let live = host
        .query(notifications_contract::ask::LiveNotices {
            recipient: account,
            page,
        })
        .await?;
    let mut oldest_first = live.items;
    oldest_first.reverse();
    Ok(oldest_first)
}

pub(crate) async fn standing(
    host: &Host,
    account: u64,
    seqs: Vec<u64>,
) -> Result<BTreeSet<u64>, Error> {
    if seqs.is_empty() {
        return Ok(BTreeSet::new());
    }
    let standing = host
        .query(notifications_contract::ask::Standing {
            recipient: account,
            seqs,
        })
        .await?;
    Ok(standing.into_iter().collect())
}

async fn notice_of(
    host: &Host,
    following: bool,
    told: &Notice,
    may_raise: bool,
    sweeping: bool,
) -> Result<Option<NoticeOfChange>, Error> {
    let change = &told.change;
    let taken_away = matches!(change.kind, Kind::Withdrawn | Kind::TransferredOut { .. });
    if taken_away {
        let seq = change.seq;
        return Ok(Some(NoticeOfChange {
            seq,
            ..NoticeOfChange::default()
        }));
    }
    let told_nowhere = !tells(told.strength, !following);
    if told_nowhere {
        return Ok(None);
    }
    if raised_by_its_programs_own_notifier(change) {
        return Ok(None);
    }
    let source = source_of(change);
    let a_message = is_a_message(&source);
    let addressed = !a_message || conversations_contract::attributed::addressed(&change.reason);
    if addressed == sweeping {
        return Ok(None);
    }
    let Some(at) = filed(host, change).await? else {
        return Ok(None);
    };
    let (item, title) = (at.item, at.title);
    let fresh = told_the_person(told, !following) & may_raise;
    let said = match a_message {
        true => said(host, &source.id).await?,
        false => None,
    };
    let body = notice_words::body(&change.reason, said.as_ref());
    Ok(Some(NoticeOfChange {
        seq: change.seq,
        fresh,
        notice: Notification {
            title: title.clone(),
            body,
            ..Notification::default()
        },
        item,
        title,
    }))
}

fn raised_by_its_programs_own_notifier(change: &Change) -> bool {
    let Reason::Defined(reason) = &change.reason else {
        return false;
    };
    let own: &[&str] = match change.source.program.as_str() {
        forge_contract::PROGRAM => &[forge_contract::REVIEW],
        huddle_contract::PROGRAM => &[RING, KNOCK, LET_IN],
        speech_contract::PROGRAM => &[speech_contract::told::RING],
        _ => &[],
    };
    own.contains(&reason.as_str())
}

/// Where a change is filed: its place's program, and the item and title that place's label names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Filed {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
}

pub(crate) async fn filed(host: &Host, change: &Change) -> Result<Option<Filed>, Error> {
    let source = source_of(change);
    let Some(place) = place_of(host, &source, is_a_message(&source)).await? else {
        return Ok(None);
    };
    let program = place.program.clone();
    let Some(named) = host
        .query(conversations_contract::ask::Label { resource: place })
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(Filed {
        program,
        item: named.path.join("/"),
        title: named.title,
    }))
}

fn source_of(change: &Change) -> Resource {
    Resource {
        program: change.source.program.to_string(),
        kind: change.source.object.kind().to_owned(),
        id: change.source.object.id().to_owned(),
    }
}

fn is_a_message(source: &Resource) -> bool {
    source.program == conversations_contract::PROGRAM
        && source.kind == conversations_contract::attributed::MESSAGE
}

async fn place_of(
    host: &Host,
    source: &Resource,
    a_message: bool,
) -> Result<Option<Resource>, Error> {
    if a_message {
        let Some(named) = host
            .query(conversations_contract::ask::Label {
                resource: source.clone(),
            })
            .await?
        else {
            return Ok(None);
        };
        let path: Vec<&str> = named.path.iter().map(String::as_str).collect();
        return Ok(conversations_contract::link::of(&path).map(|(at, _)| at.resource));
    }
    let place = host
        .query(conversations_contract::ask::PlaceOf {
            object: source.clone(),
        })
        .await?;
    Ok(Some(place.map_or_else(|| source.clone(), |at| at.resource)))
}

async fn said(host: &Host, message_id: &str) -> Result<Option<notice_words::Said>, Error> {
    let asked = conversations_contract::ask::MessageById {
        message_id: message_id.to_owned(),
    };
    let Some(row) = host.query(asked).await? else {
        return Ok(None);
    };
    let Some(number) = row.author.account() else {
        return Ok(None);
    };
    let Some(profile) = host
        .query(identity_contract::ask::Profile { number })
        .await?
    else {
        return Ok(None);
    };
    let text = match row.notice() {
        Some(notice) => notice.detail.clone(),
        None => row.text.clone(),
    };
    let by = match profile.kind {
        identity_contract::Kind::System(_) => None,
        _ => Some(profile.name),
    };
    Ok(Some(notice_words::Said { by, text }))
}

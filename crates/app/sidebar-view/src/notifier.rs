//! The one notification stream: for each reader, its notices in the notifications record whose
//! strength tells the person, each handed to the host as `notify.told`: new only as it is made or
//! where, caught up on, it still stands and no device received it, and past only where it stood
//! before this device read any or was taken back; in the words the program that reported it gives.
use std::collections::{BTreeMap, BTreeSet};

use notifications_contract::{Change, Kind, Notice, PageRequest, PageResponse, Strength, Words};
use view::methods::{
    HostMethods, Method as _, NoticeKind, NoticeNews, NoticeOfChange, NoticeTold, Notification,
    NotifyChange, NotifyTold, RecipientList, refusal,
};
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
    session: Option<Session>,
    recipients: Option<Vec<Session>>,
    readers: BTreeMap<u64, Reader>,
}

/// One reader's place in its notices: the page past it standing on the node, those heard and not
/// handed to the host yet, and the one piece of work out for it.
#[derive(Default)]
struct Reader {
    since: Option<u64>,
    tells: Tells,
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

/// Whether this host takes received and read apart, or one before `notify.told` that files both read.
#[derive(Clone, Copy, Default, PartialEq)]
enum Tells {
    #[default]
    Apart,
    AsOne,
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
    tells: Tells,
    first: Option<Vec<NoticeTold>>,
    sweep: Sweep,
}

/// The notices heard, worded for the host, oldest first, and the newest change they reach.
#[derive(Clone, PartialEq)]
struct Worded {
    through: u64,
    notices: Vec<NoticeTold>,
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
        let held = self.session.as_ref().and_then(|held| held.account);
        let dropped_link = (session.account == held) & !session.connected;
        if dropped_link {
            return;
        }
        self.session = Some(session).filter(|session| session.connected);
        self.seat_readers(cx);
    }

    fn recipients_changed(&mut self, recipients: Vec<Session>, cx: &mut Context<Self>) {
        if self.recipients.is_none() {
            self.readers.clear();
        }
        self.recipients = Some(recipients);
        self.seat_readers(cx);
    }

    fn told(&self) -> &[Session] {
        match &self.recipients {
            Some(recipients) => recipients.as_slice(),
            None => self.session.as_slice(),
        }
    }

    fn seat_readers(&mut self, cx: &mut Context<Self>) {
        let accounts: BTreeSet<u64> = self.told().iter().filter_map(|told| told.account).collect();
        self.readers.retain(|account, _| accounts.contains(account));
        for account in accounts {
            let placed = (self.readers.get(&account)).is_some_and(|reader| reader.since.is_some());
            if !placed {
                self.start(account, cx);
            }
        }
    }

    fn addressed(&self, account: u64) -> Addressed {
        let mut told = self.told().iter();
        let session = told.find(|told| told.account == Some(account));
        Addressed {
            account,
            chain: session
                .map(|told| told.chain_id.clone())
                .unwrap_or_default(),
            away: self.recipients.is_some(),
        }
    }

    fn start(&mut self, account: u64, cx: &mut Context<Self>) {
        let to = self.addressed(account);
        let starting = cx.keep(
            move |_, reading| started(reading.host(), to.clone()),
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
        reader.tells = start.tells;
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
                        worded(to.host(reading.host()), to.clone(), waiting)
                    },
                    move |notices, worded, cx| notices.passed(account, worded, cx),
                );
                Some((Out::Wording, wording))
            }
            (Sweep::At(after), false) => {
                let after = after.clone();
                let sweeping = cx.keep(
                    move |_, reading| {
                        sweep_page(to.host(reading.host()), to.clone(), after.clone())
                    },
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
        swept: Result<(Vec<NoticeTold>, Sweep), Error>,
        cx: &mut Context<Self>,
    ) {
        let host = self.addressed(account).host(cx.host());
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        match swept {
            Ok((notices, sweep)) => {
                for notice in notices {
                    tell(&host, reader.tells, notice);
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
        notices: Vec<NoticeTold>,
        cx: &mut Context<Self>,
    ) {
        let host = self.addressed(account).host(cx.host());
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        reader.since = Some(through);
        store::set(&host, &since_key(account), Some(&through));
        for notice in notices {
            tell(&host, reader.tells, notice);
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
/// recipients this device sends notices to, and the network it is on.
#[derive(Clone)]
struct Addressed {
    account: u64,
    chain: String,
    away: bool,
}

impl Addressed {
    fn host(&self, host: Host) -> Host {
        match self.away {
            true => host.for_recipient(self.account),
            false => host,
        }
    }
}

fn tell(host: &Host, tells: Tells, told: NoticeTold) {
    match tells {
        Tells::Apart => host.notify::<NotifyTold>(told),
        Tells::AsOne => host.notify::<NotifyChange>(NoticeOfChange {
            seq: told.seq,
            fresh: told.news == NoticeNews::New,
            notice: told.notice,
            item: told.item,
            title: told.title,
        }),
    }
}

async fn how_it_tells(host: &Host) -> Result<Tells, Error> {
    let hosted = match host.ask::<HostMethods>(()).await {
        Ok(hosted) => hosted,
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => return Ok(Tells::AsOne),
        Err(failed) => return Err(failed),
    };
    Ok(match hosted.has(NotifyTold::KIND) {
        true => Tells::Apart,
        false => Tells::AsOne,
    })
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &Error) {
    cx.host().log(format!(
        "{}: {what} refused: {refused}",
        SidebarNotices::NAME
    ));
}

/// Someone who rings waits now, whatever this or another device showed, so a ring is raised
/// wherever it still stands: here on a first read, and in `news` past what was received.
async fn started(host: Host, to: Addressed) -> Result<Start, Error> {
    let tells = how_it_tells(&host).await?;
    let host = to.host(host);
    let account = to.account;
    if let Some(since) = store::get::<u64>(&host, &since_key(account)).await? {
        let sweep = kept_sweep(&host, account).await?;
        return Ok(Start {
            since,
            tells,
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
    let news = (standing.iter())
        .map(|one| match rings(&one.told) {
            true => NoticeNews::New,
            false => NoticeNews::Past,
        })
        .collect();
    let first = wording(&host, &to, &standing, news).await?;
    let newest = standing.iter().map(|one| one.told.change.seq).max();
    Ok(Start {
        since: newest.unwrap_or(0),
        tells,
        first: Some(first),
        sweep: Sweep::Done,
    })
}

async fn worded(host: Host, to: Addressed, waiting: Vec<Waiting>) -> Result<Worded, Error> {
    let news = news(&host, to.account, &waiting).await?;
    let notices = wording(&host, &to, &waiting, news).await?;
    let through = waiting.iter().map(|one| one.told.change.seq).max();
    Ok(Worded {
        through: through.unwrap_or(0),
        notices,
    })
}

fn rings(told: &Notice) -> bool {
    told.strength == Strength::Ring
}

async fn wording(
    host: &Host,
    to: &Addressed,
    waiting: &[Waiting],
    news: Vec<NoticeNews>,
) -> Result<Vec<NoticeTold>, Error> {
    let mut notices = Vec::new();
    for (Waiting { told, followed }, news) in waiting.iter().zip(news) {
        let seq = told.change.seq;
        let following = *followed && !to.away;
        match notice_of(host, to, following, told, news, false).await {
            Ok(Some(notice)) => notices.push(notice),
            Ok(None) => {}
            Err(failed) if unanswered(&failed) => return Err(failed),
            Err(refused) => log_passed(host, seq, &refused),
        }
    }
    Ok(notices)
}

async fn news(host: &Host, account: u64, waiting: &[Waiting]) -> Result<Vec<NoticeNews>, Error> {
    let caught_up: Vec<u64> = (waiting.iter())
        .filter(|one| !one.followed && matches!(one.told.change.kind, Kind::Added))
        .map(|one| one.told.change.seq)
        .collect();
    let received = match caught_up.is_empty() {
        true => None,
        false => {
            host.query(notifications_contract::ask::Received { account })
                .await?
        }
    };
    let standing = standing(host, account, caught_up).await?;
    let news = waiting.iter().map(|one| {
        let seq = one.told.change.seq;
        let unheard = rings(&one.told) || Some(seq) > received;
        match (one.followed, standing.contains(&seq), unheard) {
            (true, _, _) | (false, true, true) => NoticeNews::New,
            (false, true, false) => NoticeNews::Received,
            (false, false, _) => NoticeNews::Past,
        }
    });
    Ok(news.collect())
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
    to: Addressed,
    after: Option<Vec<u8>>,
) -> Result<(Vec<NoticeTold>, Sweep), Error> {
    let read = host
        .query(notifications_contract::ask::LiveNotices {
            recipient: to.account,
            page: PageRequest { after, limit: None },
        })
        .await?;
    let mut notices = Vec::new();
    for told in &read.items {
        match notice_of(&host, &to, false, told, NoticeNews::Past, true).await {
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
    to: &Addressed,
    following: bool,
    told: &Notice,
    news: NoticeNews,
    sweeping: bool,
) -> Result<Option<NoticeTold>, Error> {
    let change = &told.change;
    let taken_away = matches!(change.kind, Kind::Withdrawn | Kind::TransferredOut { .. });
    if taken_away {
        let seq = change.seq;
        return Ok(Some(NoticeTold {
            seq,
            ..NoticeTold::default()
        }));
    }
    let told_nowhere = !tells(told.strength, !following);
    if told_nowhere {
        return Ok(None);
    }
    let a_message = change.source.program == conversations_contract::PROGRAM
        && change.source.object.kind() == conversations_contract::attributed::MESSAGE;
    let addressed = !a_message || conversations_contract::attributed::addressed(&change.reason);
    if addressed == sweeping {
        return Ok(None);
    }
    let Some(words) = words_of(host, change).await? else {
        return Ok(None);
    };
    let leave = words.leave.as_deref();
    let (item, title) = (words.filed)
        .map(|filed| (filed.item, filed.title))
        .unwrap_or_default();
    let tells_them = told_the_person(told, !following);
    Ok(Some(NoticeTold {
        seq: change.seq,
        news: match tells_them {
            true => news,
            false => NoticeNews::Past,
        },
        notice: Notification {
            title: words.title,
            body: words.body,
            kind: match rings(told) {
                true => NoticeKind::Call,
                false => NoticeKind::Notice,
            },
            end_link: leave
                .and_then(|path| ducklink::on_chain(&to.chain, path))
                .unwrap_or_default(),
            attention: words.waits,
            ..Notification::default()
        },
        item,
        title,
    }))
}

/// What a change says now, as the notifications role answers it; none where its program has nothing
/// left to say of it.
pub(crate) async fn words_of(host: &Host, change: &Change) -> Result<Option<Words>, Error> {
    let asked = notifications_contract::ask::Told { seq: change.seq };
    let told = host.query(asked).await?.and_then(|told| told.read());
    Ok(told.and_then(|told| told.words?.read()))
}

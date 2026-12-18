//! The one notification stream: for each reader, attribution's changes to them, each handed to the
//! host as `notify.change`, worded as conversations' Label names its item.
use std::collections::{BTreeMap, BTreeSet};

use attribution::{Actor, Attribution, Change, Kind, PageRequest, Reason};
use conversations::{Conversations, Resource};
use huddle::told::{KNOCK, LET_IN, RING};
use view::methods::{
    Change as Heads, Changes, NoticeOfChange, Notification, NotifyChange, Program, RecipientList,
    refusal,
};
use view::prelude::*;
use view::{Notifier, store};

#[cfg(test)]
mod tests;

fn since_key(account: u64) -> String {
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

#[derive(Default)]
struct Reader {
    since: Option<u64>,
    reading: bool,
    whole: bool,
    seqs: BTreeSet<u64>,
    sweep: Sweep,
    sweeps_on: bool,
}

#[derive(Clone, Default)]
enum Sweep {
    #[default]
    Unread,
    At(Option<Vec<u8>>),
    Done,
}

/// What one read of a reader's stream takes up: everything since it last read (catching up), or these changes.
enum Wanted {
    Whole,
    Seqs(Vec<u64>),
}

/// What a read found: the newest change it passed, the notices to post, oldest first, and where
/// the once-per-device sweep of unaddressed relations stands after it.
struct Read {
    since: u64,
    notices: Vec<NoticeOfChange>,
    sweep: Sweep,
    swept_a_page: bool,
    held: bool,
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
        cx.follow::<Changes<Attribution>>((), |notices, heads, cx| match heads {
            Ok(heads) => notices.heads_moved(heads, cx),
            Err(refused) => log_refused(cx, "attribution's live heads", &refused),
        })
        .detach();
        Self::default()
    }
}

impl SidebarNotices {
    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        self.session = session.account.filter(|_| session.connected);
        self.seat_readers(cx);
    }

    fn recipients_changed(&mut self, recipients: Vec<Session>, cx: &mut Context<Self>) {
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
            let reader = self.readers.entry(account).or_insert_with(|| Reader {
                whole: true,
                ..Reader::default()
            });
            reader.whole |= reader.since.is_none();
            self.read(account, cx);
        }
    }

    fn heads_moved(&mut self, heads: Option<Heads>, cx: &mut Context<Self>) {
        let accounts: Vec<u64> = self.readers.keys().copied().collect();
        for account in accounts {
            let Some(reader) = self.readers.get_mut(&account) else {
                continue;
            };
            match &heads {
                None => reader.whole = true,
                Some(heads) => reader.seqs.extend(changes_to(account, heads)),
            }
            self.read(account, cx);
        }
    }

    fn read(&mut self, account: u64, cx: &mut Context<Self>) {
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        let idle = !reader.reading;
        let has_work = reader.whole || !reader.seqs.is_empty() || reader.sweeps_on;
        let starts = idle && has_work;
        if !starts {
            return;
        }
        let wanted = match std::mem::take(&mut reader.whole) {
            true => Wanted::Whole,
            false => Wanted::Seqs(std::mem::take(&mut reader.seqs).into_iter().collect()),
        };
        reader.reading = true;
        reader.sweeps_on = false;
        let since = reader.since;
        let sweep = reader.sweep.clone();
        let host = self.host_of(account, cx);
        let away = self.recipients.is_some();
        cx.spawn(async move |this, cx| {
            let read = read_stream(&host, away, account, since, wanted, sweep).await;
            let _ = this.update(cx, |notices, cx| notices.read_ended(account, read, cx));
        })
        .detach();
    }

    fn read_ended(
        &mut self,
        account: u64,
        read: Result<Read, view::host::Error>,
        cx: &mut Context<Self>,
    ) {
        let host = self.host_of(account, cx);
        let Some(reader) = self.readers.get_mut(&account) else {
            return;
        };
        reader.reading = false;
        match read {
            Ok(read) => {
                reader.since = Some(read.since);
                reader.sweeps_on = matches!(read.sweep, Sweep::At(_)) && !read.held;
                store::set(&host, &since_key(account), Some(&read.since));
                for notice in read.notices {
                    host.notify::<NotifyChange>(notice);
                }
                if read.swept_a_page {
                    keep_sweep(&host, account, &read.sweep);
                }
                reader.sweep = read.sweep;
            }
            Err(refused) => {
                reader.whole = true;
                return log_refused(cx, "the reader's changes", &refused);
            }
        }
        self.read(account, cx);
    }
}

impl SidebarNotices {
    fn host_of(&self, account: u64, cx: &mut Context<Self>) -> Host {
        match self.recipients.is_some() {
            true => cx.host().for_recipient(account),
            false => cx.host(),
        }
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &view::host::Error) {
    cx.host().log(format!(
        "{}: {what} refused: {refused}",
        SidebarNotices::NAME
    ));
}

fn changes_to(account: u64, heads: &Heads) -> Vec<u64> {
    let mine = attribution::tables::TO.key(&account);
    let keys = heads.keys.iter().filter(|key| key.starts_with(&mine));
    let decoded = keys.filter_map(|key| attribution::tables::TO.key_of(key).ok());
    decoded.map(|(_, seq)| seq).collect()
}

async fn read_stream(
    host: &Host,
    away: bool,
    account: u64,
    since: Option<u64>,
    wanted: Wanted,
    sweep: Sweep,
) -> Result<Read, view::host::Error> {
    let since = match since {
        Some(since) => Some(since),
        None => store::get::<u64>(host, &since_key(account)).await?,
    };
    let first_run = since.is_none();
    let sweep = match sweep {
        Sweep::Unread => kept_sweep(host, account, first_run).await?,
        known => known,
    };
    let mut notices = Vec::new();
    let passed = since.unwrap_or(0);
    let catching_up = matches!(wanted, Wanted::Whole);
    let changes = match (wanted, since) {
        (Wanted::Whole, None) => live_now(host, account).await?,
        (Wanted::Whole, Some(since)) => changes_to_after(host, account, since).await?,
        (Wanted::Seqs(seqs), _) => changes_after(host, passed, seqs).await?,
    };
    let quiet = changes.is_empty();
    let newest = changes.iter().map(|change| change.seq).max();
    for change in changes {
        let worded = notice_of(
            host,
            away || catching_up,
            account,
            &change,
            first_run,
            false,
        )
        .await;
        match worded {
            Ok(Some(notice)) => notices.push(notice),
            Ok(None) => {}
            Err(failed) if unanswered(&failed) => return Err(failed),
            Err(refused) => log_passed(host, change.seq, &refused),
        }
    }
    let (sweep, swept_a_page, held) = match sweep {
        Sweep::At(after) if quiet => match sweep_page(host, account, after.clone()).await {
            Ok((swept, next)) => {
                notices.extend(swept);
                (next, true, false)
            }
            Err(failed) => {
                log_sweep_held(host, &failed);
                (Sweep::At(after), false, true)
            }
        },
        pending => (pending, false, false),
    };
    Ok(Read {
        since: newest.unwrap_or(passed).max(passed),
        notices,
        sweep,
        swept_a_page,
        held,
    })
}

fn log_passed(host: &Host, seq: u64, refused: &view::host::Error) {
    let name = SidebarNotices::NAME;
    host.log(format!("{name}: change {seq} passed: {refused}"));
}

async fn kept_sweep(
    host: &Host,
    account: u64,
    first_run: bool,
) -> Result<Sweep, view::host::Error> {
    if first_run {
        return Ok(Sweep::Done);
    }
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
    host: &Host,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<(Vec<NoticeOfChange>, Sweep), view::host::Error> {
    let read = host
        .query(attribution::ask::LiveTo {
            recipient: account,
            page: PageRequest { after, limit: None },
        })
        .await?;
    let mut notices = Vec::new();
    for change in &read.items {
        match notice_of(host, true, account, change, true, true).await {
            Ok(Some(notice)) => notices.push(notice),
            Ok(None) => {}
            Err(failed) if unanswered(&failed) => return Err(failed),
            Err(refused) => log_passed(host, change.seq, &refused),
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
        Sweep::Unread => {}
    }
}

fn log_sweep_held(host: &Host, held: &view::host::Error) {
    let name = SidebarNotices::NAME;
    host.log(format!(
        "{name}: the sweep keeps its place in the standing relations: {held}"
    ));
}

pub(crate) fn unanswered(failed: &view::host::Error) -> bool {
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

async fn live_now(host: &Host, account: u64) -> Result<Vec<Change>, view::host::Error> {
    let page = PageRequest::default();
    let live = host
        .query(attribution::ask::LiveTo {
            recipient: account,
            page,
        })
        .await?;
    let mut oldest_first = live.items;
    oldest_first.reverse();
    Ok(oldest_first)
}

async fn changes_to_after(
    host: &Host,
    account: u64,
    since: u64,
) -> Result<Vec<Change>, view::host::Error> {
    let mut page = PageRequest::default();
    let mut changes = Vec::new();
    loop {
        let read = host
            .query(attribution::ask::ChangesToAfter {
                recipient: account,
                after: since,
                page,
            })
            .await?;
        changes.extend(read.items);
        let Some(next) = read.next else {
            return Ok(changes);
        };
        page = PageRequest {
            after: Some(next),
            limit: None,
        };
    }
}

async fn changes_after(
    host: &Host,
    passed: u64,
    seqs: Vec<u64>,
) -> Result<Vec<Change>, view::host::Error> {
    let mut changes = Vec::new();
    for seq in seqs.into_iter().filter(|seq| *seq > passed) {
        if let Some(change) = host.query(attribution::ask::Change { seq }).await? {
            changes.push(change);
        }
    }
    Ok(changes)
}

async fn notice_of(
    host: &Host,
    away: bool,
    account: u64,
    change: &Change,
    first_run: bool,
    sweeping: bool,
) -> Result<Option<NoticeOfChange>, view::host::Error> {
    let taken_away = matches!(change.kind, Kind::Withdrawn | Kind::TransferredOut { .. });
    if taken_away {
        let seq = change.seq;
        return Ok(Some(NoticeOfChange {
            seq,
            ..NoticeOfChange::default()
        }));
    }
    let made_by_the_reader = change.actor == Actor::Account(account);
    let to_another = change.recipient != account;
    let here = Reason::Defined(conversations::attributed::HERE.into());
    let here_elsewhere = away && change.reason == here;
    let never_listed = made_by_the_reader || to_another || here_elsewhere;
    if never_listed {
        return Ok(None);
    }
    if raised_by_its_programs_own_notifier(change) {
        return Ok(None);
    }
    let source = source_of(change);
    let a_message = is_a_message(&source);
    let addressed = !a_message || conversations::attributed::addressed(&change.reason);
    if addressed == sweeping {
        return Ok(None);
    }
    let Some(at) = filed(host, change).await? else {
        return Ok(None);
    };
    let (item, title) = (at.item, at.title);
    let no_account_made_it = matches!(change.actor, Actor::Program(_) | Actor::System);
    let fresh = !first_run && !sweeping && !no_account_made_it;
    let said = match a_message {
        true => said(host, &source.id).await?,
        false => None,
    };
    let body = body(said, words(&change.reason));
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
        forge::PROGRAM => &[forge::REVIEW],
        huddle::PROGRAM => &[RING, KNOCK, LET_IN],
        speech::PROGRAM => &[speech::told::RING],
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

pub(crate) async fn filed(
    host: &Host,
    change: &Change,
) -> Result<Option<Filed>, view::host::Error> {
    let source = source_of(change);
    let Some(place) = place_of(host, &source, is_a_message(&source)).await? else {
        return Ok(None);
    };
    let program = place.program.clone();
    let Some(named) = host
        .query(conversations::ask::Label { resource: place })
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
        kind: change.source.object.kind.clone(),
        id: change.source.object.id.clone(),
    }
}

fn is_a_message(source: &Resource) -> bool {
    source.program == <Conversations as Program>::NAME
        && source.kind == conversations::attributed::MESSAGE
}

async fn place_of(
    host: &Host,
    source: &Resource,
    a_message: bool,
) -> Result<Option<Resource>, view::host::Error> {
    if a_message {
        let Some(named) = host
            .query(conversations::ask::Label {
                resource: source.clone(),
            })
            .await?
        else {
            return Ok(None);
        };
        let path: Vec<&str> = named.path.iter().map(String::as_str).collect();
        return Ok(conversations::link::of(&path).map(|(at, _)| at.resource));
    }
    let place = host
        .query(conversations::ask::PlaceOf {
            object: source.clone(),
        })
        .await?;
    Ok(Some(place.map_or_else(|| source.clone(), |at| at.resource)))
}

enum Said {
    Update(String),
    By(String, String),
}

async fn said(host: &Host, message_id: &str) -> Result<Option<Said>, view::host::Error> {
    let asked = conversations::ask::MessageById {
        message_id: message_id.to_owned(),
    };
    let Some(row) = host.query(asked).await? else {
        return Ok(None);
    };
    let Some(number) = row.author.account() else {
        return Ok(None);
    };
    let Some(profile) = host.query(identity::ask::Profile { number }).await? else {
        return Ok(None);
    };
    let text = match row.notice() {
        Some(notice) => &notice.detail,
        None => &row.text,
    };
    let line = text.lines().next().unwrap_or_default().to_owned();
    match profile.kind {
        identity::Kind::System(_) => Ok(Some(Said::Update(line))),
        _ => Ok(Some(Said::By(profile.name, line))),
    }
}

fn body(said: Option<Said>, words: String) -> String {
    match said {
        _ if words.is_empty() => words,
        Some(Said::Update(update)) if update.is_empty() => words,
        Some(Said::Update(update)) => update,
        Some(Said::By(sender, line)) if line.is_empty() => format!("{sender}: {words}"),
        Some(Said::By(sender, line)) => format!("{sender}: {line}"),
        None => words,
    }
}

fn words(reason: &Reason) -> String {
    match reason {
        Reason::Mention => "Mentioned you".into(),
        Reason::Assignment => "Assigned to you".into(),
        Reason::Authorship | Reason::Ownership => "Yours".into(),
        Reason::Credit => "Credited to you".into(),
        Reason::Result => "A result for you".into(),
        Reason::Report => "A report for you".into(),
        Reason::Defined(word) => match word.as_str() {
            conversations::attributed::DIRECT => "Sent you a message".into(),
            conversations::attributed::THREAD => "Replied in a thread you are in".into(),
            conversations::attributed::WATCH => "New in a conversation you watch".into(),
            conversations::attributed::CHANNEL => "Called everyone in the room".into(),
            conversations::attributed::HERE => "Called everyone here".into(),
            other => other.to_owned(),
        },
    }
}

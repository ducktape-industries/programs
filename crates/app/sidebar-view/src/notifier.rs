//! What the sidebar does with no view drawn: hands the host each notice of the reader's as
//! `notify.told`, in the words of the program that reported it, new only while no device received
//! it; and finds in the network's programs what a person types in the app's search (`finding`).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::{join_all, try_join};
use notifications_contract::{Change, Kind, Notice, PageRequest, PageResponse, Strength, Words};
use view::host::unanswered;
use view::methods::{
    HostMethods, Method as _, NoticeKind, NoticeNews, NoticeOfChange, NoticeTold, Notification,
    NotifyChange, NotifyTold, SetSlotFound, SlotAsk, SlotFound, WatchSlotTyped, refusal,
};
use view::prelude::*;
use view::{Notifier, store};

use crate::finding::{Finder, Finds, Sought, look_for};
use crate::model::{tells, told_the_person};

#[cfg(test)]
mod tests;

fn since_key(account: u64) -> String {
    format!("stream/{account}")
}

/// How far this device has shown the account's notices. Where a device that never read them starts
/// is kept as its place alone, so nothing shown before it is told.
pub(crate) fn shown_key(account: u64) -> String {
    format!("stream/{account}/shown")
}

fn swept_key(account: u64) -> String {
    format!("stream/{account}/addressed")
}

fn sweep_at_key(account: u64) -> String {
    format!("stream/{account}/addressed-at")
}

/// Sidebar's notifier: the reader of the session's account, and what that account looks for, with what
/// was told to be found; and what is asked beside that, each being answered or answered already.
#[derive(Default)]
pub struct SidebarNotices {
    reader: Option<Reader>,
    finder: Finder,
    sought: Sought,
    found: SlotFound,
    asks: Vec<SlotAsk>,
    answers: BTreeMap<u64, Task<()>>,
}

impl Finds for SidebarNotices {
    fn finder(&mut self) -> &mut Finder {
        &mut self.finder
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        let found = self.finder.found();
        if self.found != *found {
            self.found = found.clone();
            cx.host().notify::<SetSlotFound>(self.found.clone());
        }
        self.answer_asks(cx);
    }
}

/// The account the notices are told to, and the network its links are on.
#[derive(Clone, Default, PartialEq)]
struct Addressed {
    account: u64,
    chain: String,
}

/// The reader's place in its notices: the page past it standing on the node, those heard and not
/// handed to the host yet, and the one piece of work out for it.
#[derive(Default)]
struct Reader {
    to: Addressed,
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

/// The oldest of the notices heard, no more than a page of them, worded for the host, oldest first, and
/// the newest change they reach.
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
        Capability::Chain,
        Capability::Blob,
        Capability::Slot,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => {
                let sought = Sought {
                    chain: session.chain_id.clone(),
                    account: session.account,
                    text: notices.sought.text.clone(),
                };
                if notices.sought != sought {
                    notices.sought = sought;
                    notices.answers.clear();
                }
                notices.look(cx);
                notices.session_changed(session, cx);
            }
            Err(refused) => log_refused(cx, "the session", &refused),
        })
        .detach();
        cx.follow::<WatchSlotTyped>((), |notices, typed, cx| match typed {
            Ok(typed) => {
                notices.sought.text = typed.text;
                notices.asks = typed.asks;
                notices.look(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "what is looked for", &refused),
        })
        .detach();
        Self::default()
    }
}

impl SidebarNotices {
    fn look(&mut self, cx: &mut Context<Self>) {
        let looks_for_nothing = self.sought.text.is_empty() & self.asks.is_empty();
        if !looks_for_nothing {
            self.finder.learn(cx);
        }
        let sought = self.sought.clone();
        look_for(self, sought, cx);
        self.answer_asks(cx);
    }

    fn answer_asks(&mut self, cx: &mut Context<Self>) {
        let asks = &self.asks;
        self.answers
            .retain(|id, _| asks.iter().any(|ask| ask.id == *id));
        for SlotAsk { id, text } in asks {
            if self.answers.contains_key(id) {
                continue;
            }
            let Some(found) = self.finder.whole(cx.host(), text.clone()) else {
                return;
            };
            let ask = Some(*id);
            let answer = cx.hear(found, move |_: &mut Self, found, cx| {
                cx.host().notify::<SetSlotFound>(SlotFound { ask, ..found });
            });
            self.answers.insert(*id, answer);
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let held = self.reader.as_ref().map(|reader| reader.to.account);
        let dropped_link = (session.account == held) & !session.connected;
        if dropped_link {
            return;
        }
        let Some(account) = session.account.filter(|_| session.connected) else {
            self.reader = None;
            return;
        };
        let to = Addressed {
            account,
            chain: session.chain_id,
        };
        let placed =
            (self.reader.as_ref()).is_some_and(|reader| (reader.to == to) & reader.since.is_some());
        if !placed {
            self.start(to, cx);
        }
    }

    fn start(&mut self, to: Addressed, cx: &mut Context<Self>) {
        let reading_for = to.clone();
        let starting = cx.keep(
            move |_, reading| started(reading.host(), reading_for.clone()),
            Self::placed,
        );
        self.reader = Some(Reader {
            to,
            out: Some((Out::Starting, starting)),
            ..Reader::default()
        });
    }

    fn placed(&mut self, start: Result<Start, Error>, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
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
            self.hand(start.since, first, cx);
        }
        self.ask(start.since, cx);
    }

    fn ask(&mut self, after: u64, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        let recipient = reader.to.account;
        reader.asked = Some(cx.keep(
            move |_, reading| {
                (reading.host()).query(notifications_contract::ask::Notices {
                    recipient,
                    after,
                    page: PageRequest::default(),
                })
            },
            Self::heard,
        ));
    }

    fn heard(&mut self, page: Result<PageResponse<Notice>, Error>, cx: &mut Context<Self>) {
        let page = match page {
            Ok(page) => page,
            Err(refused) => return log_refused(cx, "the reader's notices", &refused),
        };
        let Some(reader) = &mut self.reader else {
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
            self.ask(after, cx);
        }
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        let to = reader.to.clone();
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
                    move |notices, reading| worded(reading.host(), to.clone(), notices.waiting()),
                    Self::passed,
                );
                Some((Out::Wording, wording))
            }
            (Sweep::At(after), false) => {
                let after = after.clone();
                let sweeping = cx.keep(
                    move |_, reading| sweep_page(reading.host(), to.clone(), after.clone()),
                    Self::swept,
                );
                Some((Out::Sweeping, sweeping))
            }
            (Sweep::Done, false) => None,
        };
    }

    fn waiting(&self) -> Vec<Waiting> {
        let page = PageRequest::default().limit();
        let reader = self.reader.iter();
        reader
            .flat_map(|reader| reader.waiting.values().cloned())
            .take(page as usize)
            .collect()
    }

    fn passed(&mut self, worded: Result<Worded, Error>, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        match worded {
            Ok(worded) => {
                reader.waiting.retain(|seq, _| *seq > worded.through);
                reader.out = None;
                let shown = shown_key(reader.to.account);
                self.hand(worded.through, worded.notices, cx);
                store::set(&cx.host(), &shown, Some(&worded.through));
                self.read(cx);
            }
            Err(refused) => {
                reader.held();
                log_refused(cx, "the reader's changes", &refused);
            }
        }
    }

    fn swept(&mut self, swept: Result<(Vec<NoticeTold>, Sweep), Error>, cx: &mut Context<Self>) {
        let host = cx.host();
        let Some(reader) = &mut self.reader else {
            return;
        };
        match swept {
            Ok((notices, sweep)) => {
                for notice in notices {
                    tell(&host, reader.tells, notice);
                }
                keep_sweep(&host, reader.to.account, &sweep);
                reader.sweep = sweep;
                reader.out = None;
                self.read(cx);
            }
            Err(failed) => {
                reader.held();
                log_sweep_held(&host, &failed);
            }
        }
    }

    fn hand(&mut self, through: u64, notices: Vec<NoticeTold>, cx: &mut Context<Self>) {
        let host = cx.host();
        let Some(reader) = &mut self.reader else {
            return;
        };
        reader.since = Some(through);
        store::set(&host, &since_key(reader.to.account), Some(&through));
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
    let each = waiting.iter().zip(news).map(|(one, news)| {
        let told = &one.told;
        let notice = notice_of(host, to, one.followed, told, news, false);
        (told.change.seq, notice)
    });
    answered(host, each).await
}

/// The notices asked for at once, in their order: none of them where the node did not answer for one,
/// and all but those whose program refused to word them.
async fn answered(
    host: &Host,
    each: impl Iterator<Item = (u64, impl Future<Output = Result<Option<NoticeTold>, Error>>)>,
) -> Result<Vec<NoticeTold>, Error> {
    let (seqs, asked): (Vec<u64>, Vec<_>) = each.unzip();
    let mut notices = Vec::new();
    for (seq, answer) in seqs.into_iter().zip(join_all(asked).await) {
        match answer {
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
    let received = async {
        match caught_up.is_empty() {
            true => Ok(None),
            false => {
                host.query(notifications_contract::ask::Received { account })
                    .await
            }
        }
    };
    let standing = standing(host, account, caught_up.clone());
    let (received, standing) = try_join(received, standing).await?;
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
    let each = read.items.iter().map(|told| {
        let notice = notice_of(&host, &to, false, told, NoticeNews::Past, true);
        (told.change.seq, notice)
    });
    let notices = answered(&host, each).await?;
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

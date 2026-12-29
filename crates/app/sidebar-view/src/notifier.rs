//! What the sidebar does with no view drawn: files each notice of the reader's with the host
//! (`notify.filed`), in the words of the program that reported it, new only while no device received
//! it; finds in the network's programs what a person types in the app's search (`finding`); does what
//! they press in the app for this network (`errands`); and says what the computer's menu bar lists of
//! the notices it holds (`menu_bar`).
use std::collections::BTreeMap;

use abi::open::Open;
use futures::future::join_all;
use notifications_contract::{
    Filed, Kind, Notice, PageRequest, Said, Strength, Told, ToldPage, Words,
};
use view::host::unanswered;
use view::methods::{
    FiledNotice, HostMethods, Method as _, NoticeKind, NoticeNews, NoticeOfChange, NoticeTold,
    Notification, NotifyChange, NotifyFiled, NotifyTold, NotifyUnfiled, NotifyUnseal, SealedNotice,
    SetSlotFound, SlotAsk, SlotFound, UnfiledNotices, WatchSlotTyped, refusal,
};
use view::prelude::*;
use view::{Notifier, store};

use crate::errands::{self, Errands};
use crate::finding::{Finder, Finds, Sought, look_for};
use crate::menu_bar::{self, MenuBar};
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

/// Sidebar's notifier: the reader of the session's account, and what that account looks for, with what
/// was told to be found; what is asked beside that, each being answered or answered already; and what
/// the computer's menu bar lists.
#[derive(Default)]
pub struct SidebarNotices {
    reader: Option<Reader>,
    finder: Finder,
    sought: Sought,
    found: SlotFound,
    asks: Vec<SlotAsk>,
    answers: BTreeMap<u64, Task<()>>,
    pub(crate) errands: Errands,
    pub(crate) menu_bar: MenuBar,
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

/// The reader's place in its notices: what comes after it standing on the node, those heard and not
/// handed to the host yet, and the one piece of work out for it.
#[derive(Default)]
struct Reader {
    to: Addressed,
    since: Option<u64>,
    tells: Tells,
    asked: Option<Task<()>>,
    waiting: BTreeMap<u64, Waiting>,
    out: Option<(Out, Task<()>)>,
}

/// A notice as the notifications role answers it: its words are there while it stands and its program
/// has some to say, `thread` is the one a message is a reply in, and `at` is when it was made, in Unix
/// milliseconds, where the role says that. `sealed` is what its words could not say.
#[derive(Clone, PartialEq)]
pub(crate) struct Finished {
    pub(crate) notice: Notice,
    pub(crate) words: Option<Words>,
    sealed: Option<SaidSealed>,
    thread: Option<u64>,
    at: Option<u64>,
}

/// What only a device of the reader's opens, and the text that stands for it in the words.
#[derive(Clone, PartialEq)]
struct SaidSealed {
    notice: SealedNotice,
    instead: String,
}

impl SaidSealed {
    fn of(notice: &Notice, said: Said) -> Option<SaidSealed> {
        let sealed = said.sealed.0?;
        let change = &notice.change;
        let notice = SealedNotice {
            account: change.recipient,
            form: sealed.form,
            message: sealed.message,
            by: said.by,
            item: change.source.object.id().to_owned(),
        };
        let instead = said.text;
        Some(SaidSealed { notice, instead })
    }
}

/// None for a notice of a shape this build does not know.
pub(crate) fn finished(told: Open<Told>) -> Option<Finished> {
    let told = told.read()?;
    let notice = told.notice.read()?;
    let said = told.said.0.and_then(|(_, said)| said.read());
    Some(Finished {
        sealed: said.and_then(|said| SaidSealed::of(&notice, said)),
        notice,
        words: told.words.and_then(|words| words.read()),
        thread: told.thread.0,
        at: told.at.0,
    })
}

impl Finished {
    fn seq(&self) -> u64 {
        self.notice.change.seq
    }
}

/// A notice heard, and whether it was heard in the block that made it: one heard later was made
/// while this device was away.
#[derive(Clone, PartialEq)]
struct Waiting {
    told: Finished,
    followed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Out {
    Starting,
    Wording,
    /// Refused: it goes on once what was refused is answered, or gives way to what is heard next.
    Held,
}

/// How this host is told: finished notices, or one before `notify.filed` that finds by itself what each
/// opens and what it is filed under, and then whether it takes received and read apart.
#[derive(Clone, Copy, Default, PartialEq)]
enum Tells {
    #[default]
    Finished,
    Apart,
    AsOne,
}

/// What the host is told of a change: a notice to file, or one taken back.
#[derive(Clone, PartialEq)]
enum Telling {
    File(Box<FiledNotice>),
    Unfile { seq: u64, notices: UnfiledNotices },
}

impl Telling {
    fn before_filed(self) -> NoticeTold {
        match self {
            Self::File(filed) => NoticeTold {
                seq: filed.seq,
                news: filed.news,
                notice: Notification {
                    tag: String::new(),
                    link: String::new(),
                    ..filed.notice
                },
                item: filed.item,
                title: filed.title,
            },
            Self::Unfile { seq, .. } => NoticeTold {
                seq,
                ..NoticeTold::default()
            },
        }
    }
}

/// Where a reader starts: the place its store keeps, or, on a device that never read, the newest
/// change recorded, with what stands by then handed over as read.
#[derive(Clone, PartialEq)]
struct Start {
    since: u64,
    tells: Tells,
    first: Option<Vec<Telling>>,
}

/// The oldest of the notices heard, no more than a page of them, worded for the host, oldest first, and
/// the newest change they reach.
#[derive(Clone, PartialEq)]
struct Worded {
    through: u64,
    notices: Vec<Telling>,
}

impl Notifier for SidebarNotices {
    const NAME: &'static str = crate::sentences::sidebar.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Chain,
        Capability::Blob,
        Capability::Slot,
    ];
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);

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
                notices.errands_of(&session, cx);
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
        errands::follow(cx);
        menu_bar::follow(cx);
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
                (reading.host()).query(notifications_contract::ask::ToldSince {
                    recipient,
                    after,
                    limit: None,
                })
            },
            Self::heard,
        ));
    }

    /// A page that told something is asked no more, so nothing it held is worded a second time.
    fn heard(&mut self, page: Result<ToldPage, Error>, cx: &mut Context<Self>) {
        let page = match page {
            Ok(page) => page,
            Err(refused) => return log_refused(cx, "the reader's notices", &refused),
        };
        let Some(reader) = &mut self.reader else {
            return;
        };
        let since = reader.since.unwrap_or(0);
        let goes_on = page.more | !page.items.is_empty();
        for told in page.items.into_iter().filter_map(finished) {
            let seq = told.seq();
            let followed = told.notice.change.height == page.height;
            if seq > since {
                let waiting = Waiting { told, followed };
                reader.waiting.entry(seq).or_insert(waiting);
            }
        }
        if goes_on {
            self.ask(page.through, cx);
        }
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        let to = reader.to.clone();
        let out = reader.out.as_ref().map(|(out, _)| *out);
        if matches!(out, Some(Out::Starting | Out::Wording)) {
            return;
        }
        reader.out = (!reader.waiting.is_empty()).then(|| {
            let wording = cx.keep(
                move |notices, reading| worded(reading.host(), to.clone(), notices.waiting()),
                Self::passed,
            );
            (Out::Wording, wording)
        });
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

    fn hand(&mut self, through: u64, notices: Vec<Telling>, cx: &mut Context<Self>) {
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

fn tell(host: &Host, tells: Tells, telling: Telling) {
    match (tells, telling) {
        (Tells::Finished, Telling::File(filed)) => host.notify::<NotifyFiled>(*filed),
        (Tells::Finished, Telling::Unfile { notices, .. }) => {
            host.notify::<NotifyUnfiled>(notices);
        }
        (Tells::Apart, telling) => host.notify::<NotifyTold>(telling.before_filed()),
        (Tells::AsOne, telling) => {
            let told = telling.before_filed();
            host.notify::<NotifyChange>(NoticeOfChange {
                seq: told.seq,
                fresh: told.news == NoticeNews::New,
                notice: told.notice,
                item: told.item,
                title: told.title,
            });
        }
    }
}

async fn how_it_tells(host: &Host) -> Result<Tells, Error> {
    let hosted = match host.ask::<HostMethods>(()).await {
        Ok(hosted) => hosted,
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => return Ok(Tells::AsOne),
        Err(failed) => return Err(failed),
    };
    Ok(match hosted {
        hosted if hosted.has(NotifyFiled::KIND) => Tells::Finished,
        hosted if hosted.has(NotifyTold::KIND) => Tells::Apart,
        _ => Tells::AsOne,
    })
}

pub(crate) fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &Error) {
    cx.host().log(format!(
        "{}: {what} refused: {refused}",
        SidebarNotices::NAME
    ));
}

/// Someone who rings waits now, whatever this or another device showed, so a ring is raised
/// wherever it still stands: here on a first read, and in `news` past what was received.
async fn started(host: Host, to: Addressed) -> Result<Start, Error> {
    let how = how_it_tells(&host).await?;
    let account = to.account;
    if let Some(since) = store::get::<u64>(&host, &since_key(account)).await? {
        return Ok(Start {
            since,
            tells: how,
            first: None,
        });
    }
    let head = host.query(notifications_contract::ask::Head).await?;
    let standing = live_now(&host, account).await?.into_iter();
    let asked = standing
        .filter(|told| (told.change.seq <= head) & tells(told.strength, true))
        .map(|told| {
            let seq = told.change.seq;
            (seq, host.query(notifications_contract::ask::Told { seq }))
        });
    let mut first = answered(&host, asked).await?;
    unsealed(&host, first.iter_mut()).await;
    let first = first.iter().filter_map(|told| {
        let news = match rings(&told.notice) {
            true => NoticeNews::New,
            false => NoticeNews::Past,
        };
        telling(&to, told, false, news)
    });
    Ok(Start {
        since: head,
        tells: how,
        first: Some(first.collect()),
    })
}

async fn worded(host: Host, to: Addressed, mut waiting: Vec<Waiting>) -> Result<Worded, Error> {
    let received = received(&host, to.account, &waiting).await?;
    let tells_them = waiting
        .iter_mut()
        .filter(|one| tells(one.told.notice.strength, !one.followed));
    unsealed(&host, tells_them.map(|one| &mut one.told)).await;
    let notices = waiting
        .iter()
        .filter_map(|one| telling(&to, &one.told, one.followed, news(one, received)));
    let through = waiting.iter().map(|one| one.told.seq()).max();
    Ok(Worded {
        through: through.unwrap_or(0),
        notices: notices.collect(),
    })
}

/// Puts what each of them says sealed in its words, where this host opens that with what the views that read
/// there lent it. The rest keep the words the network gave them.
async fn unsealed(host: &Host, told: impl Iterator<Item = &mut Finished>) {
    let sealed = told.filter(|told| told.sealed.is_some() & told.words.is_some());
    let sealed: Vec<&mut Finished> = sealed.collect();
    if sealed.is_empty() {
        return;
    }
    let hosted = host.ask::<HostMethods>(()).await;
    if !hosted.is_ok_and(|hosted| hosted.has(NotifyUnseal::KIND)) {
        return;
    }
    let opened = sealed.into_iter().map(async |told| {
        let (Some(said), Some(words)) = (told.sealed.take(), told.words.take()) else {
            return;
        };
        told.words = Some(match host.ask::<NotifyUnseal>(said.notice).await {
            Ok(Some(opened)) => words.opened(&said.instead, opened.by, &opened.text),
            Ok(None) => words,
            Err(refused) => {
                let name = SidebarNotices::NAME;
                let seq = told.seq();
                host.log(format!("{name}: change {seq} was not opened: {refused}"));
                words
            }
        });
    });
    join_all(opened).await;
}

fn rings(told: &Notice) -> bool {
    told.strength == Strength::Ring
}

/// The notices asked for at once, in their order: none of them where the node did not answer for one,
/// and all but those the role refused to answer.
async fn answered(
    host: &Host,
    each: impl Iterator<Item = (u64, impl Future<Output = Result<Option<Open<Told>>, Error>>)>,
) -> Result<Vec<Finished>, Error> {
    let (seqs, asked): (Vec<u64>, Vec<_>) = each.unzip();
    let mut notices = Vec::new();
    for (seq, answer) in seqs.into_iter().zip(join_all(asked).await) {
        match answer {
            Ok(told) => notices.extend(told.and_then(finished)),
            Err(failed) if unanswered(&failed) => return Err(failed),
            Err(refused) => log_passed(host, seq, &refused),
        }
    }
    Ok(notices)
}

/// How far any device of the account received its notices, asked where one of `waiting` was made
/// while this device was away.
async fn received(host: &Host, account: u64, waiting: &[Waiting]) -> Result<Option<u64>, Error> {
    let was_away = |one: &Waiting| !one.followed & one.told.words.is_some();
    match waiting.iter().any(was_away) {
        true => {
            host.query(notifications_contract::ask::Received { account })
                .await
        }
        false => Ok(None),
    }
}

fn news(one: &Waiting, received: Option<u64>) -> NoticeNews {
    let unheard = rings(&one.told.notice) | (Some(one.told.seq()) > received);
    match one.followed | unheard {
        true => NoticeNews::New,
        false => NoticeNews::Received,
    }
}

fn log_passed(host: &Host, seq: u64, refused: &Error) {
    let name = SidebarNotices::NAME;
    host.log(format!("{name}: change {seq} passed: {refused}"));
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

/// What the host is told of a notice: nothing of one taken back since, which has no words, nor of one
/// whose strength tells the person nothing.
fn telling(to: &Addressed, told: &Finished, following: bool, news: NoticeNews) -> Option<Telling> {
    let Finished {
        notice,
        words,
        sealed: _,
        thread,
        at,
    } = told;
    let change = &notice.change;
    let object = &change.source.object;
    let tag = format!("{}/{}", object.kind(), object.id());
    let taken_away = matches!(change.kind, Kind::Withdrawn | Kind::TransferredOut { .. });
    if taken_away {
        let notices = UnfiledNotices {
            account: to.account,
            tag,
        };
        return Some(Telling::Unfile {
            seq: change.seq,
            notices,
        });
    }
    let told_nowhere = !tells(notice.strength, !following);
    if told_nowhere {
        return None;
    }
    let words = words.clone()?;
    let on_chain = |path: &str| ducklink::on_chain(&to.chain, path).unwrap_or_default();
    let filed = words.filed.unwrap_or_else(|| Filed {
        program: change.source.program.clone(),
        item: String::new(),
        title: String::new(),
        conversation: None,
    });
    let tells_them = told_the_person(notice, !following);
    Some(Telling::File(Box::new(FiledNotice {
        account: to.account,
        seq: change.seq,
        news: match tells_them {
            true => news,
            false => NoticeNews::Past,
        },
        notice: Notification {
            title: words.title,
            body: words.body,
            tag,
            link: words.link.as_deref().map(on_chain).unwrap_or_default(),
            kind: match rings(notice) {
                true => NoticeKind::Call,
                false => NoticeKind::Notice,
            },
            end_link: words.leave.as_deref().map(on_chain).unwrap_or_default(),
            attention: words.waits,
            ..Notification::default()
        },
        program: filed.program,
        item: filed.item,
        title: filed.title,
        thread: *thread,
        at: at.map(|at| at / 1_000),
    })))
}

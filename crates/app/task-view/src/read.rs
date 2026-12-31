//! What the view reads: the tasks of one status, those waiting on an account, those done in a day and
//! those some words find, a waiting one with its wait; how many each status holds; and of an opened
//! task its row, stages, brief, links, participants, sessions, steps, who spoke and who asked. With
//! what waits on the reader comes the answer recommended to it, and the pictures its question carries.
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use abi::open::Open;
use agents_trait::{Which, Work};
use conversation::frame::RowsAsk;
use gallery_view::Still;
use messaging_trait::message::{Attachment, Block};
use messaging_trait::{Address, Message, Speaker, every_block, plain_text};
use view::file_preview::{Shows, is_picture};
use view::pictures::picture_in_chunks;
use view::prelude::*;
use view::renamed::Names;
use view::talk;

use crate::words::on_this_chain;
use crate::{Head, PAGE, Row, Said, StageRow, Wait, Word, task_link};
use ::task_contract::{PageRequest, PageResponse, Recommended, Status, Step, TaskRow};

type Page<T> = (Vec<T>, Option<Vec<u8>>);

const IN_A_SECTION: u64 = 100;
const SPEAKERS: u64 = 100;

impl From<Status> for Word {
    fn from(status: Status) -> Word {
        match status {
            Status::Active => Word::Active,
            Status::Waiting => Word::Waiting,
            Status::Todo => Word::Todo,
            Status::Done => Word::Done,
            Status::Cancelled => Word::Cancelled,
        }
    }
}

impl From<Word> for Status {
    fn from(word: Word) -> Status {
        match word {
            Word::Active => Status::Active,
            Word::Waiting => Status::Waiting,
            Word::Todo => Status::Todo,
            Word::Done => Status::Done,
            Word::Cancelled => Status::Cancelled,
        }
    }
}

fn many(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(IN_A_SECTION),
    }
}

fn after(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(PAGE),
    }
}

impl From<::task_contract::Wait> for Wait {
    fn from(wait: ::task_contract::Wait) -> Wait {
        Wait {
            link: wait.link,
            awaited: wait.awaited,
            since: wait.at.time,
            asked: wait.at.height,
            holds: false,
            unwoken: wait.state == ::task_contract::WaitState::Unwoken,
        }
    }
}

fn row(task: TaskRow, wait: Option<Wait>) -> Row {
    Row {
        id: task.id,
        title: task.title,
        status: task.status.into(),
        owner: task.owner,
        now: task.now,
        updated: task.updated.time,
        wait,
    }
}

async fn every_wait(host: &Host, tasks: &[TaskRow]) -> Result<Vec<(u32, Wait)>, Error> {
    let waiting: Vec<u32> = (tasks.iter())
        .filter(|task| task.status == Status::Waiting)
        .map(|task| task.id)
        .collect();
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let every = host.query_all(|page| ::task_contract::ask::Waits {
        tasks: waiting.clone(),
        page,
    });
    let holds = host.query_all(|page| ::task_contract::ask::Holds {
        tasks: waiting.clone(),
        page,
    });
    let (every, holds) = futures::future::try_join(every, holds).await?;
    let holds = holds
        .into_iter()
        .filter_map(|(task, held)| Some((task, held.read()?.link)));
    let holds: HashSet<(u32, String)> = holds.collect();
    let read = every.into_iter().map(|(task, wait)| {
        let holds = holds.contains(&(task, wait.link.clone()));
        let wait = Wait {
            holds,
            ..wait.into()
        };
        (task, wait)
    });
    Ok(read.collect())
}

fn the_wait_each_shows(waits: Vec<(u32, Wait)>, reader: Option<u64>) -> HashMap<u32, Wait> {
    let rank = |wait: &Wait| (!wait.unwoken, wait.asks(reader));
    let mut shown: HashMap<u32, Wait> = HashMap::new();
    for (task, wait) in waits {
        let leads = (shown.get(&task)).is_none_or(|held| rank(&wait) > rank(held));
        if leads {
            shown.insert(task, wait);
        }
    }
    shown
}

async fn with_waits(
    host: &Host,
    tasks: Vec<TaskRow>,
    reader: Option<u64>,
) -> Result<Vec<Row>, Error> {
    let mut shown = the_wait_each_shows(every_wait(host, &tasks).await?, reader);
    let whole = |task: TaskRow| {
        let wait = shown.remove(&task.id);
        row(task, wait)
    };
    Ok(tasks.into_iter().map(whole).collect())
}

/// One thing a task waits on the reader for: its row with that wait, what the message that asks says, empty where
/// it is asked in none or can't be read, and the answer recommended to them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Question {
    pub(crate) row: Row,
    pub(crate) says: Vec<Block>,
    pub(crate) recommended: Option<Recommended>,
}

type Answers = HashMap<(u32, String), Recommended>;

async fn every_answer(host: &Host, tasks: Vec<u32>) -> Result<Answers, Error> {
    if tasks.is_empty() {
        return Ok(HashMap::new());
    }
    let every = host.query_all(|page| ::task_contract::ask::Recommendations {
        tasks: tasks.clone(),
        page,
    });
    let told = every.await?.into_iter().filter_map(|(task, told)| {
        let told = told.read()?;
        Some(((task, told.link), told.recommended))
    });
    Ok(told.collect())
}

pub(crate) async fn read_yours(
    host: Host,
    chain: String,
    account: u64,
) -> Result<Vec<Question>, Error> {
    let every = host.query_all(|page| ::task_contract::ask::AwaitedBy { account, page });
    let tasks = every.await?;
    let ids = tasks.iter().map(|task| task.id).collect();
    let read = futures::future::try_join(every_wait(&host, &tasks), every_answer(&host, ids));
    let (mut waits, mut answers) = read.await?;
    waits.retain(|(_, wait)| wait.asks(Some(account)) && !wait.unwoken);
    waits.sort_by_key(|(task, _)| Reverse(*task));
    let tasks: HashMap<_, _> = tasks.into_iter().map(|task| (task.id, task)).collect();
    let asked = waits.into_iter().filter_map(|(id, wait)| {
        let recommended = answers.remove(&(id, wait.link.clone()));
        let task = tasks.get(&id)?.clone();
        Some((task, wait, recommended))
    });
    let (host, chain) = (&host, chain.as_str());
    let questions = asked.map(|(task, wait, recommended)| async move {
        Question {
            says: says_at(host, chain, &wait.link).await,
            row: row(task, Some(wait)),
            recommended,
        }
    });
    Ok(futures::future::join_all(questions).await)
}

async fn says_at(host: &Host, chain: &str, link: &str) -> Vec<Block> {
    let said = message_at(host, chain, link).await.ok().flatten();
    said.filter(|message| !message.deleted)
        .map_or_else(Vec::new, |message| message.blocks)
}

/// A picture a question came with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pictured {
    Drawn(Still),
    /// The name of one whose file can't be read or drawn.
    NotShown(String),
}

async fn drawn(host: &Host, file: &Attachment) -> Result<Option<Still>, Error> {
    let attached = messaging_trait::ask::Attached {
        path: file.path.clone(),
        snapshot: file.snapshot,
    };
    let Some(blob) = host.query(attached).await? else {
        return Ok(None);
    };
    let chunks = file_reads::whole(host, &blob).await?.blobs();
    let picture = picture_in_chunks(host, &chunks, Shows::default()).await?;
    Ok(picture.map(|picture| Still {
        name: file.name.clone(),
        chunks,
        size: picture.size,
    }))
}

/// The pictures the message at a link carries, in their order.
pub(crate) async fn read_pictures(
    host: Host,
    chain: String,
    link: String,
) -> Result<Vec<Pictured>, Error> {
    let message = message_at(&host, &chain, &link).await?;
    let blocks = message.map_or_else(Vec::new, |message| message.blocks);
    let mut pictures = Vec::new();
    for block in every_block(&blocks) {
        let Block::Attachment(file) = block else {
            continue;
        };
        if is_picture(&file.content_type, &file.name) {
            let still = drawn(&host, file).await?;
            let not_shown = || Pictured::NotShown(file.name.clone());
            pictures.push(still.map_or_else(not_shown, Pictured::Drawn));
        }
    }
    Ok(pictures)
}

async fn past_empty_pages<T>(
    mut cursor: Option<Vec<u8>>,
    read: impl AsyncFn(Option<Vec<u8>>) -> Result<PageResponse<T>, Error>,
) -> Result<PageResponse<T>, Error> {
    loop {
        let page = read(cursor).await?;
        let is_told = !page.items.is_empty() || page.next.is_none();
        if is_told {
            return Ok(page);
        }
        cursor = page.next;
    }
}

fn shared(rows: Vec<Row>) -> Vec<Rc<Row>> {
    rows.into_iter().map(Rc::new).collect()
}

pub(crate) async fn status_page(
    host: Host,
    word: Word,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Rc<Row>>, Error> {
    let read = async |cursor| {
        let page = many(cursor);
        let status = word.into();
        host.query(::task_contract::ask::NewestInStatus { status, page })
            .await
    };
    let found = past_empty_pages(cursor, read).await?;
    Ok((
        shared(with_waits(&host, found.items, None).await?),
        found.next,
    ))
}

pub(crate) async fn found_page(
    host: Host,
    text: String,
    reader: Option<u64>,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Rc<Row>>, Error> {
    let read = async |cursor| {
        let page = after(cursor);
        let text = text.clone();
        host.query(::task_contract::ask::Search { text, page })
            .await
    };
    let found = past_empty_pages(cursor, read).await?;
    Ok((
        shared(with_waits(&host, found.items, reader).await?),
        found.next,
    ))
}

pub(crate) async fn read_finished(host: Host, from: u64) -> Result<Vec<(u32, u64)>, Error> {
    let every = host.query_all(|page| ::task_contract::ask::FinishedBetween {
        from,
        until: u64::MAX,
        page,
    });
    let finished = every.await?.into_iter();
    let done = finished.filter(|(_, status, _)| *status == Status::Done);
    Ok(done.map(|(task, _, time)| (task, time)).collect())
}

pub(crate) async fn read_numbered(
    host: Host,
    tasks: Vec<u32>,
) -> Result<HashMap<u32, Rc<Row>>, Error> {
    if tasks.is_empty() {
        return Ok(HashMap::new());
    }
    let every = host.query_all(|page| ::task_contract::ask::Numbered {
        tasks: tasks.clone(),
        page,
    });
    let rows = every.await?.into_iter().map(|task| row(task, None));
    Ok(rows.map(|row| (row.id, Rc::new(row))).collect())
}

/// A task's links, each with the block it was written in. A link written in the block the task was
/// opened in is one the task was opened from.
pub(crate) async fn read_links(host: &Host, task: u32) -> Vec<(String, u64)> {
    let stamps = host.query_all(|page| ::task_contract::ask::LinkStamps { task, page });
    let stamps = stamps.await.unwrap_or_default().into_iter();
    let written = stamps.filter_map(|(link, stamp)| Some((link, stamp?.height)));
    written.collect()
}

async fn asking_message(
    host: &Host,
    chain: &str,
    task: &TaskRow,
    links: Vec<(String, u64)>,
) -> Result<Option<(String, Message)>, Error> {
    let opening = (links.into_iter()).filter(|(_, height)| *height == task.created.height);
    for (link, _) in opening {
        if let Some(message) = message_at(host, chain, &link).await? {
            return Ok(Some((link, message)));
        }
    }
    Ok(None)
}

async fn message_at(host: &Host, chain: &str, link: &str) -> Result<Option<Message>, Error> {
    let Some((at, Some(seq))) = talk::named(host, chain, link).await? else {
        return Ok(None);
    };
    talk::message(host, at, seq).await
}

pub(crate) async fn read_asked(
    host: &Host,
    chain: &str,
    task: &TaskRow,
    links: Vec<(String, u64)>,
) -> Option<(String, Message)> {
    let read = asking_message(host, chain, task, links)
        .await
        .ok()
        .flatten();
    read.filter(|(_, message)| !message.deleted && !plain_text(&message.blocks).trim().is_empty())
}

pub(crate) async fn is_left_out_of_the_flow(
    host: Host,
    task: u32,
    seq: u64,
) -> Result<bool, Error> {
    let here = Address::of(::task_contract::resource(task));
    let message = talk::message(&host, here, seq).await?;
    let is_a_notice_alone = |said: Message| said.notice().is_some() && said.replies == 0;
    Ok(message.is_some_and(is_a_notice_alone))
}

pub(crate) async fn read_speakers(host: Host, task: u32) -> Result<Vec<Speaker>, Error> {
    let spoken = host
        .query(messaging_trait::ask::Speakers {
            at: Address::in_thread(::task_contract::resource(task), None),
            page: messaging_trait::PageRequest::first(SPEAKERS),
        })
        .await?;
    let mut speakers: Vec<_> = (spoken.items.iter())
        .filter_map(|speaker| speaker.read())
        .collect();
    speakers.sort_by_key(|speaker| speaker.first);
    Ok(speakers)
}

pub(crate) async fn read_counts(host: Host) -> Result<Vec<(Word, u64)>, Error> {
    let counts = host.query(::task_contract::ask::Counts).await?;
    Ok(counts
        .into_iter()
        .map(|(status, count)| (status.into(), count))
        .collect())
}

pub(crate) async fn links_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<(String, Option<String>)>, Error> {
    let found = host
        .query(::task_contract::ask::KindedLinks {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

/// The conversations held for a task.
pub(crate) async fn here_page(
    host: Host,
    chain: String,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Work>, Error> {
    match task_link(&chain, task) {
        Some(link) => works(&host, Which::Link(link), cursor).await,
        None => Ok((Vec::new(), None)),
    }
}

async fn works(host: &Host, which: Which, cursor: Option<Vec<u8>>) -> Result<Page<Work>, Error> {
    let page = after(cursor);
    let found = host.query(agents_trait::ask::At { which, page }).await?;
    let works = found.items.iter().filter_map(Open::read);
    Ok((works.collect(), found.next))
}

pub(crate) async fn linked_page(
    host: Host,
    chain: String,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Work>, Error> {
    let conversations = linked_conversations(&host, &chain, task).await?;
    if conversations.is_empty() {
        return Ok((Vec::new(), None));
    }
    works(&host, Which::These(conversations), cursor).await
}

async fn linked_conversations(host: &Host, chain: &str, task: u32) -> Result<Vec<u64>, Error> {
    let links = host.query_all(|page| ::task_contract::ask::KindedLinks { task, page });
    let links = links.await?;
    let agents = host.seat(agents_trait::NAME).await?;
    let mut names = Names::default();
    let mut linked = Vec::new();
    for (link, _) in links {
        let Some((program, conversation)) = conversation_linked(&link, chain) else {
            continue;
        };
        if names.same(host, &program, &agents).await? {
            linked.push(conversation);
        }
    }
    Ok(linked)
}

fn conversation_linked(link: &str, chain: &str) -> Option<(String, u64)> {
    let link = on_this_chain(link, chain)?;
    let (_, conversation) = agents_trait::link::of(&link.tail)?;
    Some((link.program, conversation))
}

pub(crate) async fn people_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<u64>, Error> {
    let found = host
        .query(::task_contract::ask::Participants {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn steps_page(
    host: &Host,
    names: &mut Names,
    task: u32,
    after: Option<Vec<u8>>,
) -> Result<Page<Step>, Error> {
    let ask = RowsAsk {
        since: None,
        after,
        limit: PAGE,
    };
    steps_down(host, names, task, ask).await
}

pub(crate) async fn steps_down(
    host: &Host,
    names: &mut Names,
    task: u32,
    ask: RowsAsk,
) -> Result<Page<Step>, Error> {
    let mut steps: Vec<Step> = Vec::new();
    let mut after = ask.after;
    loop {
        let page = PageRequest {
            after,
            limit: Some(ask.limit.max(steps.len() as u64)),
        };
        let found = host
            .query(::task_contract::ask::NewestSteps { task, page })
            .await?;
        steps.extend(found.items);
        after = found.next;
        let is_down = match (ask.since, steps.last()) {
            (Some(since), Some(oldest)) => oldest.at.time < since,
            _ => true,
        };
        let ends_here = is_down || after.is_none();
        if ends_here {
            return Ok((crate::event::known(host, names, steps).await, after));
        }
    }
}

pub(crate) async fn read_task(host: &Host, task: u32) -> Result<Option<TaskRow>, Error> {
    host.query(::task_contract::ask::Task { task }).await
}

pub(crate) async fn read_head(host: Host, task: u32) -> Result<Option<Head>, Error> {
    let way = host.query(::task_contract::ask::Stages { task });
    let kept = host.query_all(|page| ::task_contract::ask::KeptOpen {
        tasks: vec![task],
        page,
    });
    let sized = host.query_all(|page| ::task_contract::ask::Sizes {
        tasks: vec![task],
        page,
    });
    let (row, way, kept, sized) = futures::try_join!(read_task(&host, task), way, kept, sized)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let waits = every_wait(&host, std::slice::from_ref(&row)).await?;
    let way = way.and_then(|way| way.read()).unwrap_or_default();
    let kept = kept.into_iter().next();
    let kept = kept.and_then(|(_, kept)| kept.read());
    let sized = sized.into_iter().next();
    Ok(Some(Head {
        id: row.id,
        title: row.title,
        status: row.status.into(),
        owner: row.owner,
        requester: row.requester,
        now: row.now,
        steps: row.steps,
        opened: Said {
            what: String::new(),
            by: row.created.by,
            time: row.created.time,
            height: row.created.height,
        },
        updated: row.updated.time,
        finished: row.finished.map(|stamp| stamp.time),
        waits: waits.into_iter().map(|(_, wait)| wait).collect(),
        open_until: kept.map(|kept| kept.until),
        sizing: sized.and_then(|(_, sized)| sized.read()),
        stage: way.at,
        stages: way.all.into_iter().map(StageRow::from).collect(),
    }))
}

impl From<::task_contract::StageMark> for StageRow {
    fn from(stage: ::task_contract::StageMark) -> StageRow {
        StageRow {
            name: stage.name,
            icon: stage.icon,
            color: (stage.color)
                .map(|[red, green, blue]| u32::from_be_bytes([0, red, green, blue])),
        }
    }
}

pub(crate) async fn read_brief(host: Host, task: u32) -> Result<Option<Said>, Error> {
    let brief = host.query(::task_contract::ask::Brief { task }).await?;
    Ok(brief.map(|brief| Said {
        what: brief.text,
        by: brief.at.by,
        time: brief.at.time,
        height: brief.at.height,
    }))
}

pub(crate) fn status_word(word: Word) -> &'static str {
    match word {
        Word::Active => say!(under_way),
        Word::Waiting => say!(waiting),
        Word::Todo => say!(not_started),
        Word::Done => say!(done),
        Word::Cancelled => say!(cancelled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(awaited: Option<u64>, since: u64, unwoken: bool) -> Wait {
        Wait {
            link: String::new(),
            awaited,
            since,
            unwoken,
            ..Wait::default()
        }
    }

    #[test]
    fn a_row_shows_the_wait_its_reader_ends_else_the_first_that_still_stands() {
        let shown = |waits: Vec<Wait>, reader| {
            let waits = waits.into_iter().map(|wait| (1, wait)).collect();
            the_wait_each_shows(waits, reader)[&1].since
        };
        let two = || vec![wait(None, 1, false), wait(Some(18), 2, false)];
        assert_eq!(shown(two(), Some(18)), 2);
        assert_eq!(shown(two(), Some(15)), 1);
        assert_eq!(shown(two(), None), 1);
        let first_is_over = vec![wait(Some(18), 1, true), wait(None, 2, false)];
        assert_eq!(shown(first_is_over, Some(18)), 2);
        assert_eq!(shown(vec![wait(None, 1, true)], None), 1);
        let holds = Wait {
            holds: true,
            ..wait(Some(18), 1, false)
        };
        let asks = wait(Some(18), 2, false);
        assert_eq!(
            shown(vec![holds, asks], Some(18)),
            2,
            "one that only holds asks them nothing"
        );
    }
}

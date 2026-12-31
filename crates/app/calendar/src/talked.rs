//! The talk about one time of an event: everyone reads it and posts there, in one line without threads, and
//! it closes once the agents of the event were asked for a later time, where it goes on. An agent is asked
//! there by a notice that tags it, and the first line of what it answers, before anybody else speaks, is what
//! came of its work. A private event has none.
use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx};
use messaging_trait::{Block, News, Notice, Post, Said, Status, message_id, plain_text};
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Readers, Resource, What,
};
use written_trait::{Did, Written};

use crate::state::{CAME, EVENTS, Line, SEATS, TALKED, of_time, seats};
use crate::times::{Occasion, Timed, of_moment};
use crate::{EventId, TIME, Time, ended, id_of, of_id, said, telling};

/// As many letters as a line stands on the calendar with.
const LINE: usize = 200;

fn resource(ctx: &QueryCtx, event: EventId, time: Time) -> Resource {
    let env = ctx.env();
    Resource::new(&env.program, TIME, &id_of(event, time))
}

/// Whether the talk went on at a later time by now.
pub(crate) fn is_over(event: &Timed, one: &Occasion) -> bool {
    event
        .row
        .asked
        .is_some_and(|asked| asked.time != one.time && one.span.from < of_moment(asked.from))
}

/// The time a resource of this program is, where one is talked about there.
fn talked_about(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<(Timed, Occasion)>, Error> {
    let Some((event, time)) = of_id(id).filter(|_| kind == TIME) else {
        return Ok(None);
    };
    let Some(event) = Timed::find(ctx, event)?.filter(|event| !event.row.is_private()) else {
        return Ok(None);
    };
    let one = event.occasion(ctx, time)?;
    Ok(one.map(|one| (event, one)))
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some((event, one)) = talked_about(ctx, kind, id)? else {
        return Ok(None);
    };
    let seats = seats(ctx, event.id)?;
    let agent = seats.iter().find(|(_, seat)| seat.work().is_some());
    let posting = match is_over(&event, &one) {
        true => Posting::Closed,
        false => Posting::Anyone,
    };
    let hearing = agent.map(|(agent, _)| Hearing {
        owner: Some(*agent),
        level: Level::All,
    });
    Ok(Some(Access {
        readers: Readers::Anyone,
        posting,
        hearing,
        apart: false,
        threads: false,
        tells_around: false,
        rules: None,
    }))
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let (kind, id) = match what {
        What::Object { kind, id, part } if part.is_empty() => (kind, id),
        What::Object { .. } | What::Item { .. } => return Ok(None),
        What::Link { tail } => match crate::Address::read(&tail) {
            Some(crate::Address::Time { event, time } | crate::Address::To { event, time, .. }) => {
                (TIME.to_owned(), id_of(event, time))
            }
            _ => return Ok(None),
        },
    };
    let Some((event, one)) = talked_about(ctx, &kind, &id)? else {
        return Ok(None);
    };
    let path = crate::Address::Time {
        event: event.id,
        time: one.time,
    };
    Ok(Some(Described {
        at: Address::of(resource(ctx, event.id, one.time)),
        seq: None,
        label: Some(Label {
            title: said::called(&event, Some(&one)),
            path: path.path(),
        }),
    }))
}

/// Asks an agent for its work at one time, in the words that were written to it.
pub(crate) async fn ask(
    ctx: &Ctx,
    event: &Timed,
    one: &Occasion,
    agent: AccountNumber,
    does: &str,
) -> Result<(), Error> {
    let id = id_of(event.id, one.time);
    let (number, rule, n) = of_time(event.id, one.time);
    let row = CAME.get(ctx, &(number, rule, n, agent))?;
    let times = row.map_or(1, |row| row.times);
    let notice = Notice {
        kind: TIME.to_owned(),
        group: format!("{TIME}-{id}"),
        subject: event.row.title(),
        link: telling::link(ctx, event.id, Some(one.time)),
        status: Status::Running,
        detail: said::when(one),
        concerns: vec![agent],
    };
    let post = Post {
        at: Address::of(resource(ctx, event.id, one.time)),
        message_id: message_id(&ctx.env().program, &format!("{id}-{agent}-{times}")),
        said: Said::Notice {
            notice,
            text: Some(format!("<@{agent}> {does}")),
            by: None,
        },
        author: None,
    };
    messaging_trait::posted(ctx, post).await
}

/// Who may post at a time, or whose it is, is another by now.
pub(crate) fn access_changed(ctx: &ExecCtx, event: EventId, time: Time) {
    messaging_trait::try_changed(ctx, resource(ctx, event, time), News::Access);
}

/// The times of an event that are talked about and still take posts.
fn open_talks(ctx: &QueryCtx, event: &Timed) -> Result<Vec<Time>, Error> {
    let mut open = Vec::new();
    let talked = TALKED.scan(ctx, TALKED.prefix_of(&event.id))?;
    for (_, rule, n) in talked {
        let time = Time { rule, n };
        let one = event.occasion(ctx, time)?;
        if one.is_some_and(|one| !is_over(event, &one)) {
            open.push(time);
        }
    }
    Ok(open)
}

fn tell_talks(ctx: &ExecCtx, event: &Timed, news: News) {
    if event.row.is_private() {
        return;
    }
    for time in open_talks(ctx, event).unwrap_or_default() {
        let place = resource(ctx, event.id, time);
        messaging_trait::try_changed(ctx, place, news.clone());
    }
}

pub(crate) fn joined(ctx: &ExecCtx, event: &Timed, who: AccountNumber) {
    tell_talks(ctx, event, News::Joined(who));
}

pub(crate) fn left(ctx: &ExecCtx, event: &Timed, who: AccountNumber) {
    tell_talks(ctx, event, News::Left(who));
}

/// Which agent hears what is said there may be another by now.
pub(crate) fn whose_changed(ctx: &ExecCtx, event: &Timed) {
    tell_talks(ctx, event, News::Access);
}

fn first_line(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|block| match block {
        Block::Details { summary, blocks } => {
            let summary = summary
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>();
            nonempty(&summary).or_else(|| first_line(blocks))
        }
        _ => nonempty(&plain_text(std::slice::from_ref(block))),
    })
}

fn nonempty(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line?;
    Some(match line.char_indices().nth(LINE) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line.to_owned(),
    })
}

/// Keeps what an agent says of its work, until somebody else speaks and it is a talk.
pub(crate) fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error> {
    let place = &written.resource;
    let Some((mut event, one)) = talked_about(ctx, &place.kind, &place.id)? else {
        return Ok(());
    };
    let Some(Did::Posted {
        blocks,
        notice: false,
        ..
    }) = written.did.read()
    else {
        return Ok(());
    };
    let (number, rule, n) = of_time(event.id, one.time);
    if !TALKED.has(ctx, &(number, rule, n)) {
        TALKED.insert(ctx, &(number, rule, n));
        for (person, _) in seats(ctx, event.id)? {
            let news = News::Joined(person);
            messaging_trait::try_changed(ctx, place.clone(), news);
        }
    }
    let author = written.author.account();
    let line = blocks.read().and_then(|blocks| first_line(&blocks));
    for (key, mut row) in CAME.scan(ctx, CAME.prefix_of(&(number, rule, n)))? {
        let is_its_own = Some(key.3) == author;
        match (is_its_own, &line) {
            _ if row.is_settled => continue,
            (true, Some(line)) => {
                row.said = Some(Line {
                    text: line.clone(),
                    seq: written.seq,
                });
                row.ended = None;
            }
            (true, _) => continue,
            (false, _) if row.said.is_none() || is_an_agent_there(ctx, event.id, author) => {
                continue;
            }
            (false, _) => row.is_settled = true,
        }
        CAME.put(ctx, &key, &row);
    }
    let seats = seats(ctx, event.id)?;
    if ended::of_the_work(ctx, &mut event, &seats)? {
        EVENTS.put(ctx, &event.id, &event.row);
    }
    Ok(())
}

/// Two agents at one time each say what came of their own work, and neither ends the other's.
fn is_an_agent_there(ctx: &QueryCtx, event: EventId, author: Option<AccountNumber>) -> bool {
    let seat = author.and_then(|author| SEATS.get(ctx, &(event, author)).ok().flatten());
    seat.is_some_and(|seat| seat.work().is_some())
}

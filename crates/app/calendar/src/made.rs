//! Making an event, and changing what it says: its title, what it is about, where it is, its links, whether
//! something has to be done by then, and what it comes after. The words of a private event come from its
//! people's devices, encrypted, and nothing of them is read here.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, stale};
use abi::open::Open;

use crate::state::{EVENTS, EventRow, How, INVITED, LATER, SEATS, SeatRow, ZONES, numbered, seats};
use crate::times::{Pattern, Timed, unread};
use crate::{
    Answer, Does, EventId, LINKS, Rewritten, Said, Sealed, Stamp, Stretch, When, Words, Work,
    accounts, ended, filed, keys, links, rules, telling,
};

/// As many letters as a title has.
const TITLE: usize = 300;
/// How long the words of a private event are at most, encrypted: whoever reads a day is handed them.
const SEALED: usize = 8_000;

pub(crate) struct New {
    pub title: Option<String>,
    pub about: Option<String>,
    pub when: When,
    pub people: Vec<AccountNumber>,
    pub work: Vec<Does>,
    pub place: Option<String>,
    pub links: Vec<String>,
    pub due: bool,
    pub with: Option<String>,
    pub after: Vec<EventId>,
    pub private: bool,
    pub from: Option<String>,
}

fn titled(title: &str) -> Result<String, Error> {
    let title = title.trim();
    let is_one_line = !title.is_empty() && !title.contains('\n') && title.chars().count() <= TITLE;
    match is_one_line {
        true => Ok(title.to_owned()),
        false => Err(invalid(format!(
            "a title is one line of 1 to {TITLE} letters"
        ))),
    }
}

/// When something is, as it is kept: with the zone its clock is of, the sender's own where none was given.
pub(crate) fn told(ctx: &QueryCtx, by: AccountNumber, when: When) -> Result<When, Error> {
    let zone = match when.zone {
        Some(zone) => Some(zone),
        None => ZONES.get(ctx, &by)?,
    };
    let is_whole_days = !when.starts.trim().contains(' ');
    if zone.is_none() && !is_whole_days {
        return Err(invalid(
            "no zone: say in zone whose clock this is, such as Pacific/Auckland, or tell yours once with set_zone",
        ));
    }
    let written = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
    let when = When {
        starts: when.starts.trim().to_owned(),
        ends: written(when.ends).map(|ends| ends.trim().to_owned()),
        zone,
        repeats: written(when.repeats).map(|rule| rule.trim().to_owned()),
    };
    let stretch = Stretch {
        rule: 1,
        first: 1,
        when,
        until: None,
    };
    let read = Pattern::read(&stretch).map_err(unread)?;
    let zone = stretch
        .when
        .zone
        .map(|_| read.series.zone().name().to_owned());
    Ok(When {
        zone,
        ..stretch.when
    })
}

fn said(new: &New) -> Result<Said, Error> {
    if new.private {
        let says_something = new.title.is_some()
            || new.about.is_some()
            || new.place.is_some()
            || new.with.is_some()
            || !new.links.is_empty();
        if says_something {
            return Err(invalid(
                "a private event says nothing in the open: make it without title, about, place, links and with, and write them encrypted with seal",
            ));
        }
        if !new.work.is_empty() {
            return Err(invalid(
                "no agent can be in a private event: it opens nothing encrypted",
            ));
        }
        if new.people.is_empty() {
            return Err(invalid(
                "a private event has somebody in it, or nobody could open it: name in people yourself too",
            ));
        }
        return Ok(Said::Private(None));
    }
    let Some(title) = &new.title else {
        return Err(invalid("no title: say in a few words what takes place"));
    };
    Ok(Said::Open(Words {
        title: titled(title)?,
        about: new.about.clone().unwrap_or_default(),
        place: new.place.clone().unwrap_or_default().trim().to_owned(),
        links: linked(Vec::new(), &new.links, &[])?,
    }))
}

/// The links of an event, once some came to it and some went.
fn linked(
    mut stand: Vec<String>,
    link: &[String],
    unlink: &[String],
) -> Result<Vec<String>, Error> {
    for link in link {
        let link = links::checked(link)?;
        if !stand.contains(&link) {
            stand.push(link);
        }
    }
    for link in unlink {
        let link = links::checked(link).unwrap_or_else(|_| link.clone());
        stand.retain(|stands| *stands != link);
    }
    match stand.len() <= LINKS {
        true => Ok(stand),
        false => Err(invalid(format!("an event holds {LINKS} links at most"))),
    }
}

/// The things its links lead to beside the one that has to be done.
fn things(ctx: &QueryCtx, row: &EventRow) -> Result<Vec<String>, Error> {
    let links = row.words().map(|words| words.links).unwrap_or_default();
    let mut things = links::things(ctx, &links)?;
    let with = row.with.as_deref().and_then(links::address);
    things.retain(|thing| Some(thing) != with.as_ref());
    Ok(things)
}

fn each_once<T: Ord + Copy>(mut values: Vec<T>) -> Vec<T> {
    values.sort_unstable();
    values.dedup();
    values
}

pub(crate) fn create(ctx: &ExecCtx, by: AccountNumber, new: New) -> Result<EventId, Error> {
    let said = said(&new)?;
    let when = told(ctx, by, new.when)?;
    let people = each_once(new.people);
    for person in &people {
        accounts::is_a_person(ctx, *person)?;
    }
    for does in &new.work {
        accounts::answers(ctx, does.agent, by)?;
        if does.work.trim().is_empty() {
            return Err(invalid(
                "an agent's work is what it is asked, and this is empty",
            ));
        }
    }
    let with = match &new.with {
        Some(with) => links::of_a_thing(ctx, with)?,
        None => None,
    };
    let now = Stamp {
        by,
        at: ctx.env().time,
    };
    let id = numbered(ctx)?;
    let mut row = EventRow {
        said: Open::from(said),
        revision: 0,
        worded: now,
        made: now,
        from: new.from,
        stretches: vec![Open::from(Stretch {
            rule: 1,
            first: 1,
            when,
            until: None,
        })],
        stretched: now.at,
        rules: 1,
        off: None,
        gaps: Vec::new(),
        is_due: new.due,
        with,
        things: Vec::new(),
        after: each_once(new.after),
        in_it: 0,
        extras: 0,
        elsewhere: Vec::new(),
        looked: now.at,
        booked: None,
        asked: None,
        moves: 0,
        how: How::Moved,
    };
    row.things = things(ctx, &row)?;
    let seat = |work: Option<Work>| SeatRow {
        by,
        since: now.at,
        moves: 0,
        answer: None,
        work: work.map(Open::from),
    };
    for person in &people {
        let is_theirs = *person == by;
        let answer = is_theirs.then_some(Answer::Yes);
        SEATS.put(
            ctx,
            &(id, *person),
            &SeatRow {
                answer,
                ..seat(None)
            },
        );
        if !is_theirs {
            INVITED.insert(ctx, &(*person, id));
        }
    }
    for does in new.work {
        let work = Work {
            does: does.work.trim().to_owned(),
            by,
        };
        SEATS.put(ctx, &(id, does.agent), &seat(Some(work)));
    }
    row.in_it = seats(ctx, id)?.len() as u32;
    EVENTS.put(ctx, &id, &row);
    let event = Timed::of(id, row)?;
    rules::fits(ctx, &event)?;
    for before in &event.row.after {
        LATER.insert(ctx, &(*before, id));
    }
    filed::made(ctx, &event)?;
    if new.private {
        keys::made(ctx, id, people)?;
    }
    telling::made(ctx, &event);
    telling::concerns(ctx, &event, by)?;
    Ok(id)
}

pub(crate) struct Edited {
    pub title: Option<String>,
    pub about: Option<Rewritten>,
    pub place: Option<String>,
    pub link: Vec<String>,
    pub unlink: Vec<String>,
    pub due: Option<bool>,
    pub with: Option<String>,
    pub after: Vec<EventId>,
    pub not_after: Vec<EventId>,
}

impl Edited {
    fn says_something(&self) -> bool {
        let of_words = self.title.is_some() || self.about.is_some() || self.place.is_some();
        of_words || self.with.is_some() || !self.link.is_empty() || !self.unlink.is_empty()
    }
}

pub(crate) fn edit(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    edited: Edited,
) -> Result<(), Error> {
    let before = Timed::get(ctx, id)?;
    rules::may_change(ctx, &before, by)?;
    // of what repeats each time was looked at by its own day
    let were_to_come = match before.is_single() {
        true => ended::to_come(ctx, &before)?,
        false => Vec::new(),
    };
    let mut now = before.clone();
    if edited.says_something() {
        let Some(words) = now.row.words() else {
            return Err(invalid(format!(
                "event {id} is private: its words are written encrypted, with seal"
            )));
        };
        let title = edited.title.as_deref().map(titled).transpose()?;
        let about = edited
            .about
            .map(|Rewritten { text, over }| both_edits::both(&over, &words.about, &text));
        let place = edited.place.map(|place| place.trim().to_owned());
        now.row.said = Open::from(Said::Open(Words {
            title: title.unwrap_or(words.title),
            about: about.unwrap_or(words.about),
            place: place.unwrap_or(words.place),
            links: linked(words.links, &edited.link, &edited.unlink)?,
        }));
        now.row.revision += 1;
        now.row.worded = Stamp {
            by,
            at: ctx.env().time,
        };
        if let Some(with) = &edited.with {
            now.row.with = links::of_a_thing(ctx, with)?;
        }
        now.row.things = things(ctx, &now.row)?;
    }
    if let Some(due) = edited.due {
        now.row.is_due = due;
    }
    let after = before.row.after.iter().chain(&edited.after).copied();
    let after = after.filter(|one| !edited.not_after.contains(one));
    now.row.after = each_once(after.collect());
    EVENTS.put(ctx, &id, &now.row);
    rules::fits(ctx, &now)?;
    for gone in &before.row.after {
        LATER.remove(ctx, &(*gone, id));
    }
    for before in &now.row.after {
        LATER.insert(ctx, &(*before, id));
    }
    filed::about(ctx, Some(&before), Some(&now))?;
    filed::called(ctx, Some(&before), Some(&now));
    telling::edited(ctx, &now, by);
    ended::by_a_change(ctx, &now, were_to_come, by)
}

pub(crate) fn seal(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    words: Sealed,
    over: u32,
) -> Result<(), Error> {
    let mut event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    if !event.row.is_private() {
        return Err(invalid(format!(
            "event {id} stands in the open: edit changes its words"
        )));
    }
    if event.row.revision != over {
        return Err(stale(format!(
            "the words of event {id} were written since: read them, and write yours over revision {}",
            event.row.revision
        )));
    }
    if words.bytes.len() > SEALED {
        return Err(invalid(format!(
            "the words of a private event are {SEALED} bytes at most, encrypted: say less here, and link to what says the rest"
        )));
    }
    keys::check(ctx, id, &words)?;
    event.row.said = Open::from(Said::Private(Some(words)));
    event.row.revision += 1;
    event.row.worded = Stamp {
        by,
        at: ctx.env().time,
    };
    EVENTS.put(ctx, &id, &event.row);
    telling::edited(ctx, &event, by);
    Ok(())
}

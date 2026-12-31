//! The runs that agents booked for a time, for whoever shows days: each stands there until it runs, called
//! by the words it brings or else by what it does. One booked for a block has no date, and one whose words
//! are for others than the reader is left out (`Sight::sees_booking`).
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::Open;
use agents_trait::link;
use dated_trait::{Dated, Days, HasDates, List};
use serde_json::Value;
use store::{PageRequest, PageRows};

use crate::bookings::{ahead, booked, booked_for};
use crate::clock::utc;
use crate::program::Harness;
use crate::schema::{Interface, schema_of};
use crate::sight::Sight;
use crate::{Booking, state::THREADS};

const LIST: &str = "What agents booked";
const TITLE_LETTERS: usize = 120;

/// What of an op says something to a reader, looked for in this order at each depth of it.
const WORDS: [&str; 3] = ["text", "title", "name"];

fn none<T>() -> PageRows<T> {
    PageRows {
        items: Vec::new(),
        next: None,
    }
}

impl HasDates for Harness {
    fn lists(
        ctx: &QueryCtx,
        _reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<List>>, Error> {
        let of_agents = List {
            path: vec![link::AGENTS.to_owned()],
            name: LIST.to_owned(),
            is_somebodys: true,
        };
        let listing = page.listing(ctx, PageRequest::scope_of(&"dated"))?;
        Ok(listing.slice(&[of_agents])?.map(Open::from).into())
    }

    fn between(
        ctx: &QueryCtx,
        list: Vec<String>,
        days: Days,
        of: Vec<AccountNumber>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<Dated>>, Error> {
        if list != [link::AGENTS] {
            return Ok(none());
        }
        let listing = page.listing(ctx, PageRequest::scope_of(&("dated", &days, &of)))?;
        let sight = Sight::told_by_a_program(ctx, reader);
        let mut read = Schemas::default();
        let mut booked_there = BTreeMap::new();
        for agent in of {
            for entry in ahead(ctx, agent)? {
                let Some(at) = booked_for(ctx, entry)?.map(clock) else {
                    continue;
                };
                let day = at.get(..10).unwrap_or(&at);
                let is_there = (days.from.as_str()..=days.to.as_str()).contains(&day);
                let booking = booked(ctx, entry)?;
                if is_there && sight.sees_booking(&booking)? {
                    let title = read.title(ctx, &booking);
                    let dated = dated(ctx, &booking, title, at)?;
                    booked_there.insert(entry, Open::from(dated));
                }
            }
        }
        let rows = booked_there.into_iter();
        let rows = rows.map(|(entry, dated)| (entry.to_be_bytes().to_vec(), dated));
        Ok(listing.reply(rows).into())
    }
}

/// `2027-02-04 15:00`, in UTC.
fn clock(time: u64) -> String {
    let said = utc(time);
    let parts = said.get(..10).zip(said.get(11..16));
    parts.map_or(said.clone(), |(day, at)| format!("{day} {at}"))
}

/// It opens the conversation that booked it, or its agent where that is over.
fn dated(ctx: &QueryCtx, booking: &Booking, title: String, at: String) -> Result<Dated, Error> {
    let agent = booking.agent;
    let path = match booking.thread {
        Some(thread) if THREADS.get(ctx, &thread)?.is_some() => link::path(agent, thread).to_vec(),
        _ => vec![agent.to_string()],
    };
    Ok(Dated {
        whose: vec![agent],
        ..Dated::at(path, title, at, Some("UTC".to_owned()))
    })
}

/// The shapes of the programs that booked ops go to, each read once in an answer.
#[derive(Default)]
struct Schemas(BTreeMap<String, Option<Interface>>);

impl Schemas {
    fn title(&mut self, ctx: &QueryCtx, booking: &Booking) -> String {
        let target = &booking.target;
        let kept = self.0.entry(target.clone());
        let schema = kept.or_insert_with(|| schema_of(ctx, target).ok());
        let op = schema.as_ref();
        let op = op.and_then(|schema| schema.decode_op(&booking.payload).ok());
        let program = target.rsplit('/').next().unwrap_or(target);
        let Some(op) = op else {
            return program.to_owned();
        };
        match said(&op).and_then(|words| words.lines().find(|line| !line.trim().is_empty())) {
            Some(words) => words.trim().chars().take(TITLE_LETTERS).collect(),
            None => format!("{program}: {}", does(&op)),
        }
    }
}

/// The first words in an op that say something, those nearest its top.
fn said(op: &Value) -> Option<&str> {
    let mut left = vec![op];
    while !left.is_empty() {
        for value in &left {
            let word = |word: &&str| {
                value
                    .get(word)?
                    .as_str()
                    .filter(|said| !said.trim().is_empty())
            };
            if let Some(said) = WORDS.iter().find_map(word) {
                return Some(said);
            }
        }
        let within = left.iter().flat_map(|value| match value {
            Value::Object(fields) => fields.values().collect::<Vec<_>>(),
            Value::Array(items) => items.iter().collect(),
            _ => Vec::new(),
        });
        left = within.collect();
    }
    None
}

/// What an op is called: `post text` for `post_text`.
fn does(op: &Value) -> String {
    let named = match op {
        Value::Object(fields) => fields.keys().next().map(String::as_str),
        op => op.as_str(),
    };
    named.unwrap_or_default().replace('_', " ")
}

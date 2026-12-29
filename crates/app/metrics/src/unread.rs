//! What metrics says of its own rounds: how long each figure made of an answer was not read and each member
//! computer told nothing, and how long no block came once a round was due. Silence is counted in rounds and
//! not by the clock, so a network that slept with its only computer missed nothing.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::shelf::{self, Read, Reading, Shelf, Teller, ago, time_of};
use crate::state::{LAST_READ, Slot};
use crate::{EVERY, SILENT, STOOD, UNREAD, told};

const A_ROUND: u64 = EVERY * 1_000;

/// A source of figures, and when it was read last.
type Source = (String, Slot);

fn computers(ctx: &QueryCtx) -> Result<Vec<Source>, Error> {
    let mut computers = Vec::new();
    for (computer, last) in shelf::computers(ctx)? {
        let key = abi::unhex(&computer).unwrap_or_default();
        if told::tells(ctx, &key)? {
            computers.push((computer, last));
        }
    }
    Ok(computers)
}

pub(crate) fn keep(ctx: &ExecCtx) -> Result<bool, Error> {
    let last = shelf::told_last(ctx, Shelf::Rounds)?;
    let stood = last.as_ref().map_or(0, |(round, _)| {
        ago(time_of(round.saturating_add(1)), ctx.env().time)
    });
    let (round, said) = last.unwrap_or_default();
    let missed = |figure: &str, (thing, read): Source| {
        let series = (figure.to_owned(), thing);
        let so_far = match read >= round {
            true => 0,
            false => said.get(&series).map_or(0, |said| said.sum),
        };
        let (figure, thing) = series;
        Reading {
            figure,
            thing,
            read: Read::Standing(so_far.saturating_add(A_ROUND)),
        }
    };
    let figures = LAST_READ.all(ctx)?.into_iter();
    let computers = computers(ctx)?.into_iter();
    let mut readings: Vec<Reading> = figures.map(|figure| missed(UNREAD, figure)).collect();
    readings.extend(computers.map(|computer| missed(SILENT, computer)));
    readings.push(Reading {
        figure: STOOD.to_owned(),
        thing: String::new(),
        read: Read::Standing(stood),
    });
    shelf::keep(ctx, Shelf::Rounds, Teller::default(), readings)
}

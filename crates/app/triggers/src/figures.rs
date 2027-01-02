//! What triggers asks of the network's figures. This file alone names the program that keeps them.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, not_found, unexpected_reply, wrong_state};
pub(crate) use metrics_contract::{
    DAY, EVERY, Figure, HOUR, Line, Of, READ, Series, Standing, Unit, figure_and_percentile,
};

use metrics_contract::{PROGRAM as METRICS, PageRequest, Query, Reply, own_figure, program_in};

use crate::{Is, Silent, Terms, Than, Trigger, said};

fn ask(ctx: &QueryCtx, query: &Query) -> Result<Reply, Error> {
    ctx.query(METRICS, query)
}

fn unread(asked: &str) -> Error {
    unexpected_reply(METRICS, asked, &"what its contract does not name")
}

fn named(ctx: &QueryCtx, id: &str) -> Result<Option<Figure>, Error> {
    let asked = Query::Figure {
        figure: id.to_owned(),
    };
    match ask(ctx, &asked)? {
        Reply::Figure(Some(figure)) => figure.read().map(Some).ok_or_else(|| unread("Figure")),
        Reply::Figure(None) => Ok(None),
        _ => Err(unread("Figure")),
    }
}

fn there_is_none(id: &str) -> Error {
    not_found(format!(
        "this network has no figure `{id}`: {METRICS} figures lists those there are, each with its id, and define makes one of anything a program answers"
    ))
}

pub(crate) fn figure(ctx: &QueryCtx, id: &str) -> Result<Figure, Error> {
    named(ctx, id)?.ok_or_else(|| there_is_none(id))
}

/// Whether metrics has this figure already, though nothing of it may have been read yet.
pub(crate) fn has_come(ctx: &QueryCtx, id: &str) -> Result<bool, Error> {
    Ok(named(ctx, id)?.is_some())
}

/// What a figure is of, also one that a program's code says and metrics has not come to yet.
pub(crate) fn of(ctx: &QueryCtx, id: &str) -> Result<Of, Error> {
    match named(ctx, id)? {
        Some(figure) => Ok(figure.of),
        None => said::of(ctx, id)?.ok_or_else(|| there_is_none(id)),
    }
}

/// Whether a figure metrics doesn't have ended, and is not one still to come. Where its program can't be
/// asked, since it is itself asking here, nobody says that it ended.
fn ended(ctx: &QueryCtx, id: &str) -> bool {
    matches!(said::of(ctx, id), Ok(None))
}

/// Which figures say nothing new now and why, each asked once however many triggers stand on it.
pub(crate) struct Asked<'c> {
    ctx: &'c QueryCtx,
    silent: BTreeMap<String, Option<Silent>>,
}

impl<'c> Asked<'c> {
    pub(crate) fn of(ctx: &'c QueryCtx) -> Asked<'c> {
        Asked {
            ctx,
            silent: BTreeMap::new(),
        }
    }

    fn figure(&mut self, id: &str) -> Result<Option<Silent>, Error> {
        if let Some(known) = self.silent.get(id) {
            return Ok(known.clone());
        }
        let figure = || id.to_owned();
        let silent = match named(self.ctx, id)? {
            None => ended(self.ctx, id).then(|| Silent::Ended { figure: figure() }),
            Some(named) => named.trouble.map(|trouble| Silent::Unread {
                figure: named.figure,
                why: trouble.why,
            }),
        };
        self.silent.insert(figure(), silent.clone());
        Ok(silent)
    }

    /// The first of these figures that says nothing new now.
    pub(crate) fn first_silent(&mut self, terms: &Terms) -> Result<Option<Silent>, Error> {
        for figure in terms.figures() {
            let silent = self.figure(figure)?;
            if silent.is_some() {
                return Ok(silent);
            }
        }
        Ok(None)
    }

    /// Why a trigger is not judged now: by its figures as they are this moment, and where they are read,
    /// by how its last judging went.
    pub(crate) fn silent(&mut self, trigger: &Trigger) -> Result<Option<Silent>, Error> {
        if trigger.ended.is_some() {
            return Ok(None);
        }
        let of_its_figures = self.first_silent(&trigger.terms)?;
        let refused = || trigger.stuck.clone().map(|why| Silent::Refused { why });
        Ok(of_its_figures.or_else(refused))
    }
}

fn said(silent: Silent) -> String {
    match silent {
        Silent::Ended { figure } => format!("figure `{figure}` ended"),
        Silent::Unread { figure, why } => format!("figure `{figure}` is not read now: {why}"),
        Silent::Refused { why } => why,
    }
}

/// Refuses terms one of whose figures ended or is not read now, since what it said last is of another
/// time.
pub(crate) fn are_read(ctx: &QueryCtx, terms: &Terms) -> Result<(), Error> {
    match Asked::of(ctx).first_silent(terms)? {
        None => Ok(()),
        Some(silent) => Err(wrong_state(said(silent))),
    }
}

/// How each thing of a figure stands, or only those named where any are.
pub(crate) fn standings(
    ctx: &QueryCtx,
    figure: &str,
    things: &[String],
) -> Result<Vec<Standing>, Error> {
    let mut standings = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let asked = Query::Standings {
            figure: figure.to_owned(),
            things: things.to_vec(),
            page,
        };
        let Reply::Standings(answered) = ask(ctx, &asked)? else {
            return Err(unread("Standings"));
        };
        for standing in &answered.items {
            standings.push(standing.read().ok_or_else(|| unread("Standings"))?);
        }
        if answered.next.is_none() {
            return Ok(standings);
        }
        page = PageRequest::resume(answered.next, u64::MAX);
    }
}

/// How things went from one time to another, a value for each step.
pub(crate) fn lines(
    ctx: &QueryCtx,
    series: Vec<Series>,
    (from, to): (u64, u64),
    step: u64,
) -> Result<Vec<Line>, Error> {
    let asked = Query::Lines {
        series,
        from,
        to,
        step,
    };
    match ask(ctx, &asked)? {
        Reply::Lines(lines) => Ok(lines),
        _ => Err(unread("Lines")),
    }
}

/// Whether two figures are of the same things, so that one is a share of the other.
pub(crate) fn are_of_the_same(one: &Of, other: &Of) -> bool {
    match (one, other) {
        (Of::Parts(one), Of::Parts(other)) | (Of::Things(one), Of::Things(other)) => {
            one.name == other.name
        }
        (one, other) => one == other,
    }
}

fn is_of_programs(ctx: &QueryCtx, id: &str) -> bool {
    matches!(of(ctx, id), Ok(Of::Programs | Of::Parts(_)))
}

fn called(figure: &str, from: &str, to: &str) -> String {
    match figure.strip_prefix(&own_figure(from, "")) {
        Some(word) => own_figure(to, word),
        None => figure.to_owned(),
    }
}

/// Writes terms for a program that goes by another id from now on: what its own code says is called by
/// that id, and so are it and its parts among the things of a figure. Whether metrics has followed it
/// already is not known here.
pub(crate) fn follow(ctx: &QueryCtx, terms: &mut Terms, from: &str, to: &str) {
    let Some(first) = terms.when.first().map(|part| part.figure.clone()) else {
        return;
    };
    for part in &mut terms.when {
        part.figure = called(&part.figure, from, to);
        let (Is::Over(than) | Is::Under(than)) = &mut part.is;
        if let Than::ShareOf { figure, .. } = than {
            *figure = called(figure, from, to);
        }
    }
    let is_of_programs =
        is_of_programs(ctx, &first) || is_of_programs(ctx, &called(&first, from, to));
    if !is_of_programs {
        return;
    }
    let names_it = |thing: &&mut String| program_in(thing) == from;
    let things = terms.things.iter_mut().chain(&mut terms.except);
    for thing in things.filter(names_it) {
        *thing = format!("{to}{}", &thing[from.len()..]);
    }
}

#[test]
fn a_figure_of_a_programs_own_is_called_by_its_id() {
    let now = |figure| called(figure, "acme/orders", "acme/shop");
    assert_eq!(now("acme.orders:waiting"), "acme.shop:waiting");
    assert_eq!(now("acme.orders:wait@95"), "acme.shop:wait@95");
    for other in ["17", "ops", "acme.orders-old:waiting"] {
        assert_eq!(now(other), other);
    }
}

pub(crate) fn read_for(figure: &str) -> String {
    let (read, _) = figure_and_percentile(figure);
    read.to_owned()
}

/// Where it is announced that a figure was read.
pub(crate) fn address(ctx: &QueryCtx, figure: &str) -> Result<Option<String>, Error> {
    let program = ctx.runs_as(METRICS)?;
    Ok(ducklink::path(&program, &[figure]))
}

pub(crate) fn read_at(address: &str) -> Option<String> {
    let (_, steps) = ducklink::parts(address)?;
    match <[String; 1]>::try_from(steps) {
        Ok([figure]) => Some(figure),
        Err(_) => None,
    }
}

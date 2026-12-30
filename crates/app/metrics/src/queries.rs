//! What is answered: which figures there are, how each thing of one stands, how it went, and what
//! changed most.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use ::program::{Error, ProgramId, QueryCtx, invalid, not_found};
use abi::open::Open;
use store::{PageRequest, PageResponse};

use crate::asked::{self, Answered};
use crate::shelf::{self, PER_DAY, PER_HOUR, Shelf, Shelves, ToldOn, slot_at, time_of};
use crate::state::{MADE, Made, OF, ON, ShelfId, Slot};
use crate::words::{comes_by_itself, counted};
use crate::{
    Counted, Definition, EVERY, Figure, FigureId, From, GONE_AFTER, Line, MOVED, OF_A_PROGRAM,
    POINTS, Query, Reply, Series, Standing, Takes, Tried, moved, words,
};

const PER_WEEK: Slot = 7 * PER_DAY;

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Figures { page } => Reply::Figures(figures(ctx, &page)?),
        Query::Figure { figure } => Reply::Figure(named(ctx, &figure)?.map(Open::from)),
        Query::Standings {
            figure,
            things,
            page,
        } => Reply::Standings(of_a_figure(ctx, figure, things, &page)?),
        Query::Program { program, page } => Reply::Standings(of_a_program(ctx, program, &page)?),
        Query::Lines {
            series,
            from,
            to,
            step,
        } => Reply::Lines(lines(ctx, series, from, to, step)?),
        Query::Moved { day, page } => Reply::Moved(moved::on(ctx, day, &page)?),
        Query::Try { program, figure } => Reply::Tried(tried(ctx, &program, &figure).into()),
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
    })
}

fn made(figure: FigureId, made: Made) -> Figure {
    let Made {
        program,
        definition,
        maker,
        made,
        changed,
        trouble,
        is_whole,
    } = made;
    let Definition {
        title,
        meaning,
        also,
        unit,
        of,
        takes,
        source,
    } = definition;
    Figure {
        figure,
        title,
        meaning,
        also,
        unit,
        of,
        takes,
        from: From::Asked {
            program,
            source,
            maker,
            made,
            is_whole,
        },
        trouble,
        changed,
    }
}

fn named(ctx: &QueryCtx, figure: &str) -> Result<Option<Figure>, Error> {
    if let Some(counted) = counted(figure) {
        return Ok(Some(words::figure(counted)));
    }
    let mut of_the_rounds = words::of_the_rounds().into_iter();
    if let Some(known) = of_the_rounds.find(|known| known.figure == figure) {
        return Ok(Some(known));
    }
    let figure = figure.to_owned();
    let stood = MADE.get(ctx, &figure)?;
    Ok(stood.map(|stood| made(figure, stood)))
}

fn figures(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Open<Figure>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"figures"))?;
    let figures = listing.each([(0_u8, true), (1, false)], |_, is_made, page| {
        if is_made {
            let stood = MADE.range(ctx, page)?;
            return Ok(stood.map(|(figure, stood)| made(figure, stood)));
        }
        let counted = Counted::ALL.iter().map(|counted| words::figure(*counted));
        let by_itself: Vec<Figure> = words::of_the_rounds().into_iter().chain(counted).collect();
        let listing = page.listing(ctx, PageRequest::scope_of(&"by itself"))?;
        listing.slice(&by_itself)
    });
    Ok(figures?.map(Open::from))
}

/// Where one thing of a figure stands.
#[derive(Clone, Debug)]
struct Stood {
    series: Series,
    shelf: ShelfId,
    place: usize,
}

fn stood(
    ctx: &QueryCtx,
    shelves: &Shelves,
    shelf: ShelfId,
    figure: Option<&str>,
) -> Result<Vec<Stood>, Error> {
    let now = slot_at(ctx.env().time);
    let ago = now.saturating_sub((GONE_AFTER / EVERY) as Slot);
    let gone = shelf::gone(ctx, shelf)?;
    let mut stood = Vec::new();
    for (at, place) in shelves.places(shelf)?.iter().enumerate() {
        let is_anothers = figure.is_some_and(|figure| figure != place.figure);
        if is_anothers {
            continue;
        }
        let is_there = match counted(&place.figure) {
            Some(_) => shelves.something_came(shelf, at, ago, now)?,
            None => !gone.contains(&at),
        };
        if is_there {
            stood.push(Stood {
                series: Series {
                    figure: place.figure.clone(),
                    thing: place.thing.clone(),
                },
                shelf,
                place: at,
            });
        }
    }
    Ok(stood)
}

fn everywhere(ctx: &QueryCtx, shelves: &Shelves, figure: &str) -> Result<Vec<Stood>, Error> {
    let on = ON.scan(ctx, ON.prefix_of(&figure.to_owned()))?;
    let mut all = Vec::new();
    for (_, shelf) in on {
        all.extend(stood(ctx, shelves, shelf, Some(figure))?);
    }
    Ok(all)
}

fn most_first(shelves: &Shelves, mut stood: Vec<Stood>) -> Result<Vec<Stood>, Error> {
    let mut leading: Vec<String> = Vec::new();
    let mut ranks = BTreeMap::new();
    for one in &stood {
        let Series { figure, thing } = &one.series;
        if ranks.contains_key(thing) {
            continue;
        }
        let rank = leading.iter().position(|leads| leads == figure);
        let rank = rank.unwrap_or_else(|| {
            leading.push(figure.clone());
            leading.len() - 1
        });
        let most = Reverse(lately(shelves, one)?);
        ranks.insert(thing.clone(), (rank, most));
    }
    stood.sort_by_cached_key(|one| {
        let thing = one.series.thing.clone();
        (ranks.get(&thing).copied(), thing)
    });
    Ok(stood)
}

fn lately(shelves: &Shelves, stood: &Stood) -> Result<Option<u64>, Error> {
    let Some(newest) = shelves.newest(stood.shelf)? else {
        return Ok(None);
    };
    shelves.most(
        stood.shelf,
        stood.place,
        newest.saturating_sub(PER_DAY),
        newest,
    )
}

fn was(shelves: &Shelves, stood: &Stood, span: Slot, ago: Slot) -> Result<Option<u64>, Error> {
    let Some(newest) = shelves.newest(stood.shelf)? else {
        return Ok(None);
    };
    let to = newest.saturating_sub(ago);
    let over = shelves.over(stood.shelf, stood.place, to.saturating_sub(span), to)?;
    Ok(over.map(|over| over.value))
}

fn standing(shelves: &Shelves, stood: Stood) -> Result<Option<Standing>, Error> {
    let Some(newest) = shelves.newest(stood.shelf)? else {
        return Ok(None);
    };
    let over = |span: Slot, ago: Slot| was(shelves, &stood, span, ago);
    Ok(Some(Standing {
        series: stood.series.clone(),
        read: time_of(newest),
        newest: over(1, 0)?,
        hour: over(PER_HOUR, 0)?,
        hour_a_week_before: over(PER_HOUR, PER_WEEK)?,
        day: over(PER_DAY, 0)?,
        day_a_week_before: over(PER_DAY, PER_WEEK)?,
    }))
}

fn standings(
    ctx: &QueryCtx,
    shelves: &Shelves,
    stood: &[Stood],
    page: &PageRequest,
    of: &str,
) -> Result<PageResponse<Open<Standing>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&of))?;
    let PageResponse {
        height,
        items,
        next,
    } = listing.slice(stood)?;
    let standings = items.into_iter().map(|stood| standing(shelves, stood));
    let standings: Vec<Option<Standing>> = standings.collect::<Result<_, _>>()?;
    Ok(PageResponse {
        height,
        items: standings.into_iter().flatten().map(Open::from).collect(),
        next,
    })
}

fn of_a_figure(
    ctx: &QueryCtx,
    figure: String,
    things: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<Open<Standing>>, Error> {
    there_is(ctx, &figure)?;
    let shelves = Shelves::new(ctx);
    let mut stood = everywhere(ctx, &shelves, &figure)?;
    if !things.is_empty() {
        stood.retain(|stood| things.contains(&stood.series.thing));
    }
    let stood = most_first(&shelves, stood)?;
    standings(ctx, &shelves, &stood, page, &figure)
}

fn of_a_program(
    ctx: &QueryCtx,
    program: ProgramId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Standing>>, Error> {
    let shelves = Shelves::new(ctx);
    let figures = OF.scan(ctx, OF.prefix_of(&program))?;
    let figures = figures.iter().map(|(_, figure)| Shelf::Figure(figure));
    let mut all = Vec::new();
    let computers = ToldOn::of(ctx, &program)?;
    for shelf in figures.chain(computers.shelves(&program)) {
        if let Some(shelf) = shelf::id_of(ctx, shelf)? {
            all.extend(most_first(&shelves, stood(ctx, &shelves, shelf, None)?)?);
        }
    }
    standings(ctx, &shelves, &all, page, &program)
}

fn there_is(ctx: &QueryCtx, figure: &str) -> Result<(), Error> {
    let is_made = MADE.has(ctx, &figure.to_owned());
    match comes_by_itself(figure) | is_made {
        true => Ok(()),
        false => Err(not_found(format!(
            "no figure {figure} here: figures lists what there is"
        ))),
    }
}

fn slots(time: u64) -> Slot {
    slot_at(time).max(1)
}

fn lines(
    ctx: &QueryCtx,
    series: Vec<Series>,
    from: u64,
    to: u64,
    step: u64,
) -> Result<Vec<Line>, Error> {
    let step = slots(step);
    let steps = slot_at(to).saturating_sub(slot_at(from)) / step;
    let values = series.len().saturating_mul(steps as usize);
    if values > POINTS {
        return Err(invalid(format!(
            "that is {values} values, and one answer holds {POINTS}: a longer step, a shorter time or fewer things"
        )));
    }
    let shelves = Shelves::new(ctx);
    let mut lines = Vec::new();
    for series in series {
        there_is(ctx, &series.figure)?;
        let place = place_of(ctx, &shelves, &series)?;
        let value = |at: Slot| {
            let Some((shelf, place)) = place else {
                return Ok(None);
            };
            let from = slot_at(from) + at * step;
            let over = shelves.over(shelf, place, from, from + step)?;
            Ok::<_, Error>(over.map(|over| over.value))
        };
        lines.push(Line {
            series,
            values: (0..steps).map(value).collect::<Result<_, _>>()?,
        });
    }
    Ok(lines)
}

fn place_of(
    ctx: &QueryCtx,
    shelves: &Shelves,
    series: &Series,
) -> Result<Option<(ShelfId, usize)>, Error> {
    for (_, shelf) in ON.scan(ctx, ON.prefix_of(&series.figure))? {
        let places = shelves.places(shelf)?;
        let place = places
            .iter()
            .position(|place| (place.figure == series.figure) & (place.thing == series.thing));
        if let Some(place) = place {
            return Ok(Some((shelf, place)));
        }
    }
    Ok(None)
}

fn tried(ctx: &QueryCtx, program: &str, definition: &Definition) -> Tried {
    let now = ctx.env().time;
    match asked::read(ctx, program, definition) {
        Ok(Answered { found, is_whole }) => {
            let values = found.into_iter().map(|(thing, (value, per))| {
                let value = match definition.takes {
                    Takes::Since => shelf::ago(value, now),
                    Takes::Standing | Takes::Growing | Takes::Mean => value,
                };
                (thing, value, per)
            });
            Tried {
                values: values.collect(),
                is_whole,
                trouble: None,
            }
        }
        Err(why) => Tried {
            values: Vec::new(),
            is_whole: false,
            trouble: Some(why.message),
        },
    }
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let [figure, thing @ ..] = path else {
        return Ok(None);
    };
    match figure.as_str() {
        OF_A_PROGRAM => return Ok(Some(thing.join("/"))),
        MOVED => return Ok(Some("What moved yesterday".to_owned())),
        _ => {}
    }
    let titled = named(ctx, figure)?.map(|figure| figure.title);
    Ok(titled.map(|title| match thing {
        [] => title,
        thing => format!("{title}: {}", thing.join("/")),
    }))
}

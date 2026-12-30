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
use crate::words::counted;
use crate::{
    Chart, Counted, DASHBOARD, Definition, EVERY, Figure, FigureId, From, GONE_AFTER, LINES, Line,
    MOVED, OF_A_PROGRAM, Of, POINTS, Query, Reply, SLOWEST, Series, Standing, Takes, Tried,
    at_percentile, dashboards, figure_and_percentile, moved, words,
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
        } => Reply::Lines(lines(ctx, &Shelves::new(ctx), series, from, to, step)?),
        Query::Moved { day, page } => Reply::Moved(moved::on(ctx, day, &page)?),
        Query::Try { program, figure } => Reply::Tried(tried(ctx, &program, &figure).into()),
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
        Query::Dashboards { page } => Reply::Dashboards(dashboards::all(ctx, &page)?),
        Query::Dashboard { dashboard } => Reply::Dashboard(dashboards::one(ctx, dashboard)?),
        Query::DashboardChanges { dashboard, page } => {
            Reply::DashboardChanges(dashboards::changes(ctx, dashboard, &page)?)
        }
        Query::ChartLines {
            chart,
            from,
            to,
            step,
        } => Reply::Lines(chart_lines(ctx, chart, from, to, step)?),
        Query::Compared => Reply::Compared(moved::compared(ctx)?.map(Open::from)),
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

fn named(ctx: &QueryCtx, id: &str) -> Result<Option<Figure>, Error> {
    let (figure, percentile) = figure_and_percentile(id);
    let Some(percentile) = percentile else {
        return whole(ctx, figure);
    };
    let figure = whole(ctx, figure)?.filter(|figure| figure.takes == Takes::Spread);
    Ok(figure.map(|figure| words::percentile_of(figure, percentile)))
}

fn whole(ctx: &QueryCtx, figure: &str) -> Result<Option<Figure>, Error> {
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

/// What `figures` lists one after another. Every figure that takes a spread stands there twice: as it is,
/// and by what the slowest twentieth of it is past.
#[derive(Clone, Copy)]
enum Listed {
    Made,
    ByItself,
    Slowest,
}

fn slowest_of(figure: Figure) -> Option<Figure> {
    let has_a_spread = figure.takes == Takes::Spread;
    has_a_spread.then(|| words::percentile_of(figure, SLOWEST))
}

fn figures(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Open<Figure>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"figures"))?;
    let listed = [
        (0_u8, Listed::Made),
        (1, Listed::ByItself),
        (2, Listed::Slowest),
    ];
    let figures = listing.each(listed, |_, listed, page| match listed {
        Listed::Made => {
            let stood = MADE.range(ctx, page)?;
            Ok(stood.map(|(figure, stood)| made(figure, stood)))
        }
        Listed::ByItself => {
            let counted = Counted::ALL.iter().map(|counted| words::figure(*counted));
            let counted = counted.flat_map(|counted| {
                let slowest = slowest_of(counted.clone());
                std::iter::once(counted).chain(slowest)
            });
            let by_itself: Vec<Figure> =
                words::of_the_rounds().into_iter().chain(counted).collect();
            let listing = page.listing(ctx, PageRequest::scope_of(&"by itself"))?;
            listing.slice(&by_itself)
        }
        Listed::Slowest => {
            let stood = MADE.range(ctx, page)?;
            Ok(stood.filter_map(|(figure, stood)| slowest_of(made(figure, stood))))
        }
    });
    Ok(figures?.map(Open::from))
}

/// Where one thing of a figure stands, and which percentile of it is meant.
#[derive(Clone, Debug)]
struct Stood {
    series: Series,
    shelf: ShelfId,
    place: usize,
    percentile: Option<u8>,
}

impl Stood {
    fn at(self, percentile: u8) -> Stood {
        let Series { figure, thing } = self.series;
        Stood {
            series: Series {
                figure: at_percentile(&figure, percentile),
                thing,
            },
            percentile: Some(percentile),
            ..self
        }
    }

    fn over(&self, shelves: &Shelves, from: Slot, to: Slot) -> Result<Option<u64>, Error> {
        let over = match self.percentile {
            None => shelves.over(self.shelf, self.place, from, to)?,
            Some(percentile) => shelves.under(self.shelf, self.place, percentile, from, to)?,
        };
        Ok(over.map(|over| over.value))
    }

    fn most(&self, shelves: &Shelves, from: Slot, to: Slot) -> Result<Option<u64>, Error> {
        match self.percentile {
            None => shelves.most(self.shelf, self.place, from, to),
            Some(_) => self.over(shelves, from, to),
        }
    }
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
                percentile: None,
            });
        }
    }
    Ok(stood)
}

fn everywhere(ctx: &QueryCtx, shelves: &Shelves, figure: &str) -> Result<Vec<Stood>, Error> {
    let (figure, percentile) = figure_and_percentile(figure);
    let on = ON.scan(ctx, ON.prefix_of(&figure.to_owned()))?;
    let mut all = Vec::new();
    for (_, shelf) in on {
        all.extend(stood(ctx, shelves, shelf, Some(figure))?);
    }
    let all = all.into_iter().map(|stood| match percentile {
        Some(percentile) => stood.at(percentile),
        None => stood,
    });
    Ok(all.collect())
}

fn with_the_slowest(shelves: &Shelves, stood: Vec<Stood>) -> Result<Vec<Stood>, Error> {
    let mut all = Vec::new();
    for one in stood {
        let has_a_spread = shelves.has_a_spread(one.shelf, one.place)?;
        let slowest = has_a_spread.then(|| one.clone().at(SLOWEST));
        all.push(one);
        all.extend(slowest);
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
    for longest_first in [PER_DAY, PER_HOUR, 1] {
        let over = was(shelves, stood, longest_first, 0)?;
        if over.is_some() {
            return Ok(over);
        }
    }
    Ok(None)
}

fn was(shelves: &Shelves, stood: &Stood, span: Slot, ago: Slot) -> Result<Option<u64>, Error> {
    let Some(newest) = shelves.newest(stood.shelf)? else {
        return Ok(None);
    };
    let to = newest.saturating_sub(ago);
    stood.over(shelves, to.saturating_sub(span), to)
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
            let stood = with_the_slowest(&shelves, stood(ctx, &shelves, shelf, None)?)?;
            all.extend(most_first(&shelves, stood)?);
        }
    }
    standings(ctx, &shelves, &all, page, &program)
}

fn there_is(ctx: &QueryCtx, figure: &str) -> Result<Figure, Error> {
    named(ctx, figure)?.ok_or_else(|| {
        not_found(format!(
            "no figure {figure} here: figures lists what there is, and one that takes a spread also goes by its id with @1 to @99 after it"
        ))
    })
}

fn draws(ctx: &QueryCtx, chart: &Chart) -> Result<(), Error> {
    let figure = chart.figure();
    let is_whole = there_is(ctx, figure)?.of == Of::Network;
    let lines = match chart {
        Chart::Things { things, .. } if is_whole => {
            return match things.is_empty() {
                true => Ok(()),
                false => Err(invalid(format!(
                    "{figure} is of the network as a whole, so a chart of it names no things"
                ))),
            };
        }
        Chart::Things { things, .. } => things.len(),
        Chart::Most { how_many, .. } => usize::from(*how_many),
    };
    match (1..=LINES).contains(&lines) {
        true => Ok(()),
        false => Err(invalid(format!(
            "a chart draws 1 to {LINES} things of {figure}, each a line of its own, and this one names {lines}: standings answers what each is called, and most draws whichever are most"
        ))),
    }
}

fn slots(time: u64) -> Slot {
    slot_at(time).max(1)
}

fn most_of(
    ctx: &QueryCtx,
    shelves: &Shelves,
    figure: &str,
    (from, to): (Slot, Slot),
) -> Result<Vec<Series>, Error> {
    let (of, percentile) = figure_and_percentile(figure);
    let is_counted = counted(of).is_some();
    let ago = to.saturating_sub((GONE_AFTER / EVERY) as Slot);
    let mut ranked = Vec::new();
    for (_, shelf) in ON.scan(ctx, ON.prefix_of(&of.to_owned()))? {
        for (at, place) in shelves.places(shelf)?.iter().enumerate() {
            let is_another = place.figure != of;
            if is_another {
                continue;
            }
            let was_there = !is_counted || shelves.something_came(shelf, at, ago, to)?;
            let stood = Stood {
                series: Series {
                    figure: figure.to_owned(),
                    thing: place.thing.clone(),
                },
                shelf,
                place: at,
                percentile,
            };
            let most = stood.most(shelves, from, to)?.filter(|_| was_there);
            ranked.extend(most.map(|most| (Reverse(most), stood.series.thing)));
        }
    }
    ranked.sort();
    let most = ranked.into_iter().map(|(_, thing)| Series {
        figure: figure.to_owned(),
        thing,
    });
    Ok(most.collect())
}

fn chart_lines(
    ctx: &QueryCtx,
    chart: Chart,
    from: u64,
    to: u64,
    step: u64,
) -> Result<Vec<Line>, Error> {
    draws(ctx, &chart)?;
    let shelves = Shelves::new(ctx);
    let series = |figure: &FigureId, thing: String| Series {
        figure: figure.clone(),
        thing,
    };
    let series = match chart {
        Chart::Things { figure, things } if things.is_empty() => {
            vec![series(&figure, String::new())]
        }
        Chart::Things { figure, things } => {
            let things = things.into_iter();
            things.map(|thing| series(&figure, thing)).collect()
        }
        Chart::Most { figure, how_many } => {
            let mut most = most_of(ctx, &shelves, &figure, (slot_at(from), slot_at(to)))?;
            most.truncate(usize::from(how_many));
            most
        }
    };
    lines(ctx, &shelves, series, from, to, step)
}

pub(crate) fn lines(
    ctx: &QueryCtx,
    shelves: &Shelves,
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
    let mut lines = Vec::new();
    for series in series {
        there_is(ctx, &series.figure)?;
        let place = place_of(ctx, shelves, &series)?;
        let value = |at: Slot| {
            let from = slot_at(from) + at * step;
            match &place {
                Some(stood) => stood.over(shelves, from, from + step),
                None => Ok::<_, Error>(None),
            }
        };
        lines.push(Line {
            series,
            values: (0..steps).map(value).collect::<Result<_, _>>()?,
        });
    }
    Ok(lines)
}

pub(crate) fn shows(ctx: &QueryCtx, chart: &Chart) -> Result<(), Error> {
    draws(ctx, chart)?;
    let Chart::Things { figure, things } = chart else {
        return Ok(());
    };
    let shelves = Shelves::new(ctx);
    for thing in things {
        let series = Series {
            figure: figure.clone(),
            thing: thing.clone(),
        };
        if place_of(ctx, &shelves, &series)?.is_none() {
            return Err(not_found(format!(
                "nothing was ever read of {thing} in {figure}: standings answers what each of its things is called"
            )));
        }
    }
    Ok(())
}

fn place_of(ctx: &QueryCtx, shelves: &Shelves, series: &Series) -> Result<Option<Stood>, Error> {
    let (figure, percentile) = figure_and_percentile(&series.figure);
    for (_, shelf) in ON.scan(ctx, ON.prefix_of(&figure.to_owned()))? {
        let places = shelves.places(shelf)?;
        let place = places
            .iter()
            .position(|place| (place.figure == figure) & (place.thing == series.thing));
        if let Some(place) = place {
            return Ok(Some(Stood {
                series: series.clone(),
                shelf,
                place,
                percentile,
            }));
        }
    }
    Ok(None)
}

fn tried(ctx: &QueryCtx, program: &str, definition: &Definition) -> Tried {
    let now = ctx.env().time;
    match asked::read(ctx, program, definition) {
        Ok(Answered { found, is_whole }) => {
            let values = found.into_iter().map(|(thing, amount)| {
                let value = match definition.takes {
                    Takes::Since => shelf::ago(amount.value, now),
                    Takes::Standing | Takes::Growing | Takes::Mean | Takes::Spread => amount.value,
                };
                (thing, value, amount.per)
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
        DASHBOARD => return dashboards::label(ctx, &thing.join("/")),
        _ => {}
    }
    let titled = named(ctx, figure)?.map(|figure| figure.title);
    Ok(titled.map(|title| match thing {
        [] => title,
        thing => format!("{title}: {}", thing.join("/")),
    }))
}

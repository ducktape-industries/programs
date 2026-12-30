//! The dashboards: which charts stand on each, in which order, and what was changed there by whom, with what
//! stood before. The first one comes with metrics. What a chart shows is `queries`' to answer.
use ::program::{
    AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, Range, invalid, not_found, unauthorized,
};
use abi::open::Open;
use ownership_role::operates;
use sentence::say;
use store::{PageRequest, PageResponse};

use crate::sentences::PACK;
use crate::shelf::SWEPT_AT_ONCE;
use crate::state::{Board, CHANGES, DASHBOARDS, LAST_DASHBOARD};
use crate::told::under_its_name;
use crate::{
    Chart, Charted, Counted, Dashboard, DashboardChange, Did, FigureId, Named, SLOWEST, Work,
    at_percentile, figures, own_figure, queries, work,
};

const OF_EACH: u8 = 4;

fn board(ctx: &QueryCtx, dashboard: u32) -> Result<Board, Error> {
    DASHBOARDS.get(ctx, &dashboard)?.ok_or_else(|| {
        not_found(format!(
            "no dashboard {dashboard} here: dashboards lists those there are"
        ))
    })
}

fn of_the_first() -> (String, Vec<Named>) {
    Named::each(&PACK, || say!(speed))
}

fn called(board: &Board) -> (String, Vec<Named>) {
    match &board.title {
        Some(title) => (title.clone(), Vec::new()),
        None => of_the_first(),
    }
}

fn is_its_own(board: &Board, title: &str) -> bool {
    let (ours, also) = of_the_first();
    let mut said = also
        .iter()
        .map(|one| one.title.as_str())
        .chain([ours.as_str()]);
    board.maker.is_none() & said.any(|said| said == title)
}

fn shown((dashboard, board): (u32, Board)) -> Open<Dashboard> {
    let (title, also) = called(&board);
    Open::from(Dashboard {
        dashboard,
        title,
        also,
        maker: board.maker,
        made: board.made,
        charts: board.charts,
    })
}

pub(crate) fn all(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<Dashboard>>, Error> {
    Ok(DASHBOARDS.range(ctx, page)?.map(shown))
}

pub(crate) fn one(ctx: &QueryCtx, dashboard: u32) -> Result<Option<Open<Dashboard>>, Error> {
    let board = DASHBOARDS.get(ctx, &dashboard)?;
    Ok(board.map(|board| shown((dashboard, board))))
}

pub(crate) fn label(ctx: &QueryCtx, number: &str) -> Result<Option<String>, Error> {
    let Ok(dashboard) = number.parse() else {
        return Ok(None);
    };
    let board = DASHBOARDS.get(ctx, &dashboard)?;
    Ok(board.map(|board| called(&board).0))
}

pub(crate) fn changes(
    ctx: &QueryCtx,
    dashboard: u32,
    page: &PageRequest,
) -> Result<PageResponse<Open<DashboardChange>>, Error> {
    board(ctx, dashboard)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("changes", dashboard)))?;
    let whole = CHANGES.prefix_of(&dashboard);
    let answered_from = listing.after().map(<[u8]>::to_vec);
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    let newest_first = Range::new(whole.start, answered_from.or(whole.end))
        .reverse()
        .limit(one_more_says_if_a_page_follows);
    let rows = CHANGES.scan(ctx, newest_first)?.into_iter();
    let rows = rows.map(|(at, change)| (CHANGES.key(&at), change));
    Ok(listing.reply_descending(rows).map(Open::from))
}

fn makes(
    ctx: &ExecCtx,
    title: Option<String>,
    maker: Option<AccountNumber>,
    charts: Vec<Chart>,
) -> Result<u32, Error> {
    let dashboard = LAST_DASHBOARD.get(ctx)?.unwrap_or(0) + 1;
    LAST_DASHBOARD.put(ctx, &dashboard);
    let charts = (1..).zip(charts);
    let charts: Vec<Charted> = charts
        .map(|(number, chart)| Charted { number, chart })
        .collect();
    let board = Board {
        title,
        maker,
        made: ctx.env().time,
        last_chart: charts.len() as u32,
        charts,
        changes: 0,
    };
    DASHBOARDS.put(ctx, &dashboard, &board);
    Ok(dashboard)
}

fn on_the_first() -> Vec<Chart> {
    let most = |figure| Chart::Most {
        figure,
        how_many: OF_EACH,
    };
    let slowest = |counted: Counted| most(at_percentile(counted.name(), SLOWEST));
    vec![
        Chart::Things {
            figure: Counted::BlockPace.name().to_owned(),
            things: Vec::new(),
        },
        most(Counted::BlockTime.name().to_owned()),
        slowest(Counted::OpTime),
        slowest(Counted::QueryTime),
        slowest(Counted::WriteTime),
        slowest(Counted::BlockWork),
    ]
}

pub(crate) fn brings_the_first(ctx: &ExecCtx) -> Result<(), Error> {
    if LAST_DASHBOARD.get(ctx)?.is_none() {
        makes(ctx, None, None, on_the_first())?;
    }
    Ok(())
}

fn titled(title: &str) -> Result<(), Error> {
    match title.trim().is_empty() {
        true => Err(invalid(
            "a dashboard has a title, which people read in the list of them",
        )),
        false => Ok(()),
    }
}

pub(crate) fn make(ctx: &ExecCtx, title: String, charts: Vec<Chart>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    titled(&title)?;
    for chart in &charts {
        queries::shows(ctx, chart)?;
    }
    brings_the_first(ctx)?;
    let dashboard = makes(ctx, Some(title), Some(by), charts)?;
    ctx.set_return_data(abi::encode(&dashboard));
    Ok(())
}

fn changed(ctx: &ExecCtx, dashboard: u32, by: AccountNumber, board: Board, did: Did) {
    let board = Board {
        changes: board.changes + 1,
        ..board
    };
    let change = DashboardChange {
        change: board.changes,
        at: ctx.env().time,
        by,
        did,
    };
    CHANGES.put(ctx, &(dashboard, board.changes), &change);
    DASHBOARDS.put(ctx, &dashboard, &board);
}

pub(crate) fn rename(ctx: &ExecCtx, dashboard: u32, title: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    titled(&title)?;
    let mut board = board(ctx, dashboard)?;
    let (from, _) = called(&board);
    let title = (!is_its_own(&board, &title)).then_some(title);
    if board.title == title {
        return Ok(());
    }
    board.title = title;
    changed(ctx, dashboard, by, board, Did::Renamed { from });
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, dashboard: u32) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let Board { maker, .. } = board(ctx, dashboard)?;
    let may_end = (maker == Some(by)) | operates(ctx, by)?;
    if !may_end {
        let owner = figures::an_owner(ctx)?;
        return Err(unauthorized(match maker {
            Some(maker) => format!(
                "dashboard {dashboard} is ended by account {maker}, who made it, or {owner}. take_chart takes a chart off it"
            ),
            None => format!(
                "dashboard {dashboard} came with metrics, so {owner} ends it. take_chart takes a chart off it"
            ),
        }));
    }
    DASHBOARDS.remove(ctx, &dashboard);
    work::go_on(ctx, Work::SweepChanges { dashboard });
    Ok(())
}

pub(crate) fn sweep(ctx: &ExecCtx, dashboard: u32) -> Result<bool, Error> {
    if DASHBOARDS.get(ctx, &dashboard)?.is_some() {
        return Ok(false);
    }
    let some = CHANGES.prefix_of(&dashboard).limit(SWEPT_AT_ONCE);
    let rows = CHANGES.scan(ctx, some)?;
    let is_all = (rows.len() as u64) < SWEPT_AT_ONCE;
    for (change, _) in rows {
        CHANGES.remove(ctx, &change);
    }
    Ok(!is_all)
}

fn place_of(board: &Board, dashboard: u32, number: u32) -> Result<usize, Error> {
    let place = board.charts.iter().position(|one| one.number == number);
    place.ok_or_else(|| {
        not_found(format!(
            "no chart {number} on dashboard {dashboard}: dashboard answers those that are on it, each with its number"
        ))
    })
}

fn place_before(board: &Board, dashboard: u32, before: Option<u32>) -> Result<usize, Error> {
    match before {
        Some(number) => place_of(board, dashboard, number),
        None => Ok(board.charts.len()),
    }
}

fn taken(board: &mut Board, at: usize) -> (Charted, Option<u32>) {
    let chart = board.charts.remove(at);
    let stood_before = board.charts.get(at).map(|next| next.number);
    (chart, stood_before)
}

pub(crate) fn put(
    ctx: &ExecCtx,
    dashboard: u32,
    chart: Chart,
    before: Option<u32>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut board = board(ctx, dashboard)?;
    queries::shows(ctx, &chart)?;
    let at = place_before(&board, dashboard, before)?;
    let number = board.last_chart + 1;
    board.last_chart = number;
    let chart = Charted { number, chart };
    board.charts.insert(at, chart.clone());
    changed(ctx, dashboard, by, board, Did::Put { chart });
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

pub(crate) fn move_to(
    ctx: &ExecCtx,
    dashboard: u32,
    number: u32,
    to: Option<u32>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut board = board(ctx, dashboard)?;
    let at = place_of(&board, dashboard, number)?;
    place_before(&board, dashboard, to)?;
    let (chart, before) = taken(&mut board, at);
    let stays = (to == before) | (to == Some(number));
    if stays {
        return Ok(());
    }
    let at = place_before(&board, dashboard, to)?;
    board.charts.insert(at, chart.clone());
    changed(ctx, dashboard, by, board, Did::Moved { chart, before });
    Ok(())
}

pub(crate) fn take(ctx: &ExecCtx, dashboard: u32, number: u32) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut board = board(ctx, dashboard)?;
    let at = place_of(&board, dashboard, number)?;
    let (chart, before) = taken(&mut board, at);
    changed(ctx, dashboard, by, board, Did::Took { chart, before });
    Ok(())
}

fn goes_on_under(chart: Chart, from: &ProgramId, to: &ProgramId) -> Chart {
    let figure = |figure: FigureId| match figure.strip_prefix(&own_figure(from, "")) {
        Some(word) => own_figure(to, word),
        None => figure,
    };
    match chart {
        Chart::Things { figure: of, things } => {
            let things = things.into_iter();
            let things = things.map(|thing| under_its_name(thing, from, to));
            Chart::Things {
                figure: figure(of),
                things: things.collect(),
            }
        }
        Chart::Most {
            figure: of,
            how_many,
        } => Chart::Most {
            figure: figure(of),
            how_many,
        },
    }
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &ProgramId, to: &ProgramId) -> Result<(), Error> {
    for (dashboard, board) in DASHBOARDS.all(ctx)? {
        let charts = board.charts.iter().cloned();
        let charts = charts.map(|Charted { number, chart }| Charted {
            number,
            chart: goes_on_under(chart, from, to),
        });
        let charts: Vec<Charted> = charts.collect();
        if charts != board.charts {
            DASHBOARDS.put(ctx, &dashboard, &Board { charts, ..board });
        }
    }
    Ok(())
}

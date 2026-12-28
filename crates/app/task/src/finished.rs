//! What was finished for an account in the last day, as a panel with a look of its own: how many, a bar
//! for each hour of it, and the last of them.
use ::program::{Error, QueryCtx};
use abi::open::{Later, Open};
use notifications_contract::{
    Panel, PanelAt, PanelDrawn, PanelFrame, PanelGraph, PanelGroup, PanelInk, PanelMark,
    PanelPiece, PanelRoom, PanelRow, PanelStyle, PanelTone, PanelTongue, PanelWay, PanelsFor,
};

use crate::TaskRow;
use crate::panels::{progress, row, shown};

const HOUR: u64 = 60 * 60 * 1000;
const HOURS: usize = 24;
const TITLE: &str = "Done";
const TITLE_IN_KOREAN: &str = "끝난 일";
const LISTED: usize = 5;

/// None on a day nothing was.
pub(crate) fn panel(ctx: &QueryCtx, of: PanelsFor) -> Result<Option<Panel>, Error> {
    let now = ctx.env().time;
    let since = now.saturating_sub(HOUR * HOURS as u64);
    let finished = crate::rules::done_since(ctx, of.account, since)?;
    if finished.is_empty() {
        return Ok(None);
    }
    let mut hours = vec![0u32; HOURS];
    for (_, at) in &finished {
        let ago = usize::try_from(now.saturating_sub(*at) / HOUR).unwrap_or(HOURS);
        hours[HOURS - 1 - ago.min(HOURS - 1)] += 1;
    }
    let mut last = Vec::new();
    for (id, _) in finished.iter().take(LISTED.max(of.rows.into())) {
        last.extend(shown(ctx, *id, of.account)?);
    }
    let rows = last.iter().take(of.rows.into()).map(|task| {
        Open::from(PanelRow {
            who: task.owner,
            ..row(ctx, task, PanelMark::Done)
        })
    });
    let count = finished.len().to_string();
    Ok(Some(Panel {
        name: "finished".into(),
        title: TITLE.into(),
        room: PanelRoom::Square,
        rows: rows.collect(),
        link: ducklink::path(&ctx.env().program, &[]),
        titles: Later(PanelTongue::korean(TITLE_IN_KOREAN)),
        about: Later(None),
        progress: Later(Some(progress())),
        drawn: Later(drawn(ctx, &count, &hours, &last)),
        count: Some(count),
    }))
}

fn drawn(ctx: &QueryCtx, count: &str, hours: &[u32], last: &[TaskRow]) -> Vec<Open<PanelDrawn>> {
    let in_korean = PanelTongue::korean(TITLE_IN_KOREAN);
    let title = PanelPiece::said(TITLE, in_korean, PanelStyle::sized(13).bold().quiet());
    let number = |size: u8| PanelPiece::words(count, PanelStyle::sized(size).bold());
    let graph = PanelPiece::Graph {
        values: hours.to_vec(),
        how: PanelGraph::Bars,
        ink: PanelInk::of(PanelTone::Accent),
    };
    let in_korean = PanelTongue::korean("지난 하루 동안");
    let day = PanelPiece::said("in the last day", in_korean, PanelStyle::sized(11).quiet());
    let whole = vec![title.clone(), number(36), day.clone(), graph.clone()];
    let small = PanelPiece::down(2, whole.clone());
    let listed = |many: usize, lines: u8| -> Vec<PanelPiece> {
        let tasks = last.iter().take(many);
        tasks.map(|task| listed(ctx, task, lines)).collect()
    };
    let side = |of: Vec<PanelPiece>, gap: u8| {
        PanelPiece::Group(PanelGroup {
            gap,
            fills: true,
            ..PanelGroup::along(PanelWay::Down, of)
        })
    };
    let medium = PanelPiece::across(16, vec![side(whole, 2), side(listed(3, 2), 9)]);
    let head = PanelPiece::Group(PanelGroup {
        gap: 6,
        at: PanelAt::End,
        ..PanelGroup::along(PanelWay::Across, vec![number(36), day])
    });
    let mut large = vec![title, head, graph];
    large.extend(listed(LISTED, 1));
    let middle = PanelPiece::Group(PanelGroup {
        at: PanelAt::Middle,
        ..PanelGroup::along(
            PanelWay::Down,
            vec![
                PanelPiece::words("✓", PanelStyle::sized(14).bold()),
                number(20),
            ],
        )
    });
    let line = |style: PanelStyle| {
        let in_korean = PanelTongue::korean(format!("{count}개 끝남"));
        PanelPiece::said(format!("{count} done"), in_korean, style)
    };
    let newest = last.first().map(|task| {
        let two = PanelStyle {
            lines: 2,
            ..PanelStyle::sized(14)
        };
        PanelPiece::words(&task.title, two)
    });
    let strip = [line(PanelStyle::sized(14).bold())];
    let strip = strip.into_iter().chain(newest).collect();
    vec![
        PanelDrawn::of(PanelFrame::Small, small),
        PanelDrawn::of(PanelFrame::Medium, medium),
        PanelDrawn::of(PanelFrame::Large, PanelPiece::down(8, large)),
        PanelDrawn::of(PanelFrame::Circle, middle),
        PanelDrawn::of(PanelFrame::Strip, PanelPiece::down(1, strip)),
        PanelDrawn::of(PanelFrame::Line, line(PanelStyle::sized(14))),
    ]
}

/// One task by who did it, which opens it.
fn listed(ctx: &QueryCtx, task: &TaskRow, lines: u8) -> PanelPiece {
    let face = task
        .owner
        .map(|account| PanelPiece::Face { account, side: 18 });
    let title = PanelPiece::words(
        &task.title,
        PanelStyle {
            lines,
            ..PanelStyle::sized(13)
        },
    );
    let said = PanelPiece::across(8, face.into_iter().chain([title]).collect());
    match ducklink::path(&ctx.env().program, &[&task.id.to_string()]) {
        Some(link) => PanelPiece::Opens {
            link,
            of: said.into(),
        },
        None => said,
    }
}

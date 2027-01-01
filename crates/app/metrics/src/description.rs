//! What each op says of itself where somebody is asked to sign it or reads what was done.
use describe::{Description, Field, Value, field};

use crate::{Chart, Counts, Definition, Op, Source, Tally, Work};

fn read_from(source: &Source) -> [Field; 2] {
    [
        field("asked", Value::text(&source.query)),
        field("at", Value::text(&source.at)),
    ]
}

fn piece(work: &Work) -> (&'static str, Vec<Field>) {
    match work {
        Work::Round => ("Begin a round of readings", Vec::new()),
        Work::Unread { .. } => ("Say how long ago each source was read", Vec::new()),
        Work::Read { figure, .. } => ("Read a figure", vec![field("figure", Value::text(figure))]),
        Work::Changes => ("Find which programs changed", Vec::new()),
        Work::Look { program } => (
            "Ask a program which figures it says of itself",
            vec![field("program", Value::text(program))],
        ),
        Work::Compare => ("Lay a day beside the days before", Vec::new()),
        Work::Sweep { shelf } => (
            "Take out what was kept of a figure that ended",
            vec![field("shelf", Value::count(u64::from(*shelf)))],
        ),
        Work::SweepChanges { dashboard } => (
            "Take out what was changed on a dashboard that ended",
            on(*dashboard, Vec::new()),
        ),
    }
}

fn counted(node: Option<&Counts>, halo: Option<&Counts>) -> (&'static str, Vec<Field>) {
    let told = |counts: Option<&Counts>| counts.map_or(0, |counts| counts.told.len() as u64);
    let fields = vec![
        field("things its computer counted", Value::count(told(node))),
        field("things its halo counted", Value::count(told(halo))),
    ];
    ("Tell what a computer counted", fields)
}

fn drawn(chart: &Chart) -> Vec<Field> {
    let things = match chart {
        Chart::Things { things, .. } if things.is_empty() => {
            field("of", Value::text("the workspace as a whole"))
        }
        Chart::Things { things, .. } => field("of", Value::text(things.join(", "))),
        Chart::Most { how_many, .. } => {
            field("of those that are most", Value::count(u64::from(*how_many)))
        }
    };
    vec![field("figure", Value::text(chart.figure())), things]
}

fn on(dashboard: u32, more: Vec<Field>) -> Vec<Field> {
    let on = field("dashboard", Value::count(u64::from(dashboard)));
    std::iter::once(on).chain(more).collect()
}

fn stands(before: Option<u32>) -> Field {
    match before {
        Some(before) => field("before chart", Value::count(u64::from(before))),
        None => field("where", Value::text("last")),
    }
}

pub fn describe(op: &Op) -> Description {
    let (title, fields) = match op {
        Op::Define { program, figure } => {
            let Definition {
                title,
                meaning,
                source,
                ..
            } = figure;
            let mut fields = vec![
                field("figure", Value::text(title)),
                field("which is", Value::text(meaning)),
                field("read from", Value::text(program)),
            ];
            fields.extend(read_from(source));
            ("Make a figure of what a program answers", fields)
        }
        Op::Reword {
            figure,
            title,
            meaning,
            ..
        } => {
            let fields = vec![
                field("figure", Value::text(figure)),
                field("called", Value::text(title)),
                field("which is", Value::text(meaning)),
            ];
            ("Put other words on a figure", fields)
        }
        Op::Mend { figure, source } => {
            let mut fields = vec![field("figure", Value::text(figure))];
            fields.extend(read_from(source));
            ("Say where a figure stands now", fields)
        }
        Op::End { figure } => (
            "End a figure, and what was kept of it",
            vec![field("figure", Value::text(figure))],
        ),
        Op::Work { work } => piece(work),
        Op::WorkRefused { work, refused } => {
            let (piece, mut fields) = piece(work);
            fields.insert(0, field("which was to", Value::text(piece)));
            fields.push(field("since", Value::text(&refused.refusal.sentence)));
            ("Go on past work that was refused", fields)
        }
        Op::Tell { node, halo } => counted(node.as_ref(), halo.as_ref()),
        Op::Tally { tally } => {
            let Tally { node, halo, .. } = tally.read().unwrap_or_default();
            counted(node.as_ref(), halo.as_ref())
        }
        Op::MakeDashboard { title, charts } => {
            let called = field("called", Value::text(title));
            let charts = charts.iter().flat_map(drawn);
            let fields = std::iter::once(called).chain(charts).collect();
            ("Make a dashboard", fields)
        }
        Op::RenameDashboard { dashboard, title } => (
            "Call a dashboard something else",
            on(*dashboard, vec![field("called", Value::text(title))]),
        ),
        Op::EndDashboard { dashboard } => (
            "End a dashboard, and what was changed on it",
            on(*dashboard, Vec::new()),
        ),
        Op::PutChart {
            dashboard,
            chart,
            before,
        } => {
            let mut fields = drawn(chart);
            fields.push(stands(*before));
            ("Put a chart on a dashboard", on(*dashboard, fields))
        }
        Op::MoveChart {
            dashboard,
            number,
            before,
        } => {
            let chart = field("chart", Value::count(u64::from(*number)));
            (
                "Move a chart of a dashboard",
                on(*dashboard, vec![chart, stands(*before)]),
            )
        }
        Op::TakeChart { dashboard, number } => {
            let chart = field("chart", Value::count(u64::from(*number)));
            ("Take a chart off a dashboard", on(*dashboard, vec![chart]))
        }
    };
    Description {
        title: title.to_owned(),
        fields,
    }
}

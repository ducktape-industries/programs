//! What each op says of itself where somebody is asked to sign it or reads what was done.
use describe::{Description, Field, Value, field};

use crate::{Counts, Definition, Op, Source, Tally, Work};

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
    }
}

fn counted(node: Option<&Counts>, halo: Option<&Counts>) -> (&'static str, Vec<Field>) {
    let told = |counts: Option<&Counts>| counts.map_or(0, |counts| counts.told.len() as u64);
    let fields = vec![
        field("things its node counted", Value::count(told(node))),
        field("things its halo counted", Value::count(told(halo))),
    ];
    ("Tell what a computer counted", fields)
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
    };
    Description {
        title: title.to_owned(),
        fields,
    }
}

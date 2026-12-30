//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema. Each works as it stands where `forge` runs.
use abi::open::Open;
use scheduler_contract::RunRefused;
use store::PageRequest;
use store::labels::LinkPreviews;

use crate::{
    Chart, Count, Counted, Counts, DAY, Definition, HOUR, Kind, Of, Op, Query, Series, Source,
    Spreads, Takes, Tally, Told, Unit, Work,
};

const FORGE: &str = "ducktape-industries/forge";
const BRANCHES: &str = "17";
const MONDAY: u64 = 1_797_811_200_000;

fn source(limit: u32) -> Source {
    Source {
        query: format!(r#"{{"repos":{{"page":{{"limit":{limit}}}}}}}"#),
        at: "/repos/page/items/*/repo/refs_count".into(),
        thing: Some("/repos/page/items/*/name".into()),
        per: None,
    }
}

fn branches() -> Definition {
    let repository = Kind {
        name: "repository".into(),
        title: "Repositories".into(),
        also: Vec::new(),
    };
    Definition {
        title: "Branches and tags".into(),
        meaning: "How many branches and tags each repository holds.".into(),
        also: Vec::new(),
        unit: Unit::Count,
        of: Of::Things(repository),
        takes: Takes::Standing,
        source: source(500),
    }
}

fn refused() -> RunRefused {
    RunRefused {
        entry: 41,
        refusal: abi::Refusal::new("out_of_fuel", "the run used all the fuel it had"),
    }
}

pub(crate) fn define() -> Op {
    Op::Define {
        program: FORGE.into(),
        figure: branches(),
    }
}

pub(crate) fn reword() -> Op {
    Op::Reword {
        figure: BRANCHES.into(),
        title: "Branches".into(),
        meaning: "How many branches each repository holds, its tags among them.".into(),
        also: Vec::new(),
    }
}

pub(crate) fn mend() -> Op {
    Op::Mend {
        figure: BRANCHES.into(),
        source: source(100),
    }
}

pub(crate) fn end() -> Op {
    Op::End {
        figure: BRANCHES.into(),
    }
}

pub(crate) fn work() -> Op {
    Op::Work { work: Work::Round }
}

pub(crate) fn work_refused() -> Op {
    Op::WorkRefused {
        work: Work::Read {
            round: 5_992_704,
            figure: BRANCHES.into(),
        },
        refused: refused(),
    }
}

fn counted() -> Tally {
    let count = |of, total, per| Count { of, total, per };
    let placed = Told {
        program: Some(FORGE.into()),
        part: Some("merge_ask".into()),
        counts: vec![
            count(Counted::Ops, 1_204, None),
            count(Counted::OpsRefused, 7, None),
            count(Counted::OpTime, 902_113, Some(1_204)),
        ],
    };
    let free = count(Counted::DiskFree, 289_910_292_480, None);
    let since = |began, told| Some(Counts { began, told });
    Tally {
        node: since(MONDAY, vec![placed]),
        halo: since(MONDAY + HOUR, vec![Told::itself(vec![free])]),
        spreads: vec![Spreads {
            of: Counted::OpTime,
            program: Some(FORGE.into()),
            part: Some("merge_ask".into()),
            buckets: vec![(75, 1_180), (76, 11), (105, 13)],
        }],
    }
}

pub(crate) fn tell() -> Op {
    let Tally { node, halo, .. } = counted();
    Op::Tell { node, halo }
}

pub(crate) fn tally() -> Op {
    Op::Tally {
        tally: Open::of(&counted()),
    }
}

pub(crate) fn figures() -> Query {
    Query::Figures {
        page: PageRequest::first(50),
    }
}

pub(crate) fn figure() -> Query {
    Query::Figure {
        figure: BRANCHES.into(),
    }
}

pub(crate) fn standings() -> Query {
    Query::Standings {
        figure: Counted::BlockTime.name().into(),
        things: Vec::new(),
        page: PageRequest::first(50),
    }
}

pub(crate) fn program() -> Query {
    Query::Program {
        program: FORGE.into(),
        page: PageRequest::first(50),
    }
}

pub(crate) fn lines() -> Query {
    Query::Lines {
        series: vec![Series {
            figure: Counted::BlockPace.name().into(),
            thing: String::new(),
        }],
        from: MONDAY,
        to: MONDAY + DAY,
        step: HOUR,
    }
}

pub(crate) fn moved() -> Query {
    Query::Moved {
        day: None,
        page: PageRequest::first(20),
    }
}

pub(crate) fn compared() -> Query {
    Query::Compared
}

pub(crate) fn try_it() -> Query {
    Query::Try {
        program: FORGE.into(),
        figure: branches(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: vec![vec![BRANCHES.into()]],
        page: PageRequest::first(20),
    })
}

const SPEED: u32 = 1;

fn busiest() -> Chart {
    Chart::Most {
        figure: Counted::BlockTime.name().into(),
        how_many: 4,
    }
}

pub(crate) fn make_dashboard() -> Op {
    Op::MakeDashboard {
        title: "Code on its way".into(),
        charts: vec![busiest()],
    }
}

pub(crate) fn rename_dashboard() -> Op {
    Op::RenameDashboard {
        dashboard: SPEED,
        title: "How fast it goes".into(),
    }
}

pub(crate) fn end_dashboard() -> Op {
    Op::EndDashboard { dashboard: 2 }
}

pub(crate) fn put_chart() -> Op {
    Op::PutChart {
        dashboard: SPEED,
        chart: busiest(),
        before: None,
    }
}

pub(crate) fn move_chart() -> Op {
    Op::MoveChart {
        dashboard: SPEED,
        number: 3,
        before: Some(1),
    }
}

pub(crate) fn take_chart() -> Op {
    Op::TakeChart {
        dashboard: SPEED,
        number: 3,
    }
}

pub(crate) fn dashboards() -> Query {
    Query::Dashboards {
        page: PageRequest::first(50),
    }
}

pub(crate) fn dashboard() -> Query {
    Query::Dashboard { dashboard: SPEED }
}

pub(crate) fn dashboard_changes() -> Query {
    Query::DashboardChanges {
        dashboard: SPEED,
        page: PageRequest::first(20),
    }
}

pub(crate) fn chart_lines() -> Query {
    Query::ChartLines {
        chart: busiest(),
        from: MONDAY,
        to: MONDAY + DAY,
        step: HOUR,
    }
}

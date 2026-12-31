//! What people read of what the computers count, in English and each language `pack` brings.
use figures_trait::Worded;
use sentence::say;

use crate::sentences::PACK;
use crate::{
    Counted, Figure, From, Kind, Named, Of, SILENT, STOOD, Takes, Tongue, UNREAD, Unit, Whose,
    at_percentile,
};

pub(crate) const OF_THE_ROUNDS: [&str; 3] = [UNREAD, SILENT, STOOD];

macro_rules! words {
    ($($counted:ident $title:ident $means:ident)*) => {
        fn said(counted: Counted) -> Worded {
            match counted {
                $(Counted::$counted => Tongue::each(&PACK, || (say!($title), say!($means))),)*
            }
        }
    };
}

words! {
    BlockPace blocks_a_minute blocks_a_minute_means
    BlockBehind behind_now behind_now_means
    BlockWork work_a_block work_a_block_means
    SignedBehind signed_behind signed_behind_means
    DiskFree disk_free disk_free_means
    BlobsKept blobs_kept blobs_kept_means
    BlobsLeft blobs_to_free blobs_to_free_means
    OpenAsks asks_open asks_open_means
    BlockTime block_time block_time_means
    StateTime state_time state_time_means
    Stored stored stored_means
    Rows rows rows_means
    Ops ops ops_means
    OpsRefused ops_refused ops_refused_means
    OpTime op_time op_time_means
    RowsAdded rows_added rows_added_means
    RowsWritten rows_written rows_written_means
    RowsDeleted rows_deleted rows_deleted_means
    Queries queries queries_means
    QueriesCut queries_cut_off queries_cut_off_means
    QueryTime query_time query_time_means
    Memory memory memory_means
    PlacedRuns placed_runs placed_runs_means
    PlacedRefused placed_runs_refused placed_runs_refused_means
    Links links links_means
    LinksRelayed links_relayed links_relayed_means
    LinksLost links_lost links_lost_means
    WriteTime write_time write_time_means
    QueriesByName queries_by_name queries_by_name_means
    QueryWork query_work query_work_means
    HaloBehind halo_behind halo_behind_means
    HaloStarted halo_started halo_started_means
    LinksBroken links_broken links_broken_means
    BytesReceived bytes_received bytes_received_means
    BytesSent bytes_sent bytes_sent_means
    RoundTrip round_trip round_trip_means
    HeadsBegun followed_anew followed_anew_means
    PlacedAsks placed_asks placed_asks_means
    PlacedAsksRefused placed_asks_refused placed_asks_refused_means
    PlacedAskTime placed_ask_time placed_ask_time_means
    PlacedAsksWaiting placed_asks_waiting placed_asks_waiting_means
    PlacedAskLongest placed_ask_longest placed_ask_longest_means
    MemoryUsed memory_used memory_used_means
    MemoryLeft memory_left memory_left_means
}

fn kind(name: &str, (title, also): (String, Vec<Named>)) -> Kind {
    let name = name.to_owned();
    Kind { name, title, also }
}

fn of(counted: Counted) -> Of {
    match counted {
        Counted::BlockPace => Of::Network,
        Counted::SignedBehind => Of::Computers,
        Counted::Ops | Counted::OpsRefused | Counted::OpTime => {
            Of::Parts(kind("op", Named::each(&PACK, || say!(parts_ops))))
        }
        Counted::QueriesByName | Counted::QueryWork => {
            Of::Parts(kind("query", Named::each(&PACK, || say!(parts_queries))))
        }
        Counted::RowsAdded | Counted::RowsWritten | Counted::RowsDeleted => {
            Of::Parts(kind("table", Named::each(&PACK, || say!(parts_tables))))
        }
        counted => match counted.whose() {
            Whose::Its => Of::Computers,
            Whose::OnIt => Of::Parts(kind("ask", Named::each(&PACK, || say!(parts_asks)))),
            Whose::Everyones | Whose::AnyOnes => Of::Programs,
        },
    }
}

/// What a figure that comes by itself counts and is of, where it comes from, and what it is called.
struct Known {
    name: &'static str,
    unit: Unit,
    of: Of,
    takes: Takes,
    from: From,
    said: Worded,
}

impl Known {
    fn figure(self) -> Figure {
        let (title, meaning, also) = self.said;
        Figure {
            figure: self.name.to_owned(),
            title,
            meaning,
            also,
            unit: self.unit,
            of: self.of,
            takes: self.takes,
            from: self.from,
            trouble: None,
            changed: None,
        }
    }
}

pub(crate) fn figure(counted: Counted) -> Figure {
    let known = Known {
        name: counted.name(),
        unit: counted.unit(),
        of: of(counted),
        takes: counted.takes(),
        from: From::Computers,
        said: said(counted),
    };
    known.figure()
}

pub(crate) fn percentile_of(figure: Figure, percentile: u8) -> Figure {
    let n = percentile.to_string();
    let said = || (say!(percentile, n = &n), say!(percentile_means, n = &n));
    let (title, meaning, tongues) = Tongue::each(&PACK, said);
    let called = |of: &str, title: &str| format!("{of} {title}");
    let explained = |meaning: &str, of: &str| format!("{meaning} {of}");
    let also = figure.also.into_iter().map(|of| {
        let known = tongues.iter().find(|tongue| tongue.tag == of.tag);
        let (title, meaning) =
            known.map_or((&title, &meaning), |known| (&known.title, &known.meaning));
        Tongue {
            title: called(&of.title, title),
            meaning: explained(meaning, &of.meaning),
            tag: of.tag,
        }
    });
    Figure {
        also: also.collect(),
        figure: at_percentile(&figure.figure, percentile),
        title: called(&figure.title, &title),
        meaning: explained(&meaning, &figure.meaning),
        ..figure
    }
}

fn of_a_round(name: &'static str, of: Of, said: Worded) -> Figure {
    let known = Known {
        name,
        unit: Unit::Microseconds,
        of,
        takes: Takes::Standing,
        from: From::Rounds,
        said,
    };
    known.figure()
}

pub(crate) fn of_the_rounds() -> [Figure; OF_THE_ROUNDS.len()] {
    let figures = kind("figure", Named::each(&PACK, || say!(figures)));
    let unread = Tongue::each(&PACK, || (say!(unread_for), say!(unread_for_means)));
    let silent = Tongue::each(&PACK, || (say!(silent_for), say!(silent_for_means)));
    let stood = Tongue::each(&PACK, || (say!(stood_still), say!(stood_still_means)));
    [
        of_a_round(UNREAD, Of::Things(figures), unread),
        of_a_round(SILENT, Of::Computers, silent),
        of_a_round(STOOD, Of::Network, stood),
    ]
}

pub(crate) fn counted(figure: &str) -> Option<Counted> {
    let mut all = Counted::ALL.iter().copied();
    all.find(|counted| counted.name() == figure)
}

pub(crate) fn comes_by_itself(figure: &str) -> bool {
    counted(figure).is_some() | OF_THE_ROUNDS.contains(&figure)
}

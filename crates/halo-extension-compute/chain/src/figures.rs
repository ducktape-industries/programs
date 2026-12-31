//! Which of what compute answers is worth following over time: how many runs wait for a computer, how
//! long they wait by turn, and what each computer uses and has left for builds.
use figures_trait::{
    Definition, Figures, Kind, Named, Of, Own, Source, Takes, Tongue, Unit, Worded,
};
use sentence::say;

use crate::Compute;
use crate::sentences::PACK;

fn own(word: &str, worded: Worded, unit: Unit, of: Of, takes: Takes, source: Source) -> Own {
    let (title, meaning, also) = worded;
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit,
            of,
            takes,
            source,
        },
    }
}

fn used(word: &str, worded: Worded, unit: Unit, takes: Takes, field: &str) -> Own {
    let source = Source {
        query: r#"{"uses":{"page":{"limit":100}}}"#.to_owned(),
        at: format!("/uses/items/*/{field}"),
        thing: Some("/uses/items/*/computer".to_owned()),
        per: None,
    };
    own(word, worded, unit, Of::Computers, takes, source)
}

fn longest_wait() -> Own {
    let wait = Tongue::each(&PACK, || (say!(longest_wait), say!(longest_wait_means)));
    let (title, also) = Named::each(&PACK, || say!(turns));
    own(
        "longest-wait",
        wait,
        Unit::Microseconds,
        Of::Things(Kind {
            name: "turn".to_owned(),
            title,
            also,
        }),
        Takes::Since,
        Source {
            query: r#""longest_waits""#.to_owned(),
            at: "/longest_waits/*/since".to_owned(),
            thing: Some("/longest_waits/*/turn".to_owned()),
            per: None,
        },
    )
}

impl Figures for Compute {
    fn figures() -> Vec<Own> {
        let waiting = Tongue::each(&PACK, || (say!(runs_waiting), say!(runs_waiting_means)));
        let line = Source {
            query: r#""how_many_wait""#.to_owned(),
            at: "/how_many_wait".to_owned(),
            thing: None,
            per: None,
        };
        let free = Tongue::each(&PACK, || (say!(disk_free), say!(disk_free_means)));
        let disks = Source {
            query: r#"{"disks":{"page":{"limit":100}}}"#.to_owned(),
            at: "/disks/items/*/free".to_owned(),
            thing: Some("/disks/items/*/node".to_owned()),
            per: None,
        };
        let cpu = Tongue::each(&PACK, || (say!(cpu_time), say!(cpu_time_means)));
        let memory = Tongue::each(&PACK, || (say!(memory_used), say!(memory_used_means)));
        let disk = Tongue::each(&PACK, || (say!(disk_used), say!(disk_used_means)));
        let room = Tongue::each(&PACK, || (say!(disk_room), say!(disk_room_means)));
        let each = Of::Computers;
        vec![
            own(
                "runs-waiting",
                waiting,
                Unit::Count,
                Of::Network,
                Takes::Standing,
                line,
            ),
            used(
                "cpu-time",
                cpu,
                Unit::Microseconds,
                Takes::Growing,
                "cpu_us",
            ),
            used(
                "memory-used",
                memory,
                Unit::Bytes,
                Takes::Standing,
                "memory",
            ),
            used("disk-used", disk, Unit::Bytes, Takes::Standing, "disk"),
            used(
                "build-disk-room",
                room,
                Unit::Bytes,
                Takes::Standing,
                "disk_room",
            ),
            own(
                "build-disk-free",
                free,
                Unit::Bytes,
                each,
                Takes::Standing,
                disks,
            ),
            longest_wait(),
        ]
    }
}

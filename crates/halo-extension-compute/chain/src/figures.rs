//! Which of what compute answers is worth following over time: how many runs wait for a computer, and how
//! much disk each computer that takes them has free.
use figures_trait::{Definition, Figures, Of, Own, Source, Takes, Tongue, Unit, Worded};
use sentence::say;

use crate::Compute;
use crate::sentences::PACK;

fn standing(word: &str, (title, meaning, also): Worded, unit: Unit, of: Of, source: Source) -> Own {
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit,
            of,
            takes: Takes::Standing,
            source,
        },
    }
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
        vec![
            standing("runs-waiting", waiting, Unit::Count, Of::Network, line),
            standing("build-disk-free", free, Unit::Bytes, Of::Computers, disks),
        ]
    }
}

//! Which of what forge answers is worth following over time: in each repository, how long a change waits to be merged,
//! and how long the commit a merge would make is tested. A line fills when changes come faster than their tests end.
use figures_trait::{Definition, Kind, Named, Of, Own, Source, Takes, Tongue, Unit, Worded};
use sentence::say;

use crate::sentences::PACK;

fn of_a_repository(word: &str, took: &str, (title, meaning, also): Worded) -> Own {
    let (repositories, others) = Named::each(&PACK, || say!(repositories));
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Microseconds,
            of: Of::Things(Kind {
                name: "repository".to_owned(),
                title: repositories,
                also: others,
            }),
            takes: Takes::Spread,
            source: Source {
                query: r#"{"merge_times":{"page":{"limit":500}}}"#.to_owned(),
                at: format!("/merge_times/items/*/took/{took}/us"),
                thing: Some("/merge_times/items/*/repo".to_owned()),
                per: Some(format!("/merge_times/items/*/took/{took}/spread")),
            },
        },
    }
}

pub(crate) fn own() -> Vec<Own> {
    let waited = Tongue::each(&PACK, || (say!(merge_wait), say!(merge_wait_means)));
    let tested = Tongue::each(&PACK, || (say!(merge_test), say!(merge_test_means)));
    vec![
        of_a_repository("merge-wait", "waited", waited),
        of_a_repository("merge-test", "tested", tested),
    ]
}

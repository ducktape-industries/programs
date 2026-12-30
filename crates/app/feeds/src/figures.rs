//! Which of what feeds answers is worth following over time: how far a feed is behind.
use figures_trait::{Definition, Figures, Kind, Named, Of, Own, Source, Takes, Tongue, Unit};
use sentence::say;

use crate::Feeds;
use crate::sentences::PACK;

/// It is of the feeds that are behind, so a feed that is read again has no value, which is as good as 0.
fn looks_behind() -> Definition {
    let words = || (say!(looks_behind), say!(looks_behind_means));
    let (title, meaning, also) = Tongue::each(&PACK, words);
    let (feeds, feeds_also) = Named::each(&PACK, || say!(feeds));
    Definition {
        title,
        meaning,
        also,
        unit: Unit::Count,
        of: Of::Things(Kind {
            name: "feed".to_owned(),
            title: feeds,
            also: feeds_also,
        }),
        takes: Takes::Standing,
        source: Source {
            query: r#"{"behind": {"page": {"limit": 500}}}"#.to_owned(),
            at: "/feeds/items/*/behind".to_owned(),
            thing: Some("/feeds/items/*/name".to_owned()),
            per: None,
        },
    }
}

impl Figures for Feeds {
    fn figures() -> Vec<Own> {
        vec![Own {
            word: "looks-behind".to_owned(),
            figure: looks_behind(),
        }]
    }
}

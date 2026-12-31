//! The computers that keep a crash nobody has read, as a figure, so that somebody can be woken.
use figures_trait::{Definition, Figures, Of, Own, Source, Takes, Tongue, Unit};
use sentence::say;

use crate::Crashes;
use crate::sentences::PACK;

impl Figures for Crashes {
    fn figures() -> Vec<Own> {
        let words = || (say!(crashes_unread), say!(crashes_unread_means));
        let (title, meaning, also) = Tongue::each(&PACK, words);
        let source = Source {
            query: r#""unread""#.to_owned(),
            at: "/unread".to_owned(),
            thing: None,
            per: None,
        };
        vec![Own {
            word: "unread".to_owned(),
            figure: Definition {
                title,
                meaning,
                also,
                unit: Unit::Count,
                of: Of::Network,
                takes: Takes::Standing,
                source,
            },
        }]
    }
}

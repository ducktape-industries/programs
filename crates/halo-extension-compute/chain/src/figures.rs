//! Which of what compute answers is worth following over time: how many runs wait for a computer.
use figures_trait::{Definition, Figures, Of, Own, Source, Takes, Tongue, Unit};
use sentence::say;

use crate::Compute;
use crate::sentences::PACK;

impl Figures for Compute {
    fn figures() -> Vec<Own> {
        let said = Tongue::each(&PACK, || (say!(runs_waiting), say!(runs_waiting_means)));
        let (title, meaning, also) = said;
        let source = Source {
            query: r#""how_many_wait""#.to_owned(),
            at: "/how_many_wait".to_owned(),
            thing: None,
            per: None,
        };
        vec![Own {
            word: "runs-waiting".to_owned(),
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

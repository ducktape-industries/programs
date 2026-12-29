//! Which of what subscriptions answers is worth following over time: how what was asked of each program
//! went.
use figures_trait::{Definition, Figures, Of, Own, Source, Takes, Tongue, Unit, Worded};
use sentence::say;

use crate::sentences::PACK;
use crate::{Subscriptions, Went};

fn worded(went: Went) -> Worded {
    Tongue::each(&PACK, || match went {
        Went::Asked | Went::Started => (say!(asked), say!(asked_means)),
        Went::Ended => (say!(ended), say!(ended_means)),
        Went::Errored => (say!(errored), say!(errored_means)),
        Went::Withdrawn => (say!(withdrawn), say!(withdrawn_means)),
    })
}

fn how_often(went: Went) -> Own {
    let (title, meaning, also) = worded(went);
    let word = went.word();
    let source = Source {
        query: r#"{"asks":{"page":{"limit":500}}}"#.to_owned(),
        at: format!("/asks/items/*/went/{word}"),
        thing: Some("/asks/items/*/program".to_owned()),
        per: None,
    };
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Count,
            of: Of::Programs,
            takes: Takes::Growing,
            source,
        },
    }
}

impl Figures for Subscriptions {
    fn figures() -> Vec<Own> {
        let shown = [Went::Asked, Went::Ended, Went::Errored, Went::Withdrawn];
        shown.map(how_often).to_vec()
    }
}

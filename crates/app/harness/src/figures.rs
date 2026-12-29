//! Which of what harness answers is worth following over time: who works now, and how each model does.
use figures_trait::{
    Definition, Figures, Kind, Named, Of, Own, Source, Takes, Tongue, Unit, Worded,
};
use sentence::say;

use crate::Harness;
use crate::sentences::PACK;

const TOTALS: &str = r#"{"usage_totals":{"page":{"limit":500}}}"#;

fn of_a_model(word: &str, field: &str, (title, meaning, also): Worded) -> Own {
    let (models, others) = Named::each(&PACK, || say!(models));
    let source = Source {
        query: TOTALS.to_owned(),
        at: format!("/usage_totals/items/*/asked/{field}"),
        thing: Some("/usage_totals/items/*/model".to_owned()),
        per: None,
    };
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Count,
            of: Of::Things(Kind {
                name: "model".to_owned(),
                title: models,
                also: others,
            }),
            takes: Takes::Growing,
            source,
        },
    }
}

fn how_long_an_answer_takes() -> Own {
    let said = Tongue::each(&PACK, || (say!(answer_time), say!(answer_time_means)));
    let mut own = of_a_model("model-time", "took_us", said);
    own.figure.unit = Unit::Microseconds;
    own.figure.takes = Takes::Mean;
    own.figure.source.per = Some("/usage_totals/items/*/asked/timed".to_owned());
    own
}

fn at_work() -> Own {
    let said = Tongue::each(&PACK, || (say!(at_work), say!(at_work_means)));
    let (title, meaning, also) = said;
    let source = Source {
        query: r#"{"at_work":{"page":{"limit":500}}}"#.to_owned(),
        at: "/at_work/items/*".to_owned(),
        thing: Some("/at_work/items/*/agent".to_owned()),
        per: None,
    };
    Own {
        word: "at-work".to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Count,
            of: Of::Accounts,
            takes: Takes::Standing,
            source,
        },
    }
}

impl Figures for Harness {
    fn figures() -> Vec<Own> {
        let answers = Tongue::each(&PACK, || (say!(answers), say!(answers_means)));
        let failed = Tongue::each(&PACK, || (say!(failed), say!(failed_means)));
        let written = Tongue::each(&PACK, || (say!(tokens_out), say!(tokens_out_means)));
        let read = Tongue::each(&PACK, || (say!(tokens_in), say!(tokens_in_means)));
        let kept = Tongue::each(&PACK, || (say!(tokens_kept), say!(tokens_kept_means)));
        let cached = Tongue::each(&PACK, || (say!(tokens_cached), say!(tokens_cached_means)));
        vec![
            at_work(),
            of_a_model("model-answers", "answers", answers),
            of_a_model("model-failures", "failed", failed),
            how_long_an_answer_takes(),
            of_a_model("tokens-out", "usage/output", written),
            of_a_model("tokens-in", "usage/input", read),
            of_a_model("tokens-kept", "usage/cache_write", kept),
            of_a_model("tokens-cached", "usage/cache_read", cached),
        ]
    }
}

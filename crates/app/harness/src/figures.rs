//! Which of what harness answers is worth following over time: who works now, who stands without an answer,
//! and how each model and each tool does.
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

fn of_a_tool(word: &str, field: &str, (title, meaning, also): Worded) -> Own {
    let (tools, others) = Named::each(&PACK, || say!(tools));
    let source = Source {
        query: r#"{"tool_totals":{"page":{"limit":500}}}"#.to_owned(),
        at: format!("/tool_totals/items/*/calls/{field}"),
        thing: Some("/tool_totals/items/*/tool".to_owned()),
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
                name: "tool".to_owned(),
                title: tools,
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
    own.figure.takes = Takes::Spread;
    own.figure.source.per = Some("/usage_totals/items/*/asked/took".to_owned());
    own
}

/// Where an answer's time went, by the model and the computer that received it.
fn paced(word: &str, field: &str, spread: &str, (title, meaning, also): Worded) -> Own {
    let (models, others) = Named::each(&PACK, || say!(models_on_computers));
    let source = Source {
        query: r#"{"usage_paces":{"page":{"limit":500}}}"#.to_owned(),
        at: format!("/usage_paces/items/*/paced/{field}"),
        thing: Some("/usage_paces/items/*/of".to_owned()),
        per: Some(format!("/usage_paces/items/*/paced/spread/{spread}")),
    };
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Microseconds,
            of: Of::Things(Kind {
                name: "model-on-computer".to_owned(),
                title: models,
                also: others,
            }),
            takes: Takes::Spread,
            source,
        },
    }
}

fn unanswered() -> Own {
    let said = Tongue::each(&PACK, || (say!(unanswered), say!(unanswered_means)));
    let (title, meaning, also) = said;
    let (conversations, others) = Named::each(&PACK, || say!(conversations));
    let source = Source {
        query: r#"{"all_final_errors":{"page":{"limit":500}}}"#.to_owned(),
        at: "/final_errors/items/*/count".to_owned(),
        thing: Some("/final_errors/items/*/thread".to_owned()),
        per: None,
    };
    Own {
        word: "unanswered".to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Count,
            of: Of::Things(Kind {
                name: "conversation".to_owned(),
                title: conversations,
                also: others,
            }),
            takes: Takes::Standing,
            source,
        },
    }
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
        let begins = Tongue::each(&PACK, || (say!(answer_begins), say!(answer_begins_means)));
        let token = Tongue::each(&PACK, || (say!(token_time), say!(token_time_means)));
        let ours = Tongue::each(&PACK, || (say!(own_time), say!(own_time_means)));
        let calls = Tongue::each(&PACK, || (say!(tool_calls), say!(tool_calls_means)));
        let failures = Tongue::each(&PACK, || (say!(tool_failures), say!(tool_failures_means)));
        vec![
            at_work(),
            unanswered(),
            of_a_model("model-answers", "answers", answers),
            of_a_model("model-failures", "failed", failed),
            how_long_an_answer_takes(),
            paced("model-answer-begins", "first_us", "first", begins),
            paced("model-token-time", "written_us", "token", token),
            paced("model-own-time", "ours_us", "ours", ours),
            of_a_model("tokens-out", "usage/output", written),
            of_a_model("tokens-in", "usage/input", read),
            of_a_model("tokens-kept", "usage/cache_write", kept),
            of_a_model("tokens-cached", "usage/cache_read", cached),
            of_a_tool("tool-calls", "ended", calls),
            of_a_tool("tool-failures", "failed", failures),
        ]
    }
}

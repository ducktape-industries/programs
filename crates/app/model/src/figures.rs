//! Which of what model answers is worth following over time: how the AI accounts stand, how much of each is
//! used, and how many calls wait for one.
use design::say;
use figures_trait::{
    Definition, Figures, Kind, Named, Of, Own, Source, Takes, Tongue, Unit, Worded,
};

use crate::Model;
use crate::sentences::PACK;

const ACCOUNTS: &str = r#"{"in_short":{"page":{"limit":100}}}"#;

fn of_an_account(word: &str, field: &str, takes: Takes, (title, meaning, also): Worded) -> Own {
    let (accounts, others) = Named::each(&PACK, || say!(ai_accounts));
    let source = Source {
        query: ACCOUNTS.to_owned(),
        at: format!("/in_short/items/*/{field}"),
        thing: Some("/in_short/items/*/account".to_owned()),
        per: None,
    };
    let unit = match takes {
        Takes::Growing => Unit::Count,
        Takes::Since => Unit::Microseconds,
        _ => Unit::Millionths,
    };
    Own {
        word: word.to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit,
            of: Of::Things(Kind {
                name: "ai-account".to_owned(),
                title: accounts,
                also: others,
            }),
            takes,
            source,
        },
    }
}

fn accounts_by_state() -> Own {
    let said = Tongue::each(&PACK, || (say!(ai_accounts), say!(ai_accounts_means)));
    let (title, meaning, also) = said;
    let (states, others) = Named::each(&PACK, || say!(account_states));
    let source = Source {
        query: ACCOUNTS.to_owned(),
        at: "/in_short/items/*".to_owned(),
        thing: Some("/in_short/items/*/state".to_owned()),
        per: None,
    };
    Own {
        word: "ai-accounts".to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Count,
            of: Of::Things(Kind {
                name: "state".to_owned(),
                title: states,
                also: others,
            }),
            takes: Takes::Standing,
            source,
        },
    }
}

fn calls_waiting() -> Own {
    let said = Tongue::each(&PACK, || (say!(calls_waiting), say!(calls_waiting_means)));
    let (title, meaning, also) = said;
    let source = Source {
        query: r#""how_many_wait""#.to_owned(),
        at: "/how_many_wait".to_owned(),
        thing: None,
        per: None,
    };
    Own {
        word: "model-calls-waiting".to_owned(),
        figure: Definition {
            title,
            meaning,
            also,
            unit: Unit::Count,
            of: Of::Network,
            takes: Takes::Standing,
            source,
        },
    }
}

impl Figures for Model {
    fn figures() -> Vec<Own> {
        let used = Tongue::each(&PACK, || (say!(account_used), say!(account_used_means)));
        let answers = Tongue::each(&PACK, || {
            (say!(account_answers), say!(account_answers_means))
        });
        let refusals = Tongue::each(&PACK, || {
            (say!(account_refusals), say!(account_refusals_means))
        });
        let open = Tongue::each(&PACK, || {
            (say!(account_longest_open), say!(account_longest_open_means))
        });
        vec![
            accounts_by_state(),
            of_an_account("ai-account-used", "used", Takes::Standing, used),
            of_an_account("ai-account-answers", "answered", Takes::Growing, answers),
            of_an_account("ai-account-refusals", "limited", Takes::Growing, refusals),
            of_an_account("ai-account-longest-open", "open_since", Takes::Since, open),
            calls_waiting(),
        ]
    }
}

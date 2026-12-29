//! What people keep open while an agent works stands on a node, and is asked again as a row it read
//! changes. So a question whose answer no step of a conversation moves reads no row that a step does.
use ::program::Standing;

use super::*;

struct Watched {
    asked: Query,
    standing: Standing,
}

fn watched(chain: &MockChain, asked: Query) -> Watched {
    let (answer, standing) = chain.stand(|| chain.query::<Query, Reply>(PROGRAM, &asked));
    assert!(answer.is_ok(), "{asked:?}: {answer:?}");
    Watched { asked, standing }
}

impl Watched {
    fn stands(&self, chain: &MockChain, after: &str) {
        let moved = chain.moved(&self.standing);
        let asked = &self.asked;
        assert!(
            moved.is_empty(),
            "{after}, {asked:?} is asked again for {moved:?}"
        );
    }
}

#[test]
fn no_step_of_a_conversation_moves_what_a_question_read_whose_answer_it_leaves() {
    let world = super::buried::linked();
    super::public_activity::bind(&world);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let chain = &world.chain;
    let page = PageRequest::every;
    let conversations = || vec![thread];
    let answered_alike = [
        Query::AtWork { page: page() },
        Query::WorkOf {
            conversations: conversations(),
            page: page(),
        },
        Query::LinksOf {
            conversations: conversations(),
            page: page(),
        },
        Query::ThreadPlaces {
            conversations: conversations(),
            page: page(),
        },
        Query::BoundPlaces {
            conversation: thread,
            page: page(),
        },
        Query::WaitsOnProvider {
            conversations: conversations(),
        },
    ];
    let answered_alike = answered_alike.map(|asked| watched(chain, asked));
    let stand = |after: &str| {
        for question in &answered_alike {
            question.stands(chain, after);
        }
    };
    let turns_now = || {
        let conversations = conversations();
        watched(chain, Query::TurnsNow { conversations })
    };
    let mut turn: Option<Watched> = None;
    for (height, call) in [(3, "first"), (5, "second"), (7, "third")] {
        chain.at(height, 0);
        stand("once its model is asked");
        model_says(
            chain,
            json!([tool_use(call, "network_accounts", json!({}))]),
            "tool_use",
        );
        stand("once its model called a tool");
        if let Some(before) = turn {
            let moved = chain.moved(&before.standing);
            assert!(!moved.is_empty(), "what the turn does now is another call");
        }
        let now = turns_now();
        chain.at(height + 1, 0);
        let_call_run(chain, call);
        stand("once the call answered");
        now.stands(chain, "once the call answered");
        turn = Some(now);
        assert_eq!(called(chain).len(), 1, "its model is asked again");
    }
}

use super::network::{pods_get, served};
use super::*;

fn measure(separate: bool, sync: bool, single: bool) {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    if sync {
        let prompt = crate::config::PromptConfig {
            config: scout(),
            pin: pin_of(PROVIDER),
            compaction_instruction: None,
            tool_continuation: crate::config::ToolContinuation::Sync,
            branches: false,
            single_conversation: false,
            also_posts_in: Vec::new(),
        };
        commit(chain, ADA, CONFIG, &prompt.write());
    }
    let thread = world.opened("m1", "use both", Some(WINDOW));
    chain.at(3, 0);
    let mut uses = vec![
        tool_use("a", "network_call", pods_get("/a")),
        tool_use("b", "network_call", pods_get("/b")),
    ];
    if single {
        uses.pop();
    }
    model_says(chain, json!(uses), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "a");
    if !single {
        let_call_run(chain, "b");
    }
    chain.at(5, 0);
    if !sync {
        model_says(
            chain,
            json!([{ "type":"text", "text":"Waiting." }]),
            "end_turn",
        );
    }
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    let requests = assigned(chain, "pods");
    assert_eq!(requests.len(), if single { 1 } else { 2 });
    let mut calls: usize = 0;
    chain.at(8, 0);
    for (i, request) in requests.into_iter().enumerate() {
        let later_result = separate && i > 0;
        if later_result {
            chain.at(10, 0);
            if !assigned(chain, SERVICE).is_empty() {
                calls += 1;
                model_says(
                    chain,
                    json!([{ "type":"text", "text":"First." }]),
                    "end_turn",
                );
            }
        }
        answer(
            chain,
            request.id,
            Answer::Output(response(200, json!({"done":true}))),
        );
    }
    chain.at(12, 0);
    while !assigned(chain, SERVICE).is_empty() {
        calls += 1;
        model_says(
            chain,
            json!([{ "type":"text", "text":"Done." }]),
            "end_turn",
        );
        chain.at(12 + calls as u64, 0);
    }
    let turns = frames(chain, thread)
        .iter()
        .filter(|body| matches!(body, Body::Turn { .. }))
        .count();
    let independent_async = !sync && !single;
    let expected = if independent_async { 2 } else { 1 };
    assert_eq!(calls, expected);
    assert_eq!(turns, expected + if sync { 1 } else { 2 });
}

#[test]
fn ordinary_results_do_not_need_a_result_window() {
    for (separate, sync, single) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (false, false, true),
    ] {
        measure(separate, sync, single);
    }
}

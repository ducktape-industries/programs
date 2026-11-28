//! A summary goes back to the model naming the service that answered it, so its seal is read only
//! where it was made.
use super::*;
use crate::config::PromptConfig;

fn compacting(chain: &MockChain) {
    let parsed = PromptConfig {
        config: Config {
            compact_at: Some(1000),
            ..scout()
        },
        pin: pin_of(PROVIDER),
        compaction_instruction: None,
        tool_continuation: crate::config::ToolContinuation::default(),
        also_posts_in: Vec::new(),
    };
    commit(chain, ADA, CONFIG, &parsed.write());
}

#[test]
fn the_turn_after_a_summary_names_who_answered_it_in_its_lane() {
    let world = world();
    let chain = &world.chain;
    let route = set_route(&[(SERVICE, Wire::Harness)]);
    chain.submit(signed(ADA), PROGRAM, &route).unwrap();
    compacting(chain);
    world.mention("m1", "remember");
    chain.at(2, 0);
    let (request, _) = open_request(chain);
    let info = json!({ "type": "model", "id": MODEL, "max_input_tokens": WINDOW });
    answer(chain, &request, Answer::Output(response(200, info)));
    chain.answer_reads().unwrap();
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let said = reply(
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
        1000,
    );
    answer(chain, &request, Answer::Output(said));
    chain.at(4, 0);
    world.mention("m2", "continue");
    chain.answer_reads().unwrap();
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(5, 0);
    let summary = json!({
        "type":"message", "role":"assistant",
        "content":[{"type":"compaction","content":"Claude retained the decision","signature":"sig"}],
        "stop_reason":"compaction", "usage":{"input_tokens":0,"output_tokens":0,"iterations":[{"type":"compaction","input_tokens":1500,"output_tokens":276}]}
    });
    answer(chain, &request, Answer::Output(response(200, summary)));
    chain.answer_reads().unwrap();
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let sent = body(chain, &request);
    assert_eq!(sent["messages"][0]["lane"]["service"], SERVICE, "{sent}");
}

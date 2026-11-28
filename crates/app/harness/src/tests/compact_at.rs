use super::*;

fn configured(chain: &MockChain, compact_at: Option<u64>) {
    let config = Config {
        compact_at,
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&config));
}

fn summarizes_next(world: &World) -> bool {
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    assert_eq!(thread_row(chain, thread).context, Context::Measured(1008));
    world.mention("m2", "and now?");
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["compaction"] == json!({ "type": "summarize" })
}

#[test]
fn a_thread_compacts_once_its_context_reaches_the_agents_compact_at() {
    let world = world();
    configured(&world.chain, Some(1000));
    assert!(summarizes_next(&world));
}

#[test]
fn with_no_compact_at_anywhere_a_thread_compacts_only_when_the_window_is_full() {
    let world = world();
    configured(&world.chain, None);
    assert!(!summarizes_next(&world));
}

#[test]
fn a_thread_due_to_compact_summarizes_through_the_reads_its_tools_answered() {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(1000));
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "pattern": "needle", "prefix": "/shared/stack/" });
    let grep = tool_use("toolu_g", "files_grep", input);
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_g");
    chain.at(5, 0);
    let said = json!([{ "type": "text", "text": "Found it." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m2", "and now?");
    let read = frames(chain, thread)
        .iter()
        .position(|body| matches!(body, Body::Read { .. }))
        .expect("the grep's result is a read") as u64
        + 1;
    let asking = thread_row(chain, thread).asking;
    assert!(
        matches!(asking, Asking::Compacting { through } if through >= read),
        "the summary covers the answered read at frame {read}: {asking:?}"
    );
}

#[test]
fn a_thread_due_to_compact_with_nothing_settled_to_summarize_says_so_once_and_compacts_at_the_next_input()
 {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(200));
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m2", "and now?");
    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    let deferred = || {
        frames(chain, thread)
            .iter()
            .filter(|body| {
                matches!(body, Body::Notice { text } if text == crate::turns::COMPACTION_DEFERRED)
            })
            .count()
    };
    assert_eq!(
        deferred(),
        1,
        "the summary left nothing settled, so it says so"
    );
    chain.at(5, 0);
    let said = json!([{ "type": "text", "text": "Still on it." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m3", "once more");
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    assert_eq!(deferred(), 1, "it says so once");
}

fn deferral_notices(chain: &MockChain, thread: u64) -> usize {
    frames(chain, thread)
        .iter()
        .filter(|body| matches!(body, Body::Notice { text } if text == crate::turns::COMPACTION_DEFERRED))
        .count()
}

#[test]
fn a_thread_an_open_call_keeps_from_compacting_says_so_only_once() {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(200));
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "pattern": "needle", "prefix": "/shared/stack/" });
    let grep = tool_use("toolu_g", "files_grep", input);
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    world.mention("m2", "and now?");
    chain.at(5, 0);
    let said = json!([{ "type": "text", "text": "Waiting for the read." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m3", "anything yet?");
    chain.at(6, 0);
    summarized(chain, "Ada asked for the needle.");
    assert_eq!(
        deferral_notices(chain, thread),
        1,
        "the open read holds the cut"
    );
    chain.at(7, 0);
    let said = json!([{ "type": "text", "text": "Still waiting." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m4", "anything?");
    let asking = thread_row(chain, thread).asking;
    assert!(
        matches!(asking, Asking::Asked { .. }),
        "the read is still open, so nothing is settled to cut at: {asking:?}"
    );
    assert_eq!(
        deferral_notices(chain, thread),
        1,
        "a second deferral in a row says nothing new"
    );
}

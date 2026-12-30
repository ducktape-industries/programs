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
    world.agent_mention("m2", "and now?");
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
fn a_person_is_answered_before_a_summary_the_next_answer_does_not_need() {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(1000));
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m2", "and now?");
    let (_, asked) = next_turn(chain);
    assert!(asked.contains("and now?"), "{asked}");
    answered_after(chain, 1000);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    world.agent_mention("m3", "carry on");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY, "no person waits for it");
}

fn asked_as_an_agent_writes_on(world: &World) -> String {
    let chain = &world.chain;
    agent_says(chain, "m9", &format!("<@{}> carry on", world.agent));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    let (_, head) = open_request(chain);
    path(&head).to_owned()
}

fn asked_as_its_turn_goes_on(world: &World) -> String {
    let chain = &world.chain;
    chain.at(3, 0);
    let topic = tool_use("t", "thread_topic", json!({ "topic": "the plan" }));
    model_says_after(chain, json!([topic]), "tool_use", 1000);
    chain.at(4, 0);
    let_call_run(chain, "t");
    chain.at(6, 0);
    let (_, head) = open_request(chain);
    path(&head).to_owned()
}

fn asked_in_a_room_of_its_own() -> World {
    let world = world();
    configured(&world.chain, Some(1000));
    super::places::channel(&world, "plans");
    let said = format!("<@{}> remember the plan", world.agent);
    world.post_owing(ADA, "plans", "m1", &said);
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    world
}

#[test]
fn a_message_the_turn_that_read_it_left_holds_no_summary_back_and_is_owed_an_answer_still() {
    let goes_on = asked_in_a_room_of_its_own();
    assert_eq!(asked_as_its_turn_goes_on(&goes_on), model_wire::TURN);
    let never_rests = asked_in_a_room_of_its_own();
    let owed = owed_lines(&never_rests.chain, never_rests.agent);
    let asked = asked_as_an_agent_writes_on(&never_rests);
    assert_eq!(asked, model_wire::SUMMARY);
    let still_owed = owed_lines(&never_rests.chain, never_rests.agent);
    assert!(owed.iter().all(|line| still_owed.contains(line)));
}

#[test]
fn a_person_who_wrote_behind_a_turn_is_answered_before_the_summary() {
    let world = asked_in_a_room_of_its_own();
    let chain = &world.chain;
    let boat = world.asks("who brings the boat?");
    world.post_owing(ADA, "general", "m2", &boat);
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    let (_, asked) = next_turn(chain);
    assert!(asked.contains("who brings the boat?"), "{asked}");
}

#[test]
fn an_answer_asked_for_once_more_comes_before_the_summary() {
    let world = asked_in_a_room_of_its_own();
    let chain = &world.chain;
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    next_turn(chain);
}

#[test]
fn a_person_waits_for_an_answer_only_while_the_place_they_asked_at_takes_one() {
    for (archived, asked) in [
        (vec![true], model_wire::SUMMARY),
        (vec![true, false], model_wire::TURN),
    ] {
        let world = asked_in_a_room_of_its_own();
        let owed = owed_lines(&world.chain, world.agent);
        for archived in archived {
            let op = chat::Op::SetChannelArchived {
                channel_id: "plans".into(),
                archived,
            };
            world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
        }
        assert_eq!(asked_as_its_turn_goes_on(&world), asked);
        let still_owed = owed_lines(&world.chain, world.agent);
        assert!(owed.iter().all(|line| still_owed.contains(line)));
    }
}

#[test]
fn a_person_whose_message_is_gone_or_unread_waits_for_no_answer() {
    let deleted = asked_in_a_room_of_its_own();
    let delete = ::conversations::Op::Delete {
        resource: chat::room("plans"),
        seq: 1,
    };
    let chain = &deleted.chain;
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &delete)
        .unwrap();
    let unread = world();
    configured(&unread.chain, Some(1000));
    super::owed::owing_in_a_room_it_does_not_read(&unread);
    for world in [deleted, unread] {
        assert_eq!(asked_as_its_turn_goes_on(&world), model_wire::SUMMARY);
    }
}

#[test]
fn a_summary_the_next_answer_needs_comes_before_a_persons_answer() {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(1000));
    world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", WINDOW);
    world.mention("m2", "and now?");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
}

#[test]
fn with_no_compact_at_anywhere_a_thread_compacts_only_when_the_window_is_full() {
    let world = world();
    configured(&world.chain, None);
    assert!(!summarizes_next(&world));
}

#[test]
fn a_thread_due_to_compact_summarizes_through_the_reads_its_tools_answered() {
    let world = super::schedule::schemed();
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
    world.agent_mention("m2", "and now?");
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
    world.agent_mention("m2", "and now?");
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
    world.agent_mention("m3", "once more");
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
    let world = super::schedule::schemed();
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
    world.agent_mention("m3", "anything yet?");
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
    world.agent_mention("m4", "anything?");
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

fn due_to_compact_after(world: &World, input_tokens: u64) -> u64 {
    let chain = &world.chain;
    configured(chain, Some(1000));
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", input_tokens);
    world.agent_mention("m2", "and now?");
    thread
}

fn failed_summary(chain: &MockChain, class: model_wire::Class, said: &str, request_id: &str) {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(request.made + 1, 0);
    let failed = model_wire::SummaryEvent::Failed(model_wire::Failure::new(class, said));
    let event = model_wire::summary_sse(&failed).unwrap().into_bytes();
    let headers = vec![("request-id".to_owned(), request_id.to_owned())];
    super::adapted::stream_whole(chain, request.id, vec![event], headers);
}

fn refused(chain: &MockChain, request_id: &str) {
    let said = "the model did not summarize the thread: it stopped with refusal";
    failed_summary(chain, model_wire::Class::Refused, said, request_id);
}

fn unanswered(chain: &MockChain, class: model_wire::Class, request_id: &str) {
    failed_summary(chain, class, "the summary's stream was cut", request_id);
}

fn next_turn(chain: &MockChain) -> (Called, String) {
    let (turn, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let asked = body(chain, &turn).to_string();
    (turn, asked)
}

fn answered_after(chain: &MockChain, input_tokens: u64) {
    let (turn, _) = next_turn(chain);
    chain.at(turn.made + 1, 0);
    let said = json!([{ "type": "text", "text": "Here it is." }]);
    model_says_after(chain, said, "end_turn", input_tokens);
}

fn could_not_compact(chain: &MockChain, thread: u64) -> Vec<String> {
    let told = notices(chain, thread).into_iter();
    told.filter(|text| text.starts_with("the conversation could not compact"))
        .collect()
}

fn covering(chain: &MockChain, thread: u64) -> (u64, u64) {
    let row = thread_row(chain, thread);
    match row.asking {
        Asking::Compacting { through } => (row.base, through),
        asking => panic!("no summary is asked: {asking:?}"),
    }
}

fn note(chain: &MockChain, thread: u64) -> String {
    let row = thread_row(chain, thread);
    let at = row.summary.expect("the conversation goes on from a note") as usize;
    match &frames(chain, thread)[at - 1] {
        Body::Compaction { wire, block } => crate::wire::summary_words(*wire, block),
        body => panic!("no note stands at frame {at}: {body:?}"),
    }
}

#[test]
fn a_summary_the_model_refuses_leaves_a_note_in_place_of_what_it_covered_and_the_turn_goes_on() {
    for context in [1000, WINDOW] {
        let world = world();
        let chain = &world.chain;
        let thread = due_to_compact_after(&world, context);
        let (from, through) = covering(chain, thread);
        refused(chain, "req_refused");
        assert!(super::compaction_progress::errors(&world).is_empty());
        assert!(could_not_compact(chain, thread).is_empty());
        let left_out = format!("frames {from} to {through} of this conversation");
        let told = notices(chain, thread);
        let said = told.iter().find(|text| text.starts_with(&left_out));
        let said = said.expect("the transcript says what was left out");
        assert!(said.contains("stopped with refusal"), "{said}");
        assert!(said.contains("request-id: req_refused"), "{said}");
        let note = note(chain, thread);
        assert!(note.contains(&left_out), "{note}");
        assert!(note.contains("thread_read"), "{note}");
        let (_, asked) = next_turn(chain);
        assert!(asked.contains(&left_out), "{asked}");
        assert!(asked.contains("and now?"), "{asked}");
        assert!(!asked.contains("remember the plan"), "{asked}");
        assert!(
            (frames(chain, thread).iter()).any(|body| body.text().contains("remember the plan")),
            "the transcript keeps what the context lost"
        );
        answered_after(chain, 100);
        assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    }
}

#[test]
fn a_summary_too_long_to_ask_at_all_leaves_a_note_and_the_turn_goes_on() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, 1000);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(request.made + 1, 0);
    refused_as_too_long(chain);
    let note = note(chain, thread);
    assert!(note.contains("no summary of them could be made"), "{note}");
    answered_after(chain, 100);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(super::compaction_progress::errors(&world).is_empty());
}

#[test]
fn a_second_refusal_keeps_the_summary_before_the_first_and_names_all_that_was_left_out() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, 1000);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    summarized(chain, "Ada set out the plan.");
    answered_after(chain, 1000);
    world.agent_mention("m3", "once more");
    let (first, _) = covering(chain, thread);
    refused(chain, "req_first");
    answered_after(chain, 1000);
    world.agent_mention("m4", "and again");
    let (_, last) = covering(chain, thread);
    refused(chain, "req_second");
    let note = note(chain, thread);
    let left_out = format!("frames {first} to {last} of this conversation");
    assert!(note.starts_with("Ada set out the plan."), "{note}");
    assert!(note.contains(&left_out), "{note}");
    assert_eq!(note.matches("[From harness").count(), 1, "{note}");
}

#[test]
fn a_summary_no_answer_came_for_passes_one_turn_and_is_asked_again_before_the_next() {
    for class in [model_wire::Class::Dropped, model_wire::Class::Provider] {
        let world = world();
        let chain = &world.chain;
        let thread = due_to_compact_after(&world, 1000);
        unanswered(chain, class, "req_cut");
        let told = could_not_compact(chain, thread);
        let [said] = told.as_slice() else {
            panic!("the failure is told once: {told:?}");
        };
        assert!(said.contains("request-id: req_cut"), "{said}");
        assert!(
            said.ends_with(crate::turns::COMPACTION_PASSED_OVER),
            "{said}"
        );
        assert_eq!(thread_row(chain, thread).summary, None);
        let (_, asked) = next_turn(chain);
        assert!(asked.contains("remember the plan"), "nothing was left out");
        answered_after(chain, 2000);
        world.agent_mention("m3", "once more");
        let (request, _) = open_request(chain);
        chain.at(request.made + 1, 0);
        summarized(chain, "Ada set out the plan.");
        assert_eq!(note(chain, thread), "Ada set out the plan.");
        assert!(super::compaction_progress::errors(&world).is_empty());
    }
}

#[test]
fn a_summary_the_window_needs_that_no_answer_came_for_is_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, WINDOW);
    let (request, _) = open_request(chain);
    unanswered(chain, model_wire::Class::Provider, "req_needed");
    let told = notices(chain, thread);
    assert!(
        told.iter()
            .any(|text| text.contains("request-id: req_needed")),
        "{told:?}"
    );
    super::compaction_progress::asks_its_summary_again(&world, thread, &request);
    let (_, asked) = next_turn(chain);
    assert!(asked.contains("and now?"), "{asked}");
}

#[test]
fn a_closed_conversation_keeps_no_record_of_what_was_left_out() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, 1000);
    refused(chain, "req_refused");
    answered_after(chain, 100);
    let kept = || {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        crate::unsummarized::LEFT_OUT.has(&ctx, &thread)
    };
    assert!(kept());
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert!(!kept());
}

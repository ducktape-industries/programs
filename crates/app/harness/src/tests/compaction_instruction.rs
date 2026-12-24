use super::*;
use crate::config::PromptConfig;

const CONTEXT: &str = "/home/Ada/network";

fn configure(chain: &MockChain, provider: &str) {
    let parsed = PromptConfig {
        config: Config {
            compact_at: Some(1000),
            ..scout()
        },
        pin: pin_of(provider),
        tool_continuation: crate::config::ToolContinuation::default(),
        also_posts_in: Vec::new(),
        keep_at_work: None,
    };
    commit(chain, ADA, CONFIG, &parsed.write());
    let manifest = "[[section]]\nname = \"Network\"\nfile = \"network.md\"\n";
    commit(chain, ADA, &format!("{CONTEXT}/context.toml"), manifest);
    commit(
        chain,
        ADA,
        &format!("{CONTEXT}/network.md"),
        "A test network.",
    );
    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    let set = Op::SetContext {
        root: CONTEXT.into(),
    };
    chain.submit(vote, harness(), &set).unwrap();
}

fn instruct(chain: &MockChain, instruction: &str) {
    commit(chain, ADA, &format!("{CONTEXT}/compaction.md"), instruction);
}

fn uninstruct(chain: &MockChain) {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base,
        message: "uninstruct".into(),
        changes: vec![files::Change::Remove {
            path: format!("{CONTEXT}/compaction.md"),
        }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
}

const CODEX: &str = model_wire::codex::PROVIDER;

fn codex(world: &World) {
    holds_account(&world.chain, CODEX, ACCOUNT, false);
}

fn complete_turn(chain: &MockChain) {
    model_says_after(
        chain,
        json!([{ "type":"text", "text":"Noted." }]),
        "end_turn",
        1000,
    );
}

fn summary(world: &World, id: &str) -> Called {
    world.mention(id, "continue");
    let (request, head) = open_request(&world.chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    request
}

fn summary_tail(chain: &MockChain, thread: u64) -> Option<BlobId> {
    chain
        .host(PROGRAM)
        .borrow()
        .lines
        .get(&(
            PROGRAM.into(),
            crate::turns::held_on(thread, b"summary-tail"),
        ))
        .copied()
}

#[test]
fn a_summary_reads_the_instruction_afresh_without_leaking_it_into_turns() {
    let world = world();
    let chain = &world.chain;
    codex(&world);
    configure(chain, CODEX);
    instruct(chain, "A: preserve decisions");
    let thread = world.mention("m1", "remember this");
    chain.at(2, 0);
    super::accounts::model_read_on(chain, CODEX, MODEL, CODEX);
    chain.at(3, 0);
    let (turn, _) = open_request(chain);
    assert!(body(chain, &turn).get("compaction_instruction").is_none());
    complete_turn(chain);
    let exact = "B: \"quoted\"\n한국어";
    instruct(chain, &format!(" {exact}\n"));
    chain.at(4, 0);
    let request = summary(&world, "m2");
    let sent = body(chain, &request);
    assert_eq!(sent["compaction_instruction"], exact);
    assert!(!sent["system"].to_string().contains("B:"));
    let tail = summary_tail(chain, thread).unwrap();
    let original = chain.host(PROGRAM).borrow().blobs[&tail].body.clone();
    uninstruct(chain);
    assert_eq!(
        body(chain, &request),
        sent,
        "a file edit cannot rewrite an in-flight request"
    );
    assert_eq!(chain.host(PROGRAM).borrow().blobs[&tail].body, original);
    chain.at(5, 0);
    summarized(chain, "Summary.");
    let (turn, _) = open_request(chain);
    assert!(body(chain, &turn).get("compaction_instruction").is_none());
    chain.at(6, 0);
    complete_turn(chain);
    chain.at(7, 0);
    let request = summary(&world, "m3");
    assert!(
        body(chain, &request)
            .get("compaction_instruction")
            .is_none()
    );
    chain.at(8, 0);
    summarized(chain, "Default summary.");
    chain.at(9, 0);
    complete_turn(chain);
    instruct(chain, "C: new exact directive");
    chain.at(10, 0);
    let request = summary(&world, "m4");
    assert_eq!(
        body(chain, &request)["compaction_instruction"],
        "C: new exact directive"
    );
    assert_ne!(summary_tail(chain, thread), Some(tail));
}

#[test]
fn overflow_recovery_uses_the_current_instruction_only_on_the_summary() {
    let world = world();
    let chain = &world.chain;
    codex(&world);
    configure(chain, CODEX);
    instruct(chain, "Overflow exact directive");
    let thread = world.mention("m1", "one");
    chain.at(2, 0);
    super::accounts::model_read_on(chain, CODEX, MODEL, CODEX);
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "One." }]),
        "end_turn",
    );
    world.mention("m2", "two");
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Two." }]),
        "end_turn",
    );
    world.mention("m3", "three");
    chain.at(5, 0);
    let (turn, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert!(body(chain, &turn).get("compaction_instruction").is_none());
    refused_as_too_long(chain);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(
        body(chain, &request)["compaction_instruction"],
        "Overflow exact directive"
    );
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
}

#[test]
fn claude_summaries_apply_the_instruction_as_its_file_holds_it_trimmed() {
    let world = world();
    let chain = &world.chain;
    configure(chain, PROVIDER);
    instruct(chain, " \nKeep \"decisions\" — 雪\n ");
    let thread = world.mention("m1", "remember");
    chain.at(2, 0);
    let (request, _) = open_request(chain);
    let info = json!({ "type": "model", "id": MODEL, "max_input_tokens": WINDOW });
    answer(chain, &request, Answer::Output(response(200, info)));
    chain.answer_reads().unwrap();
    chain.at(3, 0);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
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
    let sent = body(chain, &request);
    assert_eq!(sent["compaction_instruction"], "Keep \"decisions\" — 雪");
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    chain.at(5, 0);
    let summary = json!({
        "type":"message", "role":"assistant",
        "content":[{"type":"compaction","content":"Claude retained the decision","signature":"sig","citations":null}],
        "stop_reason":"compaction", "usage":{"input_tokens":0,"output_tokens":0,"iterations":[{"type":"compaction","input_tokens":1500,"output_tokens":276}]}
    });
    answer(chain, &request, Answer::Output(response(200, summary)));
    chain.answer_reads().unwrap();
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert!(!body(chain, &request).to_string().contains("decisions"));
}

fn summary_for(chain: &MockChain, thread: u64) -> Called {
    called(chain)
        .into_iter()
        .find(|row| {
            let target = row.ask.head.target.as_str();
            let sent = body(chain, row);
            let expected = thread.to_string();
            target == model_wire::SUMMARY && sent["cache_key"].as_str() == Some(expected.as_str())
        })
        .unwrap()
}

fn finish_for(chain: &MockChain, thread: u64) {
    let (request, _) = super::accounts::turn_open(chain, thread);
    super::accounts::replied(
        chain,
        &request,
        vec![model_wire::Block::Text {
            text: "Noted".into(),
            citations: Vec::new(),
        }],
        model_wire::Usage {
            input: 1000,
            output: 8,
            cache_read: 0,
            cache_write: 0,
        },
        Vec::new(),
    );
}

#[test]
fn interleaved_agents_keep_their_own_in_flight_summary_tail_and_default() {
    for instruction in [None, Some("Shared exact directive")] {
        interleaved_summaries(instruction);
    }
}

fn interleaved_summaries(instruction: Option<&str>) {
    let world = world();
    let chain = &world.chain;
    codex(&world);
    configure(chain, CODEX);
    if let Some(instruction) = instruction {
        instruct(chain, instruction);
    }
    let second_path = "/agents/second.md";
    let second_config = PromptConfig {
        config: Config {
            compact_at: Some(1000),
            ..scout()
        },
        pin: pin_of(CODEX),
        tool_continuation: crate::config::ToolContinuation::default(),
        also_posts_in: Vec::new(),
        keep_at_work: None,
    };
    commit(chain, ADA, second_path, &second_config.write());
    let second = number(
        identity_op(
            chain,
            ADA,
            identity::Op::CreateAgent {
                name: "Second".into(),
            },
        )
        .unwrap(),
    );
    scripted(chain, second, second_path);
    let first_thread = world.mention("m1", "remember scout");
    chain.at(2, 0);
    super::accounts::model_read_on(chain, CODEX, MODEL, CODEX);
    let post = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "s1".into(),
        blocks: ::conversations::parse_message(&format!("<@{second}> remember second")),
        in_timeline: false,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &post)
        .unwrap();
    let Reply::Thread(Some(second_row)) = chain
        .query(
            PROGRAM,
            &Query::ThreadAt {
                agent: second,
                place: "chat/general".into(),
            },
        )
        .unwrap()
    else {
        panic!("second conversation exists")
    };
    let second_thread = second_row.id;
    chain.at(3, 0);
    finish_for(chain, first_thread);
    finish_for(chain, second_thread);
    chain.at(4, 0);
    world.mention("m2", "summarize scout");
    let first = summary_for(chain, first_thread);
    let first_body = body(chain, &first);
    let post = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "s2".into(),
        blocks: ::conversations::parse_message(&format!("<@{second}> summarize second")),
        in_timeline: false,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &post)
        .unwrap();
    let second_request = summary_for(chain, second_thread);
    assert_eq!(body(chain, &first), first_body);
    for request in [&first, &second_request] {
        assert_eq!(
            body(chain, request)
                .get("compaction_instruction")
                .and_then(Value::as_str),
            instruction
        );
    }
    for thread in [first_thread, second_thread] {
        assert_eq!(summary_tail(chain, thread).is_some(), instruction.is_some());
    }
}

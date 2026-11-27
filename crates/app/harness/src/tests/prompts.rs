use super::*;

const CONTEXT: &str = "/home/Ada/network";
const RULE: &str = "/home/Ada/rule.md";

fn locked() -> World {
    let unbound: ::program::Roles = ::program::MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let mut world = world_founded(PROGRAM, unbound);
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let manifest = "[[section]]\nname = \"Network\"\nfile = \"network.md\"\n";
    commit(
        &world.chain,
        ADA,
        &format!("{CONTEXT}/context.toml"),
        manifest,
    );
    commit(
        &world.chain,
        ADA,
        &format!("{CONTEXT}/network.md"),
        "A test network.",
    );
    commit(&world.chain, ADA, RULE, "Rewrite whole; keep it short.");
    let set = Op::SetContext {
        root: CONTEXT.into(),
    };
    world.chain.submit(vote(), harness(), &set).unwrap();
    lock_prompts();
    world
}

fn vote() -> Origin {
    Origin::Program(::program::MockHost::role(abi::role::VALIDATORS))
}

fn config_of(world: &World) -> String {
    format!("/prompts/{}/config.md", world.agent)
}

fn read_file(chain: &MockChain, path: &str) -> Option<String> {
    let asked = files::Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    match chain.query(files::PROGRAM, &asked) {
        Ok(files::Reply::Contents(contents)) => Some(String::from_utf8(contents.bytes).unwrap()),
        _ => None,
    }
}

fn script_of(chain: &MockChain, agent: AccountNumber) -> Option<String> {
    let asked = identity_contract::Query::Profile { number: agent };
    let Ok(identity_contract::Reply::Profile(Some(profile))) =
        chain.query(identity::PROGRAM, &asked)
    else {
        return None;
    };
    match profile.kind {
        identity_contract::Kind::Program { script, .. } => script.map(|script| script.config),
        _ => None,
    }
}

fn written_by(chain: &MockChain, path: &str, write: ownership::Writers) {
    let guard = files::Op::Guard { path: path.into() };
    chain.submit(signed(ADA), files::PROGRAM, &guard).unwrap();
    let policy = ownership::Op::Create {
        name: path.into(),
        write,
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &policy)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: files::PROGRAM.into(),
        key: files::guard_key(path),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
}

fn head(chain: &MockChain) -> BlobId {
    match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(Some(head)) => head.id,
        other => panic!("{other:?}"),
    }
}

fn adopted(world: &World) {
    let chain = &world.chain;
    for source in [CONFIG, CONTEXT, RULE] {
        let harness_too = vec![ownership::Party::Program(harness())];
        written_by(chain, source, ownership::Writers::Listed(harness_too));
    }
    let context = Op::AdoptContext { rule: RULE.into() };
    chain.submit(vote(), harness(), &context).unwrap();
    let adopt = Op::Adopt {
        agent: world.agent,
        with: Vec::new(),
    };
    chain.submit(signed(ADA), harness(), &adopt).unwrap();
}

fn put_by(chain: &MockChain, key: &[u8], path: &str) -> Result<Vec<u8>, Error> {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base,
        message: "by hand".into(),
        changes: vec![files::Change::Put {
            path: path.into(),
            exec: false,
            meta: Default::default(),
            content: files::Content::Chunks {
                size: 1,
                chunks: vec![chain.put_blob(files::CHUNK, b"x".to_vec()).unwrap()],
            },
        }],
    };
    chain.submit(signed(key), files::PROGRAM, &commit)
}

#[test]
fn a_configuration_outside_harnesss_root_is_left_out_and_asks_no_model() {
    let world = locked();
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(called(chain).is_empty(), "no model is asked");
    let said = notices(chain, thread).join("\n");
    assert!(said.contains("outside /prompts"), "{said}");
}

#[test]
fn adopt_moves_the_prompt_and_context_beneath_the_root_and_no_one_writes_there_by_hand() {
    let world = locked();
    let chain = &world.chain;
    adopted(&world);
    assert_eq!(read_file(chain, &config_of(&world)), Some(md(&scout())));
    assert_eq!(script_of(chain, world.agent), Some(config_of(&world)));
    assert_eq!(
        read_file(chain, "/prompts/network/revise.md").as_deref(),
        Some("Rewrite whole; keep it short.")
    );
    assert_eq!(
        read_file(chain, "/prompts/network/network.md").as_deref(),
        Some("A test network.")
    );
    let network = format!("{CONTEXT}/network.md");
    for gone in [CONFIG, RULE, network.as_str()] {
        assert_eq!(read_file(chain, gone), None, "{gone} is moved, not copied");
    }
    for path in [config_of(&world), "/prompts/network/new.md".to_owned()] {
        let refused = put_by(chain, ADA, &path).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{path}");
    }
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([tool_use(
        "toolu_p",
        "files_write",
        json!({ "path": "/prompts/network/new.md", "content": "a" })
    )]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(failed, "{text}");
    assert!(text.contains("harness alone writes"), "{text}");
}

#[test]
fn adopt_is_refused_where_harness_may_not_remove_a_source_and_leaves_it_whole() {
    let world = locked();
    let chain = &world.chain;
    written_by(chain, CONFIG, ownership::Writers::Owner);
    let adopt = Op::Adopt {
        agent: world.agent,
        with: Vec::new(),
    };
    let refused = chain.submit(signed(ADA), harness(), &adopt).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert_eq!(read_file(chain, CONFIG), Some(md(&scout())));
    assert_eq!(read_file(chain, &config_of(&world)), None);
    assert_eq!(script_of(chain, world.agent).as_deref(), Some(CONFIG));
}

#[test]
fn a_file_written_beneath_the_root_before_the_lock_is_read_by_no_one_and_stops_adoption() {
    let world = locked();
    let chain = &world.chain;
    let squatted = config_of(&world);
    commit(chain, BO, &squatted, &md(&scout()));
    let adopt = Op::Adopt {
        agent: world.agent,
        with: Vec::new(),
    };
    let refused = chain.submit(signed(ADA), harness(), &adopt).unwrap_err();
    assert!(refused.message.contains(&squatted), "{}", refused.message);
    scripted(chain, world.agent, &squatted);
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(called(chain).is_empty(), "no model is asked");
    let said = notices(chain, thread).join("\n");
    assert!(said.contains("not harness's"), "{said}");
}

fn revised_by_ada(world: &World, height: u64, new_body: &str) {
    let chain = &world.chain;
    chain.at(height, 0);
    world.post(
        ADA,
        "general",
        "s1",
        "Keep notes in /shared/notes from now on.",
    );
    let asked = ::conversations::Query::MessageById {
        message_id: "s1".into(),
    };
    let ::conversations::Reply::Message(Some(source)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the source message reads");
    };
    let revise = Op::Revise {
        path: config_of(world),
        source: PromptSource {
            channel: "general".into(),
            seq: source.seq,
        },
        reason: "notes moved".into(),
        model_of: None,
    };
    chain.submit(signed(ADA), harness(), &revise).unwrap();
    chain.at(height + 1, 0);
    let [request] = called(chain).try_into().expect("one repass asked");
    let sent = body(chain, &request).to_string();
    assert!(
        sent.contains("Keep notes in /shared/notes from now on."),
        "{sent}"
    );
    assert!(sent.contains("Rewrite whole; keep it short."), "{sent}");
    let text = format!("{new_body}\n=== note ===\nNotes moved to /shared/notes.");
    let message = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": MODEL,
        "content": [{ "type": "text", "text": text }],
        "stop_reason": "end_turn",
        "usage": { "input_tokens": 10, "output_tokens": 5 },
    });
    let whole = adapted::adapted(&adapted::streamed(&message)).concat();
    let output = abi::encode(&http::Response {
        status: 200,
        headers: Vec::new(),
        body: whole,
    });
    chain.at(height + 2, 0);
    answer_raw(chain, &request, Answer::Output(output));
}

#[test]
fn revise_rewrites_the_body_from_a_fresh_repass_and_keeps_the_front_matter() {
    let world = locked();
    let chain = &world.chain;
    adopted(&world);
    revised_by_ada(&world, 1, "Keep notes in /shared/notes.");
    let written = read_file(chain, &config_of(&world)).unwrap();
    let before = md(&scout());
    let front = crate::config::front_matter(&before).unwrap();
    assert_eq!(written, format!("{front}Keep notes in /shared/notes.\n"));
}

#[test]
fn a_revision_reaches_a_live_conversation_as_its_whole_new_system_prompt() {
    let world = locked();
    let chain = &world.chain;
    adopted(&world);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    revised_by_ada(&world, 4, "Keep notes in /shared/notes, sorted by job.");
    chain.at(7, 0);
    world.mention("m2", "again");
    let (request, _) = open_request(chain);
    let sent = body(chain, &request).to_string();
    assert!(
        sent.contains("Keep notes in /shared/notes, sorted by job."),
        "{sent}"
    );
    assert!(!sent.contains("Keep notes in /shared."), "{sent}");
    let told = frames(chain, thread).into_iter().any(|body| match body {
        Body::Post { text, .. } => text.contains("The system prompt changed"),
        _ => false,
    });
    assert!(!told, "the whole prompt is sent, not a list of changes");
}

#[test]
fn restore_writes_back_the_text_a_revise_replaced() {
    let world = locked();
    let chain = &world.chain;
    adopted(&world);
    let before = head(chain);
    revised_by_ada(&world, 1, "Keep notes in /shared/notes.");
    assert_ne!(read_file(chain, &config_of(&world)), Some(md(&scout())));
    let restore = Op::Restore {
        path: config_of(&world),
        snapshot: before,
    };
    chain.submit(signed(ADA), harness(), &restore).unwrap();
    assert_eq!(read_file(chain, &config_of(&world)), Some(md(&scout())));
}

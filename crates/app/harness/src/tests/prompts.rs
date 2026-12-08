use super::*;

const CONTEXT: &str = "/home/Ada/network";
const RULE_TEXT: &str = "Rewrite whole; keep it short.";

fn networked() -> World {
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
    commit(
        &world.chain,
        ADA,
        &format!("{CONTEXT}/revise.md"),
        RULE_TEXT,
    );
    let set = Op::SetContext {
        root: CONTEXT.into(),
    };
    world.chain.submit(vote(), harness(), &set).unwrap();
    world
}

fn with_programs_listed(world: &mut World) {
    world.chain.seat::<programs::Programs>(programs::PROGRAM);
    use crate::schema::tests::code_with;
    use ::program::schema::interface;
    let codes = [
        (PROGRAM, code_with(&interface::<Harness>())),
        (files::PROGRAM, code_with(&interface::<files::Files>())),
        (chat::PROGRAM, code_with(&interface::<chat::Chat>())),
        (
            ::conversations::PROGRAM,
            code_with(&interface::<::conversations::Conversations>()),
        ),
    ];
    crate::schema::tests::listed(&world.chain, &codes);
}

fn vote() -> Origin {
    Origin::Program(::program::MockHost::role(abi::role::VALIDATORS))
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

fn the_agent_writes(world: &World, path: &str) {
    let listed = vec![ownership::Party::Account(world.agent)];
    written_by(&world.chain, path, ownership::Writers::Listed(listed));
}

fn head(chain: &MockChain) -> BlobId {
    match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(Some(head)) => head.id,
        other => panic!("{other:?}"),
    }
}

fn put_by(chain: &MockChain, origin: Origin, path: &str) -> Result<Vec<u8>, Error> {
    let commit = files::Op::Commit {
        base: Some(head(chain)),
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
    chain.submit(origin, files::PROGRAM, &commit)
}

fn guard_of(chain: &MockChain, path: &str) -> Option<String> {
    let asked = files::Query::Guarded { path: path.into() };
    match chain.query(files::PROGRAM, &asked).unwrap() {
        files::Reply::Guarded(nearest) => nearest,
        other => panic!("{other:?}"),
    }
}

fn guard_owner(chain: &MockChain, path: &str) -> Option<ownership::Party> {
    let asked = ownership::Query::Record {
        program: files::PROGRAM.into(),
        key: files::guard_key(path),
    };
    match chain.query(ownership::PROGRAM, &asked).unwrap() {
        ownership::Reply::Record(record) => record.map(|record| record.owner),
        other => panic!("{other:?}"),
    }
}

fn seq_of(chain: &MockChain, id: &str) -> u64 {
    let asked = ::conversations::Query::MessageById {
        message_id: id.into(),
    };
    let ::conversations::Reply::Message(Some(source)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the source message reads");
    };
    source.seq
}

fn front_of(text: &str) -> String {
    crate::config::front_matter(text).unwrap().to_owned()
}

fn written_with(chain: &MockChain, height: u64, call: &str, path: &str, content: &str) {
    chain.at(height, 0);
    let calls = json!([tool_use(
        call,
        "files_write",
        json!({ "path": path, "content": content })
    )]);
    model_says(chain, calls, "tool_use");
    chain.at(height + 1, 0);
    let_call_run(chain, call);
}

fn revise_call(path: &str, seq: u64) -> Value {
    let revise = json!({ "revise": {
        "path": path,
        "source": { "channel": "general", "seq": seq },
        "reason": "notes moved",
        "model_of": null,
    } });
    json!({ "program": PROGRAM, "op": revise })
}

fn repassed(chain: &MockChain, height: u64, new_body: &str) {
    chain.at(height, 0);
    let [request] = called(chain).try_into().expect("one repass asked");
    let sent = body(chain, &request).to_string();
    assert!(
        sent.contains("Keep notes in /shared/notes from now on."),
        "{sent}"
    );
    assert!(sent.contains(RULE_TEXT), "{sent}");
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
    answer_raw(chain, &request, Answer::Output(output));
    chain.at(height + 1, 0);
}

fn revised_by_the_agent(world: &World, path: &str, new_body: &str) -> (u64, String) {
    let chain = &world.chain;
    world.post(
        ADA,
        "general",
        "s1",
        "Keep notes in /shared/notes from now on.",
    );
    let seq = seq_of(chain, "s1");
    let thread = world.opened("m1", "move the notes", Some(WINDOW));
    super::schedule::turn(world, 3, &[("rev", "network_call", revise_call(path, seq))]);
    repassed(chain, 5, new_body);
    (thread, "rev".to_owned())
}

#[test]
fn a_prompt_someone_else_wrote_beneath_a_root_harness_owns_is_read_and_asks_the_model() {
    let world = networked();
    lock_prompts();
    let chain = &world.chain;
    let elsewhere = format!("/prompts/{}/config.md", world.agent);
    commit(chain, BO, &elsewhere, &md(&scout()));
    assert_eq!(guard_of(chain, &elsewhere), Some(elsewhere.clone()));
    scripted(chain, world.agent, &elsewhere);
    world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(!called(chain).is_empty(), "the model is asked");
}

#[test]
fn an_agents_own_write_to_its_prompt_lands_and_reaches_its_live_conversation_as_the_changes() {
    let world = networked();
    let chain = &world.chain;
    the_agent_writes(&world, CONFIG);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let rewritten = md(&Config {
        system: "Keep notes in /shared/notes.".into(),
        ..scout()
    });
    written_with(chain, 3, "toolu_p", CONFIG, &rewritten);
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(!failed, "{text}");
    assert_eq!(read_file(chain, CONFIG), Some(rewritten));
    chain.at(5, 0);
    let (request, _) = open_request(chain);
    let sent = body(chain, &request).to_string();
    assert!(sent.contains("The system prompt changed"), "{sent}");
    assert!(sent.contains("Keep notes in /shared/notes."), "{sent}");
}

#[test]
fn a_write_list_naming_only_people_refuses_an_agents_write_to_the_doctrine() {
    let world = networked();
    let chain = &world.chain;
    let doctrine = format!("{CONTEXT}/doctrine.md");
    commit(chain, ADA, &doctrine, "Pin one.");
    written_by(chain, &doctrine, ownership::Writers::Owner);
    let thread = world.opened("m1", "add a pin", Some(WINDOW));
    written_with(chain, 3, "toolu_d", &doctrine, "Pin one. Pin two.");
    let (text, failed) = result_of(chain, thread, "toolu_d");
    assert!(failed, "{text}");
    assert!(!text.contains("harness alone writes"), "{text}");
    assert_eq!(read_file(chain, &doctrine).as_deref(), Some("Pin one."));
}

#[test]
fn revise_commits_the_repassed_text_as_the_agent_that_sends_it() {
    let mut world = networked();
    with_programs_listed(&mut world);
    the_agent_writes(&world, CONFIG);
    let (thread, call) = revised_by_the_agent(&world, CONFIG, "Keep notes in /shared/notes.");
    let chain = &world.chain;
    super::schedule::succeeded(chain, thread, &call);
    let front = front_of(&md(&scout()));
    assert_eq!(
        read_file(chain, CONFIG),
        Some(format!("{front}Keep notes in /shared/notes.\n"))
    );
}

#[test]
fn revise_of_a_file_whose_write_list_leaves_the_agent_out_is_refused_and_leaves_it_whole() {
    let mut world = networked();
    with_programs_listed(&mut world);
    let doctrine = format!("{CONTEXT}/doctrine.md");
    commit(&world.chain, ADA, &doctrine, "Pin one.");
    written_by(&world.chain, &doctrine, ownership::Writers::Owner);
    let (thread, call) = revised_by_the_agent(&world, &doctrine, "Pin one. Pin two.");
    let chain = &world.chain;
    super::schedule::refused(chain, thread, &call);
    assert_eq!(read_file(chain, &doctrine).as_deref(), Some("Pin one."));
}

#[test]
fn a_persons_revise_is_refused_as_harness_writes_only_as_its_agents() {
    let world = networked();
    let chain = &world.chain;
    world.post(ADA, "general", "s1", "Keep notes in /shared/notes.");
    let revise = Op::Revise {
        path: CONFIG.into(),
        source: PromptSource {
            channel: "general".into(),
            seq: seq_of(chain, "s1"),
        },
        reason: "notes moved".into(),
        model_of: Some(world.agent),
    };
    let refused = chain.submit(signed(ADA), harness(), &revise).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert!(refused.message.contains("write the file with files"));
    assert!(called(chain).is_empty(), "no repass is asked");
    assert_eq!(read_file(chain, CONFIG), Some(md(&scout())));
}

#[test]
fn an_agents_revise_of_the_manifest_is_written_only_as_a_manifest_that_reads() {
    let manifest = format!("{CONTEXT}/context.toml");
    let mut world = networked();
    with_programs_listed(&mut world);
    the_agent_writes(&world, &manifest);
    let before = read_file(&world.chain, &manifest);
    let (thread, call) = revised_by_the_agent(&world, &manifest, "[[section]\nname = ");
    super::schedule::refused(&world.chain, thread, &call);
    assert_eq!(read_file(&world.chain, &manifest), before);
}

#[test]
fn a_repass_answer_without_its_note_line_is_refused_with_what_the_model_answered() {
    let answered = "Keep notes in /shared/notes.\nNotes moved to /shared/notes.";
    let refused = crate::prompts::read_answer(answered).unwrap_err();
    assert_eq!(
        refused.message,
        format!("repass: the answer has no `=== note ===` line; the model answered:\n{answered}")
    );
}

#[test]
fn a_repass_answer_with_no_new_text_is_refused_with_what_the_model_answered() {
    let answered = "  \n=== note ===\nNothing to change.";
    let refused = crate::prompts::read_answer(answered).unwrap_err();
    assert_eq!(
        refused.message,
        format!("repass: the answer's new text is empty; the model answered:\n{answered}")
    );
}

#[test]
fn a_repass_answer_splits_into_its_new_text_and_its_note() {
    let answered = "Keep notes in /shared/notes.\n=== note ===\nNotes moved.";
    let (body, note) = crate::prompts::read_answer(answered).unwrap();
    assert_eq!(body, "Keep notes in /shared/notes.\n");
    assert_eq!(note, "Notes moved.");
}

#[test]
fn an_agents_own_compaction_text_beside_its_configuration_follows_the_networks_on_a_summary() {
    let world = networked();
    let chain = &world.chain;
    commit(
        chain,
        ADA,
        &format!("{CONTEXT}/compaction.md"),
        "Keep each decision with its purpose.\n",
    );
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    chain.at(4, 0);
    let own = "/home/Ada/agents/compaction.md";
    commit(chain, ADA, own, "Carry every open task.\n");
    chain.at(7, 0);
    world.mention("m2", "two");
    chain.at(8, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Two." }]),
        "end_turn",
    );
    world.mention("m3", "three");
    chain.at(9, 0);
    let (turn, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let sent = body(chain, &turn);
    assert!(sent.get("compaction_instruction").is_none());
    assert!(
        !sent.to_string().contains("Carry every open task."),
        "{sent}"
    );
    refused_as_too_long(chain);
    let (summary, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(
        body(chain, &summary)["compaction_instruction"],
        "Keep each decision with its purpose.\n\nCarry every open task."
    );
}

#[test]
fn release_hands_the_guards_harness_kept_beneath_a_folder_to_one_owner() {
    let world = networked();
    lock_prompts();
    let chain = &world.chain;
    let folder = format!("/prompts/{}", world.agent);
    let files: Vec<String> = ["config.md", "soul.md", "notes/one.md"]
        .iter()
        .map(|name| format!("{folder}/{name}"))
        .collect();
    for file in &files {
        put_by(chain, Origin::Program(harness()), file).unwrap();
        assert_eq!(guard_of(chain, file).as_ref(), Some(file));
    }
    let to = ownership::Party::Account(world.ada);
    let release = |after| Op::Release {
        path: folder.clone(),
        to: to.clone(),
        after,
        limit: 1,
    };
    let mut after = None;
    for _ in 0..8 {
        let answer = chain.submit(vote(), harness(), &release(after)).unwrap();
        after = abi::decode::<Option<Vec<u8>>>(&answer).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert_eq!(after, None, "every page is read");
    for file in &files {
        assert_eq!(guard_of(chain, file), Some(folder.clone()), "{file}");
    }
    assert_eq!(guard_owner(chain, &folder), Some(to));
    put_by(chain, signed(ADA), &files[0]).unwrap();
    let refused = put_by(chain, signed(BO), &files[1]).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
}

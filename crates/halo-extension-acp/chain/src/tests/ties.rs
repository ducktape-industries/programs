//! Which command an agent runs by, and who says so.
use super::*;

#[test]
fn only_who_approved_a_command_and_manages_the_agent_has_it_run_by_that() {
    let world = founded(with_approvals());
    let unapproved = world.tie(OWNER_KEY, NODE, "another", false).unwrap_err();
    assert_eq!(unapproved.code, code::WRONG_STATE);
    assert!(
        unapproved.message.contains("ApproveCommand"),
        "{unapproved}"
    );
    let of_somebody_else = world.tie(OTHER_KEY, NODE, CODER, false).unwrap_err();
    assert_eq!(of_somebody_else.code, code::UNAUTHORIZED);
    let theirs = agent_of(&world.chain, OTHER_KEY, "Fern");
    let on_adas_computer = Op::Tie {
        agent: theirs,
        node: NODE.to_vec(),
        command: CODER.into(),
        questions_allowed: true,
    };
    let refused = world
        .chain
        .submit(by(OTHER_KEY), PROGRAM, &on_adas_computer);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    let of_a_person = Op::Tie {
        agent: world.owner,
        node: NODE.to_vec(),
        command: CODER.into(),
        questions_allowed: true,
    };
    let refused = world.chain.submit(by(OWNER_KEY), PROGRAM, &of_a_person);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    world.tie(OWNER_KEY, NODE, CODER, false).unwrap();
    let ties = Query::Ties {
        page: PageRequest::first(10),
    };
    let Reply::Ties(page) = world.chain.query(PROGRAM, &ties).unwrap() else {
        panic!("Ties answers every tie");
    };
    let tied: Vec<_> = (page.items.iter())
        .map(|tied| (tied.agent, tied.tie.by))
        .collect();
    assert_eq!(tied, [(world.agent, world.owner)]);
}

#[test]
fn an_agent_is_tied_in_person_and_whoever_was_entrusted_may_untie_it() {
    let world = founded(with_approvals());
    let as_ada = sends_as(&world.chain, world.owner, OWNER_KEY, &["tie", "untie"]);
    let tie = Op::Tie {
        agent: world.agent,
        node: NODE.to_vec(),
        command: CODER.into(),
        questions_allowed: true,
    };
    let refused = as_ada(tie).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("in person"), "{refused}");
    assert_eq!(TIES.get(&world.reads(), &world.agent).unwrap(), None);
    world.tie(OWNER_KEY, NODE, CODER, false).unwrap();
    as_ada(Op::Untie { agent: world.agent }).unwrap();
    assert_eq!(TIES.get(&world.reads(), &world.agent).unwrap(), None);
}

#[test]
fn an_agent_has_a_command_approved_and_itself_tied_while_its_person_wants_nobody_to_ask_them() {
    let world = founded(with_approvals());
    let approve = halo::Op::ApproveCommand {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        name: "fern".into(),
        command: command(Some([9; 32])),
    };
    let tie = Op::Tie {
        agent: world.agent,
        node: NODE.to_vec(),
        command: "fern".into(),
        questions_allowed: false,
    };
    let others = vec![world.agent];
    let agree = identity::Op::AgreeAhead { others };
    identity_op(&world.chain, OWNER_KEY, &agree);
    reads_ops_of::<halo::Halo>(&world.chain);
    world
        .done_as_agreed(halo::PROGRAM, abi::encode(&approve))
        .unwrap();
    reads_ops_of::<Acp>(&world.chain);
    world.done_as_agreed(PROGRAM, abi::encode(&tie)).unwrap();
    let tied = TIES.get(&world.reads(), &world.agent).unwrap().unwrap();
    assert_eq!((tied.command.as_str(), tied.by), ("fern", world.owner));
}

#[test]
fn a_turn_is_refused_where_its_agent_may_not_run_and_why_is_said() {
    let world = founded(with_approvals());
    let asks = || {
        world.requests(Method::Post, model_wire::TURN, delivered());
        world.refused().message
    };
    assert!(asks().contains("runs by no command"));
    world.tie(OWNER_KEY, NODE, CODER, false).unwrap();
    let account = world.agent;
    let answers = |ownership| {
        let op = identity::Op::SetOwnership { account, ownership };
        identity_op(&world.chain, OWNER_KEY, &op);
    };
    answers(Ownership::Anyone);
    assert!(asks().contains("answers anyone"));
    answers(Ownership::Owner);
    let manager = world.other;
    let handed_on = identity::Op::SetManager { account, manager };
    identity_op(&world.chain, OWNER_KEY, &handed_on);
    assert!(asks().contains("no longer managed"));
}

#[test]
fn a_talk_is_known_as_long_as_its_agent_runs_by_the_same_command() {
    let world = world();
    assert!(!world.knows(TALK));
    let id = world.begun();
    world.ends(id, None).unwrap();
    assert!(world.knows(TALK));
    assert!(!world.knows("room/kitchen"));
    let env = world.chain.env(PROGRAM);
    world.chain.at(env.height + 5, env.time);
    world.tie(OWNER_KEY, NODE, CODER, true).unwrap();
    assert!(world.knows(TALK), "only its questions changed");
    world.tie(OWNER_KEY, SPARE, CODER, true).unwrap();
    assert!(!world.knows(TALK), "another computer has no such session");
}

#[test]
fn a_changed_file_is_asked_about_once_for_each_checksum() {
    let world = world();
    let id = world.asks_for_a_turn();
    let changed = |sha256| world.says(NODE, &Op::Changed { id, sha256 });
    changed([9; 32]).unwrap();
    assert_eq!(world.waiting_for_ada(), [], "it is approved so");
    changed([4; 32]).unwrap();
    changed([4; 32]).unwrap();
    let asked = world.waiting_for_ada();
    let [asked] = asked.as_slice() else {
        panic!("one request, not {asked:?}");
    };
    let approve = halo::Op::ApproveCommand {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        name: CODER.into(),
        command: command(Some([4; 32])),
    };
    let target = approvals_contract::Target::Op {
        program: halo::PROGRAM.into(),
        payload: abi::encode(&approve),
    };
    assert_eq!(asked.target, target);
    changed([5; 32]).unwrap();
    assert_eq!(world.waiting_for_ada().len(), 2);
    world.begins(id).unwrap();
    assert_eq!(changed([6; 32]).unwrap_err().code, code::WRONG_STATE);
}

#[test]
fn a_file_is_asked_about_again_once_another_approval_stands_and_first_in_words_of_its_own() {
    let world = world();
    let id = world.asks_for_a_turn();
    let approved = |sha256| {
        let env = world.chain.env(PROGRAM);
        world.chain.at(env.height + 1, env.time);
        approves(&world.chain, NODE, CODER, sha256);
        let found = Op::Changed {
            id,
            sha256: [4; 32],
        };
        world.says(NODE, &found).unwrap();
        world.says(NODE, &found).unwrap();
        let why = world.waiting_for_ada().into_iter().map(|asked| asked.why);
        let headlines = why.map(|why| why.lines().next().unwrap().to_owned());
        let mut headlines: Vec<String> = headlines.collect();
        headlines.sort();
        headlines
    };
    let first = r#"Let the command "coder" start on your computer"#;
    let again = r#"Let the command "coder" start on your computer again"#;
    assert_eq!(approved(None), [first]);
    assert_eq!(approved(None), [first, first]);
    assert_eq!(approved(Some([9; 32])), [first, first, again]);
    assert_eq!(approved(Some([4; 32])).len(), 3, "it is approved so");
}

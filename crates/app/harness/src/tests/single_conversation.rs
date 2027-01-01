//! An agent whose configuration says single_conversation keeps one conversation: every place it
//! hears reaches it, an open answers it and harness opens no other, and Renew starts it afresh; a direct message it
//! doesn't answer reaches its manager with its text.
use super::*;

pub(super) fn single(config: &Config) -> String {
    let prompt = crate::config::PromptConfig {
        config: Config {
            single_conversation: true,
            ..config.clone()
        },
        pin: pin_of(PROVIDER),
        tool_continuation: crate::config::ToolContinuation::default(),
        also_posts_in: Vec::new(),
        keep_at_work: None,
        sizes: Default::default(),
    };
    prompt.write()
}

pub(super) fn current(chain: &MockChain, agent: AccountNumber) -> Option<u64> {
    let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &Query::Agent { agent }).unwrap() else {
        panic!()
    };
    setup.current
}

fn room(world: &World, id: &str) {
    let op = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn answered(world: &World) -> u64 {
    let main = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Hi." }]);
    model_says(&world.chain, said, "end_turn");
    main
}

fn refused(chain: &MockChain, op: &Op) -> String {
    chain.submit(signed(ADA), PROGRAM, op).unwrap_err().message
}

fn posts(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_agent_query_answers_single_conversation_in_its_config() {
    let world = world();
    let chain = &world.chain;
    let agent = world.agent;
    let answered = |chain: &MockChain| {
        let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &Query::Agent { agent }).unwrap()
        else {
            panic!()
        };
        setup
            .configured
            .config()
            .map(|(_, config)| config.single_conversation)
    };
    assert_eq!(answered(chain), Some(false));
    commit(chain, ADA, CONFIG, &single(&scout()));
    assert_eq!(answered(chain), Some(true));
}

#[test]
fn an_agent_that_keeps_one_conversation_answers_an_open_with_it_takes_no_other_and_renews_it() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &single(&scout()));
    let main = answered(&world);
    room(&world, "j-a");
    let place = Place::Channel {
        channel: "j-a".into(),
    };
    let agent = world.agent;
    let open = chain.submit(signed(ADA), PROGRAM, &Op::OpenThread { agent, place });
    let answered_with: u64 = abi::decode(&open.unwrap()).unwrap();
    assert_eq!(answered_with, main);
    assert_eq!(current(chain, agent), Some(main));
    let fork = refused(chain, &Op::ForkThread { agent });
    assert!(fork.contains("single_conversation"), "{fork}");
    let again = refused(chain, &Op::NewThread { agent });
    assert!(
        again.contains(&format!("Renew {{ thread: {main} }}")),
        "{again}"
    );

    let renew = Op::Renew { thread: main };
    let output = chain.submit(signed(ADA), PROGRAM, &renew);
    let heir: u64 = abi::decode(&output.unwrap()).unwrap();
    assert_ne!(heir, main);
    assert!(thread_row(chain, main).closed);
    assert_eq!(current(chain, agent), Some(heir));
    let open: Vec<u64> = world
        .threads()
        .into_iter()
        .filter(|row| !row.closed)
        .map(|row| row.id)
        .collect();
    assert_eq!(open, [heir]);
}

#[test]
fn its_one_conversation_hears_a_programs_notice_where_it_was_bound_whomever_the_agent_answers() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &single(&scout()));
    let main = answered(&world);
    manager_only(&world);
    let agent = world.agent;
    let notified = |channel: &str| {
        let notice = ::conversations::Op::Notify {
            at: ::conversations::Address::of(chat::room(channel)),
            message_id: format!("told-{channel}"),
            notice: ::conversations::Notice {
                kind: "review".into(),
                group: format!("review {channel}"),
                subject: format!("the review of {channel}"),
                link: None,
                status: ::conversations::message::Status::Passed,
                detail: "approved".into(),
                concerns: vec![agent],
            },
            by: None,
            text: Some(format!("<@{agent}>")),
        };
        let by_egress = Origin::Program(egress::PROGRAM.into());
        chain
            .submit(by_egress, ::conversations::PROGRAM, &notice)
            .unwrap();
        let about = format!("the review of {channel}");
        posts(chain, main).iter().any(|text| text.contains(&about))
    };
    let in_room = |channel: &str| Place::Channel {
        channel: channel.into(),
    };
    room(&world, "j-a");
    room(&world, "j-b");
    let bind = Op::Bind {
        thread: main,
        place: in_room("j-a"),
    };
    chain
        .submit(signed(&key_of(agent)), PROGRAM, &bind)
        .unwrap();
    let place = in_room("j-b");
    chain
        .submit(signed(BO), PROGRAM, &Op::OpenThread { agent, place })
        .unwrap();
    assert!(notified("j-a"));
    assert!(
        !notified("j-b"),
        "an account it doesn't answer makes no room its own"
    );
}

#[test]
fn an_open_for_an_agent_with_no_conversation_yet_starts_its_one_conversation() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &single(&scout()));
    room(&world, "j-a");
    let agent = world.agent;
    assert_eq!(current(chain, agent), None);
    let place = Place::Channel {
        channel: "j-a".into(),
    };
    let open = chain.submit(signed(ADA), PROGRAM, &Op::OpenThread { agent, place });
    let one: u64 = abi::decode(&open.unwrap()).unwrap();
    assert_eq!(current(chain, agent), Some(one));
    let unknown = Place::Channel {
        channel: "j-none".into(),
    };
    refused(
        chain,
        &Op::OpenThread {
            agent,
            place: unknown,
        },
    );
    let open: Vec<u64> = world
        .threads()
        .into_iter()
        .filter(|row| !row.closed)
        .map(|row| row.id)
        .collect();
    assert_eq!(open, [one]);
}

#[test]
fn every_place_reaches_the_one_conversation_and_none_branches() {
    let world = world();
    let chain = &world.chain;
    let main = answered(&world);
    room(&world, "j-a");
    let place = Place::Channel {
        channel: "j-a".into(),
    };
    let open = Op::OpenThread {
        agent: world.agent,
        place,
    };
    let output = chain.submit(signed(ADA), PROGRAM, &open);
    let bound: u64 = abi::decode(&output.unwrap()).unwrap();
    commit(chain, ADA, CONFIG, &single(&scout()));
    let agent = world.agent;
    world.post(ADA, "j-a", "a1", &format!("<@{agent}> in j-a"));
    world.post(ADA, "general", "g1", &format!("<@{agent}> in general"));

    let heard = posts(chain, main);
    assert!(
        heard.iter().any(|text| text.ends_with("in j-a")),
        "{heard:?}"
    );
    assert!(
        heard.iter().any(|text| text.ends_with("in general")),
        "{heard:?}"
    );
    assert_eq!(posts(chain, bound), Vec::<String>::new());
    assert_eq!(world.threads().len(), 2, "no branch opens");
}

#[test]
fn a_message_right_after_the_setting_changed_goes_where_it_says_though_a_storage_has_it() {
    let world = world();
    let chain = &world.chain;
    let main = answered(&world);
    room(&world, "j-a");
    commit(chain, ADA, CONFIG, &single(&scout()));
    chain.stow_away(&copies::chunk(single(&scout()).as_bytes()));
    let agent = world.agent;
    world.post_owing(ADA, "j-a", "a1", &format!("<@{agent}> in j-a"));
    copies::files_answer(chain);
    let heard = posts(chain, main);
    assert!(
        heard.iter().any(|text| text.ends_with("in j-a")),
        "{heard:?}"
    );
    assert_eq!(world.threads().len(), 1, "no conversation opens for it");
}

#[test]
fn a_direct_message_from_an_author_it_does_not_answer_reaches_its_manager_with_its_text() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "direct".into(),
    };
    chain.submit(signed(BO), chat::PROGRAM, &open).unwrap();
    let direct = chat::dm_channel_id(world.bo, world.agent);
    world.post(BO, &direct, "d1", "the key is in the drawer");
    chain.at(3, 0);
    let [dropped]: [ThreadRow; 1] = world.threads().try_into().unwrap();
    let told = notices(chain, dropped.id);
    let manager = world.ada;
    let went = format!("its text went to this agent's manager, account {manager}");
    assert!(told.iter().any(|text| text.contains(&went)), "{told:?}");

    let asked = attribution::Query::LiveNotices {
        recipient: manager,
        page: PageRequest::default(),
    };
    let attribution::Reply::Notices(held) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!("what an account is told")
    };
    let [notice] = &held.items[..] else {
        panic!("one notice of the one message: {held:?}")
    };
    let drawn = crate::told_managers::words(&notice.change)
        .unwrap()
        .unwrap();
    let body = drawn.words.read().unwrap().body;
    assert!(body.contains("the key is in the drawer"), "{body}");
    assert!(body.contains(&direct), "{body}");
    assert!(called(chain).is_empty(), "a dropped message asks no model");
}

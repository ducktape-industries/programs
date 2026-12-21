use super::*;

pub(super) fn bind(world: &World) {
    world
        .chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::OpenThread {
                agent: world.agent,
                place: Place::Channel {
                    channel: "general".into(),
                },
            },
        )
        .unwrap();
}

fn bound_world() -> World {
    let world = world();
    bind(&world);
    world
}

fn shown(chain: &MockChain) -> Vec<Activity> {
    let Reply::Activity(page) = chain
        .query(
            PROGRAM,
            &Query::Activity {
                tool_limit: None,
                channel: "general".into(),
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page.items
}

#[test]
fn preparation_is_public_but_model_transcript_and_tool_arguments_are_not() {
    let world = bound_world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(shown(&world.chain)[0].conversation, thread);
    assert_eq!(shown(&world.chain)[0].state, ActivityState::Preparing);
    assert!(shown(&world.chain)[0].text.is_empty());
    assert!(shown(&world.chain)[0].tools.items.is_empty());
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "not a chat post" }]),
        "end_turn",
    );
    assert!(shown(&world.chain).is_empty());
}

#[test]
fn tool_projection_has_names_and_outcomes_without_inputs() {
    let world = bound_world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "tool_use", "id": "read", "name": "chat_channels", "input": {} }]),
        "tool_use",
    );
    let Reply::ActivityTools(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items[0].id, "read");
    assert_eq!(page.items[0].name, "chat_channels");
    assert!(!matches!(page.items[0].state, CallState::Showing));
}

#[test]
fn waiting_is_real_and_close_clears_the_display() {
    let world = super::schedule::schemed();
    bind(&world);
    let thread = world.opened("waiting", "wait", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event": {"height": 100}}))],
    );
    super::schedule::rested(&world, 5);
    assert_eq!(shown(&world.chain)[0].state, ActivityState::Waiting);
    assert!(shown(&world.chain)[0].tools.items.is_empty());
    let Reply::ActivityTools(tools) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(20),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(tools.items.is_empty());
    assert!(tools.next.is_none());
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert!(shown(&world.chain).is_empty());
}

#[test]
fn activity_and_tools_have_continuations_not_total_caps() {
    let world = bound_world();
    let thread = world.opened("pages", "read", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"a","name":"chat_channels","input":{}},
            {"type":"tool_use","id":"b","name":"chat_channels","input":{}}
        ]),
        "tool_use",
    );
    let Reply::ActivityTools(first) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(first.items.len(), 1);
    assert!(first.next.is_some());
    let Reply::ActivityTools(second) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::resume(first.next, 1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(second.items.len(), 1);
    assert_ne!(first.items[0].id, second.items[0].id);
    assert!(second.next.is_none());
}

#[test]
fn closing_one_of_the_same_agents_conversations_does_not_clear_the_other() {
    let world = bound_world();
    let first = world.opened("overlap", "first", Some(WINDOW));
    let second: u64 = abi::decode(
        &world
            .chain
            .submit(
                signed(ADA),
                PROGRAM,
                &Op::OpenThread {
                    agent: world.agent,
                    place: Place::Thread {
                        channel: "general".into(),
                        root: 1,
                    },
                },
            )
            .unwrap(),
    )
    .unwrap();
    world
        .chain
        .submit(
            signed(ADA),
            ::conversations::PROGRAM,
            &::conversations::Op::Post {
                at: ::conversations::Address::in_thread(chat::room("general"), Some(1)),
                message_id: "second".into(),
                blocks: ::conversations::parse_message(&format!("<@{}> second", world.agent)),
                in_timeline: false,
            },
        )
        .unwrap();
    let query = || Query::Activity {
        channel: "general".into(),
        page: PageRequest::first(10),
        tool_limit: None,
    };
    let Reply::Activity(both) = world.chain.query(PROGRAM, &query()).unwrap() else {
        panic!()
    };
    assert_eq!(both.items.len(), 2);
    assert!(both.items.iter().any(|row| row.conversation == first));
    assert!(both.items.iter().any(|row| row.conversation == second
        && row.place
            == Place::Thread {
                channel: "general".into(),
                root: 1
            }));
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: first })
        .unwrap();
    let Reply::Activity(left) = world.chain.query(PROGRAM, &query()).unwrap() else {
        panic!()
    };
    assert_eq!(left.items.len(), 1);
    assert_eq!(left.items[0].conversation, second);
}

#[test]
fn a_duplicate_call_does_not_replace_the_running_call() {
    let world = bound_world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    let call = json!({ "type": "tool_use", "id": "read", "name": "chat_channels", "input": {} });
    model_says(&world.chain, json!([call.clone(), call]), "tool_use");
    let activity = shown(&world.chain);
    assert_eq!(activity[0].tools.items.len(), 1);
    assert_eq!(activity[0].tools.items[0].state, CallState::Relaying);
    world.chain.at(4, 0);
    let_call_run(&world.chain, "read");
    assert_eq!(thread_row(&world.chain, thread).open_calls, 0);
}

#[test]
fn a_notice_starts_public_preparation() {
    let world = bound_world();
    let notify = ::conversations::Op::Notify {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "activity-notice".into(),
        notice: ::conversations::Notice {
            kind: "pod".into(),
            group: "activity".into(),
            subject: "work".into(),
            link: None,
            status: ::conversations::message::Status::Failed,
            detail: "ended".into(),
            concerns: vec![world.agent],
        },
        by: None,
        text: None,
    };
    world
        .chain
        .submit(signed(BO), ::conversations::PROGRAM, &notify)
        .unwrap();
    let activity = shown(&world.chain);
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].state, ActivityState::Preparing);
}

#[test]
fn a_held_notice_changes_the_display_place_only_when_consumed() {
    let world = bound_world();
    world.opened("m1", "hello", Some(WINDOW));
    let ::conversations::Reply::Message(Some(post)) = world
        .chain
        .query(
            ::conversations::PROGRAM,
            &::conversations::Query::MessageById {
                message_id: "m1".into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let notify = ::conversations::Op::Notify {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(post.seq)),
        message_id: "held-notice".into(),
        notice: ::conversations::Notice {
            kind: "pod".into(),
            group: "activity".into(),
            subject: "work".into(),
            link: None,
            status: ::conversations::message::Status::Failed,
            detail: "ended".into(),
            concerns: vec![world.agent],
        },
        by: None,
        text: None,
    };
    world
        .chain
        .submit(signed(BO), ::conversations::PROGRAM, &notify)
        .unwrap();
    assert_eq!(
        shown(&world.chain)[0].place,
        Place::Channel {
            channel: "general".into()
        }
    );
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "done" }]),
        "end_turn",
    );
    let activity = shown(&world.chain);
    assert_eq!(
        activity[0].place,
        Place::Thread {
            channel: "general".into(),
            root: post.seq
        }
    );
    assert_eq!(activity[0].state, ActivityState::Preparing);
}

#[test]
fn canonical_public_input_owns_activity_without_a_permanent_binding() {
    let world = world();
    let thread = world.opened("canonical-public", "hello", Some(WINDOW));
    let [activity] = &shown(&world.chain)[..] else {
        panic!("the actual public input must own its canonical turn");
    };
    assert_eq!(activity.conversation, thread);
    assert_eq!(
        activity.place,
        Place::Channel {
            channel: "general".into()
        }
    );
    assert_eq!(activity.state, ActivityState::Preparing);
    assert!(activity.text.is_empty());
    assert!(activity.tools.items.is_empty());
    assert_eq!(
        posted_work(&world.chain).items[0].activity.conversation,
        thread
    );
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "private model text" }]),
        "end_turn",
    );
    assert!(shown(&world.chain).is_empty());
}

#[test]
fn a_canonical_turn_heard_in_a_direct_room_works_there_and_not_where_it_sideposts() {
    let world = world();
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "private".into(),
    };
    world
        .chain
        .submit(signed(ADA), chat::PROGRAM, &open)
        .unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post(ADA, &room, "private", "hello");
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    assert!(shown(&world.chain).is_empty());
    let at = ::conversations::Address::of(chat::room(&room));
    let Reply::Working(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::Working {
                at,
                page: PageRequest::first(10),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let [work] = &page.items[..] else {
        panic!("a turn heard in a direct room works there: {page:?}");
    };
    assert_eq!(work.agent, world.agent);
    assert_eq!(work.place.room(), room);
    assert_eq!(work.state, ActivityState::Preparing);
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"side-post","name":"post","input":{"at":room_at("general"),"text":"reply"}}
        ]),
        "tool_use",
    );
    assert!(shown(&world.chain).is_empty());
}

pub(super) const BOARDS: &str = "boards";

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(super) enum BoardsOp {
    Discuss = 0,
}

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(super) enum BoardsQuery {
    PlaceOf { kind: String, id: String } = 0,
    Link { tail: Vec<String> } = 1,
    Discussable { kind: String, id: String } = 2,
}

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(super) enum BoardsReply {
    Place(Option<::conversations::Address>) = 0,
    Link(Option<::conversations::Linked>) = 1,
    Discussable(Option<::conversations::Access>) = 2,
}

pub(super) struct Boards;

fn card(id: &str) -> ::conversations::Address {
    let board = ::conversations::Resource::new(BOARDS, "board", "1");
    ::conversations::Address::at(board, vec![::conversations::Part::new("card", id)])
}

impl ::program::Program for Boards {
    const NAME: &'static str = BOARDS;
    type Op = BoardsOp;
    type Query = BoardsQuery;
    type Reply = BoardsReply;

    fn execute(ctx: &::program::ExecCtx, op: BoardsOp) -> Result<(), Error> {
        let BoardsOp::Discuss = op;
        let hook = ::conversations::Op::RegisterPlaceOf {
            place_of: ::conversations::Tags { query: 0, reply: 0 },
        };
        ctx.emit(::conversations::PROGRAM, &hook, ::program::Reply::None);
        let hooks = ::conversations::Op::Register {
            hooks: ::conversations::Hooks {
                discussable: ::conversations::Tags { query: 2, reply: 2 },
                may_post: None,
                told: None,
                link: Some(::conversations::Tags { query: 1, reply: 1 }),
                hand: None,
                label: None,
            },
        };
        ctx.emit(::conversations::PROGRAM, &hooks, ::program::Reply::None);
        Ok(())
    }

    fn query(_: &::program::QueryCtx, query: BoardsQuery) -> Result<BoardsReply, Error> {
        Ok(match query {
            BoardsQuery::PlaceOf { kind, id } => {
                BoardsReply::Place((kind == "card").then(|| card(&id)))
            }
            BoardsQuery::Link { tail } => {
                BoardsReply::Link(tail.first().map(|id| ::conversations::Linked {
                    kind: "board".into(),
                    id: id.clone(),
                    seq: None,
                }))
            }
            BoardsQuery::Discussable { .. } => {
                BoardsReply::Discussable(Some(::conversations::Access::OPEN))
            }
        })
    }
}

#[test]
fn a_turn_another_programs_object_woke_works_where_that_program_places_the_object() {
    let mut world = world();
    world.chain.seat::<Boards>(BOARDS);
    let chain = &world.chain;
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: BOARDS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    chain
        .submit(signed(ADA), BOARDS, &BoardsOp::Discuss)
        .unwrap();
    let mention = attribution::Op::Attribute(attribution::Update {
        object: attribution::Object {
            kind: "card".into(),
            id: "5".into(),
        },
        revision: 1,
        actor: attribution::Actor::Account(world.ada),
        relations: vec![attribution::Relation {
            recipient: world.agent,
            reason: attribution::Reason::Mention,
            detail: Vec::new(),
        }],
        transfers: Vec::new(),
    });
    chain
        .submit(
            Origin::Program(BOARDS.into()),
            attribution::PROGRAM,
            &mention,
        )
        .unwrap();
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let at_card = Query::Working {
        at: card("5"),
        page: PageRequest::first(10),
    };
    let Reply::Working(page) = chain.query(PROGRAM, &at_card).unwrap() else {
        panic!()
    };
    let [work] = &page.items[..] else {
        panic!("a turn a card's mention woke works at that card: {page:?}");
    };
    assert_eq!(work.agent, world.agent);
    assert_eq!(
        work.place,
        Place::Part {
            at: card("5"),
            root: None
        }
    );
    let in_board = Query::WorkingInParts {
        resource: card("5").resource,
        page: PageRequest::first(10),
    };
    let Reply::Working(parts) = chain.query(PROGRAM, &in_board).unwrap() else {
        panic!()
    };
    assert_eq!(
        parts.items, page.items,
        "the board answers its card's work at once"
    );
    let elsewhere = Query::WorkingInParts {
        resource: ::conversations::Resource::new(BOARDS, "board", "2"),
        page: PageRequest::first(10),
    };
    let Reply::Working(none) = chain.query(PROGRAM, &elsewhere).unwrap() else {
        panic!()
    };
    assert!(none.items.is_empty());
    world.chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "done" }]),
        "end_turn",
    );
    let Reply::Working(after) = chain.query(PROGRAM, &in_board).unwrap() else {
        panic!()
    };
    assert!(after.items.is_empty(), "a settled turn leaves its part");
}

#[test]
fn bound_conversation_does_not_publish_in_an_incidentally_touched_room() {
    let world = bound_world();
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::CreateChannel {
                channel_id: "elsewhere".into(),
                name: "elsewhere".into(),
                post_policy: chat::PostPolicy::Open,
            },
        )
        .unwrap();
    world.opened("bound", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"elsewhere-post","name":"post","input":{"at":room_at("elsewhere"),"text":"coordination"}}
        ]),
        "tool_use",
    );
    let Reply::Activity(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::Activity {
                channel: "elsewhere".into(),
                page: PageRequest::first(20),
                tool_limit: Some(20),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(page.items.is_empty());
    assert_eq!(shown(&world.chain).len(), 1);
}

#[test]
fn settled_wait_tools_do_not_reappear_when_the_wait_wakes() {
    let world = super::schedule::schemed();
    bind(&world);
    let thread = world.opened("wait-wake", "wait", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event":{"height":100}}))],
    );
    super::schedule::rested(&world, 5);
    world.chain.at(100, 0);
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let Reply::ActivityTools(tools) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(20),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(tools.items.is_empty());
}

#[test]
fn reviewer750_thread_bound_sidepost_preserves_own_activity() {
    let world = world();
    world
        .chain
        .submit(
            signed(ADA),
            ::conversations::PROGRAM,
            &::conversations::Op::Post {
                at: ::conversations::Address::in_thread(chat::room("general"), None),
                message_id: "root".into(),
                blocks: ::conversations::parse_message("root"),
                in_timeline: false,
            },
        )
        .unwrap();
    let ::conversations::Reply::Message(Some(root)) = world
        .chain
        .query(
            ::conversations::PROGRAM,
            &::conversations::Query::MessageById {
                message_id: "root".into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let root = root.seq;
    let thread = number(
        world
            .chain
            .submit(
                signed(ADA),
                PROGRAM,
                &Op::OpenThread {
                    agent: world.agent,
                    place: Place::Thread {
                        channel: "general".into(),
                        root,
                    },
                },
            )
            .unwrap(),
    );
    world
        .chain
        .submit(
            signed(ADA),
            ::conversations::PROGRAM,
            &::conversations::Op::Post {
                at: ::conversations::Address::in_thread(chat::room("general"), Some(root)),
                message_id: "bound-input".into(),
                blocks: ::conversations::parse_message(&format!("<@{}> work", world.agent)),
                in_timeline: false,
            },
        )
        .unwrap();
    assert_eq!(shown(&world.chain)[0].conversation, thread);
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{"type":"tool_use","id":"side-post","name":"post","input":{"at":room_at("general"),"text":"coordination"}}]),
        "tool_use",
    );
    let visible = shown(&world.chain);
    assert_eq!(
        visible.len(),
        1,
        "side-post erased the bound conversation activity"
    );
    assert_eq!(
        visible[0].place,
        Place::Thread {
            channel: "general".into(),
            root
        }
    );
}

#[test]
fn reviewer750_activity_tools_invalidation_includes_lifecycle() {
    use ::program::Reads;
    let query = Query::ActivityTools {
        conversation: 1,
        page: PageRequest::first(1),
    };
    assert!(
        query.touched_by(PROGRAM, &[crate::state::THREADS.key(&1u64)]),
        "thread lifecycle now changes tools visibility"
    );
}
#[test]
fn canonical_origin_invalidates_all_public_work_queries() {
    use ::program::Reads;
    let queries = [
        Query::Activity {
            channel: "general".into(),
            page: PageRequest::first(1),
            tool_limit: None,
        },
        Query::CurrentWork {
            channel: "general".into(),
            thread: None,
            page: PageRequest::first(1),
        },
        Query::PostedWork {
            channel: "general".into(),
            thread: None,
            page: PageRequest::first(1),
        },
    ];
    for query in queries {
        assert!(query.touched_by(PROGRAM, &[crate::state::ACTIVITY_ORIGINS.key(&1u64)]));
    }
}

#[test]
fn reviewer750_activity_invalidation_includes_binding() {
    use ::program::Reads;
    let query = Query::Activity {
        channel: "general".into(),
        page: PageRequest::first(1),
        tool_limit: None,
    };
    assert!(
        query.touched_by(
            PROGRAM,
            &[crate::state::BOUND.key(&(1u64, "chat/general".to_owned()))]
        ),
        "binding now changes activity visibility"
    );
}

#[test]
fn reviewer750_wait_batch_retains_still_running_tools() {
    let world = super::woken::waking();
    bind(&world);
    let thread = world.opened("wait-batch", "work", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"read","name":"chat_channels","input":{}},
            {"type":"tool_use","id":"wait","name":"wait_for","input":{"event":{"height":100}}}
        ]),
        "tool_use",
    );
    assert_eq!(thread_row(&world.chain, thread).open_calls, 2);
    let Reply::ActivityTools(tools) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(20),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(
        tools.items.iter().any(|row| row.id == "read"),
        "still-running read vanished: {:?}",
        tools.items
    );
}

#[test]
fn reviewer750_legacy_wait_tools_do_not_revive_on_wake() {
    let world = super::woken::waking();
    bind(&world);
    let thread = world.opened("legacy-wait", "wait", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event":{"height":100}}))],
    );
    super::schedule::rested(&world, 5);
    world.chain.at(99, 0);
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    crate::state::ACTIVITY_CALLS.insert(&ctx, &(thread, "wait".to_owned()));
    let tools = || match world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(20),
            },
        )
        .unwrap()
    {
        Reply::ActivityTools(tools) => tools,
        _ => panic!(),
    };
    assert!(
        tools().items.is_empty(),
        "legacy tools must be hidden while waiting"
    );
    world.chain.at(101, 0);
    assert_ne!(
        thread_row(&world.chain, thread).asking,
        Asking::Idle,
        "challenge requires real wake"
    );
    assert!(
        tools().items.is_empty(),
        "legacy completed tools revived on wake: {:?}",
        tools().items
    );
}

#[test]
fn reviewer750_sync_arrived_continuation_keeps_completed_outcome() {
    let world = bound_world();
    let prompt = crate::config::PromptConfig {
        config: scout(),
        pin: pin_of(PROVIDER),
        tool_continuation: crate::config::ToolContinuation::Sync,
        also_posts_in: Vec::new(),
    };
    commit(&world.chain, ADA, CONFIG, &prompt.write());
    let thread = world.opened("sync-retain", "work", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{"type":"tool_use","id":"read","name":"chat_channels","input":{}}]),
        "tool_use",
    );
    assert_eq!(thread_row(&world.chain, thread).asking, Asking::Idle);
    world.chain.at(4, 0);
    let_call_run(&world.chain, "read");
    assert_eq!(shown(&world.chain).len(), 1);
    assert!(
        shown(&world.chain)[0]
            .tools
            .items
            .iter()
            .any(|tool| tool.id == "read" && matches!(tool.state, CallState::Done { .. }))
    );
    world.chain.at(7, 0);
    assert!(matches!(
        thread_row(&world.chain, thread).asking,
        Asking::Asked { .. }
    ));
    let Reply::ActivityTools(tools) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(20),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(
        tools
            .items
            .iter()
            .any(|tool| tool.id == "read" && matches!(tool.state, CallState::Done { .. })),
        "completed outcome removed at Arrived continuation: {:?}",
        tools.items
    );
}

#[test]
fn current_tool_slice_skips_completed_prefix_and_keeps_outcome_query() {
    let world = bound_world();
    let thread = world.opened("current-slice", "work", Some(WINDOW));
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    for (id, state) in [
        (
            "a",
            CallState::Done {
                height: 1,
                failed: false,
            },
        ),
        ("b", CallState::Voided { height: 1 }),
        ("c", CallState::Relaying),
        ("d", CallState::Writing),
    ] {
        crate::state::CALLS.put(
            &ctx,
            &(thread, id.into()),
            &CallRow {
                thread,
                id: id.into(),
                tool: id.into(),
                input: "private".into(),
                made: 1,
                state,
            },
        );
        crate::state::ACTIVITY_CALLS.insert(&ctx, &(thread, id.into()));
    }
    let Reply::Activity(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::CurrentWork {
                channel: "general".into(),
                page: PageRequest::first(1),
                thread: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items[0].tools.items[0].id, "c");
    assert!(page.items[0].tools.next.is_some());
    let Reply::ActivityTools(outcomes) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(outcomes.items[0].id, "a");
    assert!(matches!(outcomes.items[0].state, CallState::Done { .. }));
}

#[test]
fn activity_continuation_reaches_preparing_thread_after_waiting_channel() {
    let world = super::schedule::schemed();
    bind(&world);
    let first = world.opened("overlap", "first", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event": {"height": 100}}))],
    );
    super::schedule::rested(&world, 5);
    let second: u64 = abi::decode(
        &world
            .chain
            .submit(
                signed(ADA),
                PROGRAM,
                &Op::OpenThread {
                    agent: world.agent,
                    place: Place::Thread {
                        channel: "general".into(),
                        root: 1,
                    },
                },
            )
            .unwrap(),
    )
    .unwrap();
    world
        .chain
        .submit(
            signed(ADA),
            ::conversations::PROGRAM,
            &::conversations::Op::Post {
                at: ::conversations::Address::in_thread(chat::room("general"), Some(1)),
                message_id: "second".into(),
                blocks: ::conversations::parse_message(&format!("<@{}> second", world.agent)),
                in_timeline: false,
            },
        )
        .unwrap();
    let query = || Query::Activity {
        channel: "general".into(),
        page: PageRequest::first(10),
        tool_limit: None,
    };
    let Reply::Activity(both) = world.chain.query(PROGRAM, &query()).unwrap() else {
        panic!()
    };
    assert_eq!(both.items.len(), 2);
    assert!(both.items.iter().any(|row| row.conversation == first));
    assert!(both.items.iter().any(|row| row.conversation == second
        && row.place
            == Place::Thread {
                channel: "general".into(),
                root: 1
            }));
    let Reply::Activity(first_page) = world
        .chain
        .query(
            PROGRAM,
            &Query::Activity {
                channel: "general".into(),
                page: PageRequest::first(1),
                tool_limit: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(first_page.items.len(), 1);
    assert_eq!(first_page.items[0].conversation, first);
    assert_eq!(first_page.items[0].state, ActivityState::Waiting);
    assert!(matches!(first_page.items[0].place, Place::Channel { .. }));
    assert!(first_page.next.is_some());
    let Reply::Activity(second_page) = world
        .chain
        .query(
            PROGRAM,
            &Query::Activity {
                channel: "general".into(),
                page: PageRequest::resume(first_page.next, 1),
                tool_limit: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(second_page.items[0].conversation, second);
    assert!(matches!(
        second_page.items[0].state,
        ActivityState::Preparing
    ));
}

#[test]
fn current_work_selects_state_and_place_before_paging() {
    let world = bound_world();
    let first = world.opened("overlap", "first", Some(WINDOW));
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    for id in 100..104 {
        let mut row = crate::state::THREADS.get(&ctx, &first).unwrap().unwrap();
        row.id = id;
        row.agent = id;
        row.asking = if id == 100 {
            Asking::Idle
        } else {
            Asking::Asked { upto: 1 }
        };
        row.last_input = row.seen;
        let place = if id == 101 {
            Place::Thread {
                channel: "general".into(),
                root: 9,
            }
        } else {
            Place::Channel {
                channel: "general".into(),
            }
        };
        row.place = place.key();
        crate::state::THREADS.put(&ctx, &id, &row);
        crate::state::BOUND.put(
            &ctx,
            &(row.agent, row.place.clone()),
            &crate::state::Binding {
                thread: id,
                place: place.clone(),
            },
        );
        crate::state::ACTIVITY_PLACES.put(&ctx, &("general".into(), id), &place);
    }
    let mut row = crate::state::THREADS.get(&ctx, &first).unwrap().unwrap();
    row.asking = Asking::Idle;
    row.seen = row.last_input;
    crate::state::THREADS.put(&ctx, &first, &row);
    let read = |thread, page| {
        let Reply::Activity(page) = world
            .chain
            .query(
                PROGRAM,
                &Query::CurrentWork {
                    channel: "general".into(),
                    thread,
                    page,
                },
            )
            .unwrap()
        else {
            panic!()
        };
        page
    };
    let first = read(None, PageRequest::first(1));
    assert_eq!(
        first
            .items
            .iter()
            .map(|row| row.conversation)
            .collect::<Vec<_>>(),
        vec![102]
    );
    assert!(first.next.is_some());
    assert!(
        world
            .chain
            .query::<_, Reply>(
                PROGRAM,
                &Query::CurrentWork {
                    channel: "general".into(),
                    thread: Some(9),
                    page: PageRequest::resume(first.next.clone(), 1),
                }
            )
            .is_err()
    );
    let second = read(None, PageRequest::resume(first.next, 1));
    assert_eq!(second.items[0].conversation, 103);
    assert!(second.next.is_none());
    let thread = read(Some(9), PageRequest::first(1));
    assert_eq!(thread.items[0].conversation, 101);
    assert!(thread.next.is_none());
    assert!(read(Some(10), PageRequest::first(1)).items.is_empty());
}

fn posted_work(chain: &MockChain) -> PageResponse<PostedWork> {
    work_in(chain, "general", None)
}

fn work_in(chain: &MockChain, channel: &str, thread: Option<u64>) -> PageResponse<PostedWork> {
    let Reply::PostedWork(page) = chain
        .query(
            PROGRAM,
            &Query::PostedWork {
                channel: channel.into(),
                thread,
                page: PageRequest::first(10),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page
}

#[test]
fn successful_post_tracks_same_turn_then_clears_before_next_turn() {
    let world = bound_world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    assert_eq!(posted_work(&world.chain).items[0].message, None);
    super::schedule::turn(
        &world,
        3,
        &[
            (
                "post",
                "post",
                json!({"at":room_at("general"),"text":"working"}),
            ),
            ("look", "chat_channels", json!({})),
        ],
    );
    let work = posted_work(&world.chain);
    assert_eq!(
        work.items[0].message.as_deref(),
        Some(format!("harness-{thread}-post").as_str())
    );
    assert_eq!(work.items[0].activity.conversation, thread);
    assert_eq!(work.items[0].activity.state, ActivityState::Preparing);
    world.chain.at(5, 0);
    model_says(
        &world.chain,
        json!([{"type":"tool_use","id":"read","name":"chat_channels","input":{}}]),
        "tool_use",
    );
    let work = posted_work(&world.chain);
    assert!(work.items[0].message.is_some());
    assert_eq!(work.items[0].activity.tools.items[0].name, "chat_channels");
    world.chain.at(6, 0);
    let_call_run(&world.chain, "read");
    world.chain.at(7, 0);
    model_says(
        &world.chain,
        json!([{"type":"text","text":"done"}]),
        "end_turn",
    );
    assert!(
        posted_work(&world.chain)
            .items
            .iter()
            .all(|work| work.message.is_none())
    );
    world.chain.at(8, 0);
    world.mention("next", "again");
    assert_eq!(posted_work(&world.chain).items[0].message, None);
}

#[test]
fn failed_post_never_attaches_and_wait_clears_a_successful_post() {
    let world = super::schedule::schemed();
    bind(&world);
    let thread = world.opened("input", "hello", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("bad", "post", json!({"at":room_at("absent"),"text":"no"}))],
    );
    assert_eq!(posted_work(&world.chain).items[0].message, None);
    super::schedule::turn(
        &world,
        5,
        &[
            (
                "ok",
                "post",
                json!({"at":room_at("general"),"text":"working"}),
            ),
            ("wait", "wait_for", json!({"event":{"height":100}})),
        ],
    );
    assert!(posted_work(&world.chain).items[0].message.is_some());
    super::schedule::rested(&world, 7);
    assert!(
        posted_work(&world.chain)
            .items
            .iter()
            .all(|work| work.message.is_none()),
        "wait={:?} work={:?} threads={:?}",
        result_of(&world.chain, thread, "wait"),
        posted_work(&world.chain),
        world.threads()
    );
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    assert!(crate::state::ACTIVITY_POSTS.all(&ctx).unwrap().is_empty());
}

#[test]
fn posted_work_invalidation_includes_post_identity_and_lifecycle() {
    use ::program::Reads;
    let query = Query::PostedWork {
        channel: "general".into(),
        thread: None,
        page: PageRequest::first(1),
    };
    assert!(query.touched_by(
        PROGRAM,
        &[crate::state::ACTIVITY_POSTS.key(&(1u64, "chat/general".to_owned()))]
    ));
    assert!(query.touched_by(PROGRAM, &[crate::state::THREADS.key(&1u64)]));
    assert!(query.touched_by(
        PROGRAM,
        &[crate::state::CALLS.key(&(1u64, "read".to_owned()))]
    ));
    assert!(query.touched_by(
        PROGRAM,
        &[crate::state::CALL_POSITIONS.key(&(1u64, "read".to_owned()))]
    ));
    assert!(query.touched_by(
        PROGRAM,
        &[crate::state::POST_PLACES.key(&(1u64, "read".to_owned()))]
    ));
}

#[test]
fn a_later_successful_post_replaces_only_its_conversations_attachment_and_close_clears_it() {
    let world = bound_world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[
            (
                "first",
                "post",
                json!({"at":room_at("general"),"text":"first"}),
            ),
            ("look-1", "chat_channels", json!({})),
        ],
    );
    assert_eq!(
        posted_work(&world.chain).items[0].message,
        Some(format!("harness-{thread}-first"))
    );
    super::schedule::turn(
        &world,
        5,
        &[
            (
                "second",
                "post",
                json!({"at":room_at("general"),"text":"second"}),
            ),
            ("look-2", "chat_channels", json!({})),
        ],
    );
    assert_eq!(
        posted_work(&world.chain).items[0].message,
        Some(format!("harness-{thread}-second"))
    );
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert!(posted_work(&world.chain).items.is_empty());
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    assert!(crate::state::ACTIVITY_POSTS.all(&ctx).unwrap().is_empty());
}

#[test]
fn posted_work_keeps_same_agent_conversations_and_panes_independent() {
    let world = bound_world();
    let first = world.opened("input", "hello", Some(WINDOW));
    let second = first + 1;
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    let mut row = crate::state::THREADS.get(&ctx, &first).unwrap().unwrap();
    row.id = second;
    let place = Place::Thread {
        channel: "general".into(),
        root: 1,
    };
    row.place = place.key();
    crate::state::THREADS.put(&ctx, &second, &row);
    crate::state::BOUND.put(
        &ctx,
        &(row.agent, row.place.clone()),
        &crate::state::Binding {
            thread: second,
            place: place.clone(),
        },
    );
    crate::state::ACTIVITY_PLACES.put(&ctx, &("general".into(), second), &place);
    crate::state::ACTIVITY_POSTS.put(&ctx, &(first, "chat/general".into()), &"first-post".into());
    crate::state::ACTIVITY_POSTS.put(&ctx, &(second, place.key()), &"second-post".into());
    let read = |thread| {
        let Reply::PostedWork(page) = world
            .chain
            .query(
                PROGRAM,
                &Query::PostedWork {
                    channel: "general".into(),
                    thread,
                    page: PageRequest::first(10),
                },
            )
            .unwrap()
        else {
            panic!()
        };
        page.items
    };
    let main = read(None);
    let replies = read(Some(1));
    assert_eq!(main.len(), 1);
    assert_eq!(replies.len(), 1);
    assert_eq!(main[0].activity.agent, replies[0].activity.agent);
    assert_eq!(main[0].activity.conversation, first);
    assert_eq!(replies[0].activity.conversation, second);
    assert_eq!(main[0].message.as_deref(), Some("first-post"));
    assert_eq!(replies[0].message.as_deref(), Some("second-post"));
    crate::public_activity::clear_posts(&ctx, second).unwrap();
    assert_eq!(read(None)[0].message.as_deref(), Some("first-post"));
    assert!(read(Some(1))[0].message.is_none());
}

#[test]
fn a_canonical_sidepost_cannot_move_work_to_another_room() {
    let world = world();
    let thread = world.opened("canonical-room", "hello", Some(WINDOW));
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::CreateChannel {
                channel_id: "elsewhere".into(),
                name: "elsewhere".into(),
                post_policy: chat::PostPolicy::Open,
            },
        )
        .unwrap();
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"side","name":"post","input":{"at":room_at("elsewhere"),"text":"public sidepost"}}
        ]),
        "tool_use",
    );
    let [work] = &posted_work(&world.chain).items[..] else {
        panic!("the originating public turn stays visible")
    };
    assert_eq!(work.activity.conversation, thread);
    assert_eq!(
        work.activity.place,
        Place::Channel {
            channel: "general".into()
        }
    );
    assert!(work.activity.text.is_empty());
    assert!(work.message.is_none());
    assert!(work_in(&world.chain, "elsewhere", None).items.is_empty());
}

#[test]
fn canonical_new_turn_uses_its_exact_thread_and_direct_input_moves_it_there() {
    let world = world();
    let thread = world.opened("canonical-first", "hello", Some(WINDOW));
    let ::conversations::Reply::Message(Some(root)) = world
        .chain
        .query(
            ::conversations::PROGRAM,
            &::conversations::Query::MessageById {
                message_id: "canonical-first".into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type":"text", "text":"done" }]),
        "end_turn",
    );
    assert!(posted_work(&world.chain).items.is_empty());
    world.chain.at(4, 0);
    world
        .chain
        .submit(
            signed(ADA),
            ::conversations::PROGRAM,
            &::conversations::Op::Post {
                at: ::conversations::Address::in_thread(chat::room("general"), Some(root.seq)),
                message_id: "canonical-thread".into(),
                blocks: ::conversations::parse_message(&format!("<@{}> here", world.agent)),
                in_timeline: false,
            },
        )
        .unwrap();
    assert!(posted_work(&world.chain).items.is_empty());
    world.answered();
    let [work] = &work_in(&world.chain, "general", Some(root.seq)).items[..] else {
        panic!("the new exact thread owns the work")
    };
    assert_eq!(work.activity.conversation, thread);
    assert_eq!(work.activity.state, ActivityState::Preparing);
    world.chain.at(5, 0);
    model_says(
        &world.chain,
        json!([{ "type":"text", "text":"done" }]),
        "end_turn",
    );
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::CreateDmChannel {
                counterpart: world.agent,
                name: "private".into(),
            },
        )
        .unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.chain.at(6, 0);
    world.post(ADA, &room, "canonical-private", "private work");
    assert!(posted_work(&world.chain).items.is_empty());
    assert!(
        work_in(&world.chain, "general", Some(root.seq))
            .items
            .is_empty()
    );
    let [work] = &work_in(&world.chain, &room, None).items[..] else {
        panic!("the direct room it answers owns the work")
    };
    assert_eq!(work.activity.conversation, thread);
    assert_ne!(thread_row(&world.chain, thread).asking, Asking::Idle);
}

#[test]
fn held_private_input_cannot_retarget_or_keep_public_tool_activity() {
    let world = world();
    let thread = world.opened("canonical-held", "public work", Some(WINDOW));
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::CreateDmChannel {
                counterpart: world.agent,
                name: "private".into(),
            },
        )
        .unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post(ADA, &room, "private-held", "private work");
    assert_eq!(
        posted_work(&world.chain).items[0].activity.conversation,
        thread
    );
    assert!(work_in(&world.chain, &room, None).items.is_empty());
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"read","name":"chat_channels","input":{}}
        ]),
        "tool_use",
    );
    assert!(posted_work(&world.chain).items.is_empty());
    assert!(work_in(&world.chain, &room, None).items.is_empty());
    world.chain.at(4, 0);
    let_call_run(&world.chain, "read");
    assert!(posted_work(&world.chain).items.is_empty());
    assert!(work_in(&world.chain, &room, None).items.is_empty());
}

#[test]
fn canonical_scheduled_wake_keeps_its_public_origin() {
    let world = super::schedule::schemed();
    let thread = world.opened("canonical-wake", "resume this task", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event":{"height":10}}))],
    );
    super::schedule::rested(&world, 5);
    assert!(posted_work(&world.chain).items.is_empty());
    world.chain.at(11, 0);
    assert_ne!(thread_row(&world.chain, thread).asking, Asking::Idle);
    assert_eq!(
        posted_work(&world.chain).items[0].activity.conversation,
        thread
    );
}

#[test]
fn canonical_public_notice_ending_a_wait_uses_its_actual_pane() {
    for in_thread in [false, true] {
        let world = super::schedule::schemed();
        let thread = world.opened("canonical-notice", "wait here", Some(WINDOW));
        super::schedule::turn(
            &world,
            3,
            &[(
                "wait",
                "wait_for",
                json!({"event":{"message":{"channel":"general"}}}),
            )],
        );
        super::schedule::rested(&world, 5);
        let ::conversations::Reply::Message(Some(root)) = world
            .chain
            .query(
                ::conversations::PROGRAM,
                &::conversations::Query::MessageById {
                    message_id: "canonical-notice".into(),
                },
            )
            .unwrap()
        else {
            panic!()
        };
        let pane = in_thread.then_some(root.seq);
        world.chain.at(6, 0);
        world
            .chain
            .submit(
                signed(BO),
                ::conversations::PROGRAM,
                &::conversations::Op::Notify {
                    at: ::conversations::Address::in_thread(chat::room("general"), pane),
                    message_id: "ended-notice".into(),
                    notice: ::conversations::Notice {
                        kind: "pod".into(),
                        group: "activity".into(),
                        subject: "work".into(),
                        link: None,
                        status: ::conversations::message::Status::Failed,
                        detail: "ended".into(),
                        concerns: vec![world.agent],
                    },
                    by: None,
                    text: None,
                },
            )
            .unwrap();
        assert_ne!(thread_row(&world.chain, thread).asking, Asking::Idle);
        assert_eq!(
            work_in(&world.chain, "general", pane).items[0]
                .activity
                .conversation,
            thread
        );
        if in_thread {
            assert!(posted_work(&world.chain).items.is_empty());
        }
    }
}

#[test]
fn a_held_lifecycle_wake_cannot_restore_public_scope_after_private_input() {
    let world = super::schedule::schemed();
    let thread = world.opened("held-wake", "public task", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event":{"height":10}}))],
    );
    world.chain.at(5, 0);
    world.post(
        ADA,
        "general",
        "more-work",
        &format!("<@{}> continue", world.agent),
    );
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::CreateDmChannel {
                counterpart: world.agent,
                name: "private".into(),
            },
        )
        .unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.chain.at(6, 0);
    world.post(ADA, &room, "held-private-wake", "private task");
    world.chain.at(11, 0);
    assert_eq!(
        posted_work(&world.chain).items[0].activity.conversation,
        thread
    );
    model_says(
        &world.chain,
        json!([{ "type":"tool_use", "id":"held-read", "name":"chat_channels", "input":{} }]),
        "tool_use",
    );
    assert!(posted_work(&world.chain).items.is_empty());
    assert!(work_in(&world.chain, &room, None).items.is_empty());
}

#[test]
fn working_of_answers_the_conversations_asked_as_working_shows_them() {
    let world = world();
    let thread = world.opened("canonical-public", "hello", Some(WINDOW));
    let at = ::conversations::Address::of(chat::room("general"));
    let asked = |conversations: Vec<u64>| {
        let query = Query::WorkingOf {
            at: at.clone(),
            conversations,
        };
        match world.chain.query(PROGRAM, &query).unwrap() {
            Reply::WorkingOf(rows) => rows,
            other => panic!("{other:?}"),
        }
    };
    let paged = Query::Working {
        at: at.clone(),
        page: PageRequest::first(10),
    };
    let Reply::Working(page) = world.chain.query(PROGRAM, &paged).unwrap() else {
        panic!()
    };
    assert_eq!(page.items.len(), 1, "{page:?}");
    assert_eq!(asked(vec![thread + 1000, thread, thread]), page.items);
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "private model text" }]),
        "end_turn",
    );
    assert!(
        asked(vec![thread]).is_empty(),
        "a turn that ended works no more"
    );
}

#[test]
fn marks_written_names_what_a_block_placed_and_wrote_but_not_a_growing_draft() {
    let at = ::conversations::Address::of(chat::room("general"));
    let room = crate::rooms::of(&at);
    let keys = vec![
        crate::state::ACTIVITY_PLACES.key(&(room, 7u64)),
        crate::state::ACTIVITY_PLACES.key(&("elsewhere".to_owned(), 8u64)),
        crate::Written::Partial(9).key(),
        crate::state::RETRIES.key(&11u64),
    ];
    let written = crate::marks_written(&keys, &at);
    assert_eq!(written.placed, [7].into());
    assert_eq!(written.own, [11].into());
    assert!(!written.bound);
    let bound = vec![crate::state::BOUND.key(&(5u64, "chat/general".to_owned()))];
    assert!(crate::marks_written(&bound, &at).bound);
}

#[test]
fn marks_in_parts_written_names_each_part_placed_and_what_a_block_wrote_but_not_a_growing_draft() {
    let board = ::conversations::Resource::new(BOARDS, "board", "1");
    let whole = crate::rooms::of(&::conversations::Address::of(board.clone()));
    let part = crate::rooms::of(&card("5"));
    let keys = vec![
        crate::state::ACTIVITY_PARTS.key(&(whole, part, 7u64)),
        crate::state::ACTIVITY_PARTS.key(&(
            "/elsewhere".to_owned(),
            "/elsewhere#card:1".to_owned(),
            8u64,
        )),
        crate::Written::Partial(9).key(),
        crate::state::RETRIES.key(&11u64),
    ];
    let written = crate::marks_in_parts_written(&keys, &board);
    assert_eq!(written.placed, [(card("5"), 7)]);
    assert_eq!(written.own, [11].into());
    assert!(!written.bound);
    let bound = vec![crate::state::BOUND.key(&(5u64, "chat/general".to_owned()))];
    assert!(crate::marks_in_parts_written(&bound, &board).bound);
}

#[test]
fn a_turn_counts_its_tool_calls_and_names_the_last_until_it_closes() {
    let world = bound_world();
    let thread = world.opened("count", "read", Some(WINDOW));
    let turns = |chain: &MockChain| {
        let asked = Query::WorkingTurns {
            conversations: vec![thread + 1, thread],
        };
        let Reply::WorkingTurns(turns) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        turns
    };
    assert!(turns(&world.chain).is_empty());
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"a","name":"chat_channels","input":{}},
            {"type":"tool_use","id":"b","name":"chat_messages","input":{}}
        ]),
        "tool_use",
    );
    assert_eq!(
        turns(&world.chain),
        [WorkingTurn {
            conversation: thread,
            tools: 2,
            latest: "chat_messages".into(),
        }]
    );
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert!(turns(&world.chain).is_empty());
}

#[test]
fn a_conversation_s_link_by_number_reads_as_its_title() {
    let world = bound_world();
    let thread = world.opened("titled", "hello", Some(WINDOW));
    let Reply::Thread(Some(row)) = world
        .chain
        .query(PROGRAM, &Query::Thread { thread })
        .unwrap()
    else {
        panic!()
    };
    let path: Vec<String> = conversation_path(world.agent, thread).into();
    let asked = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![path.clone()],
        page: PageRequest::first(1),
    });
    let Reply::LinkPreviews(labels) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(labels.items, [(path, Some(row.title))]);
}

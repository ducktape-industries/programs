//! A chat room's rules reach a conversation once, ahead of the first message it hears from the
//! room, as the meta's text or a named file's content, and again once they change, once the file
//! moves, and once a summary may have left them out.
use super::*;

const FRENCH: &str = "Write in French.";
const ENGLISH: &str = "Write in English.";
const FILE: &str = "/shared/rules.md";

pub(super) fn set_rules(world: &World, value: &str) {
    set_rules_of(world, "general", value);
}

pub(super) fn set_rules_of(world: &World, room: &str, value: &str) {
    let op = chat::Op::SetChannelMeta {
        channel_id: room.into(),
        key: chat::RULES.into(),
        value: value.into(),
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn clear_rules(world: &World) {
    let op = chat::Op::RemoveChannelMeta {
        channel_id: "general".into(),
        key: chat::RULES.into(),
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn posts(world: &World) -> Vec<String> {
    let chain = &world.chain;
    let threads = world.threads().into_iter();
    threads
        .flat_map(|row| frames(chain, row.id).into_iter().chain(held(chain, row.id)))
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn as_text(rules: &str) -> String {
    format!("harness rules room=\"general\" channel=general\n{rules}")
}

fn from_file(path: &str, rules: &str) -> String {
    format!("harness rules room=\"general\" channel=general file={path}\n{rules}")
}

const GONE: &str = "harness rules room=\"general\" channel=general none";

fn told(world: &World) -> Vec<String> {
    let posts = posts(world).into_iter();
    posts
        .filter(|text| text.starts_with("harness rules "))
        .collect()
}

#[test]
fn rules_come_once_ahead_of_the_message_and_again_when_they_change() {
    let world = world();
    let chain = &world.chain;
    set_rules(&world, FRENCH);
    world.opened("m1", "first", Some(WINDOW));
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    assert!(sent.contains(FRENCH), "the model reads them: {sent}");
    world.mention("m2", "second");
    let heard = posts(&world);
    let [rules, first, second] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert_eq!(rules, &as_text(FRENCH));
    assert!(first.ends_with("first"), "{first}");
    assert!(second.ends_with("second"), "{second}");

    set_rules(&world, ENGLISH);
    world.mention("m3", "third");
    clear_rules(&world);
    world.mention("m4", "fourth");
    world.mention("m5", "fifth");
    let heard = posts(&world);
    let at = |text: &str| heard.iter().position(|said| said == text).unwrap();
    assert!(heard[at(&as_text(ENGLISH)) + 1].ends_with("third"));
    assert!(heard[at(GONE) + 1].ends_with("fourth"));
    let rules = vec![as_text(FRENCH), as_text(ENGLISH), GONE.to_owned()];
    assert_eq!(told(&world), rules, "nothing again while they stay");
}

#[test]
fn a_path_brings_its_files_content_again_once_the_file_moves() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, FILE, "Be brief.");
    set_rules(&world, FILE);
    world.mention("m1", "first");
    world.mention("m2", "second");
    commit(chain, ADA, FILE, "Be briefer.");
    world.mention("m3", "third");
    set_rules(&world, "/nowhere/rules.md");
    world.mention("m4", "fourth");
    let rules = vec![
        from_file(FILE, "Be brief."),
        from_file(FILE, "Be briefer."),
        as_text("/nowhere/rules.md"),
    ];
    assert_eq!(told(&world), rules, "a path naming no file is the text");
}

#[test]
fn a_summary_brings_the_rules_back_with_the_next_message() {
    let world = world();
    let chain = &world.chain;
    set_rules(&world, FRENCH);
    world.opened("m1", "remember the plan", Some(2_000));
    chain.at(3, 0);
    let noted = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, noted, "end_turn", 1000);
    world.mention("m2", "and now?");
    assert_eq!(told(&world).len(), 1, "once before the summary");
    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    chain.at(5, 0);
    let still = json!([{ "type": "text", "text": "Still on it." }]);
    model_says(chain, still, "end_turn");
    world.mention("m3", "once more");
    assert_eq!(told(&world), vec![as_text(FRENCH), as_text(FRENCH)]);
    let heard = posts(&world);
    let [.., rules, last] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert_eq!(rules, &as_text(FRENCH));
    assert!(last.ends_with("once more"), "{last}");
}

fn summarizing_in_its_room() -> World {
    let world = world();
    let chain = &world.chain;
    let place = super::conversations::in_room("general");
    let thread = super::conversations::bind(&world, ADA, place).unwrap();
    set_rules(&world, FRENCH);
    assert_eq!(world.opened("m1", "remember the plan", Some(2_000)), thread);
    chain.at(3, 0);
    let noted = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, noted, "end_turn", 1000);
    world.mention("m2", "and now?");
    world
}

#[test]
fn a_bound_conversation_gets_its_rules_back_as_it_resumes_after_a_summary() {
    let world = summarizing_in_its_room();
    let chain = &world.chain;
    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert_eq!(sent.matches(FRENCH).count(), 1, "{sent}");
    assert!(sent.contains("and now?"));
}

#[test]
fn a_summary_keeps_the_rule_a_message_brought_while_it_was_written() {
    let world = summarizing_in_its_room();
    let chain = &world.chain;
    set_rules(&world, ENGLISH);
    world.mention("m3", "the plan changed");
    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert_eq!(sent.matches(ENGLISH).count(), 1, "{sent}");
    assert!(sent.contains("the plan changed"));
    chain.at(5, 0);
    super::kept::done(chain);
    world.mention("m4", "once more");
    assert_eq!(told(&world), [as_text(FRENCH), as_text(ENGLISH)]);
}

#[test]
fn a_file_with_storages_alone_is_told_once_it_reads_and_the_message_never_waits_for_a_dead_one() {
    let world = world();
    let chain = &world.chain;
    let chunk = copies::chunk(b"Be brief.");
    commit(chain, ADA, FILE, "Be brief.");
    set_rules(&world, FILE);
    chain.stow_away(&chunk);
    chain.drop_blob(&chunk);
    let hears = |id: &str, text: &str| {
        world.post_owing(ADA, "general", id, &format!("<@{}> {text}", world.agent));
        copies::files_answer(chain);
        world.answered();
    };
    hears("m1", "first");
    let heard = posts(&world);
    let [rules, first] = &heard[..] else {
        panic!("{heard:?}")
    };
    let unread = from_file(FILE, &format!("({FILE} does not read: "));
    assert!(rules.starts_with(&unread), "{rules}");
    assert!(first.ends_with("first"), "{first}");

    chain.put_blob(files::CHUNK, b"Be brief.".to_vec()).unwrap();
    hears("m2", "second");
    hears("m3", "third");
    let told = told(&world);
    assert_eq!(told[1..], [from_file(FILE, "Be brief.")], "once it reads");
}

#[test]
fn a_file_that_changes_while_it_is_read_is_told_once_as_it_is_now() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, FILE, "Be brief.");
    set_rules(&world, FILE);
    chain.stow_away(&copies::chunk(b"Be brief."));
    world.post_owing(ADA, "general", "m1", &format!("<@{}> first", world.agent));
    assert!(copies::files_are_asked(chain));
    commit(chain, ADA, FILE, "Be briefer.");
    copies::files_answer(chain);
    world.answered();
    world.mention("m2", "second");
    assert_eq!(told(&world), [from_file(FILE, "Be briefer.")]);
}

mod given {
    use super::*;
    use ::program::{Program, QueryCtx};
    use resource_trait::{Access, Described, Readers, Resource, Resources, What};

    const DESK: &str = "desk";
    const START: &str = "Say what you understood before starting.";
    const PRIVATE: &str = "Send the itinerary to Jane.";

    struct Desk;

    impl Program for Desk {
        const NAME: &'static str = DESK;
        const IMPLEMENTS: Option<::program::implements::Implements> =
            Some(::program::implements!(Desk: resource_trait));
        type Op = ();
        type Query = ();
        type Reply = ();

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    impl Resources for Desk {
        fn access(_: &QueryCtx, kind: &str, _: &str) -> Result<Option<Access>, Error> {
            Ok(Some(match kind {
                "private" => Access {
                    rules: Some(PRIVATE.into()),
                    readers: Readers::Peers(vec![7]),
                    ..Access::OPEN
                },
                "refused" => return Err(::program::wrong_state("no rules today")),
                "gone" => return Ok(None),
                _ => Access {
                    rules: Some(START.into()),
                    ..Access::OPEN
                },
            }))
        }

        fn keeps_to(_: &QueryCtx, _: &str, _: &str) -> Result<Vec<Resource>, Error> {
            Ok(vec![
                Resource::new(DESK, "refused", "1"),
                Resource::new(DESK, "private", "1"),
                Resource::new(DESK, "gone", "1"),
                chat::room("general"),
                chat::room("general"),
            ])
        }

        fn describe(_: &QueryCtx, _: What) -> Result<Option<Described>, Error> {
            Ok(None)
        }
    }

    fn at() -> Resource {
        Resource::new(DESK, "job", "9")
    }

    fn working() -> World {
        let mut world = world();
        world.chain.seat::<Desk>(DESK);
        let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
        crate::covers::GIVERS.insert(&ctx, &DESK.to_owned());
        world
    }

    fn given(world: &World) {
        let chain = &world.chain;
        has_work(world, &at(), world.ada, &[world.agent]);
        copies::files_answer(chain);
        chain.at(2, 0);
        copies::files_answer(chain);
        learn(chain, Some(WINDOW));
        copies::files_answer(chain);
    }

    fn asked(world: &World) -> String {
        let chain = &world.chain;
        let (request, _) = open_request(chain);
        let sent = provider_body(chain, &request)["messages"].to_string();
        chain.at(chain.env(PROGRAM).height + 1, 0);
        super::super::kept::done(chain);
        copies::files_answer(chain);
        if !called(chain).is_empty() {
            let (request, _) = open_request(chain);
            let rest = provider_body(chain, &request)["messages"].to_string();
            assert!(rest.contains("harness resting "), "{rest}");
            chain.at(chain.env(PROGRAM).height + 1, 0);
            super::super::kept::done(chain);
        }
        assert!(called(chain).is_empty());
        sent
    }

    fn goes_on(world: &World) -> String {
        let tell = Op::Tell {
            resource: at(),
            agent: world.agent,
            by: world.ada,
            text: "The offers are in.".into(),
        };
        let chain = &world.chain;
        chain
            .submit(Origin::Program(DESK.into()), PROGRAM, &tell)
            .unwrap();
        copies::files_answer(chain);
        asked(world)
    }

    #[test]
    fn a_task_without_a_message_brings_its_own_rules_and_the_rooms_as_they_change() {
        let world = working();
        set_rules(&world, FRENCH);
        given(&world);
        let first = asked(&world);
        assert!(first.contains("given to you"), "{first}");
        assert_eq!(first.matches(START).count(), 1, "{first}");
        assert_eq!(first.matches(FRENCH).count(), 1, "{first}");
        assert!(first.find(START) < first.find(FRENCH));
        assert!(first.contains("these win."), "{first}");
        assert!(!first.contains(PRIVATE));
        assert_eq!(told(&world).len(), 2);
        set_rules(&world, ENGLISH);
        assert!(goes_on(&world).contains(ENGLISH));
        clear_rules(&world);
        assert!(goes_on(&world).contains("channel=general none"));
        goes_on(&world);
        assert_eq!(told(&world).len(), 4, "one more per change");
    }

    fn restrict_chat(world: &mut World) {
        world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        let restrict = access::Op::SetReaders {
            program: chat::PROGRAM.into(),
            policy: Some(1),
        };
        world
            .chain
            .submit(Origin::Program("valset".into()), "access", &restrict)
            .unwrap();
    }

    #[test]
    fn a_room_that_stops_lending_its_rules_is_withdrawn_once() {
        let mut world = working();
        set_rules(&world, FRENCH);
        given(&world);
        assert!(asked(&world).contains(FRENCH));
        restrict_chat(&mut world);
        assert!(goes_on(&world).contains("channel=general none"));
        goes_on(&world);
        assert_eq!(
            told(&world).len(),
            3,
            "the task's words, the room's, one withdrawal"
        );
    }

    #[test]
    fn a_room_with_a_program_read_list_does_not_lend_its_rules() {
        let mut world = working();
        set_rules(&world, PRIVATE);
        restrict_chat(&mut world);
        given(&world);
        let first = asked(&world);
        assert!(first.contains(START), "{first}");
        assert!(!first.contains(PRIVATE));
    }

    #[test]
    fn a_message_is_not_lost_to_a_place_that_does_not_answer() {
        let world = working();
        set_rules(&world, ENGLISH);
        let message = ::conversations::Op::PostText {
            at: messaging_trait::Address::of(at()),
            message_id: "job-9".into(),
            text: format!("<@{}> Check the route.", world.agent),
        };
        let chain = &world.chain;
        chain
            .submit(signed(ADA), ::conversations::PROGRAM, &message)
            .unwrap();
        chain.at(2, 0);
        learn(chain, Some(WINDOW));
        world.answered();
        let first = asked(&world);
        assert!(first.contains("Check the route."));
        assert!(!first.contains(PRIVATE));
        assert_eq!(first.matches(START).count(), 1);
        assert_eq!(first.matches(ENGLISH).count(), 1);
        assert!(first.find(ENGLISH) < first.find("Check the route."));
    }

    #[test]
    fn a_file_that_did_not_read_is_heard_when_it_reads_without_another_message() {
        let world = working();
        let chain = &world.chain;
        commit(chain, ADA, FILE, FRENCH);
        set_rules(&world, FILE);
        let chunk = copies::chunk(FRENCH.as_bytes());
        chain.stow_away(&chunk);
        chain.drop_blob(&chunk);
        given(&world);
        let first = asked(&world);
        assert!(first.contains("does not read"), "{first}");
        assert!(first.contains(START));
        goes_on(&world);
        assert_eq!(told(&world).len(), 2, "no second word of the failure");
        chain
            .put_blob(files::CHUNK, FRENCH.as_bytes().to_vec())
            .unwrap();
        assert!(goes_on(&world).contains(FRENCH));
        commit(chain, ADA, FILE, ENGLISH);
        assert!(goes_on(&world).contains(ENGLISH));
        assert_eq!(told(&world).len(), 4);
    }
}

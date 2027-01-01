//! A room that another network reads has a conversation of the agent's to itself, so that what was said at
//! home, or by a third network, is not before the model while it answers there.
use super::buried::heard;
use super::conversations::{answering_at, bind, in_room, renew_of, room};
use super::errands::the_words;
use super::listen::{
    LINK, OTHER, a_person_there, block, linked, posted_there, replied_there, says, shares,
};
use super::refusals::line as message;
use super::schedule::{codes_listed, refused};
use super::single_conversation::{current, single};
use super::speaks::{binds, calls, into_the_thread, to_harness, tries};
use super::*;
use crate::schema::tests::tooled;

const HOME: &str = "we may sell the shop in spring";
const TILL: &str = "our till is broken";
const PRICE: &str = "what does a new one cost?";

/// An agent that talked at home, the rooms `pond-1` and `pond-2`, each shared with another network, and
/// somebody there.
struct Ponds {
    world: World,
    home: u64,
    mina: AccountNumber,
    otto: AccountNumber,
}

fn ponds(settings: &str) -> Ponds {
    let world = linked();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, settings);
    let home = world.opened("m1", HOME, Some(WINDOW));
    rests(&world);
    for (pond, link) in [("pond-1", LINK), ("pond-2", OTHER)] {
        room(&world, pond);
        shares(chain, pond, link);
    }
    let mina = a_person_there(chain, LINK, 18, "mina");
    let otto = a_person_there(chain, OTHER, 18, "otto");
    Ponds {
        world,
        home,
        mina,
        otto,
    }
}

/// What stands before the model as the one conversation that was spoken to is asked.
fn before_the_model(world: &World) -> String {
    world.answered();
    let (request, _) = open_request(&world.chain);
    provider_body(&world.chain, &request)["messages"].to_string()
}

/// The model ends its turn, in a block after the one it was asked in, as it always does.
fn rests(world: &World) {
    let chain = &world.chain;
    let asked_in = chain.env(PROGRAM).height;
    block(chain, asked_in.max(3) + 1);
    model_says(chain, says("Noted."), "end_turn");
    assert!(called(chain).is_empty());
}

fn newest(world: &World) -> u64 {
    world.threads()[0].id
}

#[test]
fn each_network_is_answered_out_of_what_was_said_in_its_own_room() {
    let hears = Config {
        listen: vec!["pond-*".into()],
        ..scout()
    };
    let Ponds {
        world, mina, otto, ..
    } = ponds(&md(&hears));
    let chain = &world.chain;
    let holds = |said: [bool; 3]| {
        let before = before_the_model(&world);
        let held = [HOME, TILL, PRICE].map(|words| before.contains(words));
        assert_eq!(held, said, "{before}");
        rests(&world);
    };
    posted_there(chain, mina, "pond-1", "b1", TILL);
    holds([false, true, false]);
    block(chain, 5);
    posted_there(chain, otto, "pond-2", "b2", PRICE);
    holds([false, false, true]);
    block(chain, 6);
    world.post_owing(ADA, "general", "m2", &world.asks("and here?"));
    holds([true, false, false]);
    block(chain, 7);
    posted_there(chain, mina, "pond-1", "b3", "it beeps now");
    holds([false, true, false]);
    assert_eq!(world.threads().len(), 3);
}

#[test]
fn an_agent_that_keeps_one_conversation_has_another_for_each_room_it_shares() {
    let Ponds {
        world, home, mina, ..
    } = ponds(&single(&scout()));
    let chain = &world.chain;
    posted_there(chain, mina, "pond-1", "b1", &world.asks(TILL));
    let before = before_the_model(&world);
    assert!(before.contains(TILL) && !before.contains(HOME), "{before}");
    rests(&world);
    let theirs = newest(&world);
    assert_eq!(current(chain, world.agent), Some(home));

    block(chain, 5);
    world.post_owing(ADA, "general", "m2", &world.asks("and here?"));
    let before = before_the_model(&world);
    assert!(before.contains(HOME) && !before.contains(TILL), "{before}");
    rests(&world);

    let heir = renew_of(&world, theirs).unwrap();
    posted_there(chain, mina, "pond-1", "b2", &world.asks("it beeps now"));
    assert!(heard(chain, heir, "it beeps now"));
    assert!(!heard(chain, home, "it beeps now"));
}

#[test]
fn a_direct_room_with_somebody_of_another_network_is_apart_from_the_room_both_networks_read() {
    let Ponds { world, mina, .. } = ponds(&md(&scout()));
    let chain = &world.chain;
    posted_there(chain, mina, "pond-1", "b1", &world.asks(TILL));
    world.answered();
    rests(&world);
    block(chain, 5);
    let alone = chat::foreign_dm_channel_id(world.agent, 18, LINK);
    posted_there(chain, mina, &alone, "b2", "between the two of us");
    let before = before_the_model(&world);
    assert!(before.contains("between the two of us"), "{before}");
    assert!(!before.contains(TILL) && !before.contains(HOME), "{before}");
}

#[test]
fn a_guest_who_tags_an_agent_once_has_it_answer_nothing_else_there_until_somebody_opens_it() {
    let Ponds { world, mina, .. } = ponds(&md(&scout()));
    let chain = &world.chain;
    let pond = in_room("pond-1");
    posted_there(chain, mina, "pond-1", "b1", &world.asks(TILL));
    world.answered();
    rests(&world);
    assert!(answering_at(chain, &pond).is_empty());
    let heir = renew_of(&world, newest(&world)).unwrap();
    assert!(answering_at(chain, &pond).is_empty());
    let open = Op::OpenThread {
        agent: world.agent,
        place: pond.clone(),
    };
    let opened = chain.submit(signed(ADA), PROGRAM, &open).unwrap();
    assert_eq!(abi::decode::<u64>(&opened).unwrap(), heir);
    assert_eq!(answering_at(chain, &pond), [world.agent]);
}

#[test]
fn what_is_written_at_home_for_a_shared_room_is_said_there_by_the_one_that_holds_it() {
    let posts_there_too = crate::config::PromptConfig {
        also_posts_in: vec!["pond-1".into()],
        ..crate::config::PromptConfig::parse(md(&scout()).as_bytes()).unwrap()
    };
    for settings in [md(&scout()), single(&scout()), posts_there_too.write()] {
        let Ponds { world, home, .. } = ponds(&settings);
        let chain = &world.chain;
        world.post_owing(ADA, "general", "m2", &world.asks("tell them it is mended"));
        let post = |text: &str| json!({ "at": room_at("pond-1"), "text": text });
        calls(&world, home, 5, ("f1", "post", post("It is mended.")));
        assert!(message(chain, format!("harness-{home}-f1")).is_none());
        let theirs = newest(&world);
        assert_ne!(theirs, home);
        let (owed, words) = the_words(&world, theirs);
        assert_eq!(words, "It is mended.");
        let mut says = post(&words);
        says["owed"] = json!([owed]);
        calls(&world, theirs, 8, ("f2", "post", says));
        assert!(message(chain, format!("harness-{theirs}-f2")).is_some());
    }
}

#[test]
fn what_is_written_there_for_a_room_here_is_said_by_the_one_that_talks_here() {
    for settings in [md(&scout()), single(&scout())] {
        let Ponds {
            world, home, mina, ..
        } = ponds(&settings);
        posted_there(&world.chain, mina, "pond-1", "b1", &world.asks(TILL));
        let post = json!({ "at": room_at("general"), "text": "They ask for a till." });
        calls(&world, newest(&world), 5, ("f1", "post", post));
        assert_eq!(the_words(&world, home).1, "They ask for a till.");
    }
}

#[test]
fn a_thread_begun_at_home_goes_on_in_the_rooms_own_once_another_network_reads_it() {
    let world = linked();
    let chain = &world.chain;
    let home = world.opened("m1", HOME, Some(WINDOW));
    calls(&world, home, 3, ("f1", "post", into_the_thread("On it.")));
    assert!(message(chain, format!("harness-{home}-f1")).is_some());
    shares(chain, "general", LINK);
    let mina = a_person_there(chain, LINK, 18, "mina");
    let asks = world.asks("is it done?");
    replied_there(chain, mina, ("general", "m1"), "b1", &asks);
    assert!(!heard(chain, home, "is it done?"));
    assert!(heard(chain, newest(&world), "is it done?"));
}

#[test]
fn a_shared_room_goes_to_no_conversation_that_knows_more_than_what_was_said_in_it() {
    for settings in [md(&scout()), single(&scout())] {
        let Ponds {
            mut world,
            home,
            mina,
            ..
        } = ponds(&settings);
        codes_listed(&mut world, PROGRAM, tooled::<files::Files>(), Vec::new());
        let chain = &world.chain;
        room(&world, "desk");
        let desk = bind(&world, ADA, in_room("desk")).unwrap();
        posted_there(chain, mina, "pond-1", "b1", &world.asks(TILL));
        let theirs = newest(&world);
        assert!(![home, desk].contains(&theirs));
        for other in [home, desk, theirs] {
            let told = binds(&world, other, in_room("pond-2")).unwrap_err().message;
            assert!(told.contains("OpenThread"), "{told}");
        }
        let place = json!({ "channel": { "channel": "pond-2" } });
        let takes = to_harness(json!({ "bind": { "thread": theirs, "place": place } }));
        tries(&world, theirs, 5, ("f1", "network_call", takes));
        let told = refused(chain, theirs, "f1");
        assert!(told.contains("OpenThread"), "{told}");
    }
}

#[test]
fn the_next_word_after_a_close_is_answered_out_of_itself_alone() {
    let Ponds { world, mina, .. } = ponds(&md(&scout()));
    let chain = &world.chain;
    posted_there(chain, mina, "pond-1", "b1", &world.asks(TILL));
    world.answered();
    rests(&world);
    let close = Op::Close {
        thread: newest(&world),
    };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    block(chain, 5);
    posted_there(chain, mina, "pond-1", "b2", &world.asks("it beeps now"));
    let before = before_the_model(&world);
    assert!(before.contains("it beeps now"), "{before}");
    assert!(!before.contains(TILL) && !before.contains(HOME), "{before}");
}

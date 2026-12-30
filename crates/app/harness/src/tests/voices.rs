//! A voice an agent hears: the model is asked once, with the words the program seated at
//! transcripts wrote down, or again with them where something newer asked meanwhile, and the chat
//! tools read the voice as the same words.
use programs::Programs;
use sha2::Digest as _;
use transcripts::Said;

use super::kept::{codes, done};
use super::network::served;
use super::pictures::{attached, last_content, mentioned, put_with, said_again, texts};
use super::sessions::bind;
use super::*;
use crate::schema::tests::{listed, module};

const HEARD: &str = "Shall we meet at three?";

fn world_with_transcripts_on_no_computer() -> World {
    let roles = ::program::MockHost::roles_and(
        ::program::MockHost::roles(),
        transcripts::ROLE,
        transcripts::PROGRAM,
    );
    let mut world = world_founded(PROGRAM, roles);
    let chain = &mut world.chain;
    chain.seat_awaiting::<transcripts::Transcripts>(transcripts::PROGRAM);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: transcripts::PROGRAM.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    world
}

fn world_writing_voices_down() -> World {
    let world = world_with_transcripts_on_no_computer();
    placed_by_the_vote(&world.chain, &NODE, transcripts::PROGRAM);
    world
}

fn voice(chain: &MockChain, message: &str) -> ::conversations::Block {
    let path = format!("/chat/general/{message}/Voice message.ogg");
    let length = (::conversations::SOUND_MS.to_owned(), "2780".to_owned());
    let at = put_with(chain, &path, b"hi", [length].into());
    attached(&path, at, "audio/ogg", 2)
}

fn becomes(chain: &MockChain, said: Said) {
    let sound = vec![chain.put_blob(files::CHUNK, b"hi".to_vec()).unwrap()];
    let written = transcripts::Op::Written {
        key: sha2::Sha256::digest(abi::encode(&sound)).into(),
        said: said.into(),
    };
    chain
        .submit(signed(&NODE), transcripts::PROGRAM, &written)
        .unwrap();
}

fn told_of_the_voice(chain: &MockChain) -> String {
    let content = last_content(chain);
    let told = texts(&content)
        .into_iter()
        .filter(|text| text.contains("a voice message"));
    let [told] = told.collect::<Vec<_>>()[..] else {
        panic!("one voice is told of once: {content:?}");
    };
    told.to_owned()
}

#[test]
fn a_voice_reaches_the_model_as_its_words_in_the_one_request_that_answers_it() {
    let world = world_writing_voices_down();
    let chain = &world.chain;
    mentioned(&world, vec![voice(chain, "m1")]);
    assert!(
        called(chain).is_empty(),
        "the model is not asked before the voice is written down"
    );
    becomes(chain, Said::Words(HEARD.into()));
    let told = told_of_the_voice(chain);
    assert!(told.contains(&format!("\"{HEARD}\"")), "{told}");
    assert_eq!(called(chain).len(), 1);
}

fn asked_over_a_voice(world: &World) {
    let chain = &world.chain;
    mentioned(world, vec![voice(chain, "m1")]);
    said_again(world, "m2", 3);
    world.answered();
    let told = told_of_the_voice(chain);
    assert!(told.ends_with("still being written down"), "{told}");
    assert_eq!(called(chain).len(), 1, "what was said after it is answered");
}

#[test]
fn a_message_after_a_voice_is_answered_at_once_and_the_words_ask_again_when_they_come() {
    let world = world_writing_voices_down();
    let chain = &world.chain;
    asked_over_a_voice(&world);
    becomes(chain, Said::Words(HEARD.into()));
    done(chain);
    chain.at(4, 0);
    let told = told_of_the_voice(chain);
    assert!(
        told.starts_with("harness written-down time=1970-01-01T00:00:00Z\n"),
        "{told}"
    );
    assert!(told.contains(&format!("\"{HEARD}\"")), "{told}");
    done(chain);
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "the words ask once");
}

fn runs(chain: &MockChain, build: &[u8]) {
    let mut codes = codes(build).to_vec();
    codes.push((files::PROGRAM, module(&[])));
    codes.push((transcripts::PROGRAM, module(&[])));
    listed(chain, &codes);
}

#[test]
fn a_wait_for_a_voice_that_an_update_cut_off_still_brings_its_words() {
    let mut world = world_writing_voices_down();
    world.chain.seat::<Programs>(programs::PROGRAM);
    runs(&world.chain, b"1");
    served(&world.chain);
    let chain = &world.chain;
    asked_over_a_voice(&world);
    done(chain);
    chain.at(4, 0);
    runs(chain, b"2");
    chain.cancel_parked(PROGRAM);
    becomes(chain, Said::Words(HEARD.into()));
    assert!(called(chain).is_empty(), "nobody waits for it any more");
    bind(&world, "side");
    let mention = format!("<@{}> hello", world.agent);
    world.post(ADA, "side", "s1", &mention);
    chain.at(5, 0);
    done(chain);
    chain.at(6, 0);
    let told = told_of_the_voice(chain);
    assert!(told.contains(&format!("\"{HEARD}\"")), "{told}");
}

#[test]
fn a_voice_with_no_words_is_told_as_why_it_has_none() {
    let nobody = "in which nobody speaks";
    let gone = "could not be written down (the computer went away)";
    let unwritten = Said::Unwritten("the computer went away\nits log".into());
    for (said, why) in [(Said::Nothing, nobody), (unwritten, gone)] {
        let world = world_writing_voices_down();
        let chain = &world.chain;
        mentioned(&world, vec![voice(chain, "m1")]);
        becomes(chain, said);
        let told = told_of_the_voice(chain);
        assert!(told.ends_with(why), "{told}");
        assert_eq!(called(chain).len(), 1);
    }
}

#[test]
fn where_nothing_writes_voices_down_the_model_is_asked_at_once_and_told_it_cannot_hear_one() {
    for world in [world(), world_with_transcripts_on_no_computer()] {
        let chain = &world.chain;
        mentioned(&world, vec![voice(chain, "m1")]);
        let told = told_of_the_voice(chain);
        assert!(told.contains("a voice message you cannot hear"), "{told}");
        assert_eq!(called(chain).len(), 1);
    }
}

#[test]
fn the_chat_tools_read_a_voice_as_its_words() {
    let mut world = world_writing_voices_down();
    let chain = &world.chain;
    let sent = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "v1".into(),
        blocks: vec![voice(chain, "v1")],
        in_timeline: false,
    };
    chain
        .submit(signed(BO), ::conversations::PROGRAM, &sent)
        .unwrap();
    becomes(chain, Said::Words(HEARD.into()));
    super::forge_commit::tool_files(&mut world);
    let chain = &world.chain;
    let thread = world.opened("m1", "find the voice", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use("toolu_find", "chat_search", json!({ "text": "meet three" })),
        tool_use(
            "toolu_read",
            "chat_messages",
            json!({ "channel": "general" })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    for call in ["toolu_find", "toolu_read"] {
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{text}");
        assert!(text.contains(HEARD), "{text}");
    }
}

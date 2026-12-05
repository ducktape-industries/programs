//! Custom emoji: anyone adds a name once, only its adder removes it, a name is spelled from
//! a-z, 0-9, _ and -.
use super::room;
use crate::Address;
use ::program::{BlobId, HashKind, MockChain, MockHost, Origin, code};

use super::{open, post, react};
use crate::{Emoji, Op, PageRequest, Posting, Principal, Query, Reply};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";

fn handing() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    identity_contract::mock::answer_identity(&chain);
    super::rooms::seat(&mut chain);
    for (key, number) in [(ADA, 1), (BO, 2)] {
        chain.hold(key.to_vec(), number);
    }
    chain
}

fn chain() -> MockChain {
    let chain = handing();
    let ended = Op::Move {
        program: super::rooms::ROOMS.into(),
        limit: 1,
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), crate::PROGRAM, &ended)
        .unwrap();
    chain
}

fn picture(chain: &MockChain, bytes: &[u8]) -> BlobId {
    chain
        .host(crate::PROGRAM)
        .exec(MockHost::env("upload"))
        .blob_put(HashKind::Sha256, "emoji", bytes)
        .unwrap()
}

fn run(chain: &MockChain, key: &[u8], op: Op) -> Result<(), String> {
    chain
        .submit(Origin::Signed(key.to_vec()), crate::PROGRAM, &op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn add(name: &str, image: BlobId) -> Op {
    Op::AddEmoji {
        name: name.into(),
        image,
    }
}

fn remove(name: &str) -> Op {
    Op::RemoveEmoji { name: name.into() }
}

fn emojis(chain: &MockChain) -> Vec<Emoji> {
    let page = PageRequest {
        after: None,
        limit: None,
    };
    let query = Query::Emojis { page };
    let Reply::Emojis(page) = chain.query(crate::PROGRAM, &query).unwrap() else {
        panic!("Emojis answers emojis");
    };
    page.items
}

#[test]
fn anyone_adds_a_name_once_and_only_its_adder_removes_it() {
    let chain = chain();
    let party = picture(&chain, b"party");
    assert_eq!(run(&chain, ADA, add("partyduck", party)), Ok(()));
    assert_eq!(
        run(&chain, BO, add("partyduck", party)),
        Err(code::ALREADY_EXISTS.to_string())
    );
    assert_eq!(
        run(&chain, BO, remove("partyduck")),
        Err(code::UNAUTHORIZED.to_string())
    );
    let listed = emojis(&chain);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "partyduck");
    assert_eq!(listed[0].image, party);
    assert_eq!(listed[0].added_by, Principal::Account(1));
    assert_eq!(run(&chain, ADA, remove("partyduck")), Ok(()));
    assert!(emojis(&chain).is_empty());
    assert_eq!(
        run(&chain, BO, remove("partyduck")),
        Err(code::NOT_FOUND.to_string())
    );
}

#[test]
fn a_removed_name_is_free_for_anyone_to_add_again() {
    let chain = chain();
    let party = picture(&chain, b"party");
    run(&chain, ADA, add("partyduck", party)).unwrap();
    run(&chain, ADA, remove("partyduck")).unwrap();
    assert_eq!(run(&chain, BO, add("partyduck", party)), Ok(()));
    assert_eq!(
        run(&chain, ADA, remove("partyduck")),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(run(&chain, BO, remove("partyduck")), Ok(()));
}

#[test]
fn a_name_is_lowercase_letters_digits_underscore_and_dash() {
    let chain = chain();
    let party = picture(&chain, b"party");
    for name in ["", "Party", "party duck", ":party:", "pärty", "a/b"] {
        assert_eq!(
            run(&chain, ADA, add(name, party)),
            Err(code::INVALID_INPUT.to_string()),
            "{name:?}"
        );
    }
    assert_eq!(run(&chain, ADA, add("party_duck-2", party)), Ok(()));
}

fn room_on(chain: &MockChain) {
    super::rooms::open_on(
        chain,
        "general",
        open(Posting::Anyone),
        Principal::Account(1),
    );
    run(chain, BO, post("general", "m1", "ship it", None)).unwrap();
    run(chain, ADA, post("general", "m2", "and this", None)).unwrap();
}

fn counted(chain: &MockChain, seq: u64) -> Vec<(String, u64)> {
    let query = Query::Roots {
        at: Address::of(room("general")),
        viewer: vec![],
        page: PageRequest::every(),
    };
    let Reply::Roots(page) = chain.query(crate::PROGRAM, &query).unwrap() else {
        panic!("roots answer roots");
    };
    let row = page.items.into_iter().find(|row| row.seq == seq).unwrap();
    let counts = row.reactions.into_iter();
    counts
        .map(|reaction| (reaction.emoji, reaction.count))
        .collect()
}

fn owned(pairs: &[(&str, u64)]) -> Vec<(String, u64)> {
    pairs
        .iter()
        .map(|(emoji, n)| (emoji.to_string(), *n))
        .collect()
}

#[test]
fn a_reaction_is_one_unicode_emoji_or_a_held_custom_emoji_named_as_name() {
    let chain = chain();
    room_on(&chain);
    run(&chain, ADA, add("partyduck", picture(&chain, b"party"))).unwrap();
    assert_eq!(run(&chain, ADA, react(1, "partyduck", true)), Ok(()));
    assert_eq!(run(&chain, BO, react(1, ":partyduck:", true)), Ok(()));
    assert_eq!(run(&chain, ADA, react(1, "\u{1F44D}", true)), Ok(()));
    let bad = [
        "",
        ":",
        "::",
        "looks good",
        "nobody",
        ":nobody:",
        "Partyduck",
        "\u{2764}",
        "\u{1F44D}\u{1F44D}",
    ];
    for emoji in bad {
        assert_eq!(
            run(&chain, ADA, react(1, emoji, true)),
            Err(code::INVALID_INPUT.to_string()),
            "{emoji:?}"
        );
    }
    let both = owned(&[(":partyduck:", 2), ("\u{1F44D}", 1)]);
    assert_eq!(counted(&chain, 1), both);
    assert_eq!(run(&chain, ADA, react(1, "partyduck", false)), Ok(()));
    assert_eq!(
        counted(&chain, 1),
        owned(&[(":partyduck:", 1), ("\u{1F44D}", 1)])
    );
}

#[test]
fn a_reaction_whose_emoji_was_removed_is_still_taken_back() {
    let chain = chain();
    room_on(&chain);
    run(&chain, ADA, add("partyduck", picture(&chain, b"party"))).unwrap();
    run(&chain, BO, react(1, "partyduck", true)).unwrap();
    run(&chain, ADA, remove("partyduck")).unwrap();
    assert_eq!(
        run(&chain, ADA, react(1, ":partyduck:", true)),
        Err(code::INVALID_INPUT.to_string())
    );
    assert_eq!(run(&chain, BO, react(1, ":partyduck:", false)), Ok(()));
    assert!(counted(&chain, 1).is_empty());
}

#[test]
fn no_emoji_is_added_while_a_program_still_hands_its_history() {
    let chain = handing();
    let image = picture(&chain, b"duck");
    assert_eq!(
        run(&chain, ADA, add("duck", image)),
        Err(code::WRONG_STATE.to_string())
    );
    let ended = Op::Move {
        program: super::rooms::ROOMS.into(),
        limit: 1,
    };
    run(&chain, ADA, ended).unwrap();
    run(&chain, ADA, add("duck", image)).unwrap();
}

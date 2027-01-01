//! What a conversation's model calls open with is kept until one of the things it is made of moves.
//! Each of them is moved here in turn, once where harness keeps what it made and once where it makes
//! all of it anew at every call, and a model is sent the same of both; and what an answer was asked
//! with reads back after it.
use crosspond_trait::Here;
use crosspond_trait::mock::{self, StandIn};

use super::conversations::{bind, in_room, renewed, room};
use super::file_tools::{CHANNEL, CHANNEL_FILE};
use super::forge_commit::tool_files;
use super::listen::Heard;
use super::managed::managed;
use super::*;
use crate::config::ServerTool;
use crate::prepared::{
    Opens, PREPARED, PREPARED_CONTEXT, PREPARED_MANAGED, PREPARED_READS, Prepared,
};
use crate::schema::tests::{listed, packed, tooled};
use crate::state::FRAMES;
use crate::tools::file::{BROUGHT, FOLDERS, SHARED};

const BOARD: &str = "/shared/board.md";
const POINTER: &str = "/shared/pointer.md";
const POINTED: &str = "/shared/pointed.md";
const OWN: &str = "/home/Scout/tools";

/// Something the words are made of, how it moves, and what of it a model is sent once it has.
struct Moved {
    what: &'static str,
    sent: &'static str,
    moves: fn(&mut World, u64),
}

const MOVES: &[Moved] = &[
    Moved {
        what: "the settings file's words",
        sent: "Keep notes in /shared/kept.",
        moves: |world, _| configured(&world.chain, "Keep notes in /shared/kept.", Vec::new()),
    },
    Moved {
        what: "what the settings ask of the model",
        sent: "\"server_tools\":[\"web_search\"]",
        moves: |world, _| {
            let searches = vec![ServerTool::WebSearch];
            configured(&world.chain, "Keep notes in /shared/kept.", searches);
        },
    },
    Moved {
        what: "a file the settings open with",
        sent: "The board is blue.",
        moves: |world, _| {
            commit(&world.chain, ADA, BOARD, "The board is blue.");
        },
    },
    Moved {
        what: "a file such a file is a link to",
        sent: "The pointed file is green.",
        moves: |world, _| {
            commit(&world.chain, ADA, POINTED, "The pointed file is green.");
        },
    },
    Moved {
        what: "a shared tool file",
        sent: "What a room is called.",
        moves: |world, _| {
            let edited = CHANNEL.replace("A chat channel's name.", "What a room is called.");
            commit(&world.chain, ADA, CHANNEL_FILE, &edited);
        },
    },
    Moved {
        what: "a tool file of the agent's own",
        sent: "A tool of my own.",
        moves: |world, _| {
            let own = CHANNEL
                .replace("channel_name", "own_name")
                .replace("A chat channel's name.", "A tool of my own.");
            commit(&world.chain, ADA, &format!("{OWN}/own_name.toml"), &own);
        },
    },
    Moved {
        what: "a tool file that is left out",
        sent: "File tools left out",
        moves: |world, _| {
            commit(&world.chain, ADA, "/shared/tools/broken.toml", "name = 3");
        },
    },
    Moved {
        what: "the programs that run",
        sent: "- fresh: ",
        moves: |world, _| {
            let codes = [
                (forge::PROGRAM, tooled::<forge::Forge>()),
                (chat::PROGRAM, tooled::<chat::Chat>()),
                (
                    ::conversations::PROGRAM,
                    packed::<::conversations::Conversations>(),
                ),
                (files::PROGRAM, tooled::<files::Files>()),
                (PROGRAM, packed::<Harness>()),
                ("fresh", packed::<Egress>()),
            ];
            listed(&world.chain, &codes);
        },
    },
    Moved {
        what: "what the network tells every agent",
        sent: "A network of tests.",
        moves: |world, _| {
            let told = format!("{}/network.md", super::network_context::ROOT);
            commit(&world.chain, ADA, &told, "A network of tests.");
        },
    },
    Moved {
        what: "the places the conversation is bound to",
        sent: "only messages from these places arrive here",
        moves: |world, thread| {
            room(world, "aside");
            let place = in_room("aside");
            let bind = Op::Bind { thread, place };
            world.chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
        },
    },
    Moved {
        what: "the agent's name",
        sent: "- Account: Rover, account ",
        moves: |world, _| {
            let named = identity::Op::SetName {
                account: world.agent,
                name: "Rover".into(),
            };
            identity_op(&world.chain, ADA, named).unwrap();
        },
    },
    Moved {
        what: "the agents it manages",
        sent: "- Agents: you manage Mate (account ",
        moves: |world, _| {
            managed(world, "Mate");
        },
    },
    Moved {
        what: "the network's own id",
        sent: "-33333333/@ducktape-industries/chat/",
        moves: |world, _| {
            world.chain.seat::<Elsewhere>("crosspond");
        },
    },
];

/// The keeper of links of a network with another id than `Heard`'s.
struct Elsewhere;

impl ::program::Program for Elsewhere {
    const NAME: &'static str = <Heard as ::program::Program>::NAME;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Elsewhere: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl StandIn for Elsewhere {
    fn here(_: &::program::QueryCtx) -> Result<Here, Error> {
        Ok(mock::home([0x33; 32]))
    }
}

fn configured(chain: &MockChain, system: &str, server_tools: Vec<ServerTool>) {
    let config = Config {
        system: system.into(),
        server_tools,
        ..scout()
    };
    let opens = format!("+++\nopens_with = {:?}\n", [BOARD, POINTER]);
    commit(
        chain,
        ADA,
        CONFIG,
        &md(&config).replacen("+++\n", &opens, 1),
    );
}

fn linked(chain: &MockChain, path: &str, target: &str) {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base,
        message: "link".into(),
        changes: vec![files::Change::Symlink {
            path: path.into(),
            target: target.into(),
        }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
}

// the whole text of the model call open now, as harness wrote it
fn request(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    let host = chain.host(request.to()).borrow();
    let parts = request.parts();
    let bytes = parts.iter().flat_map(|part| host.blobs[part].body.clone());
    String::from_utf8(bytes.collect()).unwrap()
}

// what of it stands ahead of the messages
fn opening(chain: &MockChain) -> String {
    let mut whole = request(chain);
    let messages = "\"messages\":[";
    let at = whole.find(messages).expect("a request has its messages");
    whole.truncate(at + messages.len());
    whole
}

fn said_hi(chain: &MockChain, height: u64) {
    chain.at(height, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
}

fn kept(chain: &MockChain, thread: u64) -> Option<Prepared> {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    PREPARED.get(&ctx, &thread).unwrap()
}

fn forgets_all_it_keeps(chain: &MockChain, thread: u64) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    PREPARED.remove(&ctx, &thread);
    PREPARED_CONTEXT.remove(&ctx, &thread);
    PREPARED_MANAGED.remove(&ctx, &thread);
    crate::network_context::CONTEXT_READ.remove(&ctx);
    crate::settings::READ.remove(&ctx, &CONFIG.to_owned());
    crate::network_list::LIST.remove(&ctx);
    for (program, _) in crate::network_list::LINES.all(&ctx).unwrap() {
        crate::network_list::LINES.remove(&ctx, &program);
    }
    BROUGHT.remove(&ctx);
    for folder in [SHARED, OWN] {
        FOLDERS.remove(&ctx, &folder.to_owned());
    }
}

fn listing_what_runs() -> World {
    let roles = ::program::MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<Heard>("crosspond");
    tool_files(&mut world);
    world
}

fn sent_as_each_moves(keeps: bool) -> Vec<String> {
    let mut world = listing_what_runs();
    commit(&world.chain, ADA, BOARD, "The board is red.");
    commit(&world.chain, ADA, POINTED, "The pointed file is red.");
    linked(&world.chain, POINTER, POINTED);
    commit(&world.chain, ADA, CHANNEL_FILE, CHANNEL);
    configured(&world.chain, "Keep notes in /shared.", Vec::new());
    super::network_context::told_of_a_network(&world.chain);
    let thread = bind(&world, ADA, in_room("general")).unwrap();
    world.opened("m0", "hello", Some(WINDOW));
    let mut sent = vec![request(&world.chain)];
    for (moved, height) in MOVES.iter().zip(3..) {
        said_hi(&world.chain, height);
        (moved.moves)(&mut world, thread);
        if !keeps {
            forgets_all_it_keeps(&world.chain, thread);
        }
        world.mention(&format!("m{height}"), "again");
        sent.push(request(&world.chain));
    }
    sent
}

#[test]
fn each_source_that_moves_reaches_the_next_call_the_same_kept_or_made_anew() {
    let kept = sent_as_each_moves(true);
    let anew = sent_as_each_moves(false);
    assert!(kept[0] == anew[0]);
    for (n, moved) in MOVES.iter().enumerate() {
        let (what, before, after) = (moved.what, &kept[n], &kept[n + 1]);
        assert!(!before.contains(moved.sent), "{what} said so already");
        assert!(after.contains(moved.sent), "{what} moved: {after}");
        assert!(*after == anew[n + 1], "{what}: {after}\n{}", anew[n + 1]);
    }
}

#[test]
fn a_call_opens_with_what_is_kept_until_something_it_is_made_of_moves() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let first = opening(chain);
    let mut row = kept(chain, thread).expect("what a call opened with is kept");
    let marked = first.replacen("Keep notes in /shared.", "Kept as it was.", 1);
    assert_ne!(marked, first);
    let part = chain.put_blob(PART, marked.clone().into_bytes()).unwrap();
    row.parts = vec![part];
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        PREPARED.put(&ctx, &thread, &row);
    }
    said_hi(chain, 3);
    world.mention("m2", "again");
    assert_eq!(opening(chain), marked, "nothing moved");

    said_hi(chain, 4);
    let edited = Config {
        system: "Keep notes in /home/Ada.".into(),
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&edited));
    world.mention("m3", "once more");
    assert_eq!(opening(chain), first, "made anew of the words first sent");
}

#[test]
fn a_call_opens_with_words_made_anew_once_its_provider_reads_other_files() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let first = opening(chain);
    let mut row = kept(chain, thread).expect("what a call opened with is kept");
    let marked = first.replacen("Keep notes in /shared.", "Kept as it was.", 1);
    let part = chain.put_blob(PART, marked.into_bytes()).unwrap();
    row.parts = vec![part];
    let films = harness_provider_trait::Reads {
        media: vec!["video/mp4".into()],
        most: 4096,
        how: None,
    };
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        PREPARED.put(&ctx, &thread, &row);
        PREPARED_READS.put(&ctx, &thread, &films);
    }
    said_hi(chain, 3);
    world.mention("m2", "again");
    assert_eq!(opening(chain), first, "it reads no films any more");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert_eq!(PREPARED_READS.get(&ctx, &thread).unwrap(), None);
}

#[test]
fn what_opens_a_call_is_not_kept_while_a_file_of_it_does_not_read() {
    let world = world();
    let chain = &world.chain;
    let board = "The board is blue.";
    commit(chain, ADA, BOARD, board);
    configured(chain, "Keep notes in /shared.", Vec::new());
    let chunk = copies::chunk(board.as_bytes());
    chain.stow_away(&chunk);
    chain.drop_blob(&chunk);
    let thread = world.opened_owing("m1", "hello", Some(WINDOW));
    copies::files_answer(chain);
    world.answered();
    assert!(!request(chain).contains(board));
    assert_eq!(kept(chain, thread), None);

    chain
        .put_blob(files::CHUNK, board.as_bytes().to_vec())
        .unwrap();
    said_hi(chain, 3);
    let again = format!("<@{}> again", world.agent);
    world.post_owing(ADA, "general", "m2", &again);
    copies::files_answer(chain);
    world.answered();
    assert!(request(chain).contains(board));
    assert!(kept(chain, thread).is_some());
}

// a run that took a file once goes on with the copy it has, though that is of a version since
#[test]
fn what_opens_a_call_is_not_kept_while_the_copy_of_the_settings_is_of_another_version() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    said_hi(chain, 3);
    configured(chain, "Keep notes in /shared/kept.", Vec::new());
    let mut row = thread_row(chain, thread);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let files_trait::Found { file, .. } =
        files_trait::file_at(&ctx, CONFIG, None).unwrap().unwrap();
    let path = CONFIG.to_owned();
    assert!(!crate::copies::has(&ctx, &path, file).unwrap());
    let tried = [crate::copies::Unread { path, file }].into();
    let agent = crate::agents::running(&ctx, world.agent).unwrap().unwrap();
    let (_, said) = crate::settings::read(&ctx, CONFIG).unwrap();
    let said = said.unwrap();
    let opened = crate::prepared::opening(
        &ctx,
        &row,
        &agent,
        &said.pin,
        (&said.config, SERVICE),
        None,
        &tried,
    )
    .unwrap();
    let Opens::With(opened) = opened else {
        panic!("what was tried is not asked for again")
    };
    crate::prepared::delivered(&ctx, &mut row, &opened).unwrap();
    assert_eq!(PREPARED.get(&ctx, &thread).unwrap(), None);
}

fn answers(chain: &MockChain, thread: u64) -> Vec<u64> {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let frames = super::transcript::walked(&ctx, FRAMES.prefix_of(&thread));
    let answers = frames
        .into_iter()
        .filter(|(_, frame)| matches!(frame.body, Body::Turn { .. } | Body::Compaction { .. }));
    answers.map(|(_, frame)| frame.seq).collect()
}

// what the answer at `seq` was asked with, its stretches joined, and since when
fn asked_with(chain: &MockChain, thread: u64, seq: u64) -> Option<(u64, String)> {
    let mut text = String::new();
    loop {
        let offset = text.len() as u64;
        let asked = Query::AskedWith {
            thread,
            seq,
            offset,
        };
        let Reply::AskedWith(stretch) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("AskedWith answers AskedWith")
        };
        let stretch = stretch?;
        let stretch = stretch.read().expect("harness reads its own answer");
        text.push_str(&stretch.text);
        if stretch.next.is_none() {
            assert_eq!(stretch.size, text.len() as u64);
            return Some((stretch.since, text));
        }
        assert_eq!(stretch.next, Some(text.len() as u64));
    }
}

#[test]
fn what_each_answer_was_asked_with_reads_back_once_the_conversation_has_closed() {
    let world = listing_what_runs();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let first = opening(chain);
    said_hi(chain, 3);
    world.mention("m2", "again");
    said_hi(chain, 4);
    let searches = Config {
        server_tools: vec![ServerTool::WebSearch],
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&searches));
    world.mention("m3", "once more");
    let second = opening(chain);
    assert_ne!(first, second);
    said_hi(chain, 5);
    let [one, two, three] = answers(chain, thread).try_into().unwrap();
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert!(thread_row(chain, thread).closed);

    let (since, text) = asked_with(chain, thread, one).unwrap();
    assert_eq!(text, first);
    assert_eq!(asked_with(chain, thread, two), Some((since, first)));
    let (later, text) = asked_with(chain, thread, three).unwrap();
    assert_eq!(text, second);
    assert!(two < later && later < three, "{two} {later} {three}");
    assert_eq!(asked_with(chain, thread, 1), None, "a message is no answer");
}

#[test]
fn a_fork_tells_what_the_answers_it_copied_were_asked_with() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    let first = opening(chain);
    said_hi(chain, 3);
    let fork = Op::ForkThread { agent: world.agent };
    let fork = renewed(chain, ADA, &fork).unwrap();
    let [answer] = answers(chain, fork).try_into().unwrap();
    let copied = asked_with(chain, fork, answer).map(|(_, text)| text);
    assert_eq!(copied, Some(first));
}

#[test]
fn an_upgrade_lets_go_of_the_tool_lists_kept_whole() {
    let world = world();
    let host = world.chain.host(PROGRAM);
    let old = [
        b"tool-folder//shared/tools".to_vec(),
        b"brought-tools".to_vec(),
    ];
    for key in &old {
        host.borrow_mut().state.insert(key.clone(), vec![0]);
    }
    upgraded(&world.chain);
    let host = host.borrow();
    assert!(old.iter().all(|key| !host.state.contains_key(key)));
}

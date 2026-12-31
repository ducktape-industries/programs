//! Which program knows a coding agent, who says so, and what a person is told of setting it up.
use abi::open::Open;

use super::programs::*;
use super::*;

const FOLDER: &str = "/home/ada/agents/garden";

/// A network whose owners group has Ada alone in it.
fn owned(runs: &[(&str, u8, AccountNumber)]) -> World {
    let mut world = founded(with_approvals());
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let owner = ownership::Party::Account(world.owner);
    let owners = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: owner,
        members: vec![world.owner],
    };
    let made = world
        .chain
        .submit(by(OWNER_KEY), ownership::PROGRAM, &owners);
    let group = abi::decode(&made.unwrap()).unwrap();
    let named = ownership::Op::NameOwners { group };
    let chain = &world.chain;
    chain
        .submit(the_vote(), ownership::PROGRAM, &named)
        .unwrap();
    runs_now(chain, runs);
    world
}

fn adapts(world: &World, key: &[u8], adapter: &str, choice: Choice) -> Result<(), Error> {
    let op = Op::Adapt {
        adapter: adapter.into(),
        choice,
    };
    world.chain.submit(by(key), PROGRAM, &op).map(drop)
}

fn on(byte: u8) -> Choice {
    Choice::On {
        code: code_of(byte),
    }
}

fn adapters(world: &World) -> Vec<Adapter> {
    let page = PageRequest::first(10);
    let asked = Query::Adapters { page };
    let Reply::Adapters(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Adapters answers Adapters");
    };
    let adapters = page.items.iter().map(Open::read);
    adapters.collect::<Option<_>>().unwrap()
}

fn only(world: &World) -> Adapter {
    let mut adapters = adapters(world);
    assert_eq!(adapters.len(), 1, "{adapters:?}");
    adapters.remove(0)
}

fn set_up(world: &World, adapter: &str) -> Result<SetUp, Error> {
    let asked = Query::SetUp {
        adapter: adapter.into(),
        folder: FOLDER.into(),
    };
    match world.chain.query(PROGRAM, &asked)? {
        Reply::SetUp(set_up) => Ok(set_up.read().unwrap()),
        other => panic!("SetUp answers {other:?}"),
    }
}

#[test]
fn an_adapter_of_acps_own_publisher_is_on_as_it_runs_and_says_how_its_product_is_set_up() {
    let mut world = owned(&[(OURS, 2, HOLDER)]);
    world.chain.seat::<Gardener>(OURS);
    let adapter = only(&world);
    assert_eq!((adapter.program.as_str(), adapter.off), (OURS, None));
    assert_eq!(adapter.code, Some(code_of(2)));
    assert_eq!(adapter.product.as_deref(), Some("gardener"));
    assert_eq!(adapter.name.as_deref(), Some("Gardener"));
    assert_eq!(adapter.files, ["gardener"]);
    assert_eq!(adapter.sign_ins, ["gd-key-"]);
    let set_up = set_up(&world, OURS).unwrap();
    assert_eq!(set_up.install, format!("get gardener {FOLDER}"));
    let command = halo_role::Command {
        file: format!("{FOLDER}/bin/gardener"),
        words: vec![SERVER.into()],
        parts: None,
        sha256: None,
        folder: format!("{FOLDER}/home"),
        connect: vec![443],
    };
    assert_eq!(set_up.command, command);
}

#[test]
fn an_adapter_can_explain_why_its_agent_needs_another_arrangement() {
    let mut world = owned(&[(COOKS, 2, HOLDER)]);
    world.chain.seat::<Cook>(COOKS);
    assert_eq!(only(&world).off, None);
    let refused = set_up(&world, COOKS).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(
        refused.message.contains("Cook needs its own kitchen"),
        "{refused}"
    );
}

#[test]
fn an_adapter_that_does_not_run_here_is_refused_with_how_it_comes() {
    let world = owned(&[]);
    assert_eq!(adapters(&world), []);
    let refused = set_up(&world, OURS).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    for says in [OURS, "Add an app", "Adapters"] {
        assert!(refused.message.contains(says), "{refused}");
    }
}

#[test]
fn an_adapter_somebody_else_holds_is_off_until_an_owner_turns_on_its_very_code() {
    let mut world = owned(&[(OURS, 2, ANOTHER)]);
    world.chain.seat::<Gardener>(OURS);
    let off = only(&world);
    assert_eq!((off.code, off.sign_ins), (None, Vec::new()));
    assert!(off.off.unwrap().contains("Adapt"));
    assert_eq!(set_up(&world, OURS).unwrap_err().code, code::WRONG_STATE);

    runs_now(&world.chain, &[(THEIRS, 2, HOLDER)]);
    world.chain.seat::<Gardener>(THEIRS);
    assert_eq!(
        adapters(&world),
        [],
        "only its holder is ours, not its name"
    );
    let stranger = adapts(&world, OTHER_KEY, THEIRS, on(2)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED, "{stranger}");
    let unread = adapts(&world, OWNER_KEY, THEIRS, on(3)).unwrap_err();
    assert_eq!(unread.code, code::WRONG_STATE, "{unread}");
    adapts(&world, OWNER_KEY, THEIRS, on(2)).unwrap();
    let chosen = only(&world);
    assert_eq!((chosen.program.as_str(), chosen.off), (THEIRS, None));

    runs_now(&world.chain, &[(THEIRS, 3, HOLDER)]);
    let updated = only(&world);
    assert_eq!((updated.code, updated.name), (None, None));
    assert_eq!(updated.sign_ins, ["gd-key-"], "they are still left out");
}

#[test]
fn an_adapter_an_owner_turned_off_leaves_its_sign_ins_out_and_comes_back_by_their_word() {
    let mut world = owned(&[(OURS, 2, HOLDER)]);
    world.chain.seat::<Gardener>(OURS);
    adapts(&world, OWNER_KEY, OURS, Choice::Off).unwrap();
    let off = only(&world);
    assert_eq!(off.sign_ins, ["gd-key-"]);
    assert_eq!(off.code, None);
    assert!(off.off.unwrap().contains("turned"));
    adapts(&world, OWNER_KEY, OURS, Choice::AsPublished).unwrap();
    assert_eq!(only(&world).off, None);
}

#[test]
fn an_owners_word_follows_an_adapter_to_its_new_name() {
    let mut world = owned(&[(OURS, 2, HOLDER)]);
    world.chain.seat::<Gardener>(OURS);
    adapts(&world, OWNER_KEY, OURS, Choice::Off).unwrap();
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    Acp::renamed(&ctx, OURS, COOKS).unwrap();
    runs_now(&world.chain, &[(COOKS, 2, HOLDER)]);
    let renamed = only(&world);
    assert_eq!((renamed.program.as_str(), renamed.code), (COOKS, None));
}

#[test]
fn an_adapter_is_not_turned_on_with_a_sign_in_that_words_begin_with() {
    let mut world = owned(&[(THEIRS, 2, ANOTHER)]);
    world.chain.seat::<Hasty>(THEIRS);
    let hasty = adapts(&world, OWNER_KEY, THEIRS, on(2)).unwrap_err();
    assert_eq!(hasty.code, code::INVALID_INPUT, "{hasty}");
    assert_eq!(adapters(&world), []);
}

#[test]
fn an_adapter_that_cannot_say_what_it_knows_is_off_and_the_others_stand() {
    let mut world = owned(&[(OURS, 2, HOLDER), (COOKS, 2, HOLDER)]);
    world.chain.seat::<Gardener>(OURS);
    world.chain.seat::<Blobs>(COOKS);
    let [broken, whole] = adapters(&world).try_into().unwrap();
    assert_eq!((broken.program.as_str(), broken.code), (COOKS, None));
    assert!(broken.off.unwrap().contains(COOKS));
    assert_eq!((whole.program.as_str(), whole.off), (OURS, None));
}

/// What harness is told that the models of the agent read beside images, where its settings name `provider`.
fn read_by(world: &World, provider: &str) -> acp_adapter_trait::Reads {
    let asked = provider::Query::Of {
        provider: provider.into(),
        asker: Some(world.agent),
    };
    let asked = Sealed::of::<provider::Op>(&asked);
    let reply = world.chain.query(PROGRAM, &asked).unwrap();
    let provider::Reply::Provider(Some(provider)) = reply else {
        panic!("acp knows what it is asked after: {reply:?}");
    };
    let reads = provider.read().unwrap().reads.0;
    reads.expect("acp leaves nobody to guess").read().unwrap()
}

#[test]
fn an_agent_reads_what_the_adapter_of_its_product_says_and_nothing_where_nobody_says_it() {
    let mut world = owned(&[(OURS, 2, HOLDER)]);
    world.chain.seat::<Gardener>(OURS);
    assert_eq!(read_by(&world, OURS), reads());
    let none = read_by(&world, PROGRAM);
    assert_eq!(none.media, [""; 0], "its person approved no product yet");
    assert_eq!(none.most, 6 * 1024 * 1024, "its images still fit an answer");
    approves(&world.chain, NODE, "gardener", Some([9; 32]));
    assert_eq!(read_by(&world, PROGRAM), reads(), "the one they approved");
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    assert_eq!(read_by(&world, PROGRAM), none, "one of two products");
    takes_back(&world.chain, NODE, "gardener");
    assert_eq!(read_by(&world, PROGRAM), none, "one nobody here knows");
    assert_eq!(read_by(&world, OURS), reads());
    adapts(&world, OWNER_KEY, OURS, Choice::Off).unwrap();
    assert_eq!(read_by(&world, OURS), none);
}

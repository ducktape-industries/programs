//! The Storage block: what a network with none says, adding one in one press that tries the place
//! before the vote, taking back what no vote listed, and the lines, pages and votes of what is
//! listed, over a network whose rows the tests write.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::{Later, Open};
use abi::role::halo::Capability as Grant;
use abi::stowed::{Amount, AtStorage, Readers, Stowage};
use blobs_contract::storage::{Label, Offered, Standing, Storage, Storages, Stowing};
use blobs_contract::{Contract as Blobs, Op as BlobsOp, Query as Asked, Reply as Told};
use halo_contract as halo;
use programs::{Entry, Programs};
use storage_words::{
    Field, Form, Op as Said, Place, Query as Asks, Reply as Answers, Setting, State,
};
use valset::{Motion, Op, Voted};
use view::methods::{
    BlobSection, Call, ChainDoor, ClipboardWrite, HostRandom, LinkVisit, NamedChanges, NamedQuery,
    NamedSubmit, ProgramDescribe, Submit, Submitted, refusal,
};

use super::computers::agent;
use super::voting::{Network, connected_to, sheet_over, submitted, valset_answers};
use super::*;

mod heard;

const BUCKET: &str = "ducktape-industries/storage-bucket";
const LABEL: Label = [7; 32];
const SEED: [u8; 32] = [9; 32];
const SECOND: [u8; 32] = [10; 32];
const GB: u64 = 1 << 30;
const ADA: u64 = 10;
const NOTE: &str = "A second copy of our files";
const REFUSED: &str = "The bucket refused this key (403 InvalidAccessKeyId)";

struct World {
    network: Storages,
    stowage: Stowage,
    /// The reader's nodes, by the seeds of their keys.
    nodes: Vec<[u8; 32]>,
    places: BTreeMap<Vec<u8>, Place>,
    finds: State,
    /// The reader's nodes the storage runs on.
    slots: BTreeSet<Vec<u8>>,
    readers: Vec<String>,
    /// What the storage's program asks of a node beside writing to the network.
    asks: Vec<Grant>,
    /// What of that the reader has said yes to on their nodes.
    may: Vec<Grant>,
    /// What of that a node of theirs cannot do, by the seed of its key.
    lacks: Vec<([u8; 32], Grant)>,
}

type Shared = Rc<RefCell<World>>;

fn key_of(seed: &[u8; 32]) -> Vec<u8> {
    let key = ed25519_dalek::SigningKey::from_bytes(seed);
    key.verifying_key().to_bytes().to_vec()
}

fn node_key() -> Vec<u8> {
    key_of(&SEED)
}

fn storage(name: &str, label: Label) -> Storage {
    Storage {
        name: name.into(),
        label,
        program: BUCKET.into(),
        node: node_key(),
        lane: format!("{BUCKET}/bodies"),
    }
}

fn place(state: State) -> Place {
    Place {
        node: node_key(),
        by: 1,
        set_at: 40,
        label: Some(LABEL),
        state: Open::of(&state),
        settings: vec![
            ("address".into(), Some("https://r2.example.com".into())),
            ("secret_key".into(), None),
        ],
    }
}

fn form() -> Form {
    let field = |name: &str, title: &str, secret| {
        Open::of(&Field {
            name: name.into(),
            title: title.into(),
            hint: String::new(),
            secret,
        })
    };
    Form {
        title: "Bucket (R2, S3)".into(),
        note: "Whoever runs it has the files' contents too".into(),
        lane: format!("{BUCKET}/bodies"),
        on_the_node: false,
        fields: vec![
            field("address", "Address", false),
            field("secret_key", "Secret key", true),
        ],
    }
}

fn amount(blobs: u64) -> Amount {
    Amount {
        blobs,
        bytes: blobs * GB,
    }
}

fn at(label: Label, has: u64) -> Open<AtStorage> {
    Open::of(&AtStorage {
        label,
        has: amount(has),
        unanswered: None,
    })
}

fn empty() -> World {
    World {
        network: Storages {
            copies: 0,
            stowing: None,
            storages: Vec::new(),
        },
        stowage: Stowage::default(),
        nodes: vec![SEED],
        places: BTreeMap::new(),
        finds: State::Works,
        slots: BTreeSet::new(),
        readers: Vec::new(),
        asks: Vec::new(),
        may: Vec::new(),
        lacks: Vec::new(),
    }
}

/// `r2` has `has` of 10 files, `gone` of which this node let go of.
fn listing(copies: u32, has: u64, gone: u64) -> World {
    World {
        network: Storages {
            copies,
            stowing: Some(Open::of(&Stowing::Done { kinds: 1 })),
            storages: vec![(Open::of(&storage("r2", LABEL)), None)],
        },
        stowage: Stowage {
            here: amount(10 - gone),
            gone: amount(gone),
            storages: vec![at(LABEL, has)],
        },
        nodes: vec![SEED],
        places: BTreeMap::from([(node_key(), place(State::Works))]),
        finds: State::Works,
        slots: BTreeSet::from([node_key()]),
        readers: Vec::new(),
        asks: Vec::new(),
        may: Vec::new(),
        lacks: Vec::new(),
    }
}

fn with_second(mut world: World, has: u64) -> World {
    world
        .network
        .storages
        .push((Open::of(&storage("home", [8; 32])), None));
    world.stowage.storages.push(at([8; 32], has));
    world
}

fn blobs(cx: &TestAppContext, world: &Shared) {
    let world = world.clone();
    cx.host().handle::<Query<Blobs>>(move |query| {
        let world = world.borrow();
        Ok(match query {
            Asked::Storages => Told::Storages(Open::of(&world.network)),
            Asked::Stowage => Told::Stowage(Open::of(&world.stowage)),
            Asked::Readers => Told::Readers(Open::of(&Readers {
                programs: world.readers.clone(),
            })),
            Asked::Offers => Told::Offers(vec![Open::of(&Offered {
                program: BUCKET.into(),
                title: "Bucket (R2, S3)".into(),
            })]),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn kind(cx: &TestAppContext, world: &Shared) {
    let asked = world.clone();
    cx.host().handle::<NamedQuery>(move |call: Call| {
        assert_eq!(call.target, BUCKET);
        let answer = match abi::decode::<Asks>(&call.body).unwrap() {
            Asks::Form => Answers::Form(Open::of(&form())),
            Asks::Place { node } => Answers::Place(asked.borrow().places.get(&node).map(Open::of)),
        };
        Ok(abi::encode(&answer))
    });
    let world = world.clone();
    cx.host().handle::<NamedSubmit>(move |call: Call| {
        assert_eq!(call.target, BUCKET);
        let mut world = world.borrow_mut();
        match abi::decode::<Said>(&call.body).unwrap() {
            Said::Set { node, .. } => {
                let set = Place {
                    node: node.clone(),
                    set_at: 41,
                    ..place(world.finds.clone())
                };
                world.places.insert(node, set);
            }
            Said::Drop { node } => {
                let listed = world.network.listed();
                if listed.iter().any(|(storage, _)| storage.node == node) {
                    return Ok(refused("the network keeps files in it"));
                }
                if world.places.remove(&node).is_none() {
                    return Ok(refused("this node keeps no bodies by this program"));
                }
            }
            other => panic!("only a placement says it: {other:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
}

fn refused(why: &str) -> Submitted {
    Submitted::Refused {
        frame: [0; 32],
        until: 0,
        refusal: Error::new("wrong_state", why),
    }
}

fn halo_is(cx: &TestAppContext, world: &Shared) {
    let node = |key: Vec<u8>| halo::Node {
        key,
        owner: Some(1),
        asks: None,
        since: 1,
    };
    let slot = |node: &Vec<u8>| halo::Placement {
        id: u64::from(node[0]),
        node: node.clone(),
        program: BUCKET.into(),
        code: abi::BlobId::Sha256([1; 32]),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 2,
    };
    let placed = world.clone();
    cx.host().handle::<Query<halo::Contract>>(move |query| {
        use halo::{Query, Reply};
        let world = placed.borrow();
        Ok(match query {
            Query::Grants { .. } => Reply::Grants(Some(halo::Grants {
                grants: [&[Grant::Submit], world.asks.as_slice()].concat(),
                targets: Vec::new(),
            })),
            Query::Optional { .. } => Reply::Optional(Vec::new()),
            Query::SlotsOf { .. } => Reply::SlotsOf {
                height: 10,
                placements: world.slots.iter().map(slot).collect(),
                next: None,
            },
            Query::SlotOf { node, .. } => Reply::SlotOf(world.slots.get(&node).map(slot)),
            Query::NodesOf { .. } => Reply::Nodes {
                height: 10,
                nodes: world.nodes.iter().map(|seed| node(key_of(seed))).collect(),
                next: None,
            },
            Query::Hosting { key } => Reply::Hosting(Some(halo::Hosting {
                node: node(key),
                chain_places: false,
                allowed: vec![Grant::Submit],
                takes: vec![Grant::Submit],
            })),
            Query::Machine { key } => {
                let lacks = |power: &Grant| {
                    let mut lacks = world.lacks.iter();
                    lacks.any(|(seed, lacks)| (key_of(seed), lacks) == (key.clone(), power))
                };
                let can = world.asks.iter().filter(|power| !lacks(power));
                Reply::Machine(Some([Grant::Submit].iter().chain(can).copied().collect()))
            }
            Query::DoesThere { node, program } => {
                let unsaid = world.asks.iter().filter(|power| !world.may.contains(power));
                let unsaid: Vec<Grant> = unsaid.copied().collect();
                Reply::DoesThere(Some(Open::of(&halo::Does {
                    program,
                    for_owners: true,
                    stands: world.slots.get(&node).map(|node| halo::Stands {
                        id: u64::from(node[0]),
                        callers: Some(vec![1]),
                        for_its_owner: false,
                        unrunnable: None,
                    }),
                    lacks: Vec::new(),
                    kept_back: unsaid.clone(),
                    asks: Later(unsaid.clone()),
                    may: Later(world.may.clone()),
                    placing: Later(unsaid),
                    listed: Later(Some(vec![1])),
                })))
            }
            Query::Writes { .. } => Reply::Writes(Some(halo::Writes {
                account: Some(1),
                why: None,
            })),
            Query::Does { .. } => Reply::Does {
                height: 10,
                programs: Vec::new(),
                next: None,
            },
            Query::Beside { .. } => Reply::Beside(None),
            Query::Lent { .. } => Reply::Lent(Some(Open::of(&halo::Lent {
                share: Open::of(&halo::Share::default()),
                most: None,
                anyone: Later(false),
            }))),
            Query::Node { .. } => Reply::Node(None),
            Query::Nodes { .. } => Reply::Nodes {
                height: 10,
                nodes: Vec::new(),
                next: None,
            },
            Query::Asking { .. } => Reply::Asking {
                height: 10,
                nodes: Vec::new(),
                next: None,
            },
            Query::GrantsOf { .. } => Reply::GrantsOf {
                height: 10,
                grants: Vec::new(),
                next: None,
            },
            Query::Lacks { .. } => Reply::Lacks(Vec::new()),
            Query::Placements { .. } => Reply::Placements {
                height: 10,
                placements: Vec::new(),
                next: None,
            },
            Query::Unrunnable { .. } => Reply::Unrunnable {
                height: 10,
                slots: Vec::new(),
                next: None,
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    let world = world.clone();
    cx.host().handle::<Submit<halo::Contract>>(move |op| {
        let World {
            slots, may, asks, ..
        } = &mut *world.borrow_mut();
        match op {
            halo::Op::Place { node, does, .. } => {
                *may = does;
                assert_eq!(may, asks, "a placement names all it is to do there");
                slots.insert(node);
            }
            halo::Op::Unplace { id } => slots.retain(|node| u64::from(node[0]) != id),
            other => panic!("only a place is run or stopped: {other:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        Ok(Some(match program == halo::PROGRAM {
            true => ::halo::describe(&abi::decode(&op).unwrap()),
            false => valset::describe(&abi::decode(&op).unwrap()),
        }))
    });
}

/// The network's pane over `world`, to a reader who votes for `signer`'s validator, whose vote
/// passes what it votes for.
fn shown_to(signer: &[u8], world: World) -> (TestAppContext, Shared) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let world = Rc::new(RefCell::new(world));
    blobs(&cx, &world);
    kind(&cx, &world);
    let (cx, _) = sheet_over(cx, signer, 1, Vec::new());
    halo_is(&cx, &world);
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(view::methods::Sectioned { section: None })));
    cx.host().handle::<ChainDoor>(|_| Ok(None));
    cx.host().handle::<Query<Programs>>(|query| {
        Ok(match query {
            programs::Query::Program(program) => programs::Reply::Program {
                height: 4200,
                entry: Some(Entry {
                    program,
                    code: abi::BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }),
            },
            programs::Query::Roster => programs::Reply::Roster {
                height: 4200,
                programs: Vec::new(),
                views: Vec::new(),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    (cx, world)
}

fn shown(world: World) -> (TestAppContext, Shared) {
    shown_to(&THIS, world)
}

/// The network's pane over `world` to a reader with no vote, where ada votes for one of the validators
/// and can be asked.
fn shown_to_an_asker(world: World) -> (TestAppContext, Shared) {
    let (mut cx, world) = shown_to(&RESIDENT, world);
    cx.host().fills("approvals", Some("example/approvals"));
    let ada = identity::Profile {
        number: ADA,
        name: "ada".into(),
        kind: identity::Kind::User,
    };
    serve_identity(&cx, vec![(OTHER.to_vec(), ADA)], vec![ada]);
    cx.host().stand::<halo::Contract>().moved();
    cx.run_until_parked();
    (cx, world)
}

fn lists(name: &str) -> Motion {
    let storage = storage(name, LABEL);
    Motion::Role {
        role: abi::role::BLOBS.into(),
        op: abi::encode(&BlobsOp::List { storage }),
    }
}

/// `r2` works on the reader's node, and no vote has listed it.
fn unlisted() -> World {
    World {
        places: BTreeMap::from([(node_key(), place(State::Works))]),
        slots: BTreeSet::from([node_key()]),
        ..empty()
    }
}

/// The reader asked for `r2`, and ada has yet to answer or did decline.
fn was_asked_for(cx: &mut TestAppContext, is_declined: bool) {
    let (waits_on, declined) = match is_declined {
        true => (Vec::new(), vec![ADA]),
        false => (vec![ADA], Vec::new()),
    };
    let asked = valset::Asked {
        motion: Open::of(&lists("r2")),
        by: 1,
        note: NOTE.into(),
        waits_on,
        declined,
    };
    let network = Network {
        needed: 1,
        asked: vec![Open::of(&asked)],
        ..Network::default()
    };
    cx.host()
        .handle::<Query<Valset>>(move |query| valset_answers(&network, query));
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
}

fn by_blobs(op: &Op) -> BlobsOp {
    let Op::Vote(Motion::Role { role, op }) = op else {
        panic!("not a role's op: {op:?}");
    };
    assert_eq!(role, abi::role::BLOBS);
    abi::decode(op).unwrap()
}

fn voted(cx: &TestAppContext) -> Vec<BlobsOp> {
    submitted(cx).iter().map(by_blobs).collect()
}

fn said(cx: &TestAppContext) -> Vec<Said> {
    let calls = cx.host().requests::<NamedSubmit>();
    let told = calls.iter().filter(|call| call.target == BUCKET);
    told.map(|call| abi::decode(&call.body).unwrap()).collect()
}

fn fill(cx: &mut TestAppContext) {
    click(cx, "nodes-storage-add");
    for (field, text) in [
        ("nodes-storage-name", "r2"),
        ("nodes-storage-field-address", "https://r2.example.com"),
        ("nodes-storage-field-secret_key", "hunter2"),
    ] {
        cx.simulate_input(field, text);
    }
}

/// The picker opens over where it stands, and its choice `index` is pressed.
fn pick(cx: &mut TestAppContext, picker: &str, index: usize) {
    click(cx, picker);
    cx.simulate_bounds(&format!("{picker}-anchor"), (24., 120.), (420., 28.));
    cx.run_until_parked();
    click(cx, &format!("{picker}-{index}"));
}

fn add(cx: &mut TestAppContext) {
    fill(cx);
    click(cx, "nodes-storage-send");
}

#[test]
fn a_network_with_no_storage_says_what_one_is_and_who_has_a_vote_or_a_computer_adds_it() {
    for (cx, _) in [shown(empty()), shown_to_an_asker(empty())] {
        assert!(
            cx.has_text(say!(this_network_has_none_every))
                && cx.has_text(say!(storage_keeps_contents_of_files))
        );
        assert!(cx.find("nodes-storage-add").is_some(), "{:?}", cx.texts());
    }
    let (cx, _) = shown_to_an_asker(World {
        nodes: Vec::new(),
        ..empty()
    });
    assert!(
        cx.has_text(say!(this_network_has_none_every))
            && cx.has_text(say!(storage_runs_on_your_computer))
    );
    assert!(cx.find("nodes-storage-add").is_none());
}

#[test]
fn where_nobody_can_be_asked_a_reader_with_no_vote_adds_no_storage() {
    let (mut cx, _) = shown_to(&RESIDENT, empty());
    cx.host().stand::<halo::Contract>().moved();
    cx.run_until_parked();
    let why = say!(storage_is_added_by_validators);
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.find("nodes-storage-add").is_none());
}

#[test]
fn a_program_that_would_lose_the_files_is_named_and_updated_before_a_storage_is_added() {
    let reads = World {
        readers: vec!["ducktape-industries/harness".into()],
        ..empty()
    };
    let (mut cx, _) = shown(reads);
    let first = words::update_first(&["harness".into()]);
    assert!(first.starts_with("harness still reads") && cx.has_text(&first));
    let add = cx.interactivity("nodes-storage-add");
    assert!(add.aria.disabled == Some(true) && add.on_click.is_none());
    connected_to(&mut cx, "wasabi#725bcad1");
    click(&mut cx, "nodes-to-software");
    let visits = cx.host().requests::<LinkVisit>();
    let software = "duck://wasabi-725bcad1/@ducktape-industries/updates";
    assert_eq!(visits.last().unwrap().link, software);
}

#[test]
fn storages_that_were_refused_are_read_again_by_a_press() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host()
        .refuse::<Query<Blobs>>("unavailable", "The node could not be reached.");
    let (mut cx, _) = sheet_over(cx, &THIS, 1, Vec::new());
    assert!(cx.has_text("The node could not be reached."));
    blobs(&cx, &Rc::new(RefCell::new(empty())));
    click(&mut cx, "nodes-storages-retry");
    assert!(cx.has_text(say!(this_network_has_none_every)));
}

#[test]
fn a_network_whose_blobs_knows_no_storage_shows_no_block() {
    let (cx, _) = ready();
    assert!(cx.find("nodes-storages").is_none());
}

#[test]
fn one_press_runs_it_tries_the_place_and_votes_it_onto_the_list() {
    let (mut cx, world) = shown(empty());
    add(&mut cx);
    assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
    let said = said(&cx);
    let [Said::Set { node, settings }] = said.as_slice() else {
        panic!("one Set");
    };
    assert_eq!(*node, node_key());
    let address = Setting::Plain("https://r2.example.com".into());
    assert_eq!(settings[0], ("address".into(), address));
    let Setting::Sealed(sealed) = &settings[1].1 else {
        panic!("a secret goes sealed");
    };
    let opened = delivery::open_as_node(&SEED, sealed).unwrap();
    let opened: (String, String) = abi::decode(&opened).unwrap();
    assert_eq!(opened, (BUCKET.into(), "hunter2".into()));
    let listed = BlobsOp::List {
        storage: storage("r2", LABEL),
    };
    assert_eq!(voted(&cx), [listed, BlobsOp::Copies { copies: 1 }]);
    assert!(cx.find("nodes-storages").is_some(), "back on the network");
    assert!(cx.lies_over_content("nodes-outcome"));
}

#[test]
fn the_press_that_adds_a_storage_lets_it_do_what_it_asks_for_there() {
    let asks = "Running it on your node lets it use the internet and keep files in a folder of \
                its own there. You are asked first.";
    for stands_there in [false, true] {
        let (mut cx, world) = shown(World {
            asks: vec![Grant::Http, Grant::Workdir],
            slots: stands_there.then(node_key).into_iter().collect(),
            ..empty()
        });
        fill(&mut cx);
        assert!(cx.has_text(asks), "{:?}", cx.texts());
        assert!(!is_disabled(&cx, "nodes-storage-send"));
        click(&mut cx, "nodes-storage-send");
        let puts = halo::Op::Place {
            node: node_key(),
            program: BUCKET.into(),
            does: vec![Grant::Http, Grant::Workdir],
            callers: halo::Callers::Named(Vec::new()),
        };
        let sent = cx.host().requests::<Submit<halo::Contract>>();
        assert_eq!(sent, [puts]);
        assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
        assert_eq!(voted(&cx).len(), 2, "its place is tried and voted on");
    }
}

#[test]
fn what_its_reader_declines_leaves_the_form_as_it_stood() {
    type Declines = fn(&TestAppContext);
    let runs: Declines = |cx| {
        cx.host()
            .refuse::<Submit<halo::Contract>>(refusal::CONSENT_REFUSED, "no")
    };
    let votes: Declines = |cx| {
        cx.host()
            .refuse::<Submit<Valset>>(refusal::CONSENT_REFUSED, "no")
    };
    for reader in [shown, shown_to_an_asker] {
        for declines in [runs, votes] {
            let (mut cx, _) = reader(empty());
            fill(&mut cx);
            declines(&cx);
            click(&mut cx, "nodes-storage-send");
            assert!(!shows(&cx, "Nothing was done"), "{:?}", cx.texts());
            assert!(cx.find("nodes-storage-problem").is_none());
            assert!(!is_disabled(&cx, "nodes-storage-send"));
        }
    }
}

#[test]
fn a_node_whose_computer_cannot_keep_a_storage_is_not_run_on() {
    let (mut cx, _) = shown(World {
        asks: vec![Grant::Workdir],
        lacks: vec![(SEED, Grant::Workdir)],
        ..empty()
    });
    fill(&mut cx);
    assert!(!shows(&cx, "asks you first"), "{:?}", cx.texts());
    assert!(is_disabled(&cx, "nodes-storage-send"));
}

#[test]
fn the_form_opens_on_a_node_that_can_keep_a_storage() {
    let (mut cx, _) = shown(World {
        nodes: vec![SEED, SECOND],
        asks: vec![Grant::Workdir],
        lacks: vec![(SEED, Grant::Workdir)],
        ..empty()
    });
    are_called(&mut cx, &[key_of(&SECOND)], "attic");
    fill(&mut cx);
    let shown = texts_of(&cx, "nodes-storage-node");
    assert!(shown.contains(&"attic".into()), "{shown:?}");
    assert!(!is_disabled(&cx, "nodes-storage-send"));
}

#[test]
fn a_place_that_fails_votes_nothing_and_leaving_takes_it_back() {
    let (mut cx, world) = shown(World {
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    assert_eq!(texts_of(&cx, "nodes-storage-problem"), [REFUSED]);
    assert!(submitted(&cx).is_empty());
    click(&mut cx, "nodes-storage-cancel");
    assert!(matches!(
        said(&cx).as_slice(),
        [Said::Set { .. }, Said::Drop { .. }]
    ));
    assert!(world.borrow().slots.is_empty() && world.borrow().places.is_empty());
    assert!(cx.find("nodes-storages").is_some());
}

/// The vote whose op `sent` names answers as it says; every other one passes the way it did.
fn a_vote_answers(cx: &TestAppContext, world: &Shared, sent: fn(&BlobsOp) -> Option<Submitted>) {
    let world = world.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let op = by_blobs(&op);
        if let Some(answer) = sent(&op) {
            return Ok(answer);
        }
        if let BlobsOp::List { storage } = &op {
            let listed = (Open::of(storage), None);
            world.borrow_mut().network.storages.push(listed);
        }
        let counted = Voted::Counted {
            votes: 1,
            needed: 2,
        };
        Ok(view::testing::applied(abi::encode(&counted)))
    });
}

#[test]
fn a_rule_that_is_refused_leaves_the_storage_listed_and_running() {
    let (mut cx, world) = shown(empty());
    a_vote_answers(&cx, &world, |op| {
        matches!(op, BlobsOp::Copies { .. }).then(|| refused("the rule is voted already"))
    });
    add(&mut cx);
    assert_eq!(voted(&cx).len(), 2);
    assert!(cx.find("nodes-storage-send").is_none(), "the form is over");
    let [told] = &texts_of(&cx, "nodes-outcome")[..] else {
        panic!("one outcome");
    };
    assert!(told.contains("the rule is voted already"), "{told}");
    assert!(matches!(said(&cx).as_slice(), [Said::Set { .. }]));
    let world = world.borrow();
    assert!(world.slots.contains(&node_key()) && world.places.contains_key(&node_key()));
}

#[test]
fn a_list_that_is_refused_stays_in_the_form_and_leaving_takes_the_place_back() {
    let (mut cx, world) = shown(empty());
    a_vote_answers(&cx, &world, |_| Some(refused("a storage has this name")));
    add(&mut cx);
    let [problem] = &texts_of(&cx, "nodes-storage-problem")[..] else {
        panic!("one problem");
    };
    assert!(problem.contains("a storage has this name"), "{problem}");
    assert_eq!(
        voted(&cx).len(),
        1,
        "no rule for a storage that is not there"
    );
    click(&mut cx, "nodes-storage-cancel");
    assert!(world.borrow().slots.is_empty() && world.borrow().places.is_empty());
}

#[test]
fn a_list_no_answer_came_for_takes_nothing_back() {
    let (mut cx, world) = shown(empty());
    a_vote_answers(&cx, &world, |_| {
        Some(Submitted::InDoubt {
            frame: [0; 32],
            until: 0,
        })
    });
    add(&mut cx);
    assert_eq!(voted(&cx).len(), 1, "nor is the rule voted");
    assert!(cx.find("nodes-storage-send").is_none(), "the form is over");
    assert!(cx.find("nodes-outcome").is_some());
    assert!(matches!(said(&cx).as_slice(), [Said::Set { .. }]));
    assert!(world.borrow().slots.contains(&node_key()));
}

#[test]
fn a_reader_with_no_vote_has_whoever_votes_asked_once_the_place_works() {
    let (mut cx, world) = shown_to_an_asker(empty());
    fill(&mut cx);
    assert!(
        shows(&cx, "ada gets a request in Approvals."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("nodes-storage-copies").is_none());
    assert!(cx.has_text("Validators keep every file."));
    click(&mut cx, "nodes-storage-send");
    let sent = submitted(&cx);
    let [Op::Ask { motion, note }] = sent.as_slice() else {
        panic!("one question: {sent:?}");
    };
    assert_eq!(*motion, lists("r2"));
    let headline = say!(adds_storage_name, name = "r2");
    assert_eq!(note.lines().next(), Some(headline.as_str()));
    assert!(note.contains(say!(deleting_stays_as_none_now)));
    assert!(cx.find("nodes-storage-send").is_none(), "the form is over");
    assert!(cx.has_text(say!(storage_is_asked_for)), "{:?}", cx.texts());
    assert!(matches!(said(&cx).as_slice(), [Said::Set { .. }]));
    let world = world.borrow();
    assert!(world.slots.contains(&node_key()) && world.places.contains_key(&node_key()));
}

#[test]
fn an_ask_that_is_refused_stays_in_the_form_and_leaving_takes_the_place_back() {
    let (mut cx, world) = shown_to_an_asker(empty());
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(refused("nobody is left to ask")));
    add(&mut cx);
    let [problem] = &texts_of(&cx, "nodes-storage-problem")[..] else {
        panic!("one problem");
    };
    assert!(problem.contains("nobody is left to ask"), "{problem}");
    click(&mut cx, "nodes-storage-cancel");
    assert!(world.borrow().slots.is_empty() && world.borrow().places.is_empty());
}

#[test]
fn an_ask_no_answer_came_for_takes_nothing_back() {
    let (mut cx, world) = shown_to_an_asker(empty());
    cx.host().handle::<Submit<Valset>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 0,
        })
    });
    add(&mut cx);
    assert!(cx.find("nodes-storage-send").is_none(), "the form is over");
    assert!(cx.find("nodes-outcome").is_some());
    assert!(world.borrow().slots.contains(&node_key()));
    assert!(world.borrow().places.contains_key(&node_key()));
}

#[test]
fn a_storage_that_was_asked_for_says_whom_it_waits_for_and_keeps_its_computer() {
    let (mut cx, _) = shown_to_an_asker(unlisted());
    was_asked_for(&mut cx, false);
    assert!(cx.has_text(say!(vote_gathering)), "{:?}", cx.texts());
    assert!(shows(&cx, "Waiting for ada to approve."));
    assert!(cx.find("nodes-storage-give-up-r2").is_none());
    click(&mut cx, "nodes-storage-add");
    assert!(cx.has_text(say!(none_of_your_nodes_can)));
}

#[test]
fn a_storage_that_was_declined_is_asked_for_again_or_given_up() {
    let mut world = unlisted();
    world.network.copies = 1;
    let (mut cx, _) = shown_to_an_asker(world);
    was_asked_for(&mut cx, true);
    let who = say!(who_declined_storage, who = "ada");
    assert!(cx.has_text(&who), "{:?}", cx.texts());
    click(&mut cx, "nodes-storage-ask-again-r2");
    let sent = submitted(&cx);
    let [Op::Ask { motion, note }] = sent.as_slice() else {
        panic!("one question: {sent:?}");
    };
    assert_eq!(*motion, lists("r2"));
    let rule = say!(deleting_stays_as_copies_now, copies = 1u32);
    assert!(note.contains(&rule), "as things are by now: {note}");
    assert!(cx.has_text(say!(storage_is_asked_for)));

    let (mut cx, world) = shown_to_an_asker(unlisted());
    was_asked_for(&mut cx, true);
    click(&mut cx, "nodes-storage-give-up-r2");
    assert!(matches!(said(&cx).as_slice(), [Said::Drop { .. }]));
    assert!(world.borrow().slots.is_empty() && world.borrow().places.is_empty());
    assert!(submitted(&cx).is_empty());
}

#[test]
fn a_name_that_was_asked_for_is_taken_until_the_vote_ends() {
    let (mut cx, _) = shown_to_an_asker(World {
        nodes: vec![SEED, SECOND],
        ..unlisted()
    });
    was_asked_for(&mut cx, false);
    add(&mut cx);
    let problem = words::name_taken("r2");
    assert_eq!(texts_of(&cx, "nodes-storage-name-problem"), [problem]);
    assert!(said(&cx).is_empty() && submitted(&cx).is_empty());
}

#[test]
fn a_storage_that_was_declined_is_not_asked_for_under_a_name_another_has_by_now() {
    let mut world = unlisted();
    let another = storage("r2", [8; 32]);
    world.network.storages = vec![(Open::of(&another), None)];
    let (mut cx, _) = shown_to_an_asker(world);
    was_asked_for(&mut cx, true);
    let why = say!(declined_storage_lost_its_name, name = "r2");
    assert!(cx.has_text(&why), "{:?}", cx.texts());
    assert!(cx.find("nodes-storage-ask-again-r2").is_none());
    assert!(cx.find("nodes-storage-give-up-r2").is_some());
}

#[test]
fn a_storage_that_was_declined_is_shown_to_whoever_set_its_place_alone() {
    let mut world = unlisted();
    world.places.get_mut(&node_key()).unwrap().by = 2;
    let (mut cx, _) = shown_to_an_asker(world);
    was_asked_for(&mut cx, true);
    assert!(!cx.has_text(say!(declined)), "{:?}", cx.texts());
    assert!(cx.find("nodes-storage-give-up-r2").is_none());
}

#[test]
fn a_place_tried_on_one_node_before_another_was_listed_is_taken_back() {
    let (mut cx, world) = shown(World {
        nodes: vec![SEED, SECOND],
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    a_vote_answers(&cx, &world, |_| None);
    add(&mut cx);
    assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
    world.borrow_mut().finds = State::Works;
    pick(&mut cx, "nodes-storage-node", 1);
    cx.simulate_input("nodes-storage-field-address", "https://r2.example.com");
    cx.simulate_input("nodes-storage-field-secret_key", "hunter2");
    click(&mut cx, "nodes-storage-send");
    let world = world.borrow();
    let listed = world.network.listed();
    assert_eq!(listed[0].0.node, key_of(&SECOND));
    assert_eq!(world.slots, BTreeSet::from([key_of(&SECOND)]));
    assert_eq!(world.places.len(), 1);
}

#[test]
fn a_place_the_network_lists_by_now_is_not_stopped_with_the_form() {
    let (mut cx, world) = shown(World {
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    let by_another = (Open::of(&storage("r2", LABEL)), None);
    world.borrow_mut().network.storages.push(by_another);
    click(&mut cx, "nodes-storage-cancel");
    let world = world.borrow();
    assert!(world.slots.contains(&node_key()) && world.places.contains_key(&node_key()));
}

#[test]
fn a_key_put_right_is_tried_again_and_then_voted() {
    let (mut cx, world) = shown(World {
        finds: State::Fails(REFUSED.into()),
        ..empty()
    });
    add(&mut cx);
    world.borrow_mut().finds = State::Works;
    let placed = |world: &mut World| world.places.get_mut(&node_key()).unwrap().set_at = 40;
    placed(&mut world.borrow_mut());
    click(&mut cx, "nodes-storage-send");
    assert_eq!(voted(&cx).len(), 2);
    let runs = world.borrow().slots.contains(&node_key());
    assert!(runs, "what was listed is not taken back");
}

#[test]
fn the_vote_waits_until_the_node_tried_the_place() {
    let (mut cx, world) = shown(World {
        finds: State::Untried,
        ..empty()
    });
    let moved = cx.host().stream::<NamedChanges>();
    add(&mut cx);
    assert!(cx.has_text(say!(node_is_trying_it_it)) && submitted(&cx).is_empty());
    let works = |world: &mut World| {
        world.places.get_mut(&node_key()).unwrap().state = Open::of(&State::Works);
    };
    works(&mut world.borrow_mut());
    moved.send(None);
    cx.run_until_parked();
    assert_eq!(voted(&cx).len(), 2);
}

#[test]
fn what_is_not_filled_in_or_named_twice_sends_nothing() {
    let (mut cx, _) = shown(empty());
    click(&mut cx, "nodes-storage-add");
    click(&mut cx, "nodes-storage-send");
    assert_eq!(
        texts_of(&cx, "nodes-storage-field-address-problem"),
        ["Address is not filled in."]
    );
    assert!(cx.find("nodes-storage-problem").is_none(), "said once");
    assert!(said(&cx).is_empty());

    let mut taken = listing(1, 10, 10);
    let elsewhere = Storage {
        node: THIS.to_vec(),
        ..storage("r2", LABEL)
    };
    taken.network.storages[0].0 = Open::of(&elsewhere);
    taken.places.clear();
    let (mut cx, _) = shown(empty_place_of(taken));
    add(&mut cx);
    let problem = words::name_taken("r2");
    assert_eq!(texts_of(&cx, "nodes-storage-name-problem"), [problem]);
    assert!(said(&cx).is_empty());
}

fn empty_place_of(world: World) -> World {
    World {
        slots: BTreeSet::new(),
        ..world
    }
}

#[test]
fn files_that_move_show_how_far_and_one_full_storage_that_it_is_the_only_one() {
    let (cx, _) = shown(listing(1, 6, 6));
    for text in [
        say!(in_storage),
        "6.0 GiB",
        say!(not_moved_yet),
        "4.0 GiB",
        say!(taking_files),
        "Has 6.0 GiB, lacks 4.0 GiB",
        say!(everything_works_as_usual_meanwhile),
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.find("nodes-storages-moved").is_some());
    let (cx, _) = shown(listing(1, 10, 10));
    assert!(cx.has_text(say!(has_every_file)) && cx.has_text(&words::only_one("r2")));
    assert!(cx.find("nodes-storages-moved").is_none());
}

#[test]
fn a_storage_is_not_said_to_have_every_file_while_older_ones_are_looked_at() {
    let mut world = listing(1, 10, 10);
    world.network.stowing = Some(Open::of(&Stowing::Past {
        after: None,
        kinds: 1,
    }));
    let (cx, _) = shown(world);
    assert!(cx.has_text(say!(taking_files)) && cx.has_text(words::COUNTING.said()));
}

#[test]
fn a_stopped_storage_says_why_and_its_owner_puts_it_right() {
    let mut world = listing(1, 10, 10);
    world.network.storages[0].1 = Some(Open::of(&Standing {
        said: 90,
        stopped: Some(REFUSED.into()),
    }));
    let (mut cx, _) = shown(world);
    assert!(cx.has_text(say!(stopped)) && cx.has_text(REFUSED));
    click(&mut cx, "nodes-storage-r2");
    assert!(shows(&cx, "Older files do not open meanwhile."));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    click(&mut cx, "nodes-storage-setting-0");
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["https://r2.example.com"]);
    click(&mut cx, "nodes-storage-change");
    assert!(
        cx.find("nodes-storage-kind").is_none(),
        "its kind and node stay"
    );
    cx.simulate_input("nodes-storage-field-secret_key", "hunter3");
    click(&mut cx, "nodes-storage-send");
    let said = said(&cx);
    let [Said::Set { settings, .. }] = said.as_slice() else {
        panic!("one Set");
    };
    assert_eq!(settings.len(), 2);
    assert!(submitted(&cx).is_empty(), "no vote for a new key");
    assert!(cx.find("nodes-storage-out").is_some(), "back on its page");
}

#[test]
fn trying_again_keeps_the_key_it_had() {
    let mut world = listing(1, 10, 10);
    world.stowage.storages[0] = Open::of(&AtStorage {
        label: LABEL,
        has: amount(10),
        unanswered: Some("the lane closed".into()),
    });
    let (mut cx, _) = shown(world);
    click(&mut cx, "nodes-storage-r2");
    click(&mut cx, "nodes-storage-try");
    let said = said(&cx);
    let [Said::Set { settings, .. }] = said.as_slice() else {
        panic!("one Set");
    };
    let names: Vec<&str> = settings.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["address"]);
}

#[test]
fn a_storage_another_reader_set_is_not_theirs_to_change() {
    let mut world = listing(1, 10, 10);
    world.places.get_mut(&node_key()).unwrap().by = 2;
    let (mut cx, _) = shown(world);
    click(&mut cx, "nodes-storage-r2");
    assert!(cx.find("nodes-storage-change").is_none());
    assert!(cx.find("nodes-storage-out").is_some());
}

#[test]
fn taking_out_the_last_one_says_what_stops_opening_and_one_beside_a_full_one_that_nothing_does() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    click(&mut cx, "nodes-storage-r2");
    click(&mut cx, "nodes-storage-out");
    let lost = words::taken_out_lost("r2", 10 * GB);
    assert!(cx.has_text(&lost), "{:?}", cx.texts());
    click(&mut cx, "nodes-storage-yes");
    let out = BlobsOp::Unlist { name: "r2".into() };
    assert_eq!(voted(&cx), [out.clone(), BlobsOp::Copies { copies: 0 }]);

    let (mut cx, _) = shown(with_second(listing(2, 10, 10), 10));
    click(&mut cx, "nodes-storage-r2");
    click(&mut cx, "nodes-storage-out");
    assert!(cx.has_text(&words::taken_out_safe(Some("home"))));
    let fewer = "Validators will delete a file once 1 storage has it, instead of 2.";
    assert!(cx.has_text(fewer), "{:?}", cx.texts());
    click(&mut cx, "nodes-storage-yes");
    assert_eq!(voted(&cx), [out, BlobsOp::Copies { copies: 1 }]);
}

#[test]
fn the_votes_left_of_a_press_are_never_sent_to_another_network() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    click(&mut cx, "nodes-storage-r2");
    click(&mut cx, "nodes-storage-out");
    cx.host().never::<Submit<Valset>>();
    click(&mut cx, "nodes-storage-yes");
    let out = BlobsOp::Unlist { name: "r2".into() };
    assert_eq!(voted(&cx), std::slice::from_ref(&out));
    connected_to(&mut cx, "Other network");
    let counted = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    cx.host()
        .handle::<Submit<Valset>>(move |_| Ok(view::testing::applied(abi::encode(&counted))));
    cx.host().answer_held::<Submit<Valset>>();
    cx.run_until_parked();
    assert_eq!(voted(&cx), [out]);
}

#[test]
fn a_second_that_still_fills_does_not_stand_in() {
    let (mut cx, _) = shown(with_second(listing(1, 10, 10), 7));
    click(&mut cx, "nodes-storage-r2");
    click(&mut cx, "nodes-storage-out");
    assert!(cx.has_text(&words::taken_out_lost("r2", 3 * GB)));
    assert!(cx.has_text(&words::keep_them_open(Some("home"))));
}

#[test]
fn bringing_every_file_back_is_asked_first_and_shows_them_come() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    pick(&mut cx, "nodes-storage-copies", 0);
    assert!(
        cx.has_text(say!(keep_every_file_on_validators)) && cx.has_text(&words::fetches(10 * GB))
    );
    assert!(submitted(&cx).is_empty());
    click(&mut cx, "nodes-storage-yes");
    assert_eq!(voted(&cx), [BlobsOp::Copies { copies: 0 }]);

    let (cx, _) = shown(listing(0, 10, 4));
    assert!(cx.has_text(say!(giving_files_back)) && cx.has_text(say!(only_in_storage)));
}

/// Each of `keys` is on an account of that name, as the list of the reader's computers then has it.
fn are_called(cx: &mut TestAppContext, keys: &[Vec<u8>], name: &str) {
    let halo = cx.host().stand::<halo::Contract>();
    let keys = keys.iter().map(|key| (key.clone(), 40)).collect();
    serve_identity(cx, keys, vec![agent(40, name, 3, false)]);
    halo.moved();
    cx.run_until_parked();
}

#[test]
fn a_storage_runs_on_the_computer_by_the_name_the_list_has_for_it() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    are_called(&mut cx, &[node_key()], "shed");
    let row = texts_of(&cx, "nodes-storage-r2");
    assert!(
        row.contains(&"Bucket (R2, S3), run by shed".into()),
        "{row:?}"
    );
    click(&mut cx, "nodes-storage-r2");
    assert_eq!(texts_of(&cx, "nodes-storage-runs-on"), ["shed"]);

    let (mut cx, _) = shown(empty());
    are_called(&mut cx, &[node_key()], "shed");
    click(&mut cx, "nodes-storage-add");
    assert!(texts_of(&cx, "nodes-storage-node").contains(&"shed".into()));
}

#[test]
fn two_computers_of_one_name_are_told_by_their_keys_where_a_storage_runs() {
    let (mut cx, _) = shown(World {
        nodes: vec![SEED, SECOND],
        ..listing(1, 10, 10)
    });
    are_called(&mut cx, &[node_key(), key_of(&SECOND)], "shed");
    click(&mut cx, "nodes-storage-r2");
    let key = design::short_hex(&abi::hex(&node_key()));
    assert_eq!(
        texts_of(&cx, "nodes-storage-runs-on"),
        [say!(node_node, node = key)]
    );
}

#[test]
fn when_validators_delete_a_file_is_answered_by_a_time() {
    let (cx, _) = shown(listing(1, 10, 10));
    assert!(cx.has_text("When validators delete a file"));
    assert!(texts_of(&cx, "nodes-storage-copies").contains(&"Once 1 storage has it".into()));
}

#[test]
fn a_reader_with_no_vote_reads_the_rule_and_does_not_change_it() {
    let (cx, _) = shown_to_an_asker(listing(1, 10, 10));
    assert!(cx.has_text("Validators delete a file once 1 storage has it."));
    assert!(cx.find("nodes-storage-copies").is_none() && cx.find("nodes-storage-add").is_some());
}

#[test]
fn a_storage_whose_vote_waits_is_shown_gathering_it() {
    let waiting = valset::Waiting {
        motion: Open::of(&lists("r2")),
        voters: vec![OTHER.to_vec()],
        from: valset::Later(None),
    };
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let world = Rc::new(RefCell::new(empty()));
    blobs(&cx, &world);
    kind(&cx, &world);
    let (cx, _) = sheet_over(cx, &THIS, 3, vec![Open::of(&waiting)]);
    assert!(cx.has_text(say!(vote_gathering)));
    assert!(
        cx.has_text(&vote_view::ui::agreed(1, 3)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn on_a_phone_each_page_is_its_own_and_back_leaves_one_at_a_time() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    view::testing::sweep(&mut cx, |cx| {
        click(cx, "nodes-network");
        click(cx, "nodes-storage-r2");
        click(cx, "nodes-storage-out");
        assert!(cx.find("nodes-storage-yes").is_some());
        for left in ["nodes-storage-out", "nodes-storages", "nodes-list"] {
            cx.simulate_back();
            cx.run_until_parked();
            assert!(cx.find(left).is_some(), "{left}: {:?}", cx.texts());
        }
    });
    click(&mut cx, "nodes-network");
    click(&mut cx, "nodes-storage-add");
    assert!(cx.has_text(say!(add_storage)) && cx.has_text(say!(none_of_your_nodes_can)));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-storages").is_some());
}

#[test]
fn a_vote_from_here_says_what_it_did() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
    click(&mut cx, "nodes-storage-r2");
    click(&mut cx, "nodes-storage-out");
    click(&mut cx, "nodes-storage-yes");
    assert!(cx.find("nodes-storages").is_some() && cx.find("nodes-outcome").is_some());
}

fn has_free(cx: &TestAppContext, free: u64) {
    cx.host().handle::<Tells<tells::Storage>>(move |ask| {
        let mut page = super::screens::sheet_storage(ask)?;
        let disk = page.disk.as_mut().expect("the sheet's node says its disk");
        disk.available_bytes = free;
        Ok(page)
    });
}

#[test]
fn the_room_there_is_to_bring_files_back_to_is_what_the_newest_block_found() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    let heads = cx.host().stream::<ChainHeads>();
    let short = words::not_enough(5 * GB);
    has_free(&cx, 20 * GB);
    cx.simulate_drawn(false);
    cx.run_until_parked();
    cx.simulate_drawn(true);
    cx.run_until_parked();
    pick(&mut cx, "nodes-storage-copies", 0);
    assert!(cx.has_text(say!(keep_every_file_on_validators)) && !cx.has_text(&short));
    has_free(&cx, 5 * GB);
    heads.send(head());
    cx.run_until_parked();
    assert!(cx.has_text(&short), "{:?}", cx.texts());
}

#[test]
fn a_block_draws_the_storages_again_only_where_it_moved_an_amount() {
    let (mut cx, world) = shown(listing(1, 4, 4));
    let heads = cx.host().stream::<ChainHeads>();
    heads.send(head());
    let rested = cx.drawn_until_parked();
    assert!(!rested.contains("nodes-storages"), "{rested:?}");
    world.borrow_mut().stowage.gone = amount(5);
    heads.send(head());
    let moved = cx.drawn_until_parked();
    assert!(moved.contains("nodes-storages"), "{moved:?}");
}

#[test]
fn another_node_of_the_network_says_its_own_amounts() {
    let (mut cx, world) = shown(listing(1, 10, 10));
    let heads = cx.host().stream::<ChainHeads>();
    let run_here = "run by this node";
    assert!(cx.has_text(&words::has(10 * GB, 0)) && !shows(&cx, run_here));
    world.borrow_mut().stowage = listing(1, 3, 0).stowage;
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            identity: node_key(),
            ..status()
        })
    });
    heads.send(head());
    cx.run_until_parked();
    assert!(shows(&cx, run_here), "{:?}", cx.texts());
    assert!(!cx.has_text(&words::has(10 * GB, 0)));
}

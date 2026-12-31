//! Storage over a network whose rows the tests write: what it says with no storage, and the places its links lead to.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::{Later, Open};
use abi::stowed::{Amount, AtStorage, Readers, Stowage};
use blobs_contract::storage::{Label, Offered, Storage, Storages as Network, Stowing};
use blobs_contract::{Contract as Blobs, Op as BlobsOp, Query as Asked, Reply as Told};
use halo_role::{self as halo, Capability as Grant};
use node_wire::tells;
use program::requires;
use programs_role::{self as programs, Contract as Programs};
use setting_view::testing::{self, Cast, Held, READER, Votes, asked, has_none, press, reads};
use storage_words::{Field, Form, Op as Said, Place, Query as Asks, Reply as Answers, State};
use validators_role::{Contract as Validators, Motion, Op};
use view::methods::{
    BlobSection, Call, ChainStatus, Description, HostRandom, HostRoute, LinkVisit, NamedQuery,
    NamedSubmit, NodeStatus, ProgramDescribe, Sectioned, Submit, Submitted, Tells, refusal,
};
use view::testing::{TestAppContext, applied, refused};

use super::*;

mod adding;
mod asked_for;
mod heard;
mod listed;

const BUCKET: &str = "ducktape-industries/storage-bucket";
const SOFTWARE: &str = "ducktape-industries/updates";
const LABEL: Label = [7; 32];
const OTHER_LABEL: Label = [8; 32];
const SEED: [u8; 32] = [9; 32];
const SECOND: [u8; 32] = [10; 32];
/// The node the app is connected to, which is none of the reader's.
const THIS: [u8; 32] = [0xab; 32];
/// Somebody who approves nothing here: the one validator is `READER`'s.
const ASKER: u64 = 40;
const APPROVER: &str = "person-21";
const GB: u64 = 1 << 30;
const REFUSED: &str = "The bucket refused this key (403 InvalidAccessKeyId)";

struct World {
    network: Network,
    stowage: Stowage,
    /// Whose computers these are.
    reader: Option<u64>,
    /// The reader's computers, by the seeds of their keys.
    nodes: Vec<[u8; 32]>,
    places: BTreeMap<Vec<u8>, Place>,
    /// When the last place was set.
    set_at: u64,
    finds: State,
    /// The reader's computers the storage's program runs on.
    slots: BTreeSet<Vec<u8>>,
    readers: Vec<String>,
    /// What the storage's program asks of a computer beside writing to the network.
    asks: Vec<Grant>,
    /// What of that the reader let it do on their computers.
    may: Vec<Grant>,
    /// Whether the network's halo asks an owner for each part of that, and their computers hold it to that.
    by_parts: bool,
    /// What its code states and the network has yet to let it do.
    waits: Vec<Grant>,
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

/// A place its reader set.
fn place(node: Vec<u8>, state: State) -> Place {
    Place {
        node,
        by: READER,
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
        network: Network {
            copies: 0,
            stowing: None,
            storages: Vec::new(),
        },
        stowage: Stowage::default(),
        reader: None,
        nodes: vec![SEED],
        places: BTreeMap::new(),
        set_at: 40,
        finds: State::Works,
        slots: BTreeSet::new(),
        readers: Vec::new(),
        asks: Vec::new(),
        may: Vec::new(),
        by_parts: false,
        waits: Vec::new(),
    }
}

/// `r2` works on the reader's computer, and the network doesn't list it.
fn unlisted() -> World {
    World {
        places: BTreeMap::from([(node_key(), place(node_key(), State::Works))]),
        slots: BTreeSet::from([node_key()]),
        ..empty()
    }
}

/// `r2` has `has` of 10 files, `gone` of which the connected node let go of.
fn listing(copies: u32, has: u64, gone: u64) -> World {
    World {
        network: Network {
            copies,
            stowing: Some(Open::of(&Stowing::Done { kinds: 1 })),
            storages: vec![(Open::of(&storage("r2", LABEL)), None)],
        },
        stowage: Stowage {
            here: amount(10 - gone),
            gone: amount(gone),
            storages: vec![at(LABEL, has)],
        },
        ..unlisted()
    }
}

fn with_second(mut world: World, has: u64) -> World {
    let home = Open::of(&storage("home", OTHER_LABEL));
    world.network.storages.push((home, None));
    world.stowage.storages.push(at(OTHER_LABEL, has));
    world
}

impl World {
    fn blobs(&self, query: Asked) -> Told {
        match query {
            Asked::Storages => Told::Storages(Open::of(&self.network)),
            Asked::Stowage => Told::Stowage(Open::of(&self.stowage)),
            Asked::Readers => Told::Readers(Open::of(&Readers {
                programs: self.readers.clone(),
            })),
            Asked::Offers => Told::Offers(vec![Open::of(&Offered {
                program: BUCKET.into(),
                title: "Bucket (R2, S3)".into(),
            })]),
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn storage(&self, query: Asks) -> Answers {
        match query {
            Asks::Form => Answers::Form(Open::of(&form())),
            Asks::Place { node } => Answers::Place(self.places.get(&node).map(Open::of)),
        }
    }

    /// What the storage's program does with an op, or why it refuses it.
    fn told(&mut self, op: Said) -> Submitted {
        match op {
            Said::Set { node, .. } => {
                self.set_at += 1;
                let set = Place {
                    by: self.reader.expect("a reader has an account"),
                    set_at: self.set_at,
                    ..place(node.clone(), self.finds.clone())
                };
                self.places.insert(node, set);
            }
            Said::Drop { node } => {
                let listed = self.network.listed();
                if listed.iter().any(|(storage, _)| storage.node == node) {
                    return refused("wrong_state", "the network keeps files in it");
                }
                if self.places.remove(&node).is_none() {
                    return refused("wrong_state", "this node keeps no bodies by this program");
                }
            }
            other => panic!("only a placement says it: {other:?}"),
        }
        applied(Vec::new())
    }

    fn halo(&self, query: halo::Query) -> halo::Reply {
        match query {
            halo::Query::Computers {
                which: halo::Which::Of(owner),
                ..
            } => {
                assert_eq!(Some(owner), self.reader);
                let computers = self.nodes.iter();
                let runs = self.by_parts.then(|| Open::of(&holds_each_to_its_own()));
                let computers = computers.map(|seed| {
                    Open::of(&halo::Computer {
                        runs: runs.clone(),
                        ..computer(key_of(seed), owner)
                    })
                });
                halo::Reply::Computers {
                    computers: computers.collect(),
                    next: None,
                }
            }
            halo::Query::Permits { programs, node } => {
                assert_eq!(programs, [BUCKET]);
                let permitted = self.permitted(node.as_ref());
                halo::Reply::Permits(vec![Some(Open::of(&permitted))])
            }
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn permitted(&self, node: Option<&Vec<u8>>) -> halo::Permitted {
        let placed = node.is_some_and(|node| self.slots.contains(node));
        let does = match (node, placed) {
            (None, _) => &[][..],
            (Some(_), true) => self.may.as_slice(),
            (Some(_), false) => self.asks.as_slice(),
        };
        let given = (self.by_parts & node.is_some()).then(|| {
            let writes: &[Grant] = if does.is_empty() {
                &[]
            } else {
                &[Grant::Submit]
            };
            Open::of(&halo::given::powers(&[writes, does].concat()))
        });
        halo::Permitted {
            grants: halo::Grants {
                grants: [&[Grant::Submit], self.asks.as_slice()].concat(),
                targets: Vec::new(),
            },
            does: does.to_vec(),
            placed,
            given: Later(given),
            ..halo::Permitted::default()
        }
    }

    fn placed(&mut self, op: halo::Op) {
        let (node, does) = match op {
            halo::Op::Place { node, does, .. } if !self.by_parts => (node, does),
            halo::Op::PlaceWithin { node, gives, .. } if self.by_parts => {
                let gives = gives.read().expect("what this halo knows");
                let mut does = gives.powers;
                does.retain(|power| halo::named_by_place(*power));
                (node, does)
            }
            op => panic!("this page only puts a program on a computer: {op:?}"),
        };
        assert_eq!(does, self.asks, "a placement names all it is to do there");
        self.may = does;
        self.slots.insert(node);
    }

    /// What the code of the storage's program states of itself.
    fn section(&self) -> Vec<u8> {
        requires::write(&requires::Stated {
            halo: Some(requires::StatedHalo {
                grants: [
                    &[Grant::Submit],
                    self.asks.as_slice(),
                    self.waits.as_slice(),
                ]
                .concat(),
                targets: Vec::new(),
                optional: Vec::new(),
            }),
            ..requires::Stated::default()
        })
    }

    /// What the parts of a vote that passed do.
    fn takes(&mut self, motion: &Motion) {
        for op in ops_of(motion) {
            match op {
                BlobsOp::List { storage } => {
                    self.network.storages.push((Open::of(&storage), None));
                }
                BlobsOp::Unlist { name } => {
                    let stays = |(storage, _): &(Open<Storage>, _)| {
                        storage.read().is_some_and(|storage| storage.name != name)
                    };
                    self.network.storages.retain(stays);
                }
                BlobsOp::Copies { copies } => self.network.copies = copies,
                other => panic!("nothing the page asks for: {other:?}"),
            }
        }
    }
}

fn holds_each_to_its_own() -> halo::Runs {
    halo::Runs {
        commit: None,
        core: None,
        protocol: 1,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(true),
    }
}

fn computer(key: Vec<u8>, owner: u64) -> halo::Computer {
    halo::Computer {
        key,
        owner: Some(owner),
        since: 1,
        beside: None,
        runs: None,
        lent: Open::of(&halo::Lent {
            share: Open::of(&halo::Share::default()),
            most: None,
            anyone: Later(false),
        }),
    }
}

fn status(identity: Vec<u8>) -> NodeStatus {
    NodeStatus {
        chain_id: "wasabi#725bcad1".into(),
        time: 100,
        block_time_ms: 1000,
        epoch_length: 100,
        height: 4200,
        tip: [0xab; 32],
        root: [0xcd; 32],
        epoch: 42,
        identity,
        contract: 7,
    }
}

fn answers_blobs(cx: &TestAppContext, world: &Shared) {
    let world = world.clone();
    cx.host()
        .handle::<Query<Blobs>>(move |query| Ok(world.borrow().blobs(query)));
}

fn answers(cx: &TestAppContext, world: &Shared) {
    answers_blobs(cx, world);
    let host = cx.host();
    host.fills(software_trait::NAME, Some(SOFTWARE));
    let held = world.clone();
    host.handle::<NamedQuery>(move |call: Call| {
        assert_eq!(call.target, BUCKET);
        let query = abi::decode(&call.body).expect("a storage's query");
        Ok(abi::encode(&held.borrow().storage(query)))
    });
    let held = world.clone();
    host.handle::<NamedSubmit>(move |call: Call| {
        assert_eq!(call.target, BUCKET);
        let op = abi::decode(&call.body).expect("a storage's op");
        Ok(held.borrow_mut().told(op))
    });
    let held = world.clone();
    host.handle::<Query<halo::Contract>>(move |query| Ok(held.borrow().halo(query)));
    let held = world.clone();
    host.handle::<Submit<halo::Contract>>(move |op| {
        held.borrow_mut().placed(op);
        Ok(applied(Vec::new()))
    });
    let held = world.clone();
    host.handle::<BlobSection>(move |_| {
        let section = Some(held.borrow().section());
        Ok(Some(Sectioned { section }))
    });
    host.handle::<ProgramDescribe>(|_| Ok(Some(Description::default())));
    host.handle::<Query<Programs>>(|query| match query {
        programs::Query::Program(program) => Ok(programs::Reply::Program {
            height: 1,
            entry: Some(programs::Entry {
                program,
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        }),
        other => panic!("unexpected query: {other:?}"),
    });
    host.handle::<ChainStatus>(|()| Ok(status(THIS.to_vec())));
    host.refuse::<Tells<tells::Storage>>(refusal::UNKNOWN_REQUEST, "an app beside no node");
    host.handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
}

/// The screen over `world`, once `first` changed what the host answers, to whoever `votes` says reads. The places of the
/// world's reader are theirs.
fn opened(
    mut world: World,
    votes: Votes,
    first: impl FnOnce(&TestAppContext),
) -> (TestAppContext, Shared, Held) {
    world.reader = votes.account;
    for place in world.places.values_mut() {
        if place.by == READER {
            place.by = votes.account.unwrap_or(READER);
        }
    }
    let mut cx = TestAppContext::new();
    let world = Rc::new(RefCell::new(world));
    answers(&cx, &world);
    let votes = testing::answers(&cx, votes);
    first(&cx);
    cx.open::<Storages>();
    testing::seated(&mut cx, &votes);
    (cx, world, votes)
}

/// To the one who approves every change here.
fn shown(world: World) -> (TestAppContext, Shared, Held) {
    opened(world, Votes::alone(), |_| {})
}

fn asker() -> Votes {
    Votes {
        account: Some(ASKER),
        ..Votes::alone()
    }
}

/// To somebody who approves nothing here and has whoever does asked.
fn shown_to_an_asker(world: World) -> (TestAppContext, Shared, Held) {
    opened(world, asker(), |_| {})
}

fn motion_of(ops: impl IntoIterator<Item = BlobsOp>) -> Motion {
    kept::motion(ops).expect("a vote for something")
}

fn lists(name: &str, node: Vec<u8>) -> BlobsOp {
    let storage = Storage {
        node,
        ..storage(name, LABEL)
    };
    BlobsOp::List { storage }
}

/// The votes for `motion`, which the reader asked for, with whoever approves here yet to answer.
fn waits_for(motion: Motion, votes: Votes) -> Votes {
    let cast = Cast {
        motion,
        voters: Vec::new(),
        waits_on: vec![READER],
    };
    Votes {
        open: vec![cast],
        ..votes
    }
}

fn ops_of(motion: &Motion) -> Vec<BlobsOp> {
    let ops = vote_view::open::motions(motion).into_iter();
    let ops = ops.map(|motion| {
        let Motion::Role { role, op } = motion else {
            panic!("the page asks one role alone: {motion:?}");
        };
        assert_eq!(role, abi::role::BLOBS);
        abi::decode(&op).expect("an op of blobs")
    });
    ops.collect()
}

/// What each vote the page asked for does.
fn asks(cx: &TestAppContext) -> Vec<Vec<BlobsOp>> {
    asked(cx).iter().map(ops_of).collect()
}

/// What whoever approves the last vote asked for reads of it.
fn note(cx: &TestAppContext) -> String {
    let sent = cx.host().requests::<Submit<Validators>>();
    let Some(Op::Propose { note, .. }) = sent.last() else {
        panic!("the page asks for votes and casts none: {sent:?}");
    };
    note.clone()
}

fn said(cx: &TestAppContext) -> Vec<Said> {
    let calls = cx.host().requests::<NamedSubmit>();
    let to_it = calls.iter().filter(|call| call.target == BUCKET);
    let ops = to_it.map(|call| abi::decode(&call.body));
    ops.map(|op| op.expect("a storage's op")).collect()
}

/// The next block carries what the page sent.
fn lands(cx: &mut TestAppContext) {
    cx.host().landed();
    cx.run_until_parked();
}

fn fill(cx: &mut TestAppContext) {
    press(cx, "storage-add");
    for (field, text) in [
        ("storage-name", "r2"),
        ("storage-field-address", "https://r2.example.com"),
        ("storage-field-secret_key", "hunter2"),
    ] {
        cx.simulate_input(field, text);
    }
}

fn add(cx: &mut TestAppContext) {
    fill(cx);
    press(cx, "storage-send");
}

/// The picker opens over where it stands, and its choice `index` is pressed.
fn pick(cx: &mut TestAppContext, picker: &str, index: usize) {
    press(cx, picker);
    cx.simulate_bounds(&format!("{picker}-anchor"), (24., 120.), (420., 28.));
    cx.run_until_parked();
    press(cx, &format!("{picker}-{index}"));
}

fn is_disabled(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

fn shows(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().iter().any(|shown| shown.contains(text))
}

fn texts_of(cx: &TestAppContext, key: &str) -> Vec<String> {
    let mut texts = Vec::new();
    collect(cx.node(key), &mut texts);
    texts
}

fn collect(node: &view::wire::Node, texts: &mut Vec<String>) {
    use view::wire::Node;
    match node {
        Node::Text(text) => texts.push(text.content.to_string()),
        Node::Container(container) => {
            for child in &container.children {
                collect(child, texts);
            }
        }
        _ => {}
    }
}

/// The link the last press opened.
fn followed(cx: &TestAppContext) -> String {
    let visits = cx.host().requests::<LinkVisit>();
    visits.last().expect("a link was opened").link.clone()
}

#[test]
fn a_network_with_no_storage_says_what_one_is_and_whoever_has_a_computer_adds_it() {
    for (cx, _, _) in [shown(empty()), shown_to_an_asker(empty())] {
        reads(
            &cx,
            &[
                say!(this_network_has_none_every),
                say!(storage_keeps_contents_of_files),
            ],
        );
        assert!(cx.find("storage-add").is_some(), "{:?}", cx.texts());
    }
    let with_no_computer = World {
        nodes: Vec::new(),
        ..empty()
    };
    let nobody = Votes {
        account: None,
        ..Votes::alone()
    };
    for (world, votes, why) in [
        (
            with_no_computer,
            asker(),
            say!(storage_runs_on_your_computer),
        ),
        (empty(), nobody, vote_view::ui::NEEDS_AN_ACCOUNT.said()),
    ] {
        let (cx, _, _) = opened(world, votes, |_| {});
        reads(&cx, &[say!(this_network_has_none_every), why]);
        has_none(&cx, &["storage-add"]);
    }
}

#[test]
fn where_nobody_can_be_asked_nobody_adds_a_storage() {
    let (cx, _, _) = opened(empty(), Votes::alone(), |cx| {
        cx.host().fills("approvals", None);
    });
    reads(&cx, &[say!(storage_is_added_by_validators)]);
    has_none(&cx, &["storage-add"]);
}

#[test]
fn a_program_that_would_lose_the_files_is_named_and_updated_before_a_storage_is_added() {
    let (mut cx, _, _) = shown(World {
        readers: vec!["ducktape-industries/harness".into()],
        ..empty()
    });
    let first = words::update_first(&["ducktape-industries/harness".into()]);
    reads(&cx, &[&first]);
    let add = cx.interactivity("storage-add");
    assert!((add.aria.disabled == Some(true)) & add.on_click.is_none());
    press(&mut cx, "to-software");
    let software = "duck://wasabi-725bcad1/@ducktape-industries/updates";
    assert_eq!(followed(&cx), software);
}

#[test]
fn storages_that_were_refused_are_read_again_by_a_press() {
    let (mut cx, world, _) = opened(empty(), Votes::alone(), |cx| {
        cx.host()
            .refuse::<Query<Blobs>>("unavailable", "The node could not be reached.");
    });
    assert!(shows(&cx, "The node could not be reached."));
    answers_blobs(&cx, &world);
    press(&mut cx, "setting-retry");
    reads(&cx, &[say!(this_network_has_none_every)]);
}

#[test]
fn a_link_opens_a_storage_by_its_name_and_says_where_none_has_it() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    let routes = cx.host().stream::<HostRoute>();
    routes.send("storage/r2".into());
    cx.run_until_parked();
    assert!(cx.find("storage-out").is_some(), "{:?}", cx.texts());
    routes.send("storage/attic".into());
    cx.run_until_parked();
    let nobody = say!(no_storage_has_that_name, name = "attic");
    reads(&cx, &[&nobody]);
    routes.send(String::new());
    cx.run_until_parked();
    assert!(cx.find("storage-row-r2").is_some(), "{:?}", cx.texts());
    cx.simulate_link_to_nothing("run/anything");
}

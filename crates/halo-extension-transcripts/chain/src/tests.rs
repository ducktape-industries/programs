//! The transcripts program on a MockChain: a sound is written down once for everyone who asks,
//! handed to the node with the fewest, on from a node that left, and told to each asker as it asked.
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item as Cell;

use crate::*;

const NODE: [u8; 32] = [7; 32];
const SPARE: [u8; 32] = [8; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const ASKER: &str = "asker";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Asks {
    Awaits(Vec<BlobId>),
    IsTold { sound: Vec<BlobId>, takes: bool },
    Told { takes: bool, said: Open<Said> },
}

const HEARD: Cell<Vec<Said>> = Cell::new("heard");

struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Asks;
    type Query = ();
    type Reply = Vec<Said>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Said>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

fn hears(ctx: &Ctx, said: Open<Said>) -> Result<(), Error> {
    let mut heard = HEARD.get(ctx)?.unwrap_or_default();
    heard.push(said.read().expect("this build's own words"));
    HEARD.put(ctx, &heard);
    Ok(())
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, op: Asks) -> Result<(), Error> {
        match op {
            Asks::Awaits(sound) => {
                let write = Op::Write { sound, tell: None };
                let answer = ctx.call_raw(PROGRAM, abi::encode(&write)).await?;
                hears(&ctx, abi::decode(&answer).expect("what became of a sound"))
            }
            Asks::IsTold { sound, takes } => {
                let mut tell = abi::encode(&Asks::Told {
                    takes,
                    said: Said::Nothing.into(),
                });
                tell.truncate(2);
                let write = Op::Write {
                    sound,
                    tell: Some(tell),
                };
                ctx.emit(PROGRAM, &write, Sent::None);
                Ok(())
            }
            Asks::Told { takes, said } => match takes {
                true => hears(&ctx, said),
                false => Err(invalid("the asker takes it no more")),
            },
        }
    }
}

struct HoldsEveryBlobAsCode;

impl Program for HoldsEveryBlobAsCode {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(_: &QueryCtx, _: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        let holding = blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: programs::CODE_KIND.into(),
            since: 1,
        };
        Ok(blob::contract::Reply::Held(Some(holding)))
    }
}

fn the_vote() -> Origin {
    Origin::Program("valset".into())
}

fn founded(placed_on: &[[u8; 32]]) -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<programs::Programs>(programs::PROGRAM);
    chain.seat_awaiting::<Transcripts>(PROGRAM);
    chain.seat_awaiting::<Asker>(ASKER);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    let create = identity::Op::Create {
        name: "Owner".into(),
        scheme: Scheme::Ed25519,
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    let made = chain.submit(owner, identity::PROGRAM, &create).unwrap();
    let owner = abi::decode(&made).unwrap();
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "valset".into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    chain.kernel(identity::PROGRAM, register).unwrap();
    with_params(&chain, Vec::new());
    let granted = halo::Op::Grants {
        program: PROGRAM.into(),
        grants: Some(halo::Grants {
            grants: Vec::new(),
            targets: Vec::new(),
        }),
    };
    chain.submit(the_vote(), halo::PROGRAM, &granted).unwrap();
    for node in [NODE, SPARE] {
        let register = halo::Op::Register { owner };
        let signed = Origin::Signed(node.to_vec());
        chain.submit(signed, halo::PROGRAM, &register).unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        for op in [claim, attach] {
            let signed = Origin::Signed(OWNER_KEY.to_vec());
            chain.submit(signed, halo::PROGRAM, &op).unwrap();
        }
    }
    placed_on.iter().for_each(|node| place(&chain, node));
    chain
}

fn module() -> Vec<u8> {
    use ::program::section::{CUSTOM, MODULE};
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    let mut code = MODULE.to_vec();
    code.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    code.extend(body);
    code
}

fn with_params(chain: &MockChain, params: Vec<u8>) {
    let entry = |program: &str, params: Vec<u8>| programs::Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, module()).unwrap(),
        params,
    };
    let genesis = programs::Genesis {
        programs: vec![entry(PROGRAM, params), entry("valset", Vec::new())],
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

fn place(chain: &MockChain, node: &[u8]) {
    let place = halo::Op::PlaceOn {
        node: node.to_vec(),
        program: PROGRAM.into(),
        folder: None,
    };
    chain.submit(the_vote(), halo::PROGRAM, &place).unwrap();
}

fn leaves(chain: &MockChain, id: u64) {
    let unplace = halo::Op::Unplace { id };
    chain.submit(the_vote(), halo::PROGRAM, &unplace).unwrap();
    let env = chain.env(PROGRAM);
    chain.at(env.height + 2, env.time);
}

fn sound(of: u8) -> Vec<BlobId> {
    vec![BlobId::Sha256([of; 32]), BlobId::Sha256([0; 32])]
}

fn key(chain: &MockChain, of: u8) -> Key {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    key_of(&ctx, &sound(of))
}

fn asks(chain: &MockChain, op: Asks) {
    let signed = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(signed, ASKER, &op).unwrap();
}

fn is_told(chain: &MockChain, of: u8) {
    let sound = sound(of);
    asks(chain, Asks::IsTold { sound, takes: true });
}

fn heard(chain: &MockChain) -> Vec<Said> {
    chain.query(ASKER, &()).unwrap()
}

fn says(chain: &MockChain, node: [u8; 32], of: u8, said: Said) -> Result<Vec<u8>, Error> {
    let key = key(chain, of);
    let signed = Origin::Signed(node.to_vec());
    chain.submit(
        signed,
        PROGRAM,
        &Op::Written {
            key,
            said: said.into(),
        },
    )
}

fn now(chain: &MockChain, of: u8) -> Option<Said> {
    let asked = Query::Said {
        sounds: vec![sound(of)],
    };
    let Reply::Said(said) = chain.query(PROGRAM, &asked).unwrap();
    let [said] = said.try_into().unwrap();
    said.map(|said| said.read().unwrap())
}

fn is_kept(chain: &MockChain) -> bool {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let sounds = SOUNDS.all(&ctx).unwrap();
    let told = TOLD.all(&ctx).unwrap();
    !sounds.is_empty() || !told.is_empty()
}

fn on(chain: &MockChain, node: [u8; 32]) -> u64 {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    ON_NODE.count(&ctx, &node.to_vec()).unwrap()
}

fn words(said: &str) -> Said {
    Said::Words(said.into())
}

#[test]
fn everyone_who_asks_while_a_sound_is_written_is_told_once_it_is_and_who_asks_later_at_once() {
    let chain = founded(&[NODE]);
    assert_eq!(now(&chain, 1), None);
    asks(&chain, Asks::Awaits(sound(1)));
    is_told(&chain, 1);
    is_told(&chain, 1);
    assert_eq!(now(&chain, 1), Some(Said::Writing));
    assert_eq!(on(&chain, NODE), 1);
    assert!(heard(&chain).is_empty());
    says(&chain, NODE, 1, words("three o'clock")).unwrap();
    assert_eq!(
        heard(&chain),
        [words("three o'clock"), words("three o'clock")]
    );
    assert_eq!(on(&chain, NODE), 0);
    is_told(&chain, 1);
    asks(&chain, Asks::Awaits(sound(1)));
    assert_eq!(heard(&chain).len(), 4);
    assert_eq!(
        on(&chain, NODE),
        0,
        "a sound with words is never written again"
    );
}

#[test]
fn an_asker_that_takes_it_no_more_stops_no_one_else_from_hearing() {
    let chain = founded(&[NODE]);
    let gone = Asks::IsTold {
        sound: sound(1),
        takes: false,
    };
    asks(&chain, gone);
    is_told(&chain, 1);
    says(&chain, NODE, 1, Said::Nothing).unwrap();
    assert_eq!(heard(&chain), [Said::Nothing]);
    assert_eq!(now(&chain, 1), Some(Said::Nothing));
}

#[test]
fn with_no_computer_a_sound_is_off_nothing_of_the_ask_is_kept_and_one_placed_later_writes_it() {
    let chain = founded(&[]);
    assert_eq!(now(&chain, 1), Some(Said::Off));
    is_told(&chain, 1);
    asks(&chain, Asks::Awaits(sound(1)));
    assert_eq!(heard(&chain), [Said::Off, Said::Off]);
    assert!(!is_kept(&chain));
    place(&chain, &NODE);
    assert_eq!(now(&chain, 1), None);
    is_told(&chain, 1);
    assert_eq!(now(&chain, 1), Some(Said::Writing));
    says(&chain, NODE, 1, Said::Unwritten("no ogg".into())).unwrap();
    is_told(&chain, 1);
    says(&chain, NODE, 1, words("now it reads")).unwrap();
    assert_eq!(heard(&chain).last(), Some(&words("now it reads")));
}

#[test]
fn who_was_told_a_sound_has_no_words_is_told_again_when_anyone_has_it_tried_again() {
    let chain = founded(&[NODE]);
    let no_ogg = Said::Unwritten("no ogg".into());
    is_told(&chain, 1);
    says(&chain, NODE, 1, no_ogg.clone()).unwrap();
    asks(&chain, Asks::Awaits(sound(1)));
    says(&chain, NODE, 1, words("now it reads")).unwrap();
    let reads = words("now it reads");
    assert_eq!(heard(&chain), [no_ogg, reads.clone(), reads]);
    asks(&chain, Asks::Awaits(sound(1)));
    assert_eq!(heard(&chain).len(), 4, "what a sound says is told once");
}

#[test]
fn a_sound_goes_to_the_node_that_holds_the_fewest_of_those_whose_slot_takes_it() {
    let chain = founded(&[NODE, SPARE]);
    (1..=4).for_each(|of| is_told(&chain, of));
    assert_eq!((on(&chain, NODE), on(&chain, SPARE)), (2, 2));
    let labelled = Config {
        labels: vec!["hears".into()],
        ..Config::default()
    };
    with_params(&chain, abi::encode(&labelled));
    is_told(&chain, 5);
    assert_eq!(heard(&chain), [Said::Off]);
}

#[test]
fn of_nodes_that_hold_as_many_a_sound_goes_to_the_one_placed_first_whatever_its_key() {
    for (first, then) in [(NODE, SPARE), (SPARE, NODE)] {
        let chain = founded(&[first, then]);
        is_told(&chain, 1);
        assert_eq!((on(&chain, first), on(&chain, then)), (1, 0));
    }
}

#[test]
fn only_the_node_a_sound_is_on_says_what_became_of_it_and_only_once_it_is_over() {
    let chain = founded(&[NODE, SPARE]);
    is_told(&chain, 1);
    let holds = match on(&chain, NODE) {
        1 => (NODE, SPARE),
        _ => (SPARE, NODE),
    };
    let refused = |node, said| says(&chain, node, 1, said).unwrap_err().code;
    assert_eq!(refused(holds.1, words("not mine")), code::UNAUTHORIZED);
    assert_eq!(refused(holds.0, Said::Writing), code::INVALID_INPUT);
    assert_eq!(refused(holds.0, Said::Off), code::INVALID_INPUT);
    says(&chain, holds.0, 1, words("mine")).unwrap();
    assert_eq!(refused(holds.0, words("twice")), code::NOT_FOUND);
}

#[test]
fn a_node_that_leaves_hands_its_sounds_on_or_their_askers_hear_that_it_is_off() {
    let chain = founded(&[NODE, SPARE]);
    let hear = chain.submit(Origin::Signed(NODE.to_vec()), PROGRAM, &Op::Hear);
    hear.unwrap();
    is_told(&chain, 1);
    is_told(&chain, 2);
    assert_eq!((on(&chain, NODE), on(&chain, SPARE)), (1, 1));
    leaves(&chain, 0);
    assert_eq!((on(&chain, NODE), on(&chain, SPARE)), (0, 2));
    assert!(heard(&chain).is_empty());
    leaves(&chain, 1);
    assert_eq!(heard(&chain), [Said::Off, Said::Off]);
    assert_eq!(on(&chain, SPARE), 0);
    assert!(!is_kept(&chain));
}

#[test]
fn once_the_last_computer_left_what_was_written_stands_and_what_failed_is_off_until_one_is_back() {
    let chain = founded(&[NODE]);
    (1..=3).for_each(|of| is_told(&chain, of));
    let no_ogg = Said::Unwritten("no ogg".into());
    says(&chain, NODE, 1, words("three o'clock")).unwrap();
    says(&chain, NODE, 2, Said::Nothing).unwrap();
    says(&chain, NODE, 3, no_ogg.clone()).unwrap();
    let all = |chain: &MockChain| [1, 2, 3].map(|of| now(chain, of).unwrap());
    leaves(&chain, 0);
    let stand = [words("three o'clock"), Said::Nothing];
    assert_eq!(all(&chain), [stand[0].clone(), stand[1].clone(), Said::Off]);
    place(&chain, &NODE);
    assert_eq!(all(&chain), [stand[0].clone(), stand[1].clone(), no_ogg]);
}

#[test]
fn a_computers_kind_is_said_by_its_node_and_kept_while_the_program_is_placed_there() {
    let chain = founded(&[NODE]);
    let hear = chain.submit(Origin::Signed(NODE.to_vec()), PROGRAM, &Op::Hear);
    hear.unwrap();
    let says = |node: [u8; 32]| {
        let system = "Darwin arm64".into();
        let signed = Origin::Signed(node.to_vec());
        chain.submit(signed, PROGRAM, &Op::Computer { system })
    };
    let kept = |node: [u8; 32]| {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        COMPUTERS.get(&ctx, &node.to_vec()).unwrap()
    };
    says(NODE).unwrap();
    assert_eq!(kept(NODE).as_deref(), Some("Darwin arm64"));
    assert_eq!(says(SPARE).unwrap_err().code, code::UNAUTHORIZED);
    leaves(&chain, 0);
    assert_eq!(kept(NODE), None);
}

#[test]
fn a_sound_of_no_blobs_is_refused_and_nobody_is_told_but_a_program() {
    let chain = founded(&[NODE]);
    let write = |sound, tell| {
        let signed = Origin::Signed(OWNER_KEY.to_vec());
        chain.submit(signed, PROGRAM, &Op::Write { sound, tell })
    };
    assert_eq!(
        write(Vec::new(), None).unwrap_err().code,
        code::INVALID_INPUT
    );
    assert!(write(sound(1), Some(vec![0])).is_err());
    let said: Open<Said> = abi::decode(&write(sound(1), None).unwrap()).unwrap();
    assert_eq!(said.read(), Some(Said::Writing));
}

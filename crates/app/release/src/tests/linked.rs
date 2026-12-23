//! release beside the real crosspond, programs and scheduler on a `MockChain`: a release another
//! network tells is fetched, Set and read back as each of them has it.
use ::program::{ExecCtx, MockChain, NetworkId, Origin, Program, QueryCtx};
use crosspond::Crosspond;
use crosspond_contract::{CertificateKind, Relay};
use identity_contract::mock::Profiles as _;
use programs::{Change, Entry, Genesis, Holder, NOTICE, Programs};
use protocol::{Delivered, Envelope};

use super::*;

const HERE_NETWORK: NetworkId = [0x11; 32];
const THERE_NETWORK: NetworkId = [0x22; 32];
const OPENED: u64 = 1;
const THEIR_RELEASE: AccountNumber = abi::FOREIGN | 7;
const HALO: &[u8] = &[0x0f; 32];
const RING_KEY: &[u8] = b"ring-key";

struct Notices;

impl Program for Notices {
    const NAME: &'static str = ATTRIBUTION;
    type Op = notifications_contract::Op;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, _: notifications_contract::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Holdings;

impl Program for Holdings {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(_: &QueryCtx, _: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        Ok(blob::contract::Reply::Held(Some(blob::contract::Holding {
            bundle: 1,
            len: LEN,
            kind: programs::CODE_KIND.to_owned(),
            since: 1,
        })))
    }
}

fn chain_roles() -> Roles {
    roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(
            <release_protocol::Release as Protocol>::ROLE.to_owned(),
            PROGRAM.into(),
        )])
        .collect()
}

fn code(chain: &MockChain, build: u8) -> Code {
    let interface = ::program::schema::interface::<Release>();
    let mut body = module_declaring(&interface, Some(Vec::new()), None);
    custom(&mut body, "build", &[build]);
    let len = body.len() as u64;
    let blob = chain.put_blob(programs::CODE_KIND, body).unwrap();
    Code { blob, len }
}

fn vote<O: borsh::BorshSerialize>(chain: &MockChain, program: &str, op: &O) -> Vec<u8> {
    let validators = MockHost::role(abi::role::VALIDATORS);
    chain
        .submit(Origin::Program(validators), program, op)
        .unwrap()
}

fn founded() -> MockChain {
    let roles = chain_roles();
    let mut chain = MockChain::founded(roles.clone());
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Crosspond>(CROSSPOND);
    chain.seat::<Programs>("programs");
    chain.seat::<Holdings>("blobs");
    chain.seat::<crosspond_rig::halo::Halo>("halo");
    chain.seat::<Notices>(ATTRIBUTION);
    chain.seat::<Release>(PROGRAM);
    chain.register(CROSSPOND, 901);
    chain.hold(RING_KEY.to_vec(), RING);
    for (number, name, kind) in [
        (OWN, "release", Kind::System(PROGRAM.into())),
        (RING, "ring", Kind::User),
        (
            THEIR_RELEASE,
            "their release",
            Kind::Foreign {
                link: OPENED,
                account: THEIRS,
            },
        ),
    ] {
        chain.profile(Profile {
            number,
            name: name.into(),
            kind,
        });
    }
    let runs = |program: &str, code: BlobId| Entry {
        program: program.into(),
        code,
        params: vec![7],
    };
    let seats: std::collections::BTreeSet<String> =
        roles.iter().map(|(_, program)| program.clone()).collect();
    let genesis = Genesis {
        programs: seats
            .iter()
            .map(|program| runs(program, LIVE))
            .chain([runs(CHAT, code(&chain, 0).blob)])
            .collect(),
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles,
        founder: None,
        params: Vec::new(),
    };
    chain.init("programs", &genesis).unwrap();
    chain.init(CROSSPOND, &HERE_NETWORK).unwrap();
    let open = crosspond_contract::Op::Open {
        network: THERE_NETWORK,
        name: "there".into(),
        epoch_length: 4,
        epoch: 0,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: vec![vec![1; 32]],
        peer: Some(9),
    };
    let opened = vote(&chain, CROSSPOND, &open);
    assert_eq!(abi::decode::<u64>(&opened).unwrap(), OPENED);
    crosspond_rig::halo::place(&chain, HALO);
    let halos = crosspond_contract::Op::Halos {
        halos: vec![Relay {
            key: HALO.to_vec(),
            at: String::new(),
        }],
    };
    vote(&chain, CROSSPOND, &halos);
    let role = <release_protocol::Release as Protocol>::ROLE.to_owned();
    let heard = store::Map::<(u64, String), ()>::new("heard/").key(&(OPENED, role));
    let versions = (1u64, release_protocol::Release::VERSIONS.to_vec());
    let rows = chain.host(CROSSPOND);
    rows.borrow_mut()
        .state
        .insert(heard, abi::encode(&versions));
    let ours = programs::Op::Own {
        program: CHAT.into(),
        holder: Holder::Account(OWN),
    };
    vote(&chain, "programs", &ours);
    let follow = Op::Follow {
        link: OPENED,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    vote(&chain, PROGRAM, &follow);
    chain
}

fn told_release(chain: &MockChain, n: u64, code: &Code) -> Result<Vec<u8>, Error> {
    let chat = What::Program {
        name: CHAT.into(),
        code: code.clone(),
        params: Params::Kept,
    };
    told(chain, n, chat)
}

fn told_core(chain: &MockChain, n: u64) -> Result<Vec<u8>, Error> {
    let platform = |name: &str, build| release_protocol::Platform {
        name: name.into(),
        node: code(chain, build),
        halo: code(chain, build + 1),
    };
    let core = What::Core {
        protocol: 1,
        platforms: vec![platform("linux-x86_64", 1), platform("macos-aarch64", 3)],
    };
    told(chain, n, core)
}

fn told(chain: &MockChain, n: u64, what: What) -> Result<Vec<u8>, Error> {
    let released = Released {
        n,
        ..released(STABLE, what)
    };
    let envelope = Envelope {
        version: version(),
        op: abi::encode(&release_protocol::Op::Released(released)),
    };
    let delivered = Delivered {
        via: Some(release_protocol::Release::ROLE.to_owned()),
        op: abi::encode(&envelope),
    };
    chain.submit_acting(CROSSPOND, THEIR_RELEASE, PROGRAM, &delivered)
}

fn stands(chain: &MockChain, n: u64) -> State {
    match chain.query(PROGRAM, &Query::Arrival { n }).unwrap() {
        Reply::Arrival(Some(arrival)) => arrival.state,
        other => panic!("{other:?}"),
    }
}

fn by_halo(chain: &MockChain, op: &crosspond_contract::Op) {
    chain
        .submit(Origin::Signed(HALO.to_vec()), CROSSPOND, op)
        .unwrap();
}

fn fetch_fails(chain: &MockChain, request: u64) {
    by_halo(chain, &crosspond_contract::Op::Claim { request });
    let failed = crosspond_contract::Op::Failed {
        request,
        why: "the other end does not serve it".into(),
    };
    by_halo(chain, &failed);
}

fn fetch_ends(chain: &MockChain, request: u64) {
    by_halo(chain, &crosspond_contract::Op::Claim { request });
    by_halo(chain, &crosspond_contract::Op::Received { request });
}

fn go(chain: &MockChain, arrival: u64) -> Result<Vec<u8>, Error> {
    let ring = Origin::Signed(RING_KEY.to_vec());
    chain.submit(ring, PROGRAM, &Op::Go { arrival })
}

fn chat_runs(chain: &MockChain) -> BlobId {
    let asked = programs::Query::Program(CHAT.into());
    match chain.query("programs", &asked).unwrap() {
        programs::Reply::Program {
            entry: Some(entry), ..
        } => entry.code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_failed_fetch_ends_failed_and_is_asked_again_and_a_newer_release_takes_its_place() {
    let chain = founded();
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_fails(&chain, 1);
    let why = "the other end does not serve it".to_owned();
    assert_eq!(stands(&chain, 1), State::Failed { why });
    go(&chain, 1).unwrap();
    assert_eq!(stands(&chain, 1), State::Requesting);
    fetch_fails(&chain, 2);
    told_release(&chain, 2, &code(&chain, 2)).unwrap();
    assert_eq!(stands(&chain, 1), State::Superseded);
    assert_eq!(stands(&chain, 2), State::Requesting);
}

#[test]
fn a_link_that_closes_ends_the_fetch_over_it_and_the_release_says_so() {
    let chain = founded();
    told_release(&chain, 1, &code(&chain, 1)).unwrap();
    vote(
        &chain,
        CROSSPOND,
        &crosspond_contract::Op::Close { link: OPENED },
    );
    let State::Failed { why } = stands(&chain, 1) else {
        panic!("{:?}", stands(&chain, 1));
    };
    assert!(why.contains("closed"), "{why}");
}

#[test]
fn a_release_of_many_blobs_ends_failed_as_its_link_closes_and_so_does_one_that_failed_halfway() {
    let chain = founded();
    told_core(&chain, 1).unwrap();
    assert_eq!(stands(&chain, 1), State::Requesting);
    fetch_fails(&chain, 2);
    let why = "the other end does not serve it".to_owned();
    assert_eq!(stands(&chain, 1), State::Failed { why });
    go(&chain, 1).unwrap();
    assert_eq!(stands(&chain, 1), State::Requesting);
    vote(
        &chain,
        CROSSPOND,
        &crosspond_contract::Op::Close { link: OPENED },
    );
    let State::Failed { why } = stands(&chain, 1) else {
        panic!("{:?}", stands(&chain, 1));
    };
    assert!(why.contains("closed"), "{why}");
}

#[test]
fn a_release_told_while_the_last_one_waits_to_land_is_set_over_it_and_both_land() {
    let chain = founded();
    let (first, second) = (code(&chain, 1), code(&chain, 2));
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    assert_eq!(stands(&chain, 1), State::Scheduled { at: 1 + NOTICE });
    chain.at(11, 0);
    told_release(&chain, 2, &second).unwrap();
    fetch_ends(&chain, 2);
    assert_eq!(stands(&chain, 2), State::Scheduled { at: 11 + NOTICE });
    chain.at(2 + NOTICE, 0);
    assert_eq!(chat_runs(&chain), first.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
    chain.at(12 + NOTICE, 0);
    assert_eq!(chat_runs(&chain), second.blob);
    assert_eq!(stands(&chain, 2), State::Landed);
}

#[test]
fn a_set_taken_back_before_it_lands_reads_not_landed_and_a_go_sets_it_again() {
    let chain = founded();
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    let cancel = programs::Op::Cancel {
        height: 1 + NOTICE,
        program: CHAT.into(),
    };
    vote(&chain, "programs", &cancel);
    chain.at(2 + NOTICE, 0);
    assert!(matches!(stands(&chain, 1), State::NotLanded { .. }));
    go(&chain, 1).unwrap();
    let at = 2 + 2 * NOTICE;
    assert_eq!(stands(&chain, 1), State::Scheduled { at });
    chain.at(at + 1, 0);
    assert_eq!(chat_runs(&chain), first.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
}

#[test]
fn a_release_ready_under_a_name_release_may_not_set_waits_and_a_go_sets_it_once_it_may() {
    let chain = founded();
    let to_the_vote = programs::Op::Own {
        program: CHAT.into(),
        holder: Holder::Vote,
    };
    vote(&chain, "programs", &to_the_vote);
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    assert_eq!(stands(&chain, 1), State::ReadyToSet);
    assert_eq!(go(&chain, 1).unwrap_err().code, code::WRONG_STATE);
    let handed = programs::Op::Own {
        program: CHAT.into(),
        holder: Holder::Account(OWN),
    };
    vote(&chain, "programs", &handed);
    go(&chain, 1).unwrap();
    assert_eq!(stands(&chain, 1), State::Scheduled { at: 1 + NOTICE });
}

#[test]
fn a_release_told_again_never_undoes_what_someone_set_since() {
    let chain = founded();
    let set = |build| {
        let entry = Entry {
            program: CHAT.into(),
            code: code(&chain, build).blob,
            params: vec![7],
        };
        programs::Op::ScheduleOverIn {
            blocks: NOTICE,
            change: Change::Set(entry),
            expected: Some(chat_runs(&chain)),
        }
    };
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    chain.at(2 + NOTICE, 0);
    vote(&chain, "programs", &set(3));
    chain.at(3 + 2 * NOTICE, 0);
    told_release(&chain, 2, &first).unwrap();
    assert_eq!(stands(&chain, 1), State::Landed);
    assert_eq!(chat_runs(&chain), code(&chain, 3).blob);
}

fn by_the_vote_alone(chain: &MockChain) {
    let to_the_vote = programs::Op::Own {
        program: CHAT.into(),
        holder: Holder::Vote,
    };
    vote(chain, "programs", &to_the_vote);
}

fn automatic(chain: &MockChain, auto: bool) {
    let settings = Op::Settings {
        link: OPENED,
        channel: STABLE.into(),
        auto,
        ring: Some(RING),
    };
    vote(chain, PROGRAM, &settings);
}

fn may_update(chain: &MockChain) -> Option<bool> {
    let asked = programs::Query::MayUpdate { account: OWN };
    match chain.query("programs", &asked).unwrap() {
        programs::Reply::MayUpdate(may) => may,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_channel_turned_automatic_by_the_vote_sets_every_name_until_it_is_turned_off() {
    let chain = founded();
    by_the_vote_alone(&chain);
    automatic(&chain, true);
    let let_update = programs::Op::LetUpdate {
        account: OWN,
        may: true,
    };
    vote(&chain, "programs", &let_update);
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    assert_eq!(stands(&chain, 1), State::Scheduled { at: 1 + NOTICE });
    chain.at(2 + NOTICE, 0);
    assert_eq!(chat_runs(&chain), first.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
    assert_eq!(may_update(&chain), Some(true));
    automatic(&chain, false);
    assert_eq!(may_update(&chain), None);
    let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let passes_late = chain.submit(validators, "programs", &let_update);
    assert_eq!(passes_late.unwrap_err().code, code::WRONG_STATE);
    assert_eq!(may_update(&chain), None);
    told_release(&chain, 2, &code(&chain, 2)).unwrap();
    fetch_ends(&chain, 2);
    assert_eq!(stands(&chain, 2), State::ReadyToSet);
    chain.at(3 + 2 * NOTICE, 0);
    assert_eq!(chat_runs(&chain), first.blob);
}

#[test]
fn an_update_a_person_sets_with_their_own_right_lands_as_theirs_and_one_taken_back_waits_again() {
    let chain = founded();
    by_the_vote_alone(&chain);
    automatic(&chain, false);
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    assert_eq!(stands(&chain, 1), State::ReadyToSet);
    let update = programs::Op::ScheduleOverIn {
        blocks: NOTICE,
        change: Change::Set(Entry {
            program: CHAT.into(),
            code: first.blob,
            params: vec![7],
        }),
        expected: Some(chat_runs(&chain)),
    };
    let settle = Op::Settle { arrival: 1 };
    let ring = || Origin::Signed(RING_KEY.to_vec());
    vote(&chain, "programs", &update);
    chain.submit(ring(), PROGRAM, &settle).unwrap();
    assert_eq!(stands(&chain, 1), State::Scheduled { at: 1 + NOTICE });
    let cancel = programs::Op::Cancel {
        height: 1 + NOTICE,
        program: CHAT.into(),
    };
    vote(&chain, "programs", &cancel);
    chain.submit(ring(), PROGRAM, &settle).unwrap();
    assert_eq!(stands(&chain, 1), State::ReadyToSet);
    vote(&chain, "programs", &update);
    chain.submit(ring(), PROGRAM, &settle).unwrap();
    chain.at(2 + NOTICE, 0);
    assert_eq!(chat_runs(&chain), first.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
}

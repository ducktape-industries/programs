//! release beside the real crosspond, programs, subscriptions and scheduler on a `MockChain`: a
//! release another network tells is fetched, Set and read back as each of them has it.
use ::program::{ExecCtx, MockChain, NetworkId, Origin, Program, QueryCtx};
use crosspond::Crosspond;
use crosspond::{CertificateKind, Relay};
use identity_role::mock::Profiles as _;
use programs::{Genesis, Holder, NOTICE, Programs, Step};
use protocol::{Delivered, Envelope};

use super::*;
use crate::{Followed, Following, PageRequest, Wanted};

mod switch;

const HERE_NETWORK: NetworkId = [0x11; 32];
const THERE_NETWORK: NetworkId = [0x22; 32];
const OPENED: u64 = 1;
const THEIR_RELEASE: AccountNumber = abi::FOREIGN | 7;
const HALO: &[u8] = &[0x0f; 32];
const RING_KEY: &[u8] = b"ring-key";

struct Notices;

impl Program for Notices {
    const NAME: &'static str = ATTRIBUTION;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Notices: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl notifications_trait::Notifications for Notices {
    fn report(_: &ExecCtx, _: Vec<notifications_trait::Report>) -> Result<(), Error> {
        Ok(())
    }

    notifications_trait::tells_no_one!();
}

/// What the validators were asked since it was last taken, in order.
const ASKED: store::Item<Vec<validators_role::Op>> = store::Item::new("asked");

struct Validators;

impl Program for Validators {
    const NAME: &'static str = "valset";
    type Op = validators_role::Op;
    type Query = validators_role::Query;
    type Reply = validators_role::Reply;

    fn execute(ctx: &ExecCtx, op: validators_role::Op) -> Result<(), Error> {
        let mut asked = ASKED.get(ctx)?.unwrap_or_default();
        asked.push(op);
        ASKED.put(ctx, &asked);
        Ok(())
    }

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        validators_answer(query)
    }
}

fn chain_roles() -> Roles {
    roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(
            <release_protocol::Op as Protocol>::ROLE.to_owned(),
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
    chain.seat::<subscriptions::Subscriptions>(SUBSCRIPTIONS);
    chain.seat::<crosspond_rig::halo::Halo>("halo");
    chain.seat::<Notices>(ATTRIBUTION);
    chain.seat::<Validators>(MockHost::role(abi::role::VALIDATORS));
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
    chain.init(PROGRAM, &()).unwrap();
    let open = crosspond::Op::Open {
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
    let halos = crosspond::Op::Halos {
        halos: vec![Relay {
            key: HALO.to_vec(),
            at: String::new(),
        }],
    };
    vote(&chain, CROSSPOND, &halos);
    vote(&chain, CROSSPOND, &takes_releases_from(THERE_NETWORK));
    let role = <release_protocol::Op as Protocol>::ROLE.to_owned();
    let heard = store::Map::<(u64, String), ()>::new("heard/").key(&(OPENED, role));
    let versions = (1u64, release_protocol::Op::VERSIONS.to_vec());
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
    let rows = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    was_released(&rows, OPENED, STABLE, code(&chain, 0).blob);
    all_is_heard(&chain);
    chain
}

fn all_is_heard(chain: &MockChain) {
    const JUDGED_SET_AND_ANNOUNCED: u64 = 4;
    let now = chain.env(PROGRAM).height;
    chain.at(now + JUDGED_SET_AND_ANNOUNCED, 0);
}

fn judged(chain: &MockChain) -> u64 {
    let judged_at = chain.env(PROGRAM).height + 1;
    all_is_heard(chain);
    judged_at + NOTICE
}

fn lands(chain: &MockChain, at: u64) {
    chain.at(at, 0);
    all_is_heard(chain);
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
    says(chain, &release_protocol::Op::Released(released))
}

fn written(op: &release_protocol::Op) -> Vec<u8> {
    abi::encode(&Envelope {
        version: version(),
        op: abi::encode(op),
    })
}

fn says(chain: &MockChain, op: &release_protocol::Op) -> Result<Vec<u8>, Error> {
    let role = release_protocol::Op::ROLE;
    crosspond_rig::delegated::run(chain, OPENED, role, THEIR_RELEASE, written(op))
}

fn an_account_says(chain: &MockChain, op: &release_protocol::Op) -> Result<Vec<u8>, Error> {
    let claims = Delivered {
        via: Some(release_protocol::Op::ROLE.to_owned()),
        op: written(op),
    };
    chain.submit_acting(CROSSPOND, THEIR_RELEASE, PROGRAM, &claims)
}

#[test]
fn nothing_of_the_protocol_is_taken_from_an_account_of_the_other_network() {
    use release_protocol::{Bundled, Op as Wire};
    let chain = founded();
    let newer = code(&chain, 1);
    let tells = Released {
        n: 1,
        ..released(
            STABLE,
            What::Program {
                name: CHAT.into(),
                code: newer.clone(),
                params: Params::Kept,
            },
        )
    };
    let channel = || STABLE.to_owned();
    let said = [
        Wire::Follow { channel: channel() },
        Wire::Unfollow { channel: channel() },
        Wire::Released(tells.clone()),
        Wire::Origins {
            codes: vec![newer.blob],
        },
        Wire::Bundled(Bundled {
            channel: channel(),
            note: String::new(),
        }),
        Wire::ReleasedWithChecksum {
            released: tells,
            validators: vec![vec![1; 32]],
            checksum: [0; 32],
        },
    ];
    for op in said {
        let refused = an_account_says(&chain, &op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
    }
    let taken = told_release(&chain, 1, &newer).unwrap();
    let taken: Answer = abi::decode(&taken).unwrap();
    assert_eq!(taken, Answer::Arrival(Taken::Announced));
}

fn stands(chain: &MockChain, n: u64) -> State {
    match chain.query(PROGRAM, &Query::Arrival { n }).unwrap() {
        Reply::Arrival(Some(arrival)) => arrival.state,
        other => panic!("{other:?}"),
    }
}

fn by_halo(chain: &MockChain, op: &crosspond::Op) {
    chain
        .submit(Origin::Signed(HALO.to_vec()), CROSSPOND, op)
        .unwrap();
}

fn fetch_fails(chain: &MockChain, request: u64) {
    by_halo(chain, &crosspond::Op::Claim { request });
    let failed = crosspond::Op::Failed {
        request,
        why: "the other end does not serve it".into(),
    };
    by_halo(chain, &failed);
}

fn fetch_ends(chain: &MockChain, request: u64) {
    by_halo(chain, &crosspond::Op::Claim { request });
    by_halo(chain, &crosspond::Op::Received { request });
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
    vote(&chain, CROSSPOND, &crosspond::Op::Close { link: OPENED });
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
    vote(&chain, CROSSPOND, &crosspond::Op::Close { link: OPENED });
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
    let first_lands = judged(&chain);
    assert_eq!(stands(&chain, 1), State::Scheduled { at: first_lands });
    told_release(&chain, 2, &second).unwrap();
    fetch_ends(&chain, 2);
    let second_lands = judged(&chain);
    assert_eq!(stands(&chain, 2), State::Scheduled { at: second_lands });
    chain.at(second_lands - 1, 0);
    assert_eq!(chat_runs(&chain), first.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
    lands(&chain, second_lands);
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
        height: judged(&chain),
        program: CHAT.into(),
    };
    vote(&chain, "programs", &cancel);
    all_is_heard(&chain);
    assert!(matches!(stands(&chain, 1), State::NotLanded { .. }));
    go(&chain, 1).unwrap();
    let at = judged(&chain);
    assert_eq!(stands(&chain, 1), State::Scheduled { at });
    lands(&chain, at);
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
    judged(&chain);
    assert_eq!(stands(&chain, 1), State::ReadyToSet);
    assert_eq!(go(&chain, 1).unwrap_err().code, code::WRONG_STATE);
    let handed = programs::Op::Own {
        program: CHAT.into(),
        holder: Holder::Account(OWN),
    };
    vote(&chain, "programs", &handed);
    go(&chain, 1).unwrap();
    let at = judged(&chain);
    assert_eq!(stands(&chain, 1), State::Scheduled { at });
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
        programs::Op::Schedule {
            blocks: NOTICE,
            changes: vec![Step {
                change: Change::Set(entry),
                expected: Some(chat_runs(&chain)),
                after: Vec::new(),
            }],
        }
    };
    let first = code(&chain, 1);
    told_release(&chain, 1, &first).unwrap();
    fetch_ends(&chain, 1);
    let first_lands = judged(&chain);
    lands(&chain, first_lands);
    vote(&chain, "programs", &set(3));
    let theirs_lands = chain.env(PROGRAM).height + NOTICE;
    lands(&chain, theirs_lands);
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

fn takes_what_was_asked(chain: &MockChain) -> Vec<validators_role::Op> {
    let rows = chain.host("valset").exec(MockHost::env("valset"));
    let asked = ASKED.get(&rows).unwrap();
    ASKED.remove(&rows);
    asked.unwrap_or_default()
}

#[test]
fn the_first_update_of_an_app_nobody_knows_the_order_of_is_asked_for_once_and_a_yes_puts_it_in() {
    let chain = founded();
    by_the_vote_alone(&chain);
    automatic(&chain, false);
    let rows = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let came_with_the_founding = (OPENED, abi::encode(&chat_runs(&chain)));
    crate::state::ORIGINS.put(&rows, &came_with_the_founding, &crate::Origin::Never);
    takes_what_was_asked(&chain);
    let second = code(&chain, 2);
    told_release(&chain, 2, &second).unwrap();
    fetch_ends(&chain, 1);
    judged(&chain);
    assert_eq!(takes_what_was_asked(&chain), []);

    let goes_together = release_protocol::Op::Bundled(release_protocol::Bundled {
        channel: STABLE.into(),
        note: "Rooms open faster.".into(),
    });
    for _ in 0..2 {
        says(&chain, &goes_together).unwrap();
        all_is_heard(&chain);
    }
    let asked = takes_what_was_asked(&chain);
    let [validators_role::Op::Propose { motion, note, .. }] = asked.as_slice() else {
        panic!("one ask: {asked:?}");
    };
    assert!(note.contains("never released what runs here"), "{note}");
    assert!(note.ends_with("Rooms open faster."), "{note}");

    let Motion::Role { role, op } = motion else {
        panic!("the update of one program: {motion:?}");
    };
    assert_eq!(role, abi::role::PROGRAMS);
    let update: programs::Op = abi::decode(op).unwrap();
    let at = chain.env(PROGRAM).height + NOTICE;
    vote(&chain, "programs", &update);
    lands(&chain, at);
    assert_eq!(chat_runs(&chain), second.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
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
    let at = judged(&chain);
    assert_eq!(stands(&chain, 1), State::Scheduled { at });
    lands(&chain, at);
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
    let would_land = judged(&chain);
    assert_eq!(stands(&chain, 2), State::ReadyToSet);
    lands(&chain, would_land);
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
    judged(&chain);
    assert_eq!(stands(&chain, 1), State::ReadyToSet);
    let update = programs::Op::Schedule {
        blocks: NOTICE,
        changes: vec![Step {
            change: Change::Set(Entry {
                program: CHAT.into(),
                code: first.blob,
                params: vec![7],
            }),
            expected: Some(chat_runs(&chain)),
            after: Vec::new(),
        }],
    };
    let sets_it = || {
        let at = chain.env(PROGRAM).height + NOTICE;
        vote(&chain, "programs", &update);
        all_is_heard(&chain);
        assert_eq!(stands(&chain, 1), State::Scheduled { at });
        at
    };
    let cancel = programs::Op::Cancel {
        height: sets_it(),
        program: CHAT.into(),
    };
    vote(&chain, "programs", &cancel);
    all_is_heard(&chain);
    assert_eq!(stands(&chain, 1), State::ReadyToSet);
    lands(&chain, sets_it());
    assert_eq!(chat_runs(&chain), first.blob);
    assert_eq!(stands(&chain, 1), State::Landed);
}

fn releases_owed(chain: &MockChain) -> Vec<u64> {
    let asked = crosspond::Query::Outbound {
        to: OPENED,
        after: 0,
        limit: None,
    };
    let packets = match chain.query(CROSSPOND, &asked).unwrap() {
        crosspond::Reply::Outbound { packets, .. } => packets,
        other => panic!("{other:?}"),
    };
    let release = |packet: crosspond::Packet| {
        let envelope: Envelope = abi::decode(&packet.op).unwrap();
        match abi::decode(&envelope.op).unwrap() {
            release_protocol::Op::Released(released)
            | release_protocol::Op::ReleasedWithChecksum { released, .. } => Some(released.n),
            _ => None,
        }
    };
    packets.into_iter().filter_map(release).collect()
}

fn followers(chain: &MockChain) -> Vec<u64> {
    let asked = Query::Subscribers {
        channel: STABLE.into(),
        page: PageRequest::default(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Subscribers(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_follower_that_never_answers_is_owed_one_release_and_none_once_its_link_closes() {
    let chain = founded();
    follows_us(&chain);
    for build in 1..=3 {
        publishes_build(&chain, build);
    }
    assert_eq!(releases_owed(&chain), [1]);
    assert_eq!(followers(&chain), [OPENED]);
    vote(&chain, CROSSPOND, &crosspond::Op::Close { link: OPENED });
    all_is_heard(&chain);
    assert_eq!((releases_owed(&chain), followers(&chain)), (vec![], vec![]));
}

fn follows_us(chain: &MockChain) {
    let follow = release_protocol::Op::Follow {
        channel: STABLE.into(),
    };
    says(chain, &follow).unwrap();
    all_is_heard(chain);
}

fn publishes_build(chain: &MockChain, build: u8) {
    vote(chain, PROGRAM, &publishes(STABLE, code(chain, build).blob));
    all_is_heard(chain);
}

fn its_follower_takes(chain: &MockChain, n: u64) {
    let answers = Op::Taken {
        channel: STABLE.into(),
        link: OPENED,
        n,
        delivery: Delivery {
            to: OPENED,
            seq: n,
            result: Ok(abi::encode(&Answer::Arrival(Taken::Announced))),
        },
    };
    let crosspond = Origin::Program(CROSSPOND.into());
    chain.submit(crosspond, PROGRAM, &answers).unwrap();
    all_is_heard(chain);
}

fn decides(chain: &MockChain, decision: &crosspond::Op) {
    vote(chain, CROSSPOND, decision);
    all_is_heard(chain);
}

#[test]
fn a_follower_shut_out_is_told_nothing_and_what_it_missed_once_it_is_let_in_again() {
    let chain = founded();
    follows_us(&chain);
    publishes_build(&chain, 1);
    its_follower_takes(&chain, 1);
    decides(&chain, &takes_releases_no_more(THERE_NETWORK));
    publishes_build(&chain, 2);
    assert_eq!(releases_owed(&chain), [1]);
    assert_eq!(followers(&chain), [OPENED]);
    decides(&chain, &takes_releases_from(THERE_NETWORK));
    assert_eq!(releases_owed(&chain), [1, 2]);
}

#[test]
fn a_follower_let_in_again_is_told_once_more_what_it_may_not_have_been_handed_the_bytes_of() {
    let chain = founded();
    follows_us(&chain);
    publishes_build(&chain, 1);
    its_follower_takes(&chain, 1);
    decides(&chain, &takes_releases_no_more(THERE_NETWORK));
    decides(&chain, &takes_releases_from(THERE_NETWORK));
    assert_eq!(releases_owed(&chain), [1, 1]);
}

#[test]
fn a_page_under_way_as_its_follower_is_shut_out_stays_the_only_one_until_it_is_answered() {
    let chain = founded();
    follows_us(&chain);
    publishes_build(&chain, 1);
    decides(&chain, &takes_releases_no_more(THERE_NETWORK));
    decides(&chain, &takes_releases_from(THERE_NETWORK));
    assert_eq!(releases_owed(&chain), [1]);
    its_follower_takes(&chain, 1);
    assert_eq!(releases_owed(&chain), [1, 1]);
}

#[test]
fn a_follower_shut_out_whose_link_closes_is_none_any_more() {
    let chain = founded();
    follows_us(&chain);
    publishes_build(&chain, 1);
    its_follower_takes(&chain, 1);
    decides(&chain, &takes_releases_no_more(THERE_NETWORK));
    decides(&chain, &crosspond::Op::Close { link: OPENED });
    assert!(followers(&chain).is_empty());
}

const FAR_NETWORK: NetworkId = [0x33; 32];

fn wants(network: NetworkId, channel: &str) -> Op {
    Op::FollowNetwork {
        network,
        channel: channel.into(),
        auto: true,
        ring: Some(RING),
    }
}

fn drops(network: NetworkId, channel: &str) -> Op {
    Op::UnfollowNetwork {
        network,
        channel: channel.into(),
    }
}

fn wanted(chain: &MockChain) -> Vec<Wanted> {
    let page = PageRequest::default();
    match chain.query(PROGRAM, &Query::Wanted { page }).unwrap() {
        Reply::Wanted(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn followed_over(chain: &MockChain, link: u64) -> Vec<(String, bool)> {
    let page = PageRequest::default();
    let follows = match chain.query(PROGRAM, &Query::Follows { page }).unwrap() {
        Reply::Follows(page) => page.items,
        other => panic!("{other:?}"),
    };
    let over = follows.into_iter().filter(|follow| follow.link == link);
    over.map(|follow| (follow.channel, follow.auto)).collect()
}

fn followed_of(chain: &MockChain, network: NetworkId) -> Option<Followed> {
    let asks = Query::Followed {
        network,
        channel: STABLE.into(),
    };
    match chain.query(PROGRAM, &asks).unwrap() {
        Reply::Followed(followed) => followed,
        other => panic!("{other:?}"),
    }
}

fn takes_releases_from(network: NetworkId) -> crosspond::Op {
    let decision = crosspond::Decision::Take {
        role: <release_protocol::Op as Protocol>::ROLE.to_owned(),
        welcome: None,
    };
    crosspond::Op::Decide { network, decision }
}

fn takes_releases_no_more(network: NetworkId) -> crosspond::Op {
    let role = <release_protocol::Op as Protocol>::ROLE.to_owned();
    let decision = crosspond::Decision::StopTaking { role };
    crosspond::Op::Decide { network, decision }
}

fn opens_to_the_far_network(chain: &MockChain, peer: Option<u64>) -> u64 {
    let open = crosspond::Op::Open {
        network: FAR_NETWORK,
        name: "far".into(),
        epoch_length: 4,
        epoch: 0,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: vec![vec![2; 32]],
        peer,
    };
    let opened = vote(chain, CROSSPOND, &open);
    all_is_heard(chain);
    abi::decode(&opened).unwrap()
}

#[test]
fn a_channel_wanted_of_a_network_is_followed_as_a_link_whose_other_end_is_known_comes() {
    let chain = founded();
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    let waits = Wanted {
        network: FAR_NETWORK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    assert_eq!(wanted(&chain), std::slice::from_ref(&waits));
    let unanswered = opens_to_the_far_network(&chain, None);
    assert_eq!(wanted(&chain), [waits]);
    let known = opens_to_the_far_network(&chain, Some(5));
    assert_eq!(wanted(&chain), []);
    assert_eq!(followed_over(&chain, unanswered), []);
    assert_eq!(followed_over(&chain, known), [(STABLE.to_owned(), true)]);
}

#[test]
fn a_network_followed_over_a_link_that_closed_is_no_longer_followed_once_another_link_is_open() {
    let chain = founded();
    vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    let link = opens_to_the_far_network(&chain, Some(5));
    vote(&chain, CROSSPOND, &crosspond::Op::Close { link });
    assert!(followed_of(&chain, FAR_NETWORK).is_some(), "it has stopped");
    opens_to_the_far_network(&chain, None);
    assert_eq!(followed_of(&chain, FAR_NETWORK), None);
}

/// A link opened later, for a channel both networks share say, starts no updates by itself.
#[test]
fn what_was_wanted_of_a_network_is_gone_once_release_is_shut_to_it_by_itself_or_with_everything() {
    let parts = crosspond::Op::Decide {
        network: FAR_NETWORK,
        decision: crosspond::Decision::Part,
    };
    for shuts in [takes_releases_no_more(FAR_NETWORK), parts] {
        let chain = founded();
        vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
        vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
        all_is_heard(&chain);
        assert_eq!(wanted(&chain).len(), 1);
        vote(&chain, CROSSPOND, &shuts);
        all_is_heard(&chain);
        assert_eq!(wanted(&chain), []);
        vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
        let link = opens_to_the_far_network(&chain, Some(5));
        assert_eq!(followed_over(&chain, link), []);
    }
}

#[test]
fn a_network_wanted_again_before_release_hears_that_it_was_shut_out_stays_wanted() {
    let chain = founded();
    vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
    vote(&chain, CROSSPOND, &takes_releases_no_more(FAR_NETWORK));
    vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    all_is_heard(&chain);
    assert_eq!(wanted(&chain).len(), 1);
}

#[test]
fn how_a_network_is_followed_reads_by_its_id_before_there_is_a_link_over_one_and_after_it_closed() {
    let chain = founded();
    vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
    let automatic = |state| Followed {
        auto: true,
        ring: Some(RING),
        state,
    };
    assert_eq!(followed_of(&chain, FAR_NETWORK), None);
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    assert_eq!(followed_of(&chain, FAR_NETWORK), Some(automatic(None)));
    let link = opens_to_the_far_network(&chain, Some(5));
    let over_it = followed_of(&chain, FAR_NETWORK).unwrap();
    assert!(over_it.auto & over_it.state.is_some());
    vote(&chain, CROSSPOND, &crosspond::Op::Close { link });
    let closed = automatic(Some(Following::LinkClosed));
    assert_eq!(followed_of(&chain, FAR_NETWORK), Some(closed));
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    assert_eq!(followed_of(&chain, FAR_NETWORK), Some(automatic(None)));
    vote(&chain, PROGRAM, &drops(FAR_NETWORK, STABLE));
    assert_eq!(followed_of(&chain, FAR_NETWORK), None);
}

#[test]
fn a_channel_of_a_network_linked_already_is_followed_at_once_and_dropped_by_that_network() {
    let chain = founded();
    vote(&chain, PROGRAM, &wants(THERE_NETWORK, BETA));
    assert_eq!(wanted(&chain), []);
    let both = [BETA, STABLE].map(|channel| (channel.to_owned(), true));
    assert_eq!(followed_over(&chain, OPENED), both);
    vote(&chain, PROGRAM, &drops(THERE_NETWORK, STABLE));
    assert_eq!(followed_over(&chain, OPENED), both[..1]);
}

#[test]
fn a_channel_is_followed_only_once_its_network_may_send_releases_here_and_whoever_asks_hears_so() {
    let chain = founded();
    let link = opens_to_the_far_network(&chain, Some(5));
    let by_hand = Op::Follow {
        link,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    let opens = "the role crosspond/release is shut here to";
    let the_vote = || Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let a_person = || Origin::Signed(RING_KEY.to_vec());
    for op in [&by_hand, &wants(FAR_NETWORK, STABLE)] {
        for sender in [the_vote(), a_person()] {
            let refused = chain.submit(sender, PROGRAM, op).unwrap_err();
            assert_eq!(refused.code, code::WRONG_STATE);
            assert!(refused.message.contains(opens), "{}", refused.message);
        }
    }
    assert_eq!(followed_over(&chain, link), []);
    vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
    vote(&chain, PROGRAM, &by_hand);
    assert_eq!(followed_over(&chain, link), [(STABLE.to_owned(), false)]);
    let unanswered = Op::Follow {
        link: opens_to_the_far_network(&chain, None),
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    let refused = chain.submit(a_person(), PROGRAM, &unanswered).unwrap_err();
    assert!(refused.message.contains("has yet to link back"));
    assert!(!refused.message.contains(opens));
}

#[test]
fn a_network_linked_twice_is_followed_over_the_link_followed_already_and_dropped_on_every_one() {
    let chain = founded();
    vote(&chain, CROSSPOND, &takes_releases_from(FAR_NETWORK));
    let links = [5, 6].map(|peer| opens_to_the_far_network(&chain, Some(peer)));
    let [first, second] = links;
    let by_hand = |link| Op::Follow {
        link,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    vote(&chain, PROGRAM, &by_hand(second));
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    assert_eq!(followed_over(&chain, first), []);
    assert_eq!(followed_over(&chain, second), [(STABLE.to_owned(), true)]);
    vote(&chain, PROGRAM, &by_hand(first));
    let close = crosspond::Op::Close { link: second };
    vote(&chain, CROSSPOND, &close);
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    assert_eq!(followed_over(&chain, first), [(STABLE.to_owned(), true)]);
    vote(&chain, PROGRAM, &drops(FAR_NETWORK, STABLE));
    for link in links {
        assert_eq!(followed_over(&chain, link), []);
    }
}

#[test]
fn a_wanted_automatic_channel_is_let_update_before_there_is_a_link_and_no_more_once_dropped() {
    let chain = founded();
    vote(&chain, PROGRAM, &drops(THERE_NETWORK, STABLE));
    let lets_it = programs::Op::LetUpdate {
        account: OWN,
        may: true,
    };
    let validators = || Origin::Program(MockHost::role(abi::role::VALIDATORS));
    assert!(chain.submit(validators(), "programs", &lets_it).is_err());
    let by_no_vote = Origin::Signed(RING_KEY.to_vec());
    let refused = chain.submit(by_no_vote, PROGRAM, &wants(FAR_NETWORK, STABLE));
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    vote(&chain, PROGRAM, &wants(FAR_NETWORK, STABLE));
    vote(&chain, "programs", &lets_it);
    vote(&chain, PROGRAM, &drops(FAR_NETWORK, STABLE));
    assert_eq!(wanted(&chain), []);
    let link = opens_to_the_far_network(&chain, Some(5));
    assert_eq!(followed_over(&chain, link), []);
    assert!(chain.submit(validators(), "programs", &lets_it).is_err());
}

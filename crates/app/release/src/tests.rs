//! release over a `MockHost` whose programs, crosspond, blobs and identity roles answer as scripted:
//! publishing, the follow handshake, and an arrived release from Announced to its end, its code
//! judged against the live code's interface.
use ::program::requires;
use std::cell::{Cell, RefCell};

use ::program::section::{CUSTOM, MODULE};
use ::program::{AccountNumber, Emitted, Env, Error, MessageId, MockHost, Outcome, Program, code};
use abi::Roles;
use crosspond_contract::{Carried, Carrying, Delivery, Link};
use identity_contract::mock::HostIdentity;
use identity_contract::{Kind, Profile};
use notifications_contract::{Object, Strength, Words};
use protocol::{Peer, Protocol};
use release_protocol::{Answer, Arrival as Taken, ReleasePeer};

use ::program::schema::Callee;

use crate::{
    Arrival, BlobId, Code, Following, Op, PROGRAM, Params, Query, Release, Released, Reply, State,
    Took, What,
};

mod chain;
mod linked;

const HOLDER: AccountNumber = 21;
const RING: AccountNumber = 15;
const STRANGER: AccountNumber = 99;
const OWN: AccountNumber = 900;
const THEIRS: AccountNumber = 40;
const HERE: AccountNumber = abi::FOREIGN | 4;
const LINK: u64 = 3;
const OLDER_LINK: u64 = 4;
const STABLE: &str = "stable";
const BETA: &str = "beta";
const CHAT: &str = "ducktape-industries/chat";
const BOARD: &str = "ducktape-industries/board";
const LIVE: BlobId = BlobId::Sha256([9; 32]);
const NEW: BlobId = BlobId::Sha256([7; 32]);
const OTHER: BlobId = BlobId::Sha256([6; 32]);
const BREAKS: BlobId = BlobId::Sha256([5; 32]);
const CALLS_GONE: BlobId = BlobId::Sha256([4; 32]);
const CALLS_NEWER_CHAT: BlobId = BlobId::Sha256([3; 32]);
const UNCALLED: BlobId = BlobId::Sha256([2; 32]);
const NEEDS_GONE: BlobId = BlobId::Sha256([13; 32]);
const DOES_WITHOUT_GONE: BlobId = BlobId::Sha256([14; 32]);
const GONE: &str = "ducktape-industries/gone";
const BOARD_ROLE: &str = "board";
const PUBLISHED: BlobId = BlobId::Sha256([10; 32]);
const CALLS_NEWER_BOARD_ROLE: BlobId = BlobId::Sha256([1; 32]);
const WEB_APP: BlobId = BlobId::Sha256([11; 32]);
const SERVED: BlobId = BlobId::Sha256([12; 32]);

const RELINKED: u64 = 6;

thread_local! {
    static LIVE_CODE: Cell<BlobId> = const { Cell::new(LIVE) };
    static WAITING: Cell<Option<(u64, BlobId)>> = const { Cell::new(None) };
    static CLOSED_LINKS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}
const LEN: u64 = 5;
const CROSSPOND: &str = "crosspond";
const ATTRIBUTION: &str = "ducktape-industries/attribution";

fn roles() -> Roles {
    MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (abi::role::CROSSPOND.to_owned(), CROSSPOND.into()),
            (notifications_contract::ROLE.to_owned(), ATTRIBUTION.into()),
            (BOARD_ROLE.to_owned(), BOARD.into()),
        ])
        .collect()
}

fn base() -> Env {
    Env {
        roles: roles(),
        ..MockHost::env(PROGRAM)
    }
}

fn signed(account: AccountNumber) -> Env {
    base().signed(vec![account as u8; 32], Some(account))
}

fn from_crosspond() -> Env {
    base().from_program(CROSSPOND, None)
}

fn decoded<T: borsh::BorshDeserialize>(request: &[u8]) -> Result<T, Error> {
    abi::decode(request).map_err(::program::kernel::error_from)
}

fn chat_code(at_height: u64) -> BlobId {
    match WAITING.get() {
        Some((lands, code)) if at_height >= lands => code,
        _ => LIVE_CODE.get(),
    }
}

fn programs_role(env: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use programs::{Entry, Holder, Query, Reply};
    let reply = match decoded::<Query>(request)? {
        Query::Owner(name) => {
            let holder = match name.as_str() {
                CHAT => Holder::Accounts(vec![HOLDER, OWN]),
                _ => Holder::Account(HOLDER),
            };
            Reply::Owner {
                height: env.height,
                holder: Some(holder),
            }
        }
        Query::Program(name) => {
            let runs = name == CHAT || name == BOARD;
            Reply::Program {
                height: env.height,
                entry: runs.then(|| Entry {
                    program: name,
                    code: LIVE_CODE.get(),
                    params: vec![7],
                }),
            }
        }
        Query::ProgramsAt { at_height } => {
            let runs = |program: &str, code| Entry {
                program: program.into(),
                code,
                params: vec![7],
            };
            let chat = runs(CHAT, chat_code(at_height));
            Reply::Programs(vec![chat, runs(BOARD, LIVE_CODE.get())])
        }
        Query::ViewsAt { .. } => Reply::Views(Vec::new()),
        Query::Renames(_) => Reply::Renames(Vec::new()),
        other => return Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    };
    Ok(abi::encode(&reply))
}

fn crosspond_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use crosspond_contract::{Query, Reply};
    match decoded::<Query>(request)? {
        Query::Heard { link, .. } => {
            let versions = release_protocol::Release::VERSIONS;
            let speaks = match link {
                OLDER_LINK => &versions[..1],
                _ => versions,
            };
            Ok(abi::encode(&Reply::Spoken(Some(speaks.to_vec()))))
        }
        Query::Link { link } => Ok(abi::encode(&Reply::Link(Some(Link {
            network: [2; 32],
            peer: Some(link),
            name: format!("upstream-{link}"),
            epoch_length: 4,
            trusted: 0,
            header: None,
            next_in: 1,
            next_out: 1,
            refused: None,
            closed: CLOSED_LINKS.with_borrow(|closed| closed.contains(&link)),
            validators: Vec::new(),
        })))),
        other => Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    }
}

fn blobs_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use blob::contract::{Holding, Query, Reply};
    match decoded::<Query>(request)? {
        Query::Held { .. } => Ok(abi::encode(&Reply::Held(Some(Holding {
            bundle: 1,
            len: LEN,
            kind: programs::CODE_KIND.to_owned(),
            since: 1,
        })))),
        other => Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    }
}

fn validators_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use valset_contract::web::Web;
    use valset_contract::{Query, Reply};
    match decoded::<Query>(request)? {
        Query::Web => Ok(abi::encode(&Reply::Web(Some(Web {
            archive: SERVED,
            before: None,
        })))),
        other => Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    }
}

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

fn custom(out: &mut Vec<u8>, name: &str, payload: &[u8]) {
    let mut body = leb(name.len());
    body.extend(name.as_bytes());
    body.extend(payload);
    out.push(CUSTOM);
    out.extend(leb(body.len()));
    out.extend(body);
}

fn module_declaring(
    interface: &borsh::schema::BorshSchemaContainer,
    calls: Option<Vec<(Callee, &borsh::schema::BorshSchemaContainer)>>,
    needs: Option<&str>,
) -> Vec<u8> {
    let mut out = MODULE.to_vec();
    custom(
        &mut out,
        ::program::schema::SECTION,
        &borsh::to_vec(interface).unwrap(),
    );
    if let Some(calls) = calls {
        let calls: ::program::schema::Calls = calls
            .into_iter()
            .map(|(callee, schema)| (callee, borsh::to_vec(schema).unwrap()))
            .collect();
        custom(
            &mut out,
            ::program::schema::CALLS_SECTION,
            &abi::encode(&calls),
        );
    }
    if let Some(needed) = needs {
        let stated = requires::Stated {
            programs: vec![needed.to_owned()],
            halo: None,
        };
        custom(&mut out, requires::SECTION, &requires::write(&stated));
    }
    out
}

fn host() -> MockHost {
    let host = MockHost::default();
    scripted(&host);
    host
}

fn scripted(host: &MockHost) {
    host.identity(vec![Profile {
        number: OWN,
        name: "release".to_owned(),
        kind: Kind::System(PROGRAM.into()),
    }]);
    {
        let mut mock = host.borrow_mut();
        mock.siblings
            .insert("programs".into(), Box::new(programs_role));
        mock.siblings
            .insert(CROSSPOND.into(), Box::new(crosspond_role));
        mock.siblings.insert("blobs".into(), Box::new(blobs_role));
        mock.siblings
            .insert("valset".into(), Box::new(validators_role));
        let ours = ::program::schema::interface::<Release>();
        let theirs = ::program::schema::interface::<programs::Programs>();
        let program = |name: &str| Callee::Program(name.into());
        let role = Callee::Role(BOARD_ROLE.into());
        let release = module_declaring(&ours, Some(vec![(role.clone(), &ours)]), None);
        let other = module_declaring(&theirs, Some(Vec::new()), None);
        let gone = vec![(program(GONE), &ours), (Callee::Role("gone".into()), &ours)];
        let calls_gone = module_declaring(&ours, Some(gone.clone()), None);
        let needs_gone = module_declaring(&ours, Some(gone.clone()), Some(GONE));
        let does_without = module_declaring(&ours, Some(gone), Some(CHAT));
        let calls_newer = module_declaring(&ours, Some(vec![(program(CHAT), &theirs)]), None);
        let calls_role = module_declaring(&ours, Some(vec![(role, &theirs)]), None);
        let uncalled = module_declaring(&ours, None, None);
        let bodies = [
            (LIVE, &release),
            (NEW, &release),
            (BREAKS, &other),
            (CALLS_GONE, &calls_gone),
            (NEEDS_GONE, &needs_gone),
            (DOES_WITHOUT_GONE, &does_without),
            (CALLS_NEWER_CHAT, &calls_newer),
            (UNCALLED, &uncalled),
            (CALLS_NEWER_BOARD_ROLE, &calls_role),
        ];
        let published = vec![0; LEN as usize];
        let bodies = bodies.into_iter().chain([(PUBLISHED, &published)]);
        for (blob, body) in bodies {
            let kind = programs::CODE_KIND.to_owned();
            let body = body.clone();
            mock.blobs.insert(blob, abi::Blob { kind, body });
        }
        let archive = abi::Blob {
            kind: valset_contract::web::KIND.to_owned(),
            body: published,
        };
        mock.blobs.insert(WEB_APP, archive);
    }
}

fn run(host: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    host.attempt(|| Release::execute(&host.exec(env), op))
}

fn replied(host: &MockHost, seq: u64, outcome: Outcome) {
    let id = MessageId {
        program: CROSSPOND.into(),
        seq,
    };
    Release::reply(&host.exec(from_crosspond()), &id, &outcome).unwrap();
}

fn took(host: &MockHost, seq: u64) -> u64 {
    let at = base().height + programs::NOTICE;
    let output = abi::encode(&at);
    replied(host, seq, Outcome::Applied { output });
    at
}

fn told_as(arrival: u64) -> Vec<u8> {
    [vec![14], abi::encode(&arrival)].concat()
}

fn ends(
    host: &MockHost,
    arrival: u64,
    height: u64,
    unlanded: Option<programs::Why>,
) -> Result<(), Error> {
    let ended = programs::ChangeEnded {
        height,
        program: CHAT.into(),
        unlanded,
    };
    let programs = base().from_program("programs", None);
    run(host, programs, Op::SetEnded { arrival, ended })
}

fn set_of_a_release(host: &MockHost) -> u64 {
    follow(host, STABLE, true);
    arrive(
        host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    fetched(host);
    let (seq, _) = sent_to(&host.take_emitted(), "programs").remove(0);
    let at = took(host, seq);
    host.take_emitted();
    at
}

fn version() -> protocol::Version {
    *release_protocol::Release::VERSIONS.last().unwrap()
}

fn over(link: u64) -> Peer {
    Peer {
        link,
        ..peer(THEIRS)
    }
}

fn peer(account: AccountNumber) -> Peer {
    Peer {
        link: LINK,
        account,
        here: HERE,
        version: version(),
        via: Some(release_protocol::Release::ROLE.to_owned()),
    }
}

fn plain(account: AccountNumber) -> Peer {
    Peer {
        via: None,
        ..peer(account)
    }
}

fn delivered() -> Env {
    base().from_program(CROSSPOND, Some(HERE))
}

fn chat(blob: BlobId, params: Params) -> What {
    What::Program {
        name: CHAT.into(),
        code: Code { blob, len: LEN },
        params,
    }
}

fn web(blob: BlobId) -> What {
    What::Web {
        code: Code { blob, len: LEN },
    }
}

fn released(channel: &str, what: What) -> Released {
    Released {
        channel: channel.into(),
        n: 1,
        what,
        note: "Chat keeps a draft per thread.".into(),
        source: None,
        tag: None,
    }
}

fn arrive(host: &MockHost, from: &Peer, released: Released) -> Result<Taken, Error> {
    host.attempt(|| <Release as ReleasePeer>::released(&host.exec(delivered()), from, released))
}

fn followed(host: &MockHost, from: &Peer) -> Result<(), Error> {
    host.attempt(|| <Release as ReleasePeer>::follow(&host.exec(delivered()), from, STABLE.into()))
}

fn unfollowed(host: &MockHost, from: &Peer) -> Result<(), Error> {
    host.attempt(|| {
        <Release as ReleasePeer>::unfollow(&host.exec(delivered()), from, STABLE.into())
    })
}

fn subscribers(host: &MockHost) -> Vec<u64> {
    let asked = Query::Subscribers {
        channel: STABLE.into(),
        page: Default::default(),
    };
    match Release::query(&host.query(base()), asked).unwrap() {
        Reply::Subscribers(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn answer(host: &MockHost, channel: &str, answer: Answer) {
    let delivery = Delivery {
        to: LINK,
        seq: 1,
        result: Ok(abi::encode(&answer)),
    };
    let op = Op::Answered {
        link: LINK,
        channel: channel.into(),
        delivery,
    };
    run(host, from_crosspond(), op).unwrap();
}

fn follow(host: &MockHost, channel: &str, auto: bool) {
    let op = Op::Follow {
        link: LINK,
        channel: channel.into(),
        auto,
        ring: Some(RING),
    };
    run(host, signed(HOLDER), op).unwrap();
    answer(host, channel, Answer::Following);
    host.take_emitted();
}

fn arrival(host: &MockHost, n: u64) -> Arrival {
    match Release::query(&host.query(base()), Query::Arrival { n }).unwrap() {
        Reply::Arrival(Some(arrival)) => arrival,
        other => panic!("{other:?}"),
    }
}

fn sent_to(emitted: &[Emitted], target: &str) -> Vec<(u64, Vec<u8>)> {
    emitted
        .iter()
        .enumerate()
        .filter(|(_, emitted)| emitted.message.target == target)
        .map(|(seq, emitted)| (seq as u64, emitted.message.payload.clone()))
        .collect()
}

fn told(payloads: &[(u64, Vec<u8>)]) -> Vec<(AccountNumber, Option<Strength>)> {
    payloads
        .iter()
        .flat_map(|(_, payload)| match decoded(payload).unwrap() {
            notifications_contract::Op::ReportWorded { report, .. } => report.relations,
            other => panic!("{other:?}"),
        })
        .map(|noted| (noted.recipient, noted.strength))
        .collect()
}

fn worded(host: &MockHost, arrival: u64) -> Option<Words> {
    let Query::Words { mut change } = crate::examples::words() else {
        panic!("the example asks a change's words");
    };
    change.0.source.object = Object::new(crate::OBJECT, arrival.to_string()).unwrap();
    crate::rules::words(&host.query(base().root()), &change.0).unwrap()
}

fn publish(host: &MockHost, by: AccountNumber, blob: BlobId) -> Result<(), Error> {
    let op = Op::Publish {
        channel: STABLE.into(),
        what: chat(blob, Params::Kept),
        note: "Chat keeps a draft per thread.".into(),
        source: None,
        tag: None,
    };
    run(host, signed(by), op)
}

fn fetched(host: &MockHost) {
    fetched_as(host, NEW);
}

fn fetched_as(host: &MockHost, blob: BlobId) {
    fetched_at(host, 1, blob)
}

fn fetched_at(host: &MockHost, arrival: u64, blob: BlobId) {
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let (seq, _) = requests
        .iter()
        .find(|(_, payload)| {
            matches!(
                decoded(payload).unwrap(),
                crosspond_contract::Op::Request { .. }
            )
        })
        .cloned()
        .expect("a request for the release's bytes");
    replied(
        host,
        seq,
        Outcome::Applied {
            output: abi::encode(&77u64),
        },
    );
    let carried = Carried {
        request: 77,
        blob,
        state: Carrying::Received,
    };
    run(host, from_crosspond(), Op::Carried { arrival, carried }).unwrap();
}

#[test]
fn a_release_is_published_by_its_names_holder_of_code_held_at_its_length() {
    let host = host();
    let refused = publish(&host, STRANGER, PUBLISHED).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let unheld = publish(&host, HOLDER, BlobId::Sha256([8; 32])).unwrap_err();
    assert_eq!(unheld.code, code::NOT_FOUND);
    publish(&host, HOLDER, PUBLISHED).unwrap();
    assert_eq!(abi::decode::<u64>(&host.take_output()).unwrap(), 1);
    let again = publish(&host, HOLDER, PUBLISHED).unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS);
}

#[test]
fn each_follower_is_offered_a_release_then_told_it() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    host.take_emitted();
    publish(&host, HOLDER, PUBLISHED).unwrap();
    let sent: Vec<String> = sent_to(&host.take_emitted(), CROSSPOND)
        .iter()
        .map(|(_, payload)| match decoded(payload).unwrap() {
            crosspond_contract::Op::Offer { blobs, .. } => format!("offer {blobs:?}"),
            crosspond_contract::Op::SendAbout { account, .. } => format!("send for {account}"),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        sent,
        [
            format!("offer {:?}", [(PUBLISHED, LEN)]),
            format!("send for {OWN}")
        ]
    );
}

#[test]
fn only_the_other_networks_release_follows_or_unfollows_here() {
    let host = host();
    let plain_follow = followed(&host, &plain(THEIRS)).unwrap_err();
    assert_eq!(plain_follow.code, code::UNAUTHORIZED);
    assert!(subscribers(&host).is_empty());
    followed(&host, &peer(THEIRS)).unwrap();
    let plain_unfollow = unfollowed(&host, &plain(STRANGER)).unwrap_err();
    assert_eq!(plain_unfollow.code, code::UNAUTHORIZED);
    assert_eq!(subscribers(&host), [LINK]);
    unfollowed(&host, &peer(THEIRS)).unwrap();
    assert!(subscribers(&host).is_empty());
}

#[test]
fn a_release_is_taken_only_through_the_other_networks_release() {
    let host = host();
    let unfollowed = arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    );
    assert_eq!(unfollowed.unwrap_err().code, code::UNAUTHORIZED);
    follow(&host, STABLE, false);
    let follows = Release::query(
        &host.query(base()),
        Query::Follows {
            page: Default::default(),
        },
    );
    match follows.unwrap() {
        Reply::Follows(page) => assert_eq!(page.items[0].state, Following::Following),
        other => panic!("{other:?}"),
    }
    let plain_send = arrive(
        &host,
        &plain(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    );
    assert_eq!(plain_send.unwrap_err().code, code::UNAUTHORIZED);
    let taken = arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    );
    assert_eq!(taken, Ok(Taken::Announced));
    assert_eq!(arrival(&host, 1).state, State::Announced);
    assert_eq!(
        told(&sent_to(&host.take_emitted(), ATTRIBUTION)),
        [(RING, Some(Strength::Alert))]
    );
}

#[test]
fn with_auto_on_a_program_release_is_fetched_and_set_with_the_live_params_kept() {
    let host = host();
    follow(&host, STABLE, true);
    let taken = arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    );
    assert_eq!(taken, Ok(Taken::Announced));
    fetched(&host);
    set_over_live_with_no_review(&host);
}

fn set_over_live_with_no_review(host: &MockHost) {
    let set = sent_to(&host.take_emitted(), "programs");
    let Some((seq, payload)) = set.first().cloned() else {
        panic!("no Set was scheduled: {:?}", arrival(host, 1).state);
    };
    let wanted = programs::Op::ScheduleTold {
        blocks: programs::NOTICE,
        change: programs::Change::Set(programs::Entry {
            program: CHAT.into(),
            code: NEW,
            params: vec![7],
        }),
        expected: Some(LIVE),
        told: told_as(1),
    };
    assert_eq!(payload, abi::encode(&wanted));
    let at = took(host, seq);
    assert_eq!(arrival(host, 1).state, State::Scheduled { at });
    assert_eq!(
        told(&sent_to(&host.take_emitted(), ATTRIBUTION)),
        [(RING, Some(Strength::Present))]
    );
}

#[test]
#[ignore = "tools/guide-check.py packs the two codes LIVE_CODE and RELEASED_CODE name"]
fn an_update_packed_outside_this_repository_is_set_with_no_review() {
    let host = host();
    for (blob, named) in [(LIVE, "LIVE_CODE"), (NEW, "RELEASED_CODE")] {
        let packed = std::env::var_os(named).expect(named);
        let body = std::fs::read(packed).expect(named);
        let kind = programs::CODE_KIND.to_owned();
        host.borrow_mut()
            .blobs
            .insert(blob, abi::Blob { kind, body });
    }
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    fetched(&host);
    set_over_live_with_no_review(&host);
}

#[test]
fn with_auto_on_a_name_whose_holder_does_not_list_release_waits_for_the_ring_account() {
    let host = host();
    follow(&host, STABLE, true);
    let board = What::Program {
        name: BOARD.into(),
        code: Code {
            blob: NEW,
            len: LEN,
        },
        params: Params::Kept,
    };
    arrive(&host, &peer(THEIRS), released(STABLE, board)).unwrap();
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::ReadyToSet);
    assert!(sent_to(&host.take_emitted(), "programs").is_empty());
}

#[test]
fn an_arrival_whose_set_is_in_flight_is_ended_by_programs_answer_not_superseded() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    fetched(&host);
    let (seq, _) = sent_to(&host.take_emitted(), "programs")
        .first()
        .cloned()
        .expect("a scheduled Set");
    let manual = Op::Settings {
        link: LINK,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    run(&host, signed(HOLDER), manual).unwrap();
    let newer = arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(OTHER, Params::Kept)),
    );
    assert_eq!(newer, Ok(Taken::Announced));
    assert_eq!(arrival(&host, 1).state, State::Held);
    let at = took(&host, seq);
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });
    assert_eq!(arrival(&host, 2).state, State::Announced);
}

#[test]
fn code_whose_publisher_changed_params_waits_for_the_ring_account() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Changed)),
    )
    .unwrap();
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::ReadyToSet);
    assert!(sent_to(&host.take_emitted(), "programs").is_empty());
}

#[test]
fn what_this_network_does_not_run_or_already_runs_is_not_taken() {
    let host = host();
    follow(&host, STABLE, true);
    let elsewhere = What::Program {
        name: "ducktape-industries/town".into(),
        code: Code {
            blob: NEW,
            len: LEN,
        },
        params: Params::Kept,
    };
    let not_running = arrive(&host, &peer(THEIRS), released(STABLE, elsewhere));
    assert_eq!(not_running, Ok(Taken::NotRunning));
    let live = arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(LIVE, Params::Kept)),
    );
    assert_eq!(live, Ok(Taken::AlreadyHave));
    let served = arrive(&host, &peer(THEIRS), released(STABLE, web(SERVED)));
    assert_eq!(served, Ok(Taken::AlreadyHave));
    let arrived = Release::query(&host.query(base()), Query::Arrival { n: 1 }).unwrap();
    assert_eq!(arrived, Reply::Arrival(None));
}

#[test]
fn a_program_takes_its_releases_from_one_followed_channel() {
    let host = host();
    follow(&host, STABLE, false);
    follow(&host, BETA, false);
    let first = arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    );
    assert_eq!(first, Ok(Taken::Announced));
    let second = arrive(
        &host,
        &peer(THEIRS),
        released(BETA, chat(OTHER, Params::Kept)),
    );
    assert_eq!(second, Ok(Taken::NotSource));
}

#[test]
fn the_ring_account_says_go_for_an_announced_release() {
    let host = host();
    follow(&host, STABLE, false);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    host.take_emitted();
    let refused = run(&host, signed(STRANGER), Op::Go { arrival: 1 }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Requesting);
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::Held);
    let set = sent_to(&host.take_emitted(), "programs");
    let (_, payload) = set.first().cloned().expect("a scheduled Set");
    let wanted = programs::Op::ScheduleTold {
        blocks: programs::NOTICE,
        change: programs::Change::Set(programs::Entry {
            program: CHAT.into(),
            code: NEW,
            params: vec![7],
        }),
        expected: Some(LIVE),
        told: told_as(1),
    };
    assert_eq!(payload, abi::encode(&wanted));
}

#[test]
fn a_release_whose_interface_breaks_the_live_codes_is_rung_for_review_and_not_set() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(BREAKS, Params::Kept)),
    )
    .unwrap();
    fetched_as(&host, BREAKS);
    let State::Review { why, over } = arrival(&host, 1).state else {
        panic!("{:?}", arrival(&host, 1).state);
    };
    assert!(why.contains("! "), "{why}");
    assert_eq!(over, LIVE);
    let emitted = host.take_emitted();
    assert!(sent_to(&emitted, "programs").is_empty());
    let rung = told(&sent_to(&emitted, ATTRIBUTION));
    assert_eq!(rung.last(), Some(&(RING, Some(Strength::Alert))));
    let words = worded(&host, 1).unwrap();
    assert!(words.body.contains(&why), "{}", words.body);
}

#[test]
fn a_releases_notice_says_what_waits_and_is_filed_nowhere_since_release_shows_no_page() {
    let host = host();
    follow(&host, STABLE, false);
    let offered = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), offered).unwrap();
    let words = worded(&host, 1).unwrap();
    assert_eq!(words.title, format!("A new release of {CHAT}"));
    assert_eq!(words.body, "It waits for your go in Apps");
    let sent = sent_to(&host.take_emitted(), ATTRIBUTION);
    let notifications_contract::Op::ReportWorded { report, .. } = decoded(&sent[0].1).unwrap()
    else {
        panic!("a release is told in words");
    };
    assert_eq!(
        String::from_utf8_lossy(&report.relations[0].detail),
        format!("{}. {}", words.title, words.body)
    );
    assert_eq!((words.link, words.filed, words.leave), (None, None, None));
    assert_eq!(worded(&host, 2), None);
}

#[test]
fn the_ring_accounts_go_sets_a_release_held_for_review_over_the_code_it_was_held_against() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(BREAKS, Params::Kept)),
    )
    .unwrap();
    fetched_as(&host, BREAKS);
    host.take_emitted();
    let refused = run(&host, signed(STRANGER), Op::Go { arrival: 1 }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    LIVE_CODE.set(OTHER);
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    let set = sent_to(&host.take_emitted(), "programs");
    let (seq, payload) = set.first().cloned().expect("a scheduled Set");
    let wanted = programs::Op::ScheduleTold {
        blocks: programs::NOTICE,
        change: programs::Change::Set(programs::Entry {
            program: CHAT.into(),
            code: BREAKS,
            params: vec![7],
        }),
        expected: Some(LIVE),
        told: told_as(1),
    };
    assert_eq!(payload, abi::encode(&wanted));
    let at = took(&host, seq);
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });
}

#[test]
fn a_set_that_did_not_land_is_told_with_why_and_a_go_sets_it_again() {
    let host = host();
    let at = set_of_a_release(&host);
    let ended = programs::ChangeEnded {
        height: at,
        program: CHAT.into(),
        unlanded: None,
    };
    let forged = Op::SetEnded { arrival: 1, ended };
    let refused = run(&host, signed(HOLDER), forged).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    ends(&host, 1, at + 1, None).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });

    let refusal = abi::Refusal::new("trap", "its init trapped");
    ends(&host, 1, at, Some(programs::Why::Refused(refusal))).unwrap();
    let why = "its init trapped".to_owned();
    assert_eq!(arrival(&host, 1).state, State::NotLanded { why });
    let alerted = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert_eq!(alerted, [(RING, Some(Strength::Alert))]);

    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Held);
    let (seq, _) = sent_to(&host.take_emitted(), "programs").remove(0);
    let at = took(&host, seq);
    ends(&host, 1, at, None).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Landed);
}

#[test]
fn a_release_that_did_not_land_ends_superseded_once_a_newer_one_arrived() {
    let host = host();
    let at = set_of_a_release(&host);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(OTHER, Params::Kept)),
    )
    .unwrap();
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });
    let refusal = abi::Refusal::new("trap", "its init trapped");
    ends(&host, 1, at, Some(programs::Why::Refused(refusal))).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Superseded);
}

#[test]
fn only_a_run_release_booked_reads_whether_a_set_from_before_landed() {
    let host = host();
    let at = set_of_a_release(&host);
    WAITING.set(Some((at, NEW)));
    let lands = |env: Env| Env { height: at, ..env };
    let settle = Op::Settle { arrival: 1 };
    let refused = run(&host, lands(signed(HOLDER)), settle.clone()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });
    let own = base().from_program(PROGRAM, None);
    run(&host, lands(own), settle).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Landed);
}

#[test]
fn latest_answers_each_subjects_newest_arrival() {
    let host = host();
    follow(&host, STABLE, false);
    let board = What::Program {
        name: BOARD.into(),
        code: Code {
            blob: NEW,
            len: LEN,
        },
        params: Params::Kept,
    };
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    arrive(&host, &peer(THEIRS), released(STABLE, board)).unwrap();
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(OTHER, Params::Kept)),
    )
    .unwrap();
    let newest = |asker| {
        let asked = Query::Latest {
            page: Default::default(),
            asker,
        };
        let Reply::Latest(page) = Release::query(&host.query(base()), asked).unwrap() else {
            panic!("not a page of the newest arrivals");
        };
        let newest: Vec<(u64, State, bool, bool)> = page
            .items
            .into_iter()
            .map(|newest| {
                let arrived = newest.arrival;
                (
                    arrived.n,
                    arrived.state,
                    newest.waits_for_go,
                    newest.gives_go,
                )
            })
            .collect();
        newest
    };
    let announced = |gives| {
        vec![
            (2, State::Announced, true, gives),
            (3, State::Announced, true, gives),
        ]
    };
    assert_eq!(newest(Some(RING)), announced(true));
    assert_eq!(newest(Some(HOLDER)), announced(true));
    assert_eq!(newest(Some(STRANGER)), announced(false));
    assert_eq!(newest(None), announced(false));
}

#[test]
fn go_latest_says_go_to_each_waiting_newest_arrival_the_sender_answers() {
    let host = host();
    follow(&host, STABLE, false);
    let board = What::Program {
        name: BOARD.into(),
        code: Code {
            blob: NEW,
            len: LEN,
        },
        params: Params::Kept,
    };
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    arrive(&host, &peer(THEIRS), released(STABLE, board)).unwrap();
    run(&host, signed(RING), Op::Go { arrival: 2 }).unwrap();
    host.take_emitted();
    run(&host, signed(STRANGER), Op::GoLatest { after: None }).unwrap();
    assert_eq!(
        abi::decode::<Option<String>>(&host.take_output()).unwrap(),
        None
    );
    assert_eq!(arrival(&host, 1).state, State::Announced);
    assert!(sent_to(&host.take_emitted(), CROSSPOND).is_empty());
    run(&host, signed(RING), Op::GoLatest { after: None }).unwrap();
    assert_eq!(
        abi::decode::<Option<String>>(&host.take_output()).unwrap(),
        None
    );
    assert_eq!(arrival(&host, 1).state, State::Requesting);
    assert_eq!(arrival(&host, 2).state, State::Requesting);
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::Held);
}

fn board(blob: BlobId) -> What {
    What::Program {
        name: BOARD.into(),
        code: Code { blob, len: LEN },
        params: Params::Kept,
    }
}

#[test]
fn a_fetch_that_failed_ends_its_arrival_without_cancelling_the_request_that_already_ended() {
    let host = host();
    follow(&host, STABLE, true);
    host.take_emitted();
    arrive(&host, &peer(THEIRS), released(STABLE, board(NEW))).unwrap();
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let [(seq, _)] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    let output = abi::encode(&77u64);
    replied(&host, *seq, Outcome::Applied { output });
    assert_eq!(arrival(&host, 1).fetches[0].request, Some(77));
    let why = "the other end holds none of it".to_owned();
    let carried = Carried {
        request: 77,
        blob: NEW,
        state: Carrying::Failed { why: why.clone() },
    };
    let failed = Op::Carried {
        arrival: 1,
        carried,
    };
    run(&host, from_crosspond(), failed).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Failed { why });
    assert_eq!(arrival(&host, 1).fetches[0].request, None);
    assert!(sent_to(&host.take_emitted(), CROSSPOND).is_empty());
}

#[test]
fn a_release_calling_a_program_that_runs_another_interface_here_is_rung_for_review() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, board(CALLS_NEWER_CHAT)),
    )
    .unwrap();
    fetched_as(&host, CALLS_NEWER_CHAT);
    let State::Review { why, over } = arrival(&host, 1).state else {
        panic!("{:?}", arrival(&host, 1).state);
    };
    assert!(why.contains(CHAT), "{why}");
    assert_eq!(over, LIVE);
    let rung = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert_eq!(rung.last(), Some(&(RING, Some(Strength::Alert))));
}

#[test]
fn a_release_calling_what_runs_nowhere_here_or_naming_no_calls_is_held_for_review() {
    let unfilled = "the role gone, which no program fills here";
    for (code, wanted) in [
        (CALLS_GONE, GONE),
        (CALLS_GONE, unfilled),
        (NEEDS_GONE, GONE),
        (NEEDS_GONE, unfilled),
        (UNCALLED, "ducktape.calls"),
    ] {
        let host = host();
        follow(&host, STABLE, true);
        arrive(
            &host,
            &peer(THEIRS),
            released(STABLE, chat(code, Params::Kept)),
        )
        .unwrap();
        fetched_as(&host, code);
        let State::Review { why, .. } = arrival(&host, 1).state else {
            panic!("{:?}", arrival(&host, 1).state);
        };
        assert!(why.contains(wanted), "{why}");
        assert!(sent_to(&host.take_emitted(), "programs").is_empty());
    }
}

#[test]
fn a_release_that_can_do_without_what_runs_nowhere_here_is_set() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(DOES_WITHOUT_GONE, Params::Kept)),
    )
    .unwrap();
    fetched_as(&host, DOES_WITHOUT_GONE);
    assert_eq!(arrival(&host, 1).state, State::Held);
}

#[test]
fn a_caller_is_judged_against_the_callee_code_set_to_land_before_it() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(BREAKS, Params::Kept)),
    )
    .unwrap();
    fetched_at(&host, 1, BREAKS);
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Held);
    host.take_emitted();
    WAITING.set(Some((base().height + programs::NOTICE, BREAKS)));
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, board(CALLS_NEWER_CHAT)),
    )
    .unwrap();
    fetched_at(&host, 2, CALLS_NEWER_CHAT);
    assert_eq!(arrival(&host, 2).state, State::ReadyToSet);
}

#[test]
fn a_callee_named_by_its_role_is_judged_as_the_program_filling_that_role_here() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(CALLS_NEWER_BOARD_ROLE, Params::Kept)),
    )
    .unwrap();
    fetched_as(&host, CALLS_NEWER_BOARD_ROLE);
    let State::Review { why, .. } = arrival(&host, 1).state else {
        panic!("{:?}", arrival(&host, 1).state);
    };
    assert!(why.contains(BOARD), "{why}");
}

fn told_links(host: &MockHost) -> Vec<u64> {
    sent_to(&host.take_emitted(), CROSSPOND)
        .iter()
        .filter_map(|(_, payload)| match decoded(payload).unwrap() {
            crosspond_contract::Op::SendAbout { to, .. } => Some(to),
            _ => None,
        })
        .collect()
}

#[test]
fn a_closed_link_ends_its_own_subscription_and_no_other() {
    let host = host();
    for link in [LINK, RELINKED] {
        followed(&host, &over(link)).unwrap();
    }
    host.take_emitted();
    CLOSED_LINKS.with_borrow_mut(|closed| closed.push(LINK));
    publish(&host, HOLDER, PUBLISHED).unwrap();
    assert_eq!(told_links(&host), [RELINKED]);
    assert_eq!(subscribers(&host), [RELINKED]);
}

fn follows(host: &MockHost) -> Vec<(u64, Following)> {
    let asked = Query::Follows {
        page: Default::default(),
    };
    match Release::query(&host.query(base()), asked).unwrap() {
        Reply::Follows(page) => page
            .items
            .into_iter()
            .map(|follow| (follow.link, follow.state))
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_link_that_replaces_a_closed_one_takes_over_its_sources_and_the_old_follow_ends_here() {
    let host = host();
    follow(&host, STABLE, false);
    let first = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), first).unwrap();
    CLOSED_LINKS.with_borrow_mut(|closed| closed.push(LINK));
    let relinked = Op::Follow {
        link: RELINKED,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    run(&host, signed(HOLDER), relinked).unwrap();
    assert_eq!(
        follows(&host),
        [(LINK, Following::LinkClosed), (RELINKED, Following::Asking)]
    );
    let next = released(STABLE, chat(OTHER, Params::Kept));
    let taken = arrive(&host, &over(RELINKED), next);
    assert_eq!(taken, Ok(Taken::Announced));
    host.take_emitted();
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: STABLE.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    assert!(told_links(&host).is_empty());
    assert_eq!(follows(&host), [(RELINKED, Following::Asking)]);
}

fn answers(host: &MockHost) -> Vec<(u64, u64, Result<Took, String>)> {
    let asked = Query::Answers {
        channel: STABLE.into(),
        page: Default::default(),
    };
    match Release::query(&host.query(base()), asked).unwrap() {
        Reply::Answers(page) => page
            .items
            .into_iter()
            .map(|answered| (answered.link, answered.n, answered.taken))
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_each_follower_made_of_a_release_is_kept_a_refusal_with_its_reason() {
    let host = host();
    for link in [LINK, RELINKED] {
        followed(&host, &over(link)).unwrap();
    }
    host.take_emitted();
    publish(&host, HOLDER, PUBLISHED).unwrap();
    let results = [
        Ok(abi::encode(&Answer::Arrival(Taken::NotSource))),
        Err(abi::Refusal::new(code::NOT_YET, "no room for its bytes")),
    ];
    let sent = sent_to(&host.take_emitted(), CROSSPOND);
    let tolds = sent
        .iter()
        .filter_map(|(_, payload)| match decoded(payload).unwrap() {
            crosspond_contract::Op::SendAbout { to, told, .. } => Some((to, told)),
            _ => None,
        });
    for ((to, told), result) in tolds.zip(results) {
        let delivery = Delivery { to, seq: 1, result };
        let bytes = [
            told.expect("the answer is asked for"),
            abi::encode(&delivery),
        ]
        .concat();
        run(&host, from_crosspond(), abi::decode(&bytes).unwrap()).unwrap();
    }
    assert_eq!(
        answers(&host),
        [
            (LINK, 1, Ok(Took::NotSource)),
            (RELINKED, 1, Err("no room for its bytes".to_owned())),
        ]
    );
}

#[test]
fn moving_a_subject_to_another_channel_asks_that_channel_for_its_newest_again() {
    let host = host();
    follow(&host, STABLE, false);
    follow(&host, BETA, false);
    let first = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), first).unwrap();
    host.take_emitted();
    let source = Op::Source {
        subject: chat(NEW, Params::Kept).subject(),
        link: LINK,
        channel: BETA.into(),
    };
    run(&host, signed(HOLDER), source.clone()).unwrap();
    assert_eq!(told_links(&host), [LINK]);
    answer(&host, BETA, Answer::Following);
    assert_eq!(
        follows(&host),
        [(LINK, Following::Following), (LINK, Following::Following)]
    );
    run(&host, signed(HOLDER), source).unwrap();
    assert!(told_links(&host).is_empty());
}

#[test]
fn a_web_app_is_told_to_each_follower_that_reads_one_and_holds_up_no_other() {
    let host = host();
    let older = Peer {
        link: OLDER_LINK,
        version: release_protocol::Release::VERSIONS[0],
        ..peer(THEIRS)
    };
    followed(&host, &older).unwrap();
    followed(&host, &peer(THEIRS)).unwrap();
    host.take_emitted();
    let publishes = |by, archive| {
        let op = Op::Publish {
            channel: STABLE.into(),
            what: web(archive),
            note: "The composer grows with what is typed.".into(),
            source: None,
            tag: None,
        };
        run(&host, signed(by), op)
    };
    let stranger = publishes(STRANGER, WEB_APP).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let no_archive = publishes(HOLDER, PUBLISHED).unwrap_err();
    assert_eq!(no_archive.code, code::INVALID_INPUT);
    publishes(HOLDER, WEB_APP).unwrap();
    let told_links = |emitted: &[Emitted]| -> Vec<u64> {
        sent_to(emitted, CROSSPOND)
            .iter()
            .map(|(_, payload)| match decoded(payload).unwrap() {
                crosspond_contract::Op::Offer { link, .. } => link,
                crosspond_contract::Op::SendAbout { to, .. } => to,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(told_links(&host.take_emitted()), [LINK, LINK]);
    assert!(matches!(answers(&host)[..], [(OLDER_LINK, 1, Err(_))]));
    publish(&host, HOLDER, PUBLISHED).unwrap();
    assert_eq!(
        told_links(&host.take_emitted()),
        [LINK, LINK, OLDER_LINK, OLDER_LINK]
    );
    followed(&host, &older).unwrap();
    assert_eq!(told_links(&host.take_emitted()), [OLDER_LINK, OLDER_LINK]);
}

#[test]
fn a_web_app_waits_for_the_validators_vote_with_auto_on() {
    let host = host();
    follow(&host, STABLE, true);
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::ReadyToSet);
    let emitted = host.take_emitted();
    assert!(sent_to(&emitted, "programs").is_empty());
    assert_eq!(
        told(&sent_to(&emitted, ATTRIBUTION)),
        [(RING, Some(Strength::Alert))]
    );
}

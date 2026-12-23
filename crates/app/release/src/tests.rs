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
const CHAT_BEFORE: &str = "chat";
const BOARD: &str = "ducktape-industries/board";
const NOTES: &str = "ducktape-industries/notes";
const NOTES_BEFORE: &str = "notes";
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
const UNHEARD_LINK: u64 = 7;

thread_local! {
    static LIVE_CODE: Cell<BlobId> = const { Cell::new(LIVE) };
    static WAITING: Cell<Option<(u64, BlobId)>> = const { Cell::new(None) };
    static WAITS_PAST_ITS_BLOCK: Cell<bool> = const { Cell::new(false) };
    static UNLANDED: RefCell<Option<programs::Unlanded>> = const { RefCell::new(None) };
    static MAY_UPDATE: Cell<bool> = const { Cell::new(false) };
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

fn by_the_vote() -> Env {
    base().from_program(MockHost::role(abi::role::VALIDATORS), None)
}

fn from_crosspond() -> Env {
    base().from_program(CROSSPOND, None)
}

fn decoded<T: borsh::BorshDeserialize>(request: &[u8]) -> Result<T, Error> {
    abi::decode(request).map_err(::program::kernel::error_from)
}

fn chat_code(at_height: u64) -> BlobId {
    let lands = WAITING.get().filter(|_| !WAITS_PAST_ITS_BLOCK.get());
    match lands {
        Some((lands, code)) if at_height >= lands => code,
        _ => LIVE_CODE.get(),
    }
}

fn programs_role(env: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use programs::{Change, Entry, Holder, Pending, Query, Reply};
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
        Query::Program(asked) => {
            let name = match asked.as_str() {
                CHAT_BEFORE => CHAT.to_owned(),
                _ => asked,
            };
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
        Query::ViewsAt { .. } => Reply::Views(vec![programs::View {
            name: NOTES.into(),
            view: LIVE,
        }]),
        Query::Renames(_) => {
            let renames = [(CHAT_BEFORE, CHAT), (NOTES_BEFORE, NOTES)];
            let renames = renames.map(|(from, to)| (from.to_owned(), to.to_owned()));
            Reply::Renames(renames.into())
        }
        Query::MayUpdate { account } => {
            Reply::MayUpdate((account == OWN).then(|| MAY_UPDATE.get()))
        }
        Query::Scheduled { .. } => {
            let chat = WAITING.get().map(|(height, code)| Pending {
                height,
                change: Change::Set(Entry {
                    program: CHAT.into(),
                    code,
                    params: vec![7],
                }),
                by: None,
            });
            Reply::Scheduled(store::PageResponse {
                height: env.height,
                items: chat.into_iter().collect(),
                next: None,
            })
        }
        Query::Unlanded { .. } => Reply::Unlanded(store::PageResponse {
            height: env.height,
            items: UNLANDED.with_borrow(|ended| ended.iter().cloned().collect()),
            next: None,
        }),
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
                UNHEARD_LINK => &[],
                _ => versions,
            };
            Ok(abi::encode(&Reply::Spoken(Some(speaks.to_vec()))))
        }
        Query::Ports => {
            let role = release_protocol::Release::ROLE.to_owned();
            let links = vec![LINK, OLDER_LINK, RELINKED, UNHEARD_LINK];
            Ok(abi::encode(&Reply::Ports([(role, links)].into())))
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
    let sender = match auto {
        true => by_the_vote(),
        false => signed(HOLDER),
    };
    run(host, sender, op).unwrap();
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
    words_of(host, crate::OBJECT, &arrival.to_string())
}

fn waiting_words(host: &MockHost) -> Option<Words> {
    words_of(host, crate::UPDATES, &format!("{LINK}-{STABLE}"))
}

fn words_of(host: &MockHost, kind: &str, id: &str) -> Option<Words> {
    let Query::Words { mut change } = crate::examples::words() else {
        panic!("the example asks a change's words");
    };
    change.0.source.object = Object::new(kind, id).unwrap();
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
    assert_eq!(arrival(&host, 1).state, State::Requesting);
    assert!(told(&sent_to(&host.take_emitted(), ATTRIBUTION)).is_empty());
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
    assert_eq!(arrival(&host, 2).state, State::Requesting);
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
    let emitted = host.take_emitted();
    assert!(sent_to(&emitted, "programs").is_empty());
    assert_eq!(
        told(&sent_to(&emitted, ATTRIBUTION)),
        [(RING, Some(Strength::Alert))]
    );
    assert_eq!(waiting_words(&host), None);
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
fn the_ring_account_says_go_for_a_fetched_release() {
    let host = host();
    follow(&host, STABLE, false);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::ReadyToSet);
    host.take_emitted();
    let refused = run(&host, signed(STRANGER), Op::Go { arrival: 1 }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Held);
    assert_eq!(set_sent(&host), Some(new_code(1, CHAT, NEW)));
}

fn new_code(arrival: u64, program: &str, code: BlobId) -> programs::Op {
    programs::Op::ScheduleTold {
        blocks: programs::NOTICE,
        change: programs::Change::Set(programs::Entry {
            program: program.into(),
            code,
            params: vec![7],
        }),
        expected: Some(LIVE),
        told: told_as(arrival),
    }
}

fn set_sent(host: &MockHost) -> Option<programs::Op> {
    let sent = sent_to(&host.take_emitted(), "programs");
    sent.first().map(|(_, payload)| decoded(payload).unwrap())
}

fn stands(host: &MockHost, n: u64) -> State {
    arrival(host, n).state
}

fn set_here(height: u64, code: BlobId) {
    WAITING.set(Some((height, code)));
}

#[test]
fn with_auto_off_each_release_is_fetched_and_waits_and_one_notice_tells_however_many() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    assert_eq!(waiting_words(&host), None);
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    let emitted = host.take_emitted();
    assert!(sent_to(&emitted, "programs").is_empty());
    assert_eq!(
        told(&sent_to(&emitted, ATTRIBUTION)),
        [(RING, Some(Strength::Alert))]
    );
    let one = waiting_words(&host).unwrap();
    assert_eq!(one.title, "1 app update waits for you");
    assert_eq!(one.body, "Update all in Apps installs it");
    arrive(&host, &peer(THEIRS), released(STABLE, board(NEW))).unwrap();
    fetched_at(&host, 2, NEW);
    assert_eq!(stands(&host, 2), State::ReadyToSet);
    let second = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert!(second.is_empty(), "{second:?}");
    let two = waiting_words(&host).unwrap();
    assert_eq!(two.title, "2 app updates wait for you");
    assert_eq!(two.body, "Update all in Apps installs them");
}

#[test]
fn a_waiting_release_a_person_sets_reads_scheduled_and_landed_and_its_notice_goes() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    host.take_emitted();
    let settle = || run(&host, signed(STRANGER), Op::Settle { arrival: 1 }).unwrap();
    settle();
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    let at = base().height + programs::NOTICE;
    set_here(at, NEW);
    settle();
    assert_eq!(stands(&host, 1), State::Scheduled { at });
    assert_eq!(waiting_words(&host), None);
    host.take_emitted();
    WAITING.set(None);
    settle();
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(
        told(&sent_to(&host.take_emitted(), ATTRIBUTION)),
        [(RING, Some(Strength::Alert))]
    );
    LIVE_CODE.set(NEW);
    settle();
    assert_eq!(stands(&host, 1), State::Landed);
    assert_eq!(waiting_words(&host), None);
    let reports = sent_to(&host.take_emitted(), ATTRIBUTION);
    assert!(told(&reports).is_empty());
    assert_eq!(reports.len(), 2);
}

#[test]
fn what_waits_is_told_no_more_once_its_channel_is_unfollowed() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    host.take_emitted();
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: STABLE.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    let reports = sent_to(&host.take_emitted(), ATTRIBUTION);
    assert_eq!(reports.len(), 1);
    assert!(told(&reports).is_empty());
}

#[test]
fn a_failed_fetch_is_told_with_its_own_reason_until_a_go_fetches_it_again() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let (seq, _) = requests.first().expect("a request for its bytes");
    let refused = Error::new(code::WRONG_STATE, "the link is closed");
    replied(&host, *seq, Outcome::Rejected(refused));
    assert!(matches!(stands(&host, 1), State::Failed { .. }));
    assert_eq!(waiting_words(&host), None);
    let failed = worded(&host, 1).unwrap();
    assert!(failed.body.contains("the link is closed"), "{failed:?}");
    host.take_emitted();
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(stands(&host, 1), State::Requesting);
    assert_eq!(worded(&host, 1), None);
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
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    let words = worded(&host, 1).unwrap();
    assert_eq!(words.title, "A new release of the web app");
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

fn booked(host: &MockHost) -> Vec<(u64, Vec<u8>)> {
    let sent = sent_to(&host.take_emitted(), scheduler::PROGRAM).into_iter();
    let entries = sent.map(|(_, payload)| match decoded(&payload).unwrap() {
        scheduler::Op::Schedule {
            height, payload, ..
        } => (height, payload),
        other => panic!("{other:?}"),
    });
    entries.collect()
}

fn settles(host: &MockHost, env: Env, height: u64) {
    run(host, Env { height, ..env }, Op::Settle { arrival: 1 }).unwrap();
}

fn own_run() -> Env {
    base().from_program(PROGRAM, None)
}

fn a_person_sets_what_waited(host: &MockHost) -> u64 {
    follow(host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(host, &peer(THEIRS), kept).unwrap();
    fetched(host);
    host.take_emitted();
    let at = base().height + programs::NOTICE;
    set_here(at, NEW);
    settles(host, signed(STRANGER), base().height);
    assert_eq!(stands(host, 1), State::Scheduled { at });
    let settle = abi::encode(&Op::Settle { arrival: 1 });
    assert_eq!(booked(host), [(at, settle)]);
    at
}

#[test]
fn a_set_from_before_programs_told_how_one_ends_is_read_by_the_run_booked_for_it() {
    let host = host();
    let at = set_of_a_release(&host);
    set_here(at, NEW);
    settles(&host, own_run(), at);
    assert_eq!(stands(&host, 1), State::Landed);
}

#[test]
fn a_persons_set_that_waits_past_its_block_is_read_each_block_until_it_lands() {
    let host = host();
    let at = a_person_sets_what_waited(&host);
    WAITS_PAST_ITS_BLOCK.set(true);
    settles(&host, own_run(), at);
    assert_eq!(stands(&host, 1), State::Scheduled { at });
    let settle = abi::encode(&Op::Settle { arrival: 1 });
    assert_eq!(booked(&host), [(at + 1, settle)]);
    settles(&host, signed(STRANGER), at + 1);
    assert!(booked(&host).is_empty(), "one run reads on, whoever asks");
    WAITS_PAST_ITS_BLOCK.set(false);
    settles(&host, own_run(), at + 1);
    assert_eq!(stands(&host, 1), State::Landed);
    assert!(booked(&host).is_empty());
}

#[test]
fn a_persons_set_the_kernel_refused_is_told_with_the_reason_programs_kept() {
    let host = host();
    let at = a_person_sets_what_waited(&host);
    WAITING.set(None);
    let asked = |height| programs::Asked { height, time: 0 };
    let refused = programs::Unlanded {
        height: at,
        ended: asked(at),
        program: CHAT.into(),
        change: programs::Change::Set(programs::Entry {
            program: CHAT.into(),
            code: NEW,
            params: vec![7],
        }),
        stays: Some(LIVE),
        by: Some(HOLDER),
        asked: Some(asked(base().height)),
        source: None,
        why: programs::Why::Refused(abi::Refusal::new("trap", "its init trapped")),
    };
    UNLANDED.set(Some(refused));
    settles(&host, own_run(), at);
    let why = "its init trapped".to_owned();
    assert_eq!(stands(&host, 1), State::NotLanded { why });
    let alerted = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert_eq!(alerted, [(RING, Some(Strength::Alert))]);
}

#[test]
fn a_release_held_for_its_callee_is_judged_again_as_that_callees_own_update_lands() {
    let host = host();
    MAY_UPDATE.set(true);
    let at = set_of_a_release(&host);
    let caller = released(STABLE, board(CALLS_NEWER_CHAT));
    arrive(&host, &peer(THEIRS), caller).unwrap();
    fetched_at(&host, 2, CALLS_NEWER_CHAT);
    assert!(matches!(stands(&host, 2), State::Review { .. }));
    host.take_emitted();
    ends(&host, 1, at, None).unwrap();
    let settle = abi::encode(&Op::Settle { arrival: 2 });
    assert_eq!(booked(&host), [(base().height + 1, settle)]);
}

#[test]
fn latest_answers_each_subjects_newest_arrival() {
    let host = host();
    follow(&host, STABLE, false);
    let arrivals = [
        (chat(NEW, Params::Kept), NEW),
        (board(NEW), NEW),
        (chat(BREAKS, Params::Kept), BREAKS),
    ];
    for (n, (what, blob)) in (1..).zip(arrivals) {
        arrive(&host, &peer(THEIRS), released(STABLE, what)).unwrap();
        fetched_at(&host, n, blob);
        host.take_emitted();
    }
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
    let waiting = |gives| {
        vec![
            (2, State::ReadyToSet, false, gives),
            (3, State::ReadyToSet, true, gives),
        ]
    };
    assert_eq!(newest(Some(RING)), waiting(true));
    assert_eq!(newest(Some(HOLDER)), waiting(true));
    assert_eq!(newest(Some(STRANGER)), waiting(false));
    assert_eq!(newest(None), waiting(false));
}

fn chat_before(blob: BlobId) -> What {
    What::Program {
        name: CHAT_BEFORE.into(),
        code: Code { blob, len: LEN },
        params: Params::Kept,
    }
}

fn numbered(n: u64, what: What) -> Released {
    Released {
        n,
        ..released(STABLE, what)
    }
}

fn newest(host: &MockHost) -> Vec<u64> {
    let asked = Query::Latest {
        page: Default::default(),
        asker: None,
    };
    let Reply::Latest(page) = Release::query(&host.query(base()), asked).unwrap() else {
        panic!("not a page of the newest arrivals");
    };
    let newest = page.items.into_iter();
    newest.map(|newest| newest.arrival.n).collect()
}

#[test]
fn a_release_by_the_name_an_app_has_now_ends_the_one_held_by_the_name_it_had() {
    let host = host();
    follow(&host, STABLE, true);
    let older = numbered(1, chat_before(BREAKS));
    arrive(&host, &peer(THEIRS), older).unwrap();
    fetched_at(&host, 1, BREAKS);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    let newer = numbered(2, chat(NEW, Params::Kept));
    assert_eq!(arrive(&host, &peer(THEIRS), newer), Ok(Taken::Announced));
    assert_eq!(stands(&host, 1), State::Superseded);
    assert_eq!(newest(&host), [2]);
    fetched_at(&host, 2, NEW);
    assert_eq!(set_sent(&host), Some(new_code(2, CHAT, NEW)));
    run(&host, base().root(), Op::Settle { arrival: 1 }).unwrap();
    assert_eq!(set_sent(&host), None);
}

#[test]
fn an_older_release_by_the_name_an_app_had_does_not_replace_the_newer_one() {
    let host = host();
    follow(&host, STABLE, false);
    let newer = numbered(2, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), newer).unwrap();
    let older = numbered(1, chat_before(OTHER));
    assert_eq!(arrive(&host, &peer(THEIRS), older), Ok(Taken::AlreadyHave));
    assert_eq!(newest(&host), [1]);
    assert_eq!(arrival(&host, 1).released.n, 2);
}

#[test]
fn an_older_release_is_not_taken_after_the_newer_one_that_runs_already() {
    let host = host();
    follow(&host, STABLE, true);
    let running = numbered(2, chat(LIVE, Params::Kept));
    assert_eq!(
        arrive(&host, &peer(THEIRS), running),
        Ok(Taken::AlreadyHave)
    );
    let older = numbered(1, chat_before(OTHER));
    assert_eq!(arrive(&host, &peer(THEIRS), older), Ok(Taken::AlreadyHave));
    assert!(newest(&host).is_empty());
}

#[test]
fn an_app_takes_its_releases_from_one_channel_whichever_name_they_give_it() {
    let host = host();
    follow(&host, STABLE, false);
    follow(&host, BETA, false);
    let first = released(STABLE, chat_before(NEW));
    arrive(&host, &peer(THEIRS), first).unwrap();
    let by_beta = || released(BETA, chat(OTHER, Params::Kept));
    assert_eq!(
        arrive(&host, &peer(THEIRS), by_beta()),
        Ok(Taken::NotSource)
    );
    let source = Op::Source {
        subject: by_beta().what.subject(),
        link: LINK,
        channel: BETA.into(),
    };
    run(&host, signed(HOLDER), source).unwrap();
    assert_eq!(
        arrive(&host, &peer(THEIRS), by_beta()),
        Ok(Taken::Announced)
    );
    let by_stable = released(STABLE, chat_before(NEW));
    assert_eq!(
        arrive(&host, &peer(THEIRS), by_stable),
        Ok(Taken::NotSource)
    );
}

#[test]
fn a_release_of_the_code_that_runs_ends_the_older_one_that_waited() {
    let host = host();
    follow(&host, STABLE, false);
    let older = numbered(1, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), older).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    LIVE_CODE.set(OTHER);
    let running = numbered(2, chat(OTHER, Params::Kept));
    let taken = arrive(&host, &peer(THEIRS), running);
    assert_eq!(taken, Ok(Taken::AlreadyHave));
    assert_eq!(stands(&host, 1), State::Superseded);
    assert!(newest(&host).is_empty());
}

#[test]
fn a_view_released_by_the_name_it_had_is_set_under_the_name_it_has() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    let view = What::View {
        name: NOTES_BEFORE.into(),
        code: Code {
            blob: NEW,
            len: LEN,
        },
    };
    let taken = arrive(&host, &peer(THEIRS), released(STABLE, view));
    assert_eq!(taken, Ok(Taken::Announced));
    fetched(&host);
    let set = programs::Op::ScheduleTold {
        blocks: programs::NOTICE,
        change: programs::Change::SetView(programs::View {
            name: NOTES.into(),
            view: NEW,
        }),
        expected: Some(LIVE),
        told: told_as(1),
    };
    assert_eq!(set_sent(&host), Some(set));
}

#[test]
fn go_latest_says_go_to_each_waiting_newest_arrival_the_sender_answers() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    host.take_emitted();
    run(&host, signed(STRANGER), Op::GoLatest { after: None }).unwrap();
    assert_eq!(
        abi::decode::<Option<String>>(&host.take_output()).unwrap(),
        None
    );
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(stands(&host, 2), State::Announced);
    assert!(host.take_emitted().is_empty());
    run(&host, signed(RING), Op::GoLatest { after: None }).unwrap();
    assert_eq!(
        abi::decode::<Option<String>>(&host.take_output()).unwrap(),
        None
    );
    assert_eq!(stands(&host, 1), State::Held);
    assert_eq!(stands(&host, 2), State::Requesting);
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

#[test]
fn by_the_votes_right_auto_sets_a_name_whose_holder_does_not_list_release() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    arrive(&host, &peer(THEIRS), released(STABLE, board(NEW))).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::Held);
    assert_eq!(set_sent(&host), Some(new_code(1, BOARD, NEW)));
}

#[test]
fn release_asks_for_the_right_with_the_first_automatic_channel_and_gives_it_back_with_the_last() {
    let host = host();
    let let_update = |may| programs::Op::LetUpdate { account: OWN, may };
    let begins = Op::Follow {
        link: LINK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    run(&host, by_the_vote(), begins).unwrap();
    assert_eq!(set_sent(&host), Some(let_update(true)), "it asks for it");
    follow(&host, BETA, true);
    let by_hand = Op::Settings {
        link: LINK,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    run(&host, signed(HOLDER), by_hand).unwrap();
    assert_eq!(set_sent(&host), None);
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: BETA.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    assert_eq!(set_sent(&host), Some(let_update(false)));
    follow(&host, BETA, false);
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: BETA.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    assert_eq!(set_sent(&host), None);
}

fn settings(auto: bool, ring: AccountNumber) -> Op {
    Op::Settings {
        link: LINK,
        channel: STABLE.into(),
        auto,
        ring: Some(ring),
    }
}

fn followed_here(host: &MockHost) -> Vec<(bool, Option<AccountNumber>)> {
    let asked = Query::Follows {
        page: Default::default(),
    };
    let Reply::Follows(page) = Release::query(&host.query(base()), asked).unwrap() else {
        panic!("not a page of follows");
    };
    let follows = page.items.into_iter();
    follows.map(|follow| (follow.auto, follow.ring)).collect()
}

#[test]
fn only_the_vote_turns_a_channel_automatic_and_releases_holder_may_turn_it_off() {
    let host = host();
    let begins = Op::Follow {
        link: LINK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    let refused = run(&host, signed(HOLDER), begins).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(followed_here(&host).is_empty());
    follow(&host, STABLE, false);
    let refused = run(&host, signed(HOLDER), settings(true, RING)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(followed_here(&host), [(false, Some(RING))]);
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    run(&host, signed(HOLDER), settings(true, HOLDER)).unwrap();
    assert_eq!(followed_here(&host), [(true, Some(HOLDER))]);
    run(&host, signed(HOLDER), settings(false, HOLDER)).unwrap();
    assert_eq!(followed_here(&host), [(false, Some(HOLDER))]);
    let refused = run(&host, signed(HOLDER), settings(true, HOLDER)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_channel_set_automatic_before_the_vote_had_to_turn_it_on_is_by_hand_until_it_does() {
    let host = host();
    MAY_UPDATE.set(true);
    let before = crate::Follow {
        link: LINK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
        state: Following::Following,
    };
    let key = (LINK, STABLE.to_owned());
    crate::state::FOLLOWS.put(&host.exec(base()), &key, &before);
    assert_eq!(followed_here(&host), [(false, Some(RING))]);
    arrive(&host, &peer(THEIRS), released(STABLE, board(NEW))).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(set_sent(&host), None);
}

#[test]
fn a_go_on_a_channel_by_hand_sets_nothing_by_the_right_given_for_another() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, BETA, true);
    follow(&host, STABLE, false);
    arrive(&host, &peer(THEIRS), released(STABLE, board(NEW))).unwrap();
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let (seq, _) = requests.first().expect("a request for its bytes");
    let refused = Error::new(code::WRONG_STATE, "the link is closed");
    replied(&host, *seq, Outcome::Rejected(refused));
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(set_sent(&host), None);
    let refused = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    run(&host, signed(RING), Op::GoLatest { after: None }).unwrap();
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(set_sent(&host), None);
}

#[test]
fn a_release_held_for_its_callee_is_set_once_that_callees_own_update_is_scheduled() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    let caller = released(STABLE, board(CALLS_NEWER_CHAT));
    arrive(&host, &peer(THEIRS), caller).unwrap();
    fetched_at(&host, 1, CALLS_NEWER_CHAT);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    let callee = released(STABLE, chat(BREAKS, Params::Kept));
    arrive(&host, &peer(THEIRS), callee).unwrap();
    fetched_at(&host, 2, BREAKS);
    host.take_emitted();
    run(&host, signed(RING), Op::Go { arrival: 2 }).unwrap();
    let sets = sent_to(&host.take_emitted(), "programs");
    let (seq, _) = sets.first().expect("the callee's Set");
    let at = took(&host, *seq);
    set_here(at, BREAKS);
    let settle = abi::encode(&Op::Settle { arrival: 1 });
    assert_eq!(booked(&host), [(base().height + 1, settle)]);
    run(&host, base().root(), Op::Settle { arrival: 1 }).unwrap();
    assert_eq!(stands(&host, 1), State::Held);
    assert_eq!(set_sent(&host), Some(new_code(1, BOARD, CALLS_NEWER_CHAT)));
}

#[test]
fn a_page_can_follow_the_open_links_that_carry_releases_protocol_to_a_network_heard_to_speak_it() {
    let host = host();
    CLOSED_LINKS.with_borrow_mut(|closed| closed.push(RELINKED));
    let asked = Query::Followable {
        page: Default::default(),
    };
    let Reply::Followable(page) = Release::query(&host.query(base()), asked).unwrap() else {
        panic!("not a page of links");
    };
    assert_eq!(page.items, [LINK, OLDER_LINK]);
    assert_eq!(page.next, None);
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

#[test]
fn a_release_that_came_over_a_closed_link_is_taken_again_over_the_link_that_replaced_it() {
    let host = host();
    follow(&host, STABLE, false);
    let release = || released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), release()).unwrap();
    fetched(&host);
    let again = arrive(&host, &peer(THEIRS), release());
    assert_eq!(again, Ok(Taken::AlreadyHave));
    CLOSED_LINKS.with_borrow_mut(|closed| closed.push(LINK));
    let relinked = Op::Follow {
        link: RELINKED,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    run(&host, signed(HOLDER), relinked).unwrap();
    let taken = arrive(&host, &over(RELINKED), release());
    assert_eq!(taken, Ok(Taken::Announced));
    assert_eq!(stands(&host, 1), State::Superseded);
    assert_eq!(arrival(&host, 2).link, RELINKED);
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
fn a_web_app_is_fetched_only_at_its_accounts_go_with_auto_off() {
    let host = host();
    follow(&host, STABLE, false);
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    assert_eq!(stands(&host, 1), State::Announced);
    let emitted = host.take_emitted();
    assert!(sent_to(&emitted, CROSSPOND).is_empty());
    assert_eq!(
        told(&sent_to(&emitted, ATTRIBUTION)),
        [(RING, Some(Strength::Alert))]
    );
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(waiting_words(&host), None);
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

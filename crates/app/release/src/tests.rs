//! release over a `MockHost` whose programs, crosspond and identity roles answer as scripted:
//! publishing, the follow handshake, and an arrived release from Announced to its end, its code
//! judged against the live code's interface.
use ::program::implements::Called;
use ::program::{answers, requires};
use std::cell::{Cell, RefCell};

use ::program::section::{CUSTOM, MODULE};
use ::program::{
    AccountNumber, Emitted, Env, Error, ExecCtx, MessageId, MockHost, Outcome, Program, Unsigned,
    code,
};
use abi::Roles;
use abi::open::Open;
use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Definition};
use crosspond_trait::mock;
use crosspond_trait::{Carried, Carrying, Delivery, Here, Op as Crosses, Packet, Which, Withdrawn};
use identity_contract::mock::{HostIdentity, Roster};
use identity_contract::{Kind, Profile};
use notifications_trait::Strength;
use notifier_trait::{Object, Words};
use programs::{Change, ENDED_KIND, Entry, LET_UPDATE_KIND, SCHEDULED_KIND, Why};
use protocol::{Peer, Protocol};
use release_protocol::{Answer, Arrival as Taken, Issued};
use subscriber_trait::Announcement;
use valset_contract::protocol::{Activation, Binary, Core, Platform};
use valset_contract::{
    ADOPTED_KIND, Adopted, CoreUpdate, Later, Motion, Running, Runs, VoteCame, VoteEnd, web::Web,
};

use ::program::asks::Asked;
use ::program::schema::{Callee, part};

use crate::{
    Arrival, BlobId, Code, Following, Op, Origin, PROGRAM, Params, Query, Release, Released, Reply,
    State, Took, What,
};

mod chain;
mod checksums;
mod linked;
mod telling;
mod together;
mod two_writers;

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
/// Only tests/together/along.rs has it run here.
const SEARCH: &str = "ducktape-industries/search";
const NOTES: &str = "ducktape-industries/notes";
const NOTES_BEFORE: &str = "notes";
const LIVE: BlobId = BlobId::Sha256([9; 32]);
const NEW: BlobId = BlobId::Sha256([7; 32]);
const OTHER: BlobId = BlobId::Sha256([6; 32]);
const BREAKS: BlobId = BlobId::Sha256([5; 32]);
const CALLS_GONE: BlobId = BlobId::Sha256([4; 32]);
const CALLS_NEWER_CHAT: BlobId = BlobId::Sha256([3; 32]);
const CALLS_OLDER_CHAT: BlobId = BlobId::Sha256([16; 32]);
const UNCALLED: BlobId = BlobId::Sha256([2; 32]);
const NEEDS_ROLE_GONE: BlobId = BlobId::Sha256([15; 32]);
const NEEDS_GONE: BlobId = BlobId::Sha256([13; 32]);
const DOES_WITHOUT_GONE: BlobId = BlobId::Sha256([14; 32]);
const FILLS_THE_BOARDS_ROLE: BlobId = BlobId::Sha256([18; 32]);
const FILLS_A_NEW_ROLE: BlobId = BlobId::Sha256([17; 32]);
const VIEW_ASKS_NEWER_CHAT: BlobId = BlobId::Sha256([51; 32]);
const VIEW_ASKS_KNOWN_CHAT: BlobId = BlobId::Sha256([52; 32]);
const VIEW_FROM_BEFORE: BlobId = BlobId::Sha256([53; 32]);
const VIEW_ASKS_GONE: BlobId = BlobId::Sha256([54; 32]);
/// A program that calls nobody, whose view asks chat what the chat here does not know.
const SCREEN_ASKS_NEWER_CHAT: BlobId = BlobId::Sha256([55; 32]);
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
    static BOARD_CODE: Cell<Option<BlobId>> = const { Cell::new(None) };
    static WAITING: Cell<Option<(u64, BlobId, AccountNumber)>> = const { Cell::new(None) };
    static PROGRAMS_ANSWERS: Cell<bool> = const { Cell::new(true) };
    static UNDONE: Cell<Option<BlobId>> = const { Cell::new(None) };
    static MAY_UPDATE: Cell<bool> = const { Cell::new(false) };
    static HELD_BY_THE_VOTE: Cell<bool> = const { Cell::new(false) };
    static CLOSED_LINKS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static VOTED_CORE: RefCell<Option<Core>> = const { RefCell::new(None) };
    /// What each validator's computer said it runs.
    static RUNNING: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
    static RULES: Cell<u64> = const { Cell::new(IN_FORCE) };
    /// Rules the validators decided on that begin later.
    static RULES_DECIDED: Cell<Option<u64>> = const { Cell::new(None) };
    static RULES_ASKED: RefCell<Option<valset_contract::Asked>> = const { RefCell::new(None) };
    static SERVES: Cell<BlobId> = const { Cell::new(SERVED) };
    static PROGRAMS_IS_OLDER: Cell<bool> = const { Cell::new(false) };
    static DECIDED: Cell<u64> = const { Cell::new(DECISIONS) };
    static IS_NAMED: Cell<bool> = const { Cell::new(true) };
    /// The code search runs, and from which block on.
    static SEARCH_CODE: Cell<Option<(u64, BlobId)>> = const { Cell::new(None) };
    /// The code that last ran where a change landed, and the fuel a run may spend.
    static REPLACED: Cell<Option<BlobId>> = const { Cell::new(None) };
    static FUEL: Cell<Option<u64>> = const { Cell::new(None) };
    /// The most pieces of codes that one run read.
    static MOST_PIECES: Cell<u64> = const { Cell::new(0) };
}
const LEN: u64 = 5;
const IN_FORCE: u64 = 4;
const DECISIONS: u64 = 3;
const VALIDATORS: [[u8; 32]; 2] = [[0xbb; 32], [0xaa; 32]];
const CROSSPOND: &str = "crosspond";
const APPROVALS: &str = "ducktape-industries/approvals";
const ATTRIBUTION: &str = "ducktape-industries/attribution";
const SUBSCRIPTIONS: &str = "ducktape-industries/subscriptions";

fn roles() -> Roles {
    MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (abi::role::CROSSPOND.to_owned(), CROSSPOND.into()),
            (notifications_trait::NAME.to_owned(), ATTRIBUTION.into()),
            (subscriptions_trait::NAME.to_owned(), SUBSCRIPTIONS.into()),
            (BOARD_ROLE.to_owned(), BOARD.into()),
            (abi::role::APPROVALS.to_owned(), APPROVALS.into()),
            (release_protocol::Op::ROLE.to_owned(), PROGRAM.into()),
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
    match WAITING.get() {
        Some((lands, code, _)) if at_height >= lands => code,
        _ => LIVE_CODE.get(),
    }
}

fn sets(program: &str, code: BlobId) -> Change {
    Change::Set(Entry {
        program: program.into(),
        code,
        params: vec![7],
    })
}

fn standing_under(asked: &str, at_height: u64) -> programs::Standing {
    let (name, before) = match asked {
        CHAT_BEFORE | CHAT => (CHAT, Some(CHAT_BEFORE)),
        NOTES_BEFORE | NOTES => (NOTES, Some(NOTES_BEFORE)),
        other => (other, None),
    };
    let runs = match name {
        CHAT => Some(chat_code(at_height)),
        _ if name.starts_with(BOARD) => Some(BOARD_CODE.get().unwrap_or(LIVE_CODE.get())),
        SEARCH => SEARCH_CODE
            .get()
            .filter(|(from, _)| *from <= at_height)
            .map(|(_, code)| code),
        _ => None,
    };
    let view = (name == NOTES).then(|| programs::View {
        name: NOTES.into(),
        view: LIVE,
    });
    let waits = match name {
        CHAT => WAITING
            .get()
            .map(|(height, code, by)| (height, code, Some(by))),
        SEARCH => SEARCH_CODE
            .get()
            .filter(|(from, _)| *from > base().height)
            .map(|(from, code)| (from, code, None)),
        _ => None,
    };
    let names = [name].into_iter().chain(before);
    programs::Standing {
        names: names.map(str::to_owned).collect(),
        program: runs.map(|code| Entry {
            program: name.into(),
            code,
            params: vec![7],
        }),
        view,
        waits: waits
            .into_iter()
            .map(|(height, code, by)| programs::Pending {
                height,
                change: sets(name, code),
                by,
            })
            .collect(),
    }
}

fn programs_role(env: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use programs::{Holder, Query, Reply};
    if !PROGRAMS_ANSWERS.get() {
        return Err(Error::new(code::WRONG_STATE, "programs answers nothing"));
    }
    let reply = match decoded::<Query>(request)? {
        Query::Owner(name) => {
            let holder = match name.as_str() {
                _ if HELD_BY_THE_VOTE.get() => Holder::Vote,
                CHAT => Holder::Accounts(vec![HOLDER, OWN]),
                _ => Holder::Account(HOLDER),
            };
            let is_new_here = name == SEARCH && SEARCH_CODE.get().is_none();
            Reply::Owner {
                height: env.height,
                holder: Some(holder).filter(|_| !is_new_here),
            }
        }
        Query::MayUpdate { account } => {
            Reply::MayUpdate((account == OWN).then(|| MAY_UPDATE.get()))
        }
        Query::Program(_) => Reply::Program {
            height: env.height,
            entry: None,
        },
        Query::Standing { names, at_height } => {
            let names = names.iter();
            Reply::Standing(names.map(|name| standing_under(name, at_height)).collect())
        }
        Query::Before { names } => {
            let undone = |name: String| {
                let code = UNDONE.get().filter(|_| name == CHAT)?;
                Some(programs::Before {
                    program: name,
                    code,
                    height: env.height,
                    time: 0,
                    undone: true,
                })
            };
            Reply::Before(names.into_iter().map(undone).collect())
        }
        Query::Landed { .. } => {
            let landed = REPLACED.get().map(|before| programs::Landed {
                height: 1,
                time: 0,
                program: CHAT.to_owned(),
                change: sets(CHAT, LIVE_CODE.get()),
                before: Some(before),
                by: None,
                asked: None,
                source: None,
            });
            Reply::Landed(store::PageResponse {
                height: env.height,
                items: landed.into_iter().collect(),
                next: None,
            })
        }
        Query::LandAsOne if !PROGRAMS_IS_OLDER.get() => {
            Reply::LandAsOne(RULES.get() >= abi::version::Version::AsOne as u64)
        }
        Query::Filled if !PROGRAMS_IS_OLDER.get() => Reply::Filled(Vec::new()),
        other => return Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    };
    Ok(abi::encode(&reply))
}

fn crosspond_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use crosspond_trait::{Links, Query, Reply};
    let asked = mock::asked(request).expect("the crosspond trait's question");
    let reply = match asked {
        Query::Link { link, .. } => {
            let versions = release_protocol::Op::VERSIONS;
            let speaks = match link {
                OLDER_LINK => &versions[..1],
                UNHEARD_LINK => &[],
                _ => versions,
            };
            let row = crosspond_trait::Link {
                closed: CLOSED_LINKS.with_borrow(|closed| closed.contains(&link)),
                ..mock::confirmed([2; 32], &format!("upstream-{link}"), link)
            };
            Reply::Link(Some(mock::linked(row, Some(speaks.to_vec()))))
        }
        Query::Here => Reply::Here(Here {
            name: IS_NAMED.get().then(|| "home".to_owned()),
            ..mock::home([1; 32])
        }),
        Query::Links { which, after, .. } => {
            let role = release_protocol::Op::ROLE.to_owned();
            let heard = which == Which::Heard { role };
            let links = [LINK, OLDER_LINK, RELINKED, UNHEARD_LINK].into_iter();
            let heard = links
                .filter(|_| heard)
                .filter(|link| after.is_none_or(|after| *link > after))
                .filter(|link| CLOSED_LINKS.with_borrow(|closed| !closed.contains(link)));
            Reply::Links(Links {
                links: heard.collect(),
                next: None,
            })
        }
        other @ Query::Sender { .. } => {
            return Err(Error::new(code::UNSUPPORTED, format!("{other:?}")));
        }
    };
    Ok(abi::encode(&reply))
}

fn validators_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    validators_answer(&decoded(request)?).map(|reply| abi::encode(&reply))
}

fn validators_answer(query: &valset_contract::Query) -> Result<valset_contract::Reply, Error> {
    use valset_contract::{Query, Reply};
    Ok(match query {
        Query::Web => Reply::Web(Some(Web {
            archive: SERVES.get(),
            before: None,
        })),
        Query::ProtocolAt { height: u64::MAX } => Reply::ProtocolAt(Some(Activation {
            version: RULES_DECIDED.get().unwrap_or(RULES.get()),
            from: 1,
        })),
        Query::ProtocolAt { .. } => Reply::ProtocolAt(Some(Activation {
            version: RULES.get(),
            from: 1,
        })),
        Query::Core { version: IN_FORCE } => Reply::Core(VOTED_CORE.with_borrow(Clone::clone)),
        Query::RulesAsked => {
            Reply::RulesAsked(RULES_ASKED.with_borrow(|asked| asked.as_ref().map(Open::of)))
        }
        Query::Decisions => Reply::Decisions(DECIDED.get()),
        Query::Limits => Reply::Limits {
            now: FUEL.get().map(|fuel| valset_contract::Limits {
                fuel,
                ..Default::default()
            }),
            next: None,
        },
        Query::Validators => Reply::Validators(VALIDATORS.map(Vec::from).into()),
        Query::Running { .. } => Reply::Running(store::PageResponse {
            height: base().height,
            items: RUNNING.with_borrow(Clone::clone),
            next: None,
        }),
        other => return Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    })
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
    interface: &BorshSchemaContainer,
    calls: Option<Vec<(Callee, &BorshSchemaContainer)>>,
    needs: Option<requires::Stated>,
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
            .map(|(callee, whole)| {
                let by_its_contract = asked_of_chat(whole, true, None);
                (callee, borsh::to_vec(&by_its_contract).unwrap())
            })
            .collect();
        custom(
            &mut out,
            ::program::schema::CALLS_SECTION,
            &abi::encode(&calls),
        );
    }
    if let Some(stated) = needs {
        custom(&mut out, requires::SECTION, &requires::write(&stated));
    }
    out
}

/// `code`, whose view asks `program` for `asks`.
fn with_a_view(mut code: Vec<u8>, program: &str, asks: &BorshSchemaContainer) -> Vec<u8> {
    let asked = (
        Callee::Program(program.into()),
        borsh::to_vec(asks).unwrap(),
    );
    custom(
        &mut code,
        ::program::asks::SECTION,
        &abi::encode(&vec![asked]),
    );
    code
}

fn asking_chat(whole: &BorshSchemaContainer, routes: &[u8], query: &str) -> BorshSchemaContainer {
    let mut queries = answers::read(routes).unwrap();
    queries.retain(|asked, _| asked == query);
    asked_of_chat(whole, false, Some(queries))
}

/// What code that asks a program knows of its `whole` interface, which is never a trait it implements.
fn asked_of_chat(
    whole: &BorshSchemaContainer,
    ops: bool,
    queries: Option<answers::Routes>,
) -> BorshSchemaContainer {
    let asked = Asked {
        program: CHAT.into(),
        callee: Callee::Program(CHAT.into()),
        ops,
        queries,
    };
    part::asked(whole, &asked).unwrap()
}

fn before_its_last_query(interface: &BorshSchemaContainer) -> BorshSchemaContainer {
    let grew = [Query::declaration(), Reply::declaration()];
    let definitions = interface.definitions().map(|(name, definition)| {
        let mut definition = definition.clone();
        if let Definition::Enum { variants, .. } = &mut definition
            && grew.contains(name)
        {
            variants.pop();
        }
        (name.clone(), definition)
    });
    BorshSchemaContainer::new(interface.declaration().clone(), definitions.collect())
}

fn needs(programs: &[&str], roles: &[&str]) -> Option<requires::Stated> {
    let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    Some(requires::Stated {
        programs: owned(programs),
        roles: owned(roles),
        ..requires::Stated::default()
    })
}

fn who_is_here() -> Roster {
    let profile = |number, name: &str, kind| Profile {
        number,
        name: name.to_owned(),
        kind,
    };
    Roster::from(vec![
        profile(OWN, "release", Kind::System(PROGRAM.into())),
        profile(HOLDER, "holder", Kind::User),
        profile(RING, "ring", Kind::User),
    ])
}

fn host() -> MockHost {
    let host = of_an_earlier_build();
    moves::founded(&host.exec(base()), crate::upgrade::MOVES);
    host
}

fn of_an_earlier_build() -> MockHost {
    let host = MockHost::default();
    scripted(&host);
    host
}

fn scripted(host: &MockHost) {
    host.identity(who_is_here());
    {
        let mut mock = host.borrow_mut();
        mock.siblings
            .insert("programs".into(), Box::new(programs_role));
        mock.siblings
            .insert(CROSSPOND.into(), Box::new(crosspond_role));
        mock.siblings
            .insert("valset".into(), Box::new(validators_role));
        let ours = ::program::schema::interface::<Release>();
        let theirs = ::program::schema::interface::<programs::Programs>();
        let program = |name: &str| Callee::Program(name.into());
        let role = Callee::Role(BOARD_ROLE.into());
        let mut release = module_declaring(&ours, Some(vec![(role.clone(), &ours)]), None);
        custom(&mut release, answers::SECTION, answers::routes::<Release>());
        let mut other = module_declaring(&theirs, Some(Vec::new()), None);
        let their_answers = answers::routes::<programs::Programs>();
        custom(&mut other, answers::SECTION, their_answers);
        let asks_newer = asking_chat(&theirs, their_answers, "LandAsOne");
        let asks_known = asking_chat(&ours, answers::routes::<Release>(), "Follows");
        let a_view = || MODULE.to_vec();
        let view_from_before = a_view();
        let view_asks_newer = with_a_view(a_view(), CHAT, &asks_newer);
        let view_asks_known = with_a_view(a_view(), CHAT, &asks_known);
        let view_asks_gone = with_a_view(a_view(), GONE, &asks_newer);
        let screen_asks_newer = module_declaring(&ours, Some(Vec::new()), None);
        let screen_asks_newer = with_a_view(screen_asks_newer, CHAT, &asks_newer);
        let gone = vec![(program(GONE), &ours), (Callee::Role("gone".into()), &ours)];
        let calls_gone = module_declaring(&ours, Some(gone.clone()), None);
        let needs_gone = module_declaring(&ours, Some(gone.clone()), needs(&[GONE], &[]));
        let needs_role = module_declaring(&ours, Some(gone.clone()), needs(&[], &["gone"]));
        let does_without = module_declaring(&ours, Some(gone), needs(&[CHAT], &[BOARD_ROLE]));
        let calls_newer = module_declaring(&ours, Some(vec![(program(CHAT), &theirs)]), None);
        let older = before_its_last_query(&ours);
        let calls_older = module_declaring(&ours, Some(vec![(program(CHAT), &older)]), None);
        let calls_role = module_declaring(&ours, Some(vec![(role, &theirs)]), None);
        let uncalled = module_declaring(&ours, None, None);
        let fills = |role: &str| {
            let stated = requires::Stated {
                fills: vec![role.to_owned()],
                ..requires::Stated::default()
            };
            module_declaring(&ours, Some(Vec::new()), Some(stated))
        };
        let (fills_the_boards, fills_a_new) = (fills(BOARD_ROLE), fills("gone"));
        let bodies = [
            (LIVE, &release),
            (NEW, &release),
            (BREAKS, &other),
            (CALLS_GONE, &calls_gone),
            (NEEDS_GONE, &needs_gone),
            (NEEDS_ROLE_GONE, &needs_role),
            (DOES_WITHOUT_GONE, &does_without),
            (CALLS_NEWER_CHAT, &calls_newer),
            (CALLS_OLDER_CHAT, &calls_older),
            (UNCALLED, &uncalled),
            (CALLS_NEWER_BOARD_ROLE, &calls_role),
            (FILLS_THE_BOARDS_ROLE, &fills_the_boards),
            (FILLS_A_NEW_ROLE, &fills_a_new),
            (VIEW_ASKS_NEWER_CHAT, &view_asks_newer),
            (VIEW_ASKS_KNOWN_CHAT, &view_asks_known),
            (VIEW_ASKS_GONE, &view_asks_gone),
            (VIEW_FROM_BEFORE, &view_from_before),
            (SCREEN_ASKS_NEWER_CHAT, &screen_asks_newer),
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
    crate::state::HEARS.put(&host.exec(base()), &hears());
}

fn hears() -> [String; 3] {
    let programs = MockHost::role(abi::role::PROGRAMS);
    let valset = MockHost::role(abi::role::VALIDATORS);
    [SUBSCRIPTIONS.to_owned(), programs, valset]
}

fn run_alone(host: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    let before = host.borrow().work.blob_pieces;
    let ran = host.attempt(|| Release::execute(&host.exec(env), op));
    let pieces = host.borrow().work.blob_pieces - before;
    MOST_PIECES.set(MOST_PIECES.get().max(pieces));
    ran
}

fn run(host: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    let own = Env {
        roles: env.roles.clone(),
        ..own_run()
    };
    let sent_before = host.borrow().emissions.len();
    run_alone(host, env, op)?;
    let sent = host.borrow().emissions.clone();
    for (seq, message) in sent.iter().enumerate().skip(sent_before) {
        let Some(booked) = booking(message).filter(|booked| booked.target == PROGRAM) else {
            continue;
        };
        if booked.told.is_some() {
            let output = abi::encode(&0u64);
            replied(host, seq as u64, Outcome::Applied { output });
        }
        let ran = run(host, own.clone(), decoded(&booked.payload).unwrap());
        if let (Err(refused), Some(told)) = (ran, booked.told) {
            let refused = scheduler::RunRefused {
                entry: 0,
                refusal: ::program::kernel::refusal_from(refused),
            };
            let hears = decoded(&[told, abi::encode(&refused)].concat()).unwrap();
            run(host, base().from_program(scheduler::PROGRAM, None), hears).unwrap();
        }
    }
    Ok(())
}

struct Booking {
    height: u64,
    target: String,
    payload: Vec<u8>,
    told: Option<Vec<u8>>,
}

fn booking(message: &::program::Message) -> Option<Booking> {
    if message.target != scheduler::PROGRAM {
        return None;
    }
    let (height, target, payload, told) = match decoded(&message.payload).unwrap() {
        scheduler::Op::Schedule {
            height,
            target,
            payload,
        } => (height, target, payload, None),
        scheduler::Op::ScheduleTold {
            when: scheduler::When::Height(height),
            target,
            payload,
            told,
        } => (height, target, payload, Some(told)),
        scheduler::Op::ScheduleInTurn { .. } => return None,
        other => panic!("{other:?}"),
    };
    Some(Booking {
        height,
        target,
        payload,
        told,
    })
}

fn replied(host: &MockHost, seq: u64, outcome: Outcome) {
    let id = MessageId {
        program: CROSSPOND.into(),
        seq,
    };
    Release::reply(&host.exec(from_crosspond()), &id, &outcome).unwrap();
}

fn took(host: &MockHost, seq: u64, payload: &[u8]) -> u64 {
    let programs::Op::ScheduleAfter { scheduled, .. } = decoded(payload).unwrap() else {
        panic!("release schedules each Set");
    };
    let programs::Scheduled { height: at, change } = scheduled;
    WAITING.set(change.code().map(|code| (at, code, OWN)));
    replied(host, seq, Outcome::Applied { output: Vec::new() });
    at
}

fn takes_the_set(host: &MockHost) -> u64 {
    let (seq, payload) = sent_to(&host.take_emitted(), "programs").remove(0);
    took(host, seq, &payload)
}

fn subscribing(payload: &[u8]) -> Option<subscriptions_trait::Op> {
    Called::opened::<subscriptions_trait::Op, _>(payload)
}

fn announced(address: String, kind: &str, event: Vec<u8>) -> Op {
    let activity = Announcement {
        n: 1,
        addresses: vec![address],
        kind: kind.to_owned(),
        by: None,
        height: base().height,
        text: String::new(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    Op::Announced(activity)
}

fn programs_says(name: &str, kind: &str, event: Vec<u8>) -> Op {
    let address = programs::address_of(programs::PROGRAM, name).unwrap();
    announced(address, kind, event)
}

fn release_hears(host: &MockHost, op: Op) {
    run(host, base().from_program(SUBSCRIPTIONS, None), op).unwrap();
}

fn hears_adopted(host: &MockHost, adopted: &Adopted) {
    let op = announced("valset".to_owned(), ADOPTED_KIND, abi::encode(adopted));
    release_hears(host, op);
}

fn chat_is_scheduled(host: &MockHost, code: BlobId, by: AccountNumber) -> u64 {
    let height = base().height + programs::NOTICE;
    WAITING.set(Some((height, code, by)));
    let pending = programs::Pending {
        height,
        change: sets(CHAT, code),
        by: Some(by),
    };
    release_hears(
        host,
        programs_says(CHAT, SCHEDULED_KIND, abi::encode(&pending)),
    );
    height
}

fn chat_ends(host: &MockHost, change: (u64, BlobId), unlanded: Option<Why>) {
    WAITING.set(None);
    release_hears(host, chat_ended(change, unlanded));
}

fn chat_ended((height, code): (u64, BlobId), unlanded: Option<Why>) -> Op {
    if unlanded.is_none() {
        LIVE_CODE.set(code);
    }
    let ended = programs::ChangeEnded {
        height,
        program: CHAT.to_owned(),
        unlanded,
    };
    programs_says(CHAT, ENDED_KIND, abi::encode(&ended))
}

fn trapped() -> Why {
    Why::Refused(abi::Refusal::new("trap", "its init trapped"))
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
    let at = takes_the_set(host);
    host.take_emitted();
    at
}

fn version() -> protocol::Version {
    *release_protocol::Op::VERSIONS.last().unwrap()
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
    host.attempt(|| {
        <Release as release_protocol::Release>::released(&host.exec(delivered()), from, released)
    })
}

fn followed(host: &MockHost, from: &Peer) -> Result<(), Error> {
    host.attempt(|| {
        <Release as release_protocol::Release>::follow(&host.exec(delivered()), from, STABLE.into())
    })
}

fn unfollowed(host: &MockHost, from: &Peer) -> Result<(), Error> {
    host.attempt(|| {
        <Release as release_protocol::Release>::unfollow(
            &host.exec(delivered()),
            from,
            STABLE.into(),
        )
    })
}

fn comes_back(host: &MockHost, to: u64, told: Vec<u8>, result: Result<Vec<u8>, abi::Refusal>) {
    let delivery = Delivery { to, seq: 1, result };
    let answered = [told, abi::encode(&delivery)].concat();
    run(host, from_crosspond(), decoded(&answered).unwrap()).unwrap();
}

fn each_answers(host: &MockHost, emitted: &[Emitted]) {
    for (_, payload) in sent_to(emitted, CROSSPOND) {
        let Some(Crosses::Send(Packet { to, told, .. })) = mock::told(&payload) else {
            continue;
        };
        let told = told.expect("the answer is asked for");
        comes_back(host, to, told, Ok(abi::encode(&Answer::Following)));
    }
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

fn release_of(channel: &str, n: u64) -> Issued {
    Issued {
        channel: channel.into(),
        n,
    }
}

fn was_released(rows: &ExecCtx, link: u64, channel: &str, code: BlobId) {
    let origin = Origin::Released(vec![release_of(channel, 0)]);
    crate::state::ORIGINS.put(rows, &(link, abi::encode(&code)), &origin);
}

fn follow(host: &MockHost, channel: &str, auto: bool) {
    was_released(&host.exec(base()), LINK, channel, LIVE);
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
    let reaches_it = |Emitted { message }: &Emitted| match booking(message) {
        Some(booked) => (booked.target == target).then_some(booked.payload),
        None => (message.target == target).then(|| message.payload.clone()),
    };
    let numbered = emitted.iter().enumerate();
    numbered
        .filter_map(|(seq, emitted)| Some((seq as u64, reaches_it(emitted)?)))
        .collect()
}

fn reported(payload: &[u8]) -> notifications_trait::Report {
    let told: Option<notifications_trait::Op> =
        Called::opened::<notifications_trait::Op, _>(payload);
    let mut reports = told.unwrap().reported();
    assert_eq!(reports.len(), 1);
    reports.remove(0)
}

fn told(payloads: &[(u64, Vec<u8>)]) -> Vec<(AccountNumber, Option<Strength>)> {
    payloads
        .iter()
        .flat_map(|(_, payload)| reported(payload).relations)
        .map(|noted| (noted.recipient, noted.strength))
        .collect()
}

fn alerts(sent: &[Emitted]) -> usize {
    let told = told(&sent_to(sent, ATTRIBUTION)).into_iter();
    told.filter(|told| *told == (RING, Some(Strength::Alert)))
        .count()
}

fn worded(host: &MockHost, arrival: u64) -> Option<Words> {
    words_of(host, crate::OBJECT, &arrival.to_string())
}

fn words_of(host: &MockHost, kind: &str, id: &str) -> Option<Words> {
    let Query::Words { mut change } = crate::examples::words() else {
        panic!("the example asks a change's words");
    };
    change.0.source.object = Object::new(kind, id).unwrap();
    crate::rules::words(&host.query(base().root()), &change.0).unwrap()
}

fn publish(host: &MockHost, by: AccountNumber, blob: BlobId) -> Result<(), Error> {
    publish_in(host, STABLE, by, blob)
}

fn publish_in(
    host: &MockHost,
    channel: &str,
    by: AccountNumber,
    blob: BlobId,
) -> Result<(), Error> {
    run(host, signed(by), publishes(channel, blob))
}

fn publishes(channel: &str, blob: BlobId) -> Op {
    Op::Publish {
        channel: channel.into(),
        what: chat(blob, Params::Kept),
        note: "Chat keeps a draft per thread.".into(),
        source: None,
        tag: None,
    }
}

fn fetched(host: &MockHost) {
    fetched_as(host, NEW);
}

fn fetched_as(host: &MockHost, blob: BlobId) {
    fetched_at(host, 1, blob)
}

fn fetched_at(host: &MockHost, arrival: u64, blob: BlobId) {
    let carried = last_blob(host, arrival, blob);
    run(host, from_crosspond(), carried).unwrap();
}

fn last_blob(host: &MockHost, arrival: u64, blob: BlobId) -> Op {
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let (seq, _) = requests
        .iter()
        .find(|(_, payload)| matches!(mock::told(payload).unwrap(), Crosses::Request(_)))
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
        request: crosspond_trait::mock::numbered(77),
        blob,
        state: Carrying::Received,
    };
    Op::Carried { arrival, carried }
}

#[test]
fn a_release_is_published_by_its_names_holder_of_code_held_here() {
    let host = host();
    let refused = publish(&host, STRANGER, PUBLISHED).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let unheld = publish(&host, HOLDER, BlobId::Sha256([8; 32])).unwrap_err();
    assert_eq!(unheld.code, code::NOT_FOUND);
    publish(&host, HOLDER, PUBLISHED).unwrap();
    assert_eq!(abi::decode::<u64>(&host.take_output()).unwrap(), 1);
}

#[test]
fn each_follower_is_offered_a_release_then_told_it() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    host.take_emitted();
    publish(&host, HOLDER, PUBLISHED).unwrap();
    let sent: Vec<String> = sent_to(&host.take_emitted(), CROSSPOND)
        .iter()
        .map(|(_, payload)| match mock::told(payload).unwrap() {
            Crosses::Offer { blobs, .. } => format!("offer {blobs:?}"),
            Crosses::Send(Packet { account, .. }) => format!("send for {account}"),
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
fn a_release_carries_the_length_its_code_is_held_at_whatever_its_op_says() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    host.take_emitted();
    let framed = Code {
        blob: PUBLISHED,
        len: LEN + 16,
    };
    let op = Op::Publish {
        channel: STABLE.into(),
        what: What::Program {
            name: CHAT.into(),
            code: framed,
            params: Params::Kept,
        },
        note: "Chat keeps a draft per thread.".into(),
        source: None,
        tag: None,
    };
    run(&host, signed(HOLDER), op).unwrap();
    let offered = sent_to(&host.take_emitted(), CROSSPOND)
        .iter()
        .find_map(|(_, payload)| match mock::told(payload).unwrap() {
            Crosses::Offer { blobs, .. } => Some(blobs),
            _ => None,
        });
    assert_eq!(offered, Some(vec![(PUBLISHED, LEN)]));
}

#[test]
fn a_network_follows_here_until_it_unfollows() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    assert_eq!(subscribers(&host), [LINK]);
    unfollowed(&host, &peer(THEIRS)).unwrap();
    assert!(subscribers(&host).is_empty());
}

#[test]
fn a_release_is_taken_only_of_a_channel_followed_here() {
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
    assert_eq!(payload, abi::encode(&new_code(CHAT, NEW)));
    let at = took(host, seq, &payload);
    assert_eq!(arrival(host, 1).state, State::Scheduled { at });
    assert_eq!(
        told(&sent_to(&host.take_emitted(), ATTRIBUTION)),
        [(RING, Some(Strength::Present))]
    );
    chat_ends(host, (at, NEW), None);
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
    let (seq, set) = sent_to(&host.take_emitted(), "programs")
        .first()
        .cloned()
        .expect("a scheduled Set");
    let no_number_twice = seq + 1;
    host.borrow_mut().next_message = no_number_twice;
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
    let at = took(&host, seq, &set);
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
fn with_auto_off_a_go_installs_nothing_that_is_here_even_where_the_names_holder_lists_release() {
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
    let answer = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
    assert_eq!(answer.code, code::WRONG_STATE);
    assert_eq!(set_sent(&host), None);
}

#[test]
fn code_that_fills_a_role_nothing_here_fills_waits_for_a_person_and_takes_no_go() {
    let host = host();
    follow(&host, STABLE, true);
    let fills = |code| released(STABLE, chat(code, Params::Kept));
    arrive(&host, &peer(THEIRS), fills(FILLS_A_NEW_ROLE)).unwrap();
    fetched_as(&host, FILLS_A_NEW_ROLE);
    assert_eq!(arrival(&host, 1).state, State::ReadyToSet);
    assert_eq!(set_sent(&host), None);
    let refused = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let says = refused.message;
    assert!(
        says.contains("takes on gone, which only the validators' vote gives"),
        "{says}"
    );

    arrive(&host, &peer(THEIRS), fills(FILLS_THE_BOARDS_ROLE)).unwrap();
    fetched_at(&host, 2, FILLS_THE_BOARDS_ROLE);
    let set = new_code(CHAT, FILLS_THE_BOARDS_ROLE);
    assert_eq!(set_sent(&host), Some(set));
}

fn new_code(program: &str, code: BlobId) -> programs::Op {
    set_after(sets(program, code), &[])
}

fn set_after(change: Change, after: &[&str]) -> programs::Op {
    programs::Op::ScheduleAfter {
        scheduled: programs::Scheduled {
            height: base().height + programs::NOTICE,
            change,
        },
        expected: Some(LIVE),
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn set_sent(host: &MockHost) -> Option<programs::Op> {
    let sent = sent_to(&host.take_emitted(), "programs");
    sent.first().map(|(_, payload)| decoded(payload).unwrap())
}

fn stands(host: &MockHost, n: u64) -> State {
    arrival(host, n).state
}

#[test]
fn with_auto_off_each_release_is_fetched_and_waits_and_no_notice_tells_of_it() {
    let host = host();
    follow(&host, STABLE, false);
    let brings = [chat(NEW, Params::Kept), web(NEW)];
    for (n, what) in (1..).zip(brings) {
        arrive(&host, &peer(THEIRS), released(STABLE, what)).unwrap();
        fetched_at(&host, n, NEW);
        assert_eq!(stands(&host, n), State::ReadyToSet);
        let emitted = host.take_emitted();
        assert!(sent_to(&emitted, "programs").is_empty());
        assert!(told(&sent_to(&emitted, ATTRIBUTION)).is_empty());
    }
}

#[test]
fn a_waiting_release_a_person_sets_reads_scheduled_and_landed() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    host.take_emitted();
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    assert_eq!(stands(&host, 1), State::Scheduled { at });
    host.take_emitted();
    let taken_back = Why::Cancelled { by: Some(HOLDER) };
    chat_ends(&host, (at, NEW), Some(taken_back));
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    chat_ends(&host, (at, NEW), None);
    assert_eq!(stands(&host, 1), State::Landed);
    let reports = sent_to(&host.take_emitted(), ATTRIBUTION);
    assert!(!reports.is_empty() && told(&reports).is_empty());
}

#[test]
#[allow(deprecated)]
fn an_older_pages_settle_reads_anew_where_an_arrival_stands() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    let settle = || run(&host, signed(STRANGER), Op::Settle { arrival: 1 }).unwrap();
    settle();
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    let at = base().height + programs::NOTICE;
    WAITING.set(Some((at, NEW, HOLDER)));
    settle();
    assert_eq!(stands(&host, 1), State::Scheduled { at });
    WAITING.set(None);
    settle();
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    LIVE_CODE.set(NEW);
    settle();
    assert_eq!(stands(&host, 1), State::Landed);
}

#[test]
fn what_an_earlier_build_kept_waiting_is_counted_and_its_notice_ends() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    let rows = host.exec(base());
    let key = (LINK, STABLE.to_owned());
    crate::state::COMING.remove(&rows, &key);
    let mut unfetched = arrival(&host, 1);
    unfetched.n = 2;
    unfetched.released.what = web(WEB_APP);
    unfetched.state = State::Announced;
    unfetched.fetches[0].held = false;
    crate::state::ARRIVALS.put(&rows, &2, &unfetched);
    crate::state::LATEST.put(&rows, &"web".to_owned(), &2);
    let waited = crate::state::Waiting {
        arrivals: [1].into(),
        revision: 4,
    };
    let row = [crate::state::WAITED.as_bytes(), b"3-stable"].concat();
    host.borrow_mut().state.insert(row, abi::encode(&waited));
    host.take_emitted();
    moves::walked(|| host.exec(base()), crate::upgrade::MOVES);
    let coming = crate::state::COMING.get(&rows, &key).unwrap().unwrap();
    assert_eq!(coming.waiting, [1].into());
    assert_eq!(coming.on_the_way, [2].into());
    let reports = sent_to(&host.take_emitted(), ATTRIBUTION);
    let ended = reports.iter().any(|(_, payload)| {
        let report = reported(payload);
        let is_of_them_all = report.object.kind() == crate::UPDATES;
        is_of_them_all && report.relations.is_empty()
    });
    assert!(ended, "{reports:?}");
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
fn a_releases_notice_says_what_waits_and_opens_the_app_it_is_about() {
    let host = host();
    follow(&host, STABLE, false);
    let changed = released(STABLE, chat(NEW, Params::Changed));
    arrive(&host, &peer(THEIRS), changed).unwrap();
    fetched(&host);
    let words = worded(&host, 1).unwrap();
    assert_eq!(words.title, format!("A new release of {CHAT}"));
    assert_eq!(
        words.body,
        "It is fetched, and changes more than code: it waits for you to choose it"
    );
    let sent = sent_to(&host.take_emitted(), ATTRIBUTION);
    let last = &sent.last().unwrap().1;
    let report = reported(last);
    assert_eq!(
        String::from_utf8_lossy(&report.relations[0].detail),
        format!("{}. {}", words.title, words.body)
    );
    assert_eq!(words.link, ducklink::path(CHAT, &[]));
    assert_eq!(words.filed.map(|filed| filed.program), Some(CHAT.into()));
    arrive(&host, &peer(THEIRS), released(STABLE, web(OTHER))).unwrap();
    fetched_at(&host, 2, OTHER);
    let of_the_web_app = worded(&host, 2).unwrap();
    assert_eq!((of_the_web_app.link, of_the_web_app.filed), (None, None));
    assert_eq!(worded(&host, 3), None);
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
    assert_eq!(payload, abi::encode(&new_code(CHAT, BREAKS)));
    let at = took(&host, seq, &payload);
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });
}

#[test]
fn a_go_on_what_the_validators_vote_on_is_over_once_its_files_are_here() {
    let host = host();
    follow(&host, STABLE, false);
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let (seq, _) = requests.first().expect("a request for its bytes");
    let refused = Error::new(code::WRONG_STATE, "the link is closed");
    replied(&host, *seq, Outcome::Rejected(refused));
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    fetched(&host);
    assert_eq!(arrival(&host, 1).state, State::ReadyToSet);
    assert!(!crate::state::TOLD_GO.has(&host.query(base()), &1));
}

#[test]
fn a_set_that_did_not_land_is_told_with_why_and_a_go_sets_it_again() {
    let host = host();
    let at = set_of_a_release(&host);
    chat_ends(&host, (at + 1, NEW), Some(trapped()));
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });

    chat_ends(&host, (at, NEW), Some(trapped()));
    let why = "its init trapped".to_owned();
    assert_eq!(arrival(&host, 1).state, State::NotLanded { why });
    let alerted = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert_eq!(alerted, [(RING, Some(Strength::Alert))]);

    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Held);
    let at = takes_the_set(&host);
    chat_ends(&host, (at, NEW), None);
    assert_eq!(arrival(&host, 1).state, State::Landed);
}

#[test]
fn a_set_of_releases_own_that_was_cancelled_says_who_took_it_back() {
    let host = host();
    let at = set_of_a_release(&host);
    let cancelled = Why::Cancelled { by: Some(HOLDER) };
    chat_ends(&host, (at, NEW), Some(cancelled));
    let why = format!("account {HOLDER} cancelled it before it landed");
    assert_eq!(arrival(&host, 1).state, State::NotLanded { why });
}

#[test]
#[allow(deprecated)]
fn a_set_scheduled_by_an_older_release_ends_as_programs_tells_it() {
    let host = host();
    let at = set_of_a_release(&host);
    let ended = |height| programs::ChangeEnded {
        height,
        program: CHAT.into(),
        unlanded: None,
    };
    let tells = |env, height| {
        let ended = ended(height);
        run(&host, env, Op::SetEnded { arrival: 1, ended })
    };
    let programs = || base().from_program("programs", None);
    let forged = tells(signed(HOLDER), at).unwrap_err();
    assert_eq!(forged.code, code::UNAUTHORIZED);
    tells(programs(), at + 1).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Scheduled { at });
    tells(programs(), at).unwrap();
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
    chat_ends(&host, (at, NEW), Some(trapped()));
    assert_eq!(arrival(&host, 1).state, State::Superseded);
}

fn booked(host: &MockHost) -> Vec<(u64, Vec<u8>)> {
    let sent = host.take_emitted();
    let booked = sent.iter().filter_map(|sent| booking(&sent.message));
    let its_own = booked.filter(|booked| booked.target == PROGRAM);
    its_own
        .map(|booked| (booked.height, booked.payload))
        .collect()
}

fn own_run() -> Env {
    base().from_program(PROGRAM, None)
}

fn judges(arrival: u64) -> (u64, Vec<u8>) {
    (base().height + 1, abi::encode(&Op::Judge { arrival }))
}

#[test]
fn a_persons_set_the_kernel_refused_is_told_with_its_reason() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    host.take_emitted();
    chat_ends(&host, (at, NEW), Some(trapped()));
    let why = "its init trapped".to_owned();
    assert_eq!(stands(&host, 1), State::NotLanded { why });
    let alerted = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert_eq!(alerted, [(RING, Some(Strength::Alert))]);
}

#[test]
fn a_change_that_ends_while_another_brings_the_same_code_leaves_the_arrival_to_that_one() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    let the_votes = at + 5;
    WAITING.set(Some((the_votes, NEW, HOLDER)));
    release_hears(&host, chat_ended((at, NEW), Some(Why::Overruled)));
    assert_eq!(stands(&host, 1), State::Scheduled { at: the_votes });
    chat_ends(&host, (the_votes, NEW), None);
    assert_eq!(stands(&host, 1), State::Landed);
}

#[test]
fn code_that_lands_while_it_is_still_fetched_ends_the_fetch_and_the_arrival() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    let requests = sent_to(&host.take_emitted(), CROSSPOND);
    let output = abi::encode(&77u64);
    replied(&host, requests[0].0, Outcome::Applied { output });
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    assert_eq!(stands(&host, 1), State::Requesting);
    chat_ends(&host, (at, NEW), None);
    assert_eq!(stands(&host, 1), State::Landed);
    let cancel = Crosses::Withdraw(Withdrawn::Asked(crosspond_trait::mock::numbered(77)));
    let sent = sent_to(&host.take_emitted(), CROSSPOND);
    assert_eq!(mock::told(&sent[0].1), Some(cancel));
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
    chat_ends(&host, (at, NEW), None);
    assert_eq!(booked(&host), [judges(2)]);
}

#[test]
fn only_the_subscriptions_role_hands_release_an_activity_and_only_release_takes_its_next_steps() {
    let host = host();
    let at = set_of_a_release(&host);
    let ended = programs::ChangeEnded {
        height: at,
        program: CHAT.to_owned(),
        unlanded: None,
    };
    let landed = programs_says(CHAT, ENDED_KIND, abi::encode(&ended));
    for env in [signed(HOLDER), base().from_program("programs", None)] {
        let forged = run(&host, env, landed.clone()).unwrap_err();
        assert_eq!(forged.code, code::UNAUTHORIZED);
    }
    let refused = scheduler::RunRefused {
        entry: 0,
        refusal: abi::Refusal::new("trap", "said by a stranger"),
    };
    let its_own = [
        Op::Judge { arrival: 1 },
        Op::JudgeRefused {
            arrival: 1,
            refused,
        },
        Op::Hear { after: None },
        Op::AskForVotes {
            link: LINK,
            channel: STABLE.into(),
        },
        crate::examples::not_asked(),
    ];
    for op in its_own {
        let forged = run(&host, signed(HOLDER), op).unwrap_err();
        assert_eq!(forged.code, code::UNAUTHORIZED);
    }
}

#[test]
fn release_subscribes_to_programs_and_valset_once_for_each_program_that_fills_the_role() {
    let host = host();
    crate::state::HEARS.remove(&host.exec(base()));
    let subscribes = |to: &str| {
        let another = MockHost::roles_and(roles(), subscriptions_trait::NAME, to);
        let env = Env {
            roles: another,
            ..signed(HOLDER)
        };
        run(&host, env, Op::GoLatest { after: None }).unwrap();
        let sent = sent_to(&host.take_emitted(), to).into_iter();
        let addresses = sent.map(|(_, payload)| match subscribing(&payload) {
            Some(subscriptions_trait::Op::Subscribe {
                at: subscriptions_trait::Place::Address(address),
                ..
            }) => address,
            other => panic!("{other:?}"),
        });
        addresses.collect::<Vec<String>>()
    };
    assert_eq!(subscribes(SUBSCRIPTIONS), ["programs", "valset"]);
    assert!(subscribes(SUBSCRIPTIONS).is_empty());
    let another = "ducktape-industries/another";
    assert_eq!(subscribes(another), ["programs", "valset"]);
}

#[test]
fn as_it_begins_to_hear_release_reads_where_each_arrival_stands_since_it_heard_nothing_before() {
    let host = host();
    follow(&host, STABLE, false);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(NEW, Params::Kept)),
    )
    .unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    crate::state::HEARS.remove(&host.exec(base()));
    LIVE_CODE.set(NEW);
    run(&host, signed(HOLDER), Op::GoLatest { after: None }).unwrap();
    assert_eq!(stands(&host, 1), State::Landed);
}

#[test]
fn as_it_begins_to_hear_release_reads_every_newest_arrival_a_page_a_run() {
    let host = host();
    follow(&host, STABLE, false);
    let kept = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    fetched(&host);
    host.take_emitted();
    let rows = host.exec(base());
    let subjects = crate::rules::PAGE + 1;
    for n in 2..=subjects {
        let mut another = arrival(&host, 1);
        another.n = n;
        another.released.what = What::Program {
            name: format!("{BOARD}-{n}"),
            code: Code {
                blob: NEW,
                len: LEN,
            },
            params: Params::Kept,
        };
        crate::state::ARRIVALS.put(&rows, &n, &another);
        crate::state::LATEST.put(&rows, &another.released.what.subject(), &n);
    }
    crate::state::HEARS.remove(&rows);
    LIVE_CODE.set(NEW);
    run(&host, signed(HOLDER), Op::GoLatest { after: None }).unwrap();
    assert!((1..=subjects).all(|n| stands(&host, n) == State::Landed));
    let begins = |ran: &(u64, Vec<u8>)| matches!(decoded(&ran.1).unwrap(), Op::Hear { .. });
    assert_eq!(booked(&host).iter().filter(|ran| begins(ran)).count(), 2);
    run(&host, signed(HOLDER), Op::GoLatest { after: None }).unwrap();
    assert!(booked(&host).is_empty());
}

#[test]
fn a_web_app_the_vote_put_up_waits_no_more_whoever_asked_for_the_vote() {
    let host = host();
    follow(&host, STABLE, false);
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    assert_eq!(stands(&host, 1), State::Requesting);
    let serves = |archive| {
        let before = Some(SERVED);
        hears_adopted(&host, &Adopted::Web(Web { archive, before }));
    };
    serves(OTHER);
    assert_eq!(stands(&host, 1), State::Requesting);
    host.take_emitted();
    serves(NEW);
    assert_eq!(stands(&host, 1), State::Landed);
    let reports = sent_to(&host.take_emitted(), ATTRIBUTION);
    assert!(!reports.is_empty() && told(&reports).is_empty());
}

fn core(protocol: u64, node: BlobId, halo: BlobId) -> What {
    let code = |blob| Code { blob, len: LEN };
    let linux = release_protocol::Platform {
        name: "linux-x86_64".into(),
        node: code(node),
        halo: code(halo),
    };
    What::Core {
        protocol,
        platforms: vec![linux],
    }
}

fn voted(node: BlobId, halo: BlobId) -> Core {
    let binary = |blob| Binary { blob, len: LEN };
    let linux = Platform {
        name: "linux-x86_64".into(),
        node: binary(node),
        halo: binary(halo),
    };
    Core {
        version: IN_FORCE,
        platforms: vec![linux],
    }
}

#[test]
fn a_core_the_vote_chose_waits_no_more_and_another_one_leaves_it_waiting() {
    let host = host();
    follow(&host, STABLE, false);
    let sent = released(STABLE, core(IN_FORCE, NEW, OTHER));
    arrive(&host, &peer(THEIRS), sent).unwrap();
    assert_eq!(stands(&host, 1), State::Requesting);
    let runs = |node, halo| {
        hears_adopted(&host, &Adopted::Core(voted(node, halo)));
        stands(&host, 1)
    };
    assert_eq!(runs(NEW, LIVE), State::Requesting);
    assert_eq!(runs(NEW, OTHER), State::Landed);
}

#[test]
fn what_came_of_a_vote_on_a_programs_op_is_none_of_releases_and_is_heard_out() {
    let host = host();
    let end = VoteEnd {
        role: abi::role::PROGRAMS.to_owned(),
        op: vec![4],
        came: VoteCame::Applied,
    };
    release_hears(
        &host,
        announced("valset/vote/ab".to_owned(), "voted", abi::encode(&end)),
    );
}

fn a_core_comes(host: &MockHost, protocol: u64) {
    let sent = released(STABLE, core(protocol, NEW, LIVE));
    arrive(host, &peer(THEIRS), sent).unwrap();
    its_files_come(host);
    assert_eq!(stands(host, 1), State::ReadyToSet);
}

fn its_files_come(host: &MockHost) {
    let requests = sent_to(&host.take_emitted(), CROSSPOND).into_iter();
    let requests =
        requests.filter(|(_, op)| matches!(mock::told(op).unwrap(), Crosses::Request(_)));
    for ((seq, _), (request, blob)) in requests.zip([(77, NEW), (78, LIVE)]) {
        let output = abi::encode(&request);
        replied(host, seq, Outcome::Applied { output });
        assert_eq!(stands(host, 1), State::Requesting);
        let state = Carrying::Received;
        let carried = Carried {
            request: crosspond_trait::mock::numbered(request),
            blob,
            state,
        };
        let arrival = 1;
        run(host, from_crosspond(), Op::Carried { arrival, carried }).unwrap();
    }
}

fn asked_for_after_its_files_came(protocol: u64) -> Vec<valset_contract::Op> {
    let host = host();
    follow(&host, STABLE, true);
    a_core_comes(&host, protocol);
    assert!(told(&sent_to(&host.take_emitted(), ATTRIBUTION)).is_empty());
    together::hears_they_go_together(&host, "");
    together::asked_of_the_validators(&host)
}

#[test]
fn a_core_whose_files_are_here_has_the_validators_asked_for_their_votes() {
    let motion = Motion::CoreUpdate(valset_contract::Open::of(&CoreUpdate {
        previous: DECISIONS,
        platforms: voted(NEW, LIVE).platforms,
        source: Later(None),
    }));
    let note = released(STABLE, core(IN_FORCE, NEW, LIVE)).note;
    let ask = valset_contract::Op::Ask { motion, note };
    assert_eq!(asked_for_after_its_files_came(IN_FORCE), [ask]);
}

#[test]
fn nobody_is_asked_to_go_back_to_a_core_of_older_rules() {
    assert_eq!(asked_for_after_its_files_came(IN_FORCE - 1), []);
}

fn commit(byte: u8) -> BlobId {
    BlobId::Sha1([byte; 20])
}

fn built_from(byte: u8, release: Released) -> Released {
    let commit = abi::hex(commit(byte).digest());
    let source =
        format!("duck://duckpond-725bcad1/@ducktape-industries/forge/core/commit/{commit}");
    Released {
        source: Some(source),
        ..release
    }
}

/// The validators' computers say in turn which commit their core was built from, or that it names none, and
/// that it executes up to `protocol`. One past `commits` says nothing.
fn validators_run(commits: &[Option<u8>], protocol: u64) {
    let told = VALIDATORS.iter().zip(commits).map(|(key, byte)| Running {
        key: key.to_vec(),
        runs: Open::of(&Runs {
            commit: byte.map(commit),
            core: None,
            protocol,
            leaves: Later(None),
            went_back: Later(None),
            starts_again: Later(false),
            caught_up: Later(None),
        }),
    });
    RUNNING.set(told.collect());
}

#[test]
fn a_core_every_validator_runs_already_is_not_brought_though_no_vote_chose_it() {
    let [this, another] = [Some(5), Some(6)];
    for (commits, taken) in [
        (&[this, this][..], Taken::AlreadyHave),
        (&[this, another], Taken::Announced),
        (&[this, None], Taken::Announced),
        (&[this], Taken::Announced),
    ] {
        let host = host();
        follow(&host, STABLE, true);
        validators_run(commits, IN_FORCE);
        let sent = built_from(5, released(STABLE, core(IN_FORCE, NEW, LIVE)));
        assert_eq!(arrive(&host, &peer(THEIRS), sent), Ok(taken));
    }
}

/// A core built from commit 5 arrives where one validator runs it already and the other one another build,
/// of the commit and up to the rules that `runs` says.
fn a_core_comes_beside(host: &MockHost, runs: (Option<u8>, u64)) {
    let (commit, protocol) = runs;
    validators_run(&[Some(5), commit], protocol);
    let sent = built_from(5, released(STABLE, core(IN_FORCE + 1, NEW, LIVE)));
    arrive(host, &peer(THEIRS), Released { n: 3, ..sent }).unwrap();
}

/// Where its network is asked which release commit 6 is, it says that.
fn its_files_and_the_answer_come(host: &MockHost, was: Option<Vec<Issued>>) {
    its_files_come(host);
    if let Some(issued) = was {
        assert_eq!(stands(host, 1), State::Requesting);
        hears_of(host, commit(6), all_issued(issued));
    }
    assert_eq!(stands(host, 1), State::ReadyToSet);
    together::hears_they_go_together(host, "");
}

#[test]
fn a_core_is_asked_for_over_one_that_is_known_to_be_older() {
    let came_before = Some(vec![release_of(STABLE, 2)]);
    for (runs, was) in [
        ((Some(6), IN_FORCE), None),
        ((None, IN_FORCE), None),
        ((Some(6), IN_FORCE + 1), came_before),
    ] {
        let host = host();
        follow(&host, STABLE, true);
        a_core_comes_beside(&host, runs);
        its_files_and_the_answer_come(&host, was);
        let asked = together::asked_of_the_validators(&host);
        let asks_for_a_core = |op: &valset_contract::Op| {
            let valset_contract::Op::Ask { motion, .. } = op else {
                return false;
            };
            matches!(motion, Motion::CoreUpdate(_))
        };
        assert_eq!(asked.iter().filter(|op| asks_for_a_core(op)).count(), 1);
    }
}

#[test]
fn a_core_that_may_be_older_is_asked_for_by_nobody_and_tells_nobody() {
    let as_new = IN_FORCE + 1;
    for (runs, was, why_says) in [
        (
            (Some(6), as_new),
            Some(vec![release_of(STABLE, 4)]),
            "release 4 of its channel stable",
        ),
        (
            (Some(6), as_new),
            Some(Vec::new()),
            "never released what runs here",
        ),
        ((None, as_new), None, "doesn't say which commit"),
    ] {
        let host = host();
        follow(&host, STABLE, true);
        a_core_comes_beside(&host, runs);
        its_files_and_the_answer_come(&host, was);
        assert_eq!(together::told_and_not_asked(&host), []);
        let State::Review { why, .. } = stands(&host, 1) else {
            panic!("{:?}", stands(&host, 1));
        };
        assert!(why.contains(why_says), "{why}");
        let refused = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
        assert!(refused.message.contains(&why), "{}", refused.message);
        assert_eq!(together::told_and_not_asked(&host), []);
    }
}

#[test]
fn a_core_the_validators_came_to_run_while_it_waited_is_asked_for_by_nobody() {
    let host = host();
    follow(&host, STABLE, true);
    a_core_comes_beside(&host, (Some(6), IN_FORCE));
    its_files_come(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    validators_run(&[Some(5), Some(5)], IN_FORCE + 1);
    together::hears_they_go_together(&host, "");
    assert_eq!(together::asked_of_the_validators(&host), []);
    assert_eq!(stands(&host, 1), State::Landed);
}

#[test]
fn a_go_said_before_a_core_was_here_ends_as_it_turns_out_that_it_may_be_older() {
    let host = host();
    follow(&host, STABLE, true);
    a_core_comes_beside(&host, (None, IN_FORCE + 1));
    run(&host, signed(RING), Op::Withdraw { arrival: 1 }).unwrap();
    assert_eq!(stands(&host, 1), State::Withdrawn);
    host.take_emitted();
    let go = Env {
        cause: ::program::Cause::Call { ticket: 7 },
        ..signed(RING)
    };
    run(&host, go, Op::Go { arrival: 1 }).unwrap();
    its_files_and_the_answer_come(&host, None);
    let State::Review { why, .. } = stands(&host, 1) else {
        panic!("{:?}", stands(&host, 1));
    };
    let ends = sent_to(&host.take_emitted(), "awaits").into_iter();
    let ends = ends.filter_map(|(_, op)| match decoded(&op).unwrap() {
        awaits_contract::Op::End { outcome, .. } => Some(outcome),
        _ => None,
    });
    let [ended] = ends.collect::<Vec<_>>().try_into().unwrap();
    assert_eq!(ended.went, awaits_contract::WorkWent::Failed);
    assert!(ended.said.contains(&why), "{}", ended.said);
}

#[test]
fn a_core_is_published_with_its_commit_and_its_publisher_tells_which_release_a_commit_is() {
    let host = host();
    let publishes = |source| Op::Publish {
        channel: STABLE.into(),
        what: core(IN_FORCE, PUBLISHED, LIVE),
        note: "Computers start faster.".into(),
        source,
        tag: None,
    };
    let nameless = Some("duck://duckpond-725bcad1/@ducktape-industries/forge/core".to_owned());
    for source in [None, nameless] {
        let refused = run(&host, signed(HOLDER), publishes(source)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
        assert!(refused.message.contains("/commit/"), "{}", refused.message);
    }
    let source = built_from(5, released(STABLE, core(IN_FORCE, PUBLISHED, LIVE))).source;
    run(&host, signed(HOLDER), publishes(source)).unwrap();
    let asked = host.attempt(|| {
        let ctx = &host.exec(delivered());
        let codes = vec![commit(5), commit(6)];
        <Release as release_protocol::Release>::origins(ctx, &peer(THEIRS), codes)
    });
    assert_eq!(asked, Ok(vec![vec![release_of(STABLE, 1)], Vec::new()]));
}

#[test]
fn a_core_the_network_voted_already_is_not_brought_again() {
    let host = host();
    follow(&host, STABLE, true);
    VOTED_CORE.set(Some(voted(NEW, OTHER)));
    let sent = || released(STABLE, core(IN_FORCE, NEW, OTHER));
    let taken = arrive(&host, &peer(THEIRS), sent()).unwrap();
    assert_eq!(taken, Taken::AlreadyHave);
    VOTED_CORE.set(Some(voted(NEW, LIVE)));
    let taken = arrive(&host, &peer(THEIRS), Released { n: 2, ..sent() }).unwrap();
    assert_eq!(taken, Taken::Announced);
}

#[test]
fn release_needs_no_program_by_name_and_its_notices_name_no_page() {
    assert!(<Release as Program>::REQUIRES.programs.is_empty());
    let host = host();
    follow(&host, STABLE, false);
    arrive(&host, &peer(THEIRS), released(STABLE, web(NEW))).unwrap();
    fetched(&host);
    let waits_for_the_vote = worded(&host, 1).unwrap();
    let changed = released(STABLE, chat(NEW, Params::Changed));
    arrive(&host, &peer(THEIRS), changed).unwrap();
    fetched_at(&host, 2, NEW);
    let waits_for_a_person = worded(&host, 2).unwrap();
    for words in [waits_for_the_vote, waits_for_a_person] {
        assert!(!words.body.contains("Apps"), "{}", words.body);
    }
}

#[test]
fn bytes_that_cannot_be_kept_fail_the_arrival_and_say_so() {
    let host = host();
    follow(&host, STABLE, true);
    let unheld = released(STABLE, chat(OTHER, Params::Kept));
    arrive(&host, &peer(THEIRS), unheld).unwrap();
    fetched_as(&host, OTHER);
    let State::Failed { why } = stands(&host, 1) else {
        panic!("{:?}", stands(&host, 1));
    };
    assert!(why.contains("could not be kept"), "{why}");
    assert!(!arrival(&host, 1).fetches[0].held);
}

#[test]
fn latest_answers_each_subjects_newest_arrival() {
    let host = host();
    follow(&host, STABLE, false);
    let arrivals = [chat(NEW, Params::Kept), board(NEW)];
    for (n, what) in (1..).zip(arrivals) {
        arrive(&host, &peer(THEIRS), released(STABLE, what)).unwrap();
        fetched_at(&host, n, NEW);
        host.take_emitted();
    }
    let newer = released(STABLE, chat(BREAKS, Params::Kept));
    arrive(&host, &peer(THEIRS), newer).unwrap();
    run(&host, signed(RING), Op::Withdraw { arrival: 3 }).unwrap();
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
            (3, State::Withdrawn, true, gives),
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
    assert_eq!(set_sent(&host), Some(new_code(CHAT, NEW)));
    run(&host, own_run(), Op::Judge { arrival: 1 }).unwrap();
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
    let notes = Change::SetView(programs::View {
        name: NOTES.into(),
        view: NEW,
    });
    assert_eq!(set_sent(&host), Some(set_after(notes, &[])));
}

fn notes_view_arrives(host: &MockHost, blob: BlobId) {
    MAY_UPDATE.set(true);
    follow(host, STABLE, true);
    let view = What::View {
        name: NOTES.into(),
        code: Code { blob, len: LEN },
    };
    arrive(host, &peer(THEIRS), released(STABLE, view)).unwrap();
    fetched_as(host, blob);
}

fn notes_view(view: BlobId) -> Change {
    Change::SetView(programs::View {
        name: NOTES.into(),
        view,
    })
}

#[test]
fn a_view_that_asks_an_app_for_what_the_one_here_does_not_know_waits_for_that_apps_update() {
    let host = host();
    notes_view_arrives(&host, VIEW_ASKS_NEWER_CHAT);
    let State::Review { why, .. } = arrival(&host, 1).state else {
        panic!("{:?}", arrival(&host, 1).state);
    };
    assert!(why.contains(CHAT), "{why}");
    assert_eq!(set_sent(&host), None);
}

#[test]
fn a_view_lands_after_the_app_it_asks_where_that_apps_update_is_to_land() {
    let host = host();
    WAITING.set(Some((base().height + programs::NOTICE, BREAKS, HOLDER)));
    notes_view_arrives(&host, VIEW_ASKS_NEWER_CHAT);
    let after_chat = set_after(notes_view(VIEW_ASKS_NEWER_CHAT), &[CHAT]);
    assert_eq!(set_sent(&host), Some(after_chat));
}

#[test]
fn a_view_that_asks_what_the_app_here_knows_or_an_app_that_is_not_here_or_says_nothing_is_set() {
    for blob in [VIEW_ASKS_KNOWN_CHAT, VIEW_ASKS_GONE, VIEW_FROM_BEFORE] {
        let host = host();
        notes_view_arrives(&host, blob);
        assert_eq!(set_sent(&host), Some(set_after(notes_view(blob), &[])));
    }
}

#[test]
fn go_latest_says_go_to_each_waiting_newest_arrival_the_sender_answers() {
    let host = host();
    follow(&host, STABLE, false);
    for (arrival, what) in (1..).zip([chat(NEW, Params::Kept), web(NEW)]) {
        arrive(&host, &peer(THEIRS), released(STABLE, what)).unwrap();
        run(&host, signed(RING), Op::Withdraw { arrival }).unwrap();
    }
    host.take_emitted();
    run(&host, signed(STRANGER), Op::GoLatest { after: None }).unwrap();
    assert_eq!(
        abi::decode::<Option<String>>(&host.take_output()).unwrap(),
        None
    );
    assert_eq!(stands(&host, 1), State::Withdrawn);
    assert_eq!(stands(&host, 2), State::Withdrawn);
    assert!(host.take_emitted().is_empty());
    run(&host, signed(RING), Op::GoLatest { after: None }).unwrap();
    assert_eq!(
        abi::decode::<Option<String>>(&host.take_output()).unwrap(),
        None
    );
    assert_eq!(stands(&host, 1), State::Requesting);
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
    assert_eq!(
        arrival(&host, 1).fetches[0].request,
        Some(crosspond_trait::mock::numbered(77))
    );
    let why = "the other end holds none of it".to_owned();
    let carried = Carried {
        request: crosspond_trait::mock::numbered(77),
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
    MAY_UPDATE.set(true);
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
    assert_eq!(
        alerts(&host.take_emitted()),
        0,
        "its channel may bring that"
    );
    together::hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(alerts(&host.take_emitted()), 1);
}

#[test]
fn a_release_that_waits_for_another_leaves_it_to_that_one_to_tell_what_keeps_it_out() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    together::arrives(&host, 1, board(CALLS_NEWER_CHAT), CALLS_NEWER_CHAT);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    assert_eq!(alerts(&host.take_emitted()), 0);
    together::arrives(&host, 2, chat(BREAKS, Params::Kept), BREAKS);
    assert_eq!(alerts(&host.take_emitted()), 1, "of chat alone");
    together::hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(alerts(&host.take_emitted()), 0);
}

#[test]
fn a_release_whose_callee_was_updated_and_still_does_not_fit_is_told_of_as_that_lands() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    together::arrives(&host, 1, board(CALLS_NEWER_CHAT), CALLS_NEWER_CHAT);
    together::arrives(&host, 2, chat(NEW, Params::Kept), NEW);
    let sent = host.take_emitted();
    assert_eq!(alerts(&sent), 0);
    let (seq, set) = sent_to(&sent, "programs").remove(0);
    let at = took(&host, seq, &set);
    assert_eq!(stands(&host, 2), State::Scheduled { at });
    together::hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(alerts(&host.take_emitted()), 0, "chat is to land");
    chat_ends(&host, (at, NEW), None);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    assert_eq!(alerts(&host.take_emitted()), 1);
}

#[test]
fn a_release_built_before_a_program_it_calls_answered_one_more_query_is_set() {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, board(CALLS_OLDER_CHAT)),
    )
    .unwrap();
    fetched_as(&host, CALLS_OLDER_CHAT);
    assert_eq!(stands(&host, 1), State::Held);
    assert_eq!(set_sent(&host), Some(new_code(BOARD, CALLS_OLDER_CHAT)));
}

#[test]
fn a_release_calling_what_runs_nowhere_here_or_naming_no_calls_is_held_for_review() {
    let unfilled = "fills the role gone has to run here first";
    for (code, wanted) in [
        (CALLS_GONE, GONE),
        (CALLS_GONE, unfilled),
        (NEEDS_GONE, GONE),
        (NEEDS_GONE, unfilled),
        (NEEDS_ROLE_GONE, unfilled),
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
        let emitted = host.take_emitted();
        assert!(sent_to(&emitted, "programs").is_empty());
        let is_a_persons = code == UNCALLED;
        assert_eq!(alerts(&emitted), usize::from(is_a_persons));
        together::hears_they_go_together(&host, "Rooms open faster.");
        let is_told_now = usize::from(!is_a_persons);
        assert_eq!(alerts(&host.take_emitted()), is_told_now);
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
    WAITING.set(Some((base().height + programs::NOTICE, BREAKS, HOLDER)));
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
    assert_eq!(set_sent(&host), Some(new_code(BOARD, NEW)));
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

fn vote(role: &str, op: &impl borsh::BorshSerialize) -> Motion {
    Motion::Role {
        role: role.to_owned(),
        op: abi::encode(op),
    }
}

fn lets_release_update() -> Motion {
    let lets_it = programs::Op::LetUpdate {
        account: OWN,
        may: true,
    };
    vote(abi::role::PROGRAMS, &lets_it)
}

fn hands_over(refused: &Error) -> (Vec<AccountNumber>, Unsigned) {
    let asked = base().asked_in(&refused.message).expect("who is to sign");
    (asked.signers, asked.what)
}

#[test]
fn whoever_votes_is_asked_to_let_release_install_as_a_channel_turns_automatic() {
    let asked_of_the_voters = |host: &MockHost| -> Vec<Motion> {
        let sent = sent_to(&host.take_emitted(), "valset").into_iter();
        let ops = sent.map(|(_, op)| decoded::<valset_contract::Op>(&op).unwrap());
        ops.map(|op| match op {
            valset_contract::Op::Ask { motion, .. } => motion,
            other => panic!("{other:?}"),
        })
        .collect()
    };
    let host = host();
    follow(&host, STABLE, false);
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    assert_eq!(asked_of_the_voters(&host), [lets_release_update()]);
    run(&host, signed(HOLDER), settings(true, HOLDER)).unwrap();
    assert_eq!(asked_of_the_voters(&host), [], "it was on already");
    MAY_UPDATE.set(true);
    follow(&host, BETA, true);
    assert_eq!(asked_of_the_voters(&host), [], "release is let already");
}

#[test]
fn a_channel_nobody_but_the_vote_turns_automatic_is_refused_with_the_vote_that_does() {
    let host = host();
    let begins = Op::Follow {
        link: LINK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    let its_vote = Unsigned::AsVoteOf(release_protocol::Op::ROLE.to_owned());
    let its_second = "a second vote lets release update what runs";
    let refused = run(&host, signed(STRANGER), begins).unwrap_err();
    assert_eq!(hands_over(&refused), (Vec::new(), its_vote.clone()));
    assert!(refused.message.contains(its_second), "{refused}");
    follow(&host, STABLE, false);
    let refused = run(&host, signed(STRANGER), settings(true, RING)).unwrap_err();
    assert_eq!(hands_over(&refused), (Vec::new(), its_vote.clone()));
    MAY_UPDATE.set(true);
    let refused = run(&host, signed(STRANGER), settings(true, RING)).unwrap_err();
    assert_eq!(hands_over(&refused), (Vec::new(), its_vote));
    assert!(!refused.message.contains(its_second), "{refused}");
}

#[test]
fn a_go_for_what_the_vote_holds_hands_over_its_set_as_a_vote_of_each_voter() {
    let host = host();
    follow(&host, STABLE, false);
    HELD_BY_THE_VOTE.set(true);
    arrive(&host, &peer(THEIRS), released(STABLE, board(NEW))).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    let refused = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
    let set = programs::Op::ScheduleOverIn {
        blocks: programs::NOTICE,
        change: sets(BOARD, NEW),
        expected: Some(LIVE),
    };
    let voted = Unsigned::VoteInstead {
        role: abi::role::PROGRAMS.to_owned(),
        op: abi::encode(&set),
    };
    assert_eq!(hands_over(&refused), (Vec::new(), voted));
}

#[test]
fn what_a_vote_would_be_refused_for_is_refused_before_anyone_is_asked_to_vote() {
    let host = host();
    let nobodys = settings(true, RING);
    let refused = run(&host, signed(STRANGER), nobodys).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND, "it is not followed");
    follow(&host, STABLE, false);
    for sender in [signed(STRANGER), by_the_vote()] {
        let refused = run(&host, sender, settings(true, 0)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "account 0 is nobody");
    }
    assert_eq!(followed_here(&host), [(false, Some(RING))]);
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
fn an_edit_of_one_setting_leaves_the_other_as_it_stands() {
    let host = host();
    follow(&host, STABLE, false);
    let edit = |auto, ring| Op::SettingsEdit {
        link: LINK,
        channel: STABLE.into(),
        auto,
        ring,
    };
    let refused = run(&host, signed(HOLDER), edit(Some(true), None)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    run(&host, by_the_vote(), edit(Some(true), None)).unwrap();
    assert_eq!(followed_here(&host), [(true, Some(RING))]);
    let rings = |account| edit(None, Some(crate::Ring::Account(account)));
    run(&host, signed(HOLDER), rings(HOLDER)).unwrap();
    assert_eq!(followed_here(&host), [(true, Some(HOLDER))]);
    let refused = run(&host, signed(HOLDER), rings(0)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    run(&host, signed(HOLDER), edit(None, Some(crate::Ring::Nobody))).unwrap();
    assert_eq!(followed_here(&host), [(true, None)]);
    run(&host, signed(HOLDER), edit(Some(false), None)).unwrap();
    assert_eq!(followed_here(&host), [(false, None)]);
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
    was_released(&host.exec(base()), LINK, STABLE, LIVE);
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
    for sender in [RING, STRANGER] {
        let refused = run(&host, signed(sender), Op::Go { arrival: 1 }).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        let whose = format!("{BOARD} is for account {HOLDER} to change");
        assert!(refused.message.contains(&whose), "{}", refused.message);
        let set = programs::Op::ScheduleOverIn {
            blocks: programs::NOTICE,
            change: sets(BOARD, NEW),
            expected: Some(LIVE),
        };
        let set = Unsigned::Instead {
            program: "programs".to_owned(),
            ops: vec![abi::encode(&set)],
        };
        assert_eq!(hands_over(&refused), (vec![HOLDER], set));
    }
    run(&host, signed(RING), Op::GoLatest { after: None }).unwrap();
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(set_sent(&host), None);
}

fn is_held_until_chats_own_update_is_scheduled(caller_of_chat: BlobId) {
    let host = host();
    MAY_UPDATE.set(true);
    follow(&host, STABLE, true);
    let caller = released(STABLE, board(caller_of_chat));
    arrive(&host, &peer(THEIRS), caller).unwrap();
    fetched_at(&host, 1, caller_of_chat);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    let callee = released(STABLE, chat(BREAKS, Params::Kept));
    arrive(&host, &peer(THEIRS), callee).unwrap();
    fetched_at(&host, 2, BREAKS);
    host.take_emitted();
    run(&host, signed(RING), Op::Go { arrival: 2 }).unwrap();
    takes_the_set(&host);
    chat_is_scheduled(&host, BREAKS, OWN);
    assert_eq!(stands(&host, 1), State::Held);
    let after_chat = set_after(sets(BOARD, caller_of_chat), &[CHAT]);
    assert_eq!(set_sent(&host), Some(after_chat));
}

#[test]
fn a_release_held_for_its_callee_is_set_once_that_callees_own_update_is_scheduled() {
    is_held_until_chats_own_update_is_scheduled(CALLS_NEWER_CHAT);
}

#[test]
fn a_release_held_for_whom_its_view_asks_is_set_once_that_ones_own_update_is_scheduled() {
    is_held_until_chats_own_update_is_scheduled(SCREEN_ASKS_NEWER_CHAT);
}

fn arrives_over_code_of_no_known_release(host: &MockHost, auto: bool) {
    follow(host, STABLE, auto);
    let live = (LINK, abi::encode(&LIVE));
    crate::state::ORIGINS.remove(&host.exec(base()), &live);
    let third = numbered(3, chat(NEW, Params::Kept));
    arrive(host, &peer(THEIRS), third).unwrap();
    let emitted = host.borrow().emissions.clone().into_iter();
    let emitted: Vec<_> = emitted.map(|message| Emitted { message }).collect();
    let sent = sent_to(&emitted, CROSSPOND).into_iter();
    let sent = sent.map(|(_, payload)| mock::told(&payload).unwrap());
    let asks = sent.filter(|op| matches!(op, Crosses::Send(Packet { .. })));
    assert_eq!(asks.count(), 1);
    fetched(host);
    assert_eq!(stands(host, 1), State::Requesting);
}

fn hears_of_the_live_code(host: &MockHost, result: Result<Vec<u8>, abi::Refusal>) {
    hears_of(host, LIVE, result);
}

fn hears_of(host: &MockHost, code: BlobId, result: Result<Vec<u8>, abi::Refusal>) {
    let delivery = Delivery {
        to: LINK,
        seq: 1,
        result,
    };
    let told = Op::OriginTold {
        arrival: 1,
        code,
        delivery,
    };
    host.take_emitted();
    run(host, from_crosspond(), told).unwrap();
}

fn all_issued(issued: Vec<Issued>) -> Result<Vec<u8>, abi::Refusal> {
    Ok(abi::encode(&Answer::Origins(vec![issued])))
}

fn issued(channel: &str, n: u64) -> Result<Vec<u8>, abi::Refusal> {
    all_issued(vec![release_of(channel, n)])
}

#[test]
fn an_automatic_release_is_set_once_its_network_says_the_code_it_replaces_is_an_older_one() {
    let host = host();
    arrives_over_code_of_no_known_release(&host, true);
    let on_two = vec![release_of(BETA, 9), release_of(STABLE, 2)];
    hears_of_the_live_code(&host, all_issued(on_two));
    assert_eq!(set_sent(&host), Some(new_code(CHAT, NEW)));
}

#[test]
fn an_automatic_release_a_person_undid_waits_for_a_persons_go() {
    for (undone, goes_in) in [(OTHER, true), (NEW, false)] {
        UNDONE.set(Some(undone));
        let host = host();
        arrives_over_code_of_no_known_release(&host, true);
        hears_of_the_live_code(&host, issued(STABLE, 2));
        let sent = set_sent(&host);
        assert_eq!(sent.is_some(), goes_in);
        if goes_in {
            continue;
        }
        let State::Review { why, .. } = stands(&host, 1) else {
            panic!("{:?}", stands(&host, 1));
        };
        assert!(why.contains("It was undone here"), "{why}");
        run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
        assert_eq!(set_sent(&host), Some(new_code(CHAT, NEW)));
    }
}

#[test]
fn an_automatic_release_nobody_knows_to_be_newer_waits_for_a_persons_go() {
    let never = all_issued(Vec::new());
    let closed = Err(abi::Refusal::new("wrong_state", "the link closed"));
    for (said, why_says) in [
        (never, "never released what runs here"),
        (issued(BETA, 1), "release 1 of its channel beta"),
        (issued(STABLE, 4), "release 4 of its channel stable"),
        (closed, "the link closed"),
    ] {
        let host = host();
        arrives_over_code_of_no_known_release(&host, true);
        hears_of_the_live_code(&host, said);
        let State::Review { why, over } = stands(&host, 1) else {
            panic!("{:?}", stands(&host, 1));
        };
        assert_eq!(over, LIVE);
        assert!(why.contains(why_says), "{why}");
        assert_eq!(set_sent(&host), None);
        run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
        assert_eq!(set_sent(&host), Some(new_code(CHAT, NEW)));
    }
}

#[test]
fn with_auto_off_a_page_reads_what_the_code_that_runs_is_once_the_release_waits() {
    let host = host();
    arrives_over_code_of_no_known_release(&host, false);
    hears_of_the_live_code(&host, issued(BETA, 1));
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    let asked = Query::Origins {
        link: LINK,
        codes: vec![LIVE, NEW, OTHER],
    };
    let released = |channel: &str, n| Some(Origin::Released(vec![release_of(channel, n)]));
    match Release::query(&host.query(base()), asked).unwrap() {
        Reply::Origins(said) => {
            assert_eq!(said, [released(BETA, 1), released(STABLE, 3), None]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_network_that_reads_no_such_question_leaves_the_order_to_a_person() {
    let host = host();
    let follow = Op::Follow {
        link: OLDER_LINK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    run(&host, by_the_vote(), follow).unwrap();
    host.take_emitted();
    let release = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &over(OLDER_LINK), release).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::Requesting);
    let unread = abi::Refusal::new("unsupported", "it speaks no version with this op");
    hears_of_the_live_code(&host, Err(unread));
    let State::Review { why, .. } = stands(&host, 1) else {
        panic!("{:?}", stands(&host, 1));
    };
    assert!(why.contains("does not say whether it released"), "{why}");
}

type Issues = Result<Vec<Vec<Issued>>, Error>;

fn is_asked_of_published_and_live(host: &MockHost, by: &Peer) -> Issues {
    let codes = vec![PUBLISHED, LIVE];
    host.attempt(|| {
        <Release as release_protocol::Release>::origins(&host.exec(delivered()), by, codes)
    })
}

fn publishes_on_both(host: &MockHost) -> Issues {
    for channel in [STABLE, BETA] {
        publish_in(host, channel, HOLDER, PUBLISHED).unwrap();
    }
    let on_both = vec![release_of(BETA, 1), release_of(STABLE, 1)];
    Ok(vec![on_both, Vec::new()])
}

#[test]
fn a_publisher_says_which_release_of_its_own_a_code_is() {
    let host = host();
    let said = publishes_on_both(&host);
    assert_eq!(is_asked_of_published_and_live(&host, &peer(THEIRS)), said);
}

#[test]
fn a_publisher_says_nothing_of_a_code_until_what_its_earlier_builds_released_is_listed() {
    let host = host();
    let said = publishes_on_both(&host);
    let rows = host.exec(base());
    for (code, _) in crate::state::ISSUED.all(&rows).unwrap() {
        crate::state::ISSUED.remove(&rows, &code);
    }
    moves::begin_again(
        &rows,
        crate::upgrade::MOVES,
        crate::upgrade::CODES_BY_CHANNEL,
    );
    let refused = is_asked_of_published_and_live(&host, &peer(THEIRS)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    moves::walked(|| host.exec(base()), crate::upgrade::MOVES);
    assert_eq!(is_asked_of_published_and_live(&host, &peer(THEIRS)), said);
}

#[test]
fn a_go_puts_a_release_in_that_has_yet_to_hear_what_it_replaces() {
    let host = host();
    arrives_over_code_of_no_known_release(&host, true);
    host.take_emitted();
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(set_sent(&host), Some(new_code(CHAT, NEW)));
    hears_of_the_live_code(&host, issued(STABLE, 4));
    assert_eq!(set_sent(&host), None);
}

#[test]
fn a_go_held_for_a_callee_is_carried_out_once_that_callees_own_update_is_scheduled() {
    let host = host();
    UNDONE.set(Some(CALLS_NEWER_BOARD_ROLE));
    follow(&host, STABLE, true);
    let caller = released(STABLE, chat(CALLS_NEWER_BOARD_ROLE, Params::Kept));
    arrive(&host, &peer(THEIRS), caller).unwrap();
    run(&host, signed(RING), Op::Withdraw { arrival: 1 }).unwrap();
    host.take_emitted();
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    fetched_as(&host, CALLS_NEWER_BOARD_ROLE);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    host.take_emitted();
    BOARD_CODE.set(Some(BREAKS));
    let pending = programs::Pending {
        height: base().height + programs::NOTICE,
        change: sets(BOARD, BREAKS),
        by: Some(HOLDER),
    };
    let scheduled = programs_says(BOARD, SCHEDULED_KIND, abi::encode(&pending));
    release_hears(&host, scheduled);
    let set = new_code(CHAT, CALLS_NEWER_BOARD_ROLE);
    assert_eq!(set_sent(&host), Some(set));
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

fn told_in(emitted: &[Emitted]) -> Vec<protocol::Version> {
    sent_to(emitted, CROSSPOND)
        .iter()
        .filter_map(|(_, payload)| match mock::told(payload).unwrap() {
            Crosses::Send(Packet { op, .. }) => {
                Some(decoded::<protocol::Envelope>(&op).unwrap().version)
            }
            _ => None,
        })
        .collect()
}

fn told_links(host: &MockHost) -> Vec<u64> {
    sent_to(&host.take_emitted(), CROSSPOND)
        .iter()
        .filter_map(|(_, payload)| match mock::told(payload).unwrap() {
            Crosses::Send(Packet { to, .. }) => Some(to),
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
        .filter_map(|(_, payload)| match mock::told(payload).unwrap() {
            Crosses::Send(Packet { to, told, .. }) => Some((to, told)),
            _ => None,
        });
    for ((to, told), result) in tolds.zip(results) {
        comes_back(&host, to, told.expect("the answer is asked for"), result);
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
fn a_web_app_is_told_to_each_follower_in_a_version_that_has_a_word_for_it() {
    let host = host();
    let older = Peer {
        link: OLDER_LINK,
        version: release_protocol::Op::VERSIONS[0],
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
            .map(|(_, payload)| match mock::told(payload).unwrap() {
                Crosses::Offer { link, .. } => link,
                Crosses::Send(Packet { to, .. }) => to,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    let versions = release_protocol::Op::VERSIONS;
    let newest = *versions.last().unwrap();
    let first_with_web = versions[1];
    let web_is_told = host.take_emitted();
    let to_both = [LINK, LINK, OLDER_LINK, OLDER_LINK];
    assert_eq!(told_links(&web_is_told), to_both);
    assert_eq!(told_in(&web_is_told), [newest, first_with_web]);
    each_answers(&host, &web_is_told);
    publish(&host, HOLDER, PUBLISHED).unwrap();
    let program_is_told = host.take_emitted();
    assert_eq!(told_links(&program_is_told), to_both);
    assert_eq!(told_in(&program_is_told), [newest, versions[0]]);
    each_answers(&host, &program_is_told);
    followed(&host, &older).unwrap();
    assert_eq!(told_links(&host.take_emitted()), [OLDER_LINK; 4]);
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
    assert!(told(&sent_to(&emitted, ATTRIBUTION)).is_empty());
}

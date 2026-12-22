//! The page over a fake host: a pack whose identity calls the crosspond it was built with, on a
//! network that runs the old of both, and release's arrivals on one that runs release.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use borsh::schema::BorshSchemaContainer;
use program::schema::{CALLS_SECTION, Callee, Calls, Interface};
use programs::{Change, Holder, NOTICE, Op, PageResponse, Pending, Programs, Scheduled};
use release::Release;
use valset::protocol::{Founding, Start};
use valset::{Motion, Valset};
use view::methods::catalog::{CatalogPage, Offered};
use view::methods::{
    BlobSection, ChainCatalog, ChainHeads, Head, HostSession, OpCatalogPut, Sectioned, Session,
    Submit,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use crate::Updates;

const CROSSPOND: &str = "ducktape-industries/crosspond";
const HEIGHT: u64 = 10;
const LIVE: u8 = 1;
const IDENTITY: u8 = 11;
const NEW_CROSSPOND: u8 = 12;

mod old {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Carry,
    }
}

mod new {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Carry,
        CarryEveryNetwork,
    }
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum Asks {
    Links,
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum Answers {
    Links(u64),
}

fn interface<O: borsh::BorshSchema>() -> Vec<u8> {
    borsh::to_vec(&BorshSchemaContainer::for_type::<
        Interface<O, Asks, Answers, ()>,
    >())
    .unwrap()
}

fn blob(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha256([byte; 32])
}

fn code(byte: u8) -> String {
    schedule_view::code_id(&blob(byte))
}

fn offered(id: &str, title: &str, byte: u8) -> Offered {
    Offered {
        id: id.to_owned(),
        title: title.to_owned(),
        summary: format!("{title} summary"),
        code: code(byte),
        code_len: 9,
        ..Offered::default()
    }
}

fn section(identity_calls: bool, code_asked: &str, name: &str) -> Vec<u8> {
    let runs_the_old = code_asked == code(LIVE);
    if name != CALLS_SECTION {
        return match runs_the_old {
            true => interface::<old::Op>(),
            false => interface::<new::Op>(),
        };
    }
    let mut calls = Calls::new();
    let calls_crosspond = identity_calls && code_asked == code(IDENTITY);
    if calls_crosspond {
        calls.push((
            Callee::Program(CROSSPOND.to_owned()),
            interface::<new::Op>(),
        ));
    }
    borsh::to_vec(&calls).unwrap()
}

fn receipt(program: &str, outcome: Outcome, nested: Vec<Receipt>) -> Receipt {
    Receipt {
        program: program.into(),
        outcome,
        events: vec![],
        nested,
    }
}

fn enacted() -> Receipt {
    let done = || Outcome::Applied { output: vec![] };
    let output = abi::encode(&valset::Voted::Enacted);
    let nested = vec![
        receipt(programs::PROGRAM, done(), vec![]),
        receipt(valset::PROGRAM, done(), vec![]),
    ];
    receipt(valset::PROGRAM, Outcome::Applied { output }, nested)
}

fn landed(receipt: Receipt) -> Located {
    Located {
        tx: Tx {
            target: receipt.program.clone(),
            receipt: Some(receipt),
            ..Tx::default()
        },
        ..Located::default()
    }
}

struct Network {
    height: Rc<Cell<u64>>,
    protocol: u64,
    voice: bool,
    needed: u64,
    motions: Vec<valset::Pending>,
    waiting: Vec<Pending>,
    programs_refuses_one: bool,
    crosspond_offered: u8,
    touch: bool,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            height: Rc::new(Cell::new(HEIGHT)),
            protocol: abi::bulk::VERSION,
            voice: true,
            needed: 1,
            motions: Vec::new(),
            waiting: Vec::new(),
            programs_refuses_one: false,
            crosspond_offered: NEW_CROSSPOND,
            touch: false,
        }
    }
}

type Waiting = Rc<RefCell<Vec<Pending>>>;

fn takes(waiting: &Waiting, op: Op, by: Option<u64>) {
    match op {
        Op::ScheduleOver { scheduled, .. } => waiting.borrow_mut().push(Pending {
            height: scheduled.height,
            change: scheduled.change,
            by,
        }),
        Op::Cancel { program, .. } => waiting
            .borrow_mut()
            .retain(|pending| pending.change.program() != program),
        other => panic!("unexpected op: {other:?}"),
    }
}

fn catalog(cx: &TestAppContext, crosspond_offered: u8) {
    cx.host().handle::<ChainCatalog>(move |_| {
        Ok(CatalogPage {
            offered: vec![
                offered("identity", "Accounts", IDENTITY),
                offered(CROSSPOND, "Crosspond", crosspond_offered),
                offered("files", "Files", LIVE),
            ],
            next: None,
        })
    });
}

fn entry(program: &str, params: u8) -> programs::Entry {
    programs::Entry {
        program: program.into(),
        code: blob(LIVE),
        params: vec![params],
    }
}

fn programs_answer(
    cx: &TestAppContext,
    height: Rc<Cell<u64>>,
    runs: Vec<programs::Entry>,
    waiting: Waiting,
) {
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: height.get(),
                programs: runs.clone(),
                views: Vec::new(),
            },
            programs::Query::Scheduled { .. } => programs::Reply::Scheduled(PageResponse {
                height: HEIGHT,
                items: waiting.borrow().clone(),
                next: None,
            }),
            programs::Query::Roles => {
                programs::Reply::Roles([("identity", "identity")].into_iter().collect())
            }
            programs::Query::Owner(name) => programs::Reply::Owner {
                height: HEIGHT,
                holder: Some(match name.as_str() {
                    CROSSPOND => Holder::Account(21),
                    _ => Holder::Vote,
                }),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn valset_answers(
    cx: &TestAppContext,
    protocol: u64,
    voice: bool,
    needed: u64,
    motions: Vec<valset::Pending>,
) {
    cx.host().handle::<Asked<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Voices { .. } => valset::Reply::Voices(match voice {
                true => vec![vec![9; 32]],
                false => Vec::new(),
            }),
            valset::Query::Motions { .. } => valset::Reply::Motions {
                needed,
                page: PageResponse {
                    height: HEIGHT,
                    items: motions.clone(),
                    next: None,
                },
            },
            valset::Query::ProtocolStart => {
                valset::Reply::ProtocolStart(Some(Start::Created(Founding {
                    genesis: [0; 32],
                    epoch_length: 64,
                    version: protocol,
                })))
            }
            valset::Query::Upgrades { .. } => valset::Reply::Upgrades(PageResponse {
                height: HEIGHT,
                items: Vec::new(),
                next: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn opened(cx: &mut TestAppContext, touch: bool) {
    let session = cx.host().stream::<HostSession>();
    cx.open::<Updates>();
    session.send(Session {
        connected: true,
        signer: "ab".into(),
        account: Some(21),
        ..Session::default()
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
}

fn network(network: Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let waiting = Rc::new(RefCell::new(network.waiting));
    catalog(&cx, network.crosspond_offered);
    let runs = vec![entry("identity", 5), entry(CROSSPOND, 6), entry("files", 7)];
    programs_answer(&cx, network.height, runs, waiting.clone());
    valset_answers(
        &cx,
        network.protocol,
        network.voice,
        network.needed,
        network.motions,
    );
    cx.host().handle::<OpCatalogPut>(|_| Ok(()));
    cx.host().handle::<BlobSection>(|ask| {
        Ok(Some(Sectioned {
            section: Some(section(true, &ask.id, &ask.name)),
        }))
    });
    let held = waiting.clone();
    cx.host().handle::<Submit<Programs>>(move |op| {
        takes(&held, op, Some(21));
        Ok(view::testing::applied(Vec::new()))
    });
    let undone = network.programs_refuses_one;
    cx.host().handle::<Submit<Valset>>(move |op| {
        let valset::Op::Vote(Motion::Role { op, .. }) = op else {
            panic!("unexpected op: {op:?}");
        };
        if !undone {
            takes(&waiting, abi::decode(&op).unwrap(), None);
        }
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host()
        .handle::<Submit<::updates::Updates>>(move |_| match undone {
            true => Err(Error::new(
                "wrong_state",
                "of 2 changes sent together only identity would stand scheduled, so none is kept",
            )),
            false => Ok(view::testing::applied(Vec::new())),
        });
    cx.host().handle::<ChainTx>(|_| {
        let done = Outcome::Applied { output: vec![] };
        let bulk = receipt("kernel/bulk", done, vec![enacted(), enacted()]);
        Ok(Some(landed(bulk)))
    });
    opened(&mut cx, network.touch);
    cx
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn over(program: &str, code: u8, params: u8, at: u64) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled {
            height: at,
            change: Change::Set(programs::Entry {
                program: program.into(),
                code: blob(code),
                params: vec![params],
            }),
        },
        expected: Some(blob(LIVE)),
    }
}

fn voted(op: &Op) -> valset::Op {
    valset::Op::Vote(Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
    })
}

fn whole(at: u64) -> ::updates::Op {
    let named = |program: &str, code| ::updates::Named {
        height: at,
        program: program.into(),
        code: blob(code),
    };
    ::updates::Op::Whole {
        changes: vec![named("identity", IDENTITY), named(CROSSPOND, NEW_CROSSPOND)],
    }
}

#[test]
fn a_network_without_bulks_is_told_the_protocol_comes_first_and_sends_nothing() {
    let mut cx = network(Network {
        protocol: 2,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Updates together",
            "These 2 apps update together, all of them or none. This network can do that from protocol 3, so its validators vote that first. Then update them here.",
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn a_set_programs_takes_only_in_part_is_undone_whole_and_says_so() {
    let mut cx = network(Network {
        programs_refuses_one: true,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    press(&mut cx, "updates-update");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.contains("only identity would stand scheduled, so none is kept"));
    assert!(says_why, "{texts:?}");
    assert!(cx.find("updates-take-back").is_none(), "{texts:?}");
    assert!(cx.find("updates-update").is_some(), "{texts:?}");
}

#[test]
fn a_set_is_checked_then_updated_by_one_press_and_taken_back_by_one() {
    let mut cx = network(Network::default());
    reads(
        &cx,
        &[
            "2 differ from this node's pack · you hold a validator vote",
            "Check all · 2",
            "Same as the pack",
            &code(LIVE),
            &code(IDENTITY),
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Updates together",
            &code(NEW_CROSSPOND),
            "Your vote",
            "Update 2 apps",
            "Checked: the new code fits what runs, once these 2 apps update together.",
        ],
    );
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());

    let at = HEIGHT + 2 * NOTICE;
    press(&mut cx, "updates-update");
    let mut votes = vec![
        voted(&over("identity", IDENTITY, 5, at)),
        voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
    ];
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    reads(&cx, &["lands at block 130"]);
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());

    press(&mut cx, "updates-take-back");
    votes.extend(["identity", CROSSPOND].map(|program| {
        voted(&Op::Cancel {
            height: at,
            program: program.into(),
        })
    }));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at), whole(at)]
    );
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
}

fn pending(op: &Op, voter: u8) -> valset::Pending {
    let valset::Op::Vote(motion) = voted(op) else {
        panic!("{op:?}");
    };
    valset::Pending {
        motion,
        voters: vec![vec![voter; 32]],
    }
}

#[test]
fn a_vote_that_ran_out_of_blocks_holds_no_other_app_and_is_offered_again() {
    let at = HEIGHT + 1;
    let height = Rc::new(Cell::new(HEIGHT));
    let mut cx = network(Network {
        height: height.clone(),
        needed: 3,
        motions: vec![pending(&over("identity", IDENTITY, 5, at), 9)],
        ..Network::default()
    });
    reads(&cx, &["Vote gathering", "Check all · 1"]);
    press(&mut cx, "update-ducktape-industries/crosspond");
    press(&mut cx, "updates-check");
    reads(&cx, &["Update Crosspond"]);
    assert!(cx.find("updates-take-back").is_none(), "{:?}", cx.texts());
    height.set(at);
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        ..Head::default()
    });
    cx.run_until_parked();
    reads(&cx, &["Check all · 2"]);
}

#[test]
fn a_cancel_other_validators_still_owe_shows_its_votes_and_what_can_still_pass() {
    let at = HEIGHT + 3 * NOTICE;
    let cancel = Op::Cancel {
        height: at,
        program: "identity".into(),
    };
    let Op::ScheduleOver { scheduled, .. } = over("identity", IDENTITY, 5, at) else {
        panic!("a change over the live code");
    };
    let cx = network(Network {
        needed: 3,
        waiting: vec![Pending {
            height: at,
            change: scheduled.change,
            by: None,
        }],
        motions: vec![
            pending(&cancel, 9),
            pending(&over(CROSSPOND, NEW_CROSSPOND, 6, at), 2),
        ],
        ..Network::default()
    });
    reads(
        &cx,
        &[
            "lands at block 190; 1 of 3 votes to take it back",
            "1 of 3 votes, more needed",
            "A vote already cast cannot be withdrawn: it can still pass before block 190.",
        ],
    );
    assert!(cx.find("updates-take-back").is_none(), "{:?}", cx.texts());
}

#[test]
fn new_code_that_does_not_fit_what_runs_is_refused_with_its_reason_and_offers_no_update() {
    let mut cx = network(Network {
        crosspond_offered: LIVE,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &["Not updated", "Nothing was scheduled.", "Check again"],
    );
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.starts_with("Accounts: it calls ducktape-industries/crosspond"));
    assert!(says_why, "{texts:?}");
    assert!(cx.find("updates-update").is_none(), "{texts:?}");
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn a_reader_without_a_vote_reads_whose_the_update_is() {
    let mut cx = network(Network {
        voice: false,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Not you",
            "You cannot update Accounts: its holder or the validators' vote does.",
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_checks_it_there() {
    let mut cx = network(Network {
        touch: true,
        ..Network::default()
    });
    assert!(cx.find("updates-detail").is_none(), "{:?}", cx.texts());
    press(&mut cx, "update-ducktape-industries/crosspond");
    assert!(cx.find("updates-detail").is_some(), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    reads(&cx, &["Update Crosspond"]);
}

fn released(n: u64, app: &str, state: release::State) -> release::Arrival {
    release::Arrival {
        n,
        link: 3,
        released: release::Released {
            channel: "stable".into(),
            n: 40 + n,
            what: release::What::Program {
                name: app.into(),
                code: release::Code {
                    blob: blob(NEW_CROSSPOND),
                    len: 9,
                },
                params: release::Params::Kept,
            },
            note: format!("{app} keeps a draft per thread."),
            source: None,
            tag: None,
        },
        height: 9,
        fetches: Vec::new(),
        state,
        revision: 1,
    }
}

fn arrivals() -> Vec<(release::Arrival, bool)> {
    let review = release::State::Review {
        why: "! op::Carry: a field moved".into(),
        over: blob(LIVE),
    };
    vec![
        (released(1, "identity", release::State::Announced), true),
        (released(2, CROSSPOND, review), false),
    ]
}

fn channels(ring: u64, follows: bool, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    catalog(&cx, NEW_CROSSPOND);
    let runs = vec![
        entry("identity", 5),
        entry(CROSSPOND, 6),
        entry("files", 7),
        entry(release::PROGRAM, 8),
    ];
    let height = Rc::new(Cell::new(HEIGHT));
    programs_answer(&cx, height, runs, Waiting::default());
    cx.host().handle::<Asked<Release>>(move |query| {
        Ok(match query {
            release::Query::Latest { asker, .. } => {
                let arrivals = match follows {
                    true => arrivals(),
                    false => Vec::new(),
                };
                let newest = arrivals
                    .into_iter()
                    .map(|(arrival, waits_for_go)| release::Newest {
                        arrival,
                        waits_for_go,
                        gives_go: asker == Some(ring),
                    });
                release::Reply::Latest(PageResponse {
                    height: HEIGHT,
                    items: newest.collect(),
                    next: None,
                })
            }
            release::Query::Follows { .. } => {
                let follow = release::Follow {
                    link: 3,
                    channel: "stable".into(),
                    auto: false,
                    ring: Some(ring),
                    state: release::Following::Following,
                };
                release::Reply::Follows(PageResponse {
                    height: HEIGHT,
                    items: follows.then_some(follow).into_iter().collect(),
                    next: None,
                })
            }
            other => panic!("unexpected release query: {other:?}"),
        })
    });
    let pages = Cell::new(0);
    cx.host().handle::<Submit<Release>>(move |_| {
        let next = (pages.get() == 0).then(|| "program:identity".to_owned());
        pages.set(pages.get() + 1);
        Ok(view::testing::applied(abi::encode(&next)))
    });
    opened(&mut cx, touch);
    cx
}

#[test]
fn update_all_says_go_page_by_page_and_leaves_the_update_in_review_to_its_agent() {
    for touch in [false, true] {
        let mut cx = channels(21, true, touch);
        reads(
            &cx,
            &[
                "2 updates from stable",
                "Update",
                "In review",
                "Update all · 1",
                "1 update breaks what runs now, so an agent reviews it first.",
            ],
        );
        press(&mut cx, "updates-update-all");
        assert_eq!(
            cx.host().requests::<Submit<Release>>(),
            vec![
                release::Op::GoLatest { after: None },
                release::Op::GoLatest {
                    after: Some("program:identity".into())
                },
            ]
        );
    }
}

#[test]
fn an_update_shows_its_release_its_code_and_where_it_stands() {
    let mut cx = channels(21, true, false);
    press(&mut cx, "update-ducktape-industries/crosspond");
    reads(
        &cx,
        &[
            &code(LIVE),
            &code(NEW_CROSSPOND),
            "ducktape-industries/crosspond keeps a draft per thread.",
            "stable · release 42",
            "held for an agent's review, not applied: ! op::Carry: a field moved",
        ],
    );
    assert!(cx.find("updates-check").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_reader_the_release_channel_does_not_tell_reads_whose_updates_they_are() {
    let cx = channels(15, true, false);
    assert!(cx.find("updates-update-all").is_none(), "{:?}", cx.texts());
    reads(
        &cx,
        &[
            "Updates are applied by the account the release channel tells, or by whoever holds release's name.",
        ],
    );
}

#[test]
fn a_network_that_follows_no_channel_says_nothing_arrives_until_it_does() {
    let cx = channels(21, false, false);
    reads(
        &cx,
        &[
            "No release channel followed",
            "This network follows no release channel, so nothing arrives until it does.",
        ],
    );
    assert!(cx.find("updates-update-all").is_none(), "{:?}", cx.texts());
}

//! The vote on the sheet: who operates a node, the motions on each row
//! and the door for a reader whose key votes, a press that enacts asked
//! first, the motions that wait, and the scheduled changes and who made
//! each; the words for each motion.
use super::*;
use crate::voting::{said, words};
use abi::open::Open;
use abi::role::halo::Capability as Grant;
use egress_contract as egress;
use halo_contract as halo;
use program::requires;
use programs::{Change, Entry, Programs, Scheduled};
use valset::{CoreUpdate, Motion, Op, Voted, Waiting};
use view::Ended;
use view::methods::{
    BlobSection, Description, Field, HostSession, NamedChanges, ProgramDescribe, Sectioned,
    Session, Submit, Submitted, Value,
};

const CODE: [u8; 32] = [0x7e; 32];
const NOW: [u8; 32] = [0x11; 32];

fn entry(program: &str, code: [u8; 32]) -> Entry {
    Entry {
        program: program.into(),
        code: abi::BlobId::Sha256(code),
        params: b"params".to_vec(),
    }
}

fn roster() -> Vec<Entry> {
    vec![
        entry("chat", NOW),
        entry(egress::PROGRAM, NOW),
        entry("valset", NOW),
    ]
}

fn set_valset(height: u64) -> Motion {
    let op = programs::Op::ScheduleOver {
        scheduled: Scheduled {
            height,
            change: Change::Set(entry("valset", CODE)),
        },
        expected: Some(abi::BlobId::Sha256(NOW)),
    };
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&op),
    }
}

pub(super) fn sheet(
    signer: &[u8],
    needed: u64,
    pending: Vec<Waiting>,
    scheduled: Vec<programs::Pending>,
) -> TestAppContext {
    sheet_view(signer, needed, pending, scheduled).0
}

pub(super) fn sheet_view(
    signer: &[u8],
    needed: u64,
    pending: Vec<Waiting>,
    scheduled: Vec<programs::Pending>,
) -> (TestAppContext, Entity<Nodes>) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let waiting = pending.iter().map(Open::of).collect();
    sheet_over(cx, signer, needed, waiting, scheduled)
}

fn sheet_with_web(cx: TestAppContext, now: WebNow) -> (TestAppContext, Entity<Nodes>) {
    sheet_showing(cx, &THIS, 1, Vec::new(), Vec::new(), now)
}

fn programs_answer(cx: &TestAppContext, read_at: u64, scheduled: Vec<programs::Pending>) {
    cx.host().handle::<Query<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Program(_) => programs::Reply::Program {
                height: 4200,
                entry: None,
            },
            programs::Query::At(4200) => programs::Reply::Programs(roster()),
            programs::Query::Scheduled { .. } => {
                programs::Reply::Scheduled(programs::PageResponse {
                    height: read_at,
                    ..page(scheduled.clone())
                })
            }
            programs::Query::Roles => {
                let bound = [(abi::role::PROGRAMS.to_owned(), "roster".to_owned())];
                programs::Reply::Roles(bound.into_iter().collect())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

pub(super) fn sheet_over(
    cx: TestAppContext,
    signer: &[u8],
    needed: u64,
    waiting: Vec<Open<Waiting>>,
    scheduled: Vec<programs::Pending>,
) -> (TestAppContext, Entity<Nodes>) {
    sheet_showing(cx, signer, needed, waiting, scheduled, FOUNDED)
}

fn sheet_showing(
    mut cx: TestAppContext,
    signer: &[u8],
    needed: u64,
    waiting: Vec<Open<Waiting>>,
    scheduled: Vec<programs::Pending>,
    web: WebNow,
) -> (TestAppContext, Entity<Nodes>) {
    let members = vec![
        membership(&RESIDENT, "10.0.0.9:4000", valset::Role::Resident),
        membership(&OTHER, "10.0.0.2:4000", valset::Role::Validator),
        membership(&THIS, "10.0.0.1:4000", valset::Role::Validator),
    ];
    cx.host().handle::<Query<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Validators => {
                valset::Reply::Validators(vec![THIS.to_vec(), OTHER.to_vec(), UNLISTED.to_vec()])
            }
            valset::Query::Memberships { .. } => valset::Reply::Memberships(page(members.clone())),
            valset::Query::Voices { key } => valset::Reply::Voices(match key == THIS {
                true => vec![THIS.to_vec()],
                false => Vec::new(),
            }),
            valset::Query::Waiting { .. } => valset::Reply::Waiting {
                needed,
                page: page(waiting.clone()),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    programs_answer(&cx, 4200, scheduled);
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        let height = Field {
            label: "height".into(),
            value: Value::count(op.len() as u64),
        };
        Ok((program == "roster").then(|| Description {
            title: "Schedule · valset".into(),
            fields: vec![height],
        }))
    });
    cx.host().handle::<Submit<Valset>>(move |_| {
        Ok(view::testing::applied(abi::encode(&Voted::Counted {
            votes: 1,
            needed: needed.max(2),
        })))
    });
    cx.host().handle::<ChainTx>(move |_| {
        let vote = Receipt {
            program: valset::PROGRAM.into(),
            outcome: Outcome::Applied {
                output: abi::encode(&Voted::Counted {
                    votes: 1,
                    needed: needed.max(2),
                }),
            },
            events: vec![],
            nested: vec![],
        };
        Ok(Some(Located {
            tx: Tx {
                target: valset::PROGRAM.into(),
                receipt: Some(vote),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
    web_is(&cx, web);
    let session = cx.host().stream::<HostSession>();
    let nodes = cx.open::<Nodes>();
    session.send(Session {
        connected: true,
        chain_id: "Workshop".into(),
        signer: abi::hex(signer),
        account: Some(1),
        endpoint: String::new(),
    });
    cx.run_until_parked();
    (cx, nodes)
}

#[derive(Clone)]
struct WebNow {
    served: bool,
    servers: Option<egress::Servers>,
    offered: bool,
    states: &'static [Grant],
}

const FOUNDED: WebNow = WebNow {
    served: true,
    servers: Some(egress::Servers::Anyone),
    offered: true,
    states: &[Grant::Http],
};

const TURNED_OFF: WebNow = WebNow {
    served: false,
    servers: Some(egress::Servers::Nobody),
    offered: true,
    states: &[Grant::Http],
};

fn web_is(cx: &TestAppContext, now: WebNow) {
    let WebNow {
        served,
        servers,
        offered,
        states,
    } = now;
    cx.host()
        .handle::<Query<egress::Contract>>(move |query| match query {
            egress::Query::ServingPage { service, .. } => {
                assert_eq!(service, egress::HTTP);
                let keys = served.then(|| THIS.to_vec()).into_iter().collect();
                Ok(egress::Reply::ServingPage(page(keys)))
            }
            egress::Query::Servers { service } => {
                assert_eq!(service, egress::HTTP);
                Ok(egress::Reply::Servers(servers.clone()))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host()
        .handle::<Query<halo::Contract>>(move |query| match query {
            halo::Query::Grants { program } => {
                assert_eq!(program, egress::PROGRAM);
                Ok(halo::Reply::Grants(Some(halo::Grants {
                    grants: vec![Grant::Submit],
                    targets: Vec::new(),
                })))
            }
            halo::Query::Optional { program } => {
                assert_eq!(program, egress::PROGRAM);
                let http = offered.then_some(Grant::Http);
                Ok(halo::Reply::Optional(http.into_iter().collect()))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<BlobSection>(move |asked| {
        assert_eq!(asked.name, requires::SECTION);
        assert_eq!(asked.id, format!("sha256:{}", abi::hex(&NOW)));
        let stated = requires::Stated {
            programs: Vec::new(),
            roles: Vec::new(),
            halo: Some(requires::StatedHalo {
                grants: vec![Grant::Submit],
                targets: Vec::new(),
                optional: states.to_vec(),
            }),
        };
        Ok(Some(Sectioned {
            section: (!states.is_empty()).then(|| requires::write(&stated)),
        }))
    });
}

pub(super) fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Valset>>()
}

pub(super) fn operators() -> [identity::Profile; 2] {
    let agent = identity::Profile {
        number: 11,
        name: "validator vps".into(),
        kind: identity::Kind::Program {
            script: None,
            manager: 10,
            category: identity::Category::Agent,
            standing: identity::Standing::Active,
        },
    };
    let ada = identity::Profile {
        number: 10,
        name: "ada".into(),
        kind: identity::Kind::User,
    };
    [agent, ada]
}

#[test]
fn a_row_says_who_operates_a_node_on_an_agent() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    let parked = identity::Profile {
        number: 12,
        name: "parked".into(),
        kind: identity::Kind::Program {
            script: None,
            manager: 10,
            category: identity::Category::Agent,
            standing: identity::Standing::Suspended,
        },
    };
    let mut profiles = operators().to_vec();
    profiles.push(parked);
    let keys = vec![
        (vec![10; 32], 10),
        (OTHER.to_vec(), 11),
        (UNLISTED.to_vec(), 12),
    ];
    serve_identity(&cx, keys, profiles);
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert_eq!(
        texts_of(&cx, "nodes-operator-1"),
        ["operated by ada (validator vps)"]
    );
    for row in [0, 2, 3] {
        assert!(cx.find(&format!("nodes-operator-{row}")).is_none(), "{row}");
    }
    assert!(shows(&cx, "10.0.0.1:4000"));
    let asked = cx.host().requests::<Query<identity::Identity>>();
    let holders = |query: &&identity::Query| matches!(query, identity::Query::Resolve { .. });
    assert_eq!(asked.iter().filter(holders).count(), 1, "{asked:?}");
}

#[test]
fn a_refused_operator_read_marks_every_row_and_keeps_the_list() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    cx.host()
        .refuse::<Query<identity::Identity>>("unavailable", "identity is restarting");
    cx.open::<Nodes>();
    cx.run_until_parked();
    for row in 0..4 {
        assert_eq!(
            texts_of(&cx, &format!("nodes-operator-{row}")),
            ["operator unreadable: identity is restarting"],
            "{row}"
        );
    }
    assert!(shows(&cx, "10.0.0.1:4000"));
}

#[test]
fn a_reader_who_does_not_vote_gets_no_controls() {
    let cx = sheet(&RESIDENT, 2, Vec::new(), Vec::new());
    for id in [
        "nodes-door",
        "nodes-motions",
        "nodes-scheduled",
        "nodes-web",
    ] {
        assert!(cx.find(id).is_none(), "{id}");
    }
    assert!(cx.host().requests::<Query<Programs>>().is_empty());
}

#[test]
fn a_reader_who_votes_gets_each_rows_motions_and_the_door() {
    let mut cx = sheet(&THIS, 2, Vec::new(), Vec::new());
    for id in [
        "nodes-door-open",
        "nodes-door-close",
        "nodes-motions",
        "nodes-scheduled",
    ] {
        assert!(cx.find(id).is_some(), "{id}: {:?}", cx.texts());
    }
    assert!(cx.find("nodes-change").is_none() && cx.find("nodes-change-code").is_none());
    assert!(cx.has_text("Change a program in Explorer, Programs."));
    assert!(cx.has_text("No motion waits for votes.") && cx.has_text("No change is scheduled."));
    click(&mut cx, "nodes-row-0");
    assert!(cx.find("nodes-demote").is_some() && cx.find("nodes-promote").is_none());
    click(&mut cx, "nodes-row-3");
    assert!(cx.find("nodes-promote").is_some() && cx.find("nodes-demote").is_none());
    click(&mut cx, "nodes-promote");
    assert_eq!(
        submitted(&cx),
        [Op::Vote(Motion::Promote {
            key: RESIDENT.to_vec()
        })]
    );
    assert!(cx.has_text("Vote counted: 1 of 2"));
}

#[test]
fn a_press_that_enacts_says_what_happens_and_asks_once() {
    let mut cx = sheet(&THIS, 1, Vec::new(), Vec::new());
    cx.simulate_click("nodes-door-open");
    cx.run_until_parked();
    assert!(cx.has_text("Open the door: anyone enrolls without an invite"));
    assert!(submitted(&cx).is_empty());
    cx.simulate_click("nodes-confirm-no");
    cx.run_until_parked();
    assert!(cx.find("nodes-confirm").is_none() && submitted(&cx).is_empty());
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
    cx.simulate_click("nodes-door-open");
    cx.run_until_parked();
    cx.simulate_click("nodes-confirm-yes");
    cx.run_until_parked();
    assert_eq!(submitted(&cx), [Op::Vote(Motion::Door { open: true })]);
    assert!(cx.has_text("Enacted") && cx.find("nodes-confirm").is_none());
}

#[test]
fn a_waiting_op_reads_as_the_program_bound_to_its_role_says_it_and_is_voted_as_it_is() {
    let waiting = Waiting {
        motion: Open::of(&set_valset(5000)),
        voters: vec![OTHER.to_vec()],
    };
    let Motion::Role { op, .. } = set_valset(5000) else {
        unreachable!()
    };
    let said = format!("Schedule · valset · height {}", op.len());
    let mut cx = sheet(&THIS, 2, vec![waiting.clone()], Vec::new());
    let words = texts_of(&cx, "nodes-motion-0");
    assert_eq!(
        words,
        [said.as_str(), "1 of 2 · yours has not voted", "Vote"]
    );
    cx.simulate_click("nodes-motion-vote-0");
    cx.run_until_parked();
    assert!(texts_of(&cx, "nodes-confirm").contains(&said));
    cx.simulate_click("nodes-confirm-yes");
    cx.run_until_parked();
    assert_eq!(submitted(&cx), [Op::Vote(set_valset(5000))]);

    let voted = Waiting {
        voters: vec![OTHER.to_vec(), THIS.to_vec()],
        ..waiting
    };
    let cx = sheet(&THIS, 3, vec![voted], Vec::new());
    assert_eq!(
        texts_of(&cx, "nodes-motion-0")[1..],
        ["2 of 3 · yours voted"]
    );
}

#[test]
fn a_scheduled_change_says_who_made_it_and_is_cancelled_by_a_vote() {
    let ahead = programs::Pending {
        height: 4300,
        change: Change::Set(entry("valset", CODE)),
        by: None,
    };
    let waits = programs::Pending {
        height: 4100,
        change: Change::Remove("chat".into()),
        by: None,
    };
    let by_account = programs::Pending {
        height: 4800,
        change: Change::Set(entry("chat", CODE)),
        by: Some(12),
    };
    let mut cx = sheet(&THIS, 2, Vec::new(), vec![waits, ahead, by_account]);
    assert_eq!(
        texts_of(&cx, "nodes-scheduled-0")[1..],
        ["by vote · due, waits to land", "Propose cancel"]
    );
    assert_eq!(
        texts_of(&cx, "nodes-scheduled-1"),
        [
            "Set valset to code sha256:7e7e7e7e…7e7e at block 4,300 · params unchanged",
            "by vote · in 100 blocks",
            "Propose cancel"
        ]
    );
    assert_eq!(
        texts_of(&cx, "nodes-scheduled-2")[1],
        "by account 12 · validators can cancel for 10 min"
    );
    cx.simulate_click("nodes-scheduled-cancel-1");
    cx.run_until_parked();
    let cancel = programs::Op::Cancel {
        height: 4300,
        program: "valset".into(),
    };
    assert_eq!(
        submitted(&cx),
        [Op::Vote(Motion::Role {
            role: abi::role::PROGRAMS.into(),
            op: abi::encode(&cancel)
        })]
    );
}

#[test]
fn a_change_passed_since_the_schedule_was_read_is_said_to_wait_once_it_is_read_again() {
    let read_at = programs::Pending {
        height: 4200,
        change: Change::Remove("chat".into()),
        by: None,
    };
    let passed = programs::Pending {
        height: 4210,
        change: Change::Set(entry("valset", CODE)),
        by: None,
    };
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 4220,
            ..status()
        })
    });
    let changes = vec![read_at, passed];
    let (mut cx, _) = sheet_over(cx, &THIS, 2, Vec::new(), changes.clone());
    let waits = "by vote · due, waits to land";
    assert_eq!(texts_of(&cx, "nodes-scheduled-0")[1], waits);
    assert!(cx.find("nodes-scheduled-1").is_none());
    programs_answer(&cx, 4210, changes);
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
    assert_eq!(texts_of(&cx, "nodes-scheduled-1")[1], waits);
}

#[test]
fn a_scheduled_change_tells_no_wait_before_the_status_is_read() {
    let changes = vec![
        programs::Pending {
            height: 4300,
            change: Change::Set(entry("valset", CODE)),
            by: None,
        },
        programs::Pending {
            height: 4800,
            change: Change::Set(entry("chat", CODE)),
            by: Some(12),
        },
    ];
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<ChainStatus>();
    let (cx, _) = sheet_over(cx, &THIS, 2, Vec::new(), changes);
    assert_eq!(texts_of(&cx, "nodes-scheduled-0")[1], "by vote");
    assert_eq!(texts_of(&cx, "nodes-scheduled-1")[1], "by account 12");
}

#[test]
fn every_motion_reads_in_words() {
    let key = vec![0xab; 32];
    let cases = [
        (
            Motion::Setting(valset::Setting::Limits(Some(valset::Limits {
                fuel: 2_000_000_000,
                memory_bytes: 268_435_456,
                block_fuel: 20_000_000_000,
            }))),
            "From the next epoch on, let one frame spend 2,000,000,000 fuel and hold \
             268,435,456 bytes of memory, and one block spend 20,000,000,000 fuel",
        ),
        (
            Motion::Setting(valset::Setting::Limits(None)),
            "From the next epoch on, let runs and blocks spend without a limit",
        ),
        (
            Motion::Setting(valset::Setting::MemberCap { members: 1_000 }),
            "Admit at most 1,000 members",
        ),
        (
            Motion::Setting(valset::Setting::BlockTime { millis: 250 }),
            "Make a block every 250 ms from the next epoch on",
        ),
        (
            Motion::Setting(valset::Setting::PreparationMemory {
                bytes: 2_147_483_648,
            }),
            "From the next epoch on, let preparing one new program code hold 2,147,483,648 bytes \
             of memory",
        ),
        (
            Motion::Upgrade(valset::protocol::Upgrade {
                previous: valset::protocol::Activation {
                    version: 2,
                    from: 1,
                },
                next: valset::protocol::Activation {
                    version: 3,
                    from: 8_000_000,
                },
            }),
            "Upgrade protocol 2 (from block 1) to 3 at block 8,000,000",
        ),
        (
            Motion::Promote { key: key.clone() },
            "Promote abababab…abab to validator",
        ),
        (
            Motion::Demote { key: key.clone() },
            "Demote abababab…abab to resident",
        ),
        (
            Motion::Remove { key },
            "Remove abababab…abab from the network",
        ),
        (
            Motion::Door { open: false },
            "Close the door: enrolling takes an invite",
        ),
        (
            Motion::Web {
                archive: abi::BlobId::Sha256([0xcd; 32]),
            },
            "Serve web app sha256:cdcdcdcd…cdcd to everyone who opens the network in a browser",
        ),
        (
            Motion::Role {
                role: abi::role::EGRESS.into(),
                op: vec![1, 2],
            },
            "An op for the egress role",
        ),
        (
            Motion::CoreUpdate(Open::of(&CoreUpdate {
                previous: 4,
                platforms: core(1).platforms,
            })),
            "Update the network's own software on every computer that runs it\n\
             linux-x86_64: node sha256:01010101…0101, halo sha256:02020202…0202",
        ),
        (
            Motion::Core(core(3)),
            "Adopt the node and halo binaries of protocol 5\n\
             linux-x86_64: node sha256:03030303…0303, halo sha256:02020202…0202",
        ),
    ];
    for (motion, said) in cases {
        assert_eq!(words(&motion), said);
    }
}

fn core(node: u8) -> valset::protocol::Core {
    let binary = |byte| valset::protocol::Binary {
        blob: abi::BlobId::Sha256([byte; 32]),
        len: 3,
    };
    valset::protocol::Core {
        version: 5,
        platforms: vec![valset::protocol::Platform {
            name: "linux-x86_64".into(),
            node: binary(node),
            halo: binary(2),
        }],
    }
}

#[test]
fn no_press_votes_before_the_motions_are_read() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond_voter(&mut cx);
    cx.host().never::<Query<Programs>>();
    let session = cx.host().stream::<HostSession>();
    cx.open::<Nodes>();
    session.send(Session {
        signer: abi::hex(&THIS),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.has_text("not yet"));
    let Some(view::wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("nodes-door-open")
    else {
        panic!("the door's button")
    };
    assert_eq!(interactivity.aria.disabled, Some(true));
    assert!(interactivity.on_click.is_none());
}

#[test]
fn a_motion_of_a_later_kind_costs_its_row_alone() {
    let known = Open::of(&Waiting {
        motion: Open::of(&Motion::Door { open: true }),
        voters: vec![OTHER.to_vec()],
    });
    let later = Open::of(&Waiting {
        motion: Open::carried(vec![200, 1, 2, 3]),
        voters: vec![OTHER.to_vec(), UNLISTED.to_vec()],
    });
    let mut grown = known.into_bytes();
    grown.extend([9, 9]);
    let rows = vec![later, Open::carried(grown)];
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let (cx, _) = sheet_over(cx, &THIS, 3, rows, Vec::new());
    assert!(cx.has_text(crate::words::UNREAD_MOTION));
    assert!(cx.find("nodes-motion-vote-0").is_none());
    assert!(cx.find("nodes-motion-vote-1").is_some());
}

fn respond_voter(cx: &mut TestAppContext) {
    cx.host().handle::<Query<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Validators => valset::Reply::Validators(vec![THIS.to_vec()]),
            valset::Query::Memberships { .. } => valset::Reply::Memberships(page(vec![])),
            valset::Query::Voices { .. } => valset::Reply::Voices(vec![THIS.to_vec()]),
            valset::Query::Waiting { .. } => {
                return Err(Error::new("unavailable", "not yet"));
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

#[test]
fn a_vote_says_what_it_came_to() {
    let applied = |voted: Voted| Ended::Applied(abi::encode(&voted));
    assert_eq!(said(applied(Voted::Enacted)), Ok("Enacted".into()));
    assert_eq!(
        said(Ended::Applied(Vec::new())),
        Ok("Voted".into()),
        "landed, its output unreadable"
    );
    assert_eq!(
        said(applied(Voted::Counted {
            votes: 1,
            needed: 2
        })),
        Ok("Vote counted: 1 of 2".into())
    );
    let refusal = Error::new("unauthorized", "only a validator votes");
    assert_eq!(
        said(Ended::Refused(refusal)),
        Err("That didn’t go through: only a validator votes".into())
    );
}

#[test]
fn a_vote_in_doubt_waits_for_the_last_block_that_could_carry_it() {
    let mut cx = sheet(&THIS, 2, Vec::new(), Vec::new());
    let heads = cx.host().stream::<ChainHeads>();
    let _changes = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<Submit<Valset>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [3; 32],
            until: 4201,
        })
    });
    click(&mut cx, "nodes-door-open");
    assert_eq!(submitted(&cx).len(), 1);
    let unknown = design::ended(&Ended::Unknown).expect("words for a vote no one can tell of");
    let lost = design::ended(&Ended::Lost).expect("words for a vote no block carried");
    assert!(!cx.has_text(&unknown) && !cx.has_text(&lost));
    heads.send(Head {
        height: 4202,
        ..head()
    });
    cx.run_until_parked();
    assert!(cx.has_text(&lost), "{:?}", cx.texts());
}

fn connected_to(cx: &mut TestAppContext, chain: &str) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: chain.into(),
        signer: abi::hex(&THIS),
        account: Some(1),
        endpoint: String::new(),
    });
    cx.run_until_parked();
}

#[test]
fn a_vote_waiting_for_its_yes_is_gone_once_the_app_connects_to_another_network() {
    let mut cx = sheet(&THIS, 1, Vec::new(), Vec::new());
    click(&mut cx, "nodes-door-open");
    assert!(cx.find("nodes-confirm").is_some());
    connected_to(&mut cx, "Other network");
    assert!(cx.find("nodes-confirm").is_none(), "{:?}", cx.texts());
    assert!(cx.find("nodes-door").is_some(), "the key votes there too");
    assert!(submitted(&cx).is_empty());
}

#[test]
fn the_votes_left_of_a_press_are_never_sent_to_another_network() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let unoffered = WebNow {
        offered: false,
        ..TURNED_OFF
    };
    let (mut cx, _) = sheet_with_web(cx, unoffered);
    cx.host().never::<Submit<Valset>>();
    click(&mut cx, "nodes-web-turn");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [offers_http()]);
    connected_to(&mut cx, "Other network");
    let counted = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    cx.host()
        .handle::<Submit<Valset>>(move |_| Ok(view::testing::applied(abi::encode(&counted))));
    cx.host().answer_held::<Submit<Valset>>();
    cx.run_until_parked();
    assert_eq!(submitted(&cx), [offers_http()]);
}

fn switched(servers: egress::Servers) -> Op {
    let op = egress::Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    Op::Vote(Motion::Role {
        role: abi::role::EGRESS.into(),
        op: abi::encode(&op),
    })
}

fn offers_http() -> Op {
    let op = halo::Op::Optional {
        program: egress::PROGRAM.into(),
        grants: vec![Grant::Http],
    };
    Op::Vote(Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&op),
    })
}

const IS_OFF: [&str; 3] = [
    "Agents here can’t open public web addresses.",
    "Off",
    "Turn on",
];

#[test]
fn a_voter_turns_web_access_off_and_on_again_from_the_networks_pane() {
    let mut cx = sheet(&THIS, 1, Vec::new(), Vec::new());
    assert_eq!(
        texts_of(&cx, "nodes-web-state"),
        [
            "Agents here can open public web addresses.",
            "On",
            "Turn off"
        ]
    );
    let still = "Services someone registered still reach the web; taking a node’s web permission away stops them on that node";
    assert!(shows(&cx, still), "{:?}", cx.texts());
    assert!(shows(&cx, "through that computer"), "{:?}", cx.texts());
    assert!(shows(&cx, "Setup, Server tools"), "{:?}", cx.texts());
    click(&mut cx, "nodes-web-turn");
    assert!(submitted(&cx).is_empty());
    let off = "Turn web access off: agents here can’t open public web addresses";
    assert!(cx.has_text(&format!("{off}. {still}")), "{:?}", cx.texts());
    web_is(&cx, TURNED_OFF);
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [switched(egress::Servers::Nobody)]);
    assert_eq!(texts_of(&cx, "nodes-web-state"), IS_OFF);
    click(&mut cx, "nodes-web-turn");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx)[1..], [switched(egress::Servers::Anyone)]);
}

fn turned_on_from(now: WebNow) -> Vec<Op> {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let (mut cx, _) = sheet_with_web(cx, now);
    assert_eq!(texts_of(&cx, "nodes-web-state"), IS_OFF);
    click(&mut cx, "nodes-web-turn");
    assert!(submitted(&cx).is_empty());
    click(&mut cx, "nodes-confirm-yes");
    submitted(&cx)
}

#[test]
fn turning_the_web_on_first_votes_egress_the_grant_its_code_states_and_halo_does_not_offer() {
    let unoffered = WebNow {
        offered: false,
        ..TURNED_OFF
    };
    let both = [offers_http(), switched(egress::Servers::Anyone)];
    assert_eq!(turned_on_from(unoffered), both);
    let chosen_alone = WebNow {
        served: false,
        offered: false,
        ..FOUNDED
    };
    assert_eq!(turned_on_from(chosen_alone), [offers_http()]);
}

#[test]
fn a_list_that_answers_nothing_reads_as_off_and_one_vote_turns_the_web_on_off_and_on() {
    let old_list = WebNow {
        servers: None,
        ..TURNED_OFF
    };
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let (mut cx, _) = sheet_with_web(cx, old_list);
    let presses = [
        (egress::Servers::Anyone, FOUNDED, "On"),
        (egress::Servers::Nobody, TURNED_OFF, "Off"),
        (egress::Servers::Anyone, FOUNDED, "On"),
    ];
    assert_eq!(texts_of(&cx, "nodes-web-state"), IS_OFF);
    for (sent, (servers, now, reads)) in presses.into_iter().enumerate() {
        web_is(&cx, now);
        click(&mut cx, "nodes-web-turn");
        click(&mut cx, "nodes-confirm-yes");
        assert_eq!(submitted(&cx)[sent..], [switched(servers)]);
        assert_eq!(texts_of(&cx, "nodes-web-state")[1], reads);
    }
}

#[test]
fn the_votes_that_turn_the_web_on_say_what_each_one_allows() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let unoffered = WebNow {
        offered: false,
        ..TURNED_OFF
    };
    let (mut cx, _) = sheet_with_web(cx, unoffered);
    click(&mut cx, "nodes-web-turn");
    let asked = texts_of(&cx, "nodes-confirm");
    let allows =
        "Let ducktape-industries/egress, on a node whose owner also allows it, call out to the web";
    let names = "Turn web access on: agents here can open public web addresses, through every node that runs egress with the web permission, other people’s computers among them";
    assert_eq!(asked[..2], [allows, names]);
}

#[test]
fn a_web_that_is_on_with_no_node_to_answer_says_so_until_one_serves_it() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let unserved = WebNow {
        served: false,
        ..FOUNDED
    };
    let (mut cx, _) = sheet_with_web(cx, unserved);
    let waits = [
        "Web access is on, but no node here answers for it yet.",
        "Needs a node",
        "Turn off",
    ];
    assert_eq!(texts_of(&cx, "nodes-web-state"), waits);
    web_is(&cx, FOUNDED);
    cx.host().stand::<egress::Contract>().moved();
    cx.run_until_parked();
    assert_eq!(texts_of(&cx, "nodes-web-state")[1], "On");
}

#[test]
fn an_egress_from_before_the_switch_is_to_be_updated_first() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let older = WebNow {
        offered: false,
        states: &[],
        ..TURNED_OFF
    };
    let (cx, _) = sheet_with_web(cx, older);
    assert!(shows(&cx, "Update it in Apps first"), "{:?}", cx.texts());
    assert!(cx.find("nodes-web-turn").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_egress_that_asks_for_what_this_page_cannot_name_is_not_turned_on_from_here() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let newer = WebNow {
        offered: false,
        states: &[Grant::Http, Grant::Other(200)],
        ..TURNED_OFF
    };
    let (cx, _) = sheet_with_web(cx, newer);
    assert!(shows(&cx, "too old to name"), "{:?}", cx.texts());
    assert!(cx.find("nodes-web-turn").is_none(), "{:?}", cx.texts());
}

mod protocol;

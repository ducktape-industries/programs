//! The vote on one computer: who operates a node, what a reader whose key votes may vote about the
//! member picked, and a press that enacts asked first.
use super::*;
use crate::voting::said;
use abi::open::Open;
use valset::{Candidates, Later, Motion, Op, Seating, Voted, Waiting};
use view::Ended;
use view::methods::{
    HostRoute, HostSession, NamedChanges, ProgramDescribe, Session, Submit, Submitted, refusal,
};

pub(super) fn sheet(signer: &[u8], needed: u64, waiting: Vec<Open<Waiting>>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    sheet_over(cx, signer, needed, waiting).0
}

pub(super) fn sheet_over(
    cx: TestAppContext,
    signer: &[u8],
    needed: u64,
    waiting: Vec<Open<Waiting>>,
) -> (TestAppContext, Entity<Nodes>) {
    let network = Network {
        needed,
        waiting,
        ..Network::default()
    };
    sheet_of(cx, signer, network)
}

/// What valset answers of its validators, the votes that are open or were asked for, and the resident a vote
/// would seat.
#[derive(Clone)]
pub(super) struct Network {
    pub(super) validators: Vec<[u8; 2]>,
    pub(super) needed: u64,
    pub(super) waiting: Vec<Open<Waiting>>,
    pub(super) asked: Vec<Open<valset::Asked>>,
    /// None where valset is from before it told.
    pub(super) seating: Option<Seating>,
    pub(super) candidates: Option<Candidates>,
}

fn from_before_it_told() -> Error {
    Error::new(abi::reason::INVALID_INPUT, "no such query")
}

impl Default for Network {
    fn default() -> Self {
        Self {
            validators: vec![THIS, OTHER, UNLISTED],
            needed: 3,
            waiting: Vec::new(),
            asked: Vec::new(),
            seating: Some(Seating {
                refused: None,
                caught_up: Some(4100),
                awaited: None,
            }),
            candidates: None,
        }
    }
}

pub(super) fn valset_answers(
    network: &Network,
    query: valset::Query,
) -> Result<valset::Reply, Error> {
    let listed = [
        (RESIDENT, "10.0.0.9:4000"),
        (OTHER, "10.0.0.2:4000"),
        (THIS, "10.0.0.1:4000"),
    ];
    let members = listed.map(|(key, address)| {
        let role = match network.validators.contains(&key) {
            true => valset::Role::Validator,
            false => valset::Role::Resident,
        };
        membership(&key, address, role)
    });
    Ok(match query {
        valset::Query::Validators => {
            let validators = network.validators.iter().map(|key| key.to_vec());
            valset::Reply::Validators(validators.collect())
        }
        valset::Query::Seating { key } => {
            let seating = network.seating.as_ref().ok_or_else(from_before_it_told)?;
            let is_resident = key == RESIDENT;
            valset::Reply::Seating(is_resident.then(|| Open::of(seating)))
        }
        valset::Query::Candidates => {
            let stands = network.candidates.as_ref();
            let stands = stands.ok_or_else(from_before_it_told)?;
            valset::Reply::Candidates(Open::of(stands))
        }
        valset::Query::Memberships { .. } => valset::Reply::Memberships(page(members.into())),
        valset::Query::Voices { key } => valset::Reply::Voices(match key == THIS {
            true => vec![THIS.to_vec()],
            false => Vec::new(),
        }),
        valset::Query::Waiting { .. } => valset::Reply::Waiting {
            needed: network.needed,
            page: page(network.waiting.clone()),
        },
        valset::Query::Asked { .. } => valset::Reply::Asked(page(network.asked.clone())),
        other => panic!("unexpected query: {other:?}"),
    })
}

pub(super) fn sheet_of(
    mut cx: TestAppContext,
    signer: &[u8],
    network: Network,
) -> (TestAppContext, Entity<Nodes>) {
    let needed = network.needed;
    cx.host()
        .handle::<Query<Valset>>(move |query| valset_answers(&network, query));
    cx.host().handle::<ProgramDescribe>(|(_, op)| {
        Ok(Some(valset::describe(&abi::decode(&op).unwrap())))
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
    let session = cx.host().stream::<HostSession>();
    let nodes = cx.open::<Nodes>();
    session.send(Session {
        connected: true,
        chain_id: "Workshop".into(),
        signer: abi::hex(signer),
        account: Some(1),
        endpoint: String::new(),
        ..Default::default()
    });
    cx.run_until_parked();
    (cx, nodes)
}

pub(super) fn promotes() -> Motion {
    Motion::Promote {
        key: RESIDENT.to_vec(),
    }
}

pub(super) fn one_vote_for_the_resident() -> Vec<Open<Waiting>> {
    vec![Open::of(&Waiting {
        motion: Open::of(&promotes()),
        voters: vec![OTHER.to_vec()],
        from: Later(None),
    })]
}

pub(super) fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Valset>>()
}

/// The vote that opens a motion no one was seen to vote for.
pub(super) fn voted(motion: Motion) -> Op {
    Op::Vote(motion)
}

/// The vote for a motion that waits, naming the block the list of them was read at.
pub(super) fn joined(motion: Motion) -> Op {
    Op::VoteSince {
        motion,
        since: page::<()>(Vec::new()).height,
    }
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
fn a_row_says_who_operates_a_node_or_that_it_is_on_no_account() {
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
        (OTHER.to_vec(), 11),
        (UNLISTED.to_vec(), 12),
        (RESIDENT.to_vec(), 10),
    ];
    serve_identity(&cx, keys, profiles);
    cx.open::<Nodes>();
    cx.run_until_parked();
    let said = [0, 1, 2, 3].map(|row| texts_of(&cx, &format!("nodes-operator-{row}")).join(""));
    assert_eq!(
        said,
        [
            "on no account",
            "operated by ada (validator vps)",
            "operated by ada (parked, suspended)",
            "operated by ada",
        ]
    );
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
    let mut cx = sheet(&RESIDENT, 2, Vec::new());
    for row in ["nodes-row-0", "nodes-row-3"] {
        click(&mut cx, row);
        for id in ["nodes-promote", "nodes-demote", "nodes-remove"] {
            assert!(cx.find(id).is_none(), "{row} {id}");
        }
    }
}

#[test]
fn a_reader_who_votes_gets_what_each_member_may_become() {
    let mut cx = sheet(&THIS, 2, Vec::new());
    click(&mut cx, "nodes-row-0");
    assert!(cx.find("nodes-demote").is_some() && cx.find("nodes-promote").is_none());
    assert!(cx.find("nodes-remove").is_some());
    click(&mut cx, "nodes-row-3");
    assert!(cx.find("nodes-promote").is_some() && cx.find("nodes-demote").is_none());
    click(&mut cx, "nodes-promote");
    let asks = texts_of(&cx, "nodes-confirm");
    let stops = vote_view::ui::stops_with(valset::Few::of(4).unwrap());
    assert!(asks.contains(&stops), "{asks:?}");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [voted(promotes())]);
    assert!(cx.has_text("Approved, 1 of 2 so far"));
}

#[test]
fn the_only_validator_is_offered_neither_way_out_and_is_told_why() {
    let mut cx = sheet(&THIS, 1, Vec::new());
    cx.host().handle::<Query<Valset>>(|query| {
        Ok(match query {
            valset::Query::Validators => valset::Reply::Validators(vec![THIS.to_vec()]),
            valset::Query::Memberships { .. } => valset::Reply::Memberships(page(vec![
                membership(&RESIDENT, "10.0.0.9:4000", valset::Role::Resident),
                membership(&THIS, "10.0.0.1:4000", valset::Role::Validator),
            ])),
            valset::Query::Voices { .. } => valset::Reply::Voices(vec![THIS.to_vec()]),
            valset::Query::Waiting { .. } => valset::Reply::Waiting {
                needed: 1,
                page: page(Vec::new()),
            },
            valset::Query::Seating { .. } => valset::Reply::Seating(None),
            valset::Query::Candidates => return Err(from_before_it_told()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().landed();
    cx.run_until_parked();
    click(&mut cx, "nodes-row-0");
    for id in ["nodes-demote", "nodes-remove"] {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
    assert!(
        cx.has_text(say!(this_is_only_validator_so)),
        "{:?}",
        cx.texts()
    );
    click(&mut cx, "nodes-row-1");
    assert!(cx.find("nodes-promote").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_the_whole_network_agrees_on_is_said_to_be_elsewhere() {
    let mut cx = sheet(&THIS, 2, one_vote_for_the_resident());
    assert!(cx.has_text(say!(what_whole_network_agrees_on)));
    for id in ["nodes-door-open", "nodes-door-close"] {
        assert!(cx.find(id).is_none(), "{id}");
    }
    connected_to(&mut cx, "wasabi#725bcad1");
    click(&mut cx, "nodes-to-network-settings");
    let visits = cx.host().requests::<view::methods::LinkVisit>();
    let settings = "duck://wasabi-725bcad1/valset/settings";
    assert_eq!(visits.last().unwrap().link, settings);
}

#[test]
fn a_vote_on_its_way_says_so_until_it_is_answered() {
    let mut cx = sheet(&THIS, 2, Vec::new());
    click(&mut cx, "nodes-row-3");
    cx.host().never::<Submit<Valset>>();
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert!(cx.has_text(say!(sending_your_vote)));
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
    cx.host().answer_held::<Submit<Valset>>();
    cx.run_until_parked();
    assert!(cx.has_text("Enacted") && !cx.has_text(say!(sending_your_vote)));
}

#[test]
fn a_vote_is_on_its_way_until_the_page_has_read_what_it_did() {
    let mut cx = sheet(&THIS, 3, Vec::new());
    click(&mut cx, "nodes-row-3");
    cx.host().never::<Query<Valset>>();
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx).len(), 1);
    let counted = "Approved, 1 of 3 so far";
    assert!(cx.has_text(say!(sending_your_vote)) && !cx.has_text(counted));
    assert!(is_disabled(&cx, "nodes-promote"));
    let network = Network::default();
    cx.host()
        .handle::<Query<Valset>>(move |query| valset_answers(&network, query));
    cx.host().answer_held::<Query<Valset>>();
    cx.run_until_parked();
    assert!(cx.has_text(counted) && !cx.has_text(say!(sending_your_vote)));
}

#[test]
fn a_press_that_brings_the_last_vote_says_what_happens_and_asks_once() {
    let mut cx = sheet(&THIS, 2, one_vote_for_the_resident());
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    let said = format!(
        "Promote {} to validator",
        design::short_hex(&abi::hex(&RESIDENT))
    );
    let asks = texts_of(&cx, "nodes-confirm");
    assert!(asks.contains(&said));
    assert!(asks.contains(&say!(your_vote_is_last_one).to_owned()));
    assert!(asks.contains(&say!(vote).to_owned()), "it enacts nothing");
    assert!(submitted(&cx).is_empty());
    click(&mut cx, "nodes-confirm-no");
    assert!(cx.find("nodes-confirm").is_none() && submitted(&cx).is_empty());
    cx.host().handle::<Submit<Valset>>(|_| {
        Ok(view::testing::applied(abi::encode(&Voted::Counted {
            votes: 2,
            needed: 2,
        })))
    });
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [joined(promotes())]);
    assert!(cx.has_text(say!(votes_are_in)) && cx.find("nodes-confirm").is_none());
}

#[test]
fn a_vote_of_a_later_kind_costs_no_press() {
    let later = Open::of(&Waiting {
        motion: Open::carried(vec![200, 1, 2, 3]),
        voters: vec![OTHER.to_vec(), UNLISTED.to_vec()],
        from: Later(None),
    });
    let mut grown = one_vote_for_the_resident().remove(0).into_bytes();
    grown.extend([9, 9]);
    let mut cx = sheet(&THIS, 2, vec![later, Open::carried(grown)]);
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    assert!(
        cx.has_text(say!(your_vote_is_last_one)),
        "the grown row counts"
    );
}

#[test]
fn no_press_votes_before_the_votes_are_read() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond_voter(&mut cx, Err(Error::new("unavailable", "not yet")));
    let session = cx.host().stream::<HostSession>();
    cx.open::<Nodes>();
    session.send(Session {
        signer: abi::hex(&THIS),
        ..Session::default()
    });
    cx.run_until_parked();
    click(&mut cx, "nodes-row-0");
    let unread = "What is waiting for approval can’t be read: not yet";
    assert!(cx.has_text(unread), "{:?}", cx.texts());
    let Some(view::wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("nodes-demote")
    else {
        panic!("the button")
    };
    assert_eq!(interactivity.aria.disabled, Some(true));
    assert!(interactivity.on_click.is_none());
    let none_waits = valset::Reply::Waiting {
        needed: 2,
        page: page(Vec::new()),
    };
    respond_voter(&mut cx, Ok(none_waits));
    click(&mut cx, "nodes-votes-retry");
    assert!(!cx.has_text(unread), "{:?}", cx.texts());
    assert!(cx.interactivity("nodes-demote").on_click.is_some());
}

fn respond_voter(cx: &mut TestAppContext, votes: Result<valset::Reply, Error>) {
    cx.host().handle::<Query<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Validators => {
                valset::Reply::Validators(vec![THIS.to_vec(), OTHER.to_vec()])
            }
            valset::Query::Memberships { .. } => valset::Reply::Memberships(page(vec![])),
            valset::Query::Voices { .. } => valset::Reply::Voices(vec![THIS.to_vec()]),
            valset::Query::Waiting { .. } => return votes.clone(),
            valset::Query::Seating { .. } => valset::Reply::Seating(None),
            valset::Query::Candidates => return Err(from_before_it_told()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

#[test]
fn a_vote_says_what_it_came_to() {
    let applied = |voted: Voted| Ended::Applied(abi::encode(&voted));
    let said = |ended| said(&Op::Vote(promotes()), ended).map_err(|undone| undone.why);
    assert_eq!(said(applied(Voted::Enacted)), Ok("Enacted".into()));
    assert_eq!(
        said(applied(Voted::Counted {
            votes: 2,
            needed: 2
        })),
        Ok(say!(votes_are_in).into())
    );
    assert_eq!(
        said(Ended::Applied(Vec::new())),
        Ok("Approved".into()),
        "landed, its output unreadable"
    );
    assert_eq!(
        said(applied(Voted::Counted {
            votes: 1,
            needed: 2
        })),
        Ok("Approved, 1 of 2 so far".into())
    );
    let refusal = Error::new("unauthorized", "only a validator may approve");
    assert_eq!(
        said(Ended::Refused(refusal)),
        Err("That didn’t go through: only a validator may approve".into())
    );
}

#[test]
fn a_vote_for_a_motion_others_passed_meanwhile_says_it_passed_and_names_the_block_it_was_read_at() {
    let mut cx = sheet(&THIS, 3, one_vote_for_the_resident());
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [joined(promotes())]);
    assert!(cx.has_text("Enacted"), "{:?}", cx.texts());
}

#[test]
fn a_vote_its_reader_declines_is_no_news_to_them() {
    let mut cx = sheet(&THIS, 3, Vec::new());
    cx.host()
        .refuse::<Submit<Valset>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx).len(), 1);
    assert!(!shows(&cx, "Nothing was done"), "{:?}", cx.texts());
    assert!(!is_disabled(&cx, "nodes-promote"));
}

#[test]
fn a_vote_in_doubt_waits_for_the_last_block_that_could_carry_it() {
    let mut cx = sheet(&THIS, 2, Vec::new());
    let heads = cx.host().stream::<ChainHeads>();
    let _changes = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<Submit<Valset>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [3; 32],
            until: 4201,
        })
    });
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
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

pub(super) fn connected_to(cx: &mut TestAppContext, chain: &str) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: chain.into(),
        signer: abi::hex(&THIS),
        account: Some(1),
        endpoint: String::new(),
        ..Default::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_vote_waiting_for_its_yes_is_gone_once_the_app_connects_to_another_network() {
    let mut cx = sheet(&THIS, 1, Vec::new());
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    assert!(cx.find("nodes-confirm").is_some());
    connected_to(&mut cx, "Other network");
    assert!(cx.find("nodes-confirm").is_none(), "{:?}", cx.texts());
    assert!(
        cx.find("nodes-promote").is_some(),
        "the key votes there too"
    );
    assert!(submitted(&cx).is_empty());
}

#[test]
fn a_vote_to_remove_a_member_takes_its_computer_out_of_the_network_whole() {
    let mut cx = sheet(&THIS, 2, Vec::new());
    click(&mut cx, "nodes-row-0");
    click(&mut cx, "nodes-remove");
    click(&mut cx, "nodes-confirm-yes");
    let out = halo_contract::Op::TakeOut {
        node: THIS.to_vec(),
    };
    assert_eq!(submitted(&cx), [voted(hosting_view::motion(&out))]);
    assert!(cx.has_text("Approved, 1 of 2 so far"));
}

#[test]
fn a_vote_is_told_on_the_page_a_link_opened_though_its_computer_is_gone_by_then() {
    let mut cx = sheet(&THIS, 2, Vec::new());
    let routes = cx.host().stream::<HostRoute>();
    routes.send(format!("node/{}", abi::hex(&OTHER)));
    cx.run_until_parked();
    click(&mut cx, "nodes-remove");
    let left = Network {
        validators: vec![THIS],
        ..Network::default()
    };
    cx.host().handle::<Query<Valset>>(move |query| match query {
        valset::Query::Memberships { .. } => {
            let this = membership(&THIS, "10.0.0.1:4000", valset::Role::Validator);
            Ok(valset::Reply::Memberships(page(vec![this])))
        }
        query => valset_answers(&left, query),
    });
    click(&mut cx, "nodes-confirm-yes");
    assert!(cx.find("nodes-remove").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Approved, 1 of 2 so far"), "{:?}", cx.texts());
}

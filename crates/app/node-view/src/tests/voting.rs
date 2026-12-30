//! The vote on one computer: who operates a node, what a reader whose key votes may vote about the
//! member picked, and a press that enacts asked first.
use super::*;
use crate::voting::said;
use identity_role::Reference;
use validators_role::{
    Motion, Op, Query as Asked, Reply, Seating, VoteStands, Voted, Voter, WhichVotes,
};
use view::Ended;
use view::methods::{
    HostRoute, HostSession, NamedChanges, ProgramDescribe, Session, Submit, Submitted, refusal,
};

pub(super) fn sheet(signer: &[u8], needed: u64, open: Vec<Open<VoteStands>>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    sheet_over(cx, signer, needed, open).0
}

pub(super) fn sheet_over(
    cx: TestAppContext,
    signer: &[u8],
    needed: u64,
    open: Vec<Open<VoteStands>>,
) -> (TestAppContext, Entity<Nodes>) {
    let network = Network {
        needed,
        open,
        ..Network::default()
    };
    sheet_of(cx, signer, network)
}

/// What a network answers of its computers, whose keys alone vote for them, and of the votes that are open.
#[derive(Clone)]
pub(super) struct Network {
    pub(super) validators: Vec<[u8; 2]>,
    pub(super) needed: u64,
    pub(super) open: Vec<Open<VoteStands>>,
    /// How RESIDENT stands before a vote, none where the network doesn't tell.
    pub(super) seating: Option<Seating>,
    /// How each resident beside it stands: OTHER first, where it doesn't validate, then one more computer each.
    pub(super) others: Vec<Seating>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            validators: vec![THIS, OTHER, UNLISTED],
            needed: 3,
            open: Vec::new(),
            seating: None,
            others: Vec::new(),
        }
    }
}

impl Network {
    fn answers(&self, query: Asked) -> Reply {
        match query {
            Asked::Computers { .. } => computers_of(&self.computers()),
            Asked::Voters => Reply::Voters(self.validators.iter().map(own_vote).collect()),
            Asked::Votes {
                of: WhichVotes::Open,
                ..
            } => Reply::Votes {
                needed: self.needed,
                page: page(self.open.clone()),
            },
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn computers(&self) -> Vec<Computer> {
        let validators = self.validators.iter();
        let validators = validators.map(|key| computer(key, address_of(key), Role::Validator));
        validators.chain(self.residents()).collect()
    }

    pub(super) fn residents(&self) -> Vec<Computer> {
        let mut others = self.others.iter();
        let mut residents = vec![resident(&RESIDENT, self.seating.as_ref())];
        if !self.validators.contains(&OTHER) {
            residents.push(resident(&OTHER, others.next()));
        }
        let further = others.zip(0x70..);
        residents.extend(further.map(|(seating, key)| resident(&[key, key], Some(seating))));
        residents
    }
}

fn address_of(key: &[u8]) -> Option<&'static str> {
    let known = [
        (THIS, "10.0.0.1:4000"),
        (OTHER, "10.0.0.2:4000"),
        (RESIDENT, "10.0.0.9:4000"),
    ];
    let its = known.iter().find(|(known, _)| known == key);
    its.map(|(_, address)| *address)
}

fn resident(key: &[u8], seating: Option<&Seating>) -> Computer {
    Computer {
        seating: seating.map(Open::of),
        ..computer(key, address_of(key), Role::Resident)
    }
}

/// The vote for the validator of `key`, which its node's own key casts.
fn own_vote(key: &[u8; 2]) -> Open<Voter> {
    Open::of(&Voter {
        key: key.to_vec(),
        computer: None,
        votes: None,
    })
}

pub(super) fn sheet_of(
    mut cx: TestAppContext,
    signer: &[u8],
    network: Network,
) -> (TestAppContext, Entity<Nodes>) {
    let needed = network.needed;
    cx.host()
        .handle::<Query<Validators>>(move |query| Ok(network.answers(query)));
    cx.host().handle::<ProgramDescribe>(|(_, op)| {
        Ok(Some(valset::describe(&abi::decode(&op).unwrap())))
    });
    cx.host().handle::<Submit<Validators>>(move |_| {
        Ok(view::testing::applied(abi::encode(&Voted::Counted {
            votes: 1,
            needed: needed.max(2),
        })))
    });
    cx.host().handle::<ChainTx>(move |_| {
        let vote = Receipt {
            program: VALSET.into(),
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
                target: VALSET.into(),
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

/// The open vote on `motion`, which nobody asked people for.
pub(super) fn open_vote(motion: Open<Motion>, voters: &[[u8; 2]]) -> VoteStands {
    let id = vote_view::open::id(motion.bytes());
    VoteStands {
        id: design::unhex(&id).expect("a sha256 in hex"),
        motion: Some(motion),
        voters: voters.iter().map(|voter| voter.to_vec()).collect(),
        from: None,
        asked: None,
        passed: None,
    }
}

pub(super) fn vote_for_the_resident(voters: &[[u8; 2]]) -> Vec<Open<VoteStands>> {
    vec![Open::of(&open_vote(Open::of(&promotes()), voters))]
}

pub(super) fn one_vote_for_the_resident() -> Vec<Open<VoteStands>> {
    vote_for_the_resident(&[OTHER])
}

pub(super) fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Validators>>()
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

pub(super) fn operators() -> [identity_role::Profile; 2] {
    let agent = identity_role::Profile {
        number: 11,
        name: "validator vps".into(),
        kind: identity_role::Kind::Program {
            script: None,
            manager: 10,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
        },
    };
    let ada = identity_role::Profile {
        number: 10,
        name: "ada".into(),
        kind: identity_role::Kind::User,
    };
    [agent, ada]
}

#[test]
fn a_row_says_who_operates_a_node_or_that_it_is_on_no_account() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    let parked = identity_role::Profile {
        number: 12,
        name: "parked".into(),
        kind: identity_role::Kind::Program {
            script: None,
            manager: 10,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Suspended,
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
    let asked = cx.host().requests::<Query<identity_role::Contract>>();
    let is_of_a_key = |of: &Reference| matches!(of, Reference::Key(_));
    let holders = asked.iter().filter(|query| match query {
        identity_role::Query::Who { are } => are.iter().any(is_of_a_key),
        _ => false,
    });
    assert_eq!(holders.count(), 1, "{asked:?}");
}

#[test]
fn a_refused_operator_read_marks_every_row_and_keeps_the_list() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    cx.host()
        .refuse::<Query<identity_role::Contract>>("unavailable", "identity is restarting");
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
    let stops = vote_view::ui::stops_with(validators_role::Few::of(4).unwrap());
    assert!(asks.contains(&stops), "{asks:?}");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [voted(promotes())]);
    assert!(cx.has_text("Approved, 1 of 2 so far"));
}

#[test]
fn the_only_validator_is_offered_neither_way_out_and_is_told_why() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let network = Network {
        validators: vec![THIS],
        needed: 1,
        ..Network::default()
    };
    let (mut cx, _) = sheet_of(cx, &THIS, network);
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
    cx.host().never::<Submit<Validators>>();
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert!(cx.has_text(say!(sending_your_vote)));
    cx.host()
        .handle::<Submit<Validators>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
    cx.host().answer_held::<Submit<Validators>>();
    cx.run_until_parked();
    assert!(cx.has_text("Enacted") && !cx.has_text(say!(sending_your_vote)));
}

#[test]
fn a_vote_is_on_its_way_until_the_page_has_read_what_it_did() {
    let mut cx = sheet(&THIS, 3, Vec::new());
    click(&mut cx, "nodes-row-3");
    cx.host().never::<Query<Validators>>();
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx).len(), 1);
    let counted = "Approved, 1 of 3 so far";
    assert!(cx.has_text(say!(sending_your_vote)) && !cx.has_text(counted));
    assert!(is_disabled(&cx, "nodes-promote"));
    let network = Network::default();
    cx.host()
        .handle::<Query<Validators>>(move |query| Ok(network.answers(query)));
    cx.host().answer_held::<Query<Validators>>();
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
    cx.host().handle::<Submit<Validators>>(|_| {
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
    let later = Open::carried(vec![200, 1, 2, 3]);
    let later = Open::of(&open_vote(later, &[OTHER, UNLISTED]));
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
    let none_waits = Reply::Votes {
        needed: 2,
        page: page(Vec::new()),
    };
    respond_voter(&mut cx, Ok(none_waits));
    click(&mut cx, "nodes-votes-retry");
    assert!(!cx.has_text(unread), "{:?}", cx.texts());
    assert!(cx.interactivity("nodes-demote").on_click.is_some());
}

fn respond_voter(cx: &mut TestAppContext, votes: Result<Reply, Error>) {
    let network = Network {
        validators: vec![THIS, OTHER],
        ..Network::default()
    };
    cx.host()
        .handle::<Query<Validators>>(move |query| match query {
            Asked::Votes { .. } => votes.clone(),
            query => Ok(network.answers(query)),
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
        .handle::<Submit<Validators>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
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
        .refuse::<Submit<Validators>>(refusal::CONSENT_REFUSED, "the person did not confirm");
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
    cx.host().handle::<Submit<Validators>>(|_| {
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
    assert_eq!(submitted(&cx), [voted(crate::hosting::motion(&out))]);
    assert!(cx.has_text("Approved, 1 of 2 so far"));
}

#[test]
fn a_vote_is_told_on_the_page_a_link_opened_though_its_computer_is_gone_by_then() {
    let mut cx = sheet(&THIS, 2, Vec::new());
    let routes = cx.host().stream::<HostRoute>();
    routes.send(format!("node/{}", abi::hex(&OTHER)));
    cx.run_until_parked();
    click(&mut cx, "nodes-remove");
    let left = [computer(&THIS, address_of(&THIS), Role::Validator)];
    cx.host()
        .handle::<Query<Validators>>(move |query| match query {
            Asked::Computers { .. } => Ok(computers_of(&left)),
            query => Ok(Network::default().answers(query)),
        });
    click(&mut cx, "nodes-confirm-yes");
    assert!(cx.find("nodes-remove").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Approved, 1 of 2 so far"), "{:?}", cx.texts());
}

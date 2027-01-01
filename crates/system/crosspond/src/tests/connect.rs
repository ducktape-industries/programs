//! Two networks until both have said yes: one that asks waits for this one's people, what each lets the
//! other use, and this one connecting with another by its address.
use abi::version::Version;
use ducklink::{Brings, ChainId, Computer, Lets, NetworkLink};

use super::carriage::PROTOCOL;
use super::join::{Began, admits, began, refused_alike};
use super::*;
use crate::connect::{allows_key, answers, refused_key};
use crate::placed::Taking;
use crate::state::{ALLOWS, CHOSEN, KNOCKS, LINE, REQUESTS};
use ::program::requires::{self, Stated};

pub(super) const OTHER: &str = "crosspond/other";
pub(super) const WHY: &str = "We publish forge with you.";
const HALO: &[u8] = &[0x0f; 32];
pub(super) const FOUNDERS: &[u64] = &[1, 2, 3];
const OTHERS: &[u64] = &[4, 5, 6];

pub(super) fn two_protocols() -> Roles {
    let bound = [PROTOCOL, OTHER].map(|role| (role.to_owned(), BOARD.to_owned()));
    (roles().iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain(bound)
        .collect()
}

/// Whoever is asked about a role reads its program's code, and the board's says nothing of links.
pub(super) fn coded(chain: &mut MockChain) {
    let stated = requires::write(&Stated::default());
    every_program_carries(chain, requires::SECTION, &stated);
}

fn standing() -> MockChain {
    let mut chain = chain_with(two_protocols());
    coded(&mut chain);
    chain
}

#[test]
fn a_role_is_offered_in_its_words_a_protocol_without_any_by_its_name_and_no_other() {
    let more = ["push", "crosspond/forge-sync", "notes"];
    let more = more.map(|role| (role.to_owned(), BOARD.to_owned()));
    let filled = two_protocols();
    let filled = (filled.iter()).map(|(role, program)| (role.to_owned(), program.clone()));
    let mut chain = chain_with(filled.chain(more).collect());
    coded(&mut chain);
    let Reply::Usable(usable) = chain.query(PROGRAM, &Query::Usable).unwrap() else {
        panic!("what a network can use here");
    };
    let said: Vec<_> = (usable.iter())
        .map(|app| (app.role.as_str(), app.title.as_str(), app.one_sided))
        .collect();
    let offered = [
        (PROTOCOL, PROTOCOL, false),
        ("crosspond/forge-sync", "Repositories", false),
        (OTHER, OTHER, false),
        ("push", "Phone notifications", true),
    ];
    assert_eq!(said, offered);
}

pub(super) fn asks_first() -> MockChain {
    let chain = standing();
    stands(&chain, Position::Ask);
    chain
}

pub(super) fn stands(chain: &MockChain, door: Position) {
    vote(chain, &Op::SetDoor { door }).unwrap();
}

fn open_to_all(roles: &[&str]) -> Position {
    Position::Open {
        roles: owned(roles),
        greeting: None,
    }
}

fn owned(roles: &[&str]) -> Vec<String> {
    roles.iter().map(|role| (*role).to_owned()).collect()
}

pub(super) fn asks(roles: &[&str]) -> Asks {
    Asks {
        roles: owned(roles),
        why: WHY.into(),
    }
}

pub(super) fn network_of(founders: &[u64]) -> NetworkId {
    began(Version::Rooted, founders).network
}

/// What a relay lands here of the network these validators founded, as it joins: with what it asks for,
/// or as one that knows of no asking does.
pub(super) fn joins(founders: &[u64], asked: Option<Asks>) -> Op {
    let Began { network, beginning } = began(Version::Rooted, founders);
    let row = asked
        .iter()
        .map(|asks| (asks_key(&HERE), abi::encode(asks)));
    let epoch = Epoch {
        rows: row.collect(),
        ..Epoch::seated(founders, Vec::new())
    };
    let mut built = there(vec![epoch]).remove(0);
    let name = THERE_NAME.to_owned();
    match asked {
        None => Op::JoinFounded {
            network,
            name,
            genesis: GENESIS,
            beginning,
            links: Vec::new(),
            header: built.header,
            peer: THERE_LINK,
            opened: built.opened,
            halos: joining_relays(),
            halos_proof: built.relays,
        },
        Some(asks) => Op::AskToJoin {
            network,
            name,
            genesis: GENESIS,
            beginning,
            links: Vec::new(),
            header: built.header,
            peer: THERE_LINK,
            opened: built.opened,
            halos: joining_relays(),
            halos_proof: built.relays,
            asks,
            asks_proof: built.rows.remove(0),
        },
    }
}

pub(super) fn connection(chain: &MockChain, network: NetworkId) -> Option<Connection> {
    let asked = Query::Connection { network };
    ask(chain, &asked, |reply| match reply {
        Reply::Connection(connection) => Some(connection.map(|connection| *connection)),
        _ => None,
    })
}

pub(super) fn asked_of(chain: &MockChain, network: NetworkId) -> Option<Asked> {
    connection(chain, network)?.asks
}

pub(super) fn kept_out(chain: &MockChain) -> Vec<(NetworkId, String)> {
    let asked = Query::KeptOut {
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::KeptOut { networks, .. } => Some(networks),
        _ => None,
    })
}

fn position(chain: &MockChain) -> Position {
    ask(chain, &Query::Position, |reply| match reply {
        Reply::Position(position) => Some(position),
        _ => None,
    })
}

pub(super) fn accept(network: NetworkId, roles: &[&str], asked: Option<u64>) -> Op {
    Op::Accept {
        network,
        roles: owned(roles),
        asked,
    }
}

fn reading<T>(chain: &MockChain, read: impl FnOnce(&QueryCtx) -> T) -> T {
    read(&chain.host(PROGRAM).query(chain.env(PROGRAM)))
}

fn lets(answers: &[(&str, Answer)]) -> Allows {
    let mut allows = Allows::default();
    for (role, answer) in answers {
        allows.say(role, *answer);
    }
    allows
}

#[test]
fn a_network_that_asks_waits_and_the_yes_links_it_with_the_roles_it_names_alone() {
    let chain = asks_first();
    let network = network_of(FOUNDERS);
    let knows_no_asking = joins(FOUNDERS, None);
    let refused = submit(&chain, STRANGER, &knows_no_asking);
    assert_eq!(code_of(refused), answers::ASK);
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL, OTHER])));
    let waits = admits(&chain, &knocks, &[ADA, BO]).unwrap();
    assert_eq!(waits, Taking::Waits);
    submit(&chain, STRANGER, &knocks).unwrap();
    assert_eq!(link_of(&chain, LINK), None);
    let waiting = connection(&chain, network).unwrap();
    assert_eq!((waiting.name.as_str(), waiting.link), (THERE_NAME, None));
    let request = waiting.asks.unwrap();
    assert_eq!(request.roles, [PROTOCOL, OTHER]);
    assert_eq!(request.why.as_deref(), Some(WHY));
    for again in [&knows_no_asking, &knocks] {
        assert_eq!(code_of(submit(&chain, STRANGER, again)), answers::WAITS);
        refused_alike(&chain, again);
    }

    let yes = accept(network, &[PROTOCOL], Some(request.asked));
    assert_eq!(code_of(submit(&chain, USER, &yes)), code::UNAUTHORIZED);
    let to_another = accept(network, &[PROTOCOL], Some(request.asked + 1));
    assert_eq!(code_of(vote(&chain, &to_another)), code::WRONG_STATE);
    let to_nothing = accept(network, &[], Some(request.asked));
    assert_eq!(code_of(vote(&chain, &to_nothing)), code::INVALID_INPUT);
    let mistyped = accept(network, &["crosspond/bord"], Some(request.asked));
    assert_eq!(code_of(vote(&chain, &mistyped)), code::INVALID_INPUT);
    vote(&chain, &yes).unwrap();
    let connected = connection(&chain, network).unwrap();
    assert_eq!((connected.link, connected.asks), (Some(LINK), None));
    let answered = [(PROTOCOL, Answer::Named), (OTHER, Answer::Declined)];
    assert_eq!(connected.ours, lets(&answered));
    assert_eq!(link_of(&chain, LINK).unwrap().peer, Some(THERE_LINK));
    assert_eq!(code_of(vote(&chain, &yes)), code::WRONG_STATE);
}

#[test]
fn a_no_lasts_whatever_the_door_says_until_somebody_here_names_the_network() {
    let chain = asks_first();
    let network = network_of(FOUNDERS);
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL])));
    submit(&chain, STRANGER, &knocks).unwrap();
    let asked = asked_of(&chain, network).unwrap().asked;
    vote(&chain, &Op::Decline { network, asked }).unwrap();
    assert_eq!(connection(&chain, network), None);
    assert_eq!(kept_out(&chain), [(network, THERE_NAME.to_owned())]);
    assert_eq!(
        raw(&chain, &refused_key(&network)),
        Some(abi::encode(&THERE_NAME.to_owned()))
    );
    for door in [Position::Ask, open_to_all(&[PROTOCOL])] {
        stands(&chain, door);
        for join in [&knocks, &joins(FOUNDERS, None)] {
            assert_eq!(code_of(submit(&chain, STRANGER, join)), answers::REFUSED);
            refused_alike(&chain, join);
        }
    }
    vote(&chain, &accept(network, &[PROTOCOL], None)).unwrap();
    assert_eq!(kept_out(&chain), []);
    submit(&chain, STRANGER, &joins(FOUNDERS, None)).unwrap();
    assert_eq!(connection(&chain, network).unwrap().link, Some(LINK));
}

#[test]
fn a_network_kept_out_loses_its_links_and_parting_from_it_makes_it_a_stranger_again() {
    let chain = standing();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PROTOCOL, vec![LINK]);
    let itself = Op::Refuse { network: HERE };
    assert_eq!(code_of(vote(&chain, &itself)), code::INVALID_INPUT);
    let refuse = Op::Refuse { network: THERE };
    assert_eq!(code_of(submit(&chain, USER, &refuse)), code::UNAUTHORIZED);
    vote(&chain, &refuse).unwrap();
    assert!(link_of(&chain, LINK).unwrap().closed);
    assert_eq!(connection(&chain, THERE), None);
    assert_eq!(kept_out(&chain), [(THERE, THERE_NAME.to_owned())]);
    let parts = Op::Decide {
        network: THERE,
        decision: Decision::Part,
    };
    vote(&chain, &parts).unwrap();
    assert_eq!(kept_out(&chain), []);
}

#[test]
fn a_join_that_waited_is_over_once_its_network_is_named_and_linked() {
    let chain = asks_first();
    let network = network_of(FOUNDERS);
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL])));
    submit(&chain, STRANGER, &knocks).unwrap();
    let named = Op::Decide {
        network,
        decision: Decision::Take {
            role: PORT.into(),
            welcome: None,
        },
    };
    vote(&chain, &named).unwrap();
    submit(&chain, STRANGER, &knocks).unwrap();
    let connected = connection(&chain, network).unwrap();
    assert_eq!((connected.link, connected.asks), (Some(LINK), None));
    assert!(!reading(&chain, |ctx| KNOCKS.has(ctx, &network)));
    assert_eq!(reading(&chain, |ctx| LINE.all(ctx).unwrap()), []);
}

#[test]
fn a_network_that_asks_for_no_app_this_one_runs_waits_for_nobody() {
    let chain = asks_first();
    let knocks = joins(FOUNDERS, Some(asks(&["crosspond/nowhere"])));
    assert_eq!(
        code_of(submit(&chain, STRANGER, &knocks)),
        code::INVALID_INPUT
    );
    assert_eq!(connection(&chain, network_of(FOUNDERS)), None);
    let too_long = Asks {
        why: "a".repeat(LONGEST_WHY + 1),
        ..asks(&[PROTOCOL])
    };
    refused_alike(&chain, &joins(FOUNDERS, Some(too_long)));
    refused_alike(&chain, &joins(FOUNDERS, Some(asks(&[]))));
}

#[test]
fn a_full_line_takes_no_other_stranger_and_moving_the_door_empties_it() {
    let chain = asks_first();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for waits in 100..100 + crate::admit::MOST_WAITING as u64 {
        LINE.put(&ctx, &waits, &[u8::try_from(waits).unwrap(); 32]);
    }
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL])));
    refused_alike(&chain, &knocks);
    assert_eq!(connection(&chain, network_of(FOUNDERS)), None);
    for (waits, _) in LINE.all(&ctx).unwrap() {
        LINE.remove(&ctx, &waits);
    }
    submit(&chain, STRANGER, &knocks).unwrap();
    assert!(asked_of(&chain, network_of(FOUNDERS)).is_some());
    stands(&chain, open_to_all(&[PROTOCOL]));
    assert_eq!(connection(&chain, network_of(FOUNDERS)), None);
    submit(&chain, STRANGER, &knocks).unwrap();
    let by_the_door = connection(&chain, network_of(FOUNDERS)).unwrap();
    assert_eq!(by_the_door.ours, lets(&[(PROTOCOL, Answer::Door)]));
}

/// What the network these validators seat lets this one use, a list a close.
fn proves(chain: &MockChain, seats: &[u64], lists: &[Allows]) -> Vec<Op> {
    let link = link_of(chain, LINK).unwrap();
    let at = |list: &Allows| Epoch {
        rows: vec![(allows_key(&HERE), abi::encode(list))],
        ..Epoch::seated(seats, Vec::new())
    };
    let mut closes = vec![Epoch::seated(seats, Vec::new())];
    closes.extend(lists.iter().map(at));
    let built = there(closes);
    let proven = built.into_iter().skip(1).zip(lists);
    proven
        .map(|(mut built, list)| Op::Rows {
            link: LINK,
            rows: Rows {
                height: built.height,
                header: Some(built.header),
                rows: vec![Row {
                    key: allows_key(&HERE),
                    value: abi::encode(list),
                    proof: built.rows.remove(0),
                }],
            },
        })
        .inspect(|_| assert!(!link.closed))
        .collect()
}

#[test]
fn what_a_network_our_people_linked_lets_us_use_is_no_question_until_it_lets_us_use_more() {
    let chain = standing();
    open(&chain, &[1, 2, 3, 4]);
    let first = lets(&[(PROTOCOL, Answer::Named)]);
    let more = lets(&[(PROTOCOL, Answer::Named), (OTHER, Answer::Named)]);
    let lists = proves(
        &chain,
        &[1, 2, 3, 4],
        &[first.clone(), more.clone(), more.clone()],
    );
    submit(&chain, STRANGER, &lists[0]).unwrap();
    let linked = connection(&chain, THERE).unwrap();
    assert_eq!(linked.theirs, Some(first));
    assert_eq!(linked.ours, lets(&[(PROTOCOL, Answer::Declined)]));
    assert_eq!(linked.asks, None);

    submit(&chain, STRANGER, &lists[1]).unwrap();
    let request = asked_of(&chain, THERE).unwrap();
    assert_eq!((request.roles, request.why), (owned(&[OTHER]), None));
    let network = THERE;
    let asked = request.asked;
    vote(&chain, &Op::Decline { network, asked }).unwrap();
    submit(&chain, STRANGER, &lists[2]).unwrap();
    let declined = connection(&chain, THERE).unwrap();
    assert_eq!((declined.link, declined.asks), (Some(LINK), None));
    let answered = [(PROTOCOL, Answer::Declined), (OTHER, Answer::Declined)];
    assert_eq!(declined.ours, lets(&answered));
    assert_eq!(declined.theirs, Some(more));
    vote(&chain, &accept(THERE, &[OTHER], None)).unwrap();
    let ours = connection(&chain, THERE).unwrap().ours;
    assert_eq!(ours.answer(OTHER), Some(Answer::Named));
    assert_eq!(ours.answer(PROTOCOL), Some(Answer::Declined));
}

#[test]
fn an_older_list_than_the_one_kept_changes_nothing() {
    let chain = standing();
    open(&chain, &[1, 2, 3, 4]);
    let (before, after) = (lets(&[(OTHER, Answer::Named)]), Allows::default());
    let lists = proves(&chain, &[1, 2, 3, 4], &[before, after.clone()]);
    submit(&chain, STRANGER, &lists[1]).unwrap();
    let _ = submit(&chain, STRANGER, &lists[0]);
    let linked = connection(&chain, THERE).unwrap();
    assert_eq!((linked.theirs, linked.asks), (Some(after), None));
}

#[test]
fn a_change_made_by_hand_answers_what_was_asked() {
    let chain = standing();
    open(&chain, &[1, 2, 3, 4]);
    let more = lets(&[(PROTOCOL, Answer::Named), (OTHER, Answer::Named)]);
    let lists = proves(&chain, &[1, 2, 3, 4], &[Allows::default(), more]);
    for list in &lists {
        submit(&chain, STRANGER, list).unwrap();
    }
    let first = asked_of(&chain, THERE).unwrap();
    assert_eq!(first.roles, [PROTOCOL, OTHER]);
    let role = PROTOCOL.into();
    let by_hand = Op::Decide {
        network: THERE,
        decision: Decision::StopTaking { role },
    };
    vote(&chain, &by_hand).unwrap();
    let second = asked_of(&chain, THERE).unwrap();
    assert_eq!(second.roles, [OTHER]);
    assert_ne!(first.asked, second.asked);
    let late = accept(THERE, &[PROTOCOL, OTHER], Some(first.asked));
    assert_eq!(code_of(vote(&chain, &late)), code::WRONG_STATE);
}

#[test]
fn behind_a_shut_door_a_network_nobody_named_is_asked_about_no_more() {
    let chain = standing();
    stands(&chain, open_to_all(&[PROTOCOL]));
    submit(&chain, STRANGER, &joins(FOUNDERS, None)).unwrap();
    let network = network_of(FOUNDERS);
    let more = lets(&[(PROTOCOL, Answer::Named), (OTHER, Answer::Named)]);
    let lists = proves(&chain, FOUNDERS, &[more]);
    submit(&chain, STRANGER, &lists[0]).unwrap();
    assert_eq!(asked_of(&chain, network).unwrap().roles, [OTHER]);
    stands(&chain, Position::Shut);
    let connected = connection(&chain, network).unwrap();
    assert_eq!((connected.link, connected.asks), (Some(LINK), None));
}

fn network_link(network: NetworkId, set: [u8; 16], lets: Lets) -> NetworkLink {
    let computer = Computer {
        key: vec![3; 32],
        at: vec!["relay.there.example:9100".into()],
    };
    NetworkLink {
        network: ChainId::of(THERE_NAME, &network).unwrap(),
        brings: Some(Brings {
            lets,
            genesis: network,
            set,
            introducers: Vec::new(),
            computers: vec![computer],
        }),
    }
}

fn goes_by(seats: &[u64]) -> [u8; 16] {
    let trust = ::light::Trust {
        network: THERE_NAME.into(),
        epoch_length: EPOCH_LENGTH,
        epoch: 0,
        validators: seat_keys(seats),
    };
    trust.set()
}

pub(super) fn address_of(network: NetworkId) -> String {
    network_link(network, goes_by(FOUNDERS), Lets::OwnDevice).to_string()
}

pub(super) fn connects(address: String) -> Op {
    Op::ConnectWith {
        address,
        roles: owned(&[PROTOCOL]),
        why: WHY.into(),
    }
}

fn labels(chain: &MockChain, paths: &[[&str; 2]]) -> Vec<Option<String>> {
    let paths = (paths.iter()).map(|path| path.map(str::to_owned).to_vec());
    let asked = Query::LinkPreviews(store::labels::LinkPreviews {
        paths: paths.collect(),
        page: store::PageRequest::first(20),
    });
    let labels = ask(chain, &asked, |reply| match reply {
        Reply::LinkPreviews(labels) => Some(labels.items),
        _ => None,
    });
    labels.into_iter().map(|(_, label)| label).collect()
}

fn stage(chain: &MockChain, network: NetworkId) -> Option<(u64, Stage)> {
    let connecting = connection(chain, network)?.connecting?;
    Some((connecting.attempt, connecting.stage))
}

fn founded(began: &Began, built: &Built) -> Op {
    Op::Founded {
        network: began.network,
        name: THERE_NAME.into(),
        genesis: GENESIS,
        beginning: began.beginning.clone(),
        links: Vec::new(),
        header: built.header.clone(),
        halos: joining_relays(),
        halos_proof: built.relays.clone(),
    }
}

/// The network at the address as its computer proves it, then as it linked back.
fn linking_back(seats: &[u64]) -> Vec<Built> {
    let linked = Epoch {
        opened: Some(opened_here(Some(LINK))),
        ..Epoch::seated(seats, Vec::new())
    };
    there(vec![Epoch::seated(seats, Vec::new()), linked])
}

fn finding() -> MockChain {
    let chain = standing();
    spoken_for(&chain);
    chain
}

#[test]
fn an_address_is_all_it_takes_to_connect_with_a_network_whether_its_id_proves_it_or_not() {
    for version in [Version::Rooted, Version::First] {
        let chain = finding();
        let there = began(version, FOUNDERS);
        let network = there.network;
        let connect = connects(address_of(network));
        assert_eq!(code_of(submit(&chain, USER, &connect)), code::UNAUTHORIZED);
        vote(&chain, &connect).unwrap();
        assert_eq!(stage(&chain, network), Some((1, Stage::Finding)));
        let asked = raw(&chain, &asks_key(&network));
        assert_eq!(asked, Some(abi::encode(&asks(&[PROTOCOL]))));

        let [found, linked]: [Built; 2] = linking_back(FOUNDERS).try_into().ok().unwrap();
        let op = founded(&there, &found);
        assert_eq!(code_of(submit(&chain, STRANGER, &op)), code::UNAUTHORIZED);
        submit(&chain, HALO, &op).unwrap();
        let asking = Stage::Asking { link: LINK };
        assert_eq!(stage(&chain, network), Some((1, asking)));
        assert_eq!(code_of(submit(&chain, HALO, &op)), code::WRONG_STATE);
        let said = [
            (
                "no computer of it answers",
                Some("no computer of it answers"),
            ),
            (answers::IS_SHUT, Some(answers::IS_SHUT)),
            (answers::IS_ASKED, None),
        ];
        for (why, stuck) in said {
            let waits = Op::Stuck {
                link: LINK,
                way: Way::Writing,
                why: Some(why.into()),
            };
            submit(&chain, HALO, &waits).unwrap();
            assert!(link_of(&chain, LINK).unwrap().refused.is_some());
            let connected = connection(&chain, network).unwrap();
            assert_eq!(connected.stuck.as_deref(), stuck);
        }
        let confirm = Op::Confirm {
            link: LINK,
            peer: THERE_LINK,
            header: linked.header,
            opened: linked.opened,
        };
        submit(&chain, STRANGER, &confirm).unwrap();
        let connected = connection(&chain, network).unwrap();
        assert_eq!((connected.link, connected.connecting), (Some(LINK), None));
        assert_eq!(connected.ours, lets(&[(PROTOCOL, Answer::Named)]));
        assert_eq!(connected.stuck, None, "it waits for its people no more");
        assert_eq!(raw(&chain, &asks_key(&network)), None);
    }
}

#[test]
fn a_network_found_at_its_address_speaks_by_the_link_the_vote_opened_to_it_meanwhile() {
    let chain = finding();
    let there = began(Version::Rooted, FOUNDERS);
    let network = there.network;
    vote(&chain, &connects(address_of(network))).unwrap();
    let trusted = seat_keys(&[7, 8, 9]);
    let by_hand = open_op(network, THERE_NAME, EPOCH_LENGTH, trusted, None);
    vote(&chain, &by_hand).unwrap();
    let [found, _]: [Built; 2] = linking_back(FOUNDERS).try_into().ok().unwrap();
    let found = submit(&chain, HALO, &founded(&there, &found));
    assert_eq!(code_of(found), code::NOT_YET);
    assert_eq!(link_of(&chain, LINK + 1), None);
}

#[test]
fn a_request_judged_before_a_link_stood_opens_no_link_beside_it() {
    let chain = asks_first();
    let network = network_of(FOUNDERS);
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL])));
    submit(&chain, STRANGER, &knocks).unwrap();
    assert!(asked_of(&chain, network).is_some());
    let trusted = seat_keys(&[7, 8, 9]);
    let by_hand = open_op(network, THERE_NAME, EPOCH_LENGTH, trusted, None);
    vote(&chain, &by_hand).unwrap();
    assert_eq!(asked_of(&chain, network), None);
    vote(&chain, &accept(network, &[PROTOCOL], None)).unwrap();
    assert_eq!(link_of(&chain, LINK + 1), None);
}

#[test]
fn nobody_else_is_found_at_an_address_and_a_try_that_found_nobody_is_begun_again_by_anyone() {
    let chain = finding();
    let there_first = began(Version::First, FOUNDERS);
    let network = there_first.network;
    vote(&chain, &connects(address_of(network))).unwrap();
    let impostor = there(vec![Epoch::seated(&[7, 8, 9], Vec::new())]).remove(0);
    let posing = founded(&there_first, &impostor);
    assert_eq!(code_of(submit(&chain, HALO, &posing)), code::UNAUTHORIZED);

    let unreached = |attempt| Op::Unreached {
        network,
        attempt,
        why: "none of its computers answers".into(),
    };
    let by_no_halo = submit(&chain, STRANGER, &unreached(1));
    assert_eq!(code_of(by_no_halo), code::UNAUTHORIZED);
    submit(&chain, HALO, &unreached(1)).unwrap();
    let why = "none of its computers answers".into();
    assert_eq!(stage(&chain, network), Some((1, Stage::Unreached { why })));
    submit(&chain, STRANGER, &Op::LookAgain { network }).unwrap();
    assert_eq!(stage(&chain, network), Some((2, Stage::Finding)));
    let late = submit(&chain, HALO, &unreached(1));
    assert_eq!(code_of(late), code::WRONG_STATE);
}

#[test]
fn a_network_whose_people_say_no_proves_it_and_is_asked_again_by_a_new_connect_alone() {
    let chain = finding();
    let there_now = began(Version::Rooted, FOUNDERS);
    let network = there_now.network;
    vote(&chain, &connects(address_of(network))).unwrap();
    let refusal = abi::encode(&"here".to_owned());
    let refusing = Epoch {
        rows: vec![(refused_key(&HERE), refusal.clone())],
        ..Epoch::seated(FOUNDERS, Vec::new())
    };
    let built = there(vec![Epoch::seated(FOUNDERS, Vec::new()), refusing]);
    submit(&chain, HALO, &founded(&there_now, &built[0])).unwrap();
    let declined = |refused: Vec<u8>| Op::Declined {
        link: LINK,
        header: built[1].header.clone(),
        refused,
        proof: built[1].rows[0].clone(),
    };
    let unproven = submit(&chain, HALO, &declined(Vec::new()));
    assert_eq!(code_of(unproven), code::INVALID_INPUT);
    submit(&chain, HALO, &declined(refusal)).unwrap();
    assert!(link_of(&chain, LINK).unwrap().closed);
    assert_eq!(stage(&chain, network), Some((1, Stage::Declined)));
    let again = submit(&chain, STRANGER, &Op::LookAgain { network });
    assert_eq!(code_of(again), code::WRONG_STATE);
    vote(&chain, &connects(address_of(network))).unwrap();
    assert_eq!(stage(&chain, network), Some((2, Stage::Finding)));
}

#[test]
fn a_link_to_a_networks_page_reads_as_its_name_whether_it_asks_is_connected_or_kept_out() {
    let chain = asks_first();
    let network = network_of(FOUNDERS);
    let page = abi::hex(&network);
    let nobody = abi::hex(&[9; 32]);
    let named = Some(format!("The workspace {THERE_NAME}"));
    let read = || labels(&chain, &[["network", &page]]).remove(0);
    assert_eq!(read(), None);
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL])));
    submit(&chain, STRANGER, &knocks).unwrap();
    assert_eq!(read(), named);
    vote(&chain, &connects(address_of(network))).unwrap();
    let ours = LINK.to_string();
    let over = Some(format!("The connection with {THERE_NAME}"));
    let paths = [["link", &ours], ["link", "9"], ["network", &nobody]];
    assert_eq!(labels(&chain, &paths), [over, None, None]);
    vote(&chain, &Op::Refuse { network }).unwrap();
    assert_eq!(read(), named);
}

#[test]
fn two_networks_that_enter_each_others_address_meet_whichever_comes_first() {
    let waited = asks_first();
    let network = network_of(FOUNDERS);
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL, OTHER])));
    submit(&waited, STRANGER, &knocks).unwrap();
    vote(&waited, &connects(address_of(network))).unwrap();
    let connected = connection(&waited, network).unwrap();
    assert_eq!((connected.link, connected.asks), (Some(LINK), None));
    let ours = lets(&[(PROTOCOL, Answer::Named), (OTHER, Answer::Declined)]);
    assert_eq!(
        connected.ours, ours,
        "what it asks for and is not named is a no"
    );
    assert_eq!(connected.connecting, None);

    let found = finding();
    vote(&found, &connects(address_of(network))).unwrap();
    let built = there(vec![Epoch::seated(FOUNDERS, Vec::new())]).remove(0);
    submit(
        &found,
        HALO,
        &founded(&began(Version::Rooted, FOUNDERS), &built),
    )
    .unwrap();
    submit(&found, STRANGER, &knocks).unwrap();
    let connected = connection(&found, network).unwrap();
    assert_eq!((connected.link, connected.connecting), (Some(LINK), None));
    assert_eq!(link_of(&found, LINK + 1), None);
}

#[test]
fn what_a_network_could_use_before_and_a_new_connect_leaves_out_is_off() {
    let chain = finding();
    let network = network_of(FOUNDERS);
    let connect = |roles: &[&str]| Op::ConnectWith {
        address: address_of(network),
        roles: owned(roles),
        why: WHY.into(),
    };
    vote(&chain, &connect(&[PROTOCOL, OTHER])).unwrap();
    vote(&chain, &connect(&[OTHER])).unwrap();
    let ours = connection(&chain, network).unwrap().ours;
    let alone = lets(&[(PROTOCOL, Answer::Declined), (OTHER, Answer::Named)]);
    assert_eq!(ours, alone);
}

#[test]
fn a_link_that_is_no_other_networks_address_connects_with_nobody() {
    let chain = finding();
    let network = network_of(FOUNDERS);
    let set = goes_by(FOUNDERS);
    let invites = network_link(network, set, Lets::Invited([7; 32]));
    let mut finds_nobody = network_link(network, set, Lets::OwnDevice);
    if let Some(brings) = &mut finds_nobody.brings {
        brings.computers.clear();
    }
    let names_alone = NetworkLink {
        brings: None,
        ..finds_nobody.clone()
    };
    let its_own = network_link(HERE, set, Lets::OwnDevice);
    let links = [invites, finds_nobody, names_alone, its_own];
    let mut refusals: Vec<String> = links
        .iter()
        .map(|link| vote(&chain, &connects(link.to_string())).unwrap_err())
        .inspect(|refused| assert_eq!(refused.code, code::INVALID_INPUT))
        .map(|refused| refused.message)
        .collect();
    assert!(refusals[0].contains("invites a person"), "{refusals:?}");
    refusals.sort();
    refusals.dedup();
    assert_eq!(
        refusals.len(),
        links.len(),
        "each says what is wrong with it"
    );
}

#[test]
fn a_networks_own_address_is_its_link_with_the_computers_that_carry_its_links() {
    let chain = seated_at_founding(two_protocols());
    chain.at(0, GENESIS);
    chain.init(PROGRAM, &Founding::default()).unwrap();
    let address = || {
        ask(&chain, &Query::Address, |reply| match reply {
            Reply::Address(address) => Some(address),
            _ => None,
        })
    };
    assert_eq!(address(), None, "no computer carries its links yet");
    spoken_for(&chain);
    let text = address().unwrap();
    let home = ask(&chain, &Query::Home, |reply| match reply {
        Reply::Home(home) => Some(home),
        _ => None,
    });
    let brings = NetworkLink::read(&text).unwrap().brings.unwrap();
    assert_eq!((brings.lets, brings.genesis), (Lets::OwnDevice, home));
    let keys: Vec<Vec<u8>> = brings.computers.into_iter().map(|one| one.key).collect();
    assert_eq!(keys, [HALO]);
    let to_itself = vote(&chain, &connects(text)).unwrap_err();
    assert!(to_itself.message.contains("own address"), "{to_itself:?}");
}

#[test]
fn while_every_link_closes_no_list_counts_and_nobody_is_let_in() {
    let chain = asks_first();
    open(&chain, &[1, 2, 3, 4]);
    let elsewhere = open_op(
        ELSEWHERE,
        "elsewhere",
        EPOCH_LENGTH,
        seat_keys(&[2]),
        Some(9),
    );
    vote(&chain, &elsewhere).unwrap();
    open_port(&chain, PORT, vec![LINK, LINK + 1]);
    submit(&chain, STRANGER, &joins(OTHERS, Some(asks(&[PROTOCOL])))).unwrap();
    vote(&chain, &Op::CloseAll).unwrap();
    assert_eq!(position(&chain), Position::Shut);
    let takes = Query::Takes {
        role: PORT.into(),
        after: None,
        limit: None,
    };
    let taken = ask(&chain, &takes, |reply| match reply {
        Reply::Linked { links, .. } => Some(links),
        _ => None,
    });
    assert!(taken.is_empty());
    assert!(!link_of(&chain, LINK + 1).unwrap().closed);
    let named = accept(THERE, &[PROTOCOL], None);
    for refused in [
        &named,
        &Op::SetDoor {
            door: Position::Ask,
        },
    ] {
        assert_eq!(code_of(vote(&chain, refused)), code::WRONG_STATE);
    }
    chain.at(chain.env(PROGRAM).height + 3, 0);
    assert!(link_of(&chain, LINK + 1).unwrap().closed);
    let kept = reading(&chain, |ctx| {
        (ALLOWS.all(ctx).unwrap(), REQUESTS.all(ctx).unwrap())
    });
    assert_eq!(kept, (Vec::new(), Vec::new()));
    stands(&chain, Position::Ask);
}

#[test]
fn what_earlier_builds_kept_in_four_tables_is_one_list_a_network_as_this_one_lands() {
    use store::Map;
    const PORTS: Map<String, Vec<LinkId>> = Map::new("ports/");
    const TAKES: Map<(NetworkId, String), Option<Vec<u8>>> = Map::new("takes/");
    const JOINED: Map<LinkId, Vec<String>> = Map::new("joined-roles/");
    const DOOR: Item<Option<Door>> = Item::new("door");
    const LET_IN: NetworkId = [0x44; 32];
    const NOT_YET: NetworkId = [0x55; 32];

    let chain = chain();
    for (network, peer) in [(THERE, 1), (ELSEWHERE, 2), (LET_IN, 3), (THERE, 4)] {
        let opening = open_op(
            network,
            THERE_NAME,
            EPOCH_LENGTH,
            seat_keys(&[1]),
            Some(peer),
        );
        vote(&chain, &opening).unwrap();
    }
    vote(&chain, &Op::Close { link: 4 }).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for network in [THERE, ELSEWHERE, LET_IN] {
        ALLOWS.remove(&ctx, &network);
        CHOSEN.remove(&ctx, &network);
    }
    let role = || PORT.to_owned();
    PORTS.put(&ctx, &role(), &vec![1, 4]);
    TAKES.put(&ctx, &(ELSEWHERE, role()), &Some(vec![3]));
    TAKES.put(&ctx, &(NOT_YET, role()), &Some(vec![3]));
    JOINED.put(&ctx, &1, &vec![role(), PUSH.into()]);
    JOINED.put(&ctx, &3, &vec![role()]);
    let door = Door {
        roles: vec![role()],
        welcome: Some(Welcome {
            role: role(),
            op: vec![3],
        }),
    };
    DOOR.put(&ctx, &Some(door.clone()));

    for _ in 0..2 {
        chain
            .upgrade(PROGRAM, abi::BlobId::Sha256([9; 32]))
            .unwrap();
        let ours = |network| reading(&chain, |ctx| ALLOWS.get(ctx, &network).unwrap());
        let named = Some(lets(&[(PORT, Answer::Named)]));
        let both = [(PORT, Answer::Named), (PUSH, Answer::Door)];
        assert_eq!(ours(THERE), Some(lets(&both)));
        assert_eq!(ours(ELSEWHERE), named);
        assert_eq!(ours(NOT_YET), named);
        assert_eq!(ours(LET_IN), Some(lets(&[(PORT, Answer::Door)])));
        let greeting = Greeting {
            role: role(),
            op: [vec![3], abi::encode(&LinkId::default())].concat(),
        };
        let open = Position::Open {
            roles: vec![role()],
            greeting: Some(greeting),
        };
        assert_eq!(position(&chain), open);
        let older = |key: &Vec<u8>| {
            ["ports/", "takes/", "joined-roles/"]
                .iter()
                .any(|table| key.starts_with(table.as_bytes()))
        };
        assert!(!chain.host(PROGRAM).borrow().state.keys().any(older));
        assert_eq!(raw(&chain, b"door"), None);
    }
    let older_builds_ask = ask(&chain, &Query::Door, |reply| match reply {
        Reply::Door(door) => Some(door),
        _ => None,
    });
    assert_eq!(older_builds_ask, Some(door));
    let welcomed = || {
        let posts = posts(&chain).into_iter().map(|(_, text)| text);
        posts.collect::<Vec<_>>()
    };
    assert_eq!(welcomed(), Vec::<String>::new());
    let opening = open_op(NOT_YET, "later", EPOCH_LENGTH, seat_keys(&[1]), Some(5));
    vote(&chain, &opening).unwrap();
    assert_eq!(welcomed(), ["welcomed 5"]);
}

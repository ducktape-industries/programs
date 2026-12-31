//! Decide: what is taken from a network by its id, over the links open now and those made later, the
//! welcome sent once over each, and parting from it.
use super::join::{built, door, join};
use super::reaching::{offered, reach, reaching};
use super::*;

fn decide(chain: &MockChain, network: NetworkId, decision: Decision) -> Result<Vec<u8>, Error> {
    vote(chain, &Op::Decide { network, decision })
}

fn take(chain: &MockChain, network: NetworkId) {
    let decision = Decision::Take {
        role: PORT.into(),
        welcome: Some(vec![3]),
    };
    decide(chain, network, decision).unwrap();
}

fn stop_taking(chain: &MockChain) {
    let role = PORT.into();
    decide(chain, THERE, Decision::StopTaking { role }).unwrap();
}

fn role_from(chain: &MockChain, network: NetworkId) -> (Option<LinkId>, bool) {
    let role = PORT.into();
    let asked = Query::RoleFrom { network, role };
    ask(chain, &asked, |reply| match reply {
        Reply::RoleFrom(RoleFrom { open, decided }) => Some((open, decided)),
        _ => None,
    })
}

fn linked_with(chain: &MockChain, network: NetworkId) -> Option<Tie> {
    ask(chain, &Query::LinkedWith { network }, |reply| match reply {
        Reply::LinkedWith(tie) => Some(tie),
        _ => None,
    })
}

fn tie(open: Option<LinkId>) -> Option<Tie> {
    Some(Tie { open })
}

fn taken_from(chain: &MockChain) -> Vec<LinkId> {
    let asked = Query::Takes {
        role: PORT.into(),
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Linked { links, .. } => Some(links),
        _ => None,
    })
}

fn texts(chain: &MockChain) -> Vec<String> {
    posts(chain).into_iter().map(|(_, text)| text).collect()
}

fn opened_by(chain: &MockChain, link: LinkId, role: &str) -> Option<OpenedBy> {
    let role = role.into();
    ask(
        chain,
        &Query::OpenedBy { link, role },
        |reply| match reply {
            Reply::OpenedBy(by) => Some(by),
            _ => None,
        },
    )
}

fn opened(chain: &MockChain, network: NetworkId, peer: Option<LinkId>) -> LinkId {
    let opening = open_op(
        network,
        THERE_NAME,
        EPOCH_LENGTH,
        seat_keys(&[1, 2, 3, 4]),
        peer,
    );
    abi::decode(&vote(chain, &opening).unwrap()).unwrap()
}

#[test]
fn a_role_decided_on_before_any_link_opens_as_the_link_does_and_welcomes_once() {
    let chain = chain();
    assert_eq!(role_from(&chain, THERE), (None, false));
    take(&chain, THERE);
    assert_eq!(role_from(&chain, THERE), (None, true));
    assert_eq!(linked_with(&chain, THERE), None);
    assert!(texts(&chain).is_empty());
    let link = open(&chain, &[1, 2, 3, 4]);
    assert_eq!(role_from(&chain, THERE), (Some(link), true));
    assert_eq!(linked_with(&chain, THERE), tie(Some(link)));
    assert_eq!(taken_from(&chain), [link]);
    assert_eq!(texts(&chain), [format!("welcomed {link}")]);
    take(&chain, THERE);
    assert_eq!(texts(&chain), [format!("welcomed {link}")]);
    let another = opened(&chain, THERE, Some(THERE_LINK + 1));
    assert_eq!(taken_from(&chain), [link, another]);
    assert_eq!(role_from(&chain, THERE), (Some(another), true));
}

#[test]
fn a_link_whose_other_end_is_not_known_yet_waits_and_other_networks_are_left_as_they_were() {
    let chain = chain();
    let elsewhere = opened(&chain, ELSEWHERE, Some(3));
    open_port(&chain, PORT, vec![elsewhere]);
    let waiting = opened(&chain, THERE, None);
    take(&chain, THERE);
    assert_eq!(role_from(&chain, THERE), (None, true));
    assert_eq!(linked_with(&chain, THERE), None);
    assert_eq!(role_from(&chain, ELSEWHERE), (Some(elsewhere), true));
    assert_eq!(taken_from(&chain), [elsewhere, waiting]);
    let link = opened(&chain, THERE, Some(THERE_LINK));
    assert_eq!(role_from(&chain, THERE), (Some(link), true));
    assert_eq!(taken_from(&chain), [elsewhere, waiting, link]);
    assert_eq!(texts(&chain), [format!("welcomed {link}")]);
    stop_taking(&chain);
    assert_eq!(taken_from(&chain), [elsewhere]);
    assert_eq!(role_from(&chain, THERE), (None, false));
    assert_eq!(linked_with(&chain, THERE), tie(Some(link)));
    decide(&chain, THERE, Decision::Part).unwrap();
    let is_closed = |link| link_of(&chain, link).unwrap().closed;
    assert!(is_closed(waiting));
    assert!(is_closed(link));
    assert!(!is_closed(elsewhere));
    assert_eq!(linked_with(&chain, THERE), tie(None));
}

#[test]
fn a_port_names_the_networks_of_its_links_and_shuts_each_one_it_leaves_out() {
    let chain = chain();
    let elsewhere = opened(&chain, ELSEWHERE, Some(3));
    let link = open(&chain, &[1, 2, 3, 4]);
    take(&chain, THERE);
    open_port(&chain, PORT, vec![link, elsewhere]);
    let port = |from: Vec<LinkId>| {
        let role = PORT.into();
        vote(&chain, &Op::Port { role, from })
    };
    assert_eq!(taken_from(&chain), [elsewhere, link]);
    port(vec![elsewhere]).unwrap();
    assert_eq!(taken_from(&chain), [elsewhere]);
    assert_eq!(role_from(&chain, THERE), (None, false));
    take(&chain, THERE);
    assert_eq!(taken_from(&chain), [elsewhere, link]);
    assert_eq!(code_of(port(vec![link + 1])), code::NOT_FOUND);
    assert_eq!(taken_from(&chain), [elsewhere, link]);
    port(Vec::new()).unwrap();
    assert!(taken_from(&chain).is_empty());
}

#[test]
fn a_link_the_door_let_in_is_named_once_its_network_is_decided_on() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    join(&chain, &built(Vec::new())).unwrap();
    let by = || {
        let role = PORT.into();
        ask(
            &chain,
            &Query::OpenedBy { link: LINK, role },
            |reply| match reply {
                Reply::OpenedBy(by) => Some(by),
                _ => None,
            },
        )
    };
    assert_eq!(by(), Some(OpenedBy::Door));
    let told = texts(&chain);
    take(&chain, link_of(&chain, LINK).unwrap().network);
    assert_eq!(by(), Some(OpenedBy::Name));
    assert_eq!(taken_from(&chain), [LINK]);
    assert_eq!(texts(&chain), told, "it was welcomed as it came in");
}

#[test]
fn a_role_the_door_gave_a_link_is_taken_back_too() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    join(&chain, &built(Vec::new())).unwrap();
    assert_eq!(taken_from(&chain), [LINK]);
    let network = link_of(&chain, LINK).unwrap().network;
    let role = PORT.into();
    decide(&chain, network, Decision::StopTaking { role }).unwrap();
    assert!(taken_from(&chain).is_empty());
}

#[test]
fn parting_forgets_what_was_decided_and_gives_up_a_link_still_being_opened() {
    let chain = offered();
    take(&chain, THERE);
    vote(&chain, &reach(THERE)).unwrap();
    assert!(reaching(&chain).is_some());
    decide(&chain, THERE, Decision::Part).unwrap();
    assert_eq!(reaching(&chain), None);
    assert_eq!(role_from(&chain, THERE), (None, false));
    decide(&chain, THERE, Decision::Part).unwrap();
}

#[test]
fn only_the_vote_or_the_holder_decides() {
    let chain = chain();
    let decision = Decision::Part;
    let network = THERE;
    let by_a_person = submit(&chain, USER, &Op::Decide { network, decision });
    assert_eq!(code_of(by_a_person), code::UNAUTHORIZED);
}

const LIKE_PORT: &str = "crosspond/later";

fn open_like(like: &[&str]) -> Op {
    Op::OpenLike {
        role: LIKE_PORT.into(),
        like: like.iter().map(|role| (*role).into()).collect(),
    }
}

#[test]
fn a_role_opened_like_another_is_each_networks_as_it_has_that_one() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let let_in: LinkId = abi::decode(&join(&chain, &built(Vec::new())).unwrap()).unwrap();
    let named = opened(&chain, ELSEWHERE, Some(3));
    let without = opened(&chain, THERE, Some(THERE_LINK + 1));
    open_port(&chain, PORT, vec![named]);
    vote(&chain, &open_like(&["crosspond/nothing", PORT])).unwrap();
    for (link, by) in [
        (let_in, Some(OpenedBy::Door)),
        (named, Some(OpenedBy::Name)),
        (without, None),
    ] {
        assert_eq!(opened_by(&chain, link, LIKE_PORT), by, "link {link}");
        assert_eq!(opened_by(&chain, link, PORT), by, "link {link}");
    }
    let gives = ask(&chain, &Query::Door, |reply| match reply {
        Reply::Door(door) => Some(door),
        _ => None,
    });
    let roles = gives.map(|door| door.roles);
    assert_eq!(roles, Some(vec![PORT.to_owned(), LIKE_PORT.to_owned()]));
    vote(&chain, &open_like(&[PORT])).unwrap();
    assert_eq!(opened_by(&chain, let_in, LIKE_PORT), Some(OpenedBy::Door));
}

#[test]
fn a_role_opened_like_one_decided_on_waits_for_the_same_link() {
    let chain = chain();
    take(&chain, THERE);
    vote(&chain, &open_like(&[PORT])).unwrap();
    let link = opened(&chain, THERE, Some(THERE_LINK));
    assert_eq!(opened_by(&chain, link, LIKE_PORT), Some(OpenedBy::Name));
    assert_eq!(texts(&chain), [format!("welcomed {link}")]);
}

#[test]
fn whoever_decides_about_links_alone_opens_a_role_like_another_and_names_one() {
    let chain = chain();
    let by_no_vote = submit(&chain, STRANGER, &open_like(&[PORT]));
    assert_eq!(code_of(by_no_vote), code::UNAUTHORIZED);
    assert_eq!(code_of(vote(&chain, &open_like(&[]))), code::INVALID_INPUT);
}

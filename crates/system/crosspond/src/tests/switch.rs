//! The switch for the channel two networks share: what its link is called, and what a reader may send from
//! it as the link to that network comes up, fails to and ends.
use ::program::preview::LinkAction;
use crosspond_contract::offered::{CHANNEL, MESSAGES, Offered, TRY_AGAIN, TURN_OFF, TURN_ON};
use validators_role::Motion;

use super::reaching::offered;
use super::*;

fn path_to(network: NetworkId) -> Vec<String> {
    let offered = Offered {
        network,
        origin: "https://node.example:8443".into(),
    };
    let path = offered.path().unwrap();
    assert_eq!(Offered::read(&path), Some(offered));
    [CHANNEL.to_owned()].into_iter().chain(path).collect()
}

fn called(chain: &MockChain, path: Vec<String>) -> Option<String> {
    let asked = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![path],
        page: ::store::PageRequest::first(1),
    });
    let labels = ask(chain, &asked, |reply| match reply {
        Reply::LinkPreviews(labels) => Some(labels),
        _ => None,
    });
    labels.items.into_iter().next().unwrap().1
}

fn actions(chain: &MockChain, path: Vec<String>) -> Vec<LinkAction> {
    let asked = Query::LinkActions {
        path,
        reader: ALICE,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::LinkActions(actions) => Some(actions),
        _ => None,
    })
}

fn labels(actions: &[LinkAction]) -> Vec<&str> {
    actions.iter().map(|action| action.label.as_str()).collect()
}

/// The ops of crosspond that everybody who votes is asked for, in the order they are carried out.
fn asked_for(action: &LinkAction) -> Vec<Op> {
    let [sends] = action.sends.as_slice() else {
        panic!("one op: {action:?}");
    };
    assert_eq!(sends.program, VALIDATORS);
    let motion = match abi::decode(&sends.op).unwrap() {
        validators_role::Op::Propose { motion, note, .. } => {
            assert!(note.contains(THERE_NAME), "{note}");
            motion
        }
        op => panic!("nobody here votes alone: {op:?}"),
    };
    let motions = match motion {
        Motion::Together(parts) => parts.iter().map(|part| part.motion()).collect(),
        one => vec![one],
    };
    let op_of = |motion| match motion {
        Motion::Role { role, op } if role == role::CROSSPOND => abi::decode(&op).unwrap(),
        other => panic!("{other:?}"),
    };
    motions.into_iter().map(op_of).collect()
}

fn passes(chain: &MockChain, action: &LinkAction) {
    for op in asked_for(action) {
        vote(chain, &op).unwrap();
    }
}

fn opens(chain: &MockChain, peer: Option<LinkId>) -> LinkId {
    let open = Op::Open {
        network: THERE,
        name: THERE_NAME.into(),
        epoch_length: EPOCH_LENGTH,
        epoch: 1,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[1, 2, 3]),
        peer,
    };
    abi::decode(&vote(chain, &open).unwrap()).unwrap()
}

#[test]
fn only_a_network_known_here_has_a_switch() {
    let chain = offered();
    assert_eq!(
        called(&chain, path_to(THERE)),
        Some(format!("Chat with {THERE_NAME}"))
    );
    let mut cut_short = path_to(THERE);
    cut_short.pop();
    for path in [path_to(ELSEWHERE), cut_short] {
        assert_eq!(called(&chain, path.clone()), None);
        assert_eq!(actions(&chain, path), []);
    }
}

#[test]
fn a_switch_is_turned_on_off_and_on_again_as_the_link_comes_up_and_ends() {
    let chain = offered();
    let now = || actions(&chain, path_to(THERE));
    let off = now();
    assert_eq!(labels(&off), [TURN_ON]);
    let take = Op::Decide {
        network: THERE,
        decision: Decision::Take {
            role: MESSAGES.into(),
            welcome: None,
        },
    };
    let reach = Op::Reach {
        network: THERE,
        origin: "https://node.example:8443".into(),
    };
    assert_eq!(asked_for(&off[0]), [reach, take]);
    passes(&chain, &off[0]);
    assert_eq!(labels(&now()), [TURN_OFF], "while it connects");

    let link = opens(&chain, Some(1));
    let on = now();
    assert_eq!(labels(&on), [TURN_OFF]);
    passes(&chain, &on[0]);
    assert_eq!(labels(&now()), [TURN_ON]);
    passes(&chain, &now()[0]);
    assert_eq!(labels(&now()), [TURN_OFF], "over the link that stands");
    vote(&chain, &Op::Close { link }).unwrap();
    assert_eq!(labels(&now()), [TURN_ON], "the link ended");
    passes(&chain, &now()[0]);
    opens(&chain, None);
    assert_eq!(
        labels(&now()),
        [TURN_OFF],
        "a new link waits for its other end"
    );
}

#[test]
fn a_try_that_opened_no_link_is_made_again_by_anybody() {
    let chain = offered();
    passes(&chain, &actions(&chain, path_to(THERE))[0]);
    let refused = "no node answers there";
    super::reaching::fails(&chain, refused);
    let now = actions(&chain, path_to(THERE));
    assert_eq!(labels(&now), [TRY_AGAIN, TURN_OFF]);
    let [again] = now[0].sends.as_slice() else {
        panic!("one op: {now:?}");
    };
    assert_eq!(again.program, PROGRAM);
    let op = abi::decode(&again.op).unwrap();
    assert_eq!(op, Op::Seek { network: THERE });
    submit(&chain, STRANGER, &op).unwrap();
    assert_eq!(labels(&actions(&chain, path_to(THERE))), [TURN_OFF]);
}

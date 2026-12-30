//! A listener on the live-model-feed lane: the attempt it names is heard by whom model admits, over
//! an ask signed for this node, and any other stream ends with nothing written.
use abi::Scheme;
use abi::role::halo::{Arrived, QueryAt, StreamId};
use contract::feed::{self, Hearing};
use contract::{Query, Reply};
use program::lane_follow::{Followed, LANE_FOLLOW, statement};

use super::*;

const STREAM: StreamId = 9;
const KEY: &[u8] = b"a listener's key";
const SIGNATURE: &[u8] = b"signature";
const HEARING: Hearing = Hearing {
    call: 1,
    turn: 2,
    since: 40,
};

struct Listened {
    admits: Option<Scheme>,
    signed_for: [u8; 32],
}

impl Listened {
    fn answer(&self) -> Vec<LaneAsk> {
        let host = MockHost::default();
        let env = MockHost::env(contract::PROGRAM);
        let lane = feed::lane(contract::PROGRAM);
        let ask = abi::encode(&HEARING);
        let words = statement(&env.chain_id, &lane, &self.signed_for, &ask);
        host.borrow_mut().verifier =
            Some(Box::new(move |_, key, namespace, message, signature| {
                let ours = namespace == LANE_FOLLOW.as_bytes() && message == words;
                ours && key == KEY && signature == SIGNATURE
            }));
        let followed = Followed {
            ask,
            key: KEY.to_vec(),
            signature: SIGNATURE.to_vec(),
        };
        let mut body = vec![abi::encode(&followed), Vec::new()].into_iter();
        let opened = Event::Lane {
            lane,
            arrived: Arrived::Opened {
                stream: STREAM,
                from: Vec::new(),
                meta: Vec::new(),
            },
        };
        let mut said = Vec::new();
        let mut step = start::<ModelHalo>(host.exec(env.clone()), &abi::encode(&opened));
        loop {
            let parked = match step {
                Step::Done(done) => {
                    done.unwrap();
                    return said;
                }
                Step::Parked(parked) => parked,
            };
            let [asked] = host.take_calls().try_into().unwrap();
            let answer = match asked.target.as_str() {
                halo::PLACEMENT => placement(vec![halo::Capability::Secrets]),
                halo::QUERY_AT => self.ruled(&asked.payload),
                halo::LANE => match abi::decode(&asked.payload).unwrap() {
                    LaneAsk::Read { stream: STREAM } => body.next().unwrap(),
                    ask => {
                        said.push(ask);
                        Vec::new()
                    }
                },
                target => panic!("a listener's ask needs no {target}"),
            };
            step = resume(parked, env.clone(), asked.ticket, Ok(answer));
        }
    }

    fn ruled(&self, asked: &[u8]) -> Vec<u8> {
        let asked: QueryAt = abi::decode(asked).unwrap();
        assert_eq!(
            (asked.height, asked.program.as_str()),
            (HEARING.since, contract::PROGRAM)
        );
        let rules = Query::MayHear {
            call: HEARING.call,
            turn: HEARING.turn,
            node: NODE.to_vec(),
            key: KEY.to_vec(),
        };
        assert_eq!(abi::decode::<Query>(&asked.query).unwrap(), rules);
        abi::encode(&Reply::MayHear(self.admits))
    }
}

#[test]
fn a_listener_model_admits_hears_the_attempt_it_names() {
    let listened = Listened {
        admits: Some(Scheme::Ed25519),
        signed_for: NODE,
    };
    let hear = LaneAsk::Hear {
        feed: feed::named(HEARING.call, HEARING.turn),
        stream: STREAM,
    };
    assert_eq!(listened.answer(), [hear]);
}

#[test]
fn one_it_does_not_admit_or_whose_ask_was_signed_for_another_node_hears_nothing() {
    for (admits, signed_for) in [(None, NODE), (Some(Scheme::Ed25519), [8; 32])] {
        let listened = Listened { admits, signed_for };
        assert_eq!(listened.answer(), [LaneAsk::Finish { stream: STREAM }]);
    }
}

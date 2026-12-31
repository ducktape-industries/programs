//! What the door answers a carrier, over a host that answers each call the door makes.
use abi::open::Later;
use abi::role::halo::{
    Arrived, BLOBS_PUT, BLOBS_READ, BlobsAsk, BlobsPut, HttpAnswer, LAND, LANE as LANE_TARGET,
    LaneAsk, QUERY, QueryAsk, SUBMIT,
};
use abi::{Blob, HashKind};
use blob::contract::{Op as Blobs, Released};
use email::{
    MailboxKey, NotWritten, Op, Place, Sealed, Slip, Stamp, Standing, Under, asked_path, examples,
};
use program::{Called, MockHost, ProgramId, blob_id, stale};

use super::*;

const NOW: Stamp = Stamp { height: 1, time: 2 };

struct Network {
    body: Vec<u8>,
    mailbox: Option<Mailbox>,
    to_write: Option<ToWrite>,
    wanted: Result<bool, Error>,
    landed: Vec<(ProgramId, Vec<u8>)>,
    put: usize,
}

fn mailbox(taking: Taking) -> Mailbox {
    Mailbox {
        id: 4,
        address: "support@example.org".into(),
        readers: vec![18],
        key: Some(MailboxKey {
            n: 2,
            public: vec![7; 1216],
            post: 1,
            generation: 0,
            epoch: 1,
            by: 18,
        }),
        taking,
        opened: NOW,
        within: Later::default(),
        under: Later::default(),
    }
}

fn keyed() -> Mailbox {
    Mailbox {
        within: Later(Some(3)),
        under: Later(Some(Under {
            bound_to: PROGRAM.into(),
            version: 5,
            scheme: "a scheme".into(),
            public: vec![8; 1216],
        })),
        ..mailbox(Taking::Mail)
    }
}

fn network(body: Vec<u8>) -> Network {
    Network {
        body,
        mailbox: Some(mailbox(Taking::Mail)),
        to_write: None,
        wanted: Ok(true),
        landed: Vec::new(),
        put: 0,
    }
}

fn part(bytes: &[u8]) -> BlobId {
    blob_id(HashKind::Sha256, email::BODY, bytes).unwrap()
}

fn sealed(body: &[u8]) -> Sealed {
    let parts: Vec<_> = body.chunks(SEALED_PART).map(part).collect();
    Sealed {
        id: [1; 32],
        key: 2,
        content: vec![1; 1168],
        envelope: vec![1; 40],
        size: (body.len() - 16 * parts.len()) as u64,
        body: parts,
    }
}

impl Network {
    fn answers(&mut self, call: &Called) -> Result<Vec<u8>, Error> {
        match call.target.as_str() {
            LANE_TARGET => Ok(match abi::decode(&call.payload).unwrap() {
                LaneAsk::Read { .. } => std::mem::take(&mut self.body),
                LaneAsk::Write { bytes, .. } => {
                    self.body = bytes;
                    Vec::new()
                }
                _ => Vec::new(),
            }),
            QUERY => {
                let ask: QueryAsk = abi::decode(&call.payload).unwrap();
                let found = || self.mailbox.clone().map(Into::into);
                Ok(abi::encode(&match abi::decode(&ask.query).unwrap() {
                    Query::Takes { address } => {
                        assert_eq!(address, "support@example.org");
                        Reply::Mailbox(found())
                    }
                    Query::Mailbox { .. } => Reply::Mailbox(found()),
                    Query::Wanted { .. } => Reply::Wanted(self.wanted.clone()?),
                    Query::ToWrite { mailbox, id } => {
                        let waits = self.to_write.clone();
                        let waits = waits.filter(|letter| (mailbox, id) == (4, letter.slip.id));
                        Reply::ToWrite(waits.map(Into::into))
                    }
                    Query::Mail { mail } => Reply::Mail(Some(
                        Mail {
                            id: mail,
                            mailbox: 4,
                            thread: 3,
                            way: Way::Out {
                                by: 18,
                                attempt: 1,
                                standing: Standing::Taken,
                                to_carrier: vec![9; 1168],
                            },
                            kept: NOW,
                            sealed: sealed(&[5; 40]),
                        }
                        .into(),
                    )),
                    other => panic!("the door asks no {other:?}"),
                }))
            }
            BLOBS_PUT => {
                let ask: BlobsAsk = abi::decode(&call.payload).unwrap();
                self.put += ask.blobs.len();
                Ok(abi::encode(&BlobsPut {
                    bundle: Some(12),
                    blobs: ask.blobs.iter().map(|(_, bytes)| part(bytes)).collect(),
                }))
            }
            BLOBS_READ => Ok(abi::encode(&vec![Some(Blob {
                kind: email::BODY.into(),
                body: vec![5; 40],
            })])),
            LAND => {
                self.landed.push(abi::decode(&call.payload).unwrap());
                Ok(abi::encode(&Released {
                    released: 1,
                    next: None,
                }))
            }
            other => panic!("the door calls no {other}"),
        }
    }

    fn asked(&mut self, method: &str, path: &str) -> (u16, Vec<u8>) {
        let event = Event::Lane {
            lane: LANE.into(),
            arrived: Arrived::Http {
                stream: Default::default(),
                asked: HttpAsked {
                    method: method.into(),
                    path: path.into(),
                    query: String::new(),
                    headers: Vec::new(),
                },
            },
        };
        let (done, _) = MockHost::placed().run_placed::<Door>(&event, |call| self.answers(call));
        done.unwrap();
        let (head, body) = unframed::<HttpAnswer>(&self.body).unwrap();
        (head.status, body.to_vec())
    }

    fn ops(&self) -> Vec<Op> {
        let to_email = self.landed.iter().filter(|(to, _)| to == PROGRAM);
        to_email.map(|(_, op)| abi::decode(op).unwrap()).collect()
    }

    fn releases(&self) -> usize {
        let to_blobs = self.landed.iter().filter(|(to, _)| to != PROGRAM);
        let released = to_blobs.map(|(_, op)| abi::decode::<Blobs>(op).unwrap());
        released
            .filter(|op| matches!(op, Blobs::Release { from: 12, .. }))
            .count()
    }
}

fn signed(said: Said) -> Signed {
    Signed {
        statement: abi::encode(&Statement {
            network: b"net".to_vec(),
            program: PROGRAM.into(),
            said,
        }),
        signature: vec![3; 64],
    }
}

fn came(body: &[u8]) -> Signed {
    signed(Said::CameTo {
        address: "support@example.org".into(),
        sealed: sealed(body),
        place: Place::default(),
    })
}

#[test]
fn a_door_that_starts_opens_its_lane_and_lets_go_of_every_body_its_node_left_behind() {
    let mut goes_on_at = [Some(9), None].into_iter();
    let started = Event::Placed { id: 4 };
    let (ran, calls) = MockHost::placed().run_placed::<Door>(&started, |call| {
        Ok(match call.target.as_str() {
            QUERY => abi::encode(&halo_role::Reply::Lane(None)),
            LAND => abi::encode(&Released {
                released: 1,
                next: goes_on_at.next().unwrap(),
            }),
            _ => Vec::new(),
        })
    });
    ran.unwrap();
    let sent = |target: &str| {
        let to_it = calls.iter().filter(|call| call.target == target);
        to_it
            .map(|call| abi::decode(&call.payload).unwrap())
            .collect::<Vec<(ProgramId, Vec<u8>)>>()
    };
    let open = abi::encode(&Op::OpenLanes);
    assert_eq!(sent(SUBMIT), [(PROGRAM.to_owned(), open)]);
    let released: Vec<_> = (sent(LAND).iter())
        .map(|(_, op)| match abi::decode(op).unwrap() {
            Blobs::Release { from, to, kind } => (from, to, kind),
            other => panic!("the door sends blobs no {other:?}"),
        })
        .collect();
    let every = |from: u64| (from, u64::MAX, email::BODY.to_owned());
    assert_eq!(released, [every(0), every(9)]);
}

#[test]
fn an_address_answers_what_its_mail_is_sealed_to() {
    let answered = |mailbox: Mailbox| {
        let mut network = network(Vec::new());
        network.mailbox = Some(mailbox);
        let (status, body) = network.asked("GET", "/sealing/support%40example.org");
        assert_eq!(status, 200);
        abi::decode::<Option<Sealing>>(&body).unwrap().unwrap()
    };
    let to_its_own = answered(mailbox(Taking::Mail));
    let key = To::Key {
        key: 2,
        public: vec![7; 1216],
    };
    assert_eq!((to_its_own.mailbox, to_its_own.to), (4, key));
    let to_a_key = answered(keyed());
    assert_eq!(to_a_key.mailbox, 3, "the ending's, whose readers read it");
    assert_eq!(to_a_key.to, To::Under(keyed().under.0.unwrap()));
    assert_eq!(to_a_key.network, b"net");
    assert_eq!(to_a_key.program, PROGRAM);
}

#[test]
fn an_older_carrier_is_answered_a_mailboxs_own_key_and_never_one_it_cant_seal_to() {
    let (status, body) = network(Vec::new()).asked("GET", "/mailbox/support%40example.org");
    assert_eq!(status, 200);
    let open: Option<OpenMailbox> = abi::decode(&body).unwrap();
    let open = open.unwrap();
    assert_eq!((open.mailbox, open.key), (4, 2));
    assert_eq!(open.network, b"net");
    assert_eq!(open.program, PROGRAM);
    let mut newer = network(Vec::new());
    newer.mailbox = Some(keyed());
    let (status, body) = newer.asked("GET", "/mailbox/support@example.org");
    assert_eq!(status, 503);
    let why = String::from_utf8(body).unwrap();
    assert!(why.contains("put it up again"), "{why}");
}

#[test]
fn an_address_nobody_opened_is_told_apart_from_one_that_waits_for_its_key() {
    for path in [
        "/sealing/support@example.org",
        "/mailbox/support@example.org",
    ] {
        let mut nobody = network(Vec::new());
        nobody.mailbox = None;
        let (status, body) = nobody.asked("GET", path);
        assert_eq!((status, body), (200, vec![0]), "{path}");
        let mut waits = network(Vec::new());
        waits.mailbox = Some(mailbox(Taking::NewKeyOwed));
        assert_eq!(waits.asked("GET", path).0, 503, "{path}");
    }
    assert_eq!(network(Vec::new()).asked("GET", "/").0, 404);
}

#[test]
fn a_mail_is_put_part_by_part_then_said_and_its_custody_let_go() {
    let body = vec![6; SEALED_PART + 30];
    let signed = came(&body);
    let mut network = network(framed(&signed, &[&body]));
    assert_eq!(network.asked("POST", SAID_PATH).0, 200);
    assert_eq!(network.put, 2);
    assert_eq!(network.ops(), [Op::Said { signed }]);
    assert_eq!(network.releases(), 1);
}

#[test]
fn a_mail_nobody_wants_puts_nothing() {
    let body = vec![6; 40];
    let sent = framed(&came(&body), &[&body]);
    let mut kept_already = network(sent.clone());
    kept_already.wanted = Ok(false);
    assert_eq!(kept_already.asked("POST", SAID_PATH).0, 200);
    let mut to_an_old_key = network(sent);
    to_an_old_key.wanted = Err(stale("seal it again"));
    assert_eq!(to_an_old_key.asked("POST", SAID_PATH).0, 409);
    for network in [kept_already, to_an_old_key] {
        assert_eq!((network.put, network.landed.len()), (0, 0));
    }
}

#[test]
fn a_body_other_than_the_one_signed_for_is_said_to_nobody() {
    let mut network = network(framed(&came(&[6; 40]), &[&[7; 40]]));
    assert_eq!(network.asked("POST", SAID_PATH).0, 400);
    assert_eq!(network.ops(), []);
    assert_eq!(network.releases(), 1);
    assert_eq!(super_short().asked("POST", SAID_PATH).0, 400);
}

fn super_short() -> Network {
    network(vec![1, 2])
}

#[test]
fn a_carrier_that_takes_a_letter_is_handed_it_with_its_body() {
    let took = signed(Said::Took {
        mail: 9,
        attempt: 1,
    });
    let mut network = network(framed(&took, &[]));
    let (status, body) = network.asked("POST", SAID_PATH);
    assert_eq!(status, 200);
    let (letter, parts) = unframed::<Handed>(&body).unwrap();
    assert_eq!(letter.address, "support@example.org");
    assert_eq!(letter.thread, 3);
    assert_eq!(letter.to_carrier, [9; 1168]);
    assert_eq!(parts, [5; 40]);
    assert_eq!(network.ops(), [Op::Said { signed: took }]);
}

fn to_write() -> ToWrite {
    ToWrite {
        network: b"net".to_vec(),
        program: PROGRAM.into(),
        address: "support@example.org".into(),
        apps: vec!["example/bookings".into()],
        words: examples::wording(),
        slip: Slip {
            id: [1; 32],
            key: 2,
            content: vec![1; 1168],
            to_carrier: vec![9; 1168],
            filling: vec![2; 90],
        },
    }
}

#[test]
fn a_letter_an_app_asked_for_is_answered_while_it_waits_to_be_written() {
    let mut network = network(Vec::new());
    network.to_write = Some(to_write());
    let mut found = |mailbox, id| {
        let (status, body) = network.asked("GET", &asked_path(mailbox, &[id; 32]));
        assert_eq!(status, 200);
        abi::decode::<Option<ToWrite>>(&body).unwrap()
    };
    assert_eq!(found(4, 1), Some(to_write()));
    assert_eq!((found(4, 2), found(5, 1)), (None, None));
    assert_eq!(network.asked("GET", "/asked/4/ab").0, 404);
}

#[test]
fn a_letter_the_carrier_wrote_is_put_and_said_and_one_it_did_not_write_is_said_alone() {
    let wrote = |how| {
        signed(Said::Wrote {
            mailbox: 4,
            id: [1; 32],
            how,
        })
    };
    let body = vec![6; 40];
    let sealed = sealed(&body);
    let written = wrote(Writing::Written {
        envelope: sealed.envelope,
        body: sealed.body,
        size: sealed.size,
    });
    let mut network = network(framed(&written, &[&body]));
    assert_eq!(network.asked("POST", SAID_PATH).0, 200);
    assert_eq!((network.put, network.releases()), (1, 1));
    assert_eq!(network.ops(), [Op::Said { signed: written }]);

    let not_written = wrote(Writing::NotWritten {
        why: NotWritten::NoAddress,
    });
    let mut network = self::network(framed(&not_written, &[]));
    assert_eq!(network.asked("POST", SAID_PATH).0, 200);
    assert_eq!((network.put, network.releases()), (0, 0));
    assert_eq!(
        network.ops(),
        [Op::Said {
            signed: not_written
        }]
    );
}

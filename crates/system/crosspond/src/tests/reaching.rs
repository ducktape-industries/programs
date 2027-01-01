//! Reach: the offered network's public node is asked through egress who speaks for that network, only
//! what its own validators signed opens the link, and an attempt that opened none keeps why until
//! somebody asks again.
use ::program::BlobId;
use abi::prove::{Found, Prove, Proved};
use abi::role::halo::http;
use egress_trait::Request;

use super::*;

const ORIGIN: &str = "https://node.example/";
const ASKED: Item<Vec<(http::Head, Prove)>> = Item::new("asked");
const WAITING: Item<Vec<Ticket>> = Item::new("waiting");

/// The public web behind the `egress` role: it keeps what crosspond asks and answers when a test
/// says so.
struct Web;

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, borsh::BorshSchema)]
enum Answer {
    Output(Vec<u8>),
    Failed(String),
}

impl Program for Web {
    const NAME: &'static str = "web";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Web: egress_trait));
    type Op = Answer;
    type Query = ();
    type Reply = Vec<(http::Head, Prove)>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(ASKED.get(ctx)?.unwrap_or_default())
    }
}

impl egress_trait::Egress for Web {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(asked_of_the_web(ctx, request))
    }
}

fn asked_of_the_web(ctx: &Ctx, request: Request) -> Result<(), Error> {
    assert_eq!(request.service, egress_trait::WEB);
    let body = ctx.blob_get(request.body[0]);
    let sent = body.expect("the body is held while it is asked");
    let mut asked = ASKED.get(ctx)?.unwrap_or_default();
    asked.push((request.head, abi::decode(&sent.body).unwrap()));
    ASKED.put(ctx, &asked);
    let mut waiting = WAITING.get(ctx)?.unwrap_or_default();
    waiting.push(ctx.defer()?);
    WAITING.put(ctx, &waiting);
    Ok(())
}

impl Awaiting for Web {
    async fn execute(ctx: Ctx, answer: Answer) -> Result<(), Error> {
        let answered = match answer {
            Answer::Output(response) => Ok(response),
            Answer::Failed(why) => Err(::program::wrong_state(why)),
        };
        let mut waiting = WAITING.get(&ctx)?.unwrap_or_default();
        ctx.resolve(waiting.remove(0), answered).map(drop)?;
        WAITING.put(&ctx, &waiting);
        Ok(())
    }
}

const SEEKER: &str = "seeker";
const TRIED: Item<Vec<Tried>> = Item::new("tried");

/// A program that seeks the link and keeps what crosspond returned of each attempt.
struct Seeker;

impl Program for Seeker {
    const NAME: &'static str = SEEKER;
    type Op = ();
    type Query = ();
    type Reply = Vec<Tried>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(TRIED.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Seeker {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let seek = Op::Seek { network: THERE };
        let came_to = ctx.call::<_, Tried>(PROGRAM, &seek).await?;
        let mut tried = TRIED.get(&ctx)?.unwrap_or_default();
        tried.push(came_to);
        TRIED.put(&ctx, &tried);
        Ok(())
    }
}

fn web() -> String {
    MockHost::role(role::EGRESS)
}

fn after_the_next_block(chain: &MockChain) {
    chain.at(chain.env(PROGRAM).height + 2, GENESIS);
}

fn answers(chain: &MockChain, answer: Answer) {
    after_the_next_block(chain);
    let node = Origin::Signed(ADA.to_vec());
    chain.submit(node, web(), &answer).unwrap();
}

/// The try under way ends without a link.
pub(super) fn fails(chain: &MockChain, why: &str) {
    after_the_next_block(chain);
    answers(chain, Answer::Failed(why.into()));
}

fn said(status: u16, body: Vec<u8>) -> Answer {
    let response = http::Response {
        status,
        headers: Vec::new(),
        body,
    };
    Answer::Output(abi::encode(&response))
}

fn proved(header: &Header, halos: Found, meeting: Found) -> Answer {
    let rows = [(halos_key(), halos), (meeting_key(), meeting)];
    let told = Proved {
        header: header.clone(),
        rows: (rows.into_iter())
            .map(|(key, found)| abi::prove::Proven { key, found })
            .collect(),
    };
    said(200, abi::encode(&told))
}

fn meeting() -> Coordinators {
    Coordinators {
        sequence: 7,
        list: vec![Coordinator {
            key: vec![4; 32],
            at: "relay.there.example:9100".into(),
        }],
    }
}

fn node_there() -> Built {
    let epoch = Epoch {
        rows: vec![(meeting_key(), abi::encode(&meeting()))],
        ..Epoch::seated(&[1, 2, 3], Vec::new())
    };
    there(vec![epoch]).remove(0)
}

fn halos_of(built: &Built, halos: &[Relay]) -> Found {
    Found::Written {
        value: abi::encode(&halos.to_vec()),
        proof: built.relays.clone(),
    }
}

fn meeting_of(built: &Built) -> Found {
    Found::Written {
        value: abi::encode(&meeting()),
        proof: built.rows[0].clone(),
    }
}

pub(super) fn offered() -> MockChain {
    let mut chain = seated_at_founding(roles());
    chain.seat_awaiting::<Web>(web());
    chain.at(0, GENESIS);
    let anchor = Anchor {
        network: THERE,
        name: THERE_NAME.into(),
        epoch_length: EPOCH_LENGTH,
        epoch: 1,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[1, 2, 3]),
        relays: Vec::new(),
        ports: vec![PORT.into()],
    };
    let founding = Founding {
        offered: vec![anchor],
        ..Founding::default()
    };
    chain.init(PROGRAM, &founding).unwrap();
    after_the_next_block(&chain);
    chain
}

pub(super) fn reach(network: NetworkId) -> Op {
    Op::Reach {
        network,
        origin: ORIGIN.into(),
    }
}

pub(super) fn reaching(chain: &MockChain) -> Option<Reaching> {
    let asked = Query::Reaching { network: THERE };
    ask(chain, &asked, |reply| match reply {
        Reply::Reaching(reaching) => Some(reaching),
        _ => None,
    })
}

fn unlinked(chain: &MockChain, network: NetworkId) -> Option<Unlinked> {
    let asked = Query::Unlinked { network };
    let answered = ask(chain, &asked, |reply| match reply {
        Reply::Unlinked(unlinked) => Some(unlinked),
        _ => None,
    });
    answered.map(|unlinked| unlinked.read().expect("this build's own answer"))
}

fn under_way(attempt: u64) -> Option<Reaching> {
    Some(Reaching {
        origin: ORIGIN.into(),
        attempt,
        why: None,
    })
}

fn asked_of(chain: &MockChain) -> Vec<(http::Head, Prove)> {
    chain.query(&web(), &()).unwrap()
}

#[test]
fn a_vote_opens_an_offered_link_with_what_that_network_proves_of_itself() {
    let chain = offered();
    let by_no_vote = submit(&chain, USER, &reach(THERE));
    assert_eq!(code_of(by_no_vote), code::UNAUTHORIZED);
    let unoffered = vote(&chain, &reach(ELSEWHERE));
    assert_eq!(code_of(unoffered), code::NOT_FOUND);
    vote(&chain, &reach(THERE)).unwrap();
    assert!(asked_of(&chain).is_empty());
    after_the_next_block(&chain);
    assert_eq!(reaching(&chain), under_way(2));

    let asked = asked_of(&chain);
    let [(head, prove)] = asked.as_slice() else {
        panic!("crosspond asks the node once: {asked:?}");
    };
    assert_eq!(head.method, http::Method::Post);
    assert_eq!(head.target, "https://node.example/v1/prove");
    assert_eq!(prove.program, PROGRAM);
    let keys: Vec<&[u8]> = prove.rows.iter().map(|row| row.key.as_slice()).collect();
    assert_eq!(keys, [halos_key(), meeting_key()]);

    let there = node_there();
    let halos = halos_of(&there, &joining_relays());
    answers(&chain, proved(&there.header, halos, meeting_of(&there)));
    let link = link_of(&chain, LINK).unwrap();
    assert_eq!((link.network, link.peer), (THERE, None));
    assert!(link.header.is_some());
    let relays = Query::Relays {
        after: None,
        limit: None,
    };
    let relays = ask(&chain, &relays, |reply| match reply {
        Reply::Relays { relays, .. } => Some(relays),
        _ => None,
    });
    assert_eq!(relays, [(LINK, joining_relays())]);
    let meets = ask(&chain, &Query::Meets { link: LINK }, |reply| match reply {
        Reply::Meeting(meeting) => Some(meeting),
        _ => None,
    });
    assert_eq!(meets, Some(meeting()));
    assert_eq!(reaching(&chain), None);
    let again = submit(&chain, STRANGER, &Op::Seek { network: THERE });
    assert_eq!(code_of(again), code::NOT_FOUND);
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    assert_eq!(reaching(&chain), None, "the link stands already");
    assert!(link_of(&chain, LINK + 1).is_none());
}

#[test]
fn an_answer_its_validators_did_not_sign_opens_no_link_and_the_next_try_is_anyones() {
    let chain = offered();
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    let there = node_there();
    let halos = || halos_of(&there, &joining_relays());
    let unsigned = Header {
        certificate: Vec::new(),
        ..there.header.clone()
    };
    let stranger = [Relay {
        key: vec![8; 32],
        ..joining_relays().remove(0)
    }];
    let failing = [
        Answer::Failed("no node answers there".into()),
        said(403, b"error code: 1010".to_vec()),
        said(200, b"a page for people".to_vec()),
        proved(&unsigned, halos(), Found::Absent),
        proved(&there.header, halos_of(&there, &stranger), Found::Absent),
        proved(&there.header, Found::Absent, meeting_of(&there)),
    ];
    for (attempt, answer) in (2u64..).zip(failing) {
        assert_eq!(reaching(&chain), under_way(attempt));
        answers(&chain, answer);
        let failed = reaching(&chain).unwrap();
        assert_eq!(failed.attempt, attempt);
        assert!(failed.why.is_some_and(|why| !why.is_empty()));
        assert!(link_of(&chain, LINK).is_none());
        submit(&chain, STRANGER, &Op::Seek { network: THERE }).unwrap();
    }
    answers(&chain, proved(&there.header, halos(), Found::Absent));
    assert!(link_of(&chain, LINK).is_some());
    assert_eq!(reaching(&chain), None);
}

#[test]
fn an_answer_that_comes_after_the_link_was_opened_by_hand_opens_no_second_one() {
    let chain = offered();
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    vote(&chain, &Op::Link { network: THERE }).unwrap();
    assert_eq!(reaching(&chain), None);
    let there = node_there();
    let halos = halos_of(&there, &joining_relays());
    answers(&chain, proved(&there.header, halos, Found::Absent));
    assert!(link_of(&chain, LINK).unwrap().header.is_none());
    assert!(link_of(&chain, LINK + 1).is_none());
}

#[test]
fn closing_every_link_gives_up_the_one_still_being_opened() {
    let chain = offered();
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    vote(&chain, &Op::CloseAll).unwrap();
    assert_eq!(reaching(&chain), None);
    let there = node_there();
    let halos = halos_of(&there, &joining_relays());
    answers(&chain, proved(&there.header, halos, Found::Absent));
    assert!(link_of(&chain, LINK).is_none());
    let again = submit(&chain, STRANGER, &Op::Seek { network: THERE });
    assert_eq!(again.unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn an_answer_to_an_earlier_attempt_leaves_the_one_after_it_waiting() {
    let no_node = || Answer::Failed("no node answers there".into());
    let node = || Origin::Signed(ADA.to_vec());
    let elsewhere = "https://other.example";
    for later_blocks in [0, 1] {
        let chain = offered();
        vote(&chain, &reach(THERE)).unwrap();
        after_the_next_block(&chain);
        let asked_again = Op::Reach {
            network: THERE,
            origin: elsewhere.into(),
        };
        vote(&chain, &asked_again).unwrap();
        for _ in 0..later_blocks {
            after_the_next_block(&chain);
        }
        chain.submit(node(), web(), &no_node()).unwrap();
        let held = reaching(&chain).unwrap();
        assert_eq!((held.origin.as_str(), held.why), (elsewhere, None));
        after_the_next_block(&chain);
        let there = node_there();
        let halos = halos_of(&there, &joining_relays());
        answers(&chain, proved(&there.header, halos, Found::Absent));
        assert!(link_of(&chain, LINK).is_some());
    }
}

#[test]
fn a_program_that_seeks_a_link_reads_what_its_attempt_came_to() {
    let mut chain = offered();
    chain.seat_awaiting::<Seeker>(SEEKER);
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    let no_node = || Answer::Failed("no node answers there".into());
    answers(&chain, no_node());
    let there = node_there();
    let halos = halos_of(&there, &joining_relays());
    for answer in [no_node(), proved(&there.header, halos, Found::Absent)] {
        let anyone = Origin::Signed(STRANGER.to_vec());
        chain.submit(anyone, SEEKER, &()).unwrap();
        answers(&chain, answer);
    }
    after_the_next_block(&chain);
    let tried: Vec<Tried> = chain.query(SEEKER, &()).unwrap();
    let [Tried::Failed { why }, Tried::Linked(LINK)] = tried.as_slice() else {
        panic!("one attempt fails and the next opens the link: {tried:?}");
    };
    assert!(why.contains("no node answers there"), "{why}");
}

#[test]
fn an_attempt_that_new_code_cut_off_says_so_until_somebody_asks_again() {
    let chain = offered();
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    chain.cancel_parked(PROGRAM);
    let older = BlobId::Sha256([9; 32]);
    chain.upgrade(PROGRAM, older).unwrap();
    let cut_off = reaching(&chain);
    let why = cut_off.clone().and_then(|cut_off| cut_off.why);
    assert!(why.is_some_and(|why| why.contains("new code")));
    chain.upgrade(PROGRAM, older).unwrap();
    assert_eq!(reaching(&chain), cut_off);
    submit(&chain, STRANGER, &Op::Seek { network: THERE }).unwrap();
    assert_eq!(reaching(&chain), under_way(3));
}

#[test]
fn what_an_earlier_build_introduced_by_is_refused_and_names_reach() {
    let chain = offered();
    let introduce = Op::Introduce {
        invitation: Invitation {
            network: THERE,
            origin: ORIGIN.into(),
            asker: ALICE,
            signer: SENDER,
        },
    };
    for op in [introduce, Op::Connect { approval: 6 }] {
        let refused = vote(&chain, &op).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(refused.message.contains("Reach"));
    }
}

#[test]
fn an_offered_network_is_unlinked_with_why_the_last_try_failed_until_a_link_is_open() {
    let chain = offered();
    let named = |why: Option<&str>| {
        Some(Unlinked {
            name: THERE_NAME.into(),
            why: why.map(str::to_owned),
        })
    };
    assert_eq!(unlinked(&chain, ELSEWHERE), None);
    assert_eq!(unlinked(&chain, THERE), named(None));
    vote(&chain, &reach(THERE)).unwrap();
    after_the_next_block(&chain);
    assert_eq!(unlinked(&chain, THERE), named(None));
    answers(&chain, Answer::Failed("no node answers there".into()));
    let failed = unlinked(&chain, THERE).and_then(|unlinked| unlinked.why);
    assert!(failed.is_some_and(|why| why.contains("no node answers there")));
    vote(&chain, &Op::Link { network: THERE }).unwrap();
    assert_eq!(unlinked(&chain, THERE), None);
}

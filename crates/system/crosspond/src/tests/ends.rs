use awaits::{CallBrought, CallCame, Ends as _, WorkEnd, WorkWent};

use super::*;

const CALLER: &str = "caller";
const ENDS: Item<Vec<WorkEnd>> = Item::new("ends");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
enum Called {
    Crosspond(Box<Op>),
    Came(CallBrought),
}

struct Caller;

impl Program for Caller {
    const NAME: &'static str = CALLER;
    type Op = Called;
    type Query = ();
    type Reply = Vec<WorkEnd>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<WorkEnd>, Error> {
        Ok(ENDS.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, called: Called) -> Result<(), Error> {
        let op = match called {
            Called::Crosspond(op) => *op,
            Called::Came(brought) => {
                let CallCame::End(outcome) = brought.came else {
                    panic!("the call's run is over: only its end is brought");
                };
                let mut ends = ENDS.get(&ctx)?.unwrap_or_default();
                ends.push(outcome);
                ENDS.put(&ctx, &ends);
                return Ok(());
            }
        };
        let mut call = ctx.call_raw(PROGRAM, abi::encode(&op));
        let ticket = call.ticket()?;
        let sent = awaits::AwaitedCall {
            program: PROGRAM.into(),
            ticket,
        };
        ctx.hold(sent, CallBrought::to_op(Called::Came))?;
        ctx.set_return_data(call.await?);
        Ok(())
    }
}

fn every_program_says_its_ends(chain: &mut MockChain) {
    every_program_carries(chain, ::program::ends::SECTION, b"Goes later\n");
}

fn next_block(chain: &MockChain) {
    let height = chain.env(PROGRAM).height;
    chain.at(height + 2, 0);
}

fn ends(chain: &MockChain) -> Vec<WorkEnd> {
    next_block(chain);
    chain.query(CALLER, &()).unwrap()
}

fn sending() -> (MockChain, Packet) {
    let mut chain = chain();
    chain.seat_awaiting::<Caller>(CALLER);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: CALLER.into(),
    };
    chain
        .kernel(::identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    open(&chain, &[1, 2, 3, 4]);
    sends(&chain);
    chain.at(3, 0);
    let sent = outbound(&chain, LINK, 0).remove(0);
    (chain, sent)
}

fn sends(chain: &MockChain) {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post("hello".into())),
        deadline: None,
    };
    chain
        .submit(
            Origin::Signed(USER.to_vec()),
            CALLER,
            &Called::Crosspond(Box::new(send)),
        )
        .unwrap();
}

fn acking(acks: Vec<Settled>) -> Epoch {
    Epoch {
        acks,
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    }
}

fn takes_ack(chain: &MockChain, epoch: u64, built: &Built) {
    let acks = built.acks.clone();
    ack(chain, acked(epoch, Some(&built.header), acks)).unwrap();
}

fn said(seq: u64, word: &Word) -> Packet {
    Packet {
        port: role::CROSSPOND.into(),
        via: Some(role::CROSSPOND.into()),
        op: abi::encode(word),
        ..packet(seq, &Note::Refuse)
    }
}

#[test]
fn a_send_ends_with_what_its_op_came_to_there() {
    let (chain, sent) = sending();
    assert_eq!(ends(&chain), []);
    let answered = settled_of(&sent, Ok(b"posted".to_vec()));
    let built = there(vec![acking(vec![answered])]).remove(0);
    takes_ack(&chain, 1, &built);
    let done = WorkEnd::done("the chat program of there did it").with(b"posted".to_vec());
    assert_eq!(ends(&chain), [done]);
}

#[test]
fn a_send_refused_there_ends_as_failed() {
    let (chain, sent) = sending();
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "the room is account 38's");
    let built = there(vec![acking(vec![settled_of(&sent, Err(refusal))])]).remove(0);
    takes_ack(&chain, 1, &built);
    let whose = "(an account's number here is there's, not this network's)";
    let said = format!("there refused it {whose}: the room is account 38's");
    assert_eq!(ends(&chain), [WorkEnd::failed(said)]);
}

fn as_told_here(over: &WorkEnd) -> WorkEnd {
    let whose = "(an account's number here is there's, not this network's)";
    WorkEnd {
        said: format!("there says {whose}: {}", over.said),
        ..over.clone()
    }
}

fn goes_on_there(sent: &Packet, over: &WorkEnd) -> Built {
    let seq = sent.seq;
    let outcome = abi::open::Open::of(over);
    let words = vec![
        said(1, &Word::GoesOn { seq }),
        said(2, &Word::Ended { seq, outcome }),
    ];
    let mut told = Epoch::seated(&[1, 2, 3, 4], words);
    told.acks = vec![settled_of(sent, Ok(b"12".to_vec()))];
    there(vec![told]).remove(0)
}

#[test]
fn an_op_that_goes_on_there_ends_with_the_end_its_network_says_later_and_its_answer() {
    let at = "duck://there-22222222/board/12".to_owned();
    let merged = WorkEnd::done("change 12 merged").at(at.clone());
    let red = WorkEnd::failed("a check of change 12 failed").at(at);
    for over in [merged, red] {
        let (chain, sent) = sending();
        let built = goes_on_there(&sent, &over);
        header(&chain, &built).unwrap();
        let mut words = built.proven.clone();
        let ended = words.split_off(1);
        deliver(&chain, 1, words).unwrap();
        takes_ack(&chain, 1, &built);
        assert_eq!(ends(&chain), []);
        deliver(&chain, 1, ended).unwrap();
        assert_eq!(ends(&chain), [as_told_here(&over).with(b"12".to_vec())]);
    }
}

#[test]
fn an_end_that_comes_before_the_answer_waits_for_it() {
    let (chain, sent) = sending();
    let over = WorkEnd::failed("no computer runs checks there");
    let built = goes_on_there(&sent, &over);
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven.clone()).unwrap();
    assert_eq!(ends(&chain), []);
    takes_ack(&chain, 1, &built);
    assert_eq!(ends(&chain), [as_told_here(&over).with(b"12".to_vec())]);
}

#[test]
fn an_answer_stands_until_the_end_of_its_work_however_much_is_sent_meanwhile() {
    let (chain, sent) = sending();
    let over = WorkEnd::done("change 12 merged");
    let built = goes_on_there(&sent, &over);
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven[..1].to_vec()).unwrap();
    takes_ack(&chain, 1, &built);
    for _ in 0..MAX_PAGE {
        sends(&chain);
    }
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let answers: Vec<_> = ends(&chain)
        .into_iter()
        .filter_map(|end| end.data)
        .collect();
    assert_eq!(answers, [b"12"]);
}

#[test]
fn an_account_there_says_nothing_of_a_send() {
    let (chain, sent) = sending();
    let forged = Packet {
        via: None,
        ..said(
            1,
            &Word::Ended {
                seq: sent.seq,
                outcome: abi::open::Open::of(&WorkEnd::done("it is over")),
            },
        )
    };
    let built = there(vec![Epoch::seated(&[1, 2, 3, 4], vec![forged])]).remove(0);
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven).unwrap();
    assert_eq!(ends(&chain), []);
}

#[test]
fn a_send_over_a_link_that_closes_ends_as_failed_whether_its_answer_came_or_not() {
    let (chain, _) = sending();
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let came = ends(&chain);
    assert_eq!(came.len(), 1);
    assert_eq!(came[0].went, WorkWent::Failed);

    let (chain, sent) = sending();
    let mut told = Epoch::seated(
        &[1, 2, 3, 4],
        vec![said(1, &Word::GoesOn { seq: sent.seq })],
    );
    told.acks = vec![settled_of(&sent, Ok(b"12".to_vec()))];
    let built = there(vec![told]).remove(0);
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven.clone()).unwrap();
    takes_ack(&chain, 1, &built);
    assert_eq!(ends(&chain), []);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let came = ends(&chain);
    assert_eq!(came.len(), 1);
    assert_eq!(came[0].went, WorkWent::Failed);
}

#[test]
fn an_op_that_goes_on_here_is_answered_once_its_sender_knows_and_its_end_follows() {
    let mut chain = chain();
    every_program_says_its_ends(&mut chain);
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    let first = || {
        Epoch::seated(
            &[1, 2, 3, 4],
            vec![packet(1, &Note::Goes("change 12".into()))],
        )
    };
    let built = there(vec![first()]).remove(0);
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven).unwrap();
    assert_eq!(settled_row(&chain, LINK, 1), None);
    let told = outbound(&chain, LINK, 0).remove(0);
    assert_eq!(
        told,
        Packet {
            sent: told.sent,
            from: told.from,
            name: told.name.clone(),
            ..said_here(1, &Word::GoesOn { seq: 1 })
        }
    );
    let built = there(vec![
        first(),
        acking(vec![settled_of(&told, Ok(Vec::new()))]),
    ])
    .remove(1);
    takes_ack(&chain, 2, &built);
    let answered = settled_row(&chain, LINK, 1).map(|settled| settled.result);
    assert_eq!(answered, Some(Ok(b"change 12".to_vec())));
    chain
        .submit(
            Origin::Signed(USER.to_vec()),
            BOARD,
            &Note::Over("change 12".into()),
        )
        .unwrap();
    next_block(&chain);
    let brought = outbound(&chain, LINK, 1).remove(0);
    let Ok(Word::Ended { seq: 1, outcome }) = abi::decode::<Word>(&brought.op) else {
        panic!("crosspond brings the end of packet 1: {brought:?}");
    };
    let outcome = outcome.read().unwrap();
    assert_eq!(outcome.said, "change 12 is over");
    let link = outcome.link.unwrap();
    assert!(link.starts_with("duck://"), "{link}");
    assert!(link.ends_with("/@example/board/12"), "{link}");
}

fn said_here(seq: u64, word: &Word) -> Packet {
    Packet {
        source: LINK,
        destination: THERE_LINK,
        ..said(seq, word)
    }
}

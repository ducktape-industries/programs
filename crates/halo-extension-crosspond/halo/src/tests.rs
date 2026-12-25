use crosspond_contract::{
    Beginning, CertificateKind, Coordinators, Header, LONGEST_OP_PROOF, Link, LinkId, Op, Packet,
    Relay, Row, Rows, StateProof, commitment_key, low_key, max_packet, people_key, reads_key,
};

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use abi::prove::{Asked, Change, Changes, Found, Proved};
use abi::role::halo::KeptPeer;
use crosspond::placed::Answered;
use program::Error;

use crate::owed::still;
use crate::relay::{
    Sought, Trusting, batched, carried, catch_up, delivered, fitted, kept, rotated, unanswered,
    walk,
};
use crate::served::landable;
use crate::wire::{Ask, Frames, Meta, Paired, Told, framed};

mod discovery;
mod fetched;
mod follows;
mod linked;

const HOME: LinkId = 1;
const FAR: LinkId = 5;

fn packet(seq: u64, op: Vec<u8>) -> Packet {
    Packet {
        source: HOME,
        destination: FAR,
        seq,
        from: 21,
        name: "tech".to_owned(),
        via: None,
        port: "chat".to_owned(),
        op,
        sent: 1,
        deadline: None,
    }
}

fn proof(location: u64) -> StateProof {
    StateProof {
        location,
        proof: vec![7; 8],
    }
}

fn row(key: Vec<u8>, value: Vec<u8>, location: u64) -> Row {
    Row {
        key,
        value,
        proof: proof(location),
    }
}

fn written(location: u64) -> Found {
    Found::Written {
        value: Vec::new(),
        proof: proof(location),
    }
}

fn owed(seq: u64, op: Vec<u8>) -> Row {
    row(
        commitment_key(HOME, seq),
        abi::encode(&packet(seq, op)),
        seq,
    )
}

fn proven(rows: Vec<Row>) -> Rows {
    Rows {
        height: 9,
        header: None,
        rows,
    }
}

fn header() -> Header {
    Header {
        kind: CertificateKind::Ed25519SimplexFinalize,
        block: vec![3; 4],
        certificate: Vec::new(),
        roots: Vec::new(),
        roots_proof: Vec::new(),
        validators: Vec::new(),
        validators_proof: proof(0),
    }
}

fn link(header: Option<u64>) -> Link {
    Link {
        network: [2; 32],
        peer: Some(HOME),
        name: "far".to_owned(),
        epoch_length: 100,
        trusted: 0,
        header,
        next_in: 0,
        next_out: 0,
        refused: None,
        closed: false,
        validators: Vec::new(),
    }
}

fn landing(rows: Vec<Row>) -> Op {
    Op::Rows {
        link: FAR,
        rows: proven(rows),
    }
}

#[test]
fn frames_read_back_whole_across_any_split_and_wait_for_the_rest() {
    let asks = [
        Ask::Link,
        Ask::Outbound,
        Ask::Land(Box::new(landing(Vec::new()))),
        Ask::Opened { after: None },
        Ask::Deliveries {
            theirs: Box::new(link(Some(4))),
        },
        Ask::Acks {
            theirs: Box::new(link(None)),
            still: vec![2, 3],
        },
        Ask::Changes { after: Some(3) },
        Ask::Meeting { known: Some(2) },
    ];
    let bytes: Vec<u8> = asks.iter().flat_map(framed).collect();
    let mut frames = Frames::default();
    let mut read = Vec::new();
    for piece in bytes.chunks(3) {
        frames.push(piece);
        while let Some(ask) = frames.next::<Ask>().unwrap() {
            read.push(ask);
        }
    }
    assert_eq!(read, asks);
    frames.push(&framed(&Told::Outbound(vec![4]))[..5]);
    assert_eq!(frames.next::<Told>().unwrap(), None);
    let mut frames = Frames::default();
    for told in [
        Told::Meeting(None),
        Told::Due(None),
        Told::Due(Some(Box::new(landing(Vec::new())))),
        Told::Changes(Changes {
            changes: vec![change(4, &[1, 2])],
            next: Some(4),
        }),
    ] {
        frames.push(&framed(&told));
        assert_eq!(frames.next::<Told>().unwrap(), Some(told));
    }
}

fn relay(key: u8, at: &str) -> Relay {
    Relay {
        key: vec![key; 32],
        at: at.to_owned(),
    }
}

#[test]
fn a_relay_is_kept_at_its_address_or_none() {
    let relays = [relay(1, ""), relay(2, "192.0.2.7:9126")];
    let peers: Vec<KeptPeer> = relays.iter().map(kept).collect();
    let addressed = KeptPeer {
        key: vec![2; 32],
        at: Some("192.0.2.7:9126".to_owned()),
    };
    let punched = KeptPeer {
        key: vec![1; 32],
        at: None,
    };
    assert_eq!(peers, [punched, addressed]);
}

#[test]
fn a_streams_meta_names_a_link_or_a_pairing_and_an_opened_row_reads_back() {
    for meta in [
        Meta::Link(FAR),
        Meta::Pairing {
            network: [2; 32],
            peer: HOME,
        },
        Meta::Message {
            link: FAR,
            collects: true,
            version: [4; 32],
        },
        Meta::Letters {
            link: FAR,
            collects: false,
            version: [7; 32],
            first: framed(&crate::wire::Letter::Part(vec![1])),
            more: true,
        },
        Meta::Versions {
            link: FAR,
            known: vec![[4; 32]],
        },
    ] {
        assert_eq!(abi::decode::<Meta>(&abi::encode(&meta)).unwrap(), meta);
    }
    let paired = Told::Opened {
        paired: vec![Paired {
            link: FAR,
            header: header(),
            proof: proof(3),
        }],
        next: Some([9; 32]),
    };
    let mut frames = Frames::default();
    frames.push(&framed(&paired));
    assert_eq!(frames.next::<Told>().unwrap(), Some(paired));
}

#[test]
fn a_frame_longer_than_a_block_is_refused_before_its_body_arrives() {
    let mut frames = Frames::default();
    frames.push(&u32::MAX.to_be_bytes());
    assert!(frames.next::<Ask>().is_err());
}

#[test]
fn a_relay_lands_only_its_own_links_headers_deliveries_and_acks() {
    let rows = landing(Vec::new());
    let reads = Op::PeerReads {
        link: FAR,
        height: 9,
        header: None,
        level: 1,
        proof: proof(1),
    };
    let meets = Op::Meets {
        link: FAR,
        height: 9,
        header: None,
        meeting: Coordinators::default(),
        proof: proof(1),
    };
    for told in [&rows, &reads, &meets] {
        assert!(landable(told, FAR));
        assert!(!landable(told, HOME));
    }
    let headed = Op::Header {
        link: FAR,
        header: header(),
    };
    assert!(landable(&headed, FAR));
    let send = Op::Send {
        to: FAR,
        port: "chat".to_owned(),
        op: Vec::new(),
        deadline: None,
    };
    assert!(!landable(&send, FAR));
    let relays = Op::Relays {
        link: FAR,
        relays: Vec::new(),
    };
    assert!(!landable(&relays, FAR));
    let confirm = Op::Confirm {
        link: FAR,
        peer: HOME,
        header: header(),
        opened: proof(1),
    };
    assert!(!landable(&confirm, FAR));
    let heard = Op::Heard {
        link: FAR,
        role: "crosspond/release".to_owned(),
        versions: vec![[1; 32]],
        height: 9,
        header: None,
        proof: proof(1),
    };
    assert!(landable(&heard, FAR));
    assert!(!landable(&heard, HOME));
    let said = Op::Said {
        link: FAR,
        role: "crosspond/release".to_owned(),
        versions: vec![[1; 32]],
    };
    assert!(!landable(&said, FAR));
}

#[test]
fn a_letter_tells_what_a_network_stands_as_and_that_it_closed_at_its_own_link_alone() {
    let stands = Op::Stands {
        link: FAR,
        height: 9,
        header: None,
        rows: Vec::new(),
    };
    let closed = Op::Closed {
        link: FAR,
        height: 9,
        header: None,
        proof: proof(1),
    };
    for op in [stands, closed] {
        assert!(landable(&op, FAR));
        assert!(!landable(&op, HOME));
    }
}

#[test]
fn only_the_packets_proven_in_order_are_carried_each_with_the_rows_beside_it() {
    let people = row(people_key(HOME, 1), vec![1], 20);
    let low = row(low_key(HOME, 1), Vec::new(), 30);
    let rows = vec![
        owed(1, Vec::new()),
        people.clone(),
        owed(2, Vec::new()),
        owed(4, Vec::new()),
        row(people_key(HOME, 4), vec![4], 21),
        low.clone(),
    ];
    let packets = vec![vec![owed(1, Vec::new()), people], vec![owed(2, Vec::new())]];
    assert_eq!(delivered(1, rows), (packets, Some(low)));
}

#[test]
fn the_header_goes_along_only_when_the_far_end_holds_an_older_one() {
    assert!(carried(link(None).header, 9, header()).is_some());
    assert!(carried(link(Some(8)).header, 9, header()).is_some());
    assert!(carried(link(Some(9)).header, 9, header()).is_none());
}

#[test]
fn a_delivery_is_cut_to_what_one_frame_to_the_far_network_carries() {
    let third = vec![0; max_packet("far") / 3];
    let packets: Vec<Vec<Row>> = (1..6).map(|seq| vec![owed(seq, third.clone())]).collect();
    let low = row(low_key(HOME, 1), Vec::new(), 1);
    let bare = proven(Vec::new());
    let fit = fitted("far", &bare, packets.clone(), Some(low.clone())).unwrap();
    assert_eq!(fit.rows, packets[..3].concat());
    let small = fitted("far", &bare, packets[..1].to_vec(), Some(low.clone()));
    assert_eq!(
        small.unwrap().rows,
        [packets[0].clone(), vec![low]].concat()
    );
}

#[test]
fn acks_past_one_frame_go_in_as_many_as_carry_them_all() {
    let third = vec![0; max_packet("far") / 3];
    let acks: Vec<Vec<Row>> = (1..6).map(|seq| vec![owed(seq, third.clone())]).collect();
    let batches = batched("far", &proven(Vec::new()), acks.clone()).unwrap();
    let carried: Vec<usize> = batches.iter().map(|rows| rows.rows.len()).collect();
    assert_eq!(carried, [3, 2]);
    let all: Vec<Row> = batches.into_iter().flat_map(|rows| rows.rows).collect();
    assert_eq!(all, acks.concat());
}

#[test]
fn the_longest_packet_a_link_takes_goes_with_the_longest_proof_and_no_longer_one_does() {
    let bare = abi::encode(&packet(1, Vec::new())).len();
    let longest = |over: usize| {
        let mut row = owed(1, vec![0; max_packet("far") - bare + over]);
        row.proof.proof = vec![7; LONGEST_OP_PROOF];
        fitted("far", &proven(Vec::new()), vec![vec![row]], None)
    };
    assert!(longest(0).is_ok());
    assert!(longest(crosspond_contract::ROW_FIELDS).is_err());
}

fn seats(keys: &[u8]) -> Vec<Vec<u8>> {
    keys.iter().map(|key| vec![*key; 32]).collect()
}

fn change(epoch: u64, keys: &[u8]) -> Change {
    Change {
        epoch,
        header: Header {
            validators: seats(keys),
            ..header()
        },
    }
}

fn trusting(epoch: u64, keys: &[u8]) -> Trusting {
    Trusting {
        epoch,
        validators: seats(keys),
    }
}

fn under(keys: &[u8]) -> Rows {
    Rows {
        header: Some(change(0, keys).header),
        ..proven(Vec::new())
    }
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("a catch-up over answers already in hand waited"),
    }
}

#[test]
fn only_a_carried_header_of_another_set_than_the_trusted_one_needs_the_changes_between() {
    let trusted = trusting(3, &[1, 2]);
    assert!(!rotated(&proven(Vec::new()), &trusted));
    assert!(!rotated(&under(&[2, 1]), &trusted));
    assert!(rotated(&under(&[1, 3]), &trusted));
}

#[test]
fn a_catch_up_lands_each_new_set_in_epoch_order_page_by_page() {
    let mut trusted = trusting(3, &[1, 2]);
    let mut asked = Vec::new();
    let mut landed = Vec::new();
    let page = async |_: &mut (), after: Option<u64>| {
        asked.push(after);
        let changes = match after {
            Some(3) => Changes {
                changes: vec![change(5, &[1, 3]), change(6, &[3, 1])],
                next: Some(6),
            },
            _ => Changes {
                changes: vec![change(9, &[3, 4])],
                next: None,
            },
        };
        Ok::<_, Error>(changes)
    };
    let land = async |_: &mut (), header: Header| {
        landed.push(header.validators);
        Ok::<_, Error>(())
    };
    ready(catch_up(&mut (), &mut trusted, page, land)).unwrap();
    assert_eq!(asked, vec![Some(3), Some(6)]);
    assert_eq!(landed, vec![seats(&[1, 3]), seats(&[3, 4])]);
    assert_eq!(trusted, trusting(9, &[3, 4]));
}

#[test]
fn a_refused_change_stops_the_catch_up_at_the_last_set_it_took() {
    let mut trusted = trusting(3, &[1, 2]);
    let page = async |_: &mut (), _: Option<u64>| {
        Ok::<_, Error>(Changes {
            changes: vec![change(5, &[1, 3]), change(7, &[5, 6])],
            next: None,
        })
    };
    let land = async |_: &mut (), header: Header| match header.validators == seats(&[5, 6]) {
        true => Err(program::wrong_state("no signer of the set before")),
        false => Ok(()),
    };
    assert!(ready(catch_up(&mut (), &mut trusted, page, land)).is_err());
    assert_eq!(trusted, trusting(5, &[1, 3]));
}

#[test]
fn a_protocol_role_is_respoken_when_its_program_speaks_otherwise() {
    use crate::carried::respoken;
    let one: &[crosspond_contract::Version] = &[[1; 32]];
    let two: &[crosspond_contract::Version] = &[[1; 32], [2; 32]];
    let none: &[crosspond_contract::Version] = &[];
    assert!(!respoken(None, None));
    assert!(respoken(None, Some(one)));
    assert!(!respoken(Some(one), Some(one)));
    assert!(respoken(Some(one), Some(two)));
    assert!(respoken(Some(one), None));
    assert!(!respoken(Some(none), None));
}

#[test]
fn a_blob_is_served_in_parts_each_a_frame_of_at_most_a_block() {
    use crate::carried::part_bytes;
    let part = Told::Part(vec![7; part_bytes()]);
    let whole = framed(&part);
    assert_eq!(whole.len(), 4 + abi::BLOCK_BYTES);
    let mut frames = Frames::default();
    frames.push(&whole);
    assert_eq!(frames.next::<Told>().unwrap(), Some(part));
    let mut past = Frames::default();
    past.push(&framed(&Told::Part(vec![7; part_bytes() + 1])));
    assert!(past.next::<Told>().is_err());
}

struct Speaks;

impl program::Program for Speaks {
    const NAME: &'static str = "speaks";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl program::Awaiting for Speaks {
    async fn execute(ctx: program::Ctx, (): ()) -> Result<(), Error> {
        crate::carried::speaking(&ctx, "crosspond", "crosspond/messaging")
            .await
            .map(drop)
    }
}

#[test]
fn a_placed_relay_asks_a_programs_answer_through_the_query_host_call_not_a_row_read() {
    let host = program::MockHost::placed();
    let exec = host.exec(program::MockHost::env("speaks"));
    let step = program::awaiting::start::<Speaks>(exec, &[]);
    assert!(matches!(step, program::awaiting::Step::Parked(_)));
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::QUERY);
    let asked: abi::role::halo::QueryAsk = abi::decode(&calls[0].payload).unwrap();
    assert_eq!(asked.program, "crosspond");
    let speaking = crosspond_contract::Query::Speaking {
        role: "crosspond/messaging".into(),
    };
    assert_eq!(asked.query, abi::encode(&speaking));
}

#[test]
fn a_cut_follow_ends_well_and_a_refused_one_is_answered_as_the_change_it_was_handed() {
    let id = 0;
    let began = |event: abi::role::halo::Event| {
        let host = program::MockHost::placed();
        let exec = host.exec(program::MockHost::env("crosspond"));
        let step = program::awaiting::start::<crate::CrosspondHalo>(exec, &abi::encode(&event));
        (step, host.take_calls().len())
    };
    let cut = abi::role::halo::Event::Cut {
        id,
        why: "the node ended the follow".into(),
    };
    let (step, asked) = began(cut);
    assert!(matches!(step, program::awaiting::Step::Done(Ok(()))));
    assert_eq!(asked, 0);
    let changed = abi::role::halo::Event::Changed {
        id,
        since: 1,
        height: 2,
        writes: Vec::new(),
    };
    let unanswered = abi::role::halo::Event::Unanswered {
        id,
        since: 1,
        height: 2,
        why: "refused".into(),
        writes: Vec::new(),
    };
    assert_eq!(began(unanswered).1, began(changed).1);
}

struct Relays;

impl program::Program for Relays {
    const NAME: &'static str = "relays";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl program::Awaiting for Relays {
    async fn execute(ctx: program::Ctx, (): ()) -> Result<(), Error> {
        crate::relay::alone(&ctx, FAR, &[]).await
    }
}

#[test]
fn a_links_relay_opens_nothing_while_an_earlier_run_still_holds_its_lock() {
    let host = program::MockHost::placed();
    let exec = host.exec(program::MockHost::env("relays"));
    let program::awaiting::Step::Parked(parked) = program::awaiting::start::<Relays>(exec, &[])
    else {
        panic!("a relay asks for its link's lock before anything else");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::LOCK);
    let asked: abi::role::halo::LockAsk = abi::decode(&calls[0].payload).unwrap();
    let abi::role::halo::LockAsk::Take { name } = asked else {
        panic!("a relay takes its link's lock");
    };
    assert_eq!(name, b"relay/5".to_vec());
    let busy = Ok(abi::encode(&abi::role::halo::Lock::Busy));
    let env = program::MockHost::env("relays");
    let step = program::awaiting::resume(parked, env, calls[0].ticket, busy);
    let program::awaiting::Step::Done(Err(left_open)) = step else {
        panic!("a relay that found its link's lock held leaves its work open");
    };
    assert_eq!(left_open.code, program::code::NOT_YET);
    assert!(host.take_calls().is_empty());
}

struct Serves;

impl program::Program for Serves {
    const NAME: &'static str = "serves";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl program::Awaiting for Serves {
    async fn execute(ctx: program::Ctx, (): ()) -> Result<(), Error> {
        crate::served::conversation(&ctx, 7, FAR, &[]).await
    }
}

fn taken(next_in: u64, low_out: u64, at: u64, reported: Option<u64>) -> crosspond_contract::Taken {
    crosspond_contract::Taken {
        next_in,
        epoch: 0,
        validators: seats(&[1]),
        header: Some(4),
        low_out,
        at,
        reported,
    }
}

#[test]
fn a_letter_carries_this_ends_standing_until_the_other_end_proved_it_holds_the_newest() {
    use crosspond::placed::behind;
    assert!(behind(None, 9));
    assert!(behind(Some(&taken(1, 1, 4, None)), 9));
    assert!(behind(Some(&taken(1, 1, 4, Some(8))), 9));
    assert!(!behind(Some(&taken(1, 1, 4, Some(9))), 9));
}

#[test]
fn acks_go_only_for_what_the_other_end_still_owes() {
    let settled = |seqs: &[(u64, u64)]| -> Vec<Answered> {
        let ack = |(seq, at): &(u64, u64)| Answered {
            seq: *seq,
            at: Some(*at),
        };
        seqs.iter().map(ack).collect()
    };
    let seqs = |acks: Vec<Answered>| -> Vec<u64> { acks.iter().map(|ack| ack.seq).collect() };
    let theirs = taken(1, 4, 2, Some(20));
    let lacks_the_lowest = settled(&[(2, 9), (3, 9), (4, 9), (6, 9)]);
    assert_eq!(seqs(still(lacks_the_lowest, &theirs)), [4, 6]);
    let behind_one_that_waits = settled(&[(5, 19), (6, 20), (7, 21)]);
    assert_eq!(seqs(still(behind_one_that_waits, &theirs)), [7]);
    let of_no_known_height = vec![Answered { seq: 5, at: None }];
    assert_eq!(seqs(still(of_no_known_height, &theirs)), [5]);
}

#[test]
fn a_letter_names_what_it_wants_and_reads_back_whole() {
    use crate::wire::{Letter, Wants};
    let wants = Wants {
        pictures: vec![(21, abi::BlobId::Sha256([3; 32]))],
        hearing: vec!["crosspond/messaging".to_owned()],
        carriages: Vec::new(),
    };
    assert!(!wants.is_empty());
    assert!(Wants::default().is_empty());
    let letters = [
        Letter::Land(Box::new(landing(Vec::new()))),
        Letter::Carries(vec![proven(vec![row(vec![1], vec![2], 3)])]),
        Letter::Wants(wants),
        Letter::Unspoken {
            role: "crosspond/messaging".to_owned(),
        },
        Letter::Blob {
            request: 7,
            kind: "chunk".to_owned(),
            len: 3,
        },
        Letter::Part(vec![1, 2, 3]),
        Letter::Unserved {
            request: 8,
            why: "unheld".to_owned(),
        },
    ];
    let mut frames = Frames::default();
    for letter in &letters {
        frames.push(&framed(letter));
    }
    for letter in letters {
        assert_eq!(frames.next::<Letter>().unwrap(), Some(letter));
    }
}

fn locked_first<P: program::Awaiting>(
    name: &str,
    lock: abi::role::halo::Lock,
) -> (program::MockHost, program::awaiting::Step) {
    let host = program::MockHost::placed();
    let exec = host.exec(program::MockHost::env(name));
    let program::awaiting::Step::Parked(parked) = program::awaiting::start::<P>(exec, &[]) else {
        panic!("a stream from a linked network takes its link's lock before it reads a byte");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::LOCK);
    let asked: abi::role::halo::LockAsk = abi::decode(&calls[0].payload).unwrap();
    assert_eq!(
        asked,
        abi::role::halo::LockAsk::Take {
            name: b"served/5".to_vec()
        }
    );
    let env = program::MockHost::env(name);
    let step = program::awaiting::resume(parked, env, calls[0].ticket, Ok(abi::encode(&lock)));
    (host, step)
}

fn finishes(host: &program::MockHost, step: program::awaiting::Step, name: &str) {
    let program::awaiting::Step::Parked(parked) = step else {
        panic!("a stream that finds its link busy finishes at once");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    let asked: abi::role::halo::LaneAsk = abi::decode(&calls[0].payload).unwrap();
    assert_eq!(asked, abi::role::halo::LaneAsk::Finish { stream: 7 });
    let env = program::MockHost::env(name);
    let step = program::awaiting::resume(parked, env, calls[0].ticket, Ok(Vec::new()));
    assert!(matches!(step, program::awaiting::Step::Done(Ok(()))));
    assert!(host.take_calls().is_empty());
}

#[test]
fn an_older_relays_second_stream_is_finished_unread_while_the_first_holds_the_link() {
    let (host, step) = locked_first::<Serves>("serves", abi::role::halo::Lock::Busy);
    finishes(&host, step, "serves");
}

#[test]
fn an_older_relays_stream_that_ends_unasked_gives_its_link_back_and_is_finished() {
    let (host, step) = locked_first::<Serves>("serves", abi::role::halo::Lock::Taken);
    let program::awaiting::Step::Parked(parked) = step else {
        panic!("a stream that holds its link reads its first ask");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    let asked: abi::role::halo::LaneAsk = abi::decode(&calls[0].payload).unwrap();
    assert_eq!(asked, abi::role::halo::LaneAsk::Read { stream: 7 });
    let env = program::MockHost::env("serves");
    let step = program::awaiting::resume(parked, env, calls[0].ticket, Ok(Vec::new()));
    let program::awaiting::Step::Parked(parked) = step else {
        panic!("a stream that ended gives its link's lock back");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::LOCK);
    let asked: abi::role::halo::LockAsk = abi::decode(&calls[0].payload).unwrap();
    assert_eq!(
        asked,
        abi::role::halo::LockAsk::Release {
            name: b"served/5".to_vec()
        }
    );
    let env = program::MockHost::env("serves");
    let step = program::awaiting::resume(parked, env, calls[0].ticket, Ok(abi::encode(&())));
    finishes(&host, step, "serves");
}

#[test]
fn a_letter_is_written_only_in_a_format_that_carries_it() {
    use crate::letters::carries;
    use crate::versions::VERSIONS;
    use crate::wire::Letter;
    let [first, .., newest] = VERSIONS else {
        panic!("a format that carries Records follows the first");
    };
    let role = "crosspond/release".to_owned();
    let records = Letter::Records(vec![(role.clone(), [3; 32])]);
    let recorded = Letter::Land(Box::new(Op::Recorded {
        link: FAR,
        version: [3; 32],
        record: "{}\n".to_owned(),
    }));
    let unspoken = Letter::Unspoken { role };
    assert!(!carries(first, &records));
    assert!(!carries(first, &recorded));
    assert!(carries(first, &unspoken));
    assert!(carries(newest, &records));
    assert!(carries(newest, &recorded));
    assert!(carries(newest, &unspoken));
    assert!(!carries(&[0; 32], &unspoken));
}

const BEFORE_ROWS: usize = 4;

#[test]
fn a_format_older_than_rows_is_written_the_ops_that_said_them_and_told_of_no_row_that_has_grown() {
    use crate::letters::spelled;
    use crate::versions::VERSIONS;
    use crate::wire::Letter;
    use crosspond_contract::{StandingRow, spoken_key};
    let [first, .., newest] = VERSIONS else {
        panic!("a format that carries Rows follows the first");
    };
    let stands = &VERSIONS[BEFORE_ROWS];
    let letter = |rows| Letter::Land(Box::new(landing(rows)));
    let role = "crosspond/release".to_owned();
    let spoken = letter(vec![row(
        spoken_key(&role),
        abi::encode(&vec![[3u8; 32]]),
        1,
    )]);
    let told = |version, letter: &Letter| spelled(version, letter.clone()).unwrap();
    assert_eq!(told(newest, &spoken), std::slice::from_ref(&spoken));
    let heard = Op::Heard {
        link: FAR,
        role,
        versions: vec![[3; 32]],
        height: 9,
        header: None,
        proof: proof(1),
    };
    assert_eq!(told(first, &spoken), [Letter::Land(Box::new(heard))]);
    let reads = letter(vec![row(reads_key(), vec![2], 1)]);
    let standing = Op::Stands {
        link: FAR,
        height: 9,
        header: None,
        rows: vec![StandingRow::Reads {
            level: 2,
            proof: proof(1),
        }],
    };
    assert_eq!(told(stands, &reads), [Letter::Land(Box::new(standing))]);
    assert!(spelled(first, reads).is_err());
    let grown = letter(vec![row(reads_key(), vec![2, 7], 1)]);
    assert_eq!(told(newest, &grown), std::slice::from_ref(&grown));
    assert!(spelled(stands, grown).is_err());
}

#[test]
fn a_blob_is_asked_by_its_row_or_beside_the_other_wants_of_a_relay_that_reads_none() {
    use crate::letters::wanting;
    use crate::versions::VERSIONS;
    use crate::wire::{Letter, Wants};
    use crosspond_contract::{Carriage, Carrying, carriage_key, older};
    let [first, .., newest] = VERSIONS else {
        panic!("a format that carries Rows follows the first");
    };
    let carriage = Carriage {
        link: HOME,
        port: "crosspond/release".to_owned(),
        blob: abi::BlobId::Sha256([3; 32]),
        len: 5,
        program: "release".to_owned(),
        told: None,
        state: Carrying::Open,
    };
    let blob = proven(vec![row(carriage_key(7), abi::encode(&carriage), 4)]);
    let (by_row, unsaid) = wanting(newest, Wants::default(), vec![blob.clone()]);
    assert_eq!(by_row, [Letter::Carries(vec![blob.clone()])]);
    assert!(unsaid.is_empty());
    let beside = Wants {
        carriages: older::asking(&blob).unwrap(),
        ..Wants::default()
    };
    assert_eq!(beside.carriages.len(), 1);
    let mut value = abi::encode(&carriage);
    value.push(1);
    let grown = proven(vec![row(carriage_key(8), value, 5)]);
    let (asked, unsaid) = wanting(first, Wants::default(), vec![grown, blob]);
    assert_eq!(asked, [Letter::Wants(beside)]);
    assert_eq!(unsaid.len(), 1);
    assert_eq!(
        wanting(first, Wants::default(), Vec::new()),
        (Vec::new(), Vec::new())
    );
}

#[test]
fn an_end_no_one_dials_is_told_the_formats_the_other_knows_only_in_one_that_carries_them() {
    use crate::letters::introducing;
    use crate::versions::VERSIONS;
    use crate::wire::Letter;
    let newest = VERSIONS.last().expect("a recorded format");
    let knows = Letter::Knows(VERSIONS.to_vec());
    assert_eq!(introducing(newest), Some(knows));
    assert_eq!(introducing(&VERSIONS[BEFORE_ROWS]), None);
}

#[test]
fn a_link_carries_people_only_in_a_format_that_carries_their_row() {
    use crate::letters::carries;
    use crate::versions::VERSIONS;
    use crate::wire::Letter;
    use crosspond_contract::{Letters, people_key};
    let people = row(people_key(HOME, 1), vec![0; 4], 1);
    let letter = Letter::Land(Box::new(landing(vec![people])));
    for version in VERSIONS {
        let letters = Letters {
            known: vec![*version],
            met: Some(*version),
        };
        assert_eq!(letters.carries_rows(), carries(version, &letter));
    }
}

#[test]
fn where_the_other_end_stands_is_read_of_a_row_that_has_grown() {
    use crate::owed::reported;
    let mine = taken(3, 1, 9, None);
    let mut value = abi::encode(&mine);
    value.push(1);
    let key = crosspond_contract::taken_key(HOME);
    assert_eq!(reported(&proven(vec![row(key, value, 1)])), Some(mine));
    assert_eq!(reported(&proven(Vec::new())), None);
}

#[test]
fn speaks_none_is_answered_only_for_a_role_whose_spoken_row_is_absent() {
    use crate::letters::speaks_none;
    use crate::wire::Letter;
    let kept = "crosspond/release".to_owned();
    let absent = "crosspond/board".to_owned();
    let asked = vec![kept.clone(), absent.clone()];
    let none = vec![Letter::Unspoken { role: absent }];
    assert_eq!(speaks_none(&asked, &[kept]), none);
}

#[test]
fn each_letter_format_grows_only_at_its_end_and_the_newest_is_the_wire() {
    use pack::Change;
    use protocol::{baseline, from_baseline, versions};
    let current = baseline(&borsh::schema::BorshSchemaContainer::for_type::<
        crate::wire::Letter,
    >())
    .unwrap();
    let mut written: Vec<&[u8]> = crate::versions::RECORDS.to_vec();
    written.push(current.as_slice());
    for pair in written.windows(2) {
        let (old, new) = (
            from_baseline(pair[0]).unwrap(),
            from_baseline(pair[1]).unwrap(),
        );
        let breaking: Vec<_> = pack::protocol(&old, &new)
            .into_iter()
            .filter(|difference| !matches!(difference.change, Change::Appended | Change::Grown))
            .collect();
        assert!(
            breaking.is_empty(),
            "a format reads its elder's letters otherwise: {breaking:?}"
        );
    }
    let newest_is_current = crate::versions::RECORDS
        .last()
        .is_some_and(|newest| *newest == current.as_slice());
    if newest_is_current {
        return;
    }
    if std::env::var_os("RECORDS_WRITE").is_some() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
        std::fs::write(versions::next_name(&dir).unwrap(), &current).unwrap();
        return;
    }
    panic!("the letter is no recorded format: write it with RECORDS_WRITE=1 as the next record");
}

#[test]
fn a_letter_is_written_in_the_newest_format_the_other_end_knows_and_in_none_it_does_not() {
    use crate::letters::{chosen_of, newer};
    use crate::versions::VERSIONS;
    use crosspond_contract::Letters;
    let newest = *VERSIONS.last().unwrap();
    assert_eq!(chosen_of(None), Some(newest));
    let knowing = |known: Vec<[u8; 32]>| Letters { known, met: None };
    assert_eq!(
        chosen_of(Some(&knowing(vec![[9; 32], VERSIONS[0]]))),
        Some(VERSIONS[0])
    );
    assert_eq!(chosen_of(Some(&knowing(VERSIONS.to_vec()))), Some(newest));
    assert_eq!(chosen_of(Some(&knowing(vec![[9; 32]]))), None);
    assert_eq!(newer(&VERSIONS[0]), &VERSIONS[1..]);
    assert!(newer(&newest).is_empty());
    assert!(newer(&[9; 32]).is_empty());
}

#[test]
fn a_carriages_parts_fit_only_within_the_length_the_chain_asks_whatever_the_relay_says() {
    use crate::letters::fits;
    assert!(fits(0, 10, 10));
    assert!(fits(4, 6, 10));
    assert!(!fits(4, 7, 10));
    assert!(fits(0, 0, 0));
    assert!(!fits(0, 1, 0));
}

#[test]
fn two_ends_that_owe_each_other_nothing_stop_writing_their_standing() {
    use crate::owed::reports;
    use crosspond_contract::Taken;
    struct End {
        mine: Taken,
        theirs: Option<Taken>,
        written: Option<Option<u64>>,
    }
    let stood = |at: u64| Taken {
        next_in: 1,
        epoch: 0,
        validators: Vec::new(),
        header: None,
        low_out: 1,
        at,
        reported: None,
    };
    let mut ends = [
        End {
            mine: stood(3),
            theirs: None,
            written: None,
        },
        End {
            mine: stood(5),
            theirs: None,
            written: None,
        },
    ];
    let mut letters = 0;
    for _ in 0..8 {
        let mut wrote = false;
        for from in [0, 1] {
            let to = 1 - from;
            let owes = reports(
                ends[from].theirs.as_ref(),
                &ends[from].mine,
                ends[from].mine.at,
                ends[from].written,
            );
            if !owes {
                continue;
            }
            let row = ends[from].mine.clone();
            ends[from].written = Some(row.reported);
            ends[to].mine.reported = Some(row.at);
            ends[to].theirs = Some(row);
            letters += 1;
            wrote = true;
        }
        if !wrote {
            assert_eq!(letters, 3);
            return;
        }
    }
    panic!("two ends still write their standing after {letters} letters");
}

fn found_at(close: u64, row: Sought, answers: &[Found]) -> (Found, Vec<Option<u64>>) {
    let mut told = answers.iter().cloned();
    let mut before = Vec::new();
    let walked = ready(walk(vec![row], async |asked: Vec<Asked>| {
        before.extend(asked.iter().map(|asked| asked.before));
        let rows = asked
            .into_iter()
            .map(|asked| abi::prove::Proven {
                key: asked.key,
                found: told
                    .next()
                    .expect("one page more was asked than the log has"),
            })
            .collect();
        let header = header();
        Ok((close, Proved { header, rows }))
    }));
    (walked.unwrap().found.pop().unwrap(), before)
}

#[test]
fn a_row_is_paged_back_only_while_the_close_may_hold_it() {
    let row = |since| Sought::holding(vec![1], Vec::new()).since(since);
    let further = [Found::Before(2_048), Found::Before(1_024), written(7)];
    for held in [Some(9), Some(3), None] {
        let (found, before) = found_at(9, row(held), &further);
        assert_eq!(found, written(7));
        assert_eq!(before, [None, Some(2_048), Some(1_024)]);
    }
    let (found, before) = found_at(9, row(Some(10)), &further);
    assert_eq!(found, Found::Absent);
    assert_eq!(before, [None]);
}

#[test]
fn a_row_beside_others_is_paged_back_only_while_the_close_holds_one_of_them() {
    let paged = |sent: u64| {
        let mut pages = 0;
        let packet = Sought::newest(vec![1]).since(Some(sent));
        let low = Sought::newest(vec![2]).beside();
        let walked = ready(walk(vec![packet, low], async |asked: Vec<Asked>| {
            pages += 1;
            let rows = asked
                .into_iter()
                .map(|asked| abi::prove::Proven {
                    found: match asked.before {
                        None => Found::Before(1_024),
                        Some(_) => written(asked.key[0].into()),
                    },
                    key: asked.key,
                })
                .collect();
            let header = header();
            Ok((9, Proved { header, rows }))
        }));
        (walked.unwrap().found, pages)
    };
    assert_eq!(paged(9), (vec![written(1), written(2)], 2));
    assert_eq!(paged(10), (vec![Found::Absent, Found::Absent], 1));
}

#[test]
fn a_row_the_close_holds_at_another_value_is_not_the_one_asked() {
    let changed = Sought::holding(vec![1], vec![5]);
    let (found, before) = found_at(9, changed, &[written(7)]);
    assert_eq!(found, Found::Absent);
    assert_eq!(before, [None]);
}

#[test]
fn a_join_a_relay_ends_without_a_word_says_that_its_network_has_to_update() {
    let founded = Op::JoinFounded {
        network: [1; 32],
        name: "pine".to_owned(),
        genesis: 1,
        beginning: Beginning {
            version: 21,
            epoch_length: 64,
            validators: vec![vec![2; 32]],
        },
        links: Vec::new(),
        header: header(),
        peer: HOME,
        opened: proof(0),
        halos: Vec::new(),
        halos_proof: proof(1),
    };
    assert!(unanswered(&founded).contains("once it has updated"));
    let older = Op::Join {
        network: [1; 32],
        name: "pine".to_owned(),
        genesis: 1,
        epoch_length: 64,
        header: header(),
        peer: HOME,
        opened: proof(0),
        halos: Vec::new(),
        halos_proof: proof(1),
    };
    assert!(!unanswered(&older).contains("updated"));
}

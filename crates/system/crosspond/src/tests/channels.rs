//! Two networks, each a MockChain with crosspond, chat and a probe that binds a port, and a relay
//! between them built from core's state, block and certificate code: a channel's handshake, its
//! packets, their acks and a timeout cross both ways and pass each side's light client; a refused
//! channel takes nothing, and a channel's packet names an account only as SendFor does.
use std::cell::Cell;

use ::program::Reply as Wanted;
use abi::role::crosspond::{Callback, Channel, ChannelId, ChannelState, Received};
use abi::role::identity::Kind as Kinds;

use super::*;

const PROBE: &str = "probe";
const CHAT_ACCOUNT: AccountNumber = 903;
const ATTRIBUTION_ACCOUNT: AccountNumber = 904;
const BOB: AccountNumber = 8;
const BOB_KEY: &[u8] = b"bob-key";
const SEATS: [u64; 4] = [1, 2, 3, 4];
const HEARD: Item<Vec<Callback>> = Item::new("heard");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
enum Probing {
    Bind,
    Open {
        number: u64,
        to: NetworkId,
        to_port: String,
    },
    Send {
        channel: ChannelId,
        data: Vec<u8>,
        deadline: Option<u64>,
    },
    Called(Callback),
}

const CALLED: u8 = 3;
const REFUSED_CHANNEL: u64 = 9;

struct Probe;

impl Program for Probe {
    const NAME: &'static str = PROBE;
    type Op = Probing;
    type Query = ();
    type Reply = Vec<Callback>;

    fn execute(ctx: &ExecCtx, op: Probing) -> Result<(), Error> {
        let asked = match op {
            Probing::Bind => Op::Bind {
                port: PROBE.into(),
                callback: vec![CALLED],
            },
            Probing::Open { number, to, to_port } => Op::OpenChannel {
                port: PROBE.into(),
                number,
                to,
                to_port,
                account: Some(ALICE),
            },
            Probing::Send {
                channel,
                data,
                deadline,
            } => Op::Transmit {
                channel,
                data,
                deadline,
                account: Some(ALICE),
            },
            Probing::Called(callback) => return heard(ctx, callback),
        };
        ctx.emit(PROGRAM, &asked, Wanted::None);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Callback>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

fn heard(ctx: &ExecCtx, callback: Callback) -> Result<(), Error> {
    if let Callback::Open { channel, .. } = &callback {
        let refused = channel.number == REFUSED_CHANNEL;
        if refused {
            return Err(::program::unauthorized("the probe takes no channel numbered 9"));
        }
    }
    if let Callback::Recv { data, .. } = &callback {
        let refused = data.as_slice() == b"refuse";
        if refused {
            return Err(::program::invalid("the probe refuses this packet"));
        }
        ctx.set_return_data([b"ack ".as_slice(), data].concat());
    }
    let mut heard = HEARD.get(ctx)?.unwrap_or_default();
    heard.push(callback);
    HEARD.put(ctx, &heard);
    Ok(())
}

struct Net {
    chain: MockChain,
    id: NetworkId,
    name: &'static str,
    epoch: Cell<u64>,
}

impl Net {
    fn founded(id: NetworkId, name: &'static str, peer: NetworkId, peer_name: &str) -> Net {
        let roles = roles()
            .iter()
            .map(|(role, program)| (role.to_owned(), program.clone()))
            .chain([
                (PORT.to_owned(), chat::PROGRAM.to_owned()),
                (PROBE.to_owned(), PROBE.to_owned()),
            ])
            .collect();
        let mut chain = chain_at(roles, &id);
        chain.seat::<chat::Chat>(chat::PROGRAM);
        chain.seat::<access::Access>("access");
        chain.seat::<attribution::Attribution>(attribution::PROGRAM);
        chain.seat::<Probe>(PROBE);
        chain.register(chat::PROGRAM, CHAT_ACCOUNT);
        chain.register(attribution::PROGRAM, ATTRIBUTION_ACCOUNT);
        chain.hold(BOB_KEY, BOB);
        chain.profile(Profile {
            number: BOB,
            name: "bob".into(),
            kind: Kind::User,
        });
        let open = Op::Open {
            network: peer,
            name: peer_name.into(),
            epoch_length: EPOCH_LENGTH,
            epoch: 0,
            kind: CertificateKind::Ed25519SimplexFinalize,
            validators: seat_keys(&SEATS),
        };
        vote(&chain, &open).unwrap();
        open_port(&chain, PROBE, vec![peer]);
        open_port(&chain, PORT, vec![peer]);
        let net = Net {
            chain,
            id,
            name,
            epoch: Cell::new(0),
        };
        net.chat(USER, &chat::Op::BindPort).unwrap();
        net.probe(Probing::Bind).unwrap();
        net
    }

    fn next_epoch(&self) -> u64 {
        let next = self.epoch.get() + 1;
        self.epoch.set(next);
        next
    }

    fn advance(&self, time: u64) {
        let height = self.chain.env(PROGRAM).height;
        self.chain.at(height + 1, time);
    }

    fn chat(&self, key: &[u8], op: &chat::Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(key.to_vec()), chat::PROGRAM, op)
    }

    fn probe(&self, op: Probing) -> Result<Vec<u8>, Error> {
        self.chain.submit(Origin::Signed(USER.to_vec()), PROBE, &op)
    }

    fn heard(&self) -> Vec<Callback> {
        self.chain.query(PROBE, &()).unwrap()
    }

    fn channel(&self, channel: &ChannelId) -> Option<Channel> {
        ask(&self.chain, &Query::Channel(channel.clone()), |reply| match reply {
            Reply::Channel(row) => Some(row),
            _ => None,
        })
    }
}

fn networks() -> (Net, Net) {
    let here = Net::founded(HERE, "here", THERE, THERE_NAME);
    let there = Net::founded(THERE, THERE_NAME, HERE, "here");
    (here, there)
}

fn relay(from: &Net, to: &Net) {
    let next_in = link_of(&to.chain, from.id).expect("linked").next_in;
    let fresh: Vec<Packet> = outbound(&from.chain, to.id, 0)
        .into_iter()
        .filter(|packet| packet.seq >= next_in)
        .collect();
    let epoch = from.next_epoch();
    let built = built_by(from.name, epoch, vec![Epoch::seated(&SEATS, fresh)])
        .pop()
        .expect("one epoch was built");
    let header = Op::Header {
        from: from.id,
        header: built.header,
    };
    submit(&to.chain, STRANGER, &header).unwrap();
    let deliver = Op::DeliverProven {
        from: from.id,
        epoch,
        low: None,
        packets: built.proven,
    };
    submit(&to.chain, STRANGER, &deliver).unwrap();
}

fn ack(sender: &Net, taker: &Net) {
    let acks: Vec<Settled> = outbound(&sender.chain, taker.id, 0)
        .iter()
        .filter_map(|packet| settled_row(&taker.chain, sender.id, packet.seq))
        .collect();
    let epoch = taker.next_epoch();
    let acking = Epoch {
        acks,
        ..Epoch::seated(&SEATS, Vec::new())
    };
    let built = built_by(taker.name, epoch, vec![acking])
        .pop()
        .expect("one epoch was built");
    let op = Op::Acked {
        from: taker.id,
        acked: acked(epoch, Some(&built.header), built.acks),
    };
    submit(&sender.chain, STRANGER, &op).unwrap();
}

fn probe_channel(number: u64) -> ChannelId {
    ChannelId {
        opener: HERE,
        port: PROBE.into(),
        number,
    }
}

fn received(taker: &Net, from: NetworkId, seq: u64) -> Option<Received> {
    let settled = settled_row(&taker.chain, from, seq)?;
    settled.result.ok().map(|bytes| abi::decode(&bytes).unwrap())
}

#[test]
fn a_channel_opens_carries_a_packet_both_ways_and_acks_it() {
    let (here, there) = networks();
    let channel = probe_channel(1);
    here.probe(Probing::Open {
        number: 1,
        to: THERE,
        to_port: PROBE.into(),
    })
    .unwrap();
    assert_eq!(
        here.channel(&channel).map(|row| row.state),
        Some(ChannelState::Opening)
    );
    here.probe(Probing::Send {
        channel: channel.clone(),
        data: b"ping".to_vec(),
        deadline: None,
    })
    .unwrap();
    here.advance(2_000);
    relay(&here, &there);
    let taken = there.channel(&channel).expect("there holds the channel");
    assert_eq!(
        (taken.port.as_str(), taken.network, taken.state),
        (PROBE, HERE, ChannelState::Open)
    );
    let recv = Callback::Recv {
        channel: channel.clone(),
        seq: 2,
        data: b"ping".to_vec(),
    };
    let open = Callback::Open {
        channel: channel.clone(),
        port: PROBE.into(),
        network: HERE,
    };
    assert_eq!(there.heard(), vec![open, recv]);
    assert_eq!(
        received(&there, HERE, 2),
        Some(Received::Ran(Ok(b"ack ping".to_vec())))
    );
    ack(&here, &there);
    assert_eq!(
        here.channel(&channel).map(|row| row.state),
        Some(ChannelState::Open)
    );
    let opened = Callback::Opened {
        channel: channel.clone(),
        result: Ok(()),
    };
    let acked_ping = Callback::Ack {
        channel: channel.clone(),
        seq: 2,
        data: b"ping".to_vec(),
        result: Ok(b"ack ping".to_vec()),
    };
    assert_eq!(here.heard(), vec![opened, acked_ping]);
    assert!(outbound(&here.chain, THERE, 0).is_empty());
    there
        .probe(Probing::Send {
            channel: channel.clone(),
            data: b"pong".to_vec(),
            deadline: None,
        })
        .unwrap();
    there.advance(3_000);
    relay(&there, &here);
    ack(&there, &here);
    let back = Callback::Ack {
        channel: channel.clone(),
        seq: 1,
        data: b"pong".to_vec(),
        result: Ok(b"ack pong".to_vec()),
    };
    assert_eq!(there.heard().last(), Some(&back));
    let pong = Callback::Recv {
        channel,
        seq: 1,
        data: b"pong".to_vec(),
    };
    assert_eq!(here.heard().last(), Some(&pong));
}

#[test]
fn a_packet_past_its_deadline_times_out_and_a_refused_one_acks_its_refusal() {
    let (here, there) = networks();
    let channel = probe_channel(1);
    here.probe(Probing::Open {
        number: 1,
        to: THERE,
        to_port: PROBE.into(),
    })
    .unwrap();
    for (data, deadline) in [(b"late".to_vec(), Some(2_500)), (b"refuse".to_vec(), None)] {
        let send = Probing::Send {
            channel: channel.clone(),
            data,
            deadline,
        };
        here.probe(send).unwrap();
    }
    here.advance(2_000);
    there.advance(5_000);
    relay(&here, &there);
    assert_eq!(received(&there, HERE, 2), Some(Received::Late));
    let refused = match received(&there, HERE, 3) {
        Some(Received::Ran(Err(refusal))) => refusal,
        other => panic!("the probe's refusal is the ack: {other:?}"),
    };
    assert_eq!(refused.reason, code::INVALID_INPUT);
    ack(&here, &there);
    let heard = here.heard();
    let timeout = Callback::Timeout {
        channel: channel.clone(),
        seq: 2,
        data: b"late".to_vec(),
    };
    let refusal = Callback::Ack {
        channel,
        seq: 3,
        data: b"refuse".to_vec(),
        result: Err(refused),
    };
    assert_eq!(heard[1..], [timeout, refusal]);
}

#[test]
fn a_port_no_program_bound_refuses_the_channel_and_it_takes_no_more_sends() {
    let (here, there) = networks();
    let channel = probe_channel(4);
    here.probe(Probing::Open {
        number: 4,
        to: THERE,
        to_port: "nobody".into(),
    })
    .unwrap();
    here.advance(2_000);
    relay(&here, &there);
    assert_eq!(there.channel(&channel), None);
    ack(&here, &there);
    let Some(Channel {
        state: ChannelState::Refused(refusal),
        ..
    }) = here.channel(&channel)
    else {
        panic!("the channel was refused");
    };
    assert_eq!(refusal.reason, code::NOT_FOUND);
    let opened = Callback::Opened {
        channel: channel.clone(),
        result: Err(refusal),
    };
    assert_eq!(here.heard(), vec![opened]);
    let send = Probing::Send {
        channel,
        data: b"after".to_vec(),
        deadline: None,
    };
    assert_eq!(code_of(here.probe(send)), code::WRONG_STATE);
}

#[test]
fn a_channel_opens_only_under_its_openers_id_and_a_port_binds_to_one_program() {
    let (here, there) = networks();
    let forged = Packet {
        body: Body::Open {
            channel: ChannelId {
                opener: ELSEWHERE,
                port: PROBE.into(),
                number: 1,
            },
            to_port: PROBE.into(),
        },
        ..packet_from(&here)
    };
    let epoch = here.next_epoch();
    let built = built_by(here.name, epoch, vec![Epoch::seated(&SEATS, vec![forged])])
        .pop()
        .expect("one epoch was built");
    let header = Op::Header {
        from: HERE,
        header: built.header,
    };
    submit(&there.chain, STRANGER, &header).unwrap();
    let deliver = Op::DeliverProven {
        from: HERE,
        epoch,
        low: None,
        packets: built.proven,
    };
    submit(&there.chain, STRANGER, &deliver).unwrap();
    let refusal = settled_row(&there.chain, HERE, 1).map(|settled| settled.result);
    assert!(matches!(refusal, Some(Err(refused)) if refused.reason == code::UNAUTHORIZED));
    let taken = Op::Bind {
        port: PROBE.into(),
        callback: Vec::new(),
    };
    let by_board = there
        .chain
        .submit(Origin::Program(BOARD.into()), PROGRAM, &taken);
    assert_eq!(code_of(by_board), code::UNAUTHORIZED);
    assert_eq!(code_of(submit(&there.chain, USER, &taken)), code::UNAUTHORIZED);
}

#[test]
fn an_app_that_refuses_a_channel_gets_none_of_the_data_that_came_with_its_open() {
    let (here, there) = networks();
    let channel = probe_channel(REFUSED_CHANNEL);
    here.probe(Probing::Open {
        number: REFUSED_CHANNEL,
        to: THERE,
        to_port: PROBE.into(),
    })
    .unwrap();
    let send = Probing::Send {
        channel: channel.clone(),
        data: b"early".to_vec(),
        deadline: None,
    };
    here.probe(send).unwrap();
    here.advance(2_000);
    relay(&here, &there);
    assert!(there.heard().is_empty(), "{:?}", there.heard());
    let Some(Channel {
        state: ChannelState::Refused(refusal),
        ..
    }) = there.channel(&channel)
    else {
        panic!("the probe refused the channel");
    };
    assert_eq!(refusal.reason, code::UNAUTHORIZED);
    let early = settled_row(&there.chain, HERE, 2).map(|settled| settled.result);
    assert!(matches!(&early, Some(Err(refused)) if refused.reason == code::WRONG_STATE));
    ack(&here, &there);
    let heard = here.heard();
    let [Callback::Opened { result: Err(_), .. }, Callback::Ack { result: Err(_), .. }] = &heard[..]
    else {
        panic!("the opener hears the refusal and its data's: {heard:?}");
    };
}

#[test]
fn a_program_on_a_port_no_role_names_sends_as_its_own_account_alone() {
    let (here, _there) = networks();
    here.chain.profile(Profile {
        number: BOARD_ACCOUNT,
        name: "board".into(),
        kind: Kinds::System(BOARD.into()),
    });
    let board = Origin::Program(BOARD.into());
    let bind = Op::Bind {
        port: "free".into(),
        callback: Vec::new(),
    };
    here.chain.submit(board.clone(), PROGRAM, &bind).unwrap();
    let open = |account| Op::OpenChannel {
        port: "free".into(),
        number: 1,
        to: THERE,
        to_port: PROBE.into(),
        account,
    };
    let as_alice = here.chain.submit(board.clone(), PROGRAM, &open(Some(ALICE)));
    assert_eq!(code_of(as_alice), code::UNAUTHORIZED);
    here.chain.submit(board, PROGRAM, &open(None)).unwrap();
    let [sent] = &outbound(&here.chain, THERE, 0)[..] else {
        panic!("one Open is owed");
    };
    assert_eq!(sent.from, BOARD_ACCOUNT);
}

fn packet_from(net: &Net) -> Packet {
    Packet {
        source: net.id,
        destination: THERE,
        seq: 1,
        from: ALICE,
        name: "alice".into(),
        body: Body::Data {
            channel: probe_channel(0),
            data: Vec::new(),
        },
        sent: 0,
        deadline: None,
    }
}

fn dm_room(account: AccountNumber, network: NetworkId, theirs: AccountNumber) -> String {
    chat::foreign_dm_channel_id(
        account,
        ::program::Foreign {
            network,
            account: theirs,
        },
    )
}

fn texts(net: &Net, room: &str) -> Vec<String> {
    let asked = chat::Query::Roots {
        channel_id: room.into(),
        viewer: Vec::new(),
        page: Default::default(),
    };
    let chat::Reply::Roots(page) = net.chain.query(chat::PROGRAM, &asked).unwrap() else {
        panic!("Roots answers a page of messages");
    };
    page.items.iter().map(|row| row.text.clone()).collect()
}

#[test]
fn a_direct_room_between_two_networks_crosses_on_chats_channel_both_ways() {
    let (here, there) = networks();
    let bob = ::program::Foreign {
        network: THERE,
        account: BOB,
    };
    let open = chat::Op::CreateForeignDm {
        counterpart: bob,
        name: "bob@there".into(),
    };
    here.chat(USER, &open).unwrap();
    let room_here = dm_room(ALICE, THERE, BOB);
    let hello = chat::Op::PostMessage {
        channel_id: room_here.clone(),
        message_id: "m1".into(),
        blocks: chat::parse_message("hello bob"),
        thread: None,
    };
    here.chat(USER, &hello).unwrap();
    let channel = ChannelId {
        opener: HERE,
        port: PORT.into(),
        number: 0,
    };
    let owed: Vec<Body> = outbound(&here.chain, THERE, 0)
        .into_iter()
        .map(|packet| packet.body)
        .collect();
    let [Body::Open { channel: opened, .. }, Body::Data { .. }] = &owed[..] else {
        panic!("the room's first write opens chat's channel and sends on it: {owed:?}");
    };
    assert_eq!(*opened, channel);
    here.advance(2_000);
    relay(&here, &there);
    let room_there = dm_room(BOB, HERE, ALICE);
    assert_eq!(texts(&there, &room_there), vec!["hello bob".to_owned()]);
    assert!(matches!(
        received(&there, HERE, 2),
        Some(Received::Ran(Ok(_)))
    ));
    ack(&here, &there);
    assert_eq!(
        here.channel(&channel).map(|row| row.state),
        Some(ChannelState::Open)
    );
    assert!(outbound(&here.chain, THERE, 0).is_empty());
    let reply = chat::Op::PostMessage {
        channel_id: room_there,
        message_id: "r1".into(),
        blocks: chat::parse_message("hi alice"),
        thread: None,
    };
    there.chat(BOB_KEY, &reply).unwrap();
    let back: Vec<Body> = outbound(&there.chain, HERE, 0)
        .into_iter()
        .map(|packet| packet.body)
        .collect();
    let [Body::Data { channel: on, .. }] = &back[..] else {
        panic!("the reply sends on the channel the other network opened: {back:?}");
    };
    assert_eq!(*on, channel);
    there.advance(3_000);
    relay(&there, &here);
    ack(&there, &here);
    assert_eq!(
        texts(&here, &room_here),
        vec!["hi alice".to_owned(), "hello bob".to_owned()]
    );
    assert!(outbound(&there.chain, HERE, 0).is_empty());
}

#[test]
fn a_port_the_network_has_not_opened_to_the_opener_refuses_its_channel() {
    let (here, there) = networks();
    open_port(&there.chain, PROBE, Vec::new());
    let channel = probe_channel(2);
    here.probe(Probing::Open {
        number: 2,
        to: THERE,
        to_port: PROBE.into(),
    })
    .unwrap();
    here.advance(2_000);
    relay(&here, &there);
    assert_eq!(there.channel(&channel), None);
    assert!(there.heard().is_empty());
    let refusal = settled_row(&there.chain, HERE, 1).map(|settled| settled.result);
    assert!(matches!(&refusal, Some(Err(refused)) if refused.reason == code::UNAUTHORIZED));
}

#[test]
fn the_program_a_role_names_now_binds_the_port_its_old_id_held() {
    let chain = chain();
    let renamed = Bound {
        owner: "board-before-its-rename".into(),
        callback: vec![1],
    };
    let key = crate::state::BOUND.key(&PORT.to_owned());
    chain
        .host(PROGRAM)
        .borrow_mut()
        .state
        .insert(key, abi::encode(&renamed));
    let bind = Op::Bind {
        port: PORT.into(),
        callback: vec![2],
    };
    let board = Origin::Program(BOARD.into());
    chain.submit(board, PROGRAM, &bind).unwrap();
    let bound = ask(&chain, &Query::Bound { port: PORT.into() }, |reply| match reply {
        Reply::Bound(bound) => Some(bound),
        _ => None,
    });
    let expected = Bound {
        owner: BOARD.into(),
        callback: vec![2],
    };
    assert_eq!(bound, Some(expected));
    let by_parker = chain.submit(Origin::Program(PARKER.into()), PROGRAM, &bind);
    assert_eq!(code_of(by_parker), code::UNAUTHORIZED);
}

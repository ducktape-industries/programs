//! Two people of two networks in one sealed direct room, over the real programs of both: each
//! network orders its own person's group and keeps the other's in step, and what one tells the other
//! is carried when a test says so. Both chains hold one name and both people one number.
use abi::open::Open;
use conversations::SealedFile;
use crosspond_contract::{self as role, LinkId, Packet};
use messaging_protocol::Op as Wire;
use program::{AccountNumber, BlobId, NetworkId, code};
use protocol::Protocol as _;

use super::*;
use crate::across::written_as;

const HERE: NetworkId = [0x11; 32];
const THERE: NetworkId = [0x22; 32];
const LINK: LinkId = 1;
const ROOM: &str = "dm-1-1@1";
const ONE: AccountNumber = 1;
const VALIDATORS: [u64; 4] = [21, 22, 23, 24];

pub(super) async fn two_of(host: &Machine, place: &str) -> Result<Option<Vec<u64>>, Error> {
    let resource = Rooms::resource(place);
    let across = host.query(conversations::ask::Across { resource }).await?;
    let across = across.and_then(|across| across.read());
    Ok(across.map(|across| vec![across.ours, across.theirs]))
}

pub(super) async fn crossing(host: &Machine, place: &str) -> Result<Crossing, Error> {
    let asked = chat::ask::SealsAcross {
        channel_id: place.to_owned(),
    };
    let told = host.query(asked).await?;
    Ok(match told.and_then(|told| told.read()) {
        Some(chat::SealsAcross::Ready) => Crossing::Ready,
        Some(chat::SealsAcross::Closed) => Crossing::Closed,
        Some(chat::SealsAcross::Untold) | None => Crossing::Untold,
    })
}

struct Network {
    chain: Rc<MockChain>,
    carried: Cell<u64>,
    refuses: Cell<bool>,
}

struct World {
    here: Network,
    there: Network,
}

fn by(program: &str) -> Origin {
    Origin::Program(program.into())
}

impl Network {
    fn founded(home: NetworkId, other: NetworkId, key: &[u8], name: &str) -> Network {
        let filled = [
            (abi::role::CROSSPOND, crosspond::PROGRAM),
            (chat::ROLE, chat::PROGRAM),
            (Wire::ROLE, chat::PROGRAM),
        ];
        let roles = (MockHost::roles().iter())
            .map(|(role, program)| (role.to_owned(), program.clone()))
            .chain(filled.map(|(role, program)| (role.to_owned(), program.to_owned())))
            .collect();
        let mut chain = MockChain::founded(roles);
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat_awaiting::<crosspond::Crosspond>(crosspond::PROGRAM);
        chain.seat::<crosspond_rig::halo::Halo>(MockHost::role(abi::role::HALO));
        chain.seat::<identity::Identity>(identity::PROGRAM);
        chain.seat::<conversations::Conversations>(conversations::PROGRAM);
        chain.seat::<chat::Chat>(chat::PROGRAM);
        chain.seat::<access::Access>("access");
        chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        for program in [identity::PROGRAM, conversations::PROGRAM] {
            let host = chain.host(program);
            host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        }
        chain.at(2, NOW);
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        (chain.submit(signed(key), identity::PROGRAM, &create)).unwrap();
        for program in [chat::PROGRAM, conversations::PROGRAM, crosspond::PROGRAM] {
            let register = abi::kernel::identity::Ask::RegisterProgram {
                program: program.into(),
            };
            (chain.kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))).unwrap();
        }
        linked(&chain, home, other);
        chain.init(chat::PROGRAM, &()).unwrap();
        let direct = chat::Op::LetDirect {
            network: other,
            may: true,
        };
        (chain.submit(signed(key), chat::PROGRAM, &direct)).unwrap();
        let network = Network {
            chain: Rc::new(chain),
            carried: Cell::new(0),
            refuses: Cell::new(false),
        };
        network.hears(Some((Wire::VERSIONS, role::READS_CHANGES)));
        network
    }

    fn hears(&self, told: Option<(&[protocol::Version], u8)>) {
        let heard = store::Map::<(LinkId, String), ()>::new("heard/");
        let heard = heard.key(&(LINK, Wire::ROLE.to_owned()));
        let reads = store::Map::<LinkId, ()>::new("peer-reads/").key(&LINK);
        let rows = &mut self.chain.host(crosspond::PROGRAM).borrow_mut().state;
        rows.remove(&heard);
        rows.remove(&reads);
        if let Some((versions, level)) = told {
            rows.insert(heard, abi::encode(&(1u64, versions.to_vec())));
            rows.insert(reads, abi::encode(&level));
        }
    }

    fn card(&self, account: AccountNumber) -> Open<identity::Crossing> {
        let asked = identity::Query::Crossing { number: account };
        let card: identity::Reply = self.chain.query(identity::PROGRAM, &asked).unwrap();
        match card {
            identity::Reply::Crossing(Some(card)) => card,
            other => panic!("account {account} has no card: {other:?}"),
        }
    }

    fn takes_the_card_of(&self, other: &Network, account: AccountNumber) -> AccountNumber {
        let crossed = identity::Op::Crossed {
            link: LINK,
            account,
            card: other.card(account),
            pictured: false,
        };
        let crosspond = by(crosspond::PROGRAM);
        let issued = (self.chain).submit(crosspond, identity::PROGRAM, &crossed);
        abi::decode(&issued.unwrap()).unwrap()
    }

    fn owes(&self) -> Vec<Packet> {
        let asked = role::Query::Outbound {
            to: LINK,
            after: self.carried.get(),
            limit: None,
        };
        let owed: role::Reply = self.chain.query(crosspond::PROGRAM, &asked).unwrap();
        match owed {
            role::Reply::Outbound { packets, .. } => packets,
            other => panic!("Outbound answered {other:?}"),
        }
    }

    fn carry(&self, packet: Packet, to: &Network) {
        self.carried.set(packet.seq);
        let sender = to.takes_the_card_of(self, packet.from);
        let taken = match to.refuses.get() {
            true => Err(abi::Refusal::new(code::WRONG_STATE, "refused there")),
            false => {
                let Packet { port, op, .. } = &packet;
                crosspond_rig::delegated::run(&to.chain, LINK, port, sender, op.clone())
                    .map_err(program::kernel::refusal_from)
            }
        };
        let kept = [
            b"tells/".as_slice(),
            &LINK.to_be_bytes(),
            &packet.seq.to_be_bytes(),
        ];
        let rows = self.chain.host(crosspond::PROGRAM).borrow().state.clone();
        let Some(told) = rows.get(&kept.concat()) else {
            return;
        };
        let told: Vec<u8> = abi::decode(told).unwrap();
        let end = role::Delivery {
            to: LINK,
            seq: packet.seq,
            result: taken,
        };
        let told: chat::Op = abi::decode(&[told, abi::encode(&end)].concat()).unwrap();
        (self.chain)
            .submit(by(crosspond::PROGRAM), chat::PROGRAM, &told)
            .unwrap();
    }

    fn ends_the_next_block(&self) {
        let height = self.chain.env(chat::PROGRAM).height;
        self.chain.at(height + 2, NOW);
    }

    fn hand(&self, key: &'static [u8]) -> Hand {
        Hand {
            room: ROOM.to_owned(),
            ..Hand::new(&self.chain, ONE, key)
        }
    }

    fn opens_the_room(&self, key: &[u8], other: &Network) {
        let open = chat::Op::CreateForeignDm {
            counterpart: self.takes_the_card_of(other, ONE),
            name: "the two of them".into(),
        };
        (self.chain.submit(signed(key), chat::PROGRAM, &open)).unwrap();
    }
}

fn linked(chain: &MockChain, home: NetworkId, other: NetworkId) {
    chain.init(crosspond::PROGRAM, &home).unwrap();
    let open = role::Op::Open {
        network: other,
        name: "net".into(),
        epoch_length: 4,
        epoch: 0,
        kind: role::CertificateKind::Ed25519SimplexFinalize,
        validators: crosspond_rig::seat_keys(&VALIDATORS),
        peer: Some(LINK),
    };
    let held = role::Op::Hold {
        holder: role::Holder::Account(ONE),
    };
    let by_name = role::Op::Port {
        role: Wire::ROLE.into(),
        from: vec![LINK],
    };
    for vote in [open, held, by_name] {
        let validators = by(&MockHost::role(abi::role::VALIDATORS));
        chain.submit(validators, crosspond::PROGRAM, &vote).unwrap();
    }
}

impl World {
    fn new() -> (World, Hand, Hand) {
        let world = World {
            here: Network::founded(HERE, THERE, LAPTOP, "Ada"),
            there: Network::founded(THERE, HERE, DESK, "Bo"),
        };
        let (ada, bo) = (world.here.hand(LAPTOP), world.there.hand(DESK));
        (world, ada, bo)
    }

    fn talking() -> (World, Hand, Hand) {
        let (world, ada, bo) = World::new();
        assert!(ada.open_chat() && bo.open_chat());
        world.here.opens_the_room(LAPTOP, &world.there);
        assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked));
        world.carry_all();
        assert_eq!(ada.sends("hello"), None);
        world.carry_all();
        assert_eq!(bo.sends("hi"), None, "her key came with what she asked");
        world.carry_all();
        assert_eq!(ada.reads(), ["hello", "hi"]);
        assert_eq!(bo.reads(), ["hello", "hi"]);
        (world, ada, bo)
    }

    fn carry_all(&self) {
        let (here, there) = (&self.here, &self.there);
        loop {
            let (ours, theirs) = (here.owes(), there.owes());
            let nothing_owed = ours.is_empty() && theirs.is_empty();
            if nothing_owed {
                return;
            }
            for packet in ours {
                here.carry(packet, there);
            }
            for packet in theirs {
                there.carry(packet, here);
            }
        }
    }

    fn cards_cross(&self) {
        self.here.takes_the_card_of(&self.there, ONE);
        self.there.takes_the_card_of(&self.here, ONE);
    }
}

impl Hand {
    fn sends(&self, id: &str) -> Option<PeerKeys> {
        let held = self.held();
        let waits = block_on(reach::<Rooms>(&self.machine, &held, &self.room, true)).unwrap();
        match waits {
            Some(afar) => Some(afar.keys),
            None => {
                self.say(id).unwrap();
                None
            }
        }
    }

    fn tries(&self) -> Option<PeerKeys> {
        let held = self.held();
        let waits = block_on(reach::<Rooms>(&self.machine, &held, &self.room, false)).unwrap();
        waits.map(|afar| afar.keys)
    }
}

fn sorted(mut said: Vec<String>) -> Vec<String> {
    said.sort();
    said
}

#[test]
fn a_first_message_goes_with_every_device_of_the_other_person_off_and_only_theirs_opens_it() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat());
    assert!(bo.open_chat(), "he opened chat once, and closed it");
    world.here.opens_the_room(LAPTOP, &world.there);
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked));
    world.carry_all();
    assert_eq!(ada.tries(), None, "his network lent what he left there");
    ada.say("hello").unwrap();
    world.carry_all();
    assert_eq!(bo.reads(), ["hello"]);
    bo.say("hi").unwrap();
    world.carry_all();
    assert_eq!(ada.reads(), ["hello", "hi"]);
    assert_eq!(bo.reads(), ["hello", "hi"]);
}

#[test]
fn a_post_from_the_other_network_opens_as_the_id_it_was_written_by_and_as_no_other() {
    let (_world, _ada, bo) = World::talking();
    let asked = conversations::ask::MlsSealed {
        resource: Rooms::resource(&bo.room),
        after: 0,
        limit: PAGE,
    };
    let rows = block_on(bo.machine.query(asked)).unwrap();
    let written: Vec<_> = (rows.iter()).map(written_as::<Rooms>).collect();
    assert_eq!(written, [Some("hello"), Some("hi")]);
    let hers = MlsRow {
        message_id: "hello".into(),
        ..rows[0].clone()
    };
    assert_eq!(written_as::<Rooms>(&hers), None, "no copy is kept as that");
}

#[test]
fn two_people_who_open_the_room_at_once_each_start_a_group_and_read_both() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat() && bo.open_chat());
    world.here.opens_the_room(LAPTOP, &world.there);
    world.there.opens_the_room(DESK, &world.here);
    assert_eq!(ada.sends("from ada"), Some(PeerKeys::Asked));
    assert_eq!(bo.sends("from bo"), Some(PeerKeys::Asked));
    world.carry_all();
    ada.say("from ada").unwrap();
    bo.say("from bo").unwrap();
    world.carry_all();
    for reader in [&ada, &bo] {
        assert_eq!(sorted(reader.reads()), ["from ada", "from bo"]);
    }
}

#[test]
fn what_both_write_while_the_link_is_down_crosses_in_order_once_it_is_back() {
    let (world, ada, bo) = World::talking();
    assert_eq!(ada.sends("one"), None);
    assert_eq!(bo.sends("two"), None);
    assert_eq!(ada.sends("three"), None);
    assert_eq!(ada.reads(), ["hello", "hi", "one", "three"]);
    world.carry_all();
    assert_eq!(ada.reads(), ["hello", "hi", "one", "three", "two"]);
    assert_eq!(bo.reads(), ["hello", "hi", "two", "one", "three"]);
}

#[test]
fn a_new_device_reads_both_sides_of_what_came_before_it_and_writes_on() {
    let (world, ada, bo) = World::talking();
    approve(&world.here.chain, LAPTOP, PHONE);
    let phone = world.here.hand(PHONE);
    phone.open_chat();
    ada.open_chat();
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), ["hello", "hi"]);
    assert_eq!(phone.sends("from the phone"), None);
    world.carry_all();
    assert_eq!(bo.sends("got it"), None);
    world.carry_all();
    let all = ["hello", "hi", "from the phone", "got it"];
    for reader in [&phone, &ada, &bo] {
        assert_eq!(reader.reads(), all);
    }
}

#[test]
fn a_person_whose_key_left_with_a_device_is_waited_for_until_the_one_left_sets_another() {
    let (world, ada, bo) = World::talking();
    approve(&world.here.chain, LAPTOP, PHONE);
    let phone = world.here.hand(PHONE);
    phone.open_chat();
    ada.open_chat();
    assert!(phone.open_chat());
    remove(&world.here.chain, PHONE, LAPTOP);
    world.cards_cross();
    let without = "without the laptop";
    assert_eq!(bo.sends(without), Some(PeerKeys::Asked));
    world.carry_all();
    assert_eq!(bo.tries(), Some(PeerKeys::Asked), "none of hers to lend");

    assert!(phone.open_chat(), "the device left sets a new key");
    world.here.ends_the_next_block();
    world.carry_all();
    assert_eq!(bo.sends(without), None);
    world.carry_all();
    let all = ["hello", "hi", without];
    assert_eq!(phone.reads(), all);
    assert_eq!(bo.reads(), all);
}

#[test]
fn a_group_whose_news_the_other_network_refused_gives_way_to_a_new_one() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat() && bo.open_chat());
    world.here.opens_the_room(LAPTOP, &world.there);
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked));
    world.carry_all();
    world.there.refuses.set(true);
    assert_eq!(ada.sends("refused there"), None);
    world.carry_all();
    world.there.refuses.set(false);
    assert_eq!(ada.sends("in a new group"), None);
    world.carry_all();
    assert_eq!(bo.reads(), ["in a new group"]);
    assert_eq!(bo.sends("got it"), None);
    world.carry_all();
    let all = ["refused there", "in a new group", "got it"];
    assert_eq!(ada.reads(), all);
}

#[test]
fn a_message_waits_for_a_network_that_cannot_seal_yet_and_goes_once_it_can() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat() && bo.open_chat());
    world.here.opens_the_room(LAPTOP, &world.there);
    let (_, before) = Wire::VERSIONS.split_last().unwrap();
    world.here.hears(Some((before, role::READS_CHANGES)));
    world.there.refuses.set(true);
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked), "it is asked");
    world.carry_all();
    assert_eq!(ada.tries(), Some(PeerKeys::Untaken));
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Untaken));
    assert_eq!(world.here.owes().len(), 0, "asked once");

    world.there.refuses.set(false);
    world
        .here
        .hears(Some((Wire::VERSIONS, role::READS_CHANGES)));
    assert_eq!(ada.tries(), Some(PeerKeys::Asked), "asked again by itself");
    world.carry_all();
    assert_eq!(ada.sends("hello"), None);
    world.carry_all();
    assert_eq!(bo.reads(), ["hello"]);
}

#[test]
fn an_ask_refused_by_a_network_that_takes_them_is_made_again_only_as_its_writer_sends_again() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat() && bo.open_chat());
    world.here.opens_the_room(LAPTOP, &world.there);
    world.there.refuses.set(true);
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked));
    world.carry_all();
    let refused = PeerKeys::Refused("refused there".into());
    assert_eq!(ada.tries(), Some(refused));
    assert_eq!(world.here.owes().len(), 0);

    world.there.refuses.set(false);
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked));
    world.carry_all();
    assert_eq!(ada.sends("hello"), None);
    world.carry_all();
    assert_eq!(bo.reads(), ["hello"]);
}

#[test]
fn no_key_goes_to_a_network_that_would_never_hear_of_a_removed_device() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat() && bo.open_chat());
    world.here.opens_the_room(LAPTOP, &world.there);
    world.here.hears(Some((Wire::VERSIONS, role::READS_CARDS)));
    assert_eq!(ada.sends("hello"), Some(PeerKeys::Asked));
    assert_eq!(world.here.owes().len(), 0, "nothing left here");
    assert_eq!(ada.tries(), Some(PeerKeys::Untaken));

    world
        .here
        .hears(Some((Wire::VERSIONS, role::READS_CHANGES)));
    world.there.hears(Some((Wire::VERSIONS, role::READS_CARDS)));
    assert_eq!(ada.tries(), Some(PeerKeys::Asked));
    world.carry_all();
    let refused = ada.tries();
    assert!(matches!(refused, Some(PeerKeys::Refused(_))), "{refused:?}");
}

#[test]
fn nothing_is_said_in_the_clear_between_two_people() {
    let (world, _ada, _bo) = World::talking();
    let plain = conversations::Op::PostText {
        at: Address::of(chat::room(ROOM)),
        message_id: "plain".into(),
        text: "in the clear".into(),
    };
    let said = (world.here.chain).submit(signed(LAPTOP), conversations::PROGRAM, &plain);
    assert!(said.is_err());
}

#[test]
fn a_file_is_refused_where_the_message_crosses_and_the_words_alone_go() {
    let (world, ada, bo) = World::talking();
    let put = world.here.chain.put_blob("chunk", vec![7; 3]).unwrap();
    let BlobId::Sha256(chunk) = put else {
        panic!("{put:?} is named by sha256");
    };
    let file = SealedFile {
        key: [9; 32],
        chunks: vec![chunk],
        meta: Default::default(),
    };
    let refused = ada.say_with("look", vec![file.into()]).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(ada.sends("the words"), None);
    world.carry_all();
    assert_eq!(bo.reads(), ["hello", "hi", "the words"]);
}

#[test]
fn a_device_approved_after_its_key_was_lent_reads_and_answers_with_every_other_asleep() {
    let (world, ada, bo) = World::new();
    assert!(ada.open_chat() && bo.open_chat());
    world.there.opens_the_room(DESK, &world.here);
    assert_eq!(bo.sends("hello"), Some(PeerKeys::Asked));
    world.carry_all();
    approve(&world.here.chain, LAPTOP, PHONE);
    let phone = world.here.hand(PHONE);
    phone.open_chat();
    ada.open_chat();
    assert!(phone.open_chat());

    assert_eq!(bo.sends("hello"), None, "to the key lent before the phone");
    world.carry_all();
    assert_eq!(phone.reads(), ["hello"]);
    assert_eq!(phone.sends("got it"), None);
    world.carry_all();
    for reader in [&phone, &bo, &ada] {
        assert_eq!(reader.reads(), ["hello", "got it"]);
    }
}

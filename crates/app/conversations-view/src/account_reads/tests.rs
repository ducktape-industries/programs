//! Two devices of one account over one chain: attribution and files as the chain runs them, and on
//! each device the app's half of `host.reads_*` played by a small centre that outlives its runs.
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use abi::open::Open;
use attribution::{Op, Query as Asked, Reply as Told, SealedRead};
use files::Files;
use identity_role::mock::{Roster, identity_role_for};
use identity_role::{Kind, Known, Profile, Reference, Reply};
use program::implements::Called;
use program::{Book, IdentityAnswers, Interface, MockChain, Origin, ProgramId};
use view::methods::{HostRandom, Query, ReadPlace, Submit, Submitted};
use view::testing::{FakeHost, StreamSender, TestNotifier};

pub(crate) const ADA: u64 = 1;
pub(crate) const LAPTOP: &[u8] = b"laptop";
pub(crate) const PHONE: &[u8] = b"phone";
const NOTICES: &str = attribution::PROGRAM;

pub(crate) fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

struct People {
    departed: Rc<Cell<u64>>,
}

impl IdentityAnswers for People {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let ada = Profile {
            number: ADA,
            name: "ada".into(),
            kind: Kind::User,
        };
        match abi::decode(request) {
            Ok(identity_role::Query::Who { are }) if are == [Reference::Account(ADA)] => {
                let known = Known {
                    departures: self.departed.get(),
                    ..Known::from(ada)
                };
                Ok(abi::encode(&Reply::Known(vec![Some(Open::of(&known))])))
            }
            Ok(identity_role::Query::Generation { .. }) => Ok(abi::encode(&Reply::Generation(1))),
            _ => {
                let roster = Roster {
                    keys: book.keys.clone(),
                    ..Roster::from(vec![ada])
                };
                identity_role_for(&roster, crosspond, request)
            }
        }
    }
}

fn genesis() -> programs::Genesis {
    let homes = files_contract::paths::Root {
        name: "home".into(),
        depth: 1,
        owner: Some(files_contract::paths::Owner::EachAccount),
    };
    programs::Genesis {
        programs: vec![programs::Entry {
            program: files::PROGRAM.into(),
            code: files_contract::BlobId::Sha256([0; 32]),
            params: abi::encode(&vec![homes]),
        }],
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: program::Roles::default(),
        founder: None,
        params: Vec::new(),
    }
}

#[derive(Clone)]
pub(crate) struct World {
    pub(crate) chain: Rc<MockChain>,
    departed: Rc<Cell<u64>>,
}

impl World {
    pub(crate) fn new() -> Self {
        let mut chain = MockChain::default();
        let files = chain.seat::<Files>(files::PROGRAM);
        files.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<attribution::Attribution>(NOTICES);
        chain.seat::<conversations::Conversations>(conversations::PROGRAM);
        chain.seat::<access::Access>(access::PROGRAM);
        chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        chain.seat::<programs::Programs>(programs::PROGRAM);
        let seated = [
            files::PROGRAM,
            NOTICES,
            conversations::PROGRAM,
            access::PROGRAM,
            ownership::PROGRAM,
            programs::PROGRAM,
        ];
        for (program, number) in seated.into_iter().zip(900..) {
            chain.register(program, number);
        }
        chain.init(programs::PROGRAM, &genesis()).expect("a roster");
        chain.hold(LAPTOP, ADA);
        chain.hold(PHONE, ADA);
        let departed = Rc::new(Cell::new(0));
        chain.answer_identity_with(Rc::new(People {
            departed: departed.clone(),
        }));
        Self {
            chain: Rc::new(chain),
            departed,
        }
    }

    fn answers<P: Interface>(&self, host: &FakeHost, key: &'static [u8]) {
        let chain = self.chain.clone();
        host.handle::<Query<P>>(move |asked| chain.query_as(signed(key), P::NAME, &asked));
    }

    pub(crate) fn node(&self, host: &FakeHost, key: &'static [u8]) {
        self.answers::<Files>(host, key);
        let chain = self.chain.clone();
        host.handle::<Query<notifications_trait::Asked>>(move |asked| {
            let asked = Called::sealed(notifications_trait::NAME, &asked);
            let answer = chain.query_bytes_as(signed(key), NOTICES, &asked)?;
            Ok(abi::decode(&answer).expect("a reply of the trait"))
        });
        let world = self.clone();
        host.handle::<Query<identity_role::Contract>>(move |asked| {
            let people = People {
                departed: world.departed.clone(),
            };
            let book = world.chain.book();
            let answer = people.answer(&book, None, &abi::encode(&asked))?;
            Ok(abi::decode(&answer).expect("a reply of identity's role"))
        });
        let chain = self.chain.clone();
        host.handle::<Submit<Files>>(move |op| {
            let output = chain.submit(signed(key), files::PROGRAM, &op)?;
            Ok(Submitted::Applied {
                frame: [0; 32],
                until: 0,
                output,
            })
        });
        let mut drawn = key[0];
        host.handle::<HostRandom>(move |length| {
            drawn = drawn.wrapping_add(1);
            Ok(vec![drawn; length as usize])
        });
    }

    fn closes_the_folder_as_no_device_has_its_key(&self) {
        let asked = files::Query::ProgramPersonalOf {
            account: ADA,
            program: PROGRAM.into(),
        };
        let folder = match self.chain.query_as(signed(LAPTOP), files::PROGRAM, &asked) {
            Ok(files::Reply::PersonalFolder(Some(folder))) => folder,
            other => panic!("the folder: {other:?}"),
        };
        let close = files::Op::CloseSealed {
            path: folder.folder,
            key: folder.personal.verifier,
        };
        (self.chain)
            .submit(signed(LAPTOP), files::PROGRAM, &close)
            .expect("its account closes it");
    }

    fn record(&self) -> Vec<SealedRead> {
        let asked = Asked::Reads {
            account: ADA,
            after: 0,
            page: PageRequest::default(),
        };
        match self.chain.query_as(signed(LAPTOP), NOTICES, &asked) {
            Ok(Told::Reads(page)) => page.items.into_iter().map(|kept| kept.read).collect(),
            other => panic!("the record: {other:?}"),
        }
    }

    fn two_devices_with_the_folders_key(&self) -> [App; 2] {
        let [mut laptop, mut phone] = [LAPTOP, PHONE].map(|key| App::new(self, key));
        laptop.shows_a_room();
        phone.shows_a_room();
        laptop.shows_a_room();
        [laptop, phone]
    }
}

/// The view of this program a device opens: what it does for the folder's key.
struct OpenView;

impl Notifier for OpenView {
    const NAME: &'static str = "Open view";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Store,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |_, session, cx| {
            let seat = Seat::of(&session.expect("a session")).expect("a seat");
            let host = cx.host();
            let holding = async move {
                let device = Device::of(&host, seat).await?;
                custody::hold(&host, &device, PROGRAM, None).await
            };
            cx.land(holding, |_, held, _| {
                held.expect("custody goes on");
            })
            .detach();
        })
        .detach();
        Self
    }
}

/// What the app's notice centre keeps of one network, each thing read with whether the record holds it.
#[derive(Default)]
struct Centre {
    taken: u64,
    kept: BTreeMap<Vec<u8>, (ReadMark, bool)>,
    moved: bool,
}

impl Centre {
    fn of(marks: &[ReadMark]) -> Self {
        let mut centre = Self::default();
        marks.iter().for_each(|mark| centre.read(mark.clone()));
        centre
    }

    fn read(&mut self, mark: ReadMark) {
        let ours = self.kept.get(&name_every_device_gives(&mark)).cloned();
        let moved = ours.is_none_or(|(ours, _)| furthest(&ours, &mark) != ours);
        if moved {
            self.join(mark, false);
        }
    }

    fn join(&mut self, mark: ReadMark, in_the_record: bool) {
        let place = name_every_device_gives(&mark);
        let joined = match self.kept.get(&place) {
            Some((ours, _)) => furthest(ours, &mark),
            None => mark.clone(),
        };
        let held = in_the_record && joined == mark;
        self.kept.insert(place, (joined, held));
        self.moved = true;
    }

    fn take(&mut self, taken: ReadsTaken) {
        let marks = taken.marks.into_iter();
        marks.for_each(|mark| self.join(mark, true));
        self.taken = taken.through;
        self.moved = true;
    }

    fn owes(&self, mark: &ReadMark) -> bool {
        self.kept.get(&name_every_device_gives(mark)) == Some(&(mark.clone(), false))
    }

    fn owed(&self) -> ReadsOwed {
        let owed = self.kept.values().filter(|(_, held)| !held);
        ReadsOwed {
            taken: self.taken,
            marks: owed.map(|(mark, _)| mark.clone()).collect(),
        }
    }

    fn marks(&self) -> Vec<ReadMark> {
        self.kept.values().map(|(mark, _)| mark.clone()).collect()
    }
}

fn furthest(one: &ReadMark, other: &ReadMark) -> ReadMark {
    match (one.clone(), other.clone()) {
        (ReadMark::Conversation(one), ReadMark::Conversation(other)) => {
            let mut threads: BTreeMap<u64, u64> = one.threads.into_iter().collect();
            for (root, to) in other.threads {
                let ours = threads.entry(root).or_default();
                *ours = to.max(*ours);
            }
            ReadMark::Conversation(ReadPlace {
                conversation: one.conversation,
                read_to: one.read_to.max(other.read_to),
                threads: threads.into_iter().collect(),
                since: one.since.max(other.since),
                ..ReadPlace::default()
            })
        }
        (
            ReadMark::Item {
                program,
                item,
                seen,
                closed,
            },
            ReadMark::Item {
                seen: other_seen,
                closed: other_closed,
                ..
            },
        ) => ReadMark::Item {
            program,
            item,
            seen: seen.max(other_seen),
            closed: closed.max(other_closed),
        },
        (ReadMark::Notice { program, tag, seen }, ReadMark::Notice { seen: other, .. }) => {
            ReadMark::Notice {
                program,
                tag,
                seen: seen.max(other),
            }
        }
        (ReadMark::Everything { through }, ReadMark::Everything { through: other }) => {
            ReadMark::Everything {
                through: through.max(other),
            }
        }
        (one, other) => panic!("two marks of one place: {one:?}, {other:?}"),
    }
}

struct App {
    centre: Rc<RefCell<Centre>>,
    session: Session,
    view: TestNotifier<OpenView>,
    seen: StreamSender<HostSession>,
    reads: TestNotifier<AccountReads>,
    connected: StreamSender<HostSession>,
    owed: StreamSender<WatchReadsOwed>,
}

impl App {
    fn new(world: &World, key: &'static [u8]) -> Self {
        let centre: Rc<RefCell<Centre>> = Rc::default();
        let (view, reads) = (TestNotifier::new(), TestNotifier::new());
        let host = reads.host();
        host.share_store(&view.host());
        world.node(&view.host(), key);
        world.node(&host, key);
        let taking = centre.clone();
        host.handle::<TakeReads>(move |taken| {
            taking.borrow_mut().take(taken);
            Ok(())
        });
        let (telling, chain) = (centre.clone(), world.chain.clone());
        host.handle::<TellReads>(move |marks| {
            let mut centre = telling.borrow_mut();
            let (reads, told): (Vec<SealedRead>, Vec<ReadMark>) = (marks.into_iter())
                .filter(|sealed| centre.owes(&sealed.mark))
                .map(
                    |SealedMark {
                         mark,
                         place,
                         sealed,
                     }| (SealedRead { place, sealed }, mark),
                )
                .unzip();
            if told.is_empty() {
                return Ok(false);
            }
            let after = centre.taken;
            chain.submit(signed(key), NOTICES, &Op::Read { after, reads })?;
            told.into_iter().for_each(|mark| centre.join(mark, true));
            Ok(true)
        });
        Self {
            centre,
            session: Session {
                signer: abi::hex(key),
                account: Some(ADA),
                connected: true,
                chain_id: "testnet#0a1b2c3d".into(),
                ..Session::default()
            },
            seen: view.host().stream(),
            connected: host.stream(),
            owed: host.stream(),
            view,
            reads,
        }
    }

    fn shows_a_room(&mut self) {
        self.view.start();
        self.seen.send(self.session.clone());
        self.view.run_until_parked();
    }

    fn opens(&mut self) {
        self.reads.start();
        self.connects();
    }

    fn connects(&mut self) {
        self.connected.send(self.session.clone());
        self.reads.run_until_parked();
        self.tells_what_it_read_before_the_node_says_more();
        self.hears();
    }

    fn closes(&mut self) {
        self.reads.stop();
    }

    fn reads_on(&self, marks: &[ReadMark]) {
        let mut centre = self.centre.borrow_mut();
        marks.iter().for_each(|mark| centre.read(mark.clone()));
    }

    fn tells_what_it_read_before_the_node_says_more(&mut self) {
        let owed = {
            let mut centre = self.centre.borrow_mut();
            centre.moved = false;
            centre.owed()
        };
        self.owed.send(owed);
        self.reads.run_until_parked();
    }

    fn hears(&mut self) {
        loop {
            self.reads.host().landed();
            self.reads.run_until_parked();
            if !self.centre.borrow().moved {
                return;
            }
            self.tells_what_it_read_before_the_node_says_more();
        }
    }

    fn read(&self) -> Vec<ReadMark> {
        self.centre.borrow().marks()
    }

    fn owes_nothing(&self) -> bool {
        self.centre.borrow().owed().marks.is_empty()
    }
}

fn room(room: &str, read_to: u64) -> ReadMark {
    ReadMark::Conversation(ReadPlace {
        conversation: format!("chat/room/{room}"),
        read_to,
        threads: vec![(9, read_to + 1)],
        ..ReadPlace::default()
    })
}

fn in_order(marks: &[ReadMark]) -> Vec<ReadMark> {
    Centre::of(marks).marks()
}

#[test]
fn what_one_device_read_is_read_on_the_other_as_it_opens_and_said_to_no_one_else() {
    let world = World::new();
    let [mut laptop, mut phone] = world.two_devices_with_the_folders_key();
    laptop.opens();
    let read = [
        room("engineering", 12),
        ReadMark::Item {
            program: "forge".into(),
            item: "app/change/7".into(),
            seen: 40,
            closed: 0,
        },
        ReadMark::Notice {
            program: "release".into(),
            tag: "arrival/12".into(),
            seen: 41,
        },
        ReadMark::Everything { through: 41 },
    ];
    laptop.reads_on(&read);
    laptop.hears();
    assert!(laptop.owes_nothing());
    assert!(phone.read().is_empty());

    phone.opens();
    assert_eq!(phone.read(), in_order(&read));
    assert!(phone.owes_nothing(), "what it took in is not told again");

    let kept = world.record();
    assert_eq!(kept.len(), read.len());
    for said in ["engineering", "app/change/7", "arrival/12"] {
        let says = |bytes: &[u8]| {
            bytes
                .windows(said.len())
                .any(|part| part == said.as_bytes())
        };
        let in_the_open = |row: &SealedRead| says(&row.sealed) || says(&row.place);
        assert!(!kept.iter().any(in_the_open), "{said} stands in the open");
    }

    laptop.reads_on(&[room("engineering", 13)]);
    laptop.hears();
    phone.hears();
    assert_eq!(phone.read(), laptop.read(), "an open device hears it land");
    assert_eq!(world.record().len(), read.len(), "a place is one row");
}

#[test]
fn devices_that_read_apart_come_to_the_furthest_of_each() {
    let world = World::new();
    let [mut laptop, mut phone] = world.two_devices_with_the_folders_key();
    phone.opens();
    phone.closes();
    phone.reads_on(&[room("general", 5), room("engineering", 20)]);
    laptop.opens();
    laptop.reads_on(&[room("engineering", 30)]);
    laptop.hears();

    phone.opens();
    laptop.hears();
    let both = in_order(&[room("general", 5), room("engineering", 30)]);
    assert_eq!(phone.read(), both);
    assert_eq!(laptop.read(), both);
    assert!(phone.owes_nothing());
}

#[test]
fn a_device_that_told_before_it_heard_takes_the_newer_read_in_and_undoes_nothing() {
    let world = World::new();
    let [mut laptop, mut phone] = world.two_devices_with_the_folders_key();
    laptop.opens();
    phone.opens();
    laptop.reads_on(&[room("engineering", 30)]);
    laptop.hears();
    let kept = world.record();

    phone.reads_on(&[room("engineering", 20)]);
    phone.tells_what_it_read_before_the_node_says_more();
    assert_eq!(world.record(), kept);
    assert!(!phone.owes_nothing());
    phone.hears();
    assert_eq!(phone.read(), in_order(&[room("engineering", 30)]));
    assert_eq!(world.record(), kept);
}

#[test]
fn a_device_without_the_key_keeps_what_it_read_and_tells_it_once_the_key_comes() {
    let world = World::new();
    let [mut laptop, mut phone] = [LAPTOP, PHONE].map(|key| App::new(&world, key));
    laptop.shows_a_room();
    phone.opens();
    phone.reads_on(&[room("general", 5)]);
    phone.hears();
    assert!(world.record().is_empty());

    phone.shows_a_room();
    laptop.shows_a_room();
    phone.hears();
    laptop.opens();
    assert_eq!(laptop.read(), in_order(&[room("general", 5)]));
}

#[test]
fn nothing_is_sealed_under_a_key_a_device_that_left_still_holds() {
    let world = World::new();
    let [mut laptop, mut phone] = world.two_devices_with_the_folders_key();
    laptop.opens();
    laptop.reads_on(&[room("general", 5)]);
    laptop.hears();
    let before = world.record();
    world.departed.set(1);
    laptop.reads_on(&[room("general", 8)]);
    laptop.hears();
    assert_eq!(world.record(), before);

    laptop.shows_a_room();
    laptop.hears();
    let after = world.record();
    assert_eq!(after.len(), 2, "the key is replaced, and the place's name");
    assert_eq!(after[0], before[0]);
    phone.shows_a_room();
    laptop.shows_a_room();
    phone.opens();
    assert_eq!(phone.read(), in_order(&[room("general", 8)]));
}

#[test]
fn a_row_of_a_folder_that_was_started_again_holds_nothing_up() {
    let world = World::new();
    let [mut laptop, mut phone] = world.two_devices_with_the_folders_key();
    world.departed.set(1);
    laptop.shows_a_room();
    laptop.opens();
    laptop.reads_on(&[room("general", 5)]);
    laptop.hears();
    assert_eq!(world.record().len(), 1);

    world.closes_the_folder_as_no_device_has_its_key();
    phone.shows_a_room();
    phone.opens();
    let opened = phone.read();
    assert!(
        opened.is_empty(),
        "no device opens what the lost key sealed"
    );
    phone.reads_on(&[room("engineering", 12)]);
    phone.hears();
    assert!(phone.owes_nothing());
    assert_eq!(world.record().len(), 2);
}

#[test]
fn a_notifier_whose_place_another_took_rests_until_the_session_moves() {
    let world = World::new();
    let [mut laptop, _phone] = world.two_devices_with_the_folders_key();
    laptop.opens();
    laptop.reads_on(&[room("general", 5)]);
    let taken = "another program's notifier carries them now";
    laptop.owed.end_refused(refusal::UNKNOWN_REQUEST, taken);
    laptop.reads.run_until_parked();
    laptop.reads.host().landed();
    laptop.reads.run_until_parked();
    assert!(!laptop.owed.subscribed());
    assert!(world.record().is_empty());

    laptop.connects();
    assert_eq!(world.record().len(), 1);
    assert!(laptop.owes_nothing());
}

#[test]
fn a_row_no_device_of_theirs_sealed_is_passed_over() {
    let world = World::new();
    let [mut laptop, mut phone] = world.two_devices_with_the_folders_key();
    let reads = vec![SealedRead {
        place: [9; 32],
        sealed: b"nothing they wrote".to_vec(),
    }];
    let foreign = Op::Read { after: 0, reads };
    (world.chain)
        .submit(signed(LAPTOP), NOTICES, &foreign)
        .unwrap();
    laptop.opens();
    laptop.reads_on(&[room("general", 5)]);
    laptop.hears();
    phone.opens();
    assert_eq!(phone.read(), in_order(&[room("general", 5)]));
}

#[derive(serde::Serialize)]
struct PlaceWithOneFieldMore {
    conversation: String,
    read_to: u64,
    threads: Vec<(u64, u64)>,
    since: u64,
    unseen: Unseen,
    until: u64,
}

#[derive(serde::Serialize)]
enum MarkOfALaterBuild {
    Conversation(PlaceWithOneFieldMore),
}

#[test]
fn a_mark_a_later_build_sealed_with_a_field_more_reads_as_the_place_it_names() {
    let later = MarkOfALaterBuild::Conversation(PlaceWithOneFieldMore {
        conversation: "chat/room/general".into(),
        read_to: 5,
        threads: vec![(2, 4)],
        since: 1,
        unseen: Unseen::through(1),
        until: 9,
    });
    let place = ReadPlace {
        conversation: "chat/room/general".into(),
        read_to: 5,
        threads: vec![(2, 4)],
        since: 1,
        unseen: Unseen::through(1),
    };
    assert_eq!(
        wire::decode(&wire::encode(&later)),
        Ok(ReadMark::Conversation(place))
    );
}

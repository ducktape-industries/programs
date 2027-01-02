//! Email over the fake node, the real programs and a device's app: an address is added, encryption's code beside
//! Email makes its key, and a mail that comes to it is read and answered. The test is the carrier: it seals what
//! comes, opens what goes, and says what became of it.
mod apps;
mod devices;
mod older;
mod shown;

use crate::Email;
use crate::notifier::OlderKeys;
use crate::route::Route;
use crate::words;
use abi::open::Open;
use email_contract::{
    App, BODY, Blank, Carrier, Contract, File, Goes, LARGEST, Letter, Mail, MailId, Mailbox, Op,
    Outcome, PROGRAM, PageRequest, Place, Query, Reply, Said, Sender, Signed, Standing, Statement,
    Taking, Thread, Way, What, Wording, file_fits, letter_weighs,
};
use encryption_client::testing::{Device, Own, a_moved_key_is_heard_of, founds, owns};
use mail::page::Piece;
use mail::sealing::{KEY, Kept, RANDOM, To, public_of};
use rig::{KeptMember, Network};
use sha2::Digest;
use view::design;
use view::methods::{
    BlobSection, ChainHeads, ClipboardFiles, ClipboardWrite, FilePick, FileRead, FileRelease,
    FileSaveBytes, Head, HostBefore, HostNavigate, HostRandom, HostRoute, HostSession, HostVisible,
    HostWidget, Interface, KeyState, LinkVisit, Navigation, Pasted, Picked, Sectioned, Session,
    StoreChanges, StoreSet, Submit, Submitted, WaitDevice, WatchKey,
};
use view::prelude::Error;
use view::prelude::Query as Asks;
use view::testing::laid::laid_within;
use view::testing::{FakeHost, StreamSender, TestAppContext, TestNotifier, sweep};
use view::wire::WidgetCommand;
use view::wire::manifest::MANIFEST_SECTION;
use view::{Notifier, prelude};

const ADDRESS: &str = "support@example.org";
/// An ending, and two addresses that have it.
const ENDING: &str = "+orders@example.org";
const MINAS: &str = "mina+orders@example.org";
const JUNS: &str = "jun+orders@example.org";
const CARRIER: [u8; KEY] = [9; KEY];
/// An app that asks to mail whoever booked with it.
const BOOKINGS: &str = "example/bookings";
const MAIL: &str = "From: Mina Park <mina@example.com>\r\n\
    To: support@example.org\r\n\
    Subject: Invoice for December\r\n\
    Message-ID: <a1@example.com>\r\n\
    Date: Sun, 27 Dec 2026 09:00:00 +0000\r\n\
    \r\n\
    Hello,\r\n\
    Where do I find my invoice?\r\n";

/// A picture as far as its header says it, 200 by 200.
pub(crate) fn chart() -> File {
    File {
        name: "chart.gif".to_owned(),
        content_type: "image/gif".to_owned(),
        bytes: b"GIF89a\xc8\0\xc8\0".to_vec(),
    }
}

pub(crate) fn pdf() -> File {
    File {
        name: "invoice.pdf".to_owned(),
        content_type: "application/pdf".to_owned(),
        bytes: vec![5; 3],
    }
}

fn network() -> Network {
    let net = Network::new();
    founds::<scheduler::Scheduler, subscriptions::Subscriptions, encryption::Encryption>(&net);
    owns(&net, Own::Makes(net.me()));
    net.seat::<ownership::Ownership>(ownership::PROGRAM);
    net.seat::<halo::Halo>(halo::PROGRAM);
    net.seat_awaiting::<egress::Egress>(egress::PROGRAM);
    net.seat_awaiting::<apps::Bookings>(BOOKINGS);
    let conversations = net.seat::<conversations::Conversations>(conversations::PROGRAM);
    let email = net.seat_awaiting::<email::Email>(PROGRAM);
    net.give_role(email_trait::NAME, PROGRAM);
    for program in [conversations, email] {
        program.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    }
    net.init(PROGRAM, &()).unwrap();
    owned_by_me(&net);
    let carrier = Carrier {
        domain: "example.org".to_owned(),
        service: "example-mail".to_owned(),
        signs: [1; 32],
        opens: public_of(CARRIER),
    };
    net.submit(net.me(), PROGRAM, &Op::Connect { carrier })
        .unwrap();
    net
}

fn owned_by_me(net: &Network) {
    let me = net.me();
    net.claims_the_validator(me).unwrap();
    let owners = ownership::Op::CreateGroup {
        name: "Owners".to_owned(),
        manager: ownership::Party::Account(me),
        members: vec![me],
    };
    let made = net.submit(me, ownership::PROGRAM, &owners).unwrap();
    let group = abi::decode(&made).unwrap();
    let named = valset_contract::Op::Vote(valset_contract::Motion::Role {
        role: abi::role::OWNERSHIP.to_owned(),
        op: abi::encode(&ownership::Op::NameOwners { group }),
    });
    net.submit(me, valset_contract::PROGRAM, &named).unwrap();
}

fn session_of(net: &Network) -> Session {
    Session {
        chain_id: net.chain_id(),
        ..net.session()
    }
}

/// What the app runs on the device that keeps `member`, whatever is open: encryption's code, and Email's
/// notifier.
struct Unseen {
    keys: Device,
    older: TestNotifier<OlderKeys>,
}

impl Unseen {
    fn on(net: &Network, member: &KeptMember, kept: Option<&FakeHost>) -> Unseen {
        let mut unseen = Unseen {
            keys: Device::of(net, net.me()),
            older: TestNotifier::new(),
        };
        unseen.keys.answers(&unseen.older.host(), PROGRAM);
        starts(&mut unseen.older, net, member, kept);
        unseen
    }

    fn run_until_parked(&mut self) {
        self.keys.pays();
        self.older.host().answer_held::<WaitDevice>();
        self.older.run_until_parked();
    }
}

fn starts<N: Notifier>(
    notifier: &mut TestNotifier<N>,
    net: &Network,
    member: &KeptMember,
    kept: Option<&FakeHost>,
) {
    let host = notifier.host();
    net.back(&host);
    member.answers(&host);
    if let Some(kept) = kept {
        host.share_store(kept);
    }
    notifier.start();
    host.stream::<HostSession>().send(session_of(net));
    notifier.run_until_parked();
}

struct Desk {
    net: Network,
    /// The network's id as the app says it.
    chain: String,
    unseen: Unseen,
    cx: TestAppContext,
    route: StreamSender<HostRoute>,
}

impl Desk {
    fn open() -> Desk {
        let mut desk = Desk::comes_up();
        desk.goes("");
        desk
    }

    /// One nobody sent anywhere yet: Email stands where it opens.
    fn comes_up() -> Desk {
        let net = network();
        let member = net.a_member();
        Desk::on(net, member)
    }

    /// The app of the device that keeps `member`, for whoever the network's app signs as.
    fn on(net: Network, member: KeptMember) -> Desk {
        let mut desk = Desk::unopened(net, member, None);
        desk.opens_email();
        desk
    }

    fn unopened(net: Network, member: KeptMember, kept: Option<&FakeHost>) -> Desk {
        let cx = TestAppContext::new();
        let host = cx.host();
        if let Some(kept) = kept {
            host.share_store(kept);
        }
        net.back(&host);
        member.answers(&host);
        let mut drawn = 0u64;
        host.handle::<HostRandom>(move |length| {
            drawn += 1;
            let bytes = drawn.to_le_bytes().into_iter().cycle();
            Ok(bytes.take(length as usize).collect())
        });
        host.handle::<BlobSection>(|asked| {
            let is_the_manifest = asked.name == MANIFEST_SECTION;
            let manifest = || view::testing::manifest_naming("Bookings", &[]);
            Ok(Some(Sectioned {
                section: is_the_manifest.then(manifest),
            }))
        });
        let route = host.stream::<HostRoute>();
        let unseen = Unseen::on(&net, &member, kept);
        unseen.keys.answers(&host, PROGRAM);
        Desk {
            unseen,
            chain: net.chain_id(),
            net,
            cx,
            route,
        }
    }

    fn settles(&mut self) {
        for _ in 0..20 {
            let height = self.net.height();
            self.unseen.run_until_parked();
            self.cx.host().answer_held::<WaitDevice>();
            self.cx.run_until_parked();
            if self.net.height() == height {
                return;
            }
        }
        panic!("this device goes on sending ops for good");
    }

    fn waits_for<P: Interface + 'static>(&self) {
        let host = self.cx.host();
        host.handle_or_hold::<Asks<P>>(|_| None);
    }

    fn answers<P: Interface + 'static>(&mut self) {
        let (host, net) = (self.cx.host(), self.net.clone());
        host.handle::<Asks<P>>(move |query| net.query(P::NAME, &query));
        host.answer_held::<Asks<P>>();
        self.cx.run_until_parked();
    }

    /// Whether anything here is said to be closed to this device.
    fn says_it_cant_open(&self) -> bool {
        let is_closed = |text: &String| text.contains("can't open") | text.contains("Sealed");
        self.cx.texts().iter().any(is_closed)
    }

    /// Email opened from nothing, on what this device and the network keep.
    fn opens_email(&mut self) {
        self.comes_up_by(|cx| drop(cx.open::<Email>()));
    }

    /// Email's code changed for a newer one's while it is open.
    fn is_redeployed(&mut self) {
        let kept = self.cx.snapshot().unwrap();
        self.comes_up_by(|cx| drop(cx.restore::<Email>(&kept).unwrap()));
    }

    fn comes_up_by(&mut self, opens: impl FnOnce(&mut TestAppContext)) {
        let host = self.cx.host();
        let session = host.stream::<HostSession>();
        let visible = host.stream::<HostVisible>();
        opens(&mut self.cx);
        self.settles();
        session.send(self.session());
        visible.send(true);
        self.settles();
    }

    /// One whose address was added and has its key.
    fn with_an_address() -> Desk {
        let mut desk = Desk::open();
        desk.clicks("email-add");
        desk.cx
            .simulate_input("email-new-address", "Support@Example.org");
        desk.clicks("email-add-it");
        desk
    }

    /// One with an address that is an ending, whose key this device made.
    fn with_an_ending() -> Desk {
        let mut desk = Desk::open();
        desk.opens(ENDING);
        desk
    }

    /// Another account owns the network in place of the reader.
    fn gives_the_network_to(&self, other: u64) {
        let (net, me) = (&self.net, self.net.me());
        let owners = net.query(ownership::PROGRAM, &ownership::Query::Owners);
        let Ok(ownership::Reply::Owners(Some(group))) = owners else {
            panic!("the network has owners")
        };
        let handed_on = ownership::Op::SetMembers {
            group,
            add: vec![other],
            remove: vec![me],
        };
        net.submit(me, ownership::PROGRAM, &handed_on).unwrap();
    }

    fn opens(&mut self, address: &str) {
        let (address, readers) = (address.to_owned(), vec![self.net.me()]);
        let op = Op::Open { address, readers };
        self.net.submit(self.net.me(), PROGRAM, &op).unwrap();
        self.settles();
    }

    /// One a mail came to, its thread open.
    fn with_a_mail_open() -> Desk {
        let mut desk = Desk::with_an_address();
        desk.comes(1, MAIL);
        desk.goes("1");
        desk.clicks("thread-1");
        desk
    }

    fn clicks(&mut self, on: &str) {
        self.cx.simulate_click(on);
        self.settles();
    }

    fn drops(&mut self, on: &str) {
        self.clicks(on);
        assert!(self.cx.find("email-menu").is_none());
        self.cx
            .simulate_bounds("email-menu-anchor", (200., 96.), (24., 24.));
        self.settles();
        self.cx
            .assert_anchored("email-menu", view::wire::Anchor::TopLeft, [200., 124.]);
    }

    fn goes_back(&mut self) {
        self.cx.simulate_back();
        self.cx.run_until_parked();
    }

    fn goes(&mut self, route: &str) {
        self.route.send(route.to_owned());
        self.settles();
    }

    /// The same person on another network, with the page they were on still up.
    fn moves_to(&mut self, chain: &str) {
        self.chain = chain.to_owned();
        let session = self.session();
        self.cx.host().stream::<HostSession>().send(session);
        self.cx.run_until_parked();
    }

    fn session(&self) -> Session {
        Session {
            chain_id: self.chain.clone(),
            ..self.net.session()
        }
    }

    /// The addresses of the pane, in the order they stand.
    fn inboxes(&self) -> Vec<String> {
        let texts = self.cx.texts().into_iter();
        texts
            .filter(|text| text.ends_with("@example.org"))
            .collect()
    }

    /// Takes one of `rows`, which stand under each other in that order, by the mouse to the top of
    /// another and lets it go there.
    fn drags<const N: usize>(&mut self, rows: [&str; N], (from, onto): (usize, usize)) {
        const TALL: f32 = 40.;
        let whole = (240., TALL * N as f32);
        let at = |row: usize| view::Point {
            x: view::px(100.),
            y: view::px(TALL * row as f32 + 4.),
        };
        let cx = &mut self.cx;
        for (place, row) in rows.iter().enumerate() {
            let top = TALL * place as f32;
            cx.simulate_bounds(&format!("bounds-{row}"), (0., top), (whole.0, TALL));
        }
        let press = view::MouseDownEvent {
            button: view::MouseButton::Left,
            position: at(from),
            modifiers: view::Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        cx.simulate_mouse_down(rows[from], press);
        let moved = view::MouseMoveEvent {
            position: at(onto),
            pressed_button: Some(view::MouseButton::Left),
            modifiers: view::Modifiers::default(),
        };
        cx.simulate_mouse_move(rows[onto], moved);
        cx.run_until_parked();
        for told in ["carried-over", "email-inboxes-scrolled-seen"] {
            cx.simulate_bounds(told, (0., 0.), whole);
        }
        cx.run_until_parked();
        let release = view::MouseUpEvent {
            button: view::MouseButton::Left,
            position: at(onto),
            modifiers: view::Modifiers::default(),
            click_count: 1,
        };
        cx.simulate_mouse_up(rows[onto], release);
        cx.run_until_parked();
    }

    fn block_at(&mut self, time: u64) {
        let head = Head {
            time,
            ..Head::default()
        };
        self.cx.host().stream::<ChainHeads>().send(head);
        self.cx.run_until_parked();
    }

    fn sees(&self, words: &str) {
        assert!(
            self.cx.has_text(words),
            "{words:?} in {:?}",
            self.cx.texts()
        );
    }

    fn ask(&self, query: Query) -> Reply {
        self.net.query(PROGRAM, &query).unwrap()
    }

    fn mailbox(&self) -> Mailbox {
        self.found(Query::Mailbox { mailbox: 1 })
    }

    fn apps(&self) -> Vec<Open<App>> {
        let page = PageRequest::first(10);
        match self.ask(Query::Apps { mailbox: 1, page }) {
            Reply::Apps(apps) => apps.items,
            other => panic!("{other:?}"),
        }
    }

    fn found(&self, mailbox: Query) -> Mailbox {
        found(&self.net, mailbox)
    }

    fn mail(&self, mail: MailId) -> Mail {
        match self.ask(Query::Mail { mail }) {
            Reply::Mail(Some(mail)) => mail.read().unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn thread(&self) -> Thread {
        let (thread, reader) = (1, self.net.me());
        match self.ask(Query::Thread { thread, reader }) {
            Reply::Thread(Some(thread)) => thread.read().unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn says(&mut self, said: Said) {
        says(&self.net, said);
        self.settles();
    }

    fn comes(&mut self, id: u8, raw: &str) {
        self.comes_to(ADDRESS, id, raw);
    }

    fn comes_to(&mut self, address: &str, id: u8, raw: &str) {
        comes_to(&self.net, address, id, raw);
        self.settles();
    }

    /// Files a person's hand holds, each read by its place among them.
    fn holds_files(&self, files: Vec<File>) -> Vec<Picked> {
        let picked = files.iter().zip(1..).map(|(file, number)| Picked {
            name: file.name.clone(),
            size: file.bytes.len() as u64,
            file: number,
        });
        let picked = picked.collect();
        let host = self.cx.host();
        host.handle::<FileRead>(move |asked| Ok(files[asked.file as usize - 1].bytes.clone()));
        picked
    }

    fn pastes(&mut self, field: &str, pasted: Pasted) {
        let host = self.cx.host();
        host.handle::<ClipboardFiles>(move |()| Ok(pasted.clone()));
        self.cx.simulate_field_key(field, "ctrl-v");
        self.cx.run_until_parked();
    }

    /// A letter as its carrier opens it.
    fn handed(&self, letter: MailId) -> Letter {
        let (network, mail) = (self.net.chain_id(), self.mail(letter));
        let Way::Out { to_carrier, .. } = &mail.way else {
            panic!("a letter goes out");
        };
        let from = self.found(Query::Mailbox {
            mailbox: mail.mailbox,
        });
        let kept = Kept {
            network: network.as_bytes(),
            program: PROGRAM,
            address: &from.address,
            mail: mail.sealed.id,
        };
        let content = kept.unwrap(CARRIER, What::ToCarrier, to_carrier).unwrap();
        let parts = mail.sealed.body.iter();
        let parts: Vec<Vec<u8>> = parts.map(|part| self.net.body_of(part).unwrap()).collect();
        abi::decode(&kept.body(&content, &parts).unwrap()).unwrap()
    }

    fn standing(&self, letter: MailId) -> (u32, Standing) {
        match self.mail(letter).way {
            Way::Out {
                attempt, standing, ..
            } => (attempt, standing),
            Way::In => panic!("a letter goes out"),
        }
    }
}

fn found(net: &Network, mailbox: Query) -> Mailbox {
    match net.query(PROGRAM, &mailbox).unwrap() {
        Reply::Mailbox(Some(mailbox)) => mailbox.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn says(net: &Network, said: Said) {
    let op = signed(net, said);
    let outside = net.person("Outside");
    net.submit(outside, PROGRAM, &op).unwrap();
}

/// What a carrier says at its door, as the op the door sends.
fn signed(net: &Network, said: Said) -> Op {
    let statement = abi::encode(&Statement {
        network: net.chain_id().into_bytes(),
        program: PROGRAM.to_owned(),
        said,
    });
    let signed = Signed {
        statement,
        signature: vec![1; 64],
    };
    Op::Said { signed }
}

fn comes_to(net: &Network, address: &str, id: u8, raw: &str) {
    comes_at(net, address, id, raw, Place::default());
}

fn comes_at(net: &Network, address: &str, id: u8, raw: &str, place: Place) {
    let address = address.to_owned();
    let taker = Query::Takes {
        address: address.clone(),
    };
    let (network, taker) = (net.chain_id(), found(net, taker));
    let to = match (&taker.under.0, &taker.key) {
        (Some(under), _) => To::Under {
            mailbox: taker.home(),
            under,
        },
        (None, Some(key)) => To::Mailbox {
            key: key.n,
            public: &key.public,
        },
        (None, None) => panic!("a device made the address's key"),
    };
    let kept = Kept {
        network: network.as_bytes(),
        program: PROGRAM,
        address: &address,
        mail: [id; 32],
    };
    let read = mail::reading::read(raw.as_bytes()).unwrap();
    let envelope = mail::reading::envelope(&read, Sender::Confirmed);
    let made = kept.mail(to, &envelope, raw.as_bytes().to_vec(), &[id; RANDOM]);
    let made = made.unwrap();
    for part in made.parts {
        net.put_blob(BODY, part).unwrap();
    }
    let came = Said::CameTo {
        address,
        sealed: made.sealed,
        place,
    };
    says(net, came);
}

#[test]
fn an_address_added_here_takes_mail_once_this_device_made_its_key() {
    let desk = Desk::with_an_address();
    let mailbox = desk.mailbox();
    assert_eq!(mailbox.address, ADDRESS);
    assert_eq!(mailbox.readers, [desk.net.me()]);
    assert_eq!(mailbox.taking, Taking::Mail);
    assert_eq!(mailbox.under.0.unwrap().version, 1);
    desk.sees(ADDRESS);
}

#[test]
fn an_owner_goes_through_the_inboxes_they_read_and_manages_every_address() {
    let mut desk = Desk::open();
    let (me, ida) = (desk.net.me(), desk.net.person("Ida"));
    let opened = [("ida", ida), ("support", me), ("billing", me)];
    for (name, reader) in opened {
        let (address, readers) = (format!("{name}@example.org"), vec![reader]);
        let op = Op::Open { address, readers };
        desk.net.submit(me, PROGRAM, &op).unwrap();
    }
    desk.cx.run_until_parked();
    desk.sees("All inboxes");
    assert!(desk.cx.find("email-tab-1").is_none(), "it is ida's to read");
    assert!(desk.cx.find("email-tab-2").is_some());
    desk.clicks("email-page-open");
    let mine = ["support", "billing"].map(|name| format!("{name}@example.org"));
    assert_eq!(desk.inboxes(), mine);
    desk.clicks("mailbox-3");
    assert!(desk.cx.find("email-inboxes-pane").is_none());
    desk.sees("billing@example.org");
    assert!(!desk.cx.has_text("support@example.org"));

    desk.clicks("email-page-open");
    desk.clicks("email-manage");
    desk.sees("ida@example.org");
    desk.clicks("address-1");
    desk.sees("Someone has to read this address, so the last one stays.");
    desk.goes_back();
    desk.goes_back();
    assert!(!desk.cx.has_text("ida@example.org"));
    assert!(
        desk.cx.find("email-inboxes-pane").is_some(),
        "it was opened before"
    );
    desk.goes_back();
    assert!(desk.cx.find("email-inboxes-pane").is_none());
    desk.sees("billing@example.org");
}

/// One whose owner reads these addresses on example.org, with the key of each.
fn desk_of(names: &[&str]) -> Desk {
    let mut desk = Desk::open();
    for name in names {
        desk.opens(&format!("{name}@example.org"));
    }
    desk.goes("");
    desk
}

#[test]
fn the_mail_of_every_address_is_one_list_and_each_says_whose_it_is() {
    let mut desk = desk_of(&["support", "billing"]);
    desk.comes(1, MAIL);
    desk.comes_to("billing@example.org", 2, &MAIL.replace("Invoice", "Refund"));
    desk.block_at(desk.mail(1).kept.time);
    for said in ["Invoice for December", "Refund for December"] {
        desk.sees(said);
    }
    for said in ["Today", "support", "billing"] {
        desk.sees(said);
    }
    let counted = |desk: &Desk| desk.cx.texts().iter().filter(|text| *text == "1").count();
    assert_eq!(counted(&desk), 2, "one new at each, said on its tab");
    desk.clicks("thread-2");
    desk.sees("Hello,\nWhere do I find my invoice?");
    desk.sees("Invoice for December");
    assert_eq!(counted(&desk), 1);
    desk.clicks("email-tab-1");
    desk.sees("Invoice for December");
    assert!(!desk.cx.has_text("Refund for December"));
    desk.cx.simulate_turn("email-tab-archive");
    desk.sees("Nothing in the archive");
    desk.cx.simulate_turn("email-tab-all");
    desk.sees("Refund for December");
}

#[test]
fn an_inbox_context_menu_stays_at_the_right_press_or_the_row_corner() {
    let mut desk = desk_of(&["support", "billing"]);
    desk.clicks("email-page-open");
    let cx = &mut desk.cx;
    cx.simulate_mouse_down(
        "mailbox-2",
        view::MouseDownEvent {
            button: view::MouseButton::Right,
            position: view::Point {
                x: view::px(80.),
                y: view::px(100.),
            },
            ..Default::default()
        },
    );
    cx.run_until_parked();
    cx.assert_anchored("email-menu", view::wire::Anchor::TopLeft, [80., 100.]);
    cx.simulate_click("email-menu/pin");
    cx.run_until_parked();
    cx.simulate_a11y_action("mailbox-2", view::accesskit::Action::ShowContextMenu, None);
    cx.run_until_parked();
    cx.simulate_bounds("email-menu-anchor", (8., 80.), (220., 32.));
    cx.run_until_parked();
    cx.assert_anchored("email-menu", view::wire::Anchor::TopLeft, [8., 112.]);
    assert!(cx.find("email-menu/unpin").is_some());
}

#[test]
fn an_inbox_stands_where_its_reader_puts_it_and_a_pinned_one_over_the_others() {
    let mut desk = desk_of(&["support", "billing", "press"]);
    desk.clicks("email-page-open");
    let on = |names: [&str; 3]| names.map(|name| format!("{name}@example.org"));
    assert_eq!(desk.inboxes(), on(["support", "billing", "press"]));
    desk.drops("mailbox-3-menu");
    desk.clicks("email-menu/up");
    assert_eq!(desk.inboxes(), on(["support", "press", "billing"]));
    desk.drops("mailbox-2-menu");
    desk.clicks("email-menu/pin");
    desk.sees("Pinned");
    assert_eq!(desk.inboxes(), on(["billing", "support", "press"]));
    desk.cx.simulate_focus("email-inboxes-rows");
    for key in ["end", "alt-up", "enter"] {
        desk.cx.simulate_key_down("email-inboxes-rows", key);
        desk.cx.run_until_parked();
    }
    assert_eq!(desk.inboxes(), on(["billing", "press", "support"]));
    desk.drops("mailbox-2-menu");
    desk.clicks("email-menu/unpin");
    assert!(!desk.cx.has_text("Pinned"));
    assert_eq!(desk.inboxes(), on(["billing", "press", "support"]));
    desk.cx.simulate_input("email-find-address", "PRE");
    desk.cx.run_until_parked();
    assert_eq!(desk.inboxes(), ["press@example.org"]);
}

#[test]
fn inboxes_stand_as_their_reader_put_them_on_another_device() {
    use files_sealed::settings::{self, Declared, Kind, Values, Write};
    let mut desk = desk_of(&["support", "billing", "press"]);
    let fields = ["pinned", "order"].map(|key| settings::field(key, Kind::TextList));
    let declared = Declared::new(fields.to_vec()).unwrap();
    let mut values = Values::default();
    let kept = [
        ("pinned", vec!["press@example.org"]),
        ("order", vec!["billing@example.org", "support@example.org"]),
    ];
    let edits = kept.map(|(key, stand)| {
        let stand: Vec<String> = stand.into_iter().map(str::to_owned).collect();
        (key.to_owned(), Some(settings::encode(&stand)))
    });
    values.keep(&declared, Write::Edit, edits).unwrap();
    desk.cx.host().keep("files-settings/values", &values);
    desk.opens_email();
    desk.goes("");
    assert!(desk.cx.find("email-tab-3").is_some());
    assert!(
        desk.cx.find("email-tab-1").is_none(),
        "only the pinned stand over the list"
    );
    desk.clicks("email-page-open");
    let stand = ["press", "billing", "support"].map(|name| format!("{name}@example.org"));
    assert_eq!(desk.inboxes(), stand);
}

#[test]
fn inboxes_stand_and_move_on_once_email_is_redeployed_while_it_is_open() {
    let mut desk = desk_of(&["support", "billing", "press"]);
    let on = |names: [&str; 3]| names.map(|name| format!("{name}@example.org"));
    desk.clicks("email-page-open");
    desk.drops("mailbox-3-menu");
    desk.clicks("email-menu/pin");
    desk.is_redeployed();
    desk.clicks("email-page-open");
    assert_eq!(desk.inboxes(), on(["press", "support", "billing"]));
    desk.drops("mailbox-2-menu");
    desk.clicks("email-menu/up");
    assert_eq!(desk.inboxes(), on(["press", "billing", "support"]));
}

#[test]
fn an_inbox_dragged_over_another_takes_its_place() {
    let mut desk = desk_of(&["support", "billing", "press"]);
    let on = |names: [&str; 3]| names.map(|name| format!("{name}@example.org"));
    desk.clicks("email-page-open");
    assert_eq!(desk.inboxes(), on(["support", "billing", "press"]));
    desk.drags(["mailbox-1", "mailbox-2", "mailbox-3"], (2, 0));
    assert_eq!(desk.inboxes(), on(["press", "support", "billing"]));
}

/// What stands for a thing is taken in hand by a drag; the words of what does not are chosen.
#[test]
fn a_line_of_the_pane_stands_for_the_list_it_opens() {
    let mut desk = desk_of(&["support", "billing"]);
    desk.moves_to("mill#0a1b2c3d");
    desk.clicks("email-page-open");
    for (row, leads) in [
        ("mailbox-all", ""),
        ("mailbox-1", "/1"),
        ("mailbox-2", "/2"),
    ] {
        let link = format!("duck://mill-0a1b2c3d/@{PROGRAM}{leads}");
        assert_eq!(desk.cx.interactivity(row).resource, Some(link.into()));
    }
}

#[test]
fn a_link_to_another_inbox_is_seen_where_the_pane_was_open() {
    let mut desk = desk_of(&["support", "billing"]);
    desk.clicks("email-page-open");
    desk.clicks("email-manage");
    desk.goes_back();
    assert!(desk.cx.find("email-inboxes-pane").is_some());
    desk.goes("2");
    assert!(desk.cx.find("email-inboxes-pane").is_none());
    desk.sees("billing@example.org");
}

#[test]
fn the_keys_that_look_for_mail_look_among_the_inboxes_while_those_are_open() {
    let mut desk = desk_of(&["support", "billing"]);
    desk.clicks("email-tab-all");
    let looks = |desk: &mut Desk| {
        desk.cx.simulate_key_down("email", "/");
        desk.cx.run_until_parked();
        let focused = desk.cx.focused().and_then(|node| node.key());
        focused.unwrap_or_default().to_owned()
    };
    assert_eq!(looks(&mut desk), "email-search");
    desk.goes_back();
    desk.clicks("email-page-open");
    assert_eq!(looks(&mut desk), "email-find-address");
    desk.clicks("email-inboxes-close");
    assert!(
        desk.cx.find("email-search").is_none(),
        "no field stands open unseen"
    );
}

#[test]
fn a_new_letter_goes_out_from_another_address_with_the_file_that_was_on_its_way() {
    let mut desk = desk_of(&["support", "billing"]);
    let host = desk.cx.host();
    desk.goes("1/new");
    desk.cx.simulate_input("email-to", "mina@example.com");
    let picked = desk.holds_files(vec![pdf()]);
    host.handle::<FilePick>(move |_| Ok(picked.clone()));
    host.handle_or_hold::<FileRead>(|_| None);
    desk.clicks("email-attach");
    desk.clicks("email-from");
    desk.cx
        .simulate_bounds("email-menu-anchor", (24., 120.), (200., 32.));
    desk.cx.run_until_parked();
    desk.cx
        .assert_anchored("email-menu", view::wire::Anchor::TopLeft, [24., 156.]);
    desk.clicks("email-menu/2");
    desk.holds_files(vec![pdf()]);
    host.answer_held::<FileRead>();
    desk.cx.run_until_parked();
    desk.sees("invoice.pdf · 3 bytes");

    desk.goes("1");
    desk.clicks("email-new");
    desk.sees("Goes out from billing@example.org");
    desk.clicks("email-send");
    let letter = desk.handed(1);
    assert_eq!(letter.from.address, "billing@example.org");
    assert_eq!(letter.files, [pdf()]);
}

#[test]
fn what_sends_a_new_letter_stands_over_a_phones_keyboard() {
    const OVER_A_KEYBOARD: (f32, f32) = (390., 460.);
    const WHOLE: (f32, f32) = (390., 760.);
    let mut desk = Desk::with_an_address();
    desk.cx.simulate_touch(true);
    desk.goes("1/new");
    for (width, height) in [OVER_A_KEYBOARD, WHOLE] {
        desk.cx.simulate_resize(width, height);
        desk.cx.run_until_parked();
        let page = laid_within(desk.cx.node("email"), desk.cx.styles(), (width, height));
        let of = |key: &str| page.place(key).unwrap_or_else(|| panic!("{key}"));
        let (letter, words, send) = (of("email-letter"), of("email-says"), of("email-send"));
        assert!(
            send.bottom <= height,
            "{send:?} over the lower edge at {height}"
        );
        assert!(words.bottom <= send.top, "{words:?} over {send:?}");
        assert!(words.height() >= 72., "{words:?}");
        assert!(height - letter.bottom <= 24., "{letter:?} takes the rest");
        let writes = words.bottom - of("email-text").bottom;
        assert!(writes.abs() < 1., "a press anywhere in it writes");
    }
}

#[test]
fn a_mail_is_found_by_what_its_envelope_says_until_the_search_is_closed() {
    let mut desk = desk_of(&["support"]);
    desk.comes(1, MAIL);
    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    let looks = |desk: &mut Desk, sought: &str| {
        desk.cx.simulate_input("email-search", sought);
        desk.cx.run_until_parked();
    };
    desk.clicks("email-search-open");
    looks(&mut desk, "refund mina");
    desk.sees("Refund for December");
    assert!(!desk.cx.has_text("Invoice for December"));
    desk.clicks("thread-2");
    desk.goes_back();
    assert!(!desk.cx.has_text("Invoice for December"), "it looks on");
    looks(&mut desk, "contract");
    desk.sees("No mail matches");
    desk.goes_back();
    assert!(desk.cx.find("email-search").is_none());
    desk.sees("Invoice for December");
}

#[test]
fn the_code_a_mail_brings_is_copied_from_the_list_and_its_mail_stays_closed() {
    let mut desk = desk_of(&["support"]);
    desk.comes(
        1,
        &MAIL.replace("Invoice for December", "Your code is 418927"),
    );
    desk.sees("418927");
    desk.cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    desk.clicks("email-code-1");
    let copied = desk.cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["418927"]);
    assert!(desk.cx.find("email-thread").is_none());
    assert!(desk.thread().unread());
}

#[test]
fn keys_go_through_the_mail_and_put_away_the_one_that_is_open() {
    let mut desk = desk_of(&["support"]);
    desk.comes(1, MAIL);
    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.clicks("thread-2");
    let press = |desk: &mut Desk, key: &str| {
        desk.cx.simulate_key_down("email", key);
        desk.cx.run_until_parked();
    };
    press(&mut desk, "j");
    assert!(!desk.thread().unread(), "the older one is open");
    let hears = |desk: &Desk| {
        let root = desk.cx.node("email").interactivity().unwrap();
        !root.consumes_keys_at_rest.is_empty()
    };
    assert!(hears(&desk));
    desk.clicks("proof-1");
    assert!(!hears(&desk), "a card is over the mail");
    desk.goes_back();
    press(&mut desk, "e");
    assert!(desk.thread().archived);
    assert!(!desk.cx.has_text("Invoice for December"));
}

#[test]
fn a_link_to_an_address_somebody_else_reads_says_so_and_leads_to_ones_own() {
    let mut desk = Desk::with_an_address();
    let (me, ida) = (desk.net.me(), desk.net.person("Ida"));
    let (address, readers) = ("billing@example.org".to_owned(), vec![ida]);
    let op = Op::Open { address, readers };
    desk.net.submit(me, PROGRAM, &op).unwrap();
    desk.gives_the_network_to(ida);
    desk.goes("2");
    desk.sees("You can't open this address");
    assert!(desk.cx.find("email-manage").is_none(), "only owners manage");
    desk.clicks("email-first");
    desk.sees(ADDRESS);
}

/// Picks an account in the list a control opens: the list comes up where the control was drawn.
fn picks(desk: &mut Desk, control: &str, account: u64) {
    desk.clicks(control);
    desk.cx
        .simulate_bounds("email-picker-anchor", (0., 0.), (400., 32.));
    desk.cx.run_until_parked();
    desk.clicks(&format!("{control}-{account}"));
}

fn owner_of(desk: &Desk, address: &str) -> Option<ownership::Party> {
    let asked = ownership::Query::Record {
        program: PROGRAM.to_owned(),
        key: email_contract::address_key(address),
    };
    match desk.net.query(ownership::PROGRAM, &asked).unwrap() {
        ownership::Reply::Record(record) => record.map(|record| record.owner),
        other => panic!("{other:?}"),
    }
}

#[test]
fn whoever_decides_hands_an_address_to_one_who_reads_it_and_changes_it_no_more() {
    let mut desk = Desk::with_an_address();
    let (me, ida) = (desk.net.me(), desk.net.person("Ida"));
    let (mailbox, readers) = (1, vec![me, ida]);
    let op = Op::SetReaders { mailbox, readers };
    desk.net.submit(me, PROGRAM, &op).unwrap();
    desk.cx.run_until_parked();
    desk.goes("1/people");
    desk.sees("Owners (group)");
    desk.clicks("email-hand-over");
    picks(&mut desk, "email-new-owner", me);
    desk.sees(
        "From then on you say who reads this address, and can hand it on or close it. Nobody \
         else who decides now can take it back, but whoever approves changes in this workspace \
         can.",
    );
    desk.goes_back();
    assert!(
        desk.cx.find("email-hand-over-yes").is_none(),
        "back leaves the ask, not the page"
    );
    desk.clicks("email-hand-over");
    picks(&mut desk, "email-new-owner", ida);
    desk.clicks("email-hand-over-yes");
    let idas = Some(ownership::Party::Account(ida));
    assert_eq!(owner_of(&desk, ADDRESS), idas);
    let hers = ["email-hand-over", "email-add-someone", "email-close"];
    for control in hers.map(str::to_owned).into_iter().chain([
        format!("email-reader-{me}-off"),
        format!("email-reader-{ida}-off"),
    ]) {
        assert!(desk.cx.find(&control).is_none(), "{control} is hers alone");
    }
}

#[test]
fn one_alone_who_decides_reads_on_and_is_told_how_to_hand_the_address_over() {
    let mut desk = Desk::with_an_address();
    desk.goes("1/people");
    desk.clicks("email-hand-over");
    let me = desk.net.me();
    picks(&mut desk, "email-new-owner", me);
    desk.clicks("email-hand-over-yes");
    assert!(desk.cx.find("email-hand-over").is_none());
    desk.sees("To hand it over, add its new owner as a reader first.");
    let ida = desk.net.person("Ida");
    let (mailbox, readers) = (1, vec![me, ida]);
    let op = Op::SetReaders { mailbox, readers };
    desk.net.submit(me, PROGRAM, &op).unwrap();
    desk.cx.run_until_parked();
    let off = |account| format!("email-reader-{account}-off");
    assert!(desk.cx.find(&off(me)).is_none(), "who decides reads on");
    desk.clicks(&off(ida));
    desk.clicks("email-take-off");
    assert_eq!(desk.mailbox().readers, [me]);
}

#[test]
fn whoever_its_policy_lets_decide_too_is_named_beside_the_one_who_does() {
    let mut desk = Desk::with_an_address();
    let ida = desk.net.person("Ida");
    let too = "Can say who reads this mail and close the address too.";
    desk.goes("1/people");
    assert!(!desk.cx.has_text(too));
    let me = desk.net.me();
    desk.clicks("email-hand-over");
    picks(&mut desk, "email-new-owner", me);
    desk.clicks("email-hand-over-yes");
    let op = ownership::Op::AmendItem {
        program: PROGRAM.to_owned(),
        key: email_contract::address_key(ADDRESS),
        add: vec![ownership::Party::Account(ida)],
        remove: Vec::new(),
        name: "Ida too".to_owned(),
        like: None,
    };
    desk.net.submit(me, ownership::PROGRAM, &op).unwrap();
    desk.cx.run_until_parked();
    desk.sees("Ida");
    desk.sees(too);
}

#[test]
fn an_address_is_closed_once_whoever_decides_said_so_twice() {
    let mut desk = Desk::with_a_mail_open();
    desk.goes("1/people");
    desk.clicks("email-close");
    desk.sees("Close support@example.org?");
    desk.goes_back();
    assert!(desk.cx.find("email-close-yes").is_none());
    assert_eq!(desk.mailbox().readers, [desk.net.me()]);
    desk.clicks("email-close");
    desk.clicks("email-close-yes");
    let gone = desk.ask(Query::Mailbox { mailbox: 1 });
    assert!(matches!(gone, Reply::Mailbox(None)), "{gone:?}");
    desk.sees("You have no address yet");
}

fn booked() -> Wording {
    let blank = |name: &str, example: &str| Blank {
        name: name.to_owned(),
        most: 40,
        example: example.to_owned(),
    };
    Wording {
        name: "Table booked".to_owned(),
        whom: "the guest who booked".to_owned(),
        sender: "Harbor Bistro".to_owned(),
        subject: "Your table on {day}".to_owned(),
        text: "Hello {guest},\nwe keep it for you.".to_owned(),
        blanks: vec![blank("guest", "Mina Park"), blank("day", "9 January")],
    }
}

/// The network's owner approves words an app may mail in from the address, 50 letters a day.
fn approves(desk: &mut Desk, words: Wording) {
    let op = Op::AllowApp {
        address: ADDRESS.to_owned(),
        program: BOOKINGS.to_owned(),
        words,
        a_day: 50,
    };
    desk.net.submit(desk.net.me(), PROGRAM, &op).unwrap();
    desk.settles();
}

#[test]
fn an_address_lists_the_apps_that_mail_from_it_and_each_shows_its_letters_as_they_arrive() {
    let mut desk = Desk::with_an_address();
    for (details, app) in [
        ("1/people", "1/apps/example/bookings"),
        ("manage/1", "manage/1/apps/example/bookings"),
    ] {
        desk.goes(details);
        if desk.apps().is_empty() {
            assert!(!desk.cx.has_text("Apps that send from it"), "none does yet");
            approves(&mut desk, booked());
            let before = Wording {
                name: "The day before".to_owned(),
                subject: "See you on {day}".to_owned(),
                ..booked()
            };
            approves(&mut desk, before);
        }
        desk.sees("Apps that send from it");
        desk.sees("2 approved emails · 0 of 50 sent today");
        desk.clicks("email-app-example/bookings");
        for said in [
            "example/bookings",
            "Sends from support@example.org",
            "0 of 50",
            "Harbor Bistro <support@example.org>",
            "the guest who booked",
            "Your table on 9 January",
        ] {
            desk.sees(said);
        }
        let (first, other) = ("Your table on 9 January", "See you on 9 January");
        assert!(!desk.cx.has_text(other), "only the first is open");
        desk.clicks("email-app-letter-1");
        desk.sees(other);
        desk.clicks("email-app-letter-0");
        assert!(!desk.cx.has_text(first), "a press closes it");
        desk.goes_back();
        desk.sees("Who reads mail");
        desk.goes(app);
        desk.sees(first);
    }
}

#[test]
fn whoever_decides_takes_back_all_that_an_app_may_send() {
    let mut desk = Desk::with_an_address();
    approves(&mut desk, booked());
    desk.goes("1/people");
    desk.clicks("email-app-example/bookings");
    desk.clicks("email-app-stop");
    desk.sees("Stop all email from Bookings?");
    desk.goes_back();
    assert!(
        desk.cx.find("email-app-stop-yes").is_none(),
        "back leaves the ask, not the page"
    );
    desk.clicks("email-app-stop");
    desk.clicks("email-app-stop-yes");
    assert!(desk.apps().is_empty());
    desk.sees("Who reads mail");
    assert!(!desk.cx.has_text("Apps that send from it"));
    desk.goes("1/apps/example/bookings");
    desk.sees("It sends nothing from this address");
}

#[test]
fn one_who_reads_an_address_and_does_not_decide_sees_its_apps_and_stops_none() {
    let mut desk = Desk::with_an_address();
    approves(&mut desk, booked());
    let ida = desk.net.person("Ida");
    desk.gives_the_network_to(ida);
    desk.settles();
    desk.goes("1/apps/example/bookings");
    desk.sees("Your table on 9 January");
    assert!(desk.cx.find("email-app-stop").is_none());
}

#[test]
fn an_owner_who_reads_no_address_is_told_so_and_led_to_the_ones_there_are() {
    let mut desk = Desk::open();
    let (address, readers) = (ADDRESS.to_owned(), vec![desk.net.person("Ida")]);
    let op = Op::Open { address, readers };
    desk.net.submit(desk.net.me(), PROGRAM, &op).unwrap();
    desk.cx.run_until_parked();
    desk.sees("You have no address yet");
    desk.clicks("email-manage");
    desk.sees(ADDRESS);
}

#[test]
fn a_page_picked_where_email_opened_is_a_visit_over_it() {
    let mut desk = Desk::comes_up();
    desk.clicks("email-add");
    let steps = desk.cx.host().requests::<HostNavigate>();
    assert_eq!(steps, [Navigation::Visit(b"add".to_vec())]);
}

#[test]
fn a_mail_that_came_is_listed_opened_and_seen() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    desk.goes("1");
    desk.sees("Mina Park");
    desk.sees("Invoice for December");
    assert!(desk.thread().unread());
    desk.clicks("thread-1");
    desk.sees("Hello,\nWhere do I find my invoice?");
    assert!(
        !desk.thread().unread(),
        "it was opened in front of its reader"
    );
}

#[test]
fn an_address_under_an_ending_appears_with_its_first_mail_and_has_an_inbox_of_its_own() {
    let mut desk = Desk::with_an_ending();
    desk.goes("");
    desk.sees("No mail yet");
    desk.comes_to(MINAS, 1, MAIL);
    desk.comes_to(JUNS, 2, &MAIL.replace("Invoice", "Refund"));
    desk.sees("Refund for December");
    desk.sees("mina+orders");
    desk.clicks("email-page-open");
    assert!(!desk.cx.has_text(JUNS), "they stand under their ending");
    desk.clicks("email-fold-1");
    desk.sees(JUNS);
    desk.clicks("name-2");
    desk.sees("Invoice for December");
    assert!(!desk.cx.has_text("Refund for December"));
    desk.clicks("thread-1");
    desk.sees("Hello,\nWhere do I find my invoice?");
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.clicks("email-send");
    assert_eq!(desk.handed(3).from.address, MINAS);
    desk.goes_back();
    assert!(!desk.cx.has_text("Refund for December"));
    desk.clicks("email-tab-1");
    desk.sees("Re: Invoice for December");
    desk.sees("Refund for December");
}

#[test]
fn somebody_who_reads_an_ending_alone_goes_to_the_names_under_it() {
    let mut desk = Desk::with_an_ending();
    desk.comes_to(MINAS, 1, MAIL);
    let ida = desk.net.person("Ida");
    desk.gives_the_network_to(ida);
    desk.opens_email();
    desk.goes("");
    desk.clicks("email-page-open");
    assert!(desk.cx.find("email-manage").is_none(), "they are no owner");
    desk.clicks("email-fold-1");
    desk.clicks("name-2");
    desk.sees("Invoice for December");
}

#[test]
fn a_name_that_is_open_stays_open_once_its_pin_is_taken_off() {
    let mut desk = Desk::with_an_ending();
    desk.comes_to(MINAS, 1, MAIL);
    desk.goes("");
    desk.clicks("email-page-open");
    desk.clicks("email-fold-1");
    desk.drops("name-2-menu");
    desk.clicks("email-menu/pin");
    desk.clicks("mailbox-2");
    desk.sees("Invoice for December");
    desk.clicks("email-page-open");
    desk.drops("mailbox-2-menu");
    desk.clicks("email-menu/unpin");
    desk.clicks("email-inboxes-close");
    desk.sees("Invoice for December");
    desk.clicks("thread-1");
    desk.sees("Hello,\nWhere do I find my invoice?");
}

#[test]
fn a_link_leads_to_an_address_under_an_ending_and_the_people_who_read_it_are_the_endings() {
    let mut desk = Desk::with_an_ending();
    desk.comes_to(MINAS, 1, MAIL);
    desk.opens_email();
    desk.goes("2/1");
    desk.sees("Hello,\nWhere do I find my invoice?");
    assert!(!desk.thread().unread());
    desk.clicks("email-people");
    desk.sees(ENDING);
    desk.goes("2");
    desk.sees(MINAS);
    desk.goes("2/people");
    desk.sees(ENDING);
    assert!(
        desk.cx.find("email-add-someone").is_none(),
        "its readers are the ending's"
    );
    desk.clicks("email-close");
    desk.clicks("email-close-yes");
    let gone = desk.ask(Query::Mailbox { mailbox: 2 });
    assert!(matches!(gone, Reply::Mailbox(None)), "{gone:?}");
    assert_eq!(desk.mailbox().address, ENDING);
    desk.goes("9");
    desk.sees("You can't open this address");
}

#[test]
fn the_mail_is_shown_before_the_network_says_anything_of_older_keys_or_owners() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    desk.waits_for::<conversations::Conversations>();
    desk.waits_for::<ownership::Ownership>();
    desk.opens_email();
    desk.goes("1");
    desk.sees("Invoice for December");
    desk.goes("1/1");
    desk.sees("Hello,\nWhere do I find my invoice?");
    desk.answers::<conversations::Conversations>();
    desk.answers::<ownership::Ownership>();
    desk.sees("Hello,\nWhere do I find my invoice?");
    assert!(!desk.says_it_cant_open(), "{:?}", desk.cx.texts());
}

#[test]
fn a_device_that_opens_the_mail_is_not_told_that_it_cant_while_the_older_keys_do_not_read() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    let host = desk.cx.host();
    let refused = |_| Err(Error::new("wrong_state", "nothing is told now"));
    host.handle::<Asks<conversations::Conversations>>(refused);
    desk.opens_email();
    desk.goes("1");
    desk.sees("Invoice for December");
    let texts = desk.cx.texts();
    assert!(!desk.says_it_cant_open(), "{texts:?}");
}

#[test]
fn an_owner_who_reads_no_address_is_told_nothing_of_the_others_before_the_network_said_them() {
    let net = network();
    let readers = vec![net.person("Ida")];
    let address = ADDRESS.to_owned();
    let op = Op::Open { address, readers };
    net.submit(net.me(), PROGRAM, &op).unwrap();
    let member = net.a_member();
    let mut desk = Desk::unopened(net, member, None);
    desk.waits_for::<ownership::Ownership>();
    desk.opens_email();
    for route in ["", "manage", "manage/1"] {
        desk.goes(route);
        assert!(desk.cx.is_reading("Reading"), "{:?}", desk.cx.texts());
    }
    desk.goes("manage");
    desk.answers::<ownership::Ownership>();
    desk.sees(ADDRESS);
    desk.goes("");
    desk.sees("Manage addresses");
}

#[test]
fn a_mail_stands_under_its_day_by_its_clock_and_no_block_within_that_day_draws_anything() {
    const DAY: u64 = 86_400_000;
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    desk.goes("1");
    let came = desk.mail(1).kept.time;
    let midnight = came - came % DAY;
    desk.block_at(midnight);
    desk.sees(&design::clock(came));
    desk.sees("Today");
    let renders = desk.cx.renders();
    desk.block_at(midnight + DAY - 1);
    assert_eq!(desk.cx.renders(), renders);
    desk.block_at(midnight + DAY);
    assert_eq!(desk.cx.renders(), renders + 1);
    desk.sees("Yesterday");
    desk.sees(&design::clock(came));
}

#[test]
fn an_address_takes_mail_once_somebody_without_a_device_reads_it_too() {
    let mut desk = Desk::with_a_mail_open();
    let readers = vec![desk.net.me(), desk.net.person("Ida")];
    let mailbox = 1;
    let op = Op::SetReaders { mailbox, readers };
    desk.net.submit(desk.net.me(), PROGRAM, &op).unwrap();
    desk.settles();
    assert_eq!(desk.mailbox().taking, Taking::Mail);
    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.goes("1");
    desk.sees("Refund for December");
    assert!(!desk.says_it_cant_open(), "{:?}", desk.cx.texts());
}

#[test]
fn an_answer_goes_out_to_who_wrote_and_its_page_says_when_it_went() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.clicks("email-send");
    assert_eq!(desk.standing(2), (1, Standing::Waiting));
    desk.sees("Sending");
    let moves = desk.cx.host().requests::<HostWidget>();
    let to_the_end = |asked: &&WidgetCommand| matches!(asked, WidgetCommand::SnapEnd { .. });
    assert_eq!(
        moves.iter().filter(to_the_end).count(),
        1,
        "its letter is brought in sight: {moves:?}"
    );
    assert_eq!(desk.cx.field_text("email-text").as_deref(), Some(""));

    let letter = desk.handed(2);
    assert_eq!(letter.from.address, ADDRESS);
    assert_eq!(letter.to[0].address, "mina@example.com");
    assert_eq!(letter.subject, "Re: Invoice for December");
    assert_eq!(letter.text, "It is attached.");
    assert_eq!(letter.answers.as_deref(), Some("a1@example.com"));

    let (mail, attempt) = (2, 1);
    desk.says(Said::Took { mail, attempt });
    let how = Outcome::Sent { own: None };
    desk.says(Said::Went { mail, attempt, how });
    desk.sees("Sent");
    assert_eq!(desk.thread().mails, 2);
}

#[test]
fn an_answer_a_reader_left_under_goes_by_itself_once_the_address_has_its_next_key() {
    let mut desk = Desk::with_a_mail_open();
    let (me, ida) = (desk.net.me(), desk.net.person("Ida"));
    owns(&desk.net, Own::Makes(ida));
    let reads = |readers: Vec<u64>| {
        let mailbox = 1;
        let op = Op::SetReaders { mailbox, readers };
        desk.net.submit(me, PROGRAM, &op).unwrap();
    };
    reads(vec![me, ida]);
    desk.unseen.keys.pays();
    reads(vec![me]);
    assert_eq!(desk.mailbox().taking, Taking::NewKeyOwed);
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.cx.simulate_click("email-send");
    desk.cx.run_until_parked();
    assert_eq!(desk.thread().mails, 1, "its key is not made yet");
    desk.settles();
    assert_eq!(desk.standing(2), (1, Standing::Waiting));
    assert_eq!(desk.handed(2).text, "It is attached.");
    assert_eq!(desk.cx.field_text("email-text").as_deref(), Some(""));
}

#[test]
fn an_answer_asked_for_elsewhere_names_the_address_it_goes_to() {
    let mut desk = Desk::with_an_address();
    let elsewhere = "Reply-To: Mina Park <billing@example.net>\r\nSubject:";
    desk.comes(1, &MAIL.replacen("Subject:", elsewhere, 1));
    desk.goes("1/1");
    let named = desk.cx.field_text("Answer billing@example.net");
    assert_eq!(named.as_deref(), Some(""), "{:?}", desk.cx.heard());
}

#[test]
fn an_answer_leaves_out_the_others_on_the_mail_until_its_reader_says_so() {
    let mut desk = Desk::with_an_address();
    let to_more = "To: Support@Example.org, Jun Lee <jun@example.org>\r\n\
        Cc: lee@example.com, support@example.org, JUN@example.org\r\n";
    desk.comes(1, &MAIL.replacen("To: support@example.org\r\n", to_more, 1));
    desk.goes("1/1");
    desk.sees("Also sent to jun@example.org, lee@example.com");
    desk.sees("to mina@example.com");
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.clicks("email-send");
    let letter = desk.handed(2);
    assert_eq!((letter.to.len(), letter.cc.len()), (1, 0));

    desk.cx
        .simulate_input("email-text", "And here is the other one.");
    desk.clicks("email-others");
    desk.sees("to mina@example.com, jun@example.org and lee@example.com");
    desk.clicks("email-send");
    let letter = desk.handed(3);
    assert_eq!(letter.to[0].address, "mina@example.com");
    let others = letter.cc.iter().map(|person| person.address.as_str());
    assert_eq!(
        others.collect::<Vec<_>>(),
        ["jun@example.org", "lee@example.com"]
    );
    desk.sees("to mina@example.com");
}

#[test]
fn a_picked_file_goes_out_with_its_answer_and_one_too_large_is_never_read() {
    let mut desk = Desk::with_a_mail_open();
    let host = desk.cx.host();
    let mut picked = desk.holds_files(vec![pdf()]);
    let picks = |picked: Vec<Picked>| host.handle::<FilePick>(move |_| Ok(picked.clone()));
    picks(vec![Picked {
        size: LARGEST + 1,
        ..picked[0].clone()
    }]);
    desk.clicks("email-attach");
    let room = LARGEST - letter_weighs("", []);
    desk.sees(&words::too_large(file_fits(room)));
    assert!(host.requests::<FileRead>().is_empty());
    assert_eq!(host.requests::<FileRelease>(), [vec![1]]);

    picks(std::mem::take(&mut picked));
    desk.clicks("email-attach");
    desk.sees("invoice.pdf · 3 bytes");
    desk.clicks("email-send");
    assert_eq!(desk.handed(2).files, [pdf()]);
}

/// What was asked of the device's store for letters not sent, in order.
fn records_asked(desk: &Desk) -> Vec<Option<Vec<u8>>> {
    let asked = desk.cx.host().requests::<StoreSet>().into_iter();
    let letters = asked.filter(|(label, _)| label.starts_with("unsent/"));
    letters.map(|(_, words)| words).collect()
}

#[test]
fn a_letter_not_sent_is_there_when_email_opens_again_and_names_the_files_to_put_in_again() {
    let mut desk = Desk::with_a_mail_open();
    let picked = desk.holds_files(vec![pdf()]);
    let host = desk.cx.host();
    host.handle::<FilePick>(move |_| Ok(picked.clone()));
    desk.clicks("email-attach");
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.cx.run_until_parked();
    let says_it = |bytes: &[u8]| bytes.windows(8).any(|part| part == b"attached");
    let kept = records_asked(&desk);
    assert!(kept.last().is_some_and(Option::is_some), "{kept:?}");
    assert!(!kept.iter().flatten().any(|kept| says_it(kept)));
    assert!(!says_it(&desk.cx.snapshot().unwrap()));

    desk.opens_email();
    desk.goes("1/1");
    let text = |desk: &Desk| desk.cx.field_text("email-text");
    assert_eq!(text(&desk).as_deref(), Some("It is attached."));
    desk.sees("Put in again: invoice.pdf");
    desk.cx.simulate_field_key("email-text", "ctrl-enter");
    desk.cx.run_until_parked();
    let second = desk.ask(Query::Mail { mail: 2 });
    assert!(matches!(second, Reply::Mail(None)), "not without its file");
    desk.clicks("email-attach");
    desk.sees("invoice.pdf · 3 bytes");
    assert!(!desk.cx.has_text("Put in again: invoice.pdf"));
    desk.clicks("email-send");
    let letter = desk.handed(2);
    assert_eq!(letter.text, "It is attached.");
    assert!(letter.files.contains(&pdf()));
    assert_eq!(records_asked(&desk).last(), Some(&None), "it was sent");

    desk.opens_email();
    desk.goes("1/1");
    assert_eq!(text(&desk).as_deref(), Some(""));
}

#[test]
fn a_letter_on_its_way_as_email_closed_is_asked_after_until_the_network_keeps_it() {
    let mut desk = Desk::with_an_address();
    let host = desk.cx.host();
    let last_sent = || {
        let sent = host.requests::<Submit<Contract>>().pop();
        sent.expect("a letter was sent")
    };
    let id_of = |op: &Op| match op {
        Op::Send { sealed, .. } => sealed.id,
        _ => panic!("a letter was sent"),
    };
    let text = |desk: &Desk| desk.cx.field_text("email-text");
    desk.goes("1/new");
    desk.cx.simulate_input("email-to", "mina@example.com");
    desk.cx.simulate_input("email-text", "Here it is.");
    host.never::<Submit<Contract>>();
    desk.clicks("email-send");
    let sent = last_sent();

    desk.opens_email();
    desk.goes("1/new");
    desk.sees(crate::sentences::nobody_said_it_went.english());
    assert_eq!(text(&desk).as_deref(), Some("Here it is."));
    host.handle::<Submit<Contract>>(|_| {
        Ok(Submitted::Refused {
            frame: [1; 32],
            until: 9,
            refusal: Error::new("unavailable", "nobody takes it"),
        })
    });
    desk.clicks("email-send");
    assert_eq!(id_of(&last_sent()), id_of(&sent), "the same letter");
    assert_eq!(text(&desk).as_deref(), Some("Here it is."));

    desk.net.submit(desk.net.me(), PROGRAM, &sent).unwrap();
    desk.cx.run_until_parked();
    desk.sees("Sending");
    assert_eq!(text(&desk).as_deref(), Some(""), "its thread is open");
    assert_eq!(desk.mail(1).sealed.id, id_of(&sent));
    assert_eq!(records_asked(&desk).last(), Some(&None));
}

#[test]
fn words_written_since_a_letter_was_sent_stay_once_the_network_keeps_it() {
    for opens_again in [false, true] {
        let mut desk = Desk::with_an_address();
        let host = desk.cx.host();
        host.handle::<Submit<Contract>>(|_| {
            Ok(Submitted::InDoubt {
                frame: [1; 32],
                until: 0,
            })
        });
        desk.goes("1/new");
        desk.cx.simulate_input("email-to", "mina@example.com");
        desk.cx.simulate_input("email-text", "Here it is.");
        desk.clicks("email-send");
        let unanswered = crate::sentences::nobody_said_it_went.english();
        desk.sees(unanswered);
        let since = "Here is the other one.";
        desk.cx.simulate_input("email-text", since);
        desk.cx.run_until_parked();
        if opens_again {
            desk.opens_email();
            desk.goes("1/new");
            desk.sees(unanswered);
        }

        let sent = host.requests::<Submit<Contract>>().pop();
        let sent = sent.expect("a letter was sent");
        desk.net.submit(desk.net.me(), PROGRAM, &sent).unwrap();
        desk.cx.run_until_parked();
        assert_eq!(desk.standing(1), (1, Standing::Waiting));
        assert_eq!(desk.cx.field_text("email-text").as_deref(), Some(since));
        assert!(!desk.cx.has_text(unanswered));
        assert!(records_asked(&desk).last().is_some_and(Option::is_some));
    }
}

#[test]
fn words_of_another_pane_are_not_written_over_by_one_that_waits_for_a_file_or_a_block() {
    let mut desk = Desk::with_a_mail_open();
    let host = desk.cx.host();
    let name = Route::Thread(1, 1).letter();
    let label = format!("unsent/{}/{name}", desk.net.me());
    let kept = || host.kept::<Vec<u8>>(&label);
    let [signed, countersigned, _] = [", signed", ", countersigned", ""].map(|more| {
        let words = format!("It is attached{more}.");
        desk.cx.simulate_input("email-text", &words);
        desk.cx.run_until_parked();
        (words, kept().expect("a letter is kept"))
    });
    let writes_beside = |desk: &mut Desk, record: &Vec<u8>| {
        host.keep(&label, record);
        host.stream::<StoreChanges>().send(label.clone());
        desk.cx.run_until_parked();
    };
    let says = |desk: &Desk| desk.cx.field_text("email-text").unwrap_or_default();

    let picked = desk.holds_files(vec![pdf()]);
    host.never::<FilePick>();
    desk.clicks("email-attach");
    writes_beside(&mut desk, &signed.1);
    host.handle::<FilePick>(move |_| Ok(picked.clone()));
    host.answer_held::<FilePick>();
    desk.cx.run_until_parked();
    desk.sees("invoice.pdf · 3 bytes");
    assert_eq!(says(&desk), signed.0);

    host.never::<Submit<Contract>>();
    desk.clicks("email-send");
    writes_beside(&mut desk, &countersigned.1);
    assert_eq!(says(&desk), signed.0, "it stands as it went");
    host.handle::<Submit<Contract>>(|_| {
        Ok(Submitted::Refused {
            frame: [1; 32],
            until: 9,
            refusal: Error::new("unavailable", "nobody takes it"),
        })
    });
    host.answer_held::<Submit<Contract>>();
    desk.cx.run_until_parked();
    assert_eq!(says(&desk), countersigned.0);
    assert_eq!(kept(), Some(countersigned.1));
}

#[test]
fn a_new_letter_kept_here_goes_on_from_the_address_it_was_to_go_out_from() {
    let mut desk = desk_of(&["support", "billing"]);
    desk.goes("2/new");
    desk.cx.simulate_input("email-to", "mina@example.com");
    desk.cx.run_until_parked();
    desk.opens_email();
    desk.goes("");
    desk.clicks("email-new");
    desk.sees("Goes out from billing@example.org");
    let to = desk.cx.field_text("email-to");
    assert_eq!(to.as_deref(), Some("mina@example.com"));
}

#[test]
fn a_letter_is_kept_as_it_is_typed_and_draws_no_frame_for_that() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "It");
    desk.cx.run_until_parked();
    let (renders, kept) = (desk.cx.renders(), records_asked(&desk).len());
    desk.cx.simulate_input("email-text", "It is");
    desk.cx.run_until_parked();
    assert_eq!(desk.cx.renders(), renders);
    assert_eq!(records_asked(&desk).len(), kept + 1);
}

#[test]
fn a_letter_of_one_network_is_not_taken_off_by_the_next() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.cx.run_until_parked();
    desk.moves_to("another-1");
    assert!(records_asked(&desk).iter().all(Option::is_some));
}

fn page_of(letter: &Letter) -> Vec<Piece> {
    let page = letter.files.iter().find(|file| file.goes() == Goes::Page);
    let page = std::str::from_utf8(&page.unwrap().bytes).unwrap();
    mail::page::read([page]).unwrap().own
}

fn said(piece: &Piece) -> String {
    match piece {
        Piece::Said(prose::Block::Paragraph(words)) => words.text.clone(),
        Piece::Said(other) => panic!("{other:?}"),
        Piece::Picture { id, .. } => id.clone(),
    }
}

#[test]
fn a_letter_goes_out_with_the_formatting_its_writer_gave_it() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "It is attached.");
    desk.cx.simulate_select("email-text", 6..14);
    desk.clicks("email-format-bold");
    assert_eq!(
        desk.cx.field_text("email-text").as_deref(),
        Some("It is **attached**.")
    );
    desk.cx.simulate_field_key("email-text", "ctrl-enter");
    desk.cx.run_until_parked();
    let letter = desk.handed(2);
    assert_eq!(letter.text, "It is attached.");
    let page = page_of(&letter);
    let [Piece::Said(prose::Block::Paragraph(words))] = page.as_slice() else {
        panic!("one paragraph: {page:?}");
    };
    let bold = words.runs.iter().filter(|(_, marks)| marks.bold);
    let bold: Vec<_> = bold.map(|(range, _)| &words.text[range.clone()]).collect();
    assert_eq!(bold, ["attached"]);
}

#[test]
fn a_pasted_picture_stands_in_the_words_and_goes_out_there() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "Look here:");
    let files = desk.holds_files(vec![chart()]);
    let text = String::new();
    desk.pastes("email-text", Pasted { files, text });
    assert!(desk.cx.find("put-picture-0").is_some());
    desk.cx.simulate_input("email-text-1", "What do you think?");
    desk.clicks("email-send");
    let letter = desk.handed(2);
    let page: Vec<String> = page_of(&letter).iter().map(said).collect();
    assert_eq!(page, ["Look here:", "picture-1", "What do you think?"]);
    let goes: Vec<Goes> = letter.files.iter().map(File::goes).collect();
    assert_eq!(goes, [Goes::Page, Goes::Picture("picture-1")]);
    assert!(
        desk.cx.find("mail-2-own-1").is_some(),
        "its thread draws it where it stands: {:?}",
        desk.cx.texts()
    );
}

#[test]
fn the_formats_shown_are_those_of_the_field_the_caret_comes_to() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "**Look here**");
    let files = desk.holds_files(vec![chart()]);
    let text = String::new();
    desk.pastes("email-text", Pasted { files, text });
    let is_bold = |desk: &Desk| {
        let bold = desk.cx.interactivity("email-format-bold");
        bold.aria.toggled == Some(view::Toggled::True)
    };
    desk.cx.simulate_focus("email-text");
    desk.cx.simulate_select("email-text", 2..11);
    desk.cx.run_until_parked();
    assert!(is_bold(&desk));
    desk.cx.simulate_focus("email-text-1");
    desk.cx.run_until_parked();
    assert!(!is_bold(&desk), "nothing is written under the picture");
}

#[test]
fn words_pasted_with_a_picture_of_them_are_pasted_as_words() {
    let mut desk = Desk::with_a_mail_open();
    let files = desk.holds_files(vec![chart()]);
    let text = "Two cells".to_owned();
    desk.pastes("email-text", Pasted { files, text });
    assert_eq!(
        desk.cx.field_text("email-text").as_deref(),
        Some("Two cells")
    );
    assert!(desk.cx.find("put-picture-0").is_none());
    let released = desk.cx.host().requests::<FileRelease>();
    assert_eq!(released, [vec![1]]);
}

#[test]
fn files_dropped_on_a_letter_stand_in_it_or_hang_under_it_and_leave_by_a_key_or_a_press() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.simulate_input("email-text", "Look here:");
    let files = desk.holds_files(vec![pdf(), chart()]);
    desk.cx.simulate_file_drop("email-letter", files);
    desk.cx.run_until_parked();
    desk.sees("invoice.pdf · 3 bytes");
    assert!(desk.cx.find("put-picture-0").is_some());
    desk.cx.simulate_field_key("email-text-1", "backspace");
    desk.cx.run_until_parked();
    assert!(desk.cx.find("put-picture-0").is_none());
    assert!(desk.cx.find("email-text-1").is_none());
    desk.clicks("leave-out");
    desk.clicks("email-send");
    let letter = desk.handed(2);
    assert_eq!(letter.text, "Look here:");
    let goes: Vec<Goes> = letter.files.iter().map(File::goes).collect();
    assert_eq!(goes, [Goes::Page]);
}

#[test]
fn a_picture_is_picked_into_the_words_and_enter_goes_on_with_a_list() {
    let mut desk = Desk::with_an_address();
    desk.goes("1/new");
    desk.cx.simulate_input("email-to", "mina@example.com");
    desk.cx.simulate_input("email-text", "- the first");
    desk.cx.simulate_field_key("email-text", "enter");
    desk.cx.run_until_parked();
    assert_eq!(
        desk.cx.field_text("email-text").as_deref(),
        Some("- the first\n- ")
    );
    let picked = desk.holds_files(vec![chart()]);
    let host = desk.cx.host();
    host.handle::<FilePick>(move |_| Ok(picked.clone()));
    desk.clicks("email-picture");
    assert!(desk.cx.find("put-picture-0").is_some());
    desk.clicks("leave-picture-0");
    assert!(desk.cx.find("put-picture-0").is_none());
}

#[test]
fn a_mail_is_read_with_its_formatting_and_the_pictures_it_carries() {
    let written = "From: Mina Park <mina@example.com>\r\n\
        MIME-Version: 1.0\r\n\
        Content-Type: multipart/related; boundary=b\r\n\r\n\
        --b\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
        <p>Look <b>here</b>:</p><img src=\"cid:chart@mina\" alt=\"The chart\"><p>Bye.</p>\
        <img src=\"https://example.com/seen.gif\">\r\n\
        --b\r\nContent-Type: image/gif; name=chart.gif\r\nContent-ID: <chart@mina>\r\n\
        Content-Disposition: inline; filename=chart.gif\r\n\
        Content-Transfer-Encoding: base64\r\n\r\nR0lGODlhyADIAA==\r\n--b--\r\n";
    let mut desk = Desk::with_an_address();
    desk.comes(1, written);
    desk.goes("1/1");
    desk.sees("Look here:");
    desk.sees("Bye.");
    assert!(desk.cx.find("mail-1-own-1").is_some());
    assert!(desk.cx.find("file-0").is_none(), "it hangs nowhere else");
    let host = desk.cx.host();
    host.handle::<FileSaveBytes>(|_| Ok(true));
    desk.clicks("save-0");
    let saved = host.requests::<FileSaveBytes>();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        (&saved[0].name, &saved[0].bytes),
        (&chart().name, &chart().bytes)
    );
}

#[test]
fn a_phone_copies_the_text_of_a_mail_whole() {
    let mut desk = Desk::with_a_mail_open();
    desk.cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    assert!(
        desk.cx.find("copy-1").is_none(),
        "a pointer picks its words"
    );
    desk.cx.simulate_touch(true);
    desk.cx.run_until_parked();
    desk.clicks("copy-1");
    let copied = desk.cx.host().requests::<ClipboardWrite>();
    let [text] = copied.as_slice() else {
        panic!("{copied:?}");
    };
    assert_eq!(text.trim_end(), "Hello,\nWhere do I find my invoice?");
}

fn sha256(bytes: &[u8]) -> String {
    let hash = sha2::Sha256::digest(bytes);
    let pairs: Vec<String> = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    let groups = pairs.chunks(4).map(<[String]>::concat);
    groups.collect::<Vec<_>>().join(" ")
}

#[test]
fn a_mails_encryption_details_show_what_the_network_holds_and_the_keys_its_readers_open_it_with() {
    for touch in [false, true] {
        let mut desk = Desk::with_a_mail_open();
        desk.cx.simulate_touch(touch);
        desk.cx.run_until_parked();
        desk.clicks("proof-1");
        let mail = desk.mail(1);
        desk.sees("Mina Park wrote");
        desk.sees(&sha256(&mail.sealed.envelope));
        desk.sees(&sha256(&mail.sealed.content));
        desk.sees(say!(key_that_opens_it_sealed));
        assert!(desk.cx.find("email-proof-key-key-0").is_some(), "my key");
        assert!(!desk.cx.has_text("Explorer"), "it names no block");
        desk.goes_back();
        assert!(!desk.cx.has_text("Mina Park wrote"));
        desk.sees("Invoice for December");
    }
}

#[test]
fn a_web_address_in_a_mail_opens_as_it_is_read_and_so_does_one_it_quotes() {
    let written = "From: Mina Park <mina@example.com>\r\n\
        Content-Type: text/html; charset=utf-8\r\n\r\n\
        <p>See <a href=\"https://example.com/invoice?n=7&amp;k=2\">my invoice</a>.</p>\
        <blockquote>It is at HTTPS://example.org/bills.</blockquote>";
    let mut desk = Desk::with_an_address();
    desk.comes(1, written);
    desk.goes("1/1");
    desk.sees("See my invoice example.com.");
    desk.cx.simulate_rich_click("mail-1-own-0-0", 0);
    desk.clicks("quoted");
    desk.sees("It is at HTTPS://example.org/bills.");
    desk.cx.simulate_rich_click("mail-1-quoted-0-0-0", 0);
    let visits = desk.cx.host().requests::<LinkVisit>();
    let opened: Vec<_> = visits.iter().map(|visit| visit.link.as_str()).collect();
    assert_eq!(
        opened,
        [
            "https://example.com/invoice?n=7&k=2",
            "https://example.org/bills"
        ]
    );
}

#[test]
fn a_letter_no_carrier_took_says_so_and_is_sent_again() {
    let mut desk = Desk::with_an_address();
    desk.goes("1/new");
    desk.cx.simulate_input("email-to", "mina@example.com");
    desk.cx.simulate_input("email-subject", "Your invoice");
    desk.cx.simulate_input("email-text", "Here it is.");
    desk.clicks("email-send");
    assert_eq!(desk.standing(1), (1, Standing::Waiting));
    desk.sees("Sending");
    assert!(desk.cx.find("send-again").is_none(), "it is on its way");
    desk.comes(2, MAIL);
    assert_eq!(
        desk.standing(1),
        (1, Standing::NotTaken),
        "no node reaches it"
    );
    desk.sees("Not sent");
    desk.clicks("send-again");
    assert_eq!(desk.standing(1), (2, Standing::Waiting));
}

#[test]
fn what_a_new_letter_lacks_is_said_beside_it_and_nothing_goes_out() {
    let mut desk = Desk::with_an_address();
    desk.goes("1/new");
    desk.cx.simulate_input("email-text", "Here it is.");
    desk.clicks("email-send");
    desk.sees("Say whom it goes to.");
    desk.cx.simulate_input("email-to", "mina");
    desk.clicks("email-send");
    desk.sees("\"mina\" isn't an address.");
    assert_eq!(desk.ask(Query::Mail { mail: 1 }), Reply::Mail(None));
}

#[test]
fn a_page_left_up_on_one_network_comes_up_on_the_next() {
    let mut desk = Desk::with_an_address();
    desk.goes("add");
    desk.moves_to("another-1");
    desk.sees("You read it first. Add the others who answer it on the next page.");
    desk.goes("1/new");
    desk.moves_to("another-2");
    desk.cx.simulate_input("email-text", "Here it is.");
    desk.clicks("email-send");
    desk.sees("Say whom it goes to.");
    desk.goes("1/archive");
    desk.moves_to("another-3");
    desk.sees("Nothing in the archive");
}

#[test]
fn every_page_fits_a_phone() {
    let Desk {
        net: _net,
        mut cx,
        route,
        ..
    } = {
        let mut desk = Desk::with_a_mail_open();
        desk.opens(ENDING);
        desk.comes_to(MINAS, 2, MAIL);
        approves(&mut desk, booked());
        desk
    };
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    sweep(&mut cx, |cx| {
        let pages = [
            "",
            "archive",
            "1",
            "1/archive",
            "1/1",
            "1/new",
            "1/people",
            "1/apps/example/bookings",
            "manage",
            "manage/1",
            "manage/1/apps/example/bookings",
            "add",
            "2",
            "3",
            "3/2",
        ];
        for page in pages {
            route.send(page.to_owned());
            cx.run_until_parked();
        }
        route.send("1/1".to_owned());
        cx.run_until_parked();
        for press in ["email-show-formats", "proof-1"] {
            cx.simulate_click(press);
            cx.run_until_parked();
        }
        for over in ["email-search-open", "email-page-open"] {
            route.send(String::new());
            cx.run_until_parked();
            cx.simulate_click(over);
            cx.run_until_parked();
        }
    });
}

#[test]
fn whoever_only_reads_is_told_so_and_led_to_no_account() {
    let net = network();
    let mut cx = TestAppContext::new();
    let host = cx.host();
    net.back(&host);
    cx.open::<Email>();
    host.stream::<HostSession>().send(Session {
        chain_id: net.chain_id(),
        connected: true,
        ..Session::default()
    });
    host.stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.has_text("You can only read here."), "{:?}", cx.texts());
    assert!(cx.find("email-nobody-account").is_none());
}

#[test]
fn a_link_that_names_nothing_of_email_says_so_until_the_reader_goes_on() {
    for touch in [false, true] {
        let mut desk = Desk::open();
        desk.cx.simulate_touch(touch);
        desk.cx.simulate_link_to_nothing("nowhere");
        desk.clicks("email-add");
        assert!(
            desk.cx.find(design::OPENS_NOTHING).is_none(),
            "touch {touch}"
        );
    }
}

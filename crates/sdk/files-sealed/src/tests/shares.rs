//! Settings shared across an account's devices go on where one part of them cannot: a folder whose
//! key no device holds is started again with what this device had, an item that does not open is
//! passed over and read once it does, and so is a request nobody here can answer.
use std::collections::BTreeMap;

use abi::open::Open;
use files::delivery::{Admission, Recipient, Request};
use files::{Query, Reply};
use view::methods::{ChainHeads, Head, Query as Ask, refusal};

use super::*;

impl Laptop {
    fn opens(&mut self, seat: Option<Seat>) {
        self.cx.update(&self.desk, |view, _, cx| {
            let fields = vec![settings::children("desk/", Kind::Text)];
            Shared::open(view, PROGRAM, fields, seat, cx).unwrap();
        });
    }

    fn follows(&mut self) {
        self.opens(Some(self.seat.clone()));
        self.turn();
    }

    fn writes(&mut self, write: Write, items: &[(&str, Option<&str>)]) {
        let items = items.iter().map(|(key, value)| {
            let value = value.map(|value| settings::encode(&value.to_owned()));
            ((*key).to_owned(), value)
        });
        let items = items.collect();
        self.cx.update(&self.desk, |view, _, cx| {
            Shared::edit(view, write, items, cx).unwrap();
        });
    }

    fn sets(&mut self, items: &[(&str, &str)]) {
        let items: Vec<_> = items
            .iter()
            .map(|(key, value)| (*key, Some(*value)))
            .collect();
        self.writes(Write::Edit, &items);
        self.turn();
    }

    fn clears(&mut self, key: &str) {
        self.writes(Write::Edit, &[(key, None)]);
        self.turn();
    }

    fn shows(&mut self) -> BTreeMap<String, String> {
        (self.cx).update(&self.desk, |view, _, _| {
            let keys = view.shared.keys("desk/").into_iter();
            keys.filter_map(|key| Some((key.clone(), view.shared.value(&key)?)))
                .collect()
        })
    }

    fn reads(&mut self, key: &str) -> Option<String> {
        (self.cx).update(&self.desk, |view, _, _| view.shared.value(key))
    }

    fn standing(&mut self) -> (bool, bool) {
        (self.cx).update(&self.desk, |view, _, _| {
            (view.held, view.shared.started_again())
        })
    }
}

fn folder(net: &Network) -> files::delivery::State {
    let asked = Query::ProgramPersonalOf {
        account: net.me(),
        program: PROGRAM.into(),
    };
    match net.query(files::PROGRAM, &asked) {
        Ok(Reply::PersonalFolder(Some(state))) => state,
        other => panic!("the settings folder: {other:?}"),
    }
}

fn some(value: &str) -> Option<String> {
    Some(value.to_owned())
}

fn desk(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
    let rows = rows.iter();
    rows.map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn settle(net: &Network, devices: &mut [&mut Laptop]) {
    loop {
        let before = net.height();
        for device in devices.iter_mut() {
            device.turn();
        }
        if net.height() == before {
            return;
        }
    }
}

fn batches_from(net: &Network, device: &Laptop) -> u64 {
    let key = device.seat.signer.clone();
    let asked = identity_contract::Query::Generation { key };
    let generation = match net.query(identity_contract::PROGRAM, &asked) {
        Ok(identity_contract::Reply::Generation(generation)) => generation,
        other => panic!("the generation of a key: {other:?}"),
    };
    let asked = Query::PersonalApplied {
        path: folder(net).folder,
        device: Admission {
            signer: device.seat.signer.clone(),
            generation,
        },
    };
    match net.query(files::PROGRAM, &asked) {
        Ok(Reply::PersonalApplied(sequence)) => sequence,
        other => panic!("the batches of a device: {other:?}"),
    }
}

fn a_desktop_with(net: &Network, rows: &[(&str, &str)]) -> Laptop {
    let mut desktop = Laptop::new(net);
    desktop.follows();
    desktop.sets(rows);
    settle(net, &mut [&mut desktop]);
    desktop
}

fn a_phone_beside(net: &Network) -> Laptop {
    Laptop::signing_with(net, net.another_key(net.me()))
}

#[test]
fn a_phone_that_joins_shows_the_desk_the_desktop_tidied_and_adds_nothing_of_its_own_to_it() {
    let net = network();
    let mut desktop = a_desktop_with(
        &net,
        &[
            ("desk/plan", "Mondays"),
            ("desk/reading", "Middlemarch"),
            ("desk/walk", "the river"),
        ],
    );
    desktop.clears("desk/walk");
    let tidied = desk(&[("desk/plan", "Mondays"), ("desk/reading", "Middlemarch")]);
    assert_eq!(desktop.shows(), tidied);

    let mut phone = a_phone_beside(&net);
    phone.opens(None);
    phone.writes(
        Write::Offer,
        &[("desk/old", Some("an earlier build's row"))],
    );
    phone.sets(&[
        ("desk/plan", "a draft"),
        ("desk/walk", "the hills"),
        ("desk/push", "a notice"),
    ]);
    phone.follows();
    assert_eq!(phone.standing(), (false, false), "it waits for the key");
    phone.sets(&[("desk/launch", "a room opened while it waited")]);
    settle(&net, &mut [&mut desktop, &mut phone]);

    assert_eq!(phone.standing(), (true, false), "{:?}", phone.lines());
    assert_eq!(phone.shows(), tidied);
    assert_eq!(desktop.shows(), tidied);
    assert_eq!(batches_from(&net, &phone), 0);

    let mut phone = phone.reopened();
    phone.opens(Some(phone.seat.clone()));
    phone.writes(
        Write::Offer,
        &[("desk/old", Some("an earlier build's row"))],
    );
    settle(&net, &mut [&mut phone, &mut desktop]);
    assert_eq!(phone.shows(), tidied);
    assert_eq!(desktop.shows(), tidied);
}

#[test]
fn a_pass_draws_the_view_only_where_it_moved_what_the_view_reads() {
    let net = network();
    let mut laptop = a_desktop_with(&net, &[("desk/a", "one")]);
    let drawn = laptop.cx.renders();
    laptop.writes(
        Write::Offer,
        &[("desk/a", Some("kept by an earlier build"))],
    );
    laptop.turn();
    assert_eq!(laptop.reads("desk/a"), some("one"));
    assert_eq!(laptop.cx.renders(), drawn, "the pass moved nothing");

    let mut phone = a_phone_beside(&net);
    phone.follows();
    settle(&net, &mut [&mut laptop, &mut phone]);
    let drawn = laptop.cx.renders();
    phone.sets(&[("desk/a", "two")]);
    settle(&net, &mut [&mut phone, &mut laptop]);
    assert_eq!(laptop.reads("desk/a"), some("two"));
    assert!(laptop.cx.renders() > drawn, "the phone's value is drawn");
}

#[test]
fn a_change_on_either_device_reaches_the_other_even_one_that_was_closed_meanwhile() {
    let net = network();
    let mut desktop = a_desktop_with(
        &net,
        &[("desk/plan", "Mondays"), ("desk/reading", "Middlemarch")],
    );
    let mut phone = a_phone_beside(&net);
    phone.follows();
    settle(&net, &mut [&mut desktop, &mut phone]);

    phone.sets(&[("desk/plan", "Fridays"), ("desk/walk", "the river")]);
    phone.clears("desk/reading");
    settle(&net, &mut [&mut desktop, &mut phone]);
    let both = desk(&[("desk/plan", "Fridays"), ("desk/walk", "the river")]);
    assert_eq!(desktop.shows(), both);
    assert_eq!(phone.shows(), both);

    desktop.sets(&[("desk/plan", "Sundays"), ("desk/post", "a letter")]);
    let mut phone = phone.reopened();
    phone.opens(Some(phone.seat.clone()));
    let made_up = [
        ("desk/post", Some("made up here")),
        ("desk/reading", Some("made up here")),
    ];
    phone.writes(Write::Add, &made_up);
    phone.writes(Write::Edit, &[("desk/walk", Some("the hills"))]);
    settle(&net, &mut [&mut phone, &mut desktop]);
    let both = desk(&[
        ("desk/plan", "Sundays"),
        ("desk/post", "a letter"),
        ("desk/reading", "made up here"),
        ("desk/walk", "the hills"),
    ]);
    assert_eq!(phone.shows(), both);
    assert_eq!(desktop.shows(), both);
}

#[test]
fn a_device_closed_over_and_over_while_it_receives_goes_on_from_the_page_it_kept() {
    const ROWS: usize = 450;
    const ASKS_BEFORE_IT_IS_CLOSED: usize = 12;
    const OPENINGS: usize = 10;
    let net = network();
    let rows: Vec<String> = (0..ROWS).map(|row| format!("desk/{row}")).collect();
    let rows: Vec<_> = rows.iter().map(|row| (row.as_str(), "a row")).collect();
    let mut desktop = a_desktop_with(&net, &rows);
    let mut phone = a_phone_beside(&net);
    phone.follows();
    desktop.turn();
    drop(desktop);

    let mut shown = vec![phone.shows().len()];
    for _ in 0..OPENINGS {
        phone = phone.reopened();
        let (chain, asks) = (net.clone(), Cell::new(0));
        (phone.cx.host()).handle_or_hold::<Ask<files::Files>>(move |query| {
            asks.set(asks.get() + 1);
            let is_open = asks.get() <= ASKS_BEFORE_IT_IS_CLOSED;
            is_open.then(|| chain.query(files::PROGRAM, &query))
        });
        phone.follows();
        shown.push(phone.shows().len());
        if shown.last() == Some(&ROWS) {
            break;
        }
    }
    assert_eq!(shown.last(), Some(&ROWS), "rows at each opening: {shown:?}");
    assert!(shown.len() > 2, "it was closed midway: {shown:?}");
    assert_eq!(phone.shows(), desk(&rows));
}

struct Node {
    is_away: Rc<Cell<bool>>,
    refuses: Rc<Cell<bool>>,
    leaves_after_a_page: Rc<Cell<bool>>,
}

impl Node {
    fn of(net: &Network, device: &Laptop) -> Self {
        let node = Self {
            is_away: Rc::default(),
            refuses: Rc::default(),
            leaves_after_a_page: Rc::default(),
        };
        let (away, leaves) = (node.is_away.clone(), node.leaves_after_a_page.clone());
        let (chain, refuses) = (net.clone(), node.refuses.clone());
        (device.cx.host()).handle::<Ask<files::Files>>(move |query| {
            if away.get() {
                return Err(Error::new(refusal::NODE_FAILED, "the node is out of reach"));
            }
            let is_a_page = matches!(query, Query::PersonalContents { .. });
            let is_its_last = is_a_page && leaves.replace(false);
            if is_its_last {
                away.set(true);
            }
            let is_refused = is_a_page && refuses.get();
            if is_refused {
                return Err(Error::new("unauthorized", "not this device's to read"));
            }
            chain.query(files::PROGRAM, &query)
        });
        node
    }
}

impl Laptop {
    fn abreast(&mut self) -> Abreast {
        (self.cx).update(&self.desk, |view, _, _| view.shared.abreast())
    }

    fn hears_blocks(&mut self, heights: std::ops::Range<u64>) {
        for height in heights {
            let head = Head {
                height,
                time: height,
                id: [0; 32],
            };
            self.cx.host().stream::<ChainHeads>().send(head);
            self.turn();
        }
    }
}

#[test]
fn a_device_whose_node_goes_away_while_it_receives_goes_on_at_a_block_after_it_is_back() {
    const ROWS: usize = 450;
    let net = network();
    let rows: Vec<String> = (0..ROWS).map(|row| format!("desk/{row}")).collect();
    let rows: Vec<_> = rows.iter().map(|row| (row.as_str(), "a row")).collect();
    let mut desktop = a_desktop_with(&net, &rows);
    let mut phone = a_phone_beside(&net);
    let node = Node::of(&net, &phone);
    node.leaves_after_a_page.set(true);
    phone.follows();
    settle(&net, &mut [&mut desktop, &mut phone]);
    let received = phone.shows().len();
    assert!(node.is_away.get(), "it left as the phone received");
    assert!((1..ROWS).contains(&received), "{received} rows");

    phone.hears_blocks(1..4);
    assert_eq!(phone.shows().len(), received, "nobody answers yet");
    node.is_away.set(false);
    phone.turn();
    assert_eq!(phone.shows().len(), received, "nothing told it so yet");
    phone.hears_blocks(4..5);
    assert_eq!(phone.shows(), desk(&rows));
}

#[test]
fn a_device_says_how_far_behind_the_others_it_is_and_nothing_once_it_is_not() {
    const ROWS: usize = 450;
    let net = network();
    let rows: Vec<String> = (0..ROWS).map(|row| format!("desk/{row}")).collect();
    let rows: Vec<_> = rows.iter().map(|row| (row.as_str(), "a row")).collect();
    let mut desktop = a_desktop_with(&net, &rows);
    assert_eq!(desktop.abreast(), Abreast::InStep);
    let mut phone = a_phone_beside(&net);
    let node = Node::of(&net, &phone);
    phone.follows();
    assert_eq!(phone.abreast(), Abreast::WaitsForAKey);
    node.leaves_after_a_page.set(true);
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.abreast(), Abreast::Receiving, "midway, and cut off");
    node.is_away.set(false);
    phone.hears_blocks(1..3);
    assert_eq!(phone.abreast(), Abreast::InStep);

    node.refuses.set(true);
    desktop.sets(&[("desk/walk", "the river")]);
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.abreast(), Abreast::Refused);
    assert!(phone.logged("not this device's to read"));
    let tries_again = |phone: &mut Laptop| {
        phone.cx.update(&phone.desk, |view, _, cx| {
            Shared::try_again(view, cx);
        });
        phone.turn();
    };
    tries_again(&mut phone);
    assert_eq!(phone.abreast(), Abreast::Refused);
    node.refuses.set(false);
    tries_again(&mut phone);
    assert_eq!(phone.abreast(), Abreast::InStep);
    assert_eq!(phone.reads("desk/walk"), some("the river"));
}

#[test]
fn a_device_opened_with_no_node_in_reach_starts_its_settings_at_a_block() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    let node = Node::of(&net, &laptop);
    node.is_away.set(true);
    laptop.follows();
    node.is_away.set(false);
    laptop.turn();
    assert_eq!(laptop.standing(), (false, false));
    laptop.hears_blocks(1..3);
    assert_eq!(laptop.standing(), (true, false));
}

#[test]
fn what_an_earlier_build_kept_here_is_shared_by_the_first_device_of_the_account() {
    let net = network();
    let mut desktop = Laptop::new(&net);
    desktop.opens(Some(desktop.seat.clone()));
    let kept = [
        ("desk/plan", Some("Mondays")),
        ("desk/walk", Some("the river")),
    ];
    desktop.writes(Write::Offer, &kept);
    settle(&net, &mut [&mut desktop]);
    let mut phone = a_phone_beside(&net);
    phone.follows();
    settle(&net, &mut [&mut desktop, &mut phone]);
    let both = desk(&[("desk/plan", "Mondays"), ("desk/walk", "the river")]);
    assert_eq!(desktop.shows(), both);
    assert_eq!(phone.shows(), both);
}

#[test]
fn settings_whose_key_no_device_holds_start_again_with_what_this_device_had() {
    let net = network();
    let mut lost = Laptop::new(&net);
    lost.follows();
    lost.sets(&[("desk/reading", "The Overstory")]);
    assert_eq!(lost.standing(), (true, false));
    let first = folder(&net).personal.verifier;

    let mut laptop = Laptop::new(&net);
    laptop.cx.update(&laptop.desk, |view, _, cx| {
        let value = settings::encode(&"Mondays".to_owned());
        let items = vec![("desk/plan".to_owned(), Some(value))];
        let fields = vec![settings::children("desk/", Kind::Text)];
        Shared::open(view, PROGRAM, fields, None, cx).unwrap();
        Shared::edit(view, Write::Edit, items, cx).unwrap();
    });
    laptop.cx.run_until_parked();
    laptop.follows();
    assert_eq!(laptop.standing(), (true, true), "{:?}", laptop.lines());
    assert_ne!(folder(&net).personal.verifier, first);
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    assert_eq!(laptop.reads("desk/reading"), None);
    laptop.sets(&[("desk/reading", "Middlemarch")]);
    laptop.follows();
    assert_eq!(
        laptop.standing(),
        (true, true),
        "said until the person has read it"
    );
    laptop.cx.update(&laptop.desk, |view, _, cx| {
        Shared::heard_started_again(view, cx);
    });
    laptop.follows();
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/reading"), some("Middlemarch"));
}

#[test]
fn settings_go_on_on_a_device_that_changed_its_signing_key() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays")]);
    let first = folder(&net).personal;
    laptop.seat.signer = net.move_key(net.me());
    laptop.follows();
    assert_eq!(laptop.standing(), (true, false), "{:?}", laptop.lines());
    let now = folder(&net);
    assert_eq!(now.personal.epoch, first.epoch + 1, "its key was replaced");
    assert!(!now.rotation_needed);
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    laptop.sets(&[("desk/reading", "Middlemarch")]);
    laptop.follows();
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/reading"), some("Middlemarch"));
}

#[test]
fn a_setting_that_does_not_open_is_passed_over_and_read_once_it_does() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    let broken = Rc::new(RefCell::new(None::<String>));
    let (chain, breaks) = (net.clone(), broken.clone());
    laptop.cx.host().handle::<Ask<files::Files>>(move |query| {
        let mut reply = chain.query(files::PROGRAM, &query)?;
        let entries = match &mut reply {
            Reply::PersonalContents(page) => &mut page.items,
            _ => return Ok(reply),
        };
        let mut breaks = breaks.borrow_mut();
        for item in entries {
            let mut row = item.read().unwrap();
            let path = breaks.get_or_insert_with(|| row.path.clone());
            let Some(entry) = row.entry.as_mut().filter(|_| *path == row.path) else {
                continue;
            };
            entry.meta.insert(files::sealed::WRAP.into(), "00".into());
            *item = Open::from(row);
        }
        Ok(reply)
    });
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays"), ("desk/reading", "Middlemarch")]);
    let read = [laptop.reads("desk/plan"), laptop.reads("desk/reading")];
    let missing = read.iter().filter(|value| value.is_none()).count();
    assert_eq!(missing, 1, "{read:?}");
    let path = broken.borrow().clone().expect("a row was broken");
    assert!(laptop.logged(&path), "{:?}", laptop.lines());
    laptop.sets(&[("desk/walk", "the river")]);
    assert_eq!(laptop.reads("desk/walk"), some("the river"));

    laptop.follows();
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    assert_eq!(laptop.reads("desk/reading"), some("Middlemarch"));
}

#[test]
fn a_request_nobody_here_can_answer_stops_nothing_else() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    let (chain, account) = (net.clone(), net.me());
    laptop.cx.host().handle::<Ask<files::Files>>(move |query| {
        let mut reply = chain.query(files::PROGRAM, &query)?;
        let (Query::FolderRequests { path, epoch, .. }, Reply::FolderRequests(page)) =
            (&query, &mut reply)
        else {
            return Ok(reply);
        };
        page.items.push(Request {
            folder: path.clone(),
            epoch: *epoch,
            account,
            device: Admission {
                signer: vec![7; 32],
                generation: 0,
            },
            recipient: Recipient {
                kind: "ML-KEM-2048".into(),
                public_key: vec![1, 2, 3],
            },
        });
        Ok(reply)
    });
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays")]);
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    assert!(laptop.logged("the request of 0707"), "{:?}", laptop.lines());
}

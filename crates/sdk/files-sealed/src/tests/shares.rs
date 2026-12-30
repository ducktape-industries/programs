//! Settings shared across an account's devices go on where one part of them cannot: a folder whose
//! key no device holds, an item that does not open, a Files that does not know what a pass asks. What
//! a person changes is on the device whatever Files does, and no pass that ends writes over it.
use std::collections::BTreeMap;

use abi::open::Open;
use files::delivery::{Admission, Recipient, Request};
use files::{Query, Reply};
use view::methods::{
    self, ChainHeads, Head, HostMethods, Hosted, Method, OpPut, Query as Ask, StoreChanges,
    StoreGet, StoreSet, StoreTurn, refusal,
};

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
fn new_code_shows_the_settings_before_it_reads_what_the_device_keeps_and_sends_none_of_them_again()
{
    let net = network();
    let mut desktop = a_desktop_with(&net, &[("desk/a", "1"), ("desk/b", "2")]);
    desktop.clears("desk/b");
    settle(&net, &mut [&mut desktop]);
    let (stood, sent) = (desk(&[("desk/a", "1")]), batches_from(&net, &desktop));
    assert_eq!(desktop.shows(), stood);

    desktop.runs_new_code();
    assert_eq!(desktop.shows(), stood);
    let is_read = (desktop.cx).update(&desktop.desk, |view, _, _| view.shared.loaded());
    assert!(!is_read, "nothing is written from what new code was handed");

    desktop.follows();
    settle(&net, &mut [&mut desktop]);
    assert_eq!(desktop.shows(), stood);
    assert_eq!(batches_from(&net, &desktop), sent);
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
    files_is_old: Rc<Cell<bool>>,
    leaves_after_a_page: Rc<Cell<bool>>,
}

impl Node {
    fn of(net: &Network, device: &Laptop) -> Self {
        let node = Self {
            is_away: Rc::default(),
            refuses: Rc::default(),
            files_is_old: Rc::default(),
            leaves_after_a_page: Rc::default(),
        };
        let (away, leaves) = (node.is_away.clone(), node.leaves_after_a_page.clone());
        let (chain, refuses) = (net.clone(), node.refuses.clone());
        let files_is_old = node.files_is_old.clone();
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
            let is_newer = matches!(
                query,
                Query::Homes { .. } | Query::FolderHolders { .. } | Query::PersonalContents { .. }
            );
            if is_newer && files_is_old.get() {
                let unknown = "files: Query did not decode: unexpected variant";
                return Err(Error::new(error::code::INVALID_INPUT, unknown));
            }
            chain.query(files::PROGRAM, &query)
        });
        let files_is_old = node.files_is_old.clone();
        (device.cx.host()).handle::<Ask<programs_contract::Contract>>(move |query| {
            let programs_contract::Query::Program(program) = query else {
                panic!("settings ask programs {query:?}");
            };
            let entry = programs_contract::Entry {
                program,
                code: files::BlobId::Sha256([u8::from(files_is_old.get()); 32]),
                params: Vec::new(),
            };
            let entry = Some(entry);
            Ok(programs_contract::Reply::Program { height: 1, entry })
        });
        node
    }

    fn runs_a_newer_files(&self, device: &mut Laptop) {
        self.files_is_old.set(false);
        let told = device.cx.host().stand::<programs_contract::Contract>();
        assert!(!told.moved().is_empty(), "the device asks which Files runs");
        device.turn();
    }
}

impl Laptop {
    fn abreast(&mut self) -> Abreast {
        (self.cx).update(&self.desk, |view, _, _| view.shared.abreast())
    }

    fn refusal(&mut self) -> Option<Refusal> {
        (self.cx).update(&self.desk, |view, _, _| view.shared.refusal().cloned())
    }

    fn is_beside(&mut self, others: &[&[u8]]) {
        use identity_contract::{Contract, Device, DeviceKind, PageResponse, Reply};
        let account = self.seat.account;
        let device = |key: &[u8]| Device {
            account,
            key: key.to_vec(),
            kind: DeviceKind::Person,
            entries: Vec::new(),
        };
        let own = std::iter::once(self.seat.signer.as_slice());
        let items: Vec<Device> = own.chain(others.iter().copied()).map(device).collect();
        let chain = self.net.clone();
        (self.cx.host()).handle::<Ask<Contract>>(move |query| {
            if !matches!(query, identity_contract::Query::Devices { .. }) {
                return chain.query(identity_contract::PROGRAM, &query);
            }
            Ok(Reply::Devices(PageResponse {
                height: 1,
                items: items.clone(),
                next: None,
            }))
        });
        self.cx.host().stand::<Contract>().moved();
        self.turn();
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
    let refusal = Refusal {
        why: Error::new("unauthorized", "not this device's to read"),
        is_kept: true,
    };
    assert_eq!(phone.refusal(), Some(refusal));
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
    assert_eq!(phone.refusal(), None);
    assert_eq!(phone.reads("desk/walk"), some("the river"));
}

#[test]
fn settings_beside_a_files_too_old_to_share_them_stay_on_the_device_until_a_newer_one_runs() {
    let rows = [("desk/plan", "Mondays"), ("desk/walk", "the river")];
    for has_a_folder in [false, true] {
        let net = network();
        let mut laptop = match has_a_folder {
            true => a_desktop_with(&net, &rows[..1]).reopened(),
            false => Laptop::new(&net),
        };
        let node = Node::of(&net, &laptop);
        node.files_is_old.set(true);
        laptop.is_beside(&[]);
        laptop.follows();
        laptop.sets(&rows);
        assert_eq!(laptop.abreast(), Abreast::InStep, "it is alone");

        let mut laptop = laptop.reopened();
        let node = Node::of(&net, &laptop);
        node.files_is_old.set(true);
        laptop.is_beside(&[]);
        laptop.follows();
        assert_eq!(laptop.shows(), desk(&rows), "kept on the device");
        assert_eq!(laptop.abreast(), Abreast::InStep);
        laptop.is_beside(&[b"a phone"]);
        assert_eq!(laptop.abreast(), Abreast::OnItsOwn);
        assert_eq!(laptop.refusal(), None);

        node.runs_a_newer_files(&mut laptop);
        assert_eq!(laptop.abreast(), Abreast::InStep);
        let mut phone = a_phone_beside(&net);
        phone.follows();
        settle(&net, &mut [&mut laptop, &mut phone]);
        assert_eq!(phone.shows(), desk(&rows));
    }
}

#[test]
fn what_this_device_refuses_is_no_word_of_files_and_is_not_said_to_be_kept() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    let keeps_nothing = || Error::new(error::code::UNSUPPORTED, "this device keeps nothing");
    laptop
        .cx
        .host()
        .handle::<StoreGet>(move |_| Err(keeps_nothing()));
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays")]);
    assert_eq!(laptop.abreast(), Abreast::Refused);
    let refusal = Refusal {
        why: keeps_nothing(),
        is_kept: false,
    };
    assert_eq!(laptop.refusal(), Some(refusal));
}

#[test]
fn a_change_the_device_cannot_keep_is_said_not_to_be_kept_until_it_is() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    laptop.cx.host().never::<Ask<files::Files>>();
    laptop.follows();
    let full = || Error::new(refusal::HOST_FAULT, "the disk is full");
    let is_full = Rc::new(Cell::new(true));
    let finds_it_full = is_full.clone();
    (laptop.cx.host()).handle::<StoreSet>(move |_| match finds_it_full.get() {
        true => Err(full()),
        false => Ok(()),
    });
    laptop.sets(&[("desk/plan", "Mondays")]);
    let refusal = Refusal {
        why: full(),
        is_kept: false,
    };
    assert_eq!(laptop.refusal(), Some(refusal));
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));

    is_full.set(false);
    laptop.sets(&[("desk/walk", "the river")]);
    assert_eq!(laptop.refusal(), None);
    let both = desk(&[("desk/plan", "Mondays"), ("desk/walk", "the river")]);
    assert_eq!(laptop.shows(), both);
}

#[test]
fn a_change_made_while_nothing_answers_is_on_the_device_for_the_next_opening() {
    let never_answers: [fn(&Laptop); 2] = [
        |laptop| laptop.cx.host().never::<Ask<files::Files>>(),
        |laptop| laptop.cx.host().never::<OpPut>(),
    ];
    for is_left_without_an_answer in never_answers {
        let net = network();
        let mut laptop = Laptop::new(&net);
        is_left_without_an_answer(&laptop);
        laptop.follows();
        laptop.sets(&[("desk/plan", "Mondays")]);
        laptop.sets(&[("desk/walk", "the river")]);
        let mut window_beside = Laptop::new(&net);
        (window_beside.cx.host()).share_store(&laptop.cx.host());
        window_beside.follows();
        window_beside.sets(&[("desk/reading", "Middlemarch")]);
        drop(window_beside);

        let mut laptop = laptop.reopened();
        laptop.cx.host().never::<Ask<files::Files>>();
        laptop.follows();
        let every_change = desk(&[
            ("desk/plan", "Mondays"),
            ("desk/reading", "Middlemarch"),
            ("desk/walk", "the river"),
        ]);
        assert_eq!(laptop.shows(), every_change);
    }
}

#[test]
fn a_pass_writes_over_nothing_that_was_kept_while_it_went_on() {
    for instances_take_turns in [true, false] {
        let net = network();
        let mut desktop = Laptop::new(&net);
        if !instances_take_turns {
            desktop.cx.host().handle::<HostMethods>(|()| {
                let kinds = methods::ALL.iter().filter(|kind| **kind != StoreTurn::KIND);
                Ok(Hosted {
                    level: view::wire::WIRE_LEVEL,
                    kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
                })
            });
        }
        desktop.follows();
        desktop.sets(&[("desk/plan", "Mondays")]);
        settle(&net, &mut [&mut desktop]);
        let mut phone = a_phone_beside(&net);
        phone.follows();
        settle(&net, &mut [&mut desktop, &mut phone]);
        phone.sets(&[("desk/plan", "Fridays")]);

        let is_slow = Rc::new(Cell::new(true));
        let (chain, slow) = (net.clone(), is_slow.clone());
        (desktop.cx.host()).handle_or_hold::<Ask<files::Files>>(move |query| {
            let waits = slow.get() && matches!(query, Query::PersonalContents { .. });
            (!waits).then(|| chain.query(files::PROGRAM, &query))
        });
        desktop.sets(&[("desk/walk", "the river")]);
        desktop.sets(&[("desk/reading", "Middlemarch")]);
        desktop.writes(Write::Edit, &[("desk/post", Some("a letter"))]);
        is_slow.set(false);
        desktop.cx.host().answer_held::<Ask<files::Files>>();
        settle(&net, &mut [&mut desktop, &mut phone]);
        let every_change = desk(&[
            ("desk/plan", "Fridays"),
            ("desk/post", "a letter"),
            ("desk/reading", "Middlemarch"),
            ("desk/walk", "the river"),
        ]);
        assert_eq!(desktop.shows(), every_change);
        assert_eq!(phone.shows(), every_change);
        let sent = batches_from(&net, &desktop);
        assert_eq!(sent, 2, "its first row, then every change at once");

        let mut desktop = desktop.reopened();
        desktop.cx.host().never::<Ask<files::Files>>();
        desktop.follows();
        assert_eq!(desktop.shows(), every_change);
    }
}

#[test]
fn what_one_view_keeps_shows_in_another_on_the_device_while_files_has_yet_to_answer_either() {
    for has_an_account in [true, false] {
        let net = network();
        let mut slot = Laptop::new(&net);
        let mut pane = Laptop::new(&net);
        pane.cx.host().share_store(&slot.cx.host());
        for view in [&mut slot, &mut pane] {
            view.opens(has_an_account.then(|| view.seat.clone()));
            view.turn();
        }
        assert_eq!(pane.shows(), desk(&[]));
        for view in [&slot, &pane] {
            view.cx.host().never::<Ask<files::Files>>();
        }
        slot.sets(&[("desk/plan", "Mondays")]);
        let told = pane.cx.host().stream::<StoreChanges>();
        told.send("files-settings/values".to_owned());
        pane.turn();
        assert_eq!(pane.shows(), desk(&[("desk/plan", "Mondays")]));

        pane.sets(&[("desk/walk", "the river")]);
        told.send("files-settings/values".to_owned());
        pane.turn();
        let both = desk(&[("desk/plan", "Mondays"), ("desk/walk", "the river")]);
        assert_eq!(pane.shows(), both, "its own edit stands over what it reads");
    }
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
    assert_eq!(laptop.standing(), (false, false), "somebody may answer");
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

/// Both go on in turn with nobody looking, until each has settled. Answers what stands by then.
fn both_go_on(net: &Network, first: &mut Laptop, copy: &mut Laptop) -> u64 {
    for _ in 0..5 {
        first.turn();
        copy.turn();
    }
    net.height()
}

#[test]
fn settings_an_app_on_a_copy_of_this_computer_holds_are_handed_over_and_kept() {
    let net = network();
    let mut first = a_desktop_with(&net, &[("desk/plan", "Mondays")]);
    let stood = folder(&net).personal.verifier;
    let mut copy = Laptop::new(&net);
    copy.follows();
    assert_eq!(
        copy.standing(),
        (false, false),
        "it asks, and takes nothing"
    );
    assert_eq!(copy.abreast(), Abreast::WaitsForACopy);
    assert_eq!(folder(&net).personal.verifier, stood);

    let height = both_go_on(&net, &mut first, &mut copy);
    assert_eq!(both_go_on(&net, &mut first, &mut copy), height);
    assert_eq!(folder(&net).personal.verifier, stood);
    for app in [&mut first, &mut copy] {
        assert_eq!(app.standing(), (true, false), "{:?}", app.lines());
        assert_eq!(app.reads("desk/plan"), some("Mondays"));
    }
}

#[test]
fn a_window_that_looked_before_the_one_beside_it_asked_starts_nothing_over() {
    let net = network();
    a_desktop_with(&net, &[("desk/plan", "Mondays")]);
    let stood = folder(&net).personal.verifier;
    let mut window = Laptop::new(&net);
    let is_slow = Rc::new(Cell::new(true));
    let (chain, slow) = (net.clone(), is_slow.clone());
    (window.cx.host()).handle_or_hold::<Ask<files::Files>>(move |query| {
        let waits = slow.get() && matches!(query, Query::FolderHolders { .. });
        (!waits).then(|| chain.query(files::PROGRAM, &query))
    });
    window.follows();
    Laptop::new(&net).follows();

    is_slow.set(false);
    window.cx.host().answer_held::<Ask<files::Files>>();
    window.turn();
    assert_eq!(window.abreast(), Abreast::WaitsForACopy);
    assert_eq!(folder(&net).personal.verifier, stood);
}

#[test]
fn settings_nobody_hands_over_start_over_at_the_next_opening_once() {
    let net = network();
    let mut first = a_desktop_with(&net, &[("desk/plan", "Mondays")]);
    let stood = folder(&net).personal.verifier;
    let mut copy = Laptop::new(&net);
    copy.follows();
    copy.turn();
    assert_eq!(folder(&net).personal.verifier, stood, "nobody looks");
    copy.follows();
    assert_eq!(copy.standing(), (true, true), "opened again, unanswered");
    let started = folder(&net).personal.verifier;
    assert_ne!(started, stood);

    let height = both_go_on(&net, &mut first, &mut copy);
    assert_eq!(both_go_on(&net, &mut first, &mut copy), height);
    assert_eq!(folder(&net).personal.verifier, started);
    assert!(copy.standing().0, "{:?}", copy.lines());
    assert!(first.standing().0, "the copy gave it the key");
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

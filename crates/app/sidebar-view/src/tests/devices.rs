//! Desk on a person's two devices, over the rig's real files, ownership and identity: what a second
//! device shows once it joins, and that a row taken off on one stays off the other.
use std::cell::{Cell, RefCell};

use attribution::{Attribution, Kind, Notice, PageResponse, Strength};
use rig::Network;
use view::methods::{HostRandom, HostSession, WatchSlotUnread, WatchSlotWindows};
use view::prelude::Entity;

use super::*;

type Notices = Rc<RefCell<Vec<Notice>>>;

struct Device {
    net: Network,
    signer: Vec<u8>,
    cx: TestAppContext,
    sidebar: Entity<Sidebar>,
    openings: Openings,
}

impl Device {
    fn opens(
        net: &Network,
        signer: Vec<u8>,
        notices: Option<&Notices>,
        store: &TestAppContext,
    ) -> Self {
        net.sign_with(&signer);
        let mut cx = TestAppContext::new();
        cx.host().share_store(&store.host());
        net.back(&cx.host());
        shared(&cx, &Rc::new(Tree::default()));
        network_running(&cx, &[]);
        let drawn = Cell::new(signer[0]);
        cx.host().handle::<HostRandom>(move |n| {
            drawn.set(drawn.get().wrapping_add(1));
            Ok(vec![drawn.get(); n as usize])
        });
        let told = notices.cloned();
        (cx.host()).handle_or_hold::<Asked<Attribution>>(move |query| {
            let told = told.as_ref()?.borrow();
            Some(Ok(answer(&told, query)))
        });
        let session = cx.host().stream::<HostSession>();
        let slot_windows = cx.host().stream::<WatchSlotWindows>();
        let centre = cx.host().stream::<WatchSlotUnread>();
        let openings = openings(&cx);
        let sidebar = cx.open::<Sidebar>();
        cx.run_until_parked();
        session.send(net.session());
        slot_windows.send(filer_here());
        centre.send(unread(&[]));
        let mut device = Self {
            net: net.clone(),
            signer,
            cx,
            sidebar,
            openings,
        };
        device.turn();
        device
    }

    fn turn(&mut self) {
        self.net.sign_with(&self.signer);
        self.cx.run_until_parked();
    }

    fn opened(&mut self, room: &str) {
        let showing = opened(0, "chat", room, &format!("#{room}"));
        self.openings.send(showing);
        self.turn();
    }

    fn removes(&mut self, program: &str, item: &str) {
        self.net.sign_with(&self.signer);
        let key = open_key(program, item);
        self.cx.simulate_click(&format!("remove-{key}"));
        self.turn();
    }

    fn stars(&mut self, room: &str) {
        self.net.sign_with(&self.signer);
        let key = open_key("chat", room);
        self.cx.simulate_click(&format!("star-{key}"));
        self.turn();
    }

    fn tidies_into(&mut self, group: &str, room: &str) {
        self.net.sign_with(&self.signer);
        let answer = format!(r#"{{"groups": [{{"name": "{group}", "rows": [1]}}]}}"#);
        let tidy: crate::tidy::Answer = serde_json::from_str(&answer).unwrap();
        let sent = vec![open_key("chat", room)];
        self.cx.update(&self.sidebar, |view, _, cx| {
            let writes = view.rows.tidied(&sent, &tidy);
            view.write(writes, cx);
            cx.notify();
        });
        self.turn();
    }

    fn folds(&mut self, group: &str) {
        self.net.sign_with(&self.signer);
        (self.cx).update(&self.sidebar, |view, _, cx| {
            view.fold_group(group, true, cx);
        });
        self.turn();
    }

    fn folded(&mut self) -> Vec<String> {
        (self.cx).update(&self.sidebar, |view, _, _| {
            view.rows.folded_groups.iter().cloned().collect()
        })
    }

    fn marks(&mut self, room: &str) -> (bool, Option<String>) {
        (self.cx).update(&self.sidebar, |view, _, _| {
            let row = &view.rows.open[&open_key("chat", room)];
            (row.favourite, row.group.clone())
        })
    }

    fn desk(&mut self) -> Vec<String> {
        (self.cx).update(&self.sidebar, |view, _, _| shown_items(&view.rows))
    }
}

fn answer(notices: &[Notice], query: attribution::Query) -> attribution::Reply {
    use attribution::{Query, Reply};
    let newest = notices.last().map_or(0, |notice| notice.change.seq);
    match query {
        Query::Head => Reply::Head(newest),
        Query::Notices { after, .. } => Reply::Notices(PageResponse {
            height: 1,
            items: (notices.iter())
                .filter(|notice| notice.change.seq > after)
                .cloned()
                .collect(),
            next: None,
        }),
        Query::Standing { seqs, .. } => Reply::Standing(seqs),
        Query::Told { seq } => {
            let told = notices.iter().find(|notice| notice.change.seq == seq);
            in_words(told.cloned().expect("a notice Desk read"), true)
        }
        Query::Received { .. } => Reply::Received(None),
        other => panic!("Desk asked attribution {other:?}"),
    }
}

fn network() -> Network {
    let roots = vec![files::paths::Root {
        name: "home".into(),
        depth: 1,
        owner: Some(files::paths::Owner::EachAccount),
    }];
    let net = Network::new();
    net.seat::<files::Files>(files::PROGRAM);
    net.params(files::PROGRAM, abi::encode(&roots));
    net.seat::<access::Access>(access::PROGRAM);
    net.seat::<ownership::Ownership>(ownership::PROGRAM);
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net
}

fn settle(net: &Network, devices: &mut [&mut Device]) {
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

fn refuses_pages(net: &Network, device: &Device) -> Rc<Cell<bool>> {
    let refuses = Rc::new(Cell::new(true));
    let (chain, refusing) = (net.clone(), refuses.clone());
    (device.cx.host()).handle::<Asked<files::Files>>(move |query| {
        let is_a_page = matches!(query, files::Query::PersonalContents { .. });
        if is_a_page & refusing.get() {
            return Err(view::host::Error::new(
                "unauthorized",
                "not this device's to read",
            ));
        }
        chain.query(files::PROGRAM, &query)
    });
    refuses
}

fn tells(notices: &Notices, seq: u64, devices: &mut [&mut Device]) {
    let told = notice(seq, Strength::Alert, Kind::Added);
    notices.borrow_mut().push(told);
    for device in devices.iter_mut() {
        device.net.sign_with(&device.signer);
        device.cx.host().stand::<Attribution>().moved();
        device.turn();
    }
}

#[test]
fn a_phone_beside_a_tidied_desk_shows_that_desk_and_a_row_either_takes_off_stays_off() {
    let (net, notices) = (network(), Notices::default());
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.opened("plan");
    tells(&notices, 4, &mut [&mut desktop]);
    tells(&notices, 5, &mut [&mut desktop]);
    desktop.removes("pages", "p5");
    settle(&net, &mut [&mut desktop]);
    assert_eq!(desktop.desk(), ["plan", "p4"]);

    let kept_by_an_earlier_build = TestAppContext::new();
    let row = KeptRow {
        program: "chat".into(),
        item: "old".into(),
        title: "#old".into(),
        place: 0,
        favourite: false,
        pushed: false,
    };
    let host = kept_by_an_earlier_build.host();
    host.keep(&open_key("chat", "old"), &row);
    host.keep("noticed", &0u64);
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, Some(&notices), &kept_by_an_earlier_build);
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.desk(), ["plan", "p4"]);
    assert_eq!(desktop.desk(), ["plan", "p4"]);

    let desktop_store = desktop.cx;
    tells(&notices, 6, &mut [&mut phone]);
    phone.opened("walk");
    assert_eq!(phone.desk(), ["plan", "p4", "p6", "walk"]);
    phone.removes("pages", "p6");
    phone.removes("pages", "p4");
    settle(&net, &mut [&mut phone]);
    let mut desktop = Device::opens(&net, desktop.signer, Some(&notices), &desktop_store);
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(desktop.desk(), ["plan", "walk"]);
    assert_eq!(phone.desk(), ["plan", "walk"]);
}

#[test]
fn a_desk_behind_the_persons_other_devices_says_so_until_it_is_not() {
    let (net, notices) = (network(), Notices::default());
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.opened("plan");
    settle(&net, &mut [&mut desktop]);
    let notes = ["desk-elsewhere", "desk-coming", "desk-behind"];
    let says = |device: &Device| notes.map(|note| device.cx.find(note).is_some());
    assert_eq!(says(&desktop), [false; 3]);

    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    phone.cx.simulate_touch(true);
    phone.turn();
    assert_eq!(says(&phone), [true, false, false]);
    let texts = phone.cx.texts();
    assert!(!phone.cx.has_text("Nothing on Desk yet"), "{texts:?}");
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(says(&phone), [false; 3]);
    assert_eq!(phone.desk(), ["plan"]);

    let refuses = refuses_pages(&net, &desktop);
    phone.opened("walk");
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(says(&desktop), [false, false, true]);
    assert_eq!(desktop.desk(), ["plan"]);
    let texts = desktop.cx.texts();
    assert!(!texts.iter().any(|text| text.contains("not this device's")));
    refuses.set(false);
    desktop.net.sign_with(&desktop.signer);
    desktop.cx.simulate_click("desk-behind-again");
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(says(&desktop), [false; 3]);
    assert_eq!(desktop.desk(), ["plan", "walk"]);
}

#[test]
fn a_star_a_group_and_a_fold_set_on_a_phone_before_it_joined_go_with_its_rows() {
    let (net, notices) = (network(), Notices::default());
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.opened("plan");
    settle(&net, &mut [&mut desktop]);
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    phone.opened("walk");
    phone.tidies_into("Trips", "walk");
    phone.stars("walk");
    phone.folds("Trips");
    let set = (true, Some("Trips".to_owned()));
    assert_eq!(phone.marks("walk"), set, "while it waits for its key");
    assert_eq!(phone.folded(), ["Trips"]);

    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.desk(), ["plan"]);
    for device in [&mut desktop, &mut phone] {
        assert!(device.folded().is_empty());
    }
    desktop.opened("walk");
    settle(&net, &mut [&mut desktop, &mut phone]);
    for device in [&mut desktop, &mut phone] {
        assert_eq!(device.desk(), ["plan", "walk"]);
        assert_eq!(device.marks("walk"), (false, None));
    }
}

#[test]
fn a_device_an_earlier_build_served_takes_in_the_notices_that_came_before_another_joined() {
    let (net, notices) = (network(), Notices::default());
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.opened("plan");
    tells(&notices, 2, &mut []);
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.desk(), ["plan"], "what came before it joined");

    let desktop_store = desktop.cx;
    let as_an_earlier_build_left_it = files_sealed::settings::Values::default();
    let host = desktop_store.host();
    let joining = as_an_earlier_build_left_it.joining();
    host.keep("files-settings/joining", joining);
    host.keep("noticed", &1u64);
    phone.opened("walk");
    settle(&net, &mut [&mut phone]);
    let mut desktop = Device::opens(&net, desktop.signer, Some(&notices), &desktop_store);
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(desktop.desk(), ["plan", "walk", "p2"]);
    assert_eq!(phone.desk(), ["plan", "walk", "p2"]);
}

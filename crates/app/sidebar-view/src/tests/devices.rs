//! Desk on a person's two devices, over the rig's real files, ownership and identity: what a second
//! device shows once it joins, that a row taken off on one stays off the other, that what the person
//! chose about the app on one is every device's, and what Desk says while it cannot be.
use std::cell::{Cell, RefCell};

use files_sealed::settings;
use notifications_trait::{Notice, Strength};
use notifier_trait::Kind;
use rig::Network;
use view::methods::{
    Choice, Choices, HostRandom, HostSession, Submit, TakeChoices, WatchSlotChoices,
    WatchSlotUnread, WatchSlotWindows,
};
use view::prelude::Entity;
use view::testing::StreamSender;

use super::*;

type Notices = Rc<RefCell<Vec<Notice>>>;
type TheApp = Rc<RefCell<Vec<Choice>>>;

struct Device {
    net: Network,
    signer: Vec<u8>,
    cx: TestAppContext,
    sidebar: Entity<Sidebar>,
    openings: Openings,
    app: TheApp,
    says: StreamSender<WatchSlotChoices>,
    said: Vec<Choice>,
}

fn takes(app: &TheApp, taken: Choices) {
    let mut chosen = app.borrow_mut();
    for choice in taken.choices {
        match chosen.iter_mut().find(|own| own.name == choice.name) {
            Some(own) if choice.is_later_than(own) => *own = choice,
            Some(_) => {}
            None => chosen.push(choice),
        }
    }
}

impl Device {
    fn opens(
        net: &Network,
        signer: Vec<u8>,
        notices: Option<&Notices>,
        store: &TestAppContext,
    ) -> Self {
        Self::opens_in(&TheApp::default(), net, signer, notices, store)
    }

    fn opens_in(
        app: &TheApp,
        net: &Network,
        signer: Vec<u8>,
        notices: Option<&Notices>,
        store: &TestAppContext,
    ) -> Self {
        Self::opens_over(app, net, signer, notices, store, |_| {})
    }

    fn opens_over(
        app: &TheApp,
        net: &Network,
        signer: Vec<u8>,
        notices: Option<&Notices>,
        store: &TestAppContext,
        answers: impl FnOnce(&TestAppContext),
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
        (cx.host()).handle_or_hold::<Asked<notifications_trait::Asked>>(move |query| {
            let told = told.as_ref()?.borrow();
            Some(Ok(answer(&told, query)))
        });
        let session = cx.host().stream::<HostSession>();
        let slot_windows = cx.host().stream::<WatchSlotWindows>();
        let centre = cx.host().stream::<WatchSlotUnread>();
        let openings = openings(&cx);
        let says = cx.host().stream::<WatchSlotChoices>();
        let taking = app.clone();
        cx.host().handle::<TakeChoices>(move |taken| {
            takes(&taking, taken);
            Ok(())
        });
        answers(&cx);
        let sidebar = cx.open::<Sidebar>();
        cx.run_until_parked();
        session.send(net.session());
        slot_windows.send(filer_here());
        centre.send(unread(&[]));
        says.send(Choices::default());
        let mut device = Self {
            net: net.clone(),
            signer,
            cx,
            sidebar,
            openings,
            app: app.clone(),
            says,
            said: Vec::new(),
        };
        device.turn();
        device
    }

    fn turn(&mut self) {
        self.net.sign_with(&self.signer);
        self.cx.run_until_parked();
        while *self.app.borrow() != self.said {
            self.said.clone_from(&self.app.borrow());
            let choices = self.said.clone();
            self.says.send(Choices { choices });
            self.cx.run_until_parked();
        }
    }

    fn chooses(&self, name: &str, number: u64, value: &str) {
        let choice = Choice {
            name: name.into(),
            number,
            value: value.into(),
        };
        self.app.borrow_mut().retain(|own| own.name != name);
        self.app.borrow_mut().push(choice);
    }

    fn chosen(&self) -> Vec<String> {
        let chosen = self.app.borrow();
        let lines = (chosen.iter()).map(|own| format!("{} {} {}", own.name, own.number, own.value));
        let mut lines: Vec<String> = lines.collect();
        lines.sort();
        lines
    }

    fn opened(&mut self, room: &str) {
        let showing = opened(0, "chat", room, &format!("#{room}"));
        self.openings.send(showing);
        self.turn();
    }

    fn turns_on_desk(&mut self, program: &str) {
        self.net.sign_with(&self.signer);
        (self.cx).update(&self.sidebar, |view, _, cx| view.turn_on_desk(program, cx));
        self.turn();
    }

    fn shares_as_an_item_with_no_name(&mut self, program: &str, title: &str) {
        self.net.sign_with(&self.signer);
        let key = open_key(program, "");
        let id = key.strip_prefix(crate::model::OPEN).unwrap();
        let row = settings::encode(&vec![program, "", title]);
        let row = (format!("{}{id}", crate::sharing::ROW), Some(row));
        (self.cx).update(&self.sidebar, |view, _, cx| {
            view.share_edits(vec![(settings::Write::Edit, vec![row])], cx)
        });
        self.turn();
    }

    fn titles(&mut self) -> Vec<String> {
        (self.cx).update(&self.sidebar, |view, _, _| shown_titles(&view.desk.rows))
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
            let writes = view
                .desk
                .rows
                .tidied(&sent, &[], &tidy, &Default::default());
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
            view.desk.rows.folded_groups.iter().cloned().collect()
        })
    }

    fn marks(&mut self, room: &str) -> (bool, Option<String>) {
        (self.cx).update(&self.sidebar, |view, _, _| {
            let row = &view.desk.rows.open[&open_key("chat", room)];
            (row.favourite, row.group.clone())
        })
    }

    fn desk(&mut self) -> Vec<String> {
        (self.cx).update(&self.sidebar, |view, _, _| shown_items(&view.desk.rows))
    }
}

pub(super) fn answer(
    notices: &[Notice],
    query: notifications_trait::Query,
) -> notifications_trait::Reply {
    use notifications_trait::{Query, Reply};
    let newest = notices.last().map_or(0, |notice| notice.change.seq);
    match query {
        Query::Told { after: None, .. } => begins_after(newest),
        Query::Told {
            after: Some(after), ..
        } => told_since(notices, after, |notice| in_words(notice, true)),
        Query::Asks { .. } => Reply::Asks(Vec::new()),
        other => panic!("Desk asked of the notices {other:?}"),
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

fn runs_an_old_files(net: &Network, device: &Device) -> Rc<Cell<bool>> {
    let is_old = Rc::new(Cell::new(true));
    let (chain, files_is_old) = (net.clone(), is_old.clone());
    (device.cx.host()).handle::<Asked<files::Files>>(move |query| {
        use files::Query::{FolderHolders, Homes, PersonalContents};
        let is_newer = matches!(
            query,
            Homes { .. } | FolderHolders { .. } | PersonalContents { .. }
        );
        if is_newer & files_is_old.get() {
            let unknown = "files: Query did not decode: unexpected variant";
            return Err(view::host::Error::new("invalid_input", unknown));
        }
        chain.query(files::PROGRAM, &query)
    });
    is_old
}

fn is_beside_a_phone(net: &Network, device: &mut Device) {
    let (chain, own) = (net.clone(), device.signer.clone());
    (device.cx.host()).handle::<Asked<identity::Identity>>(move |query| {
        let identity::Query::Devices { account, .. } = query else {
            return chain.query(identity::PROGRAM, &query);
        };
        let keys = [own.clone(), b"a phone".to_vec()];
        let items = keys.map(|key| identity::Device {
            account,
            key,
            kind: identity::DeviceKind::Person,
            entries: Vec::new(),
        });
        Ok(identity::Reply::Devices(store::PageResponse {
            height: 1,
            items: items.to_vec(),
            next: None,
        }))
    });
    device.cx.host().stand::<identity::Identity>().moved();
    device.turn();
}

fn tells(notices: &Notices, seq: u64, devices: &mut [&mut Device]) {
    let told = notice(seq, Strength::Alert, Kind::Added);
    notices.borrow_mut().push(told);
    for device in devices.iter_mut() {
        device.net.sign_with(&device.signer);
        device
            .cx
            .host()
            .stand::<notifications_trait::Asked>()
            .moved();
        device.turn();
    }
}

/// The folder a device makes for its account at files takes blocks, which nobody new sits through.
#[test]
fn the_first_desk_of_an_account_begins_while_its_folder_is_still_being_made() {
    use messaging_trait::{Message, Principal, Query, Reply};
    let net = network();
    let app = TheApp::default();
    let store = TestAppContext::new();
    let mut first = Device::opens_over(&app, &net, net.key_of(net.me()), None, &store, |cx| {
        cx.host().never::<Submit<files::Files>>();
        cx.host()
            .handle::<Asked<messaging_trait::Asked>>(|query| match query {
                Query::Heads { .. } => Ok(hears(&["welcome"])),
                Query::Messages { at, .. } => Ok(Reply::Messages(page(vec![Message {
                    at,
                    ..Message::by(Principal::Account(READER))
                }]))),
                other => panic!("the sidebar asked of what is said {other:?}"),
            });
        called(cx, |id| Some(format!("#{id}")));
    });
    let has_settled = (first.cx).update(&first.sidebar, |view, _, _| view.shared.settled());
    assert!(!has_settled);
    assert_eq!(first.desk(), ["welcome"]);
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

fn is_seated_in_founders(device: &mut Device) {
    let host = device.cx.host();
    host.handle::<Asked<messaging_trait::Asked>>(|query| match query {
        messaging_trait::Query::Heads {
            of: messaging_trait::Places::HeardBy(_),
            ..
        } => Ok(hears(&["founders"])),
        messaging_trait::Query::Messages { .. } => {
            Ok(messaging_trait::Reply::Messages(page(Vec::new())))
        }
        other => panic!("the sidebar asked of what is said {other:?}"),
    });
    called(&device.cx, |id| Some(format!("#{id}")));
    host.stand::<messaging_trait::Asked>().moved();
    device.turn();
}

#[test]
fn what_a_desk_began_with_is_every_devices_and_one_emptied_begins_with_nothing_on_any() {
    let net = network();
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    assert!(desktop.desk().is_empty(), "seated nowhere yet");
    is_seated_in_founders(&mut desktop);
    settle(&net, &mut [&mut desktop]);
    assert_eq!(desktop.desk(), ["founders"]);
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.desk(), ["founders"]);

    phone.removes("chat", "founders");
    settle(&net, &mut [&mut desktop, &mut phone]);
    is_seated_in_founders(&mut desktop);
    is_seated_in_founders(&mut phone);
    let key = net.another_key(net.me());
    let mut tablet = Device::opens(&net, key, None, &TestAppContext::new());
    is_seated_in_founders(&mut tablet);
    let devices = &mut [&mut desktop, &mut phone, &mut tablet];
    settle(&net, devices);
    assert!(devices.iter_mut().all(|device| device.desk().is_empty()));
}

#[test]
fn an_app_put_on_desk_is_on_every_device_as_is_one_an_earlier_sidebar_kept_with_the_items() {
    let net = network();
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.turns_on_desk("forge");
    desktop.shares_as_an_item_with_no_name("pages", "Pages");
    settle(&net, &mut [&mut desktop]);
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.titles(), ["forge", "Pages"]);
    phone.removes("forge", "");
    phone.removes("pages", "");
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert!(desktop.titles().is_empty(), "{:?}", desktop.titles());
    desktop.turns_on_desk("forge");
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(phone.titles(), ["forge"]);
}

#[test]
fn a_desk_that_did_not_sync_says_why_until_it_does() {
    let (net, notices) = (network(), Notices::default());
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.opened("plan");
    settle(&net, &mut [&mut desktop]);
    let notes = ["desk-elsewhere", "desk-coming", "desk-refused"];
    let says = |device: &Device| notes.map(|note| device.cx.find(note).is_some());
    assert_eq!(says(&desktop), [false; 3]);

    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    phone.cx.simulate_touch(true);
    phone.turn();
    assert_eq!(says(&phone), [true, false, false]);
    let holds_room = phone.cx.find("desk-reading").is_some();
    assert!(!holds_room, "nothing comes until a device of theirs opens");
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
    let says_all = desktop.cx.texts().join(" ");
    assert!(says_all.contains("The reason: not this device's to read"));
    assert!(!says_all.contains("other devices"), "{says_all}");
    refuses.set(false);
    desktop.net.sign_with(&desktop.signer);
    desktop.cx.simulate_click("desk-refused-again");
    settle(&net, &mut [&mut desktop, &mut phone]);
    assert_eq!(says(&desktop), [false; 3]);
    assert_eq!(desktop.desk(), ["plan", "walk"]);
}

#[test]
fn a_desk_on_a_copy_of_a_computer_waits_for_the_first_one_and_says_so() {
    let (net, notices) = (network(), Notices::default());
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key.clone(), Some(&notices), &TestAppContext::new());
    settle(&net, &mut [&mut desktop]);
    desktop.opened("plan");
    settle(&net, &mut [&mut desktop]);

    let mut copy = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
    copy.turn();
    let says = |device: &Device| device.cx.find("desk-copied").is_some();
    assert!(says(&copy), "{:?}", copy.cx.texts());
    settle(&net, &mut [&mut desktop, &mut copy]);
    for device in [&mut desktop, &mut copy] {
        assert!(!says(device), "{:?}", device.cx.texts());
        assert_eq!(device.desk(), ["plan"]);
    }
}

#[test]
fn a_desk_no_files_here_can_share_speaks_of_other_devices_only_where_there_are_some() {
    for is_touch in [false, true] {
        let (net, notices) = (network(), Notices::default());
        let key = net.key_of(net.me());
        let mut desktop = Device::opens(&net, key, Some(&notices), &TestAppContext::new());
        let files_is_old = runs_an_old_files(&net, &desktop);
        desktop.cx.simulate_touch(is_touch);
        desktop.opened("plan");
        settle(&net, &mut [&mut desktop]);
        assert_eq!(desktop.desk(), ["plan"]);
        let notes = ["desk-refused", "desk-refused-again", "desk-stays-here"];
        let says = |device: &Device| notes.map(|note| device.cx.find(note).is_some());
        assert_eq!(says(&desktop), [false; 3], "{:?}", desktop.cx.texts());

        is_beside_a_phone(&net, &mut desktop);
        assert_eq!(says(&desktop), [false, false, true]);
        files_is_old.set(false);
        now_running(&mut desktop.cx, &[files::PROGRAM]);
        settle(&net, &mut [&mut desktop]);
        assert_eq!(says(&desktop), [false; 3]);
        assert_eq!(desktop.desk(), ["plan"]);
    }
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

#[test]
fn a_language_chosen_on_one_device_is_the_others_too_and_the_later_choice_stands() {
    let net = network();
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, None, &TestAppContext::new());
    desktop.chooses("language", 0, "ko");
    settle(&net, &mut [&mut desktop]);
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop, &mut phone]);
    for device in [&desktop, &phone] {
        assert_eq!(device.chosen(), ["language 0 ko"]);
    }

    phone.chooses("language", 1, "en");
    phone.chooses("look", 1, "paper");
    settle(&net, &mut [&mut desktop, &mut phone]);
    for device in [&desktop, &phone] {
        assert_eq!(device.chosen(), ["language 1 en", "look 1 paper"]);
    }
}

#[test]
fn a_choice_the_app_names_with_any_text_follows_and_holds_up_no_other() {
    let net = network();
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, None, &TestAppContext::new());
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop, &mut phone]);
    desktop.chooses("shortcut/linux/ducktape-industries/files/up", 1, "ctrl-u");
    desktop.chooses("100%2F/%25", 1, "half");
    desktop.chooses("language", 1, "ko");
    settle(&net, &mut [&mut desktop, &mut phone]);
    for device in [&desktop, &phone] {
        assert_eq!(
            device.chosen(),
            [
                "100%2F/%25 1 half",
                "language 1 ko",
                "shortcut/linux/ducktape-industries/files/up 1 ctrl-u",
            ]
        );
    }
}

#[test]
fn what_two_devices_chose_apart_comes_to_one_choice_on_both() {
    let net = network();
    let key = net.key_of(net.me());
    let mut desktop = Device::opens(&net, key, None, &TestAppContext::new());
    let key = net.another_key(net.me());
    let mut phone = Device::opens(&net, key, None, &TestAppContext::new());
    settle(&net, &mut [&mut desktop, &mut phone]);
    phone.chooses("language", 1, "en");
    desktop.chooses("language", 1, "ko");
    settle(&net, &mut [&mut phone, &mut desktop]);
    for device in [&desktop, &phone] {
        assert_eq!(device.chosen(), ["language 1 ko"]);
    }
}

#[test]
fn a_choice_goes_on_through_the_app_to_the_devices_of_another_network() {
    let (home, work) = (network(), network());
    let app = TheApp::default();
    let on = |net: &Network| {
        let key = net.key_of(net.me());
        Device::opens_in(&app, net, key, None, &TestAppContext::new())
    };
    let (mut desktop_at_home, mut desktop_at_work) = (on(&home), on(&work));
    settle(&home, &mut [&mut desktop_at_home]);
    settle(&work, &mut [&mut desktop_at_work]);
    let key = home.another_key(home.me());
    let mut phone = Device::opens(&home, key, None, &TestAppContext::new());
    let key = work.another_key(work.me());
    let mut laptop = Device::opens(&work, key, None, &TestAppContext::new());
    settle(&home, &mut [&mut desktop_at_home, &mut phone]);
    settle(&work, &mut [&mut desktop_at_work, &mut laptop]);

    phone.chooses("look", 1, "paper");
    settle(&home, &mut [&mut phone, &mut desktop_at_home]);
    settle(&work, &mut [&mut desktop_at_work, &mut laptop]);
    assert_eq!(laptop.chosen(), ["look 1 paper"]);
}

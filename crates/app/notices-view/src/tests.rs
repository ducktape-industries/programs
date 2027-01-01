//! What a person reads and presses in the list, against a host that plays the device: what it holds,
//! what it takes back, a press that opens one, and the list as its reader empties it.
mod folds;
mod screens;

use view::methods::{ChainHeads, Framing, FramingGiven, Head, HeldNotice, HostPage, HostVisible};
use view::testing::{StreamSender, TestAppContext};
use view::wire;

use super::*;

/// Noon of a day in 2026, in Unix seconds.
const NOON: u64 = 1_798_459_200;
const HOUR: u64 = 3_600;

pub(crate) struct Device {
    held: StreamSender<WatchNotifyHeld>,
    heads: StreamSender<ChainHeads>,
    framing: StreamSender<FramingGiven>,
    visible: StreamSender<HostVisible>,
    pages: StreamSender<WatchHostPages>,
    session: StreamSender<HostSession>,
    route: StreamSender<HostRoute>,
    view: Entity<Notices>,
}

fn opened() -> (TestAppContext, Device) {
    let mut cx = TestAppContext::new();
    cx.host().handle::<NotifyOpen>(|_| Ok(()));
    cx.host().handle::<NotifyRead>(|_| Ok(()));
    cx.host().handle::<NotifyClear>(|_| Ok(()));
    cx.host().handle::<HostShow>(|_| Ok(()));
    let device = Device {
        held: cx.host().stream(),
        heads: cx.host().stream::<ChainHeads>(),
        framing: cx.host().stream(),
        visible: cx.host().stream(),
        pages: cx.host().stream(),
        session: cx.host().stream(),
        route: cx.host().stream(),
        view: cx.open::<Notices>(),
    };
    cx.run_until_parked();
    (cx, device)
}

/// The view as it stands under a bell, holding `rows`.
fn under_the_bell(rows: &[HeldNotice]) -> (TestAppContext, Device) {
    let (mut cx, device) = opened();
    device.framing.send(Framing {
        layout: FrameLayout::Fit,
        ..Framing::default()
    });
    let pages = vec![HostPage {
        key: SETTINGS.into(),
        name: "Notifications".into(),
        beside: String::new(),
    }];
    device.pages.send(HostPages { pages });
    device.says(&mut cx, rows, &[]);
    (cx, device)
}

impl Device {
    fn says(&self, cx: &mut TestAppContext, put: &[HeldNotice], gone: &[u64]) {
        self.says_at(cx, NOON, put, gone);
    }

    fn says_at(&self, cx: &mut TestAppContext, now: u64, put: &[HeldNotice], gone: &[u64]) {
        self.held.send(HeldNotices {
            now,
            put: put.to_vec(),
            gone: gone.to_vec(),
        });
        cx.run_until_parked();
    }

    fn is_before_a_person(&self, cx: &mut TestAppContext, is_there: bool) {
        self.visible.send(is_there);
        cx.run_until_parked();
    }

    fn is_at(&self, cx: &mut TestAppContext, time: u64) {
        self.heads.send(Head {
            time,
            ..Head::default()
        });
        cx.run_until_parked();
    }
}

fn notice(id: u64, title: &str, at: u64) -> HeldNotice {
    HeldNotice {
        id,
        program: "ducktape-industries/chat".into(),
        name: "Chat".into(),
        icon: "icons/messages-square.svg".into(),
        title: title.into(),
        body: "The build is green".into(),
        link: format!("duck://testnet-0a1b2c3d/@ducktape-industries/chat/general/{id}"),
        at,
        count: 1,
        ..HeldNotice::default()
    }
}

fn read(notice: HeldNotice) -> HeldNotice {
    HeldNotice {
        read: true,
        ..notice
    }
}

fn places(cx: &TestAppContext, said: &[&str]) -> Vec<Option<usize>> {
    let texts = cx.texts();
    let place = |said: &&str| texts.iter().position(|text| text == said);
    said.iter().map(place).collect()
}

/// Whether the row of a notice goes out of the list before the reader's eyes.
fn goes(cx: &TestAppContext, id: u64) -> bool {
    let row = cx.interactivity(&format!("notice-row-{id}"));
    row.motion
        .as_ref()
        .is_some_and(|motion| motion.exit.is_some())
}

#[test]
fn nothing_is_drawn_until_the_device_said_what_it_holds() {
    let (mut cx, device) = opened();
    device.framing.send(Framing::default());
    cx.run_until_parked();
    assert!(cx.texts().is_empty(), "{:?}", cx.texts());
    device.says(&mut cx, &[], &[]);
    assert!(cx.has_text("No new notifications"));
}

#[test]
fn the_newest_stands_first_under_its_day() {
    let (cx, _device) = under_the_bell(&[
        read(notice(1, "ada replied", NOON - 26 * HOUR)),
        notice(3, "grace mentioned you", NOON - 120),
        notice(2, "kevin replied", NOON - 3 * HOUR),
    ]);
    let said = [
        "2 unread",
        "Today",
        "grace mentioned you",
        "2m",
        "kevin replied",
        "3h",
        "Earlier",
        "ada replied",
        "Yesterday",
        "Clear read",
        "Notification settings",
    ];
    let places = places(&cx, &said);
    assert!(places.iter().all(Option::is_some), "{:?}", cx.texts());
    assert!(places.is_sorted(), "{:?}", cx.texts());
    let label = |key: &str| cx.interactivity(key).aria.label.clone();
    assert_eq!(
        label("notice-3").as_deref(),
        Some("Unread. grace mentioned you")
    );
    assert_eq!(label("notice-1").as_deref(), Some("ada replied"));
}

#[test]
fn what_came_changed_or_went_is_all_the_device_says_after() {
    let (mut cx, device) = under_the_bell(&[
        notice(1, "ada replied", NOON - 60),
        notice(2, "kevin replied", NOON - 120),
    ]);
    let again = HeldNotice {
        count: 3,
        ..notice(2, "kevin replied again", NOON)
    };
    device.says(&mut cx, &[again], &[1]);
    assert!(cx.has_text("kevin replied again") & cx.has_text("3"));
    assert!(!cx.has_text("ada replied") & !cx.has_text("kevin replied"));
}

/// The device marks a notice read as it opens one, so it hears of every press on one, and reads the key
/// held at it by itself.
#[test]
fn a_press_with_the_key_held_or_without_asks_the_device_for_the_notice() {
    let (mut cx, _device) = under_the_bell(&[notice(7, "ada replied", NOON)]);
    cx.simulate_click("notice-7");
    cx.simulate_command_keys(true);
    cx.simulate_click_with(
        "notice-7",
        view::Modifiers {
            platform: true,
            ..view::Modifiers::default()
        },
    );
    cx.run_until_parked();
    let asked = || OpenHeld {
        id: 7,
        place: LinkPlace::Here,
    };
    assert_eq!(cx.host().requests::<NotifyOpen>(), [asked(), asked()]);
    assert!(cx.opened_by_the_host().is_empty(), "it would stay unread");
}

#[test]
fn it_follows_nothing_while_nothing_draws_it_and_begins_again_once_it_is_drawn() {
    let (mut cx, device) = under_the_bell(&[
        notice(1, "ada replied", NOON - 60),
        notice(2, "kevin replied", NOON - 120),
    ]);
    cx.simulate_drawn(false);
    cx.run_until_parked();
    assert!(!device.held.subscribed() & !device.heads.subscribed());
    cx.simulate_drawn(true);
    assert!(device.held.subscribed() & device.heads.subscribed());
    assert!(cx.has_text("ada replied"), "what was held stands meanwhile");
    device.says(&mut cx, &[notice(2, "kevin replied", NOON - 120)], &[]);
    assert!(
        !cx.has_text("ada replied"),
        "gone while it was out of sight"
    );
}

/// The host says `HostVisible` false of a window behind another, and of every window where nothing gives
/// one the focus, while the open list stands there in plain sight.
#[test]
fn an_open_list_goes_on_with_what_comes_whichever_window_is_in_front() {
    let (mut cx, device) = under_the_bell(&[notice(1, "ada replied", NOON - 60)]);
    device.is_before_a_person(&mut cx, false);
    device.says(&mut cx, &[notice(2, "kevin replied", NOON)], &[]);
    device.is_at(&mut cx, (NOON + 180) * 1_000);
    assert!(cx.has_text("kevin replied") & cx.has_text("3m") & cx.has_text("4m"));
}

/// Offline nothing but the person comes, and the host tells nothing of a pane it hid with nothing to tell.
#[test]
fn whoever_comes_back_offline_reads_ages_by_the_clock_of_now() {
    let ada = notice(1, "ada replied", NOON - 60);
    let (mut cx, device) = under_the_bell(std::slice::from_ref(&ada));
    device.is_before_a_person(&mut cx, true);
    assert!(cx.has_text("1m"));
    let asked = |cx: &TestAppContext| cx.host().requests::<WatchNotifyHeld>().len();
    assert_eq!(asked(&cx), 1);
    device.is_before_a_person(&mut cx, false);
    device.is_before_a_person(&mut cx, true);
    device.says_at(&mut cx, NOON + 240, std::slice::from_ref(&ada), &[]);
    assert!(cx.has_text("5m"), "{:?}", cx.texts());

    cx.simulate_drawn(false);
    device.is_before_a_person(&mut cx, false);
    assert!(!device.held.subscribed());
    cx.simulate_drawn(true);
    device.is_before_a_person(&mut cx, true);
    device.says_at(&mut cx, NOON + 540, &[ada], &[]);
    assert!(cx.has_text("10m"), "{:?}", cx.texts());
    assert_eq!(asked(&cx), 3, "once each time");
}

#[test]
fn a_list_seated_out_of_sight_has_what_is_held_as_it_is_first_seen() {
    let (mut cx, device) = opened();
    cx.simulate_drawn(false);
    device.framing.send(Framing {
        layout: FrameLayout::Fit,
        ..Framing::default()
    });
    cx.run_until_parked();
    device.says(&mut cx, &[notice(1, "ada replied", NOON - 60)], &[]);
    assert!(!device.held.subscribed() & !device.heads.subscribed());
    cx.simulate_drawn(true);
    assert!(cx.has_text("ada replied"));
}

#[test]
fn an_age_is_told_by_the_chains_time_however_wrong_the_devices_clock_is() {
    let chain = NOON - 2 * HOUR;
    let ada = notice(1, "ada replied", chain - 120);
    let (mut cx, device) = under_the_bell(std::slice::from_ref(&ada));
    assert!(cx.has_text("2h"), "no head is heard yet: {:?}", cx.texts());
    device.is_at(&mut cx, chain * 1_000);
    assert!(cx.has_text("2m"), "{:?}", cx.texts());
    device.says(&mut cx, &[notice(2, "kevin replied", chain)], &[]);
    assert!(cx.has_text("now") & cx.has_text("2m"), "{:?}", cx.texts());
    device.is_at(&mut cx, (chain + 180) * 1_000);
    assert!(cx.has_text("3m") & cx.has_text("5m"), "{:?}", cx.texts());

    cx.simulate_drawn(false);
    cx.run_until_parked();
    cx.simulate_drawn(true);
    device.says(&mut cx, &[ada], &[]);
    let said = cx.texts();
    assert!(
        cx.has_text("2h"),
        "the last head may be hours old: {said:?}"
    );
}

#[test]
fn every_notice_is_read_at_once() {
    let (mut cx, device) = under_the_bell(&[notice(1, "ada replied", NOON)]);
    cx.simulate_click("notices-read-all");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyRead>(), [HeldRead::All]);
    assert!(cx.heard().iter().any(|said| said.contains("All read")));
    device.says(&mut cx, &[read(notice(1, "ada replied", NOON))], &[]);
    assert!(cx.find("notices-read-all").is_none());
}

#[test]
fn a_list_read_to_its_end_goes_row_by_row_and_the_duck_comes() {
    let rows = [1, 2].map(|id| read(notice(id, "ada replied", NOON - id)));
    let (mut cx, device) = under_the_bell(&rows);
    assert!(!goes(&cx, 1), "nothing goes before it is let go of");
    cx.simulate_click("notices-clear");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyClear>(), [vec![1, 2]]);
    assert!(goes(&cx, 1) & goes(&cx, 2));
    device.says(&mut cx, &[], &[1, 2]);
    assert!(cx.has_text("I’ll be here."));
    assert!(cx.find("notices-duck-nods").is_some());
    for id in ["notices-duck-shut", "notices-duck-before"] {
        let wire::Node::Image {
            data: Some(wire::ImageData::Encoded(bytes)),
            ..
        } = &cx.find(id).unwrap().children()[0]
        else {
            panic!("the first nod carries both pictures");
        };
        let picture = image::load_from_memory(bytes).unwrap().to_rgba8();
        assert!(picture.pixels().any(|p| p[3] == 0));
        assert!(picture.pixels().any(|p| p[3] != 0));
        for pixel in picture.pixels().filter(|p| p[3] != 0) {
            let [r, g, b, _] = pixel.0;
            assert_eq!([r, g, b], [r; 3]);
        }
    }
    cx.simulate_drawn(false);
    cx.run_until_parked();
    cx.simulate_drawn(true);
    device.says(&mut cx, &[], &[]);
    assert!(cx.find("notices-duck-nods").is_none(), "it nods once");
}

#[test]
fn what_is_unread_stays_as_the_rest_is_let_go_of() {
    let (mut cx, _device) = under_the_bell(&[
        notice(1, "ada replied", NOON),
        read(notice(2, "kevin replied", NOON - 60)),
    ]);
    cx.simulate_click("notices-clear");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyClear>(), [vec![2]]);
    assert!(!goes(&cx, 1));
}

#[test]
fn what_still_waits_for_its_reader_stays_though_it_was_read() {
    let waits = HeldNotice {
        waits: true,
        ..read(notice(1, "Approve the release", NOON))
    };
    let done = read(notice(2, "kevin replied", NOON - 60));
    let (mut cx, device) = under_the_bell(&[waits, done]);
    cx.simulate_click("notices-clear");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyClear>(), [vec![2]]);
    device.says(&mut cx, &[], &[2]);
    assert!(
        cx.find("notices-clear").is_none(),
        "nothing is left to clear"
    );
}

#[test]
fn a_phone_says_whose_notices_they_are_and_lets_go_of_them_at_the_end() {
    let (mut cx, device) = opened();
    device.framing.send(Framing::default());
    device.session.send(Session {
        connected: true,
        chain_id: "duckpond#725bcad1".into(),
        ..Session::default()
    });
    device.says(
        &mut cx,
        &[
            notice(1, "ada replied", NOON - 120),
            read(notice(2, "kevin replied", NOON - 26 * HOUR)),
        ],
        &[],
    );
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.has_text("duckpond · 1 unread"), "{:?}", cx.texts());
    assert!(cx.has_text("2m ago") & cx.has_text("yesterday"));
    assert!(!cx.has_text("Today") & !cx.has_text("Notification settings"));
    cx.simulate_click("notices-clear");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyClear>(), [vec![2]]);
}

/// A window made as low as a person likes, or drawn at the largest text, has no room for it all.
#[test]
fn an_empty_list_scrolls_between_its_head_and_its_foot() {
    let (cx, _device) = under_the_bell(&[]);
    let scrolls = Some(wire::gpui::Overflow::Scroll);
    assert_eq!(cx.style("notices-rows").overflow.y, scrolls);
    let shrinks = |key: &str| cx.style(key).flex_shrink != Some(0.);
    assert!(shrinks("notices-rows") & !shrinks("notices-quiet") & !shrinks("notices-foot"));
    let scrolled = cx.node("notices-rows").children();
    let inside = |key: &str| scrolled.iter().any(|node| node.key() == Some(key));
    assert!(inside("notices-quiet") & !inside("notices-foot"));
}

#[test]
fn the_apps_page_of_what_may_notify_is_offered_where_it_has_one() {
    let (mut cx, device) = under_the_bell(&[]);
    cx.simulate_click("notices-settings");
    cx.run_until_parked();
    let page = Place::Page("notifications".into());
    assert_eq!(cx.host().requests::<HostShow>(), [page]);
    device.pages.send(HostPages::default());
    cx.run_until_parked();
    assert!(cx.find("notices-settings").is_none());
}

#[test]
fn the_door_it_stands_behind_brings_it_to_its_newest() {
    let (mut cx, device) = opened();
    device.framing.send(Framing::default());
    let rows: Vec<HeldNotice> = (1..=40)
        .map(|id| notice(id, "ada replied", NOON - 60 * id))
        .collect();
    device.says(&mut cx, &rows, &[]);
    let list = device.view.read(|view| view.held.list.clone());
    list.scroll_to(ListOffset {
        item_ix: 20,
        offset_in_item: px(4.),
    });
    device.route.send(String::new());
    cx.run_until_parked();
    assert_eq!(list.logical_scroll_top(), ListOffset::default());
}

#[test]
fn where_the_app_does_not_seat_it_as_the_list_it_says_where_the_list_is() {
    let on_a_phone = "Go back, then press the Notifications tab.";
    for (touch, there) in [(false, "They are under the bell."), (true, on_a_phone)] {
        let mut cx = TestAppContext::new();
        cx.host()
            .refuse::<WatchNotifyHeld>(refusal::UNKNOWN_REQUEST, "no such request");
        let framing = cx.host().stream::<FramingGiven>();
        cx.open::<Notices>();
        cx.simulate_touch(touch);
        framing.send(Framing::default());
        cx.run_until_parked();
        assert!(cx.has_text("Your notifications aren’t listed here"));
        assert!(cx.has_text(there), "{:?}", cx.texts());
    }
}

#[test]
fn it_speaks_korean() {
    let (mut cx, device) = under_the_bell(&[]);
    cx.simulate_locale(&["ko-KR"]);
    device.says(&mut cx, &[read(notice(1, "ada", NOON - 120))], &[]);
    let left = cx.left_in_english(&["ada", "The build is green", "Chat"]);
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn an_age_says_its_day_once_it_is_another() {
    let now = NOON * 1_000;
    let ages = [10, 90, 3 * HOUR, 13 * HOUR, 40 * HOUR, 70 * HOUR];
    let said = ages.map(|ago| words::age(now, now - ago * 1_000));
    assert_eq!(said, ["now", "1m", "3h", "Yesterday", "2d", "3d"]);
    let said = ages.map(|ago| words::ago(now, now - ago * 1_000));
    let ago = ["now", "1m ago", "3h ago", "yesterday", "2d ago", "3d ago"];
    assert_eq!(said, ago);
}

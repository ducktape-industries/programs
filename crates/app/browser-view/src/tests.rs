use std::cell::Cell;
use std::rc::Rc;

use super::*;
use view::testing::TestAppContext;
use view::wire;

fn page_at(cx: &TestAppContext, name: &str) -> String {
    let wire::Node::Web { url, .. } = cx.node(name).clone() else {
        panic!("{name:?} is no web piece: {:?}", cx.texts());
    };
    url
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.open::<Browser>();
    cx.run_until_parked();
    cx
}

fn typed(cx: &mut TestAppContext, text: &str) {
    cx.simulate_input("address", text);
    cx.simulate_submit("address");
    cx.run_until_parked();
}

fn visit(url: &str, title: &str) -> Visit {
    Visit {
        url: url.into(),
        title: title.into(),
    }
}

#[test]
fn a_bare_host_opens_as_https_and_words_search_google() {
    let open = |url: &str| Address::Open(url.into());
    assert_eq!(classify("example.com"), open("https://example.com"));
    assert_eq!(
        classify(" https://example.com/a?b "),
        open("https://example.com/a?b")
    );
    assert_eq!(
        classify("www.rust-lang.org/learn"),
        open("https://www.rust-lang.org/learn")
    );
    assert_eq!(classify("localhost:8080"), open("https://localhost:8080"));
    assert_eq!(
        classify("http://localhost:8080/"),
        open("http://localhost:8080/")
    );
    assert_eq!(classify("http://127.0.0.1/"), open("http://127.0.0.1/"));
    assert_eq!(
        classify("http://neverssl.com/"),
        open("http://neverssl.com/")
    );
    assert_eq!(
        classify("HTTP://127.example.com/A"),
        open("http://127.example.com/A")
    );
    for words in ["rust borrow checker", "example", "a..b", "me@example.com"] {
        assert_eq!(classify(words), open(&search(words)), "{words}");
    }
    assert_eq!(
        search("rust & c++"),
        "https://www.google.com/search?q=rust+%26+c%2B%2B"
    );
    for words in [
        "ftp://example.com",
        "duck://",
        "duck://user@duckpond-725bcad1/egress/share/",
        "https://user:pass@example.com/",
        "http://user@localhost/",
    ] {
        assert_eq!(
            classify(words),
            Address::NotAnAddress(words.into()),
            "{words}"
        );
    }
    assert_eq!(
        classify("duck://duckpond-725bcad1/egress/share/index.html"),
        open("duck://duckpond-725bcad1/egress/share/index.html")
    );
    assert_eq!(shown("https://example.com/a?b", true), "example.com");
    assert_eq!(
        shown("https://example.com/a?b", false),
        "https://example.com/a?b"
    );
}

#[test]
fn a_typed_host_opens_its_https_page_in_the_tab() {
    let mut cx = opened();
    typed(&mut cx, "example.com");
    assert_eq!(page_at(&cx, "page-0"), "https://example.com");
    assert!(!cx.has_text("Recent · on this device"), "{:?}", cx.texts());
}

#[test]
fn an_address_no_page_opens_says_why() {
    let mut cx = opened();
    typed(&mut cx, "ftp://example.com");
    assert!(cx.has_text("Can't open this address"), "{:?}", cx.texts());
    typed(&mut cx, "example.com");
    assert!(!cx.has_text("Can't open this address"), "{:?}", cx.texts());
    assert_eq!(page_at(&cx, "page-0"), "https://example.com");
    assert!(!cx.has_text("Not secure"), "{:?}", cx.texts());
}

#[test]
fn a_plain_http_page_opens_marked_not_secure() {
    let mut cx = opened();
    typed(&mut cx, "http://neverssl.com/");
    assert_eq!(page_at(&cx, "page-0"), "http://neverssl.com/");
    assert!(cx.has_text("Not secure"), "{:?}", cx.texts());
}

#[test]
fn a_page_asking_for_a_new_window_opens_a_tab_that_shows() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    cx.simulate_web_open("page-0", "https://example.org/new");
    cx.run_until_parked();
    assert_eq!(page_at(&cx, "page-1"), "https://example.org/new");
    assert_eq!(page_at(&cx, "page-0"), "https://example.com");
    cx.update(&browser, |browser, _, _| {
        assert_eq!(browser.at, 1);
        assert_eq!(browser.address.text(), "https://example.org/new");
    });
}

#[test]
fn the_keys_move_between_tabs_and_close_one_while_another_is_left() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    cx.simulate_web_open("page-0", "https://example.org/new");
    cx.run_until_parked();
    let shown = |cx: &mut TestAppContext| {
        cx.update(&browser, |browser, _, _| (browser.tabs.len(), browser.at))
    };
    assert_eq!(shown(&mut cx), (2, 1));
    cx.simulate_focus("browser");
    cx.simulate_key_down("browser", "secondary-shift-[");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (2, 0), "the previous tab");
    cx.simulate_key_down("browser", "secondary-shift-[");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (2, 1), "round to the last");
    cx.simulate_key_down("browser", "secondary-shift-]");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (2, 0), "the next tab, round to the first");
    cx.simulate_key_down("browser", "secondary-w");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (1, 0), "the shown tab closes");
    assert_eq!(page_at(&cx, "page-1"), "https://example.org/new");
    cx.update(&browser, |browser, _, _| {
        assert!(
            !browser.consumed_keys().contains(&"secondary-w"),
            "on the last tab the window's own close takes the key"
        );
    });
}

#[test]
fn on_a_mac_host_ctrl_leaves_the_tabs_and_cmd_moves_between_them() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    cx.simulate_command_keys(true);
    typed(&mut cx, "example.com");
    cx.simulate_web_open("page-0", "https://example.org/new");
    cx.run_until_parked();
    let shown = |cx: &mut TestAppContext| {
        cx.update(&browser, |browser, _, _| (browser.tabs.len(), browser.at))
    };
    cx.simulate_focus("browser");
    for ctrl in ["ctrl-shift-[", "ctrl-shift-]", "ctrl-w", "ctrl-r"] {
        cx.simulate_key_down("browser", ctrl);
        cx.run_until_parked();
        assert_eq!(shown(&mut cx), (2, 1), "{ctrl} is the page's on a Mac");
    }
    cx.simulate_key_down("browser", "cmd-shift-[");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (2, 0), "⌘⇧[ is the previous tab");
    cx.simulate_key_down("browser", "cmd-}");
    cx.run_until_parked();
    assert_eq!(
        shown(&mut cx),
        (2, 1),
        "as a Mac reports ⌘⇧], ⌘}} is the next tab"
    );
    cx.simulate_key_down("browser", "cmd-{");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (2, 0), "and ⌘{{ the previous one");
    cx.simulate_key_down("browser", "cmd-w");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (1, 0), "⌘W closes it");
}

#[test]
fn under_a_host_that_never_said_its_keys_every_key_is_the_pages() {
    let mut cx = TestAppContext::new();
    cx.simulate_host_without_keys();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    cx.simulate_web_open("page-0", "https://example.org/new");
    cx.run_until_parked();
    cx.simulate_focus("browser");
    for stroke in ["ctrl-w", "cmd-w", "ctrl-shift-[", "cmd-shift-["] {
        cx.simulate_key_down("browser", stroke);
        cx.run_until_parked();
        let shown = cx.update(&browser, |browser, _, _| (browser.tabs.len(), browser.at));
        assert_eq!(shown, (2, 1), "{stroke} is the page's");
    }
}

#[test]
fn a_link_the_app_opens_lands_in_a_tab_and_the_pages_visited_are_kept() {
    let mut cx = TestAppContext::new();
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Browser>();
    cx.run_until_parked();
    routes.send("https://example.com/a".to_owned());
    cx.run_until_parked();
    assert_eq!(page_at(&cx, "page-0"), "https://example.com/a");
    cx.simulate_web_state(
        "page-0",
        WebState {
            url: "https://example.com/b".into(),
            title: "B".into(),
            ..WebState::default()
        },
    );
    cx.run_until_parked();
    let kept: Kept = cx.host().kept(KEPT).expect("kept");
    assert_eq!(kept.tabs, [visit("https://example.com/b", "B")]);
    assert_eq!(kept.recent, [visit("https://example.com/b", "B")]);
}

#[test]
fn the_tabs_kept_on_this_device_open_again() {
    let mut cx = TestAppContext::new();
    let kept = Kept {
        tabs: vec![visit("https://example.com/", "A"), visit("", "")],
        at: 0,
        recent: vec![visit("https://example.com/", "A")],
    };
    cx.host().keep(KEPT, &kept);
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    assert_eq!(page_at(&cx, "page-0"), "https://example.com/");
    cx.update(&browser, |browser, _, _| {
        assert_eq!(browser.tabs.len(), 2);
        assert_eq!(browser.address.text(), "https://example.com/");
    });
    cx.simulate_click("tab-1");
    cx.run_until_parked();
    assert!(cx.has_text("Recent · on this device"), "{:?}", cx.texts());
    cx.simulate_click("recent-0");
    cx.run_until_parked();
    assert_eq!(page_at(&cx, "page-1"), "https://example.com/");
}

#[test]
fn closing_the_last_tab_leaves_a_new_one() {
    let mut cx = opened();
    typed(&mut cx, "example.com");
    cx.simulate_click("close-0");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing visited yet") || cx.has_text("Recent · on this device"));
}

#[test]
fn on_a_phone_the_tabs_button_lists_the_tabs() {
    let mut cx = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    assert!(cx.has_text("example.com"), "{:?}", cx.texts());
    cx.simulate_click("tabs");
    cx.run_until_parked();
    assert!(cx.has_text("Tabs"), "{:?}", cx.texts());
    assert_eq!(page_at(&cx, "page-0"), "https://example.com");
    cx.simulate_click("listed-0");
    cx.run_until_parked();
    assert!(!cx.has_text("Tabs"), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_the_address_keeps_the_capsules_height_from_shown_to_typing() {
    let mut cx = opened();
    assert_eq!(
        cx.style("address").min_size.height,
        Some(design::POINTER.control.into())
    );
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    assert_eq!(
        cx.style("address-box").size.height,
        Some(design::rem(design::height::touch::SMALL).into())
    );
    cx.simulate_click("address-shown");
    cx.run_until_parked();
    assert_eq!(
        cx.style("address").min_size.height,
        Some(design::rem(design::height::touch::SMALL).into())
    );
}

#[test]
fn a_page_moving_leaves_what_the_person_is_typing() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    cx.simulate_input("address", "rust-lang.or");
    cx.simulate_web_state(
        "page-0",
        WebState {
            url: "https://example.com/moved".into(),
            ..WebState::default()
        },
    );
    cx.run_until_parked();
    cx.update(&browser, |browser, _, _| {
        assert_eq!(browser.address.text(), "rust-lang.or");
        assert_eq!(browser.tabs[0].url, "https://example.com/moved");
    });
}

#[test]
fn the_pages_visited_keep_the_newest() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    for page in 0..=RECENT {
        cx.simulate_web_state(
            "page-0",
            WebState {
                url: format!("https://example.com/{page}"),
                ..WebState::default()
            },
        );
    }
    cx.run_until_parked();
    cx.update(&browser, |browser, _, _| {
        assert_eq!(browser.recent.len(), RECENT);
        assert_eq!(
            browser.recent[0].url,
            format!("https://example.com/{RECENT}")
        );
    });
}

#[test]
fn a_refused_read_of_the_kept_tabs_writes_nothing_over_them() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<StoreGet>("host_fault", "the disk is away");
    cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    assert_eq!(cx.host().kept::<Kept>(KEPT), None);
}

#[test]
fn after_a_load_the_address_follows_the_page_where_it_lands() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    typed(&mut cx, "https://example.org");
    for landed in ["https://example.org/", "https://example.org/next"] {
        cx.simulate_web_state(
            "page-0",
            WebState {
                url: landed.into(),
                ..WebState::default()
            },
        );
        cx.run_until_parked();
        cx.update(&browser, |browser, _, _| {
            assert_eq!(browser.address.text(), landed)
        });
    }
}

fn commands(cx: &TestAppContext, name: &str) -> Vec<wire::WebCommand> {
    let wire::Node::Web { commands, .. } = cx.node(name).clone() else {
        panic!("{name:?} is no web piece: {:?}", cx.texts());
    };
    commands
}

fn landed(cx: &mut TestAppContext, page: &str, url: &str, title: &str) {
    cx.simulate_web_state(
        page,
        WebState {
            url: url.into(),
            title: title.into(),
            ..WebState::default()
        },
    );
    cx.run_until_parked();
}

#[test]
fn words_search_google_in_the_tab() {
    let mut cx = opened();
    typed(&mut cx, "rust borrow checker");
    assert_eq!(
        page_at(&cx, "page-0"),
        "https://www.google.com/search?q=rust+borrow+checker"
    );
}

#[test]
fn typing_suggests_the_open_tabs_and_pages_visited_that_hold_it() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    landed(&mut cx, "page-0", "https://example.com/", "Example");
    cx.simulate_web_open("page-0", "https://rust-lang.org/");
    cx.run_until_parked();
    landed(&mut cx, "page-1", "https://rust-lang.org/", "Rust");
    cx.simulate_input("address", "exam");
    cx.run_until_parked();
    assert!(cx.has_text("Search Google for exam"), "{:?}", cx.texts());
    assert!(
        cx.has_text("Open tab \u{b7} https://example.com/"),
        "{:?}",
        cx.texts()
    );
    let rust = "Open tab \u{b7} https://rust-lang.org/";
    assert!(!cx.has_text(rust), "{:?}", cx.texts());
    cx.simulate_focus("address");
    cx.simulate_field_key("address", "down");
    cx.simulate_field_key("address", "down");
    cx.run_until_parked();
    cx.simulate_submit("address");
    cx.run_until_parked();
    cx.update(&browser, |browser, _, _| {
        assert_eq!(browser.at, 0, "the open tab shows in its place");
        assert_eq!(browser.tabs.len(), 2);
    });
    cx.simulate_input("address", "rust");
    cx.simulate_field_key("address", "escape");
    cx.run_until_parked();
    assert!(!cx.has_text("Search Google for rust"), "{:?}", cx.texts());
}

#[test]
fn a_bookmarked_page_is_pinned_on_a_new_tab_and_kept() {
    let mut cx = TestAppContext::new();
    cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    landed(&mut cx, "page-0", "https://example.com/", "Example");
    cx.simulate_click("bookmark");
    cx.run_until_parked();
    let kept: Marks = cx.host().kept(MARKS).expect("kept");
    assert_eq!(kept.pinned().count(), 1);
    cx.simulate_click("new-tab");
    cx.run_until_parked();
    assert!(cx.has_text("Bookmarks"), "{:?}", cx.texts());
    cx.simulate_click("pinned-https://example.com/");
    cx.run_until_parked();
    assert_eq!(page_at(&cx, "page-1"), "https://example.com/");
    cx.simulate_click("bookmark");
    cx.run_until_parked();
    let kept: Marks = cx.host().kept(MARKS).expect("kept");
    assert_eq!(kept.pinned().count(), 0, "the star again removes it");
}

#[test]
fn bookmarks_merge_by_their_newest_stamp() {
    let mut ours = Marks::default();
    ours.toggle("https://a.example/", "A");
    ours.toggle("https://b.example/", "B");
    let mut theirs = ours.clone();
    theirs.toggle("https://a.example/", "A");
    theirs.toggle("https://c.example/", "C");
    ours.toggle("https://b.example/", "B");
    ours.merge(&theirs.bookmarks, theirs.stamp);
    let pinned: Vec<&str> = ours.pinned().map(|mark| mark.url.as_str()).collect();
    assert_eq!(pinned, ["https://c.example/"]);
    ours.toggle("https://a.example/", "A");
    let newest = ours.pinned().next().map(|mark| mark.url.as_str());
    assert_eq!(newest, Some("https://a.example/"));
}

#[test]
fn a_closed_tab_reopens_with_its_key() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    cx.simulate_web_open("page-0", "https://example.org/new");
    cx.run_until_parked();
    cx.simulate_focus("browser");
    cx.simulate_key_down("browser", "secondary-w");
    cx.run_until_parked();
    cx.simulate_key_down("browser", "secondary-shift-t");
    cx.run_until_parked();
    cx.update(&browser, |browser, _, _| {
        assert_eq!(browser.tabs.len(), 2);
        assert_eq!(browser.address.text(), "https://example.org/new");
    });
}

#[test]
fn find_asks_the_page_and_says_what_it_found() {
    let mut cx = opened();
    typed(&mut cx, "example.com");
    cx.simulate_focus("browser");
    cx.simulate_key_down("browser", "secondary-f");
    cx.run_until_parked();
    cx.simulate_input("find", "duck");
    cx.run_until_parked();
    let find = wire::WebCommand::Find {
        text: "duck".into(),
        forward: true,
    };
    let asked = commands(&cx, "page-0");
    assert!(asked.contains(&find), "{asked:?}");
    cx.simulate_web_state(
        "page-0",
        WebState {
            url: "https://example.com".into(),
            found: Some(wire::Found {
                matches: 4,
                active: 2,
            }),
            ..WebState::default()
        },
    );
    cx.run_until_parked();
    assert!(cx.has_text("2 of 4"), "{:?}", cx.texts());
    cx.simulate_field_key("find", "escape");
    cx.run_until_parked();
    assert!(commands(&cx, "page-0").contains(&wire::WebCommand::StopFinding));
    assert!(!cx.has_text("2 of 4"), "{:?}", cx.texts());
}

#[test]
fn a_site_keeps_its_zoom_in_every_tab_of_it() {
    let mut cx = TestAppContext::new();
    cx.open::<Browser>();
    cx.run_until_parked();
    typed(&mut cx, "example.com");
    cx.simulate_focus("browser");
    cx.simulate_key_down("browser", "secondary-=");
    cx.run_until_parked();
    assert!(commands(&cx, "page-0").contains(&wire::WebCommand::Zoom(110)));
    assert!(cx.has_text("110%"), "{:?}", cx.texts());
    cx.simulate_web_open("page-0", "https://example.com/other");
    cx.run_until_parked();
    landed(&mut cx, "page-1", "https://example.com/other", "Other");
    assert!(commands(&cx, "page-1").contains(&wire::WebCommand::Zoom(110)));
    cx.simulate_click("zoom-reset");
    cx.run_until_parked();
    assert!(commands(&cx, "page-1").contains(&wire::WebCommand::Zoom(100)));
    let kept: Marks = cx.host().kept(MARKS).expect("kept");
    assert!(kept.zooms.is_empty());
}

#[test]
fn another_devices_tabs_show_on_the_new_tab_page_and_its_bookmarks_merge() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    let bookmark = marks::Bookmark {
        url: "https://example.com/".into(),
        title: "Example".into(),
        stamp: 4,
        kept: true,
    };
    let theirs = sync::Shared {
        tabs: vec![visit("https://rust-lang.org/", "Rust")],
        recent: Vec::new(),
        bookmarks: vec![bookmark],
        stamp: 4,
    };
    cx.update(&browser, |browser, _, cx| {
        browser.synced(Ok(sync::Synced::With(vec![theirs])), cx);
        cx.notify();
        assert!(browser.marks.marked("https://example.com/"));
    });
    cx.run_until_parked();
    assert!(cx.has_text("On your other devices"), "{:?}", cx.texts());
    assert!(cx.has_text("Rust"), "{:?}", cx.texts());
    cx.update(&browser, |browser, _, cx| {
        browser.synced(Ok(sync::Synced::Waiting), cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text(sync::WAITING), "{:?}", cx.texts());
}

#[test]
fn cmd_t_opens_a_tab_at_the_address_and_the_number_and_ctrl_tab_keys_pick_tabs() {
    let mut cx = TestAppContext::new();
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    cx.simulate_command_keys(true);
    typed(&mut cx, "example.com");
    let shown = |cx: &mut TestAppContext| {
        cx.update(&browser, |browser, _, _| (browser.tabs.len(), browser.at))
    };
    cx.simulate_focus("browser");
    cx.update(&browser, |browser, _, _| {
        let consumed = browser.consumed_keys();
        assert!(consumed.contains(&"secondary-t"));
        for desks in ["secondary-1", "secondary-9", "ctrl-tab"] {
            assert!(
                !consumed.contains(&desks),
                "with one tab {desks} is the desk's"
            );
        }
    });
    cx.simulate_key_down("browser", "cmd-t");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (2, 1), "⌘T opens a new tab and shows it");
    assert_eq!(cx.focused().and_then(wire::Node::key), Some("address"));
    typed(&mut cx, "example.org");
    cx.simulate_focus("browser");
    cx.simulate_key_down("browser", "cmd-t");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx), (3, 2));
    assert_eq!(page_at(&cx, "page-1"), "https://example.org");
    cx.simulate_focus("browser");
    for (stroke, at) in [
        ("cmd-1", 0),
        ("cmd-9", 2),
        ("cmd-2", 1),
        ("cmd-8", 1),
        ("ctrl-tab", 2),
        ("ctrl-tab", 0),
        ("ctrl-shift-tab", 2),
    ] {
        cx.simulate_key_down("browser", stroke);
        cx.run_until_parked();
        assert_eq!(shown(&mut cx), (3, at), "{stroke}");
    }
}

#[test]
fn a_device_not_listed_yet_signs_its_browser_entry_at_a_press_and_publishes_it() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<view::methods::HostRandom>(|n| Ok(vec![7; n as usize]));
    cx.host()
        .handle::<view::methods::KeySign>(|_| Ok(vec![1; 64]));
    cx.host()
        .handle::<view::methods::Submit<identity::Identity>>(|_| {
            Ok(view::methods::Submitted::Applied {
                frame: [0; 32],
                until: 1,
                output: Vec::new(),
            })
        });
    let entered = Rc::new(Cell::new(false));
    let listing = entered.clone();
    cx.host()
        .handle::<view::methods::Query<identity::Identity>>(move |query| match query {
            identity::Query::Devices { .. } => {
                let entry = identity::DeviceEntry {
                    program: sync::PROGRAM.into(),
                    agreement_key: seal::device_public(&[7; 32]),
                    mls_signature_key: [0; 32],
                    signature: vec![1; 64],
                    added_at: 1,
                };
                let device = identity::Device {
                    account: 18,
                    key: vec![2; 32],
                    kind: identity::DeviceKind::Person,
                    entries: vec![entry],
                };
                let items = listing.get().then_some(device).into_iter().collect();
                Ok(identity::Reply::Devices(identity::PageResponse {
                    height: 1,
                    items,
                    next: None,
                }))
            }
            _ => Err(view::host::Error::new(
                "unexpected",
                "only the devices are asked",
            )),
        });
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    cx.update(&browser, |browser, _, cx| {
        browser.session = view::methods::Session {
            chain_id: "testnet#0a1b2c3d".into(),
            signer: "02".repeat(32),
            account: Some(18),
            ..Default::default()
        };
        browser.me = Some(18);
        browser.synced(Ok(sync::Synced::Unlisted), cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text(sync::JOIN), "{:?}", cx.texts());
    cx.simulate_click("sync-join");
    cx.run_until_parked();
    let public = seal::device_public(&[7; 32]);
    let signed = cx.host().requests::<view::methods::KeySign>();
    assert_eq!(
        signed.len(),
        1,
        "the press signs this device's browser entry once"
    );
    assert_eq!(signed[0].purpose, identity::DEVICE_ENTRY_PURPOSE);
    let message = identity::device_entry_message(b"testnet", 18, &[2; 32], &public, &[0; 32]);
    assert_eq!(signed[0].message, message);
    let published = cx
        .host()
        .requests::<view::methods::Submit<identity::Identity>>();
    assert_eq!(
        published,
        [identity::Op::PublishDeviceEntry {
            kind: identity::DeviceKind::Person,
            program: sync::PROGRAM.into(),
            agreement_key: public,
            mls_signature_key: [0; 32],
            signature: vec![1; 64],
        }]
    );
    assert!(
        cx.has_text(sync::JOIN),
        "the press waits for a block to hold the entry: {:?}",
        cx.texts()
    );
    entered.set(true);
    cx.host()
        .stream::<view::methods::Changes<identity::Identity>>()
        .send(Some(view::methods::Change {
            height: 2,
            keys: Vec::new(),
        }));
    cx.run_until_parked();
    assert!(!cx.has_text(sync::JOIN), "{:?}", cx.texts());
}

#[test]
fn the_folder_is_judged_once_a_block_holds_its_guard_not_at_its_receipt() {
    let mut cx = TestAppContext::new();
    let folder = "/home/ada/.browser";
    let held = Rc::new(Cell::new(false));
    cx.host()
        .handle::<view::methods::HostRandom>(|n| Ok(vec![7; n as usize]));
    cx.host()
        .handle::<view::methods::Submit<files::Files>>(|_| {
            Ok(view::methods::Submitted::Applied {
                frame: [0; 32],
                until: 10,
                output: Vec::new(),
            })
        });
    let guard = held.clone();
    cx.host()
        .handle::<view::methods::Query<files::Files>>(move |query| match query {
            files::Query::Owner { .. } => Ok(files::Reply::Owner(Some(files::Party::Account(18)))),
            files::Query::Guarded { .. } => Ok(files::Reply::Guarded(
                guard.get().then(|| folder.to_owned()),
            )),
            files::Query::Stat { .. } => Ok(files::Reply::Stat {
                snapshot: None,
                entry: None,
            }),
            _ => Err(view::host::Error::new(
                "unexpected",
                "a files read sync makes no",
            )),
        });
    let policy = held.clone();
    cx.host()
        .handle::<view::methods::Query<ownership::Ownership>>(move |query| match query {
            ownership::Query::Effective { .. } => {
                Ok(ownership::Reply::Policy(policy.get().then(|| {
                    ownership::Policy {
                        id: 29,
                        owner: ownership::Party::Account(18),
                        name: "Only me".into(),
                        write: ownership::Writers::Owner,
                        retired: false,
                        switched_to: None,
                    }
                })))
            }
            _ => Err(view::host::Error::new(
                "unexpected",
                "an ownership read sync makes no",
            )),
        });
    cx.host()
        .handle::<view::methods::Query<identity::Identity>>(|query| match query {
            identity::Query::Profile { number } => {
                Ok(identity::Reply::Profile(Some(identity::Profile {
                    number,
                    name: "ada".into(),
                    kind: identity::Kind::User,
                })))
            }
            identity::Query::Devices { .. } => {
                Ok(identity::Reply::Devices(identity::PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                }))
            }
            _ => Err(view::host::Error::new(
                "unexpected",
                "an identity read sync makes no",
            )),
        });
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    cx.update(&browser, |browser, _, cx| {
        browser.me = Some(18);
        browser.kept_read = true;
        browser.marks_read = true;
        browser.sync(cx);
    });
    cx.run_until_parked();
    let guards = cx.host().requests::<view::methods::Submit<files::Files>>();
    assert!(
        matches!(guards.as_slice(), [files::Op::Guard { path }] if path == folder),
        "sync guards the folder once"
    );
    assert!(
        !cx.has_text(sync::OPEN),
        "nothing is judged at the guard's receipt: {:?}",
        cx.texts()
    );
    held.set(true);
    cx.host()
        .stream::<view::methods::Changes<files::Files>>()
        .send(Some(view::methods::Change {
            height: 5,
            keys: Vec::new(),
        }));
    cx.run_until_parked();
    assert!(!cx.has_text(sync::OPEN), "{:?}", cx.texts());
    assert!(
        cx.has_text(sync::JOIN),
        "the guarded folder is this account's alone, so this unlisted device may join: {:?}",
        cx.texts()
    );
}

#[test]
fn a_press_whose_entry_no_block_took_by_its_until_lets_the_next_press_sign_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<view::methods::HostRandom>(|n| Ok(vec![7; n as usize]));
    cx.host()
        .handle::<view::methods::KeySign>(|_| Ok(vec![1; 64]));
    cx.host()
        .handle::<view::methods::Submit<identity::Identity>>(|_| {
            Ok(view::methods::Submitted::InDoubt {
                frame: [0; 32],
                until: 10,
            })
        });
    cx.host()
        .handle::<view::methods::Query<identity::Identity>>(|query| match query {
            identity::Query::Devices { .. } => {
                Ok(identity::Reply::Devices(identity::PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                }))
            }
            _ => Err(view::host::Error::new(
                "unexpected",
                "only the devices are asked",
            )),
        });
    let browser = cx.open::<Browser>();
    cx.run_until_parked();
    cx.update(&browser, |browser, _, cx| {
        browser.session = view::methods::Session {
            chain_id: "testnet#0a1b2c3d".into(),
            signer: "02".repeat(32),
            account: Some(18),
            ..Default::default()
        };
        browser.me = Some(18);
        browser.synced(Ok(sync::Synced::Unlisted), cx);
        cx.notify();
    });
    cx.run_until_parked();
    let heads = cx.host().stream::<view::methods::ChainHeads>();
    let head = |height| view::methods::Head {
        height,
        time: 0,
        id: [0; 32],
    };
    cx.simulate_click("sync-join");
    cx.run_until_parked();
    heads.send(head(10));
    cx.run_until_parked();
    cx.simulate_click("sync-join");
    cx.run_until_parked();
    let signed = cx.host().requests::<view::methods::KeySign>();
    assert_eq!(
        signed.len(),
        1,
        "a press waits while the chain is at its until"
    );
    heads.send(head(11));
    cx.run_until_parked();
    assert!(cx.has_text(sync::JOIN), "{:?}", cx.texts());
    cx.simulate_click("sync-join");
    cx.run_until_parked();
    let signed = cx.host().requests::<view::methods::KeySign>();
    assert_eq!(
        signed.len(),
        2,
        "past its until with identity silent, the press lapsed and the next one signs"
    );
}

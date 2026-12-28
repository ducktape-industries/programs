//! A file or a folder in a link's card: what it holds and nothing of its screen, on a phone and in a
//! window, with none of Files' own first screen on the way there.
use view::methods::{Framing, FramingGiven, HostRoute, LinkPlace};

use super::desktop::{answers_held_reads, holds_reads};
use super::*;
use crate::actions::PAGES;
use crate::words;

const PHONE: (f32, f32) = (342., 281.);
const WINDOW: (f32, f32) = (760., 300.);

/// What stands around a file or a folder on its own screen, and what is drawn before one is opened.
const THE_SCREENS_OWN: [&str; 18] = [
    "files",
    "files-bar",
    "files-main",
    "files-page",
    "files-split",
    "files-crumbs",
    "files-path",
    "files-linked",
    "files-file",
    "files-file-title",
    "files-folder",
    "files-shown-as",
    "files-edit-in-pages",
    "files-zoom-in",
    "files/save",
    "files/actions",
    "files/place/home",
    "files/place/shared",
];

fn unframed(net: &Network, size: (f32, f32)) -> TestAppContext {
    let mut cx = opened(net, size, |_| {});
    cx.run_until_parked();
    cx
}

/// Files as an embed opens it, its own reads met by `reads`.
fn opened(net: &Network, size: (f32, f32), reads: impl Fn(&TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    reads(&cx);
    cx.host()
        .refuse::<HostRandom>("unsupported", "this host draws no keys");
    cx.host().runs(&[PAGES]);
    let sessions = cx.host().stream::<HostSession>();
    let _ = cx.host().stream::<HostRoute>();
    let _ = cx.host().stream::<FramingGiven>();
    cx.simulate_resize(size.0, size.1);
    cx.open::<Files>();
    cx.simulate_touch(size == PHONE);
    sessions.send(on_a_chain(net));
    cx
}

fn in_the_card(cx: &mut TestAppContext, route: &str) {
    is_told_of_the_card(cx, route);
    cx.run_until_parked();
}

fn is_told_of_the_card(cx: &TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.into());
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
}

fn carded(net: &Network, size: (f32, f32), route: &str) -> TestAppContext {
    let mut cx = unframed(net, size);
    in_the_card(&mut cx, route);
    cx
}

fn shows_nothing_of_the_screen(cx: &TestAppContext, size: (f32, f32)) {
    for part in THE_SCREENS_OWN {
        assert!(cx.find(part).is_none(), "{part} at {size:?}");
    }
    assert!(cx.back_handler().is_none(), "nothing leads back out of it");
}

#[test]
fn a_file_shows_what_it_holds_and_nothing_of_its_screen() {
    let net = with_guide();
    for size in [PHONE, WINDOW] {
        let cx = carded(&net, size, "home/dev/docs/guide.md");
        assert_eq!(cx.texts()[0], "Guide", "{:?}", cx.texts());
        assert!(
            !shows(&cx, "guide.md"),
            "the card says it: {:?}",
            cx.texts()
        );
        shows_nothing_of_the_screen(&cx, size);
        let card = cx.style("files-card");
        assert!(card.size.height.is_none(), "it is as tall as what it holds");
        let cx = carded(&net, size, "home/dev/notes.txt");
        assert_eq!(cx.texts(), [NOTES]);
        shows_nothing_of_the_screen(&cx, size);
        let cx = carded(&net, size, "shared/dot.png");
        assert!(cx.find("files-picture").is_some(), "{:?}", cx.texts());
        shows_nothing_of_the_screen(&cx, size);
    }
}

#[test]
fn a_file_it_cannot_show_is_downloaded_from_the_card_and_one_that_is_gone_says_so() {
    let net = seeded();
    for size in [PHONE, WINDOW] {
        let mut cx = carded(&net, size, "shared/blob.bin");
        assert!(cx.has_text(words::not_shown(true)), "{:?}", cx.texts());
        cx.host().never::<view::methods::FileSave>();
        cx.simulate_click("files-not-shown-save");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<view::methods::FileSave>().len(), 1);
        let cx = carded(&net, size, "home/dev/gone.txt");
        assert_eq!(cx.texts(), [say!(nothing_is_at_this_path)]);
        shows_nothing_of_the_screen(&cx, size);
    }
}

#[test]
fn a_card_opens_once_in_whatever_order_its_answers_land() {
    let net = with_guide();
    for size in [PHONE, WINDOW] {
        for route in ["home/dev/docs/guide.md", "shared/dot.png", "home/dev"] {
            for is_last_first in [false, true] {
                let mut cx = unframed(&net, size);
                is_told_of_the_card(&cx, route);
                cx.opens_in_one_move(is_last_first);
            }
        }
    }
}

#[test]
fn a_folder_shows_its_rows_and_each_opens_in_the_app() {
    let net = seeded();
    for size in [PHONE, WINDOW] {
        let mut cx = carded(&net, size, "home/dev");
        assert_eq!(cx.texts()[0], "docs", "{:?}", cx.texts());
        assert!(cx.has_text("notes.txt"));
        shows_nothing_of_the_screen(&cx, size);
        cx.simulate_click("files/entry/notes.txt");
        cx.run_until_parked();
        let opened = crate::actions::link(&on_a_chain(&net).chain_id, "/home/dev/notes.txt");
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            [opened.expect("a link")]
        );
        assert!(cx.has_text("docs"), "the card stays: {:?}", cx.texts());
    }
}

#[test]
fn a_link_in_a_file_opens_in_the_app() {
    let net = with_guide();
    let mut cx = carded(&net, WINDOW, "home/dev/docs/guide.md");
    cx.simulate_rich_click("files-markdown-1", 0);
    cx.run_until_parked();
    let opened = crate::actions::link(&on_a_chain(&net).chain_id, "/home/dev/notes.txt");
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        [opened.expect("a link")]
    );
    assert_eq!(cx.texts()[0], "Guide", "the card stays");
}

#[test]
fn nothing_is_drawn_until_the_host_says_what_frames_it_and_no_first_screen_on_the_way() {
    let net = seeded();
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(&net, size);
        let root = &cx.styles()[cx.root().style().expect("the root is styled")];
        assert!(root.size.height.is_none(), "it would take the whole card");
        assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
        holds_reads(&cx);
        in_the_card(&mut cx, "home/dev/notes.txt");
        assert!(cx.texts().is_empty(), "{:?}", cx.texts());
        shows_nothing_of_the_screen(&cx, size);
        answers_held_reads(&mut cx, &net);
        assert_eq!(cx.texts(), [NOTES]);
    }
}

#[test]
fn a_path_named_before_anything_is_read_is_read_in_the_card_and_says_why_where_it_could_not_be() {
    let refuses = |cx: &TestAppContext| {
        cx.host()
            .refuse::<view::methods::Query<files::Files>>("unavailable", "the node is away")
    };
    let net = seeded();
    for size in [PHONE, WINDOW] {
        let mut cx = opened(&net, size, holds_reads);
        in_the_card(&mut cx, "home/dev/notes.txt");
        assert!(cx.texts().is_empty(), "{:?}", cx.texts());
        answers_held_reads(&mut cx, &net);
        assert_eq!(cx.texts(), [NOTES]);
        let mut cx = opened(&net, size, refuses);
        in_the_card(&mut cx, "home/dev/notes.txt");
        let why = cx.find("files-linked-refused");
        assert!(why.is_some(), "{:?}", cx.texts());
        shows_nothing_of_the_screen(&cx, size);
        holds_reads(&cx);
        cx.simulate_click("files-linked-retry");
        cx.run_until_parked();
        assert!(cx.is_reading(say!(reading)), "{:?}", cx.texts());
        answers_held_reads(&mut cx, &net);
        assert_eq!(cx.texts(), [NOTES]);
    }
}

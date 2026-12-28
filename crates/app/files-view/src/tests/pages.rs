//! A file that is a page: the room it fills under its head, its code read whole and drawn a part at a
//! time, and one inside a zip, which files knows nothing of.
use view::methods::{ClipboardWrite, HostRoute, LinkAsk, LinkContent, LinkRead};
use view::wire::{Event, ListRequest};
use view::{px, relative, wire};

use super::*;
use crate::state::PREVIEW;
use crate::words;

const WIDE: f32 = 1440.;
const INDEX: &str = "<p>the site</p>";

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn a_link_opens(net: &Network, touch: bool, path: &str) -> TestAppContext {
    let mut cx = opened_as(net, on_a_chain(net), touch);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.host().handle::<LinkRead>(in_the_zip);
    if !touch {
        cx.simulate_resize(WIDE, 900.);
    }
    cx.host().stream::<HostRoute>().send(path.into());
    cx.run_until_parked();
    cx
}

/// The host's side of a zip that holds one page, which it answers in two parts.
fn in_the_zip(ask: LinkAsk) -> Result<LinkContent, view::host::Error> {
    let is_the_page = ask.link.ends_with("/files/home/dev/site.zip/index.html");
    let (status, held) = match is_the_page {
        true => (200, INDEX.as_bytes()),
        false => (404, "no such file".as_bytes()),
    };
    let from = ask.offset as usize;
    let to = held.len().min(from + 8);
    Ok(LinkContent {
        status,
        content_type: None,
        total: Some(held.len() as u64),
        body: held[from..to].to_vec(),
        next: (to < held.len()).then_some(to as u64),
    })
}

fn long_page() -> String {
    let line = "<p>one more line</p>\n";
    let lines = PREVIEW as usize / line.len() + 1;
    format!("{}<p>its end</p>", line.repeat(lines))
}

fn come_into_sight(cx: &mut TestAppContext, list: &str, last: bool) {
    const ROWS: usize = 8;
    let wire::Node::List {
        request_handler: handler,
        item_count,
        ..
    } = *cx.node(list)
    else {
        panic!("{list} is a list: {:?}", cx.texts());
    };
    let start = usize::from(last) * (item_count - ROWS);
    let request = ListRequest {
        start,
        end: start + ROWS,
    };
    cx.tick(vec![Event::ListRequest { handler, request }]);
    cx.run_until_parked();
}

fn holding(files: &[(&str, &[u8])]) -> Network {
    let net = seeded();
    let puts = files.iter().map(|(path, bytes)| put(&net, path, bytes));
    let puts = puts.collect();
    commit(&net, net.me(), "Pages", puts);
    net
}

#[test]
fn a_page_fills_the_room_under_its_head_beside_a_list_and_alone() {
    let net = holding(&[("/home/dev/board.html", b"<p>the board</p>")]);
    let mut cx = a_link_opens(&net, false, "home/dev/board.html");
    for has_a_list in [false, true] {
        assert_eq!(cx.find("files-list").is_some(), has_a_list);
        let height = cx.style("files-html").min_size.height;
        assert_eq!(height, Some(relative(1.).into()), "all its room");
        let right = cx.style("files-html").margin.right;
        assert_eq!(right, Some(px(-16.).into()), "to the edge of the pane");
        let across = cx.style("files-page-room").overflow.x;
        let scrolls = Some(wire::gpui::Overflow::Scroll);
        assert_ne!(across, scrolls, "no bar under the page");
        assert!(cx.find("files-policy").is_some(), "{:?}", cx.texts());
        assert!(cx.find("files/save").is_some(), "{:?}", cx.texts());
        press(&mut cx, "files-code");
        assert!(cx.has_text("<p>the board</p>"), "{:?}", cx.texts());
        assert!(cx.find("files/save").is_some(), "its head stays");
        press(&mut cx, "files-preview");
        assert!(cx.find("files-html").is_some(), "{:?}", cx.texts());
        press(&mut cx, "files/crumb:/home/dev");
        press(&mut cx, "files/entry/board.html");
    }
    cx.simulate_resize(480., 900.);
    cx.run_until_parked();
    assert!(cx.find("files-list").is_none(), "{:?}", cx.texts());
    let height = cx.style("files-html").min_size.height;
    assert_eq!(height, Some(relative(1.).into()), "in a narrow pane too");
}

#[test]
fn a_link_named_as_a_page_that_reaches_nothing_says_where_it_points() {
    let net = seeded();
    let link = Change::Symlink {
        path: "/home/dev/board.html".into(),
        target: "/home/dev/gone.html".into(),
    };
    commit(&net, net.me(), "Link the board", vec![link]);
    for touch in [false, true] {
        let cx = a_link_opens(&net, touch, "home/dev/board.html");
        assert!(cx.has_text("/home/dev/gone.html"), "{:?}", cx.texts());
        for of_a_page in ["files-html", "files-code"] {
            assert!(cx.find(of_a_page).is_none(), "touch: {touch}, {of_a_page}");
        }
    }
}

#[test]
fn a_long_page_s_code_is_read_whole_drawn_a_part_at_a_time_and_copied_whole() {
    let page = long_page();
    let net = holding(&[("/home/dev/long.html", page.as_bytes())]);
    for (touch, list) in [(false, "files-text"), (true, "files-page")] {
        let mut cx = a_link_opens(&net, touch, "home/dev/long.html");
        assert!(cx.find("files-copy-code").is_none(), "no code shows");
        press(&mut cx, "files-code");
        assert!(!shows(&cx, "Showing the first"), "touch: {touch}");
        assert!(shows(&cx, "<p>one more line</p>"), "touch: {touch}");
        let drawn: usize = cx.texts().iter().map(String::len).sum();
        assert!(drawn < page.len() / 2, "touch: {touch}, {drawn} bytes");
        come_into_sight(&mut cx, list, true);
        assert!(shows(&cx, "<p>its end</p>"), "touch: {touch}");
        come_into_sight(&mut cx, list, false);
        press(&mut cx, "files-copy-code");
        let copied = cx.host().requests::<ClipboardWrite>();
        assert!(copied == [page.as_str()], "touch: {touch}");
        assert_eq!(cx.answers(), [(1, words::COPIED)]);
        press(&mut cx, "files-preview");
        assert!(cx.find("files-html").is_some(), "touch: {touch}");
    }
}

#[test]
fn a_page_in_a_zip_opens_by_its_link_and_its_path_leads_to_the_zip() {
    let net = holding(&[("/home/dev/site.zip", b"a zip")]);
    let index = "home/dev/site.zip/index.html";
    for touch in [false, true] {
        let mut cx = a_link_opens(&net, touch, index);
        let Some(wire::Node::Artifact { link, .. }) = cx.find("files-html") else {
            panic!("the page: {:?}", cx.texts());
        };
        assert!(link.ends_with(index), "{link}");
        for whole_file in ["files/save", "files-policy"] {
            assert!(cx.find(whole_file).is_none(), "{whole_file}");
        }
        press(&mut cx, "files-code");
        assert!(cx.has_text(INDEX), "{:?}", cx.texts());
    }
    let mut cx = a_link_opens(&net, false, index);
    press(&mut cx, "files/crumb:/home/dev/site.zip");
    assert!(cx.find("files-html").is_none(), "{:?}", cx.texts());
    assert!(cx.find("files/save").is_some(), "the zip itself is a file");
    let cx = a_link_opens(&net, false, "home/dev/site.zip/none.html");
    assert!(cx.find("files-gone").is_some(), "{:?}", cx.texts());
}

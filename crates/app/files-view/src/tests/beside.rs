//! A list with what was opened from it standing beside it, in a wide pane: what a press leaves where
//! it was, what each column's buttons act on, and what the empty column says.
use std::cell::Cell;
use std::rc::Rc;

use view::methods::{ClipboardWrite, Query};
use view::prelude::px;
use view::wire::Node;
use view::{StyleRefinement, Styled};

use super::desktop::held;
use super::*;
use crate::words;
use crate::write::{Thing, Write};

const WIDE: f32 = 1440.;
const ROWS: &str = "files-entries";

/// A node by its key, its style and its own words.
type Look = (Option<String>, Option<StyleRefinement>, Option<String>);

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn beside(net: &Network) -> TestAppContext {
    let mut cx = desktop_at(net, WIDE);
    press(&mut cx, "files/place/home");
    cx
}

fn looks(cx: &TestAppContext, node: &Node) -> Vec<Look> {
    let style = node.style().map(|style| cx.styles()[style].clone());
    let words = match node {
        Node::Text(text) => Some(text.content.clone()),
        _ => None,
    };
    let own = (node.key().map(str::to_owned), style, words);
    let within = node.children().iter().flat_map(|child| looks(cx, child));
    std::iter::once(own).chain(within).collect()
}

fn over_the_rows(cx: &TestAppContext) -> Vec<Look> {
    let over = cx.node("files-folder").children().iter();
    let over = over.take_while(|node| node.key() != Some(ROWS));
    over.flat_map(|node| looks(cx, node)).collect()
}

fn aloud(node: &Node) -> Vec<String> {
    let said = node.interactivity().filter(|said| said.on_click.is_some());
    let name = said.and_then(|said| said.aria.label.as_ref());
    let within = node.children().iter().flat_map(aloud);
    (name.map(ToString::to_string).into_iter())
        .chain(within)
        .collect()
}

fn rename(path: &str) -> String {
    words::called_aloud(&Write::Rename { path: path.into() })
}

fn removal(path: &str) -> String {
    words::called_aloud(&Write::Remove {
        path: path.into(),
        thing: Thing::File { exec: false },
    })
}

#[test]
fn nothing_over_a_folders_rows_moves_as_a_file_opens_from_it() {
    let net = seeded();
    guarded(&net, net.me(), "/home/dev/team");
    let note = put(&net, "/home/dev/team/todo.txt", b"ship it");
    commit(&net, net.me(), "A list", vec![note]);
    let mut cx = beside(&net);
    for (folder, file) in [(None, "notes.txt"), (Some("team"), "todo.txt")] {
        if let Some(name) = folder {
            press(&mut cx, &format!("files/entry/{name}"));
        }
        let row = format!("files/entry/{file}");
        let before = over_the_rows(&cx);
        press(&mut cx, &row);
        assert!(cx.find("files-file").is_some(), "{:?}", cx.texts());
        assert_eq!(over_the_rows(&cx), before);
        let opened = cx.interactivity(&row).aria.selected;
        assert_eq!(opened, Some(true), "its row is marked");
    }
}

#[test]
fn each_columns_buttons_act_on_the_path_it_shows() {
    let net = with_guide();
    let mut cx = beside(&net);
    press(&mut cx, "files/entry/docs");
    press(&mut cx, "files/entry/plan.md");
    let names = aloud(cx.root());
    for path in ["/home/dev/docs", "/home/dev/docs/plan.md"] {
        let (guard, copy) = (words::guard_aloud(path), words::copy_aloud(path));
        for name in [rename(path), removal(path), guard, copy] {
            let holds = names.iter().filter(|held| **held == name).count();
            assert_eq!(holds, 1, "{name}: {names:?}");
        }
    }
    press(&mut cx, &words::guard_aloud("/home/dev/docs/plan.md"));
    let own = |path: &str| guard_at(&net, path).0.as_deref() == Some(path);
    assert!(own("/home/dev/docs/plan.md") & !own("/home/dev/docs"));
    press(&mut cx, &removal("/home/dev/docs/plan.md"));
    press(&mut cx, "files/write/submit");
    assert!(cx.find("files/entry/plan.md").is_none());
    assert!(
        cx.find("files/entry/guide.md").is_some(),
        "its folder stays"
    );
    assert!(cx.find("files-file").is_none());
}

#[test]
fn the_path_a_column_copies_is_its_own_and_its_button_alone_says_so() {
    let net = seeded();
    let mut cx = beside(&net);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "files/entry/notes.txt");
    press(&mut cx, "files-path");
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["/home/dev"]);
    assert_eq!(cx.answers(), [(1, say!(copied))]);
}

#[test]
fn a_folder_renamed_or_deleted_takes_the_file_open_beside_it_along() {
    let net = seeded();
    let mut cx = beside(&net);
    press(&mut cx, "files/entry/docs");
    press(&mut cx, "files/entry/plan.md");
    press(&mut cx, &rename("/home/dev/docs"));
    cx.simulate_input("files/write/name", "/home/dev/papers");
    press(&mut cx, "files/write/submit");
    assert_eq!(held(&net, "/home/dev/papers/plan.md"), b"# Plan");
    assert!(cx.find("files-file").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files/entry/plan.md").is_some());
    assert!(aloud(cx.root()).contains(&rename("/home/dev/papers")));
    assert!(
        !cx.has_text(say!(nothing_is_at_this_path)),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, &removal("/home/dev/papers"));
    press(&mut cx, "files/write/submit");
    assert!(cx.find("files-file").is_none(), "{:?}", cx.texts());
    assert!(cx.find("files/entry/notes.txt").is_some());
    assert!(cx.find("files/entry/papers").is_none());
}

#[test]
fn a_file_under_its_folders_guard_says_who_can_edit_as_soon_as_it_opens() {
    const ITS_ROW: &str = "Reading who can edit it";
    let net = seeded();
    guarded(&net, net.me(), "/home/dev/team");
    let note = put(&net, "/home/dev/team/todo.txt", b"ship it");
    commit(&net, net.me(), "A list", vec![note]);
    let mut cx = beside(&net);
    let answered = Rc::new(Cell::new(1_u32));
    let (chain, left) = (net.clone(), answered.clone());
    cx.host()
        .handle_or_hold::<Query<ownership_role::Contract>>(move |query| {
            if matches!(query, ownership_role::Query::Rule { .. }) {
                left.set(left.get().checked_sub(1)?);
            }
            Some(chain.query(ownership::PROGRAM, &query))
        });
    press(&mut cx, "files/entry/team");
    let waits = "the page was read, and its row is still to be";
    assert!(cx.is_reading(ITS_ROW), "{waits}: {:?}", cx.texts());
    answered.set(100);
    cx.host().answer_held::<Query<ownership_role::Contract>>();
    cx.run_until_parked();
    answered.set(1);
    press(&mut cx, "files/entry/todo.txt");
    assert!(cx.find("files-file").is_some(), "{:?}", cx.texts());
    assert!(!cx.is_reading(ITS_ROW), "{:?}", cx.texts());
    let rows = cx.texts().into_iter();
    let rows = rows
        .filter(|text| text == policy_view::item::WHO.said())
        .count();
    assert_eq!(rows, 2, "{:?}", cx.texts());
}

#[test]
fn a_list_asks_for_a_pick_only_while_it_has_a_row_to_pick() {
    let net = seeded();
    let empty = Change::Mkdir {
        path: "/home/dev/empty".into(),
    };
    commit(&net, net.me(), "Make room", vec![empty]);
    let mut cx = beside(&net);
    assert!(cx.has_text(say!(open_file_to_see_it)), "{:?}", cx.texts());
    press(&mut cx, "files/entry/empty");
    assert!(cx.has_text(say!(nothing_here_yet)), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(open_file_to_see_it)));
    press(&mut cx, "files/tab/history");
    assert!(
        cx.has_text(say!(open_snapshot_to_see_what)),
        "{:?}",
        cx.texts()
    );
    let mut cx = desktop_at(&unwritten(), WIDE);
    press(&mut cx, "files/tab/history");
    assert!(
        !cx.has_text(say!(open_snapshot_to_see_what)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_picture_is_drawn_whole_before_its_room_is_heard() {
    let net = seeded();
    let photo = put(&net, "/home/dev/photo.png", &png_of(800, 600));
    commit(&net, net.me(), "A photo", vec![photo]);
    let mut cx = beside(&net);
    press(&mut cx, "files/entry/photo.png");
    let share = |cx: &TestAppContext| cx.texts().into_iter().find(|text| text.ends_with('%'));
    let own = StyleRefinement::default().w(px(800.)).max_w_full();
    let drawn = cx.style("files-picture");
    assert_eq!(drawn.size.width, own.size.width);
    assert_eq!(drawn.max_size.width, own.max_size.width);
    assert_eq!(share(&cx), None, "nothing says how much of it is seen");
    cx.simulate_bounds("files-picture-width", (0., 0.), (400., 1.));
    let own = StyleRefinement::default().w(px(400.));
    assert_eq!(cx.style("files-picture").size.width, own.size.width);
    assert_eq!(share(&cx).as_deref(), Some("50%"));
}

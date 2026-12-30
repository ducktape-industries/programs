//! What a host reads, files and calls moved of the tree it holds, for the patches of one frame.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use view_wire::{
    Aria, ContainerNode, ElementIdWire, Frame, Held, ImageData, ImageObjectFit, ImageStyle,
    Interactivity, ListAlignment, ListSizingBehavior, Moved, Node, Patch, Refused, StyleId,
    TextNode, sanitize,
};

mod common;
use common::{PLAIN, held as table, patched};

struct Counting;
thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATED.try_with(|allocated| allocated.set(allocated.get() + layout.size()));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

const UNREAD: StyleId = StyleId(7);

fn name(name: &str) -> ElementIdWire {
    ElementIdWire::Name(name.to_owned().into())
}

fn text(content: &str, style: StyleId) -> Node {
    Node::Text(TextNode {
        id: None,
        style,
        content: content.into(),
        transform: None,
    })
}

fn container(id: Option<&str>, children: Vec<Node>) -> Node {
    Node::Container(ContainerNode {
        id: id.map(name),
        style: PLAIN,
        interactivity: None,
        children,
    })
}

fn list(start: usize, rows: Vec<Node>) -> Node {
    Node::List {
        id: name("rows"),
        path: vec![name("rows")],
        item_count: 100_000,
        alignment: ListAlignment::Top,
        overdraw: 0.,
        sizing: ListSizingBehavior::Auto,
        following_tail: false,
        revision: 0,
        commands: Vec::new(),
        request_handler: 1,
        scroll_handler: None,
        range_start: start,
        style: PLAIN,
        interactivity: None,
        children: rows,
    }
}

fn page(rows: usize) -> Held {
    let row = |row: usize| {
        let words = container(None, vec![text("words", UNREAD)]);
        container(
            Some(&format!("row-{row}")),
            vec![words, text("end", UNREAD)],
        )
    };
    Held::new(container(None, vec![list(0, (0..rows).map(row).collect())]))
}

fn letter(row: u32) -> Vec<Patch> {
    vec![Patch::Props {
        path: vec![0, row, 0, 0],
        node: text("words!", PLAIN),
    }]
}

fn paths(paths: &[&[ElementIdWire]]) -> Vec<Vec<ElementIdWire>> {
    paths.iter().map(|path| path.to_vec()).collect()
}

fn sorted<'a>(paths: impl Iterator<Item = &'a Vec<ElementIdWire>>) -> Vec<Vec<ElementIdWire>> {
    let mut paths: Vec<_> = paths.cloned().collect();
    paths.sort_by_key(|path| format!("{path:?}"));
    paths
}

#[test]
fn a_letter_in_a_long_page_reads_nothing_that_stands() {
    let mut allocated = Vec::new();
    for rows in [60, 6_000] {
        let page = page(rows);
        let table = table();
        let before = ALLOCATED.get();
        let (page, moved, _) = page
            .apply(letter(50), &table)
            .expect("the rows that stand name a style no table holds, and are not asked");
        allocated.push(ALLOCATED.get() - before);
        let row = [name("rows"), name("row-50")];
        assert_eq!(sorted(moved.own()), paths(&[&row]));
        assert_eq!(moved.anew().count(), 0);
        let words = page.find(&row).map(|row| &row.children()[0].children()[0]);
        assert_eq!(words, Some(&text("words!", PLAIN)));
    }
    assert_eq!(
        allocated[0], allocated[1],
        "a longer page costs a letter more"
    );
}

#[test]
fn a_row_put_in_or_moved_leaves_the_names_of_the_others() {
    let row = |row: &str| container(Some(row), vec![text(row, PLAIN)]);
    let before = Held::new(list(0, ["a", "b", "c"].map(row).to_vec()));
    let patches = vec![
        Patch::Insert {
            path: Vec::new(),
            index: 0,
            node: row("new"),
        },
        Patch::Move {
            path: Vec::new(),
            from: 3,
            to: 1,
        },
    ];
    let (after, moved, _) = before.apply(patches, &table()).unwrap();
    assert_eq!(sorted(moved.anew()), paths(&[&[name("rows"), name("new")]]));
    assert_eq!(sorted(moved.own()), paths(&[&[name("rows")]]));
    let stands = ["new", "c", "a", "b"].map(|row| after.row(&[name("rows"), name(row)]));
    assert_eq!(stands, [0, 1, 2, 3].map(Some));
    assert_eq!(after, Held::new(after.root().clone()));
}

#[test]
fn a_row_without_an_id_is_its_place_in_the_list() {
    let rows = |start: usize, count: usize| {
        let row = |row: usize| container(None, vec![text(&format!("row {row}"), PLAIN)]);
        list(start, (start..start + count).map(row).collect())
    };
    let row = |row: u64| vec![name("rows"), ElementIdWire::Integer(row)];
    let (before, scrolled) = (Held::new(rows(50, 4)), Held::new(rows(49, 5)));
    let moved = Moved::between(&before, &scrolled);
    assert_eq!(
        sorted(moved.anew()),
        [row(49)],
        "the others kept their place"
    );

    let put_in = vec![Patch::Insert {
        path: Vec::new(),
        index: 2,
        node: container(None, Vec::new()),
    }];
    let (_, moved, _) = before.apply(put_in, &table()).unwrap();
    assert_eq!(sorted(moved.anew()), [row(52), row(53), row(54)]);
}

#[test]
fn of_two_claims_to_one_node_the_first_in_the_tree_stands() {
    let claim = |id: &str| {
        let mut option = container(Some(id), Vec::new());
        if let Node::Container(option) = &mut option {
            option.interactivity = Some(Box::new(Interactivity {
                aria: Aria {
                    active_descendant: true,
                    ..Aria::default()
                },
                ..Interactivity::default()
            }));
        }
        option
    };
    let menu = |is_focusable: bool, options: Vec<Node>| {
        let mut menu = container(Some("menu"), options);
        if let Node::Container(menu) = &mut menu {
            menu.interactivity = Some(Box::new(Interactivity {
                focusable: is_focusable,
                role: Some(gpui::Role::ListBox),
                ..Interactivity::default()
            }));
        }
        menu
    };
    let claims = |tree: &Held| {
        let mut claims = Vec::new();
        tree.each(&mut |place, node| {
            let interactivity = node.interactivity();
            if interactivity.is_some_and(|given| given.aria.active_descendant) {
                claims.extend(place.path.last().cloned());
            }
        });
        claims
    };
    let tree = container(None, vec![claim("above"), menu(true, vec![claim("one")])]);
    let tree = Held::new(tree);
    let earlier = Patch::Insert {
        path: vec![1],
        index: 0,
        node: claim("zero"),
    };
    let (tree, moved, _) = tree.apply(vec![earlier], &table()).unwrap();
    assert_eq!(claims(&tree), ["above", "zero"].map(name));
    assert!(
        moved.touches(&[name("menu"), name("one")]),
        "it lost its claim"
    );

    let opened = Patch::Props {
        path: vec![1],
        node: menu(false, Vec::new()),
    };
    let (tree, moved, _) = tree.apply(vec![opened], &table()).unwrap();
    assert_eq!(
        claims(&tree),
        [name("above")],
        "one node now hears them all"
    );
    assert!(moved.touches(&[name("menu"), name("zero")]));
}

#[test]
fn a_second_sheet_is_refused_wherever_the_first_stands() {
    let sheet = |id: &str| Node::Sheet {
        id: name(id),
        label: None,
        style: PLAIN,
        detents: Vec::new(),
        docks_below: None,
        on_dismiss: None,
        child: Box::new(container(None, Vec::new())),
    };
    let tree = || {
        container(
            None,
            vec![container(Some("body"), Vec::new()), sheet("one")],
        )
    };
    let second = |index: u32| Patch::Insert {
        path: Vec::new(),
        index,
        node: sheet("two"),
    };
    let refused = Err(Refused::Invalid("a second sheet in one frame"));
    for index in [0, 2] {
        assert_eq!(patched(&mut tree(), vec![second(index)], &table()), refused);
    }
    let first_left = Patch::Remove {
        path: Vec::new(),
        index: 1,
    };
    assert!(patched(&mut tree(), vec![second(0), first_left], &table()).is_err());
    let swapped = Patch::Replace {
        path: vec![1],
        node: sheet("two"),
    };
    assert!(patched(&mut tree(), vec![swapped], &table()).is_ok());
}

#[test]
fn a_node_is_found_by_its_whole_path_alone() {
    let draft = container(Some("draft"), Vec::new());
    let room = container(Some("room"), vec![container(None, vec![draft.clone()])]);
    let tree = Held::new(room);
    let whole = [name("room"), name("draft")];
    assert_eq!(tree.find(&whole), Some(&draft));
    assert_eq!(tree.find(&whole[1..]), None);
    assert_eq!(tree.find(&[name("room"), name("other")]), None);
    assert_eq!(tree.find(&[]), Some(tree.root()));
}

#[test]
fn the_picture_a_patch_brings_is_judged_as_its_frame_arrives() {
    let picture = |pixels: usize| Node::Image {
        id: None,
        hash: 1,
        data: Some(ImageData::Rgba {
            width: 1,
            height: 1,
            pixels: vec![0; pixels],
        }),
        label: None,
        image_style: ImageStyle {
            grayscale: false,
            object_fit: ImageObjectFit::Contain,
        },
        loading: false,
        fallback: false,
        state_children: Vec::new(),
        style: PLAIN,
        interactivity: None,
        plays: None,
    };
    let mut frame = Frame {
        patches: vec![Patch::Replace {
            path: vec![0],
            node: container(None, vec![picture(4), picture(3)]),
        }],
        ..Frame::default()
    };
    sanitize(&mut frame, &mut table()).unwrap();
    let brought = frame.patches[0].node().unwrap().children();
    let is_held = |node: &Node| matches!(node, Node::Image { data: Some(_), .. });
    assert!(is_held(&brought[0]));
    assert!(!is_held(&brought[1]), "three bytes are no pixel");
}

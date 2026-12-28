//! A list's rows diff by item index, and by name where rows came or went above them: moving the
//! window a row is a row's worth of patches, and every window move still patches to the new tree.
use std::ops::Range;
use view_wire::{Held, ListAlignment, ListSizingBehavior, Moved, Node, Patch, TextNode};

use crate::common;
use common::{PLAIN, held, patched};

fn list(start: usize, len: usize, edited: Option<usize>) -> Node {
    Node::List {
        id: view_wire::ElementIdWire::Name("rows".into()),
        path: vec![view_wire::ElementIdWire::Name("rows".into())],
        item_count: 100,
        alignment: ListAlignment::Bottom,
        overdraw: 0.,
        sizing: ListSizingBehavior::Infer,
        following_tail: false,
        revision: 0,
        commands: Vec::new(),
        request_handler: 1,
        scroll_handler: None,
        range_start: start,
        style: PLAIN,
        interactivity: Default::default(),
        children: (start..start + len)
            .map(|item| {
                Node::Text(TextNode {
                    id: None,
                    style: PLAIN,
                    content: match edited == Some(item) {
                        true => format!("row {item} edited"),
                        false => format!("row {item}"),
                    },
                    transform: None,
                })
            })
            .collect(),
    }
}

#[test]
fn a_row_scrolled_in_is_one_insert() {
    let mut old = list(50, 24, None);
    let mut new = list(49, 25, None);
    let patches = view_wire::diff(&mut old, &mut new);
    let inserts = patches
        .iter()
        .filter(|p| matches!(p, Patch::Insert { .. }))
        .count();
    assert_eq!(inserts, 1, "{patches:?}");
    assert!(patches.len() <= 2, "{patches:?}");
}

#[test]
fn every_window_move_patches_to_the_new_list() {
    let windows = [
        (50, 24),
        (49, 25),
        (60, 10),
        (40, 40),
        (0, 0),
        (74, 26),
        (0, 64),
        (90, 3),
    ];
    for &(a, n) in &windows {
        for &(b, m) in &windows {
            for edited in [None, Some(55), Some(49)] {
                let mut old = list(a, n, None);
                let mut new = list(b, m, edited);
                let patches = view_wire::diff(&mut old, &mut new);
                patched(&mut old, patches, &held()).unwrap();
                assert_eq!(old, new, "{a}+{n} -> {b}+{m}, edited {edited:?}");
            }
        }
    }
}

/// The messages `sent`, each a row of its name, the first of them at the place `start`.
fn messages(start: usize, sent: Range<usize>) -> Node {
    let mut list = list(start, sent.len(), None);
    let Node::List { children, .. } = &mut list else {
        unreachable!("a list is a list")
    };
    for (row, message) in children.iter_mut().zip(sent) {
        *row = Node::Text(TextNode {
            id: Some(named(message)),
            style: PLAIN,
            content: format!("message {message}"),
            transform: None,
        });
    }
    list
}

fn named(message: usize) -> view_wire::ElementIdWire {
    view_wire::ElementIdWire::Name(format!("message-{message}").into())
}

#[test]
fn rows_that_stand_are_not_sent_again_as_others_come_or_go_above_them() {
    let (short, long) = (messages(0, 36..68), messages(11, 11..68));
    for (old, new) in [(&short, &long), (&long, &short)] {
        let (mut old, mut new) = (old.clone(), new.clone());
        let moved = Moved::between(&Held::new(old.clone()), &Held::new(new.clone()));
        let mut came_or_went: Vec<_> = moved.anew().map(|path| path[1].clone()).collect();
        came_or_went.sort_by_key(|name| format!("{name:?}"));
        assert_eq!(came_or_went, (11..36).map(named).collect::<Vec<_>>());

        let patches = view_wire::diff(&mut old, &mut new);
        let into_a_row = |patch: &Patch| match patch {
            Patch::Replace { path, .. } | Patch::Props { path, .. } => !path.is_empty(),
            _ => false,
        };
        assert!(!patches.iter().any(into_a_row), "{patches:?}");
        patched(&mut old, patches, &held()).unwrap();
        assert_eq!(old, new);
    }
}

#[test]
fn every_page_that_lands_patches_to_the_new_list() {
    let windows = [
        (0, 36..68),
        (11, 11..68),
        (36, 36..83),
        (36, 40..44),
        (0, 0..0),
    ];
    for (a, was) in &windows {
        for (b, now) in &windows {
            let (mut old, mut new) = (messages(*a, was.clone()), messages(*b, now.clone()));
            let patches = view_wire::diff(&mut old, &mut new);
            patched(&mut old, patches, &held()).unwrap();
            assert_eq!(old, new, "{a}, {was:?} -> {b}, {now:?}");
        }
    }
}

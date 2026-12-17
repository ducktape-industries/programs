//! Workspace order, direct folder contents, folding, unread counts and filing a new room.
use super::*;
use crate::room_list::Line;
use hierarchy::{Folder, Hierarchy, Parent, Placed};
use std::collections::{BTreeMap, BTreeSet};
use view::methods::{self, StoreGet, StoreSet};

fn rooms() -> Vec<ChannelInfo> {
    vec![
        channel("general", "general", 3),
        channel("infra", "infra", 4),
        channel("lets-go", "lets-go", 2),
        channel("random", "random", 1),
        channel("ci", "ci", 6),
        channel("dm-7-8", "dm", 1),
    ]
}

fn folder(id: u64, name: &str, position: u8) -> Folder {
    Folder {
        id,
        name: name.to_owned(),
        description: String::new(),
        parent: None,
        position: vec![position],
        changed: hierarchy::Stamp { by: 15, height: 1 },
    }
}

// The workspace: tf (1) files infra and lets-go; engineering (2) files ci and stands first.
fn workspace(cx: &TestAppContext) {
    let filed = BTreeMap::from([
        ("@ducktape-industries/chat/infra".to_owned(), 1u64),
        ("@ducktape-industries/chat/lets-go".to_owned(), 1),
        ("@ducktape-industries/chat/ci".to_owned(), 2),
    ]);
    cx.host()
        .handle::<Ask<hierarchy::Hierarchy>>(move |asked| match asked {
            hierarchy::Query::Where { addresses } => Ok(hierarchy::Reply::Where(
                (addresses.into_iter())
                    .map(|address| {
                        let parent = filed.get(&address).map(|folder| Parent::Folder(*folder));
                        (address, parent)
                    })
                    .collect(),
            )),
            hierarchy::Query::Folder { folder: 1 } => {
                Ok(hierarchy::Reply::Folder(Some(folder(1, "tf", 1))))
            }
            hierarchy::Query::Folder { folder: 2 } => {
                Ok(hierarchy::Reply::Folder(Some(folder(2, "engineering", 0))))
            }
            _ => panic!("unexpected hierarchy question"),
        });
}

// The view over `rooms` in `workspace`, eddy's cursors kept on the device (infra unread at 0 of
// 4) and the folders `folded`.
fn desk(folded: &[u64]) -> (TestAppContext, Entity<Chat>) {
    desk_with(folded, workspace)
}

fn desk_with(
    folded: &[u64],
    setup: impl FnOnce(&TestAppContext),
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    setup(&cx);
    let reads = BTreeMap::from([("infra".to_owned(), 0u64), ("ci".to_owned(), 6)]);
    let folded: BTreeSet<u64> = folded.iter().copied().collect();
    cx.host().handle::<StoreGet>(move |key| {
        Ok(match key.as_str() {
            "reads/0102" => Some(methods::encode(&reads)),
            "folded" => Some(methods::encode(&folded)),
            _ => None,
        })
    });
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(rooms())),
                query => chat_reply(query),
            })
        }),
    );
    let pane = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    (cx, pane)
}

// The folders last kept closed on the device.
fn kept(cx: &TestAppContext) -> Option<BTreeSet<u64>> {
    let sets = cx.host().requests::<StoreSet>();
    let (_, value) = sets.into_iter().rfind(|(key, _)| key == "folded")?;
    Some(methods::decode(&value.expect("a set, not a removal")).unwrap())
}

fn lined(pane: &Entity<Chat>) -> Vec<String> {
    pane.read(|chat| {
        let list = chat.room_list();
        (chat.lines(&list.channels).iter())
            .map(|line| match line {
                Line::Room { info, depth } => format!("{depth}:{}", info.channel.id),
                Line::Folder(folder) => format!("folder {}", folder.name),
            })
            .collect()
    })
}

fn entry(address: &str, position: u8) -> Placed {
    Placed::Entry(hierarchy::Entry {
        address: address.into(),
        parent: Parent::Top,
        position: vec![position],
        changed: hierarchy::Stamp { by: 15, height: 1 },
    })
}

fn mixed(cx: &TestAppContext, general: Parent, position: u8) {
    use hierarchy::{Query, Reply};
    cx.host().handle::<Ask<Hierarchy>>(move |query| {
        let first = folder(1, "tf", 3);
        let last = folder(2, "engineering", 7);
        Ok(match query {
            Query::Where { addresses } => Reply::Where(
                addresses
                    .into_iter()
                    .map(|address| {
                        let parent = match address.as_str() {
                            "@ducktape-industries/chat/general" => Some(general.clone()),
                            "@ducktape-industries/chat/random" => Some(Parent::Top),
                            "@ducktape-industries/chat/infra"
                            | "@ducktape-industries/chat/lets-go" => Some(Parent::Folder(1)),
                            "@ducktape-industries/chat/ci" => Some(Parent::Folder(2)),
                            other => panic!("not a listed channel: {other}"),
                        };
                        (address, parent)
                    })
                    .collect(),
            ),
            Query::Folder { folder: 1 } => Reply::Folder(Some(first)),
            Query::Folder { folder: 2 } => Reply::Folder(Some(last)),
            Query::Level {
                parent: Parent::Top,
                page: request,
            } => {
                assert_ne!(request.limit, Some(u64::MAX));
                let mut rows = vec![
                    entry("@ducktape-industries/pages/9", 1),
                    entry("@ducktape-industries/chat/hidden", 2),
                    Placed::Folder(first),
                    Placed::Folder(folder(3, "empty", 4)),
                    entry("@ducktape-industries/chat/random", 5),
                    Placed::Folder(last),
                ];
                if general == Parent::Top {
                    rows.push(entry("@ducktape-industries/chat/general", position));
                }
                rows.sort_by_key(|row| match row {
                    Placed::Folder(folder) => folder.position[0],
                    Placed::Entry(entry) => entry.position[0],
                });
                let items = match request.after.as_deref() {
                    None => rows.drain(..2).collect(),
                    Some([1]) => rows.into_iter().skip(2).collect(),
                    _ => panic!("read beyond the listed top rooms"),
                };
                let cursor = if request.after.is_none() { 1 } else { 2 };
                Reply::Level(hierarchy::PageResponse {
                    next: Some(vec![cursor]),
                    ..page(items)
                })
            }
            _ => panic!("unexpected hierarchy question"),
        })
    });
}

#[test]
fn a_same_parent_move_changes_only_order_even_beyond_a_filtered_first_page() {
    let (mut cx, pane) = desk_with(&[1], |cx| {
        let _ = cx.host().stand::<Hierarchy>();
        mixed(cx, Parent::Top, 8);
    });
    let changes = cx.host().stream::<Changes<Hierarchy>>();
    let node = cx.host().stand::<Hierarchy>();
    assert!(node.standing() > 0);
    assert_eq!(
        lined(&pane),
        [
            "folder tf",
            "0:random",
            "folder engineering",
            "1:ci",
            "0:general"
        ]
    );
    mixed(&cx, Parent::Top, 6);
    node.moved();
    changes.send(block(2, vec![b"e/chat/general".to_vec()]));
    cx.run_until_parked();
    assert_eq!(
        lined(&pane),
        [
            "folder tf",
            "0:random",
            "0:general",
            "folder engineering",
            "1:ci"
        ]
    );
    mixed(&cx, Parent::Top, 0);
    node.moved();
    changes.send(block(3, vec![b"e/chat/general".to_vec()]));
    cx.run_until_parked();
    assert_eq!(
        lined(&pane),
        [
            "0:general",
            "folder tf",
            "0:random",
            "folder engineering",
            "1:ci"
        ]
    );
    assert!(cx.find("chat-sidebar-folder-1-count").is_some());
    cx.simulate_touch(true);
    assert!(cx.find("chat-rooms-folder-1-count").is_some());
    assert!(cx.find("chat-rooms-channel-infra").is_none());
}

#[test]
fn a_reopened_link_without_standings_replaces_the_projection_not_the_membership() {
    let (mut cx, pane) = desk_with(&[], |cx| mixed(cx, Parent::Folder(1), 0));
    let changes = cx.host().stream::<Changes<Hierarchy>>();
    assert_eq!(
        &lined(&pane)[..4],
        ["folder tf", "1:general", "1:infra", "1:lets-go"]
    );
    mixed(&cx, Parent::Top, 0);
    changes.send(None);
    cx.run_until_parked();
    assert_eq!(
        lined(&pane),
        [
            "0:general",
            "folder tf",
            "1:infra",
            "1:lets-go",
            "0:random",
            "folder engineering",
            "1:ci"
        ]
    );
    workspace(&cx);
    changes.send(None);
    cx.run_until_parked();
    let lines = lined(&pane);
    assert_eq!(&lines[..2], ["folder engineering", "1:ci"]);
    assert_eq!(&lines[5..], ["0:general", "0:random"]);
}

#[test]
fn a_room_sits_under_the_workspace_folder_filing_it_and_the_rest_below() {
    let (cx, pane) = desk(&[]);
    let lines = lined(&pane);
    assert_eq!(
        lines[..5],
        [
            "folder engineering",
            "1:ci",
            "folder tf",
            "1:infra",
            "1:lets-go"
        ],
        "{lines:?}"
    );
    let rest: BTreeSet<&str> = lines[5..].iter().map(String::as_str).collect();
    assert_eq!(rest, BTreeSet::from(["0:general", "0:random"]));
    assert!(cx.has_text("engineering"), "{:?}", cx.texts());
    let folder = cx.interactivity("chat-sidebar-folder-1");
    assert_eq!(folder.role, Some(view::Role::ListBoxOption));
    assert_eq!(folder.aria.expanded, Some(true));
}

#[test]
fn a_closed_folder_hides_its_rooms_counts_their_unread_and_is_kept_closed() {
    let (mut cx, _) = desk(&[]);
    assert!(cx.find("chat-sidebar-channel-infra").is_some());
    cx.simulate_click("chat-sidebar-folder-1");
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-infra").is_none());
    assert!(
        cx.find("chat-sidebar-folder-1-count").is_some(),
        "infra is unread"
    );
    let folder = cx.interactivity("chat-sidebar-folder-1");
    assert_eq!(folder.aria.expanded, Some(false));
    assert_eq!(kept(&cx), Some(BTreeSet::from([1])));
    cx.simulate_click("chat-sidebar-folder-1");
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-infra").is_some());
    assert_eq!(kept(&cx), Some(BTreeSet::new()));
}

#[test]
fn a_folder_kept_closed_on_the_device_starts_closed() {
    let (cx, _) = desk(&[1]);
    assert!(cx.find("chat-sidebar-folder-1").is_some());
    assert!(cx.find("chat-sidebar-channel-infra").is_none());
    assert!(cx.find("chat-sidebar-channel-ci").is_some());
}

#[test]
fn the_per_device_folders_and_room_order_are_removed_on_load() {
    let (cx, _) = desk(&[]);
    let removed: Vec<String> = (cx.host().requests::<StoreSet>().into_iter())
        .filter(|(_, value)| value.is_none())
        .map(|(key, _)| key)
        .collect();
    assert!(removed.contains(&"folders".to_owned()), "{removed:?}");
    assert!(
        removed.contains(&"reads/0102/order".to_owned()),
        "{removed:?}"
    );
}

#[test]
fn a_new_rooms_typed_folders_file_it_once_and_its_name_drops_them() {
    let (mut cx, pane) = desk(&[]);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .handle::<Submit<hierarchy::Hierarchy>>(|_| Ok(view::testing::applied(Vec::new())));
    home(&mut cx, &pane);
    cx.simulate_click("chat-sidebar-new-channel");
    cx.simulate_input("chat-create-name", "tf / infra-2");
    cx.simulate_submit("chat-create-name");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<::chat::Chat>>().pop();
    assert!(
        matches!(&sent, Some(Op::CreateChannel { name, .. }) if name == "infra-2"),
        "{sent:?}"
    );
    let filed = cx.host().requests::<Submit<hierarchy::Hierarchy>>();
    assert!(
        matches!(
            filed.as_slice(),
            [hierarchy::Op::FileByPath { address, folders }]
                if address == "@ducktape-industries/chat/channel-1" && folders == &["tf".to_owned()]
        ),
        "{} filings",
        filed.len()
    );
}

#[test]
fn a_new_room_named_without_a_slash_is_filed_nowhere() {
    let (mut cx, pane) = desk(&[]);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host().never::<Submit<hierarchy::Hierarchy>>();
    home(&mut cx, &pane);
    cx.simulate_click("chat-sidebar-new-channel");
    cx.simulate_input("chat-create-name", "infra-2");
    cx.simulate_submit("chat-create-name");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<::chat::Chat>>().pop();
    assert!(
        matches!(&sent, Some(Op::CreateChannel { name, .. }) if name == "infra-2"),
        "{sent:?}"
    );
}

#[test]
fn the_phone_lists_the_same_workspace_folders() {
    let (mut cx, _) = desk(&[]);
    cx.simulate_touch(true);
    assert!(cx.find("chat-rooms-folder-1").is_some());
    assert!(cx.find("chat-rooms-channel-infra").is_some());
    let inset = |row: &str| cx.style(row).padding.left;
    assert_eq!(
        inset("chat-rooms-channel-infra"),
        Some((design::space::BLOCK + design::space::SM).into()),
        "a folder's room sits one SM step in, as on the desktop"
    );
    cx.simulate_click("chat-rooms-folder-1");
    cx.run_until_parked();
    assert!(cx.find("chat-rooms-channel-infra").is_none());
    assert!(cx.find("chat-rooms-folder-1-count").is_some());
    assert_eq!(
        cx.interactivity("chat-rooms-folder-1").aria.expanded,
        Some(false)
    );
}

#[test]
fn another_device_can_close_a_folder_and_one_click_edits_only_that_folder() {
    use methods::{PersonalCall, StoreChanges, StorePersonal, StoreScan};
    use std::cell::Cell;
    use std::rc::Rc;
    let closed = Rc::new(Cell::new(false));
    let other = closed.clone();
    let (mut cx, pane) = desk_with(&[], move |cx| {
        workspace(cx);
        let local = other.clone();
        cx.host().handle::<StorePersonal>(move |call| {
            if let PersonalCall::Edit(values) = call {
                assert_eq!(values, vec![("closed/1".into(), Some(vec![0]))]);
                local.set(false);
            }
            Ok(())
        });
        cx.host().handle::<StoreScan>(move |(prefix, after, _)| {
            assert_eq!(prefix, "closed/");
            assert!(after.is_none());
            let value = methods::encode(&other.get());
            Ok((vec![("closed/1".into(), value)], None))
        });
    });
    let edits = |cx: &TestAppContext| {
        cx.host()
            .requests::<StorePersonal>()
            .into_iter()
            .filter(|call| matches!(call, PersonalCall::Edit(_)))
            .count()
    };
    assert_eq!(edits(&cx), 0);
    let scans = cx.host().requests::<StoreScan>().len();
    let shared = closed.clone();
    cx.host().handle::<StoreGet>(move |key| {
        Ok((key == "closed/1").then(|| methods::encode(&shared.get())))
    });
    closed.set(true);
    cx.host().stream::<StoreChanges>().send("closed/1".into());
    cx.run_until_parked();
    assert!(pane.read(|chat| chat.folded.contains(&1)));
    assert_eq!(edits(&cx), 0);
    cx.simulate_click("chat-sidebar-folder-1");
    cx.run_until_parked();
    assert_eq!(edits(&cx), 1);
    assert!(pane.read(|chat| chat.folded.is_empty()));
    assert_eq!(cx.host().requests::<StoreScan>().len(), scans);
    assert_eq!(kept(&cx), None);
}

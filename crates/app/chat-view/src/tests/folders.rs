//! Workspace order, direct folder contents, folding, unread counts and filing a new room.
use super::*;
use crate::room_list::Line;
use hierarchy::{Folder, Hierarchy, Parent, Placed, Step};
use std::collections::{BTreeMap, BTreeSet};
use view::methods::{self, NoticeCount, NoticeCounts, StoreGet, StoreSet, WatchNoticeCounts};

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

pub(super) fn folder(id: u64, name: &str, position: u8) -> Folder {
    Folder {
        id,
        name: name.to_owned(),
        description: String::new(),
        parent: None,
        position: vec![position],
        changed: hierarchy::Stamp { by: 15, height: 1 },
    }
}

fn within(parent: &Parent) -> Vec<Step> {
    match parent {
        Parent::Top => Vec::new(),
        Parent::Folder(folder) => vec![Step::Folder {
            folder: *folder,
            name: format!("folder {folder}"),
        }],
        Parent::Entry(entry) => vec![Step::Entry(entry.clone())],
    }
}

// The workspace: tf (1) files infra and lets-go; engineering (2) files ci and stands first.
fn workspace(cx: &TestAppContext) {
    workspace_named(cx, "tf");
}

fn workspace_named(cx: &TestAppContext, first: &'static str) {
    let filed = BTreeMap::from([
        ("@ducktape-industries/chat/infra".to_owned(), 1u64),
        ("@ducktape-industries/chat/lets-go".to_owned(), 1),
        ("@ducktape-industries/chat/ci".to_owned(), 2),
    ]);
    cx.host()
        .handle::<Ask<hierarchy::Hierarchy>>(move |asked| match asked {
            hierarchy::Query::Trails { addresses } => Ok(hierarchy::Reply::Trails(
                (addresses.into_iter())
                    .map(|address| {
                        let folder = filed.get(&address).copied();
                        let within = folder.map(|folder| within(&Parent::Folder(folder)));
                        (address, within)
                    })
                    .collect(),
            )),
            hierarchy::Query::Folder { folder: 1 } => {
                Ok(hierarchy::Reply::Folder(Some(folder(1, first, 1))))
            }
            hierarchy::Query::Folder { folder: 2 } => {
                Ok(hierarchy::Reply::Folder(Some(folder(2, "engineering", 0))))
            }
            hierarchy::Query::Level { .. } => Ok(hierarchy::Reply::Level(page(Vec::new()))),
            _ => panic!("unexpected hierarchy question"),
        });
}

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
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(rooms())),
            query => chat_reply(query),
        })
    });
    let pane = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    (cx, pane)
}

// The folders last kept closed in the shared settings this device keeps.
fn kept(cx: &TestAppContext) -> Option<BTreeSet<u64>> {
    use files_sealed::settings::{self, Declared, Kind, Values};
    let sets = cx.host().requests::<StoreSet>();
    let (_, value) = sets
        .into_iter()
        .rfind(|(key, _)| key == "files-settings/values")?;
    let values: Values = methods::decode(&value.expect("a set, not a removal")).unwrap();
    let declared = Declared::new(vec![settings::children("closed/", Kind::Flag)]).unwrap();
    let keys = values.keys(&declared, "closed/").into_iter();
    Some(
        keys.filter_map(|key| key.strip_prefix("closed/")?.parse().ok())
            .collect(),
    )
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
            Query::Trails { addresses } => Reply::Trails(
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
                        (address, parent.as_ref().map(within))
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
                    _ => Vec::new(),
                };
                let next = match request.after.as_deref() {
                    None => Some(vec![1]),
                    Some([1]) => Some(vec![2]),
                    _ => None,
                };
                Reply::Level(hierarchy::PageResponse {
                    next,
                    ..page(items)
                })
            }
            _ => panic!("unexpected hierarchy question"),
        })
    });
}

fn infra(unread: u32) -> NoticeCounts {
    NoticeCounts {
        counts: vec![NoticeCount {
            conversation: "@ducktape-industries/chat/room/infra".into(),
            unread,
        }],
    }
}

fn infra_unread(cx: &mut TestAppContext) {
    cx.host().stream::<WatchNoticeCounts>().hold(infra(1));
    cx.run_until_parked();
}

#[test]
fn a_same_parent_move_changes_only_order_even_beyond_a_filtered_first_page() {
    let (mut cx, pane) = desk_with(&[1], |cx| {
        let _ = cx.host().stand::<Hierarchy>();
        mixed(cx, Parent::Top, 8);
    });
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
    infra_unread(&mut cx);
    assert!(cx.find("chat-sidebar-folder-1-count").is_some());
    cx.simulate_touch(true);
    assert!(cx.find("chat-rooms-folder-1-count").is_some());
    assert!(cx.find("chat-rooms-channel-infra").is_none());
}

#[test]
fn a_room_filed_elsewhere_moves_in_the_list_and_stays_in_it_once_nothing_files_it() {
    let (mut cx, pane) = desk_with(&[], |cx| mixed(cx, Parent::Folder(1), 0));
    let node = cx.host().stand::<Hierarchy>();
    assert_eq!(
        &lined(&pane)[..4],
        ["folder tf", "1:general", "1:infra", "1:lets-go"]
    );
    mixed(&cx, Parent::Top, 0);
    node.moved();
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
    node.moved();
    cx.run_until_parked();
    let lines = lined(&pane);
    assert_eq!(&lines[..2], ["folder engineering", "1:ci"]);
    assert_eq!(&lines[5..], ["0:general", "0:random"]);
}

#[test]
fn a_folder_renamed_is_drawn_by_its_new_name_and_names_no_room_again() {
    let (mut cx, pane) = desk(&[]);
    let changes = cx.host().stream::<Changes<Hierarchy>>();
    let named = pane.read(|chat| chat.rooms_named);
    changes.send(None);
    cx.run_until_parked();
    assert_eq!(pane.read(|chat| chat.rooms_named), named);
    workspace_named(&cx, "takeoff");
    changes.send(None);
    cx.run_until_parked();
    assert!(cx.has_text("takeoff"), "{:?}", cx.texts());
    assert_eq!(pane.read(|chat| chat.rooms_named), named);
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
    let counts = cx.host().stream::<WatchNoticeCounts>();
    counts.send(infra(2));
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-infra").is_some());
    cx.simulate_click("chat-sidebar-folder-1");
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-infra").is_none());
    assert!(
        cx.find("chat-sidebar-folder-1-count").is_some(),
        "infra is unread"
    );
    counts.send(infra(0));
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-folder-1-count").is_none());
    let folder = cx.interactivity("chat-sidebar-folder-1");
    assert_eq!(folder.aria.expanded, Some(false));
    assert_eq!(kept(&cx), Some(BTreeSet::from([1])));
    cx.simulate_click("chat-sidebar-folder-1");
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-infra").is_some());
    assert_eq!(kept(&cx), Some(BTreeSet::new()));
}

#[test]
fn new_code_draws_the_list_that_stood_before_it_is_told_anything() {
    for (touch, list, row) in [
        (false, "chat-sidebar-rooms-list", "chat-sidebar"),
        (true, "chat-rooms", "chat-rooms"),
    ] {
        let (mut cx, _) = desk(&[]);
        cx.simulate_touch(touch);
        let counts = cx.host().stream::<WatchNoticeCounts>();
        counts.send(infra(1));
        cx.run_until_parked();
        let (rows, texts) = (keys_in(&cx, list), cx.texts());
        let marked = format!("{row}-channel-infra-unread");
        let person = format!("{row}-dm-8");
        for row in [format!("{row}-folder-1"), marked.clone(), person] {
            assert!(rows.contains(&row), "{row}: {rows:?}");
        }

        let state = cx.snapshot().expect("chat hands its state on");
        let host = cx.host();
        host.never::<StoreGet>();
        host.never::<Ask<::chat::Chat>>();
        host.never::<Ask<::conversations::Conversations>>();
        host.never::<Ask<Hierarchy>>();
        host.never::<Ask<Identity>>();
        (cx.restore::<Chat>(&state)).expect("new code takes it");
        assert_eq!(keys_in(&cx, list), rows);
        assert_eq!(cx.texts(), texts);
        let moved_since: usize = cx.reports().iter().map(|tick| tick.patches).sum();
        assert_eq!(moved_since, 0, "it was the first picture");

        counts.send(NoticeCounts::default());
        cx.run_until_parked();
        assert!(cx.find(&marked).is_none(), "read while no code heard of it");
    }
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
    let [hierarchy::Op::FileByPath { address, folders }] = filed.as_slice() else {
        panic!("{} filings", filed.len());
    };
    let made = format!("@ducktape-industries/chat/{}", super::MINTED);
    assert_eq!(
        (address, folders.as_slice()),
        (&made, &["tf".to_owned()][..])
    );
}

#[test]
fn a_new_room_its_typed_folders_do_not_take_says_so_in_the_room() {
    let (mut cx, pane) = desk(&[]);
    cx.host().handle::<Submit<hierarchy::Hierarchy>>(|_| {
        Ok(view::methods::Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: view::host::Error::new("unauthorized", "The folder is kept by its owner"),
        })
    });
    home(&mut cx, &pane);
    cx.simulate_click("chat-sidebar-new-channel");
    cx.simulate_input("chat-create-name", "tf / infra-2");
    cx.simulate_submit("chat-create-name");
    cx.run_until_parked();
    let notice = pane.read(|chat| chat.notice.clone());
    assert!(
        notice.starts_with("The room was made, but not put in the folders you typed."),
        "{notice}"
    );
    assert!(
        notice.contains("The folder is kept by its owner"),
        "{notice}"
    );
}

#[test]
fn a_new_room_named_without_a_slash_is_filed_nowhere() {
    let (mut cx, pane) = desk(&[]);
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
    infra_unread(&mut cx);
    assert!(cx.find("chat-rooms-folder-1-count").is_some());
    assert_eq!(
        cx.interactivity("chat-rooms-folder-1").aria.expanded,
        Some(false)
    );
}

#[test]
fn a_first_pass_that_fails_still_watches_the_settings_folder() {
    let (cx, _pane) = desk_with(&[], |cx| {
        let _ = cx.host().stand::<Hierarchy>();
        mixed(cx, Parent::Top, 8);
    });
    let watches = cx.host().requests::<view::methods::Watch<files::Files>>();
    let generations = (cx.host().requests::<Ask<Identity>>().into_iter())
        .filter(|asked| matches!(asked, identity::Query::Generation { .. }))
        .count();
    let logged = cx.host().requests::<view::methods::HostLog>();
    assert_eq!(
        generations, 1,
        "the seated view's first pass asks once: {logged:?}"
    );
    assert_eq!(
        cx.host().stand::<files::Files>().standing(),
        1,
        "identity refused the pass, and the folder is still watched for the next one: {watches:?} {logged:?}"
    );
}

#[test]
fn a_message_in_a_listed_room_draws_nothing_until_its_notice_marks_the_room() {
    let (mut cx, _pane) = desk(&[]);
    let mark = "chat-sidebar-channel-infra-unread";
    assert!(cx.find("chat-sidebar-channel-infra").is_some());
    assert!(cx.find(mark).is_none());
    let drawn = cx.renders();
    (cx.host().stand::<::conversations::Conversations>()).moved();
    cx.run_until_parked();
    assert_eq!(cx.renders(), drawn, "nothing shown moved");
    infra_unread(&mut cx);
    assert!(cx.find(mark).is_some(), "its notice marks the room");
}

//! Copy the destination of the row asked about, or take just that row off Desk.
use super::by_hand::{chosen, offers};
use super::groups::{HEAD, LINKED, row, three_put_together_and_two_opened_after};
use super::phone::{hold, tap, turned_to};
use super::*;
use crate::{DESK, LIST, MENU};
use view::methods::{
    ClipboardFiles, ClipboardRead, ClipboardWrite, CloseSlotItem, HostSession, LinkVisit, Session,
    SlotItem, Submit, WatchSlotWindows,
};
use view::wire::Action;

const COPY: &str = "sidebar-menu/copy-link";
const REMOVE: &str = "sidebar-menu/remove";

fn wrote_only(cx: &TestAppContext, links: &[String]) {
    assert_eq!(cx.host().requests::<ClipboardWrite>().as_slice(), links);
    assert!(cx.host().requests::<ClipboardRead>().is_empty());
    assert!(cx.host().requests::<ClipboardFiles>().is_empty());
    assert!(cx.host().requests::<LinkVisit>().is_empty());
    assert!(cx.host().requests::<Submit<Hierarchy>>().is_empty());
}

#[test]
fn the_menu_of_a_grouped_page_copies_that_page_and_takes_just_it_off_desk() {
    let Workspace {
        mut cx, openings, ..
    } = three_put_together_and_two_opened_after();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    openings.send(opened(0, "pages", "7", "결정과 부탁"));
    cx.run_until_parked();
    let key = open_key("pages", "7");
    let page = format!("row-{key}");
    for line in [&page, &row("decisions")] {
        right_press(&mut cx, line);
        chosen(&mut cx, "groups");
        chosen(&mut cx, "group-0");
    }
    let before = shared_row(&cx, &key).unwrap();
    assert_eq!(before.group.as_deref(), Some(LINKED));
    cx.host()
        .stream::<WatchSlotWindows>()
        .send(windows(1, 1, &[(1, "chat", "notes")]));
    cx.run_until_parked();
    right_press(&mut cx, &page);
    assert!(cx.has_text("Change its group"));
    assert!(offers(&cx, &["up", "down", "star", "copy-link", "remove"]));
    assert!(cx.has_text("Copy link"));
    assert!(cx.has_text("Remove from Desk"));
    wrote_only(&cx, &[]);
    cx.simulate_hover(&row("notes"), true);
    chosen(&mut cx, "copy-link");
    let link = ducklink::mint("testnet#0a1b2c3d", "pages", &["7"]).unwrap();
    assert_eq!(
        cx.interactivity(&page).resource.as_deref(),
        Some(link.as_str())
    );
    wrote_only(&cx, std::slice::from_ref(&link));
    assert_eq!(cx.answers(), [(1, "Link copied")]);
    assert_eq!(shared_row(&cx, &key), Some(before));
    assert!(cx.host().requests::<CloseSlotItem>().is_empty());
    assert_eq!(cx.focused().and_then(|node| node.key()), Some(DESK));

    right_press(&mut cx, &page);
    chosen(&mut cx, "remove");
    assert!(cx.find(&page).is_none());
    assert!(shared_row(&cx, &key).is_none());
    assert!(cx.find(HEAD).is_some());
    assert!(cx.find(&row("notes")).is_some());
    assert!(cx.interactivity(&row("decisions")).aria.active_descendant);
    assert_eq!(
        cx.host().requests::<CloseSlotItem>(),
        [SlotItem {
            program: "pages".into(),
            item: "7".into()
        }]
    );
    wrote_only(&cx, &[link]);
}

#[test]
fn the_accessible_menu_and_the_menu_key_reach_both_commands_on_the_last_starred_row() {
    let Workspace {
        mut cx, openings, ..
    } = notes_filed();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    openings.send(opened(0, "chat", "notes", "Notes"));
    cx.run_until_parked();
    let key = open_key("chat", "notes");
    let line = row("notes");
    cx.simulate_click(&format!("star-{key}"));
    cx.run_until_parked();
    assert!(shared_row(&cx, &key).unwrap().favourite);
    cx.simulate_bounds(&format!("bounds-{line}"), (0., 0.), (200., 26.));
    cx.simulate_a11y_action(&line, Action::ShowContextMenu, None);
    cx.run_until_parked();
    for key in ["end", "up", "enter"] {
        cx.simulate_key_down(MENU, key);
        cx.run_until_parked();
    }
    let link = ducklink::mint("testnet#0a1b2c3d", "chat", &["notes"]).unwrap();
    wrote_only(&cx, &[link]);
    cx.simulate_key_down(DESK, "end");
    cx.run_until_parked();
    cx.simulate_key_down(DESK, "menu");
    cx.run_until_parked();
    for key in ["end", "enter"] {
        cx.simulate_key_down(MENU, key);
        cx.run_until_parked();
    }
    assert!(shared_row(&cx, &key).is_none());
    assert!(cx.find(&line).is_none());
    assert!(cx.find("filed-chat/notes").is_some());
    assert_eq!(cx.focused().and_then(|node| node.key()), Some(LIST));
}

#[test]
fn a_removed_rows_menu_keeps_its_link_but_cannot_take_its_neighbour_off() {
    use view::methods::ActRun;
    let Acting { mut cx, runs, .. } = desk_of_two();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let roster = format!("row-{}", open_key("programs", "a"));
    let plans = format!("row-{}", open_key("programs", "b"));
    right_press(&mut cx, &roster);
    assert!(cx.find(REMOVE).is_some());
    runs.send(ActRun {
        run: 1,
        key: act_key(&cx, "Roster", "Remove"),
        values: Vec::new(),
    });
    cx.run_until_parked();
    assert!(cx.find(&roster).is_none());
    assert!(cx.find(REMOVE).is_none());
    chosen(&mut cx, "copy-link");
    wrote_only(
        &cx,
        &[ducklink::mint("testnet#0a1b2c3d", "programs", &["a"]).unwrap()],
    );
    assert!(cx.find(&plans).is_some());
    assert_eq!(cx.host().requests::<CloseSlotItem>().len(), 1);
}

#[test]
fn a_folder_and_a_group_have_neither_command() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    for head in [HEAD, "folder-1"] {
        right_press(&mut cx, head);
        assert!(cx.find("sidebar-menu/rename").is_some());
        assert!(cx.find(COPY).is_none());
        assert!(cx.find(REMOVE).is_none());
        cx.simulate_dismiss("sidebar-menu-overlay");
        cx.run_until_parked();
    }
    wrote_only(&cx, &[]);
}

#[test]
fn a_personal_file_and_a_direct_room_copy_their_own_addresses_on_the_readers_network() {
    let program = "studio/files";
    let path = ["reports", "보고서 #1"];
    let address = ducklink::path(program, &path).unwrap();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "mine"));
    tree.kept.borrow_mut().insert(1);
    tree.put(Parent::Folder(1), filed(&address));
    tree.personal.borrow_mut().push("chat/dm-7-9".to_owned());
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let network = "harbor#11223344";
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: network.into(),
        account: Some(7),
        ..Session::default()
    });
    cx.run_until_parked();
    for item in [address.as_str(), "chat/dm-7-9"] {
        right_press(&mut cx, &format!("filed-{item}"));
        assert!(cx.find(REMOVE).is_none());
        chosen(&mut cx, "copy-link");
    }
    wrote_only(
        &cx,
        &[
            ducklink::mint(network, program, &path).unwrap(),
            ducklink::mint(network, "chat", &["dm-7-9"]).unwrap(),
        ],
    );
}

#[test]
fn a_desk_row_needs_no_title_to_copy_a_whole_route_inside_an_app() {
    let Workspace {
        mut cx, openings, ..
    } = notes_filed();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let mut links = Vec::new();
    for (program, path) in [
        ("studio/task", &["33", "4"][..]),
        ("studio/files", &["reports", "보고서 #1"]),
        ("studio/harness", &["agents", "14"]),
    ] {
        let route = path.join("/");
        openings.send(opened(0, program, &route, ""));
        cx.run_until_parked();
        right_press(&mut cx, &format!("row-{}", open_key(program, &route)));
        chosen(&mut cx, "copy-link");
        links.push(ducklink::mint("testnet#0a1b2c3d", program, path).unwrap());
    }
    wrote_only(&cx, &links);
}

#[test]
fn a_long_press_copies_a_list_entry_an_app_and_a_filed_item_but_takes_only_a_desk_row_off() {
    let (mut cx, _) = phone::in_chats_list();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let network = "testnet#0a1b2c3d";
    let room = ducklink::mint(network, "chat", &["notes"]).unwrap();
    let app = ducklink::mint(network, "chat", &[]).unwrap();
    hold(&mut cx, "entry-chat/notes");
    assert!(cx.find(REMOVE).is_none());
    tap(&mut cx, COPY);
    tap(&mut cx, "sidebar-back");
    hold(&mut cx, "app-chat");
    assert!(cx.find(REMOVE).is_none());
    tap(&mut cx, COPY);
    turned_to(&mut cx, "workspace");
    hold(&mut cx, "filed-chat/notes");
    assert!(cx.find(REMOVE).is_none());
    tap(&mut cx, COPY);
    hold(&mut cx, "filed-chat/notes");
    tap(&mut cx, "sidebar-menu/star");
    turned_to(&mut cx, "desk");
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    hold(&mut cx, &row("notes"));
    assert!(cx.has_text("링크 복사"));
    assert!(cx.has_text("데스크에서 빼기"));
    tap(&mut cx, COPY);
    assert!(cx.has_text("링크를 복사했습니다"));
    hold(&mut cx, &row("notes"));
    tap(&mut cx, REMOVE);
    assert!(cx.find(&row("notes")).is_none());
    turned_to(&mut cx, "workspace");
    assert!(cx.find("filed-chat/notes").is_some());
    wrote_only(&cx, &[room.clone(), app, room.clone(), room]);
}

#[test]
fn a_copy_only_reports_its_own_answer_and_the_next_press_clears_a_refusal() {
    let Workspace { mut cx, .. } = notes_filed();
    cx.host().never::<ClipboardWrite>();
    right_press(&mut cx, "filed-chat/notes");
    chosen(&mut cx, "copy-link");
    assert!(cx.answers().is_empty());
    let why = "The clipboard is locked.";
    cx.host().refuse::<ClipboardWrite>("host_fault", why);
    right_press(&mut cx, "filed-chat/general");
    chosen(&mut cx, "copy-link");
    assert!(cx.lies_over_content("sidebar-copy-refused"));
    assert!(cx.has_text(why));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.host().answer_held::<ClipboardWrite>();
    cx.run_until_parked();
    assert!(cx.answers().is_empty());
    assert!(cx.has_text(why));
    right_press(&mut cx, "filed-chat/general");
    chosen(&mut cx, "copy-link");
    assert!(!cx.has_text(why));
    assert_eq!(cx.answers(), [(1, "Link copied")]);
}

#[test]
fn another_reader_gets_neither_the_menu_nor_a_late_copy_answer() {
    let Workspace { mut cx, .. } = notes_filed();
    cx.host().never::<ClipboardWrite>();
    right_press(&mut cx, "filed-chat/notes");
    chosen(&mut cx, "copy-link");
    right_press(&mut cx, "filed-chat/general");
    assert!(cx.find(COPY).is_some());
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "harbor#11223344".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find(COPY).is_none());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.host().answer_held::<ClipboardWrite>();
    cx.run_until_parked();
    assert!(cx.answers().is_empty());
    wrote_only(
        &cx,
        &[ducklink::mint("testnet#0a1b2c3d", "chat", &["notes"]).unwrap()],
    );
}

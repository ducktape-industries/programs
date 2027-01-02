//! The desktop's pages over the seeded network: what each page shows, a
//! refused read, and each write committed through the real program, as dev.
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use files::DiffKind;
use view::methods::{
    self, BlobBody, BlobGet, ChainHeads, ChainTx, ClipboardWrite, FilePick, Head, HostRoute,
    HostShowing, HostTitle, Method, NewBlob, OpPut, Pick, Picked, PutBlobs, Query as Ask, Submit,
    Submitted,
};
use view::prelude::{Error, MouseButton, MouseDownEvent, Role, Theme, px};
use view::{Point, Styled, wire};

use super::*;
use crate::keys::ENTRIES;
use crate::menu::MENU;
use crate::state::{Note, Place};
use crate::words;
use view::file_preview::Preview;

const ASK: &str = "program.query";

fn place_of(cx: &TestAppContext, part: &str) -> usize {
    cx.texts()
        .iter()
        .position(|text| text.contains(part))
        .unwrap_or_else(|| panic!("{part:?} is not on screen: {:?}", cx.texts()))
}

fn open_home(cx: &mut TestAppContext) {
    cx.simulate_click("files/place/home");
    cx.run_until_parked();
}

fn open_notes(cx: &mut TestAppContext) {
    open_home(cx);
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
}

fn begin(cx: &mut TestAppContext, write: &str) {
    cx.simulate_click(&format!("files/begin/{write}"));
    cx.run_until_parked();
}

fn submit_says(cx: &TestAppContext) -> Option<String> {
    let submit = cx.interactivity("files/write/submit");
    submit.aria.label.as_ref().map(ToString::to_string)
}

fn commit_form(cx: &mut TestAppContext) {
    cx.simulate_click("files/write/submit");
    cx.run_until_parked();
}

#[test]
fn the_places_name_the_readers_home_shared_and_the_newest_snapshots() {
    let net = seeded();
    let cx = desktop(&net);
    assert!(cx.has_text("/home/dev"), "{:?}", cx.texts());
    assert!(cx.has_text(say!(shared)));
    assert!(cx.has_text(say!(everything)));
    assert!(place_of(&cx, "Say more") < place_of(&cx, "Start my notes"));
}

#[test]
fn a_home_lists_its_folders_first() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    assert!(place_of(&cx, "docs") < place_of(&cx, "notes.txt"));
    assert!(
        cx.has_text("1 item"),
        "a folder says how many entries it holds"
    );
}

#[test]
fn a_text_file_opens_with_its_text() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(shows(&cx, "Text · 14 bytes"));
}

#[test]
fn a_file_nothing_here_draws_says_that_it_can_be_downloaded() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/blob.bin");
    cx.run_until_parked();
    assert!(cx.has_text(words::not_shown(true)), "{:?}", cx.texts());
    assert!(cx.find("files/save").is_some());
}

#[test]
fn a_link_opens_the_file_it_points_at() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/latest");
    cx.run_until_parked();
    assert!(cx.has_text("read me"), "{:?}", cx.texts());
    assert!(cx.has_text("readme.txt"), "{:?}", cx.texts());
}

pub(super) fn holds_reads(cx: &TestAppContext) {
    cx.host().never::<Ask<files::Files>>();
    cx.host().never::<Ask<files_trait::Asked>>();
}

pub(super) fn answers_held_reads(cx: &mut TestAppContext, net: &Network) {
    let chain = net.clone();
    cx.host()
        .handle::<Ask<files::Files>>(move |query| chain.query(files::PROGRAM, &query));
    cx.host().answer_held::<Ask<files::Files>>();
    reads_contents(cx, net);
    cx.host().answer_held::<Ask<files_trait::Asked>>();
    cx.run_until_parked();
}

fn reads_contents(cx: &TestAppContext, net: &Network) {
    let chain = net.clone();
    cx.host().handle::<Ask<files_trait::Asked>>(move |query| {
        chain.ask::<files_trait::Asked>(files::PROGRAM, &query)
    });
}

fn reads_by_blobs(cx: &TestAppContext, net: &Network) {
    let chain = net.clone();
    cx.host().handle::<Ask<files::Files>>(move |query| {
        let read = matches!(query, files::Query::Read { .. });
        assert!(!read, "a file is read by its blobs: {query:?}");
        chain.query(files::PROGRAM, &query)
    });
    let chain = net.clone();
    cx.host().handle::<Ask<files_trait::Asked>>(move |query| {
        let read = matches!(query, files_trait::Query::Read { .. });
        assert!(!read, "a file is read by its blobs: {query:?}");
        chain.ask::<files_trait::Asked>(files::PROGRAM, &query)
    });
}

pub(super) fn page(cx: &TestAppContext) -> Option<String> {
    cx.host().requests::<HostShowing>().last().cloned()
}

#[test]
fn a_page_opened_while_a_link_is_looked_up_is_not_replaced_by_it() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    holds_reads(&cx);
    cx.simulate_click("files/entry/latest");
    cx.simulate_click("files/entry/blob.bin");
    cx.run_until_parked();
    answers_held_reads(&mut cx, &net);
    assert_eq!(page(&cx).as_deref(), Some("shared/blob.bin"));
    assert!(!cx.has_text("read me"), "{:?}", cx.texts());
}

#[test]
fn a_link_still_looked_up_when_another_reader_signs_in_opens_for_them() {
    let net = seeded();
    let mut cx = linked(&net);
    let routes = cx.host().stream::<HostRoute>();
    holds_reads(&cx);
    routes.send("home/dev/notes.txt".into());
    cx.run_until_parked();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(net.person("ada")),
        ..on_a_chain(&net)
    });
    cx.run_until_parked();
    answers_held_reads(&mut cx, &net);
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
}

#[test]
fn a_link_to_a_folder_opens_the_folder_at_its_own_path() {
    let net = seeded();
    commit(
        &net,
        net.me(),
        "Link my docs",
        vec![Change::Symlink {
            path: "/shared/dev-docs".into(),
            target: "/home/dev/docs".into(),
        }],
    );
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/dev-docs");
    cx.run_until_parked();
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
    assert!(
        cx.find("files/crumb:/home/dev").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_path_of_a_folder_and_of_a_file_is_copied_from_its_crumbs() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    open_home(&mut cx);
    cx.simulate_click("files-path");
    cx.run_until_parked();
    assert_eq!(cx.answers(), [(1, say!(copied))]);
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    cx.simulate_click("files-path");
    cx.run_until_parked();
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["/home/dev", "/home/dev/notes.txt"]);
}

#[test]
fn a_crumb_opens_the_folder_it_names() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.simulate_click("files/entry/docs");
    cx.run_until_parked();
    assert!(cx.has_text("plan.md"));
    cx.simulate_click("files/crumb:/home/dev");
    cx.run_until_parked();
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn the_history_lists_snapshots_newest_first_and_their_authors() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    assert!(place_of(&cx, "Say more") < place_of(&cx, "Share the readme"));
    assert!(cx.has_text("ada"), "an author is named: {:?}", cx.texts());
}

#[test]
fn a_name_read_after_the_history_moves_no_words_of_its_rows() {
    let net = seeded();
    let zoe = net.person("zoe");
    commit(
        &net,
        zoe,
        "Say hi",
        vec![put(&net, "/shared/hi.txt", b"hi")],
    );
    for tick in 0..5 {
        let file = put(&net, "/home/dev/tick.txt", tick.to_string().as_bytes());
        commit(&net, net.me(), &format!("Tick {tick}"), vec![file]);
    }
    let mut cx = desktop(&net);
    cx.host().never::<Ask<identity_role::Contract>>();
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    let unnamed = by(&cx, "files/snapshot/4");
    assert_eq!(unnamed.1, "", "{:?}", cx.texts());
    let chain = net.clone();
    cx.host()
        .handle::<Ask<identity_role::Contract>>(move |query| {
            chain.query(identity::PROGRAM, &query)
        });
    cx.host().answer_held::<Ask<identity_role::Contract>>();
    cx.run_until_parked();
    let named = by(&cx, "files/snapshot/4");
    assert_eq!(named.1, "zoe·");
    assert_eq!(
        named.0, unnamed.0,
        "the name has its room before it is read"
    );
    assert!(named.0.is_some());
}

fn by(cx: &TestAppContext, row: &str) -> (Option<view::Length>, String) {
    fn words(node: &wire::Node) -> String {
        let own = node.text().unwrap_or_default().to_owned();
        node.children()
            .iter()
            .map(words)
            .fold(own, |all, one| all + &one)
    }
    let row = cx.find(row).expect("the row is drawn");
    let aside = row.children().last().expect("what stands at its end");
    let line = &aside.children()[0];
    let by = &line.children()[0];
    let width = by.style().and_then(|style| cx.styles()[style].size.width);
    (width, words(by))
}

#[test]
fn the_history_goes_on_past_its_first_page() {
    let net = seeded();
    let dev = net.me();
    for tick in 0..crate::state::HISTORY_PAGE {
        let file = put(&net, "/home/dev/tick.txt", tick.to_string().as_bytes());
        commit(&net, dev, &format!("Tick {tick}"), vec![file]);
    }
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    assert!(!cx.has_text("Share the readme"), "it is on the next page");
    cx.simulate_click("files-older");
    cx.run_until_parked();
    assert!(cx.has_text("Share the readme"), "{:?}", cx.texts());
    assert!(cx.find("files-older").is_none(), "nothing is older");
}

#[test]
fn a_folder_shows_its_folders_first_and_goes_on_past_its_first_page() {
    let net = seeded();
    let dev = net.me();
    let files = (0..crate::state::FOLDER_PAGE)
        .map(|n| put(&net, &format!("/home/dev/a{n:03}.txt"), b"one"))
        .collect();
    commit(&net, dev, "Fill my home", files);
    let link = links::link("/home/dev/shortcut", "/home/dev/notes.txt");
    commit(&net, dev, "A link on the next page", vec![link]);
    let mut cx = desktop(&net);
    open_home(&mut cx);
    assert!(place_of(&cx, "docs") < place_of(&cx, "a000.txt"));
    assert!(
        cx.find("files/entry/notes.txt").is_none(),
        "it is on the next page"
    );
    net.device(&[("notes.txt", b"again"), ("shortcut", b"no")]);
    begin(&mut cx, "upload");
    assert!(
        shows(&cx, say!(link_of_this_name_is_here)),
        "{:?}",
        cx.texts()
    );
    assert!(
        shows(&cx, say!(replaces_file_there)),
        "a name past what is listed: {:?}",
        cx.texts()
    );
    cx.simulate_click("files/write/cancel");
    cx.run_until_parked();
    cx.simulate_click("files-more");
    cx.run_until_parked();
    assert!(
        cx.find("files/entry/notes.txt").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files-more").is_none(), "nothing is past it");
}

#[test]
fn the_rest_of_a_folder_says_below_its_rows_that_it_is_read_and_why_it_did_not_come() {
    let net = seeded();
    let dev = net.me();
    let files = (0..crate::state::FOLDER_PAGE)
        .map(|n| put(&net, &format!("/home/dev/a{n:03}.txt"), b"one"))
        .collect();
    commit(&net, dev, "Fill my home", files);
    let mut cx = desktop(&net);
    open_home(&mut cx);
    holds_reads(&cx);
    cx.simulate_click("files-more");
    cx.run_until_parked();
    assert!(cx.interactivity("files-more").aria.busy);
    cx.host()
        .refuse::<Ask<files::Files>>("unavailable", "the node is away");
    cx.host().answer_held::<Ask<files::Files>>();
    cx.run_until_parked();
    assert!(shows(&cx, "node is away"), "{:?}", cx.texts());
    assert!(cx.find("files-folder-refused").is_none(), "it is said once");
    cx.simulate_click("files-more-retry");
    cx.run_until_parked();
    assert!(shows(&cx, "node is away"), "it is refused again");
    assert!(cx.find("files-more-retry").is_some());
    assert!(cx.find("files/entry/a000.txt").is_some());
    holds_reads(&cx);
    cx.simulate_click("files-more-retry");
    cx.run_until_parked();
    assert!(cx.interactivity("files-more").aria.busy);
    answers_held_reads(&mut cx, &net);
    assert!(cx.find("files/entry/notes.txt").is_some());
    assert!(cx.find("files-more").is_none(), "nothing is past it");
}

#[test]
fn a_snapshot_lists_what_it_changed() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_click("files/snapshot/2");
    cx.run_until_parked();
    assert!(!cx.has_text("Number in Explorer"));
    assert!(cx.has_text("/shared/readme.txt"), "{:?}", cx.texts());
    assert!(cx.has_text(words::diff_kind(DiffKind::Added)));
    assert!(
        !cx.has_text("/home/dev/notes.txt"),
        "dev's notes did not change"
    );
}

fn open_snapshot(cx: &mut TestAppContext, seq: u64) {
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_click(&format!("files/snapshot/{seq}"));
    cx.run_until_parked();
}

#[test]
fn a_snapshots_id_is_copied_whole_by_a_press() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    open_snapshot(&mut cx, 2);
    cx.simulate_click("files-snapshot-id");
    cx.run_until_parked();
    let copied = cx.host().requests::<ClipboardWrite>();
    let [id] = copied.as_slice() else {
        panic!("{copied:?}");
    };
    assert_eq!(id.len(), 64, "{id}");
    assert!(cx.has_text(id), "{:?}", cx.texts());
}

#[test]
fn a_file_a_snapshot_changed_opens_and_one_it_removed_stays_still() {
    let net = seeded();
    let gone = Change::Remove {
        path: "/home/dev/notes.txt".into(),
    };
    commit(&net, net.me(), "Drop my notes", vec![gone]);
    let mut cx = desktop(&net);
    open_snapshot(&mut cx, 4);
    cx.simulate_click("files/change:/home/dev/notes.txt");
    cx.run_until_parked();
    assert!(cx.find("files-snapshot").is_some(), "{:?}", cx.texts());
    open_snapshot(&mut cx, 2);
    cx.simulate_click("files/change:/shared/readme.txt");
    cx.run_until_parked();
    assert!(cx.has_text("read me"), "{:?}", cx.texts());
    assert!(cx.find("files-snapshot").is_none());
}

#[test]
fn a_changed_path_too_long_for_its_row_keeps_its_name_and_loses_its_middle() {
    let mut cx = desktop(&seeded());
    open_snapshot(&mut cx, 2);
    let row = cx.node("files/change:/shared/readme.txt").children();
    let path = row[1].style().expect("the path's cell has a style");
    let mut middle = view::div().text_ellipsis_middle();
    assert_eq!(
        cx.styles()[path].text.text_overflow,
        middle.style().text.text_overflow
    );
}

#[test]
fn a_snapshot_of_many_changes_shows_the_rest_at_a_press() {
    let net = seeded();
    let dev = net.me();
    let files = (0..=crate::state::FOLDER_PAGE)
        .map(|n| put(&net, &format!("/home/dev/docs/a{n:03}.txt"), b"one"))
        .collect();
    commit(&net, dev, "Fill a folder", files);
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    let is_listed = |seq: &u64| cx.find(&format!("files/snapshot/{seq}")).is_some();
    let newest = (1..).take_while(is_listed).last().expect("a snapshot");
    cx.simulate_click(&format!("files/snapshot/{newest}"));
    cx.run_until_parked();
    let last = "files/change:/home/dev/docs/a100.txt";
    assert!(cx.find("files/change:/home/dev/docs/a000.txt").is_some());
    assert!(cx.find(last).is_none(), "it is past the first hundred");
    cx.simulate_click("files-more-changes");
    cx.run_until_parked();
    assert!(cx.find(last).is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("files-more-changes").is_none(),
        "nothing is past it"
    );
}

#[test]
fn the_first_snapshot_says_everything_in_it_is_new() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_click("files/snapshot/1");
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(first_snapshot_everything_in_it)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn another_accounts_listed_home_offers_no_writes() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/everything");
    cx.run_until_parked();
    cx.simulate_click("files/entry/home");
    cx.run_until_parked();
    cx.simulate_click("files/entry/ada");
    cx.run_until_parked();
    assert!(cx.has_text("diary.txt"));
    assert!(cx.find("files/begin/new-folder").is_none());
    assert!(cx.has_text("Only ada"), "{:?}", cx.texts());
    assert!(
        cx.find("files/guard").is_none(),
        "the home is ada's to guard"
    );
}

#[test]
fn a_guard_is_seen_to_go_until_the_chain_answers() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    cx.host().never::<Submit<files::Files>>();
    cx.simulate_click("files/guard");
    cx.run_until_parked();
    assert!(cx.interactivity("files/guard").aria.busy);
}

#[test]
fn a_guard_that_landed_is_seen_to_go_until_its_page_was_read_with_it() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    cx.host().never::<Ask<files::Files>>();
    cx.simulate_click("files/guard");
    cx.run_until_parked();
    let guarded = guard_at(&net, "/home/dev/notes.txt").0;
    assert_eq!(guarded.as_deref(), Some("/home/dev/notes.txt"));
    assert!(
        cx.interactivity("files/guard").aria.busy,
        "the page still shows what stood before it"
    );
    let chain = net.clone();
    let answers = move |payload: &[u8]| chain.answer(ASK, Some(files::PROGRAM), payload);
    cx.host().answer_with(ASK, Some(files::PROGRAM), answers);
    cx.host().answer_held::<Ask<files::Files>>();
    cx.run_until_parked();
    assert!(cx.find("files/guard").is_none(), "{:?}", cx.texts());
}

#[test]
fn who_can_edit_opens_whole_at_the_press_from_what_its_row_had_read() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    cx.simulate_click("files/guard");
    cx.run_until_parked();
    cx.host().never::<Ask<ownership_role::Contract>>();
    cx.simulate_click("files-policy");
    let pressed = cx.texts();
    assert!(cx.find("files-policy/sheet").is_some(), "{pressed:?}");
    assert!(shows(&cx, "Transfer…"), "{pressed:?}");
    cx.run_until_parked();
    assert_eq!(cx.texts(), pressed);
}

#[test]
fn the_owner_guards_a_path_of_their_own_and_its_row_says_who_can_edit() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    assert!(cx.has_text(&policy_view::item::WHO), "{:?}", cx.texts());
    assert!(cx.has_text(say!(anyone)));
    cx.simulate_click("files/guard");
    cx.run_until_parked();
    assert_eq!(
        guard_at(&net, "/home/dev/notes.txt").0,
        Some("/home/dev/notes.txt".into())
    );
    assert!(
        cx.find("files/guard").is_none(),
        "it keeps a guard of its own now"
    );
    assert!(cx.find("files-policy").is_some());
}

#[test]
fn its_owner_takes_a_limit_off_again_and_its_folder_decides() {
    let net = seeded();
    guarded(&net, net.me(), "/home/dev/team");
    for (touch, path) in [(false, "/home/dev/notes.txt"), (true, "/home/dev/team")] {
        let mut cx = opened_as(&net, net.session(), touch);
        open_home(&mut cx);
        let row = format!("files/entry/{}", crate::state::name_of(path));
        cx.simulate_click(&row);
        cx.run_until_parked();
        if cx.find("files/unguard").is_none() {
            cx.simulate_click("files/guard");
            cx.run_until_parked();
        }
        assert_eq!(guard_at(&net, path).0.as_deref(), Some(path));
        assert!(cx.has_text(say!(then_whoever_can_edit_its)), "{path}");
        cx.simulate_click("files/unguard");
        cx.run_until_parked();
        assert_eq!(guard_at(&net, path).0, None, "{path}");
        assert!(cx.find("files/unguard").is_none(), "{:?}", cx.texts());
        assert!(cx.find("files/guard").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn a_limit_of_anothers_or_over_a_whole_home_is_not_taken_off() {
    let net = seeded();
    guarded(&net, net.person("ada"), "/shared/hers");
    let home = Op::Guard {
        path: "/home/dev".into(),
    };
    net.submit(net.me(), files::PROGRAM, &home).unwrap();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/hers");
    cx.run_until_parked();
    assert!(cx.find("files-policy").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files/unguard").is_none(), "{:?}", cx.texts());
    let mut cx = desktop(&net);
    open_home(&mut cx);
    assert!(cx.find("files-policy").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files/unguard").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_new_folder_is_committed_and_listed() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "drafts");
    commit_form(&mut cx);
    assert!(cx.has_text("drafts"), "{:?}", cx.texts());
    assert!(cx.has_text("Done: Create drafts"));
    assert!(cx.find("files/write").is_none(), "the form closes");
}

#[test]
fn a_new_text_file_picked_only_mine_is_committed_with_its_list() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    begin(&mut cx, "new-file");
    assert!(
        cx.has_text(say!(whoever_can_edit_its_folder)),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("files/write/name", "mine.txt");
    cx.simulate_input("files/write/text", "keep out");
    cx.simulate_click("files/write/list/me");
    cx.run_until_parked();
    assert!(!cx.has_text(say!(whoever_can_edit_its_folder)));
    commit_form(&mut cx);
    assert!(cx.find("files/write").is_none(), "the form closes");
    let bulks = cx.host().requests::<methods::OpBulk>();
    assert_eq!(bulks.len(), 1, "one act is one frame");
    assert_eq!(bulks[0][0].target, files::PROGRAM);
    let (list, owner) = list_at(&net, "/shared/mine.txt");
    assert_eq!(list, Some(files::Ownership::Owner));
    assert_eq!(owner, Some(files::Party::Account(net.me())));
    assert_eq!(
        guard_at(&net, "/shared/mine.txt"),
        (
            Some("/shared/mine.txt".into()),
            Some(ownership::Writers::Owner)
        ),
        "its own guard, on a policy of the reader's that says the same"
    );
}

#[test]
fn a_new_file_with_a_list_is_not_made_without_it_on_a_network_that_runs_no_bulk_yet() {
    let net = seeded();
    let mut cx = desktop(&net);
    let why = cx.host().runs_no_bulk();
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    begin(&mut cx, "new-file");
    cx.simulate_input("files/write/name", "mine.txt");
    cx.simulate_input("files/write/text", "keep out");
    cx.simulate_click("files/write/list/me");
    cx.run_until_parked();
    commit_form(&mut cx);
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.contains(&why)), "{texts:?}");
    assert!(cx.find("files/write").is_some(), "the form stays");
    assert!(cx.find("files/entry/mine.txt").is_none(), "{texts:?}");
}

#[test]
fn a_new_folder_listed_for_accounts_and_programs_is_made_with_its_list() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "team");
    cx.simulate_click("files/write/list/listed");
    cx.run_until_parked();
    commit_form(&mut cx);
    assert!(cx.has_text(say!(type_who_can_edit_it)), "{:?}", cx.texts());
    cx.simulate_input("files/write/listed", "zoe");
    commit_form(&mut cx);
    let nobody = words::nobody_named("zoe");
    assert!(cx.has_text(&nobody), "{:?}", cx.texts());
    let ada = net.person("ada");
    let listed = format!("ada, {}", files::PROGRAM);
    cx.simulate_input("files/write/listed", &listed);
    commit_form(&mut cx);
    assert!(cx.find("files/write").is_none(), "the form closes");
    let (list, _) = list_at(&net, "/home/dev/team");
    assert_eq!(
        list,
        Some(files::Ownership::Listed(vec![
            files::Party::Account(ada),
            files::Party::Program(files::PROGRAM.into()),
        ]))
    );
    assert_eq!(
        guard_at(&net, "/home/dev/team").1,
        Some(ownership::Writers::Listed(vec![
            ownership::Party::Account(ada),
            ownership::Party::Program(files::PROGRAM.into()),
        ]))
    );
}

#[test]
fn a_new_text_file_is_committed_with_the_typed_message() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    begin(&mut cx, "new-file");
    cx.simulate_input("files/write/name", "todo.txt");
    cx.simulate_input("files/write/text", "buy milk");
    cx.simulate_input("files/write/message", "Add a todo");
    commit_form(&mut cx);
    assert!(cx.has_text("Done: Add a todo"));
    cx.simulate_click("files/entry/todo.txt");
    cx.run_until_parked();
    assert!(cx.has_text("buy milk"), "{:?}", cx.texts());
}

#[test]
fn an_edit_writes_the_new_text_over_the_old() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    begin(&mut cx, "edit");
    assert!(
        cx.has_text(NOTES),
        "the field starts from the text as it is"
    );
    cx.simulate_input("files/write/text", "rewritten");
    commit_form(&mut cx);
    assert!(cx.has_text("rewritten"), "{:?}", cx.texts());
    assert!(!cx.has_text(NOTES));
}

#[test]
fn a_forms_button_says_what_the_form_does() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    net.device(&[("dot.png", b"dot")]);
    let says = |writes: &[(&str, &str)], cx: &mut TestAppContext| {
        for (write, verb) in writes {
            begin(cx, write);
            assert_eq!(submit_says(cx).as_deref(), Some(*verb), "{write}");
            cx.simulate_click("files/write/cancel");
            cx.run_until_parked();
        }
    };
    let of_a_folder = [
        ("new-folder", "Create"),
        ("new-file", "Create"),
        ("upload", "Upload"),
    ];
    says(&of_a_folder, &mut cx);
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    let of_a_file = [("edit", "Save"), ("rename", "Save"), ("remove", "Delete")];
    says(&of_a_file, &mut cx);
}

#[test]
fn a_rename_moves_the_page_to_the_new_path() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    begin(&mut cx, "rename");
    cx.simulate_input("files/write/name", "/home/dev/docs/notes.txt");
    commit_form(&mut cx);
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(cx.has_text("docs"), "the crumbs name its new folder");
    cx.simulate_click("files/crumb:/home/dev");
    cx.run_until_parked();
    assert!(!cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn a_removed_file_leaves_its_folder_on_screen() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    begin(&mut cx, "remove");
    assert!(cx.has_text("Delete /home/dev/notes.txt?"));
    commit_form(&mut cx);
    assert!(cx.has_text("docs"), "{:?}", cx.texts());
    assert!(!cx.has_text("notes.txt"));
    assert!(cx.has_text("Done: Delete notes.txt"));
}

#[test]
fn delete_waits_for_confirmation_and_removes_only_the_chosen_path() {
    let net = seeded();
    let mut cx = desktop(&net);
    let sent = sends(&cx, &net, |_, _| None);
    open_notes(&mut cx);
    assert!(cx.has_text(say!(delete)));
    begin(&mut cx, "remove");
    assert!(cx.has_text("Delete notes.txt"));
    assert!(sent.ops.borrow().is_empty());
    cx.simulate_click("files/write/cancel");
    assert_eq!(held(&net, "/home/dev/notes.txt"), NOTES.as_bytes());
    assert!(sent.ops.borrow().is_empty());
    begin(&mut cx, "remove");
    commit_form(&mut cx);
    let ops = sent.ops.borrow();
    assert_eq!(ops.len(), 1);
    let files::Op::Commit { changes, .. } = &ops[0] else {
        panic!("delete sends a commit");
    };
    assert_eq!(
        changes,
        &[Change::Remove {
            path: "/home/dev/notes.txt".into()
        }]
    );
    assert!(sent.puts.borrow().is_empty());
    assert!(!held(&net, "/home/dev/docs/plan.md").is_empty());
    assert!(matches!(
        net.query(
            files::PROGRAM,
            &files::Query::Stat {
                path: "/home/dev/notes.txt".into(),
                at: None,
            }
        ),
        Ok(files::Reply::Stat { entry: None, .. })
    ));
}

#[test]
fn a_name_files_would_refuse_is_said_on_its_field() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "a/b");
    commit_form(&mut cx);
    assert!(cx.has_text(say!(name_has_no_rename_it)), "{:?}", cx.texts());
    assert!(cx.find("files/write").is_some(), "the form stays open");
    assert_eq!(focused(&cx), Some("files/write/name"));
}

#[test]
fn the_arrow_keys_on_the_tabs_open_the_history() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_focus("files-tabs");
    cx.simulate_key_down("files-tabs", "right");
    cx.run_until_parked();
    assert!(cx.has_text("Say more"), "{:?}", cx.texts());
    cx.simulate_key_down("files-tabs", "left");
    cx.run_until_parked();
    assert!(cx.has_text(say!(everything)));
}

#[test]
fn a_history_row_opens_its_snapshot() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_click("files/snapshot/1");
    cx.run_until_parked();
    assert!(cx.has_text("Start my notes"), "{:?}", cx.texts());
    assert!(cx.has_text(say!(first_snapshot_everything_in_it)));
}

#[test]
fn every_page_says_why_files_refused_its_read() {
    let net = seeded();
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    cx.host()
        .refuse::<Ask<files::Files>>("unavailable", "the node is away");
    let sessions = cx.host().stream::<HostSession>();
    cx.open::<Files>();
    sessions.send(net.session());
    cx.run_until_parked();
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    assert!(
        cx.find("files-history-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("files/tab/places");
    cx.run_until_parked();
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    assert!(
        cx.find("files-folder-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("the node is away"));
}

#[test]
fn a_refused_snapshot_is_asked_once_and_again_on_retry() {
    let net = seeded();
    let mut cx = desktop(&net);
    let asked = Rc::new(Cell::new(0));
    let counted = asked.clone();
    let chain = net.clone();
    cx.host()
        .handle::<Ask<files::Files>>(move |query| match query {
            files::Query::Snapshot { .. } => {
                counted.set(counted.get() + 1);
                Err(view::prelude::Error::new("unavailable", "the blob is gone"))
            }
            query => chain.query(files::PROGRAM, &query),
        });
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_click("files/snapshot/2");
    cx.run_until_parked();
    assert!(cx.has_text("the blob is gone"), "{:?}", cx.texts());
    assert_eq!(asked.get(), 1, "a refusal is not asked again by drawing it");
    cx.simulate_click("files-snapshot-retry");
    cx.run_until_parked();
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_refused_commit_says_why_in_its_form() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.host()
        .refuse::<Submit<files::Files>>("refused", "the ledger is full");
    open_home(&mut cx);
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "drafts");
    commit_form(&mut cx);
    assert!(cx.find("files/write/refused").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("That didn’t go through: the ledger is full"));
}

#[test]
fn a_commit_in_doubt_is_waited_out_before_its_form_says_how_it_ended() {
    const UNTIL: u64 = 1 << 40;
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.host().handle::<Submit<files::Files>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [3; 32],
            until: UNTIL,
        })
    });
    cx.host().handle::<ChainTx>(|_| Ok(None));
    let heads = cx.host().stream::<ChainHeads>();
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "drafts");
    commit_form(&mut cx);
    assert_eq!(submit_says(&cx).as_deref(), Some("Creating"));
    assert!(cx.find("files/write/refused").is_none());
    heads.send(Head {
        height: UNTIL + 1,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.find("files/write/refused").is_some(), "{:?}", cx.texts());
    assert_eq!(submit_says(&cx).as_deref(), Some("Create"));
}

#[test]
fn what_one_reader_left_committing_says_nothing_to_the_next() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.host().never::<Submit<files::Files>>();
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "drafts");
    commit_form(&mut cx);
    cx.host().stream::<HostSession>().send(Session {
        account: Some(net.person("ada")),
        ..net.session()
    });
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<files::Files>>("refused", "the ledger is full");
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
    assert!(!shows(&cx, "the ledger is full"), "{:?}", cx.texts());
}

#[test]
fn a_commit_that_ends_while_the_session_names_no_account_still_says_how() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.host().never::<Submit<files::Files>>();
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "drafts");
    commit_form(&mut cx);
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..net.session()
    });
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<files::Files>>("refused", "the ledger is full");
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
    assert!(shows(&cx, "the ledger is full"), "{:?}", cx.texts());
}

#[test]
fn a_guard_one_reader_left_on_its_way_says_nothing_to_the_next() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    cx.host().never::<Submit<files::Files>>();
    cx.simulate_click("files/guard");
    cx.run_until_parked();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(net.person("ada")),
        ..net.session()
    });
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<files::Files>>("refused", "the ledger is full");
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
    assert!(!shows(&cx, "the ledger is full"), "{:?}", cx.texts());
}

#[test]
fn a_form_closed_while_it_commits_says_on_the_page_why_it_did_not_land() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.host().never::<Submit<files::Files>>();
    begin(&mut cx, "new-folder");
    cx.simulate_input("files/write/name", "drafts");
    commit_form(&mut cx);
    cx.simulate_click("files/write/cancel");
    begin(&mut cx, "new-folder");
    cx.host()
        .refuse::<Submit<files::Files>>("refused", "the ledger is full");
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
    assert!(cx.find("files/write/refused").is_none(), "the next form");
    assert!(shows(&cx, "the ledger is full"), "{:?}", cx.texts());
}

#[test]
fn another_account_signing_in_closes_the_open_form() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    begin(&mut cx, "new-folder");
    let ada = net.person("ada");
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ada),
        ..net.session()
    });
    cx.run_until_parked();
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_renamed_folder_stays_on_screen_at_its_new_path() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.simulate_click("files/entry/docs");
    cx.run_until_parked();
    begin(&mut cx, "rename");
    cx.simulate_input("files/write/name", "/home/dev/papers");
    commit_form(&mut cx);
    assert!(cx.find("files/crumb:/home/dev").is_some());
    assert!(cx.has_text("papers"), "{:?}", cx.texts());
    assert!(cx.has_text("plan.md"));
}

#[test]
fn a_removed_folder_returns_to_the_folder_it_was_in() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.simulate_click("files/entry/docs");
    cx.run_until_parked();
    begin(&mut cx, "remove");
    assert!(cx.has_text("Delete /home/dev/docs and everything in it?"));
    commit_form(&mut cx);
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
    assert!(cx.find("files/entry/docs").is_none());
}

#[test]
fn a_wide_pane_keeps_the_tabs_and_lists_a_folder_in_columns() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1000.);
    assert!(cx.find("files-tabs").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files-side").is_none());
    cx.simulate_click("files/place/home");
    cx.run_until_parked();
    assert!(cx.has_text(say!(kind)), "a wide folder lists in columns");
    assert!(
        cx.has_text(words::kind(&file(), Preview::Text)),
        "{:?}",
        cx.texts()
    );
}

fn width_is(cx: &TestAppContext, id: &str, width: f32) -> bool {
    cx.style(id).size.width == view::StyleRefinement::default().w(px(width)).size.width
}

fn list_held(cx: &TestAppContext) -> (f32, f32, f32) {
    let held = cx.hold("files-list-resize").expect("the list it holds");
    (held.size, held.min, held.max)
}

#[test]
fn the_list_divider_resizes_and_keeps_the_detail_usable() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    cx.simulate_click("files/place/home");
    cx.run_until_parked();
    assert!(cx.find("files-side-resize").is_none());
    assert_eq!(list_held(&cx), (720., 460., 919.));
    cx.simulate_drag("files-list-resize", 30., 0.);
    assert!(width_is(&cx, "files-list", 750.));
    cx.simulate_drag("files-list-resize", 1000., 0.);
    assert!(width_is(&cx, "files-list", 919.));
    let renders = cx.renders();
    for width in 981..1440 {
        cx.simulate_resize(width as f32, 900.);
    }
    cx.simulate_resize(981., 900.);
    assert_eq!(list_held(&cx), (460., 460., 460.));
    assert_eq!(
        cx.renders(),
        renders,
        "the panes stand side by side at each"
    );
    cx.simulate_resize(980., 900.);
    assert!(cx.find("files-list-resize").is_none());
}

#[test]
fn split_a_file_opens_beside_its_folder_and_a_folder_there_takes_its_place() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    cx.simulate_click("files/place/home");
    cx.run_until_parked();
    assert!(cx.has_text(say!(open_file_to_see_it)));
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    assert!(cx.find("files-list").is_some() && cx.find("files-detail").is_some());
    assert!(cx.has_text(NOTES), "the file shows: {:?}", cx.texts());
    assert!(cx.has_text("docs"), "its folder stays listed beside it");
    cx.simulate_click("files/entry/docs");
    cx.run_until_parked();
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
    assert!(
        cx.has_text(say!(open_file_to_see_it)),
        "the folder took the file's place"
    );
}

#[test]
fn split_a_snapshot_opens_beside_the_history() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_click("files/snapshot/1");
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(first_snapshot_everything_in_it)),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.has_text("Say more"),
        "the history stays listed beside it"
    );
}

#[test]
fn an_image_shows_as_its_picture() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/dot.png");
    cx.run_until_parked();
    let under = format!(
        "{} · {}",
        words::kind(&file(), Preview::Picture),
        view::design::byte_size(PNG.len() as u64)
    );
    assert!(shows(&cx, &under), "{:?}", cx.texts());
    assert!(
        matches!(cx.find("files-picture"), Some(wire::Node::Image { .. })),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_restored_view_reads_what_landed_while_it_was_away() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1000.);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    let bytes = cx.snapshot().unwrap();
    commit(
        &net,
        net.me(),
        "Share more",
        vec![put(&net, "/shared/more.txt", b"more")],
    );
    cx.restore::<Files>(&bytes).unwrap();
    cx.run_until_parked();
    assert!(cx.has_text("Share more"), "{:?}", cx.texts());
}

type Reads = Rc<RefCell<Vec<String>>>;

fn held_blob(net: &Network, id: &str) -> Result<Option<Vec<u8>>, Error> {
    let answer = net.answer("blob.get", None, &view::wire::encode(&id.to_owned()))?;
    Ok(view::wire::decode(&answer).expect("blob.get answers a blob or none"))
}

fn distinct(reads: &[String]) -> usize {
    reads.iter().collect::<BTreeSet<_>>().len()
}

fn picture_page(size: usize) -> (TestAppContext, Network, Reads) {
    let bytes = [PNG.as_slice(), &film(size - PNG.len())].concat();
    shared_file_page("big.png", &bytes)
}

fn schema_page(size: usize) -> (TestAppContext, Network, Reads) {
    let mut bytes = MESSAGING_001.as_bytes().to_vec();
    bytes.resize(size, b' ');
    shared_file_page("big.schema", &bytes)
}

fn shared_file_page(name: &str, bytes: &[u8]) -> (TestAppContext, Network, Reads) {
    let net = seeded();
    let file = put(&net, &format!("/shared/{name}"), bytes);
    commit(&net, net.me(), "A big file", vec![file]);
    let mut cx = desktop(&net);
    let reads = Reads::default();
    let kept = reads.clone();
    reads_by_blobs(&cx, &net);
    let blobs = net.clone();
    cx.host().handle::<BlobGet>(move |id| {
        kept.borrow_mut().push(id.clone());
        held_blob(&blobs, &id)
    });
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    reads.borrow_mut().clear();
    cx.simulate_click(&format!("files/entry/{name}"));
    cx.run_until_parked();
    (cx, net, reads)
}

fn picture_in_a_room_of_400(touch: bool, side: u32) -> TestAppContext {
    let (mut cx, _, _) = shared_file_page("photo.png", &png_of(side, side));
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    cx.simulate_bounds("files-picture-width", (0., 0.), (400., 1.));
    cx
}

fn is_off(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

#[test]
fn a_picture_is_zoomed_on_a_computer_and_on_a_phone() {
    for touch in [false, true] {
        let mut cx = picture_in_a_room_of_400(touch, 800);
        assert!(width_is(&cx, "files-picture", 400.), "{touch}");
        assert!(shows(&cx, "50%"), "{:?}", cx.texts());
        assert!(is_off(&cx, "files-zoom-fit"), "it fits already");
        cx.simulate_click("files-zoom-in");
        assert!(width_is(&cx, "files-picture", 600.), "{touch}");
        assert!(shows(&cx, "75%"), "{:?}", cx.texts());
        let heard_over = cx.style("files-picture-room").min_size.width;
        let heard_over = view::testing::drawn_px(heard_over);
        assert_eq!(heard_over, (!touch).then_some(600.), "a pinch is heard");
        cx.simulate_bounds("files-picture-width", (0., 0.), (320., 1.));
        assert!(width_is(&cx, "files-picture", 480.), "{touch}");
        cx.simulate_click("files-zoom-out");
        assert!(width_is(&cx, "files-picture", 320.), "{touch}");
        assert!(is_off(&cx, "files-zoom-fit"));
        let pinch = view::PinchEvent {
            delta: 0.5,
            ..Default::default()
        };
        cx.simulate_pinch("files-picture-room", pinch);
        assert!(width_is(&cx, "files-picture", 480.), "{touch}");
        cx.simulate_click("files-zoom-fit");
        assert!(width_is(&cx, "files-picture", 320.), "{touch}");
    }
}

#[test]
fn a_picture_wider_than_its_room_is_zoomed_as_far_as_its_own_size() {
    let mut cx = picture_in_a_room_of_400(true, 4000);
    assert!(shows(&cx, "10%"), "{:?}", cx.texts());
    for _ in 0..6 {
        assert!(!is_off(&cx, "files-zoom-in"));
        cx.simulate_click("files-zoom-in");
    }
    assert!(width_is(&cx, "files-picture", 4000.));
    assert!(shows(&cx, "100%"), "{:?}", cx.texts());
    assert!(is_off(&cx, "files-zoom-in"));
}

#[test]
fn a_small_picture_is_drawn_no_larger_than_it_is() {
    for touch in [false, true] {
        let cx = picture_in_a_room_of_400(touch, 24);
        assert!(width_is(&cx, "files-picture", 24.), "{touch}");
        assert!(shows(&cx, "100%"), "{:?}", cx.texts());
    }
}

#[test]
fn a_zoomed_picture_starts_over_when_another_file_opens() {
    let mut cx = picture_in_a_room_of_400(false, 800);
    cx.simulate_click("files-zoom-in");
    cx.simulate_click("files/crumb:/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/photo.png");
    cx.run_until_parked();
    assert!(width_is(&cx, "files-picture", 400.));
}

#[test]
fn a_picture_larger_than_one_chunk_is_read_whole_from_its_blobs() {
    let size = 2 * files::CHUNK_SIZE as usize + 8;
    let (cx, _, reads) = picture_page(size);
    assert_eq!(distinct(&reads.borrow()), 3, "its three chunks");
    let Some(wire::Node::Image {
        data: Some(wire::ImageData::Encoded(bytes)),
        ..
    }) = cx.find("files-picture")
    else {
        panic!("no picture: {:?}", cx.texts());
    };
    assert_eq!(bytes.len(), size);
}

#[test]
fn a_picture_on_screen_is_not_read_again_by_a_commit_that_leaves_it() {
    let (mut cx, net, reads) = picture_page(2 * files::CHUNK_SIZE as usize + 8);
    let first = reads.borrow().len();
    commit(
        &net,
        net.me(),
        "Another file",
        vec![put(&net, "/shared/other.txt", b"other")],
    );
    cx.run_until_parked();
    assert_eq!(reads.borrow().len(), first, "nothing of it is read again");
    assert!(
        matches!(cx.find("files-picture"), Some(wire::Node::Image { .. })),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_picture_read_short_of_its_size_says_so() {
    let net = seeded();
    let mut bytes = PNG.to_vec();
    bytes.resize(2 * files::CHUNK_SIZE as usize, 0);
    commit(
        &net,
        net.me(),
        "A big picture",
        vec![put(&net, "/shared/big.png", &bytes)],
    );
    let mut cx = desktop(&net);
    let blobs = net.clone();
    cx.host().handle::<BlobGet>(move |id| {
        let mut held = held_blob(&blobs, &id)?;
        if let Some(bytes) = held
            .as_mut()
            .filter(|bytes| bytes.len() as u64 == files::CHUNK_SIZE)
        {
            bytes.pop();
        }
        Ok(held)
    });
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/big.png");
    cx.run_until_parked();
    assert!(cx.find("files-picture").is_none());
    assert!(cx.find("files-file-refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_picture_of_any_size_is_read_whole_and_drawn() {
    let size = 9 * files::CHUNK_SIZE as usize;
    let (cx, _, reads) = picture_page(size);
    assert_eq!(distinct(&reads.borrow()), 9, "every chunk");
    let Some(wire::Node::Image {
        data: Some(wire::ImageData::Encoded(bytes)),
        ..
    }) = cx.find("files-picture")
    else {
        panic!("no picture: {:?}", cx.texts());
    };
    assert_eq!(bytes.len(), size);
}

#[test]
fn a_schema_past_the_preview_is_read_whole_and_drawn() {
    let (cx, _, reads) = schema_page(2 * files::CHUNK_SIZE as usize + 8);
    assert_eq!(distinct(&reads.borrow()), 3, "its three chunks");
    assert!(cx.find("files-schema-Op/Post").is_some());
    assert!(!shows(&cx, "\"declaration\""), "{:?}", cx.texts());
}

#[test]
fn a_schema_on_screen_is_not_read_again_by_a_commit_that_leaves_it() {
    let (mut cx, net, reads) = schema_page(2 * files::CHUNK_SIZE as usize + 8);
    let first = reads.borrow().len();
    let other = put(&net, "/shared/other.txt", b"other");
    commit(&net, net.me(), "Another file", vec![other]);
    cx.run_until_parked();
    assert_eq!(reads.borrow().len(), first, "nothing of it is read again");
    assert!(cx.find("files-schema-Op/Post").is_some());
}

pub(super) fn held(net: &Network, path: &str) -> Vec<u8> {
    let read = files::Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    match net.query(files::PROGRAM, &read) {
        Ok(files::Reply::Contents(contents)) => contents.bytes,
        other => panic!("{path}: {other:?}"),
    }
}

fn film(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at % 251) as u8).collect()
}

struct Sends {
    puts: Rc<RefCell<Vec<Vec<NewBlob>>>>,
    ops: Rc<RefCell<Vec<files::Op>>>,
}

fn sends(
    cx: &TestAppContext,
    net: &Network,
    answer: impl Fn(usize, &PutBlobs) -> Option<Error> + 'static,
) -> Sends {
    let puts = Rc::new(RefCell::new(Vec::new()));
    let asked = puts.clone();
    let chain = net.clone();
    cx.host().ends::<OpPut>(move |ask| {
        asked.borrow_mut().push(ask.blobs.clone());
        if let Some(refusal) = answer(asked.borrow().len(), &ask) {
            return Err(refusal);
        }
        let reply = chain.answer("op.put", None, &view::wire::encode(&ask))?;
        Ok(view::wire::decode(&reply).expect("op.put answers its ids"))
    });
    let ops = Rc::new(RefCell::new(Vec::new()));
    let sent = ops.clone();
    let chain = net.clone();
    cx.host().handle::<Submit<files::Files>>(move |op| {
        sent.borrow_mut().push(op.clone());
        let reply = chain.answer(
            "op.submit",
            Some(files::PROGRAM),
            &Submit::<files::Files>::encode_request(&op),
        )?;
        Ok(view::wire::decode(&reply).expect("op.submit answers its outcome"))
    });
    Sends { puts, ops }
}

#[test]
fn an_uploaded_picture_is_committed_and_opens_as_itself() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    net.device(&[("dot.png", &PNG)]);
    begin(&mut cx, "upload");
    assert!(cx.has_text("dot.png"), "{:?}", cx.texts());
    commit_form(&mut cx);
    assert!(
        shows(&cx, &words::uploads(&["dot.png"])),
        "{:?}",
        cx.texts()
    );
    assert_eq!(held(&net, "/home/dev/dot.png"), PNG);
    cx.simulate_click("files/entry/dot.png");
    cx.run_until_parked();
    assert!(cx.find("files-picture").is_some(), "{:?}", cx.texts());
}

fn dragged_in(net: &Network, files: &[(&str, &[u8])]) -> Vec<Picked> {
    net.device(files);
    let ask = wire::encode(&Pick { multiple: true });
    wire::decode(&net.answer(FilePick::KIND, None, &ask).unwrap()).unwrap()
}

#[test]
fn files_dropped_on_a_folder_open_its_upload_and_are_committed_there() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let dropped = dragged_in(&net, &[("dot.png", &PNG), ("notes.txt", b"again")]);
    cx.simulate_file_drop("files/entry/notes.txt", dropped);
    cx.run_until_parked();
    assert_eq!(submit_says(&cx).as_deref(), Some("Upload"));
    assert!(cx.has_text("dot.png"), "{:?}", cx.texts());
    assert!(
        shows(&cx, say!(replaces_file_there)),
        "it says what it would write over: {:?}",
        cx.texts()
    );
    commit_form(&mut cx);
    assert_eq!(held(&net, "/home/dev/dot.png"), PNG);
    assert_eq!(held(&net, "/home/dev/notes.txt"), b"again");
}

#[test]
fn beside_an_open_file_a_drop_goes_to_the_folder_listed_there() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    open_home(&mut cx);
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    let dropped = dragged_in(&net, &[("dot.png", &PNG)]);
    cx.simulate_file_drop("files-folder", dropped);
    cx.run_until_parked();
    commit_form(&mut cx);
    assert_eq!(held(&net, "/home/dev/dot.png"), PNG);
}

#[test]
fn a_folder_the_reader_may_not_write_takes_no_drop() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let takes = |cx: &TestAppContext| cx.interactivity("files-folder").on_file_drop.is_some();
    assert!(takes(&cx), "their own home does");
    cx.simulate_click("files/crumb:/home");
    cx.run_until_parked();
    cx.simulate_click("files/entry/ada");
    cx.run_until_parked();
    assert!(cx.has_text("diary.txt"), "{:?}", cx.texts());
    assert!(!takes(&cx));
}

#[test]
fn an_upload_puts_each_file_from_the_device_then_commits_only_their_ids() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let big = film(2 * files::CHUNK_SIZE as usize + 3);
    net.device(&[("film.mov", &big), ("note.txt", b"hi")]);
    let sends = sends(&cx, &net, |_, _| None);
    begin(&mut cx, "upload");
    commit_form(&mut cx);
    let picked = |file, offset, len| NewBlob {
        kind: files::CHUNK.into(),
        body: BlobBody::Picked { file, offset, len },
    };
    let chunk = files::CHUNK_SIZE;
    assert_eq!(
        *sends.puts.borrow(),
        [
            vec![
                picked(1, 0, chunk),
                picked(1, chunk, chunk),
                picked(1, 2 * chunk, 3)
            ],
            vec![picked(2, 0, 2)],
        ],
        "a put per file, its chunks read by the host, never by the view"
    );
    let ops = sends.ops.borrow();
    assert_eq!(ops.len(), 1, "one commit");
    assert!(
        shows(&cx, &words::uploads(&["film.mov", "note.txt"])),
        "{:?}",
        cx.texts()
    );
    assert_eq!(held(&net, "/home/dev/film.mov"), big);
    assert_eq!(held(&net, "/home/dev/note.txt"), b"hi");
}

#[test]
fn a_refused_put_stops_the_upload_and_commit_again_goes_on_from_it() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let big = film(files::CHUNK_SIZE as usize + 3);
    net.device(&[("film.mov", &big), ("note.txt", b"hi")]);
    let sends = sends(&cx, &net, |count, _| {
        (count == 2).then(|| Error::new("unavailable", "the node is away"))
    });
    begin(&mut cx, "upload");
    commit_form(&mut cx);
    assert!(shows(&cx, "the node is away"), "{:?}", cx.texts());
    assert!(sends.ops.borrow().is_empty(), "no commit before every put");
    commit_form(&mut cx);
    let puts = sends.puts.borrow();
    assert_eq!(puts.len(), 3, "the film once, the note twice");
    assert_eq!(puts[1], puts[2], "the note again, not the film");
    assert_eq!(held(&net, "/home/dev/film.mov"), big);
    assert_eq!(held(&net, "/home/dev/note.txt"), b"hi");
}

#[test]
fn a_text_file_goes_up_as_a_chunk_and_its_commit_names_it() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let sends = sends(&cx, &net, |_, _| None);
    begin(&mut cx, "new-file");
    cx.simulate_input("files/write/name", "todo.txt");
    cx.simulate_input("files/write/text", "buy milk");
    commit_form(&mut cx);
    assert_eq!(
        *sends.puts.borrow(),
        [vec![NewBlob {
            kind: files::CHUNK.into(),
            body: BlobBody::Bytes(b"buy milk".to_vec()),
        }]]
    );
    let chunk = net.put_blob(files::CHUNK, b"buy milk".to_vec()).unwrap();
    let ops = sends.ops.borrow();
    let [files::Op::Commit { changes, .. }] = ops.as_slice() else {
        panic!("one commit: {ops:?}");
    };
    assert!(
        matches!(&changes[..], [Change::Put { content: Content::Chunks { size: 8, chunks }, .. }] if *chunks == [chunk]),
        "{changes:?}"
    );
    assert_eq!(held(&net, "/home/dev/todo.txt"), b"buy milk");
}

#[test]
fn an_empty_text_file_puts_nothing_and_commits_no_chunks() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let sends = sends(&cx, &net, |_, _| None);
    begin(&mut cx, "new-file");
    cx.simulate_input("files/write/name", "empty.txt");
    commit_form(&mut cx);
    assert!(sends.puts.borrow().is_empty(), "no blob to put");
    assert_eq!(held(&net, "/home/dev/empty.txt"), b"");
}

#[test]
fn a_file_past_32_mib_goes_up_in_chunks_as_any_other_does() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let huge = film((32 << 20) + 1);
    net.device(&[("huge.iso", &huge), ("notes.txt", b"new")]);
    let sends = sends(&cx, &net, |_, _| None);
    begin(&mut cx, "upload");
    assert!(
        shows(&cx, say!(replaces_file_there)),
        "notes.txt is there already"
    );
    commit_form(&mut cx);
    let chunks: Vec<usize> = sends.puts.borrow().iter().map(Vec::len).collect();
    assert_eq!(chunks, [33, 1], "a chunk per CHUNK_SIZE, nothing left out");
    assert_eq!(held(&net, "/home/dev/huge.iso"), huge);
    assert_eq!(held(&net, "/home/dev/notes.txt"), b"new");
}

#[test]
fn a_refused_put_says_why_on_its_files_row_until_it_is_put_again() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    net.device(&[("a.txt", b"a"), ("b.txt", b"b")]);
    let refusal = "the node is away";
    sends(&cx, &net, move |count, _| {
        (count == 2).then(|| Error::new("unavailable", refusal))
    });
    begin(&mut cx, "upload");
    commit_form(&mut cx);
    let first = format!("{:?}", cx.node("files/upload/0"));
    let second = format!("{:?}", cx.node("files/upload/1"));
    assert!(second.contains(refusal), "{second}");
    assert!(!first.contains(refusal), "{first}");
    assert!(
        cx.find("files/write/refused").is_none(),
        "said once, on its row"
    );
    commit_form(&mut cx);
    assert!(!shows(&cx, refusal), "{:?}", cx.texts());
    assert_eq!(held(&net, "/home/dev/b.txt"), b"b");
}

#[test]
fn a_pick_with_nothing_to_send_offers_no_commit() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    net.device(&[("docs", b"not a folder")]);
    begin(&mut cx, "upload");
    assert!(
        shows(&cx, &words::held_by(&files::NodeRow::Dir { entries: 1 })),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text(say!(none_of_these_files_can)));
    assert_eq!(
        cx.interactivity("files/write/submit").aria.disabled,
        Some(true)
    );
}

#[test]
fn a_dropped_upload_form_gives_its_picked_files_back() {
    let released = |cx: &TestAppContext| cx.host().requests::<methods::FileRelease>();
    for way in ["files/write/cancel", "files/entry/docs"] {
        let net = seeded();
        let mut cx = desktop(&net);
        open_home(&mut cx);
        net.device(&[("dot.png", &PNG)]);
        begin(&mut cx, "upload");
        assert!(released(&cx).is_empty(), "the open form still holds it");
        cx.simulate_click(way);
        cx.run_until_parked();
        assert_eq!(released(&cx), [vec![1]], "{way}");
    }
}

#[test]
fn a_cancel_opens_nothing_and_a_refused_pick_says_why() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    net.device(&[]);
    begin(&mut cx, "upload");
    assert!(cx.find("files/write").is_none(), "cancelled: no form");
    cx.host()
        .refuse::<FilePick>("host_fault", "File picker not yet implemented for iOS");
    begin(&mut cx, "upload");
    assert!(
        shows(&cx, "File picker not yet implemented for iOS"),
        "{:?}",
        cx.texts()
    );
}

const PRESS: (f32, f32) = (240., 180.);

pub(super) fn right_press(cx: &mut TestAppContext, key: &str) {
    let event = MouseDownEvent {
        button: MouseButton::Right,
        position: Point {
            x: px(PRESS.0),
            y: px(PRESS.1),
        },
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(key, event);
    cx.run_until_parked();
}

fn menu(cx: &TestAppContext) -> Option<((f32, f32), Vec<String>)> {
    fn find(node: &wire::Node) -> Option<((f32, f32), Vec<String>)> {
        if let wire::Node::Anchored {
            position: Some([x, y]),
            children,
            ..
        } = node
            && let Some(menu) = children.iter().find(|child| child.key() == Some(MENU))
        {
            let items = menu.children().iter().filter_map(|item| {
                let slug = item.key()?.strip_prefix("files/menu/")?;
                Some(slug.to_owned())
            });
            return Some(((*x, *y), items.collect()));
        }
        node.children().iter().find_map(find)
    }
    find(cx.root())
}

pub(super) fn items(cx: &TestAppContext) -> Vec<String> {
    menu(cx).map(|(_, items)| items).unwrap_or_default()
}

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

#[test]
fn a_right_press_on_a_file_opens_its_menu_at_the_pointer() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    assert_eq!(menu(&cx), None);
    right_press(&mut cx, "files/entry/notes.txt");
    assert_eq!(
        menu(&cx),
        Some((
            PRESS,
            vec![
                "open".into(),
                "copy-link".into(),
                "make-link".into(),
                "make-copy".into(),
                "rename".into(),
                "remove".into()
            ]
        )),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text(say!(open)) && cx.has_text(say!(copy_link)));
    assert_eq!(cx.interactivity(MENU).role, Some(Role::Menu));
    assert_eq!(focused(&cx), Some(MENU), "the menu takes the keys");
}

#[test]
fn a_folders_row_offers_its_page_its_link_and_its_own_writes() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/docs");
    let offered = ["open", "copy-link", "make-link", "rename", "remove"];
    assert_eq!(items(&cx), offered);
    cx.simulate_click("files/menu/remove");
    cx.run_until_parked();
    assert!(
        cx.has_text("Delete /home/dev/docs and everything in it?"),
        "a folder's removal takes what it holds: {:?}",
        cx.texts()
    );
    assert_eq!(menu(&cx), None, "the form opens in the menu's place");
}

#[test]
fn a_row_another_account_writes_offers_its_page_its_link_and_what_is_made_of_it() {
    let net = seeded();
    let mut cx = linked(&net);
    cx.simulate_click("files/place/everything");
    cx.run_until_parked();
    cx.simulate_click("files/entry/home");
    cx.run_until_parked();
    cx.simulate_click("files/entry/ada");
    cx.run_until_parked();
    right_press(&mut cx, "files/entry/diary.txt");
    assert_eq!(items(&cx), ["open", "copy-link", "make-link", "make-copy"]);
}

#[test]
fn copy_link_puts_the_rows_link_on_the_clipboard_and_says_so() {
    let net = seeded();
    let mut cx = linked(&net);
    let copied = Rc::new(RefCell::new(Vec::new()));
    let held = copied.clone();
    cx.host().handle::<ClipboardWrite>(move |text| {
        held.borrow_mut().push(text);
        Ok(())
    });
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    cx.simulate_click("files/menu/copy-link");
    cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        ["duck://net-0a1b2c3d/@ducktape-industries/files/home/dev/notes.txt"]
    );
    assert_eq!(cx.answers(), [(1, say!(link_copied))]);
    assert_eq!(menu(&cx), None);
    stands_on(&cx, "files/entry/notes.txt");
}

#[test]
fn a_refused_copy_says_why_over_the_list_until_it_is_put_away() {
    let net = seeded();
    let mut cx = linked(&net);
    cx.host()
        .refuse::<ClipboardWrite>("host_fault", "the clipboard is locked");
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    cx.simulate_click("files/menu/copy-link");
    cx.run_until_parked();
    assert!(shows(&cx, "the clipboard is locked"), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(link_copied)));
    assert!(cx.lies_over_content("files-note"));
    cx.simulate_click("files-note-dismiss");
    cx.run_until_parked();
    assert!(cx.find("files-note").is_none(), "{:?}", cx.texts());
}

#[test]
fn before_the_session_names_a_chain_no_link_is_offered() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    let offered = ["open", "make-link", "make-copy", "rename", "remove"];
    assert_eq!(items(&cx), offered);
}

#[test]
fn open_from_the_menu_opens_the_rows_page() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    cx.simulate_click("files/menu/open");
    cx.run_until_parked();
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert_eq!(menu(&cx), None);
}

#[test]
fn a_rename_from_a_rows_menu_moves_that_row() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    cx.simulate_click("files/menu/rename");
    cx.run_until_parked();
    assert!(
        cx.has_text(&words::form_title(&crate::write::Write::Rename {
            path: "/home/dev/notes.txt".into()
        })),
        "the row's form, not the folder's: {:?}",
        cx.texts()
    );
    cx.simulate_input("files/write/name", "/home/dev/todo.txt");
    commit_form(&mut cx);
    assert!(
        cx.find("files/entry/todo.txt").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files/entry/notes.txt").is_none());
    assert!(
        cx.find("files/entry/docs").is_some(),
        "the folder stays on screen"
    );
    stands_on(&cx, "files/entry/todo.txt");
}

#[test]
fn split_the_row_of_the_file_open_beside_offers_its_edit() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    cx.simulate_click("files/place/home");
    cx.run_until_parked();
    right_press(&mut cx, "files/entry/notes.txt");
    assert!(
        !items(&cx).contains(&"edit".to_owned()),
        "a row's text is not read: no edit"
    );
    cx.simulate_dismiss("files-menu-overlay");
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    right_press(&mut cx, "files/entry/notes.txt");
    let offered = ["open", "edit", "make-link", "make-copy", "rename", "remove"];
    assert_eq!(items(&cx), offered);
    cx.simulate_click("files/menu/edit");
    cx.run_until_parked();
    assert!(
        cx.has_text(NOTES),
        "the edit starts from the text: {:?}",
        cx.texts()
    );
}

#[test]
fn a_right_press_on_the_room_under_the_rows_offers_what_is_made_in_the_folder() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files-entries");
    assert_eq!(items(&cx), ["new-folder", "new-file", "upload"]);
    net.device(&[("todo.txt", b"buy milk")]);
    cx.simulate_click("files/menu/upload");
    cx.run_until_parked();
    assert!(
        cx.has_text("todo.txt"),
        "the upload's form: {:?}",
        cx.texts()
    );
    assert_eq!(menu(&cx), None);
}

#[test]
fn a_folder_the_reader_cannot_write_opens_no_menu_on_its_room() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    cx.simulate_click("home");
    cx.run_until_parked();
    cx.simulate_click("files/entry/ada");
    cx.run_until_parked();
    right_press(&mut cx, "files-entries");
    assert_eq!(menu(&cx), None, "{:?}", cx.texts());
}

#[test]
fn a_home_in_the_folder_of_homes_opens_no_writes_and_its_room_no_menu() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    cx.simulate_click("home");
    cx.run_until_parked();
    right_press(&mut cx, "files/entry/dev");
    assert_eq!(items(&cx), ["open", "copy-link"], "{:?}", cx.texts());
    cx.simulate_key_down(MENU, "escape");
    right_press(&mut cx, "files-entries");
    assert_eq!(menu(&cx), None, "{:?}", cx.texts());
}

#[test]
fn escape_or_a_press_outside_closes_the_menu_and_the_keys_go_back_to_its_row() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    cx.simulate_key_down(MENU, "escape");
    assert_eq!(menu(&cx), None);
    stands_on(&cx, "files/entry/notes.txt");
    right_press(&mut cx, "files/entry/docs");
    cx.simulate_dismiss("files-menu-overlay");
    assert_eq!(menu(&cx), None);
    stands_on(&cx, "files/entry/docs");
}

fn stands_on(cx: &TestAppContext, row: &str) {
    assert_eq!(focused(cx), Some(ENTRIES));
    let met = cx.interactivity(row).aria.active_descendant;
    assert!(met, "the arrows are not at {row}: {:?}", cx.texts());
}

fn key(cx: &mut TestAppContext, list: &str, pressed: &str) {
    cx.simulate_key_down(list, pressed);
    cx.run_until_parked();
}

fn heard(cx: &TestAppContext, place: &str) -> Vec<(Role, String)> {
    let told = cx.node(place).children().iter().map(|told| {
        let told = told.interactivity().expect("a told thing is said");
        let words = told.aria.label.as_deref().unwrap_or_default();
        (
            told.role.expect("a told thing has a role"),
            words.to_owned(),
        )
    });
    told.collect()
}

#[test]
fn a_folder_is_one_tab_stop_and_enter_opens_the_entry_the_arrows_are_at() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_enter("files/place/home");
    cx.run_until_parked();
    stands_on(&cx, "files/entry/docs");
    cx.simulate_tab(true);
    let next = focused(&cx).map(str::to_owned);
    let is_a_row = next.is_some_and(|next| next.starts_with("files/entry/"));
    assert!(!is_a_row, "every entry is a Tab stop of its own");
    cx.simulate_tab(false);
    key(&mut cx, ENTRIES, "down");
    key(&mut cx, ENTRIES, "enter");
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    cx.simulate_enter("files/crumb:/home/dev");
    cx.run_until_parked();
    stands_on(&cx, "files/entry/notes.txt");
}

#[test]
fn an_entry_says_its_name_and_what_it_holds() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let row = cx.interactivity("files/entry/docs");
    assert_eq!(row.role, Some(Role::ListBoxOption));
    assert_eq!(row.aria.label.as_deref(), Some("docs. 1 item"));
}

#[test]
fn backspace_goes_up_a_folder_and_stands_on_the_one_left() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_enter("files/place/home");
    cx.run_until_parked();
    key(&mut cx, ENTRIES, "enter");
    assert_eq!(page(&cx).as_deref(), Some("home/dev/docs"));
    key(&mut cx, ENTRIES, "backspace");
    assert_eq!(page(&cx).as_deref(), Some("home/dev"));
    stands_on(&cx, "files/entry/docs");
    key(&mut cx, ENTRIES, "backspace");
    stands_on(&cx, "files/entry/dev");
}

#[test]
fn a_folder_still_being_read_keeps_the_keys_and_the_page_left_stands() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_enter("files/place/home");
    cx.run_until_parked();
    let left = cx.texts();
    holds_reads(&cx);
    key(&mut cx, ENTRIES, "enter");
    assert_eq!(focused(&cx), Some(ENTRIES));
    assert_eq!(cx.texts(), left, "nothing is taken away before it is read");
    assert_eq!(page(&cx).as_deref(), Some("home/dev"));
    assert!(
        cx.find("files-coming").is_some(),
        "a read that lasts is said"
    );
    answers_held_reads(&mut cx, &net);
    assert_eq!(focused(&cx), Some(ENTRIES));
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
    assert!(!cx.has_text("notes.txt"), "{:?}", cx.texts());
    assert_eq!(page(&cx).as_deref(), Some("home/dev/docs"));
    assert!(cx.find("files-coming").is_none());
}

#[test]
fn a_folder_that_cannot_be_read_has_its_own_page_say_why() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    holds_reads(&cx);
    cx.simulate_click("files/entry/docs");
    cx.run_until_parked();
    cx.host()
        .refuse::<Ask<files::Files>>("unavailable", "the node is away");
    cx.host().answer_held::<Ask<files::Files>>();
    cx.run_until_parked();
    assert!(
        cx.find("files-folder-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("docs"), "its path: {:?}", cx.texts());
    assert!(!cx.has_text("notes.txt"), "{:?}", cx.texts());
    answers_held_reads(&mut cx, &net);
    cx.simulate_click("files-folder-retry");
    cx.run_until_parked();
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
    assert_eq!(page(&cx).as_deref(), Some("home/dev/docs"));
}

/// Answers nothing that says what protects a path, and tells of every question.
fn holds_what_protects(cx: &TestAppContext, net: &Network) -> Rc<RefCell<Vec<files::Query>>> {
    let (chain, asked) = (net.clone(), Rc::<RefCell<Vec<_>>>::default());
    let asks = asked.clone();
    cx.host()
        .handle_or_hold::<Ask<files::Files>>(move |query: files::Query| {
            asks.borrow_mut().push(query.clone());
            match &query {
                files::Query::PersonalOf { .. }
                | files::Query::PersonalBefore { .. }
                | files::Query::SealedTo { .. } => None,
                _ => Some(chain.query(files::PROGRAM, &query)),
            }
        });
    asked
}

/// Far from the node, each question that waits for the answer to another is a wait of its own.
fn is_read_beside_what_protects_it(cx: &mut TestAppContext, net: &Network, row: &str, path: &str) {
    let asked = holds_what_protects(cx, net);
    cx.simulate_click(row);
    cx.run_until_parked();
    let asked = asked.borrow();
    let is_asked = |is: &dyn Fn(&files::Query) -> bool| asked.iter().any(is);
    assert!(
        is_asked(&|query| matches!(query, files::Query::SealedTo { paths } if paths == &[path])),
        "{asked:?}"
    );
    assert!(
        is_asked(&|query| matches!(query, files::Query::Listing { path: of, .. } if of == path)),
        "{asked:?}"
    );
}

#[test]
fn a_folder_a_list_shows_unsealed_is_read_beside_what_protects_it() {
    let net = seeded();
    let beside = vec![put(&net, "/home/dev/drafts/one.md", b"# One")];
    commit(&net, net.me(), "Start a draft", beside);
    let mut cx = desktop(&net);
    open_home(&mut cx);
    is_read_beside_what_protects_it(&mut cx, &net, "files/entry/docs", "/home/dev/docs");
    assert!(!cx.has_text("plan.md"), "what protects it is not known yet");
}

#[test]
fn a_place_is_read_beside_what_protects_it() {
    let net = seeded();
    let mut cx = desktop(&net);
    is_read_beside_what_protects_it(&mut cx, &net, "files/place/shared", "/shared");
    assert!(
        !cx.has_text("readme.txt"),
        "what protects it is not known yet"
    );
}

#[test]
fn a_path_no_list_showed_is_named_only_once_the_readers_own_folders_are_known() {
    let net = seeded();
    let mut cx = linked(&net);
    let routes = cx.host().stream::<HostRoute>();
    let asked = holds_what_protects(&cx, &net);
    routes.send("home/dev/docs".into());
    cx.run_until_parked();
    let asked = asked.borrow();
    let mut own = asked.iter();
    assert!(
        own.any(|query| matches!(query, files::Query::PersonalOf { .. })),
        "{asked:?}"
    );
    let told = asked.iter().map(|query| format!("{query:?}"));
    let named: Vec<String> = told.filter(|query| query.contains("dev/docs")).collect();
    assert!(named.is_empty(), "{named:?}");
}

pub(super) fn holds_the_rows_of_shared(cx: &TestAppContext, net: &Network, reads_files: bool) {
    let chain = net.clone();
    let answers = move |query: files::Query| match &query {
        files::Query::Listing { path, .. } if path == "/shared" => None,
        _ => Some(chain.query(files::PROGRAM, &query)),
    };
    cx.host().handle_or_hold::<Ask<files::Files>>(answers);
    match reads_files {
        true => reads_contents(cx, net),
        false => (cx.host()).refuse::<Ask<files_trait::Asked>>("unavailable", "the node is away"),
    }
}

#[test]
fn an_open_file_stays_until_the_folder_of_the_file_gone_to_is_read() {
    for reads_files in [true, false] {
        let net = seeded();
        let mut cx = linked(&net);
        let routes = cx.host().stream::<HostRoute>();
        routes.send("home/dev/notes.txt".into());
        cx.run_until_parked();
        let left = cx.texts();
        assert!(cx.has_text(NOTES), "{left:?}");
        holds_the_rows_of_shared(&cx, &net, reads_files);
        routes.send("shared/readme.txt".into());
        cx.run_until_parked();
        assert_eq!(
            cx.texts(),
            left,
            "the file read meanwhile shows nothing yet"
        );
        assert!(cx.find("files-file-refused").is_none());
        assert!(cx.find("files-coming").is_some());
        answers_held_reads(&mut cx, &net);
        assert_eq!(page(&cx).as_deref(), Some("shared/readme.txt"));
        assert!(!cx.has_text(NOTES), "{:?}", cx.texts());
        assert_eq!(cx.has_text("read me"), reads_files, "{:?}", cx.texts());
        assert_eq!(cx.find("files-file-refused").is_some(), !reads_files);
    }
}

#[test]
fn back_before_the_next_file_is_read_leaves_the_open_file_as_it_is() {
    let net = with_guide();
    let mut cx = linked(&net);
    let routes = cx.host().stream::<HostRoute>();
    routes.send("home/dev/docs/guide.md".into());
    cx.run_until_parked();
    holds_the_rows_of_shared(&cx, &net, true);
    routes.send("shared/readme.txt".into());
    cx.run_until_parked();
    routes.send("home/dev/docs/guide.md".into());
    cx.run_until_parked();
    assert!(cx.find("files-coming").is_none());
    assert!(cx.find("files-markdown-0-h").is_some(), "{:?}", cx.texts());
    answers_held_reads(&mut cx, &net);
    assert_eq!(page(&cx).as_deref(), Some("home/dev/docs/guide.md"));
    assert!(!cx.has_text("read me"), "{:?}", cx.texts());
}

#[test]
fn the_row_a_menu_was_opened_on_keeps_the_ground_it_had_under_the_pointer() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    let ground = |cx: &TestAppContext, row: &str| {
        let fill = cx.style(row).background.as_ref();
        fill.and_then(|fill| fill.color())
            .and_then(|fill| fill.as_solid())
    };
    let lit = Some(Theme::light().surface);
    assert_ne!(ground(&cx, "files/entry/docs"), lit);
    right_press(&mut cx, "files/entry/docs");
    assert_eq!(ground(&cx, "files/entry/docs"), lit);
    assert_ne!(ground(&cx, "files/entry/notes.txt"), lit);
    cx.simulate_focus(MENU);
    cx.simulate_key_down(MENU, "escape");
    cx.run_until_parked();
    assert_eq!(menu(&cx), None);
    assert_ne!(ground(&cx, "files/entry/docs"), lit);
}

#[test]
fn the_menu_key_in_an_empty_folder_offers_what_is_made_in_it() {
    let net = seeded();
    let mut cx = linked(&net);
    let empty = Change::Mkdir {
        path: "/home/dev/empty".into(),
    };
    commit(&net, net.me(), "Make room", vec![empty]);
    open_home(&mut cx);
    cx.simulate_click("files/entry/empty");
    cx.run_until_parked();
    cx.simulate_focus(ENTRIES);
    key(&mut cx, ENTRIES, "menu");
    opened_under_the_row(&mut cx);
    assert_eq!(items(&cx), ["new-folder", "new-file", "upload"]);
}

#[test]
fn a_form_begun_from_a_rows_menu_gives_the_keys_back_to_the_list() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    right_press(&mut cx, "files/entry/notes.txt");
    cx.simulate_click("files/menu/rename");
    cx.run_until_parked();
    cx.simulate_click("files/write/cancel");
    cx.run_until_parked();
    stands_on(&cx, "files/entry/notes.txt");
}

#[test]
fn the_history_is_one_tab_stop_its_arrows_walk() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/tab/history");
    cx.run_until_parked();
    cx.simulate_focus("files-snapshots");
    key(&mut cx, "files-snapshots", "down");
    assert!(cx.interactivity("files/snapshot/2").aria.active_descendant);
    key(&mut cx, "files-snapshots", "enter");
    assert!(cx.find("files-snapshot").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_reader_is_told_what_opened_and_once_that_a_write_landed() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_notes(&mut cx);
    let opened = (Role::Status, words::opened("notes.txt"));
    assert_eq!(heard(&cx, "files-opened-told"), [opened]);
    begin(&mut cx, "remove");
    commit_form(&mut cx);
    assert_eq!(cx.answers(), [(1, "Done: Delete notes.txt")]);
    let told = heard(&cx, "files-note-told");
    assert!(told.is_empty(), "the line itself says it: {told:?}");
}

fn opened_under_the_row(cx: &mut TestAppContext) {
    assert_eq!(menu(cx), None, "not before the row says where it is");
    cx.simulate_bounds("files-menu-anchor", (20., 300.), (600., 40.));
    assert_eq!(menu(cx).map(|(at, _)| at), Some((20., 340.)));
    assert_eq!(focused(cx), Some(MENU));
}

#[test]
fn shift_f10_or_the_menu_key_opens_the_menu_of_the_row_the_arrows_are_at_under_it() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    cx.simulate_focus(ENTRIES);
    cx.simulate_key_down(ENTRIES, "down");
    stands_on(&cx, "files/entry/notes.txt");
    cx.simulate_key_down(ENTRIES, "shift-f10");
    opened_under_the_row(&mut cx);
    cx.simulate_key_down(MENU, "escape");
    cx.simulate_key_down(ENTRIES, "menu");
    opened_under_the_row(&mut cx);
    (0..4).for_each(|_| cx.simulate_key_down(MENU, "down"));
    cx.simulate_key_down(MENU, "enter");
    cx.run_until_parked();
    assert!(
        cx.has_text(&words::form_title(&crate::write::Write::Rename {
            path: "/home/dev/notes.txt".into()
        })),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn assistive_tech_opens_a_rows_menu_under_it() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    cx.simulate_a11y_action(
        "files/entry/notes.txt",
        view::accesskit::Action::ShowContextMenu,
        None,
    );
    opened_under_the_row(&mut cx);
    assert_eq!(items(&cx)[..3], ["open", "copy-link", "make-link"]);
}

#[test]
fn a_link_opened_into_files_opens_what_is_at_its_path() {
    let net = seeded();
    let mut cx = linked(&net);
    let routes = cx.host().stream::<HostRoute>();
    let link = crate::actions::link(&on_a_chain(&net).chain_id, "/home/dev/notes.txt")
        .expect("a link on a chain");
    let tail = ducklink::Link::parse(&link)
        .expect("a minted link parses")
        .tail;
    routes.send(tail.join("/"));
    cx.run_until_parked();
    assert!(cx.has_text(NOTES), "the file's page: {:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<view::methods::HostShowing>().last(),
        Some(&tail.join("/"))
    );
    let steps = |cx: &TestAppContext| cx.host().requests::<view::methods::HostNavigate>();
    let named = view::methods::Navigation::Visit(tail.join("/").into_bytes());
    assert_eq!(steps(&cx).last(), Some(&named));
    routes.send("home/dev/docs".into());
    cx.run_until_parked();
    assert!(
        cx.has_text("plan.md"),
        "the folder's page: {:?}",
        cx.texts()
    );
    assert_eq!(
        cx.host().requests::<view::methods::HostShowing>().last(),
        Some(&"home/dev/docs".to_owned())
    );
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(tail.join("/").into_bytes());
    cx.run_until_parked();
    assert!(
        cx.has_text(NOTES),
        "the place returned to: {:?}",
        cx.texts()
    );
    let stands = view::methods::Navigation::Replace(tail.join("/").into_bytes());
    assert_eq!(steps(&cx).last(), Some(&stands));
    routes.send("home/dev/gone.txt".into());
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(nothing_is_at_this_path)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_places_row_offers_its_folder_and_its_link() {
    let net = seeded();
    let mut cx = linked(&net);
    right_press(&mut cx, "files/place/shared");
    assert_eq!(items(&cx), ["open", "copy-link"]);
    assert_eq!(focused(&cx), Some(MENU));
    cx.simulate_click("files/menu/open");
    cx.run_until_parked();
    assert_eq!(menu(&cx), None);
    assert!(cx.find("files/crumb:/shared").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_keys_open_a_places_row_menu_and_give_the_keys_back() {
    let net = seeded();
    let mut cx = linked(&net);
    cx.simulate_focus("files/place/shared");
    cx.simulate_key_down("files/place/shared", "shift-f10");
    opened_under_the_row(&mut cx);
    assert_eq!(items(&cx), ["open", "copy-link"]);
    cx.simulate_key_down(MENU, "escape");
    assert_eq!(menu(&cx), None);
    assert_eq!(focused(&cx), Some("files/place/shared"));
}

#[test]
fn a_text_files_words_take_the_text_cursor() {
    let net = seeded();
    let mut cx = linked(&net);
    open_home(&mut cx);
    let pointing = Some(view::CursorStyle::PointingHand);
    assert_eq!(cx.style("files/entry/notes.txt").mouse_cursor, pointing);
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    let text = Some(view::CursorStyle::IBeam);
    assert_eq!(
        cx.style("files-text").mouse_cursor,
        text,
        "{:?}",
        cx.texts()
    );
}

// A markdown file draws as its document: its heading, its table (the
// separator gone, the bold cell kept), its nested list, its quote and its tasks,
// each saying whether it is done; a relative link opens the file it names,
// beside its folder.
#[test]
fn a_markdown_file_draws_as_its_document_and_a_relative_link_opens_its_file() {
    let net = with_guide();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    cx.simulate_click("files/entry/docs");
    cx.run_until_parked();
    cx.simulate_click("files/entry/guide.md");
    cx.run_until_parked();
    assert!(cx.find("files-markdown-0-h").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files-markdown-2-table").is_some());
    assert!(!shows(&cx, "|---|"), "{:?}", cx.texts());
    let Some(wire::Node::RichText { text, runs, .. }) = cx.find("files-markdown-2-1-0") else {
        panic!("a body cell is one rich text node");
    };
    assert_eq!(text, "plan");
    let wire::RichTextRuns::Highlights(highlights) = runs else {
        panic!("the cell's marks are highlight ranges");
    };
    assert!(highlights[0].1.font_weight.is_some(), "plan stays bold");
    assert!(
        cx.find("files-markdown-3-under-0-block-li").is_some(),
        "the nested item"
    );
    assert!(cx.find("files-markdown-5-quote").is_some());
    let said = |key: &str| {
        let mark = &cx.node(key).children()[0];
        mark.interactivity()
            .and_then(|mark| mark.aria.label.as_deref().map(str::to_owned))
    };
    assert_eq!(said("files-markdown-6-marker").as_deref(), Some("Done"));
    assert_eq!(said("files-markdown-7-marker").as_deref(), Some("Not done"));
    cx.simulate_rich_click("files-markdown-1", 0);
    cx.run_until_parked();
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
}

#[test]
fn a_markdown_file_drawn_as_its_document_is_edited_as_its_text() {
    for touch in [false, true] {
        let net = with_guide();
        let mut cx = opened_as(&net, on_a_chain(&net), touch);
        (cx.host().stream::<HostRoute>()).send("home/dev/docs/guide.md".into());
        cx.run_until_parked();
        assert!(cx.find("files-markdown-0-h").is_some(), "{:?}", cx.texts());
        if touch {
            cx.simulate_click("files/actions");
            cx.run_until_parked();
        }
        begin(&mut cx, "edit");
        assert_eq!(cx.field_text("files/write/text").as_deref(), Some(GUIDE));
        cx.simulate_input("files/write/text", "# Guide\n\nRead it twice.\n");
        commit_form(&mut cx);
        assert!(cx.find("files-markdown-0-h").is_some(), "{:?}", cx.texts());
        assert!(shows(&cx, "Read it twice."), "{:?}", cx.texts());
    }
}

// A text file that is not markdown keeps its text as written.
#[test]
fn a_text_file_not_named_markdown_is_not_drawn_as_one() {
    let net = seeded();
    let mut cx = desktop(&net);
    commit(
        &net,
        net.me(),
        "Hash notes",
        vec![put(&net, "/home/dev/hash.txt", b"# not a heading")],
    );
    open_home(&mut cx);
    cx.simulate_click("files/entry/hash.txt");
    cx.run_until_parked();
    assert!(cx.has_text("# not a heading"), "{:?}", cx.texts());
    assert!(cx.find("files-markdown").is_none());
}

#[test]
fn a_file_is_read_by_its_blobs_and_never_by_a_files_read() {
    let net = seeded();
    let mut cx = desktop(&net);
    reads_by_blobs(&cx, &net);
    open_notes(&mut cx);
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(cx.find("files-file-refused").is_none());
}

#[test]
fn a_commit_elsewhere_leaves_an_open_folder_as_it_is() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    let node = cx.host().stand::<files::Files>();
    let (asked, renders) = (
        cx.host().requests::<Ask<files::Files>>().len(),
        cx.renders(),
    );
    let write = |path: &str| {
        let change = put(&net, path, b"another");
        commit(&net, net.me(), "Another", vec![change]);
    };
    write("/shared/other.txt");
    write("/home/dev/docs/deep.txt");
    node.moved();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Ask<files::Files>>().len(), asked);
    assert_eq!(
        cx.renders(),
        renders + 1,
        "docs holds one more, and no more"
    );
    write("/home/dev/docs/deep.txt");
    node.moved();
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders + 1, "nothing listed here moved");
    write("/home/dev/newest.txt");
    node.moved();
    cx.run_until_parked();
    assert!(shows(&cx, "newest.txt"), "{:?}", cx.texts());
}

// An .html file opens as its page, and Code shows what it is written as.
#[test]
fn an_html_file_opens_as_its_page_and_code_shows_its_source() {
    let net = seeded();
    let mut cx = linked(&net);
    commit(
        &net,
        net.me(),
        "A board",
        vec![put(&net, "/home/dev/board.html", b"<p>the board</p>")],
    );
    open_home(&mut cx);
    cx.simulate_click("files/entry/board.html");
    cx.run_until_parked();
    let Some(wire::Node::Artifact { link, open, .. }) = cx.find("files-html") else {
        panic!("the page: {:?}", cx.texts());
    };
    assert!(link.ends_with("/files/home/dev/board.html"), "{link}");
    assert!(*open, "drawn at once, not behind a card");
    assert!(!cx.has_text("<p>the board</p>"));
    cx.simulate_click("files-code");
    cx.run_until_parked();
    assert!(cx.find("files-html").is_none());
    assert!(cx.has_text("<p>the board</p>"), "{:?}", cx.texts());
    cx.simulate_click("files-preview");
    cx.run_until_parked();
    assert!(cx.find("files-html").is_some());
}

// A .spec.json file draws as its screen, whose button runs its action, and Code shows its JSON.
#[test]
fn a_spec_file_draws_as_its_screen_and_code_shows_its_json() {
    let net = seeded();
    let mut cx = desktop(&net);
    commit(
        &net,
        net.me(),
        "A greeter",
        vec![put(&net, "/home/dev/greeter.spec.json", GREETER.as_bytes())],
    );
    open_home(&mut cx);
    cx.simulate_click("files/entry/greeter.spec.json");
    cx.run_until_parked();
    assert!(cx.has_text("Greeter"), "{:?}", cx.texts());
    assert!(cx.has_text("Said: nothing"), "{:?}", cx.texts());
    assert!(!shows(&cx, "\"root\""), "{:?}", cx.texts());
    cx.simulate_click("files-screen-/home/dev/greeter.spec.json-go");
    cx.run_until_parked();
    assert!(cx.has_text("Said: hi"), "{:?}", cx.texts());
    cx.simulate_click("files-code");
    cx.run_until_parked();
    assert!(!cx.has_text("Said: hi"), "{:?}", cx.texts());
    assert!(shows(&cx, "\"root\""), "{:?}", cx.texts());
    cx.simulate_click("files-preview");
    cx.run_until_parked();
    assert!(cx.has_text("Said: hi"), "the screen keeps its state");
}

#[test]
fn a_schema_file_draws_its_shapes_and_a_pressed_field_opens_its_type() {
    let net = seeded();
    let mut cx = desktop(&net);
    commit(
        &net,
        net.me(),
        "A record",
        vec![put(&net, "/home/dev/001.schema", MESSAGING_001.as_bytes())],
    );
    open_home(&mut cx);
    cx.simulate_click("files/entry/001.schema");
    cx.run_until_parked();
    assert!(cx.has_text("(Op, Answer)"), "{:?}", cx.texts());
    assert!(shows(&cx, "Schema"), "its kind");
    assert!(!shows(&cx, "\"declaration\""), "{:?}", cx.texts());
    assert!(cx.find("files-schema-Op/Post").is_some());
    assert!(cx.find("files-schema-Op/Post/2-opened").is_none());
    cx.simulate_click("files-schema-Op/Post/2");
    cx.run_until_parked();
    assert!(cx.find("files-schema-Op/Post/2-opened").is_some());
    assert!(cx.find("files-schema-Op/Post/2/There").is_some());
    cx.simulate_click("files-code");
    cx.run_until_parked();
    assert!(shows(&cx, "\"declaration\""), "{:?}", cx.texts());
    assert!(cx.find("files-schema").is_none());
    cx.simulate_click("files-preview");
    cx.run_until_parked();
    assert!(
        cx.find("files-schema-Op/Post/2-opened").is_some(),
        "the opened field stays open"
    );
}

// A JSON file not named as a spec keeps its text as written.
#[test]
fn a_json_file_not_named_as_a_spec_is_text() {
    let net = seeded();
    let mut cx = desktop(&net);
    commit(
        &net,
        net.me(),
        "Plain JSON",
        vec![put(&net, "/home/dev/greeter.json", GREETER.as_bytes())],
    );
    open_home(&mut cx);
    cx.simulate_click("files/entry/greeter.json");
    cx.run_until_parked();
    assert!(shows(&cx, "\"root\""), "{:?}", cx.texts());
    assert!(!cx.has_text("Said: nothing"));
    assert!(cx.find("files-preview").is_none());
}

// A file that is not a page keeps no Preview or Code.
#[test]
fn a_text_file_offers_no_preview() {
    let net = seeded();
    let mut cx = linked(&net);
    open_notes(&mut cx);
    assert!(cx.find("files-preview").is_none());
    assert!(cx.find("files-html").is_none());
}

fn video_page() -> TestAppContext {
    let net = seeded();
    commit(
        &net,
        net.me(),
        "A clip",
        vec![put(&net, "/shared/IMG_1369.MOV", &NOT_TEXT)],
    );
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/IMG_1369.MOV");
    cx.run_until_parked();
    cx
}

fn told(status: view::MediaStatus) -> view::MediaState {
    view::MediaState {
        status,
        ..Default::default()
    }
}

#[test]
fn a_video_shows_its_first_picture_and_a_press_plays_and_pauses_it_until_it_ends() {
    const POSTER: &str = "files-video-poster";
    const VIDEO: &str = "files-video";
    const SCREEN: &str = "files-video-screen";
    let mut cx = video_page();
    assert!(shows(&cx, "Video · 4 bytes"), "{:?}", cx.texts());
    let Some(wire::Node::Video { file, paused, .. }) = cx.find(POSTER) else {
        panic!(
            "before a press it shows its first picture: {:?}",
            cx.texts()
        );
    };
    assert!(*paused, "its first picture holds still");
    assert_eq!(file.name, "IMG_1369.MOV");
    assert_eq!(file.blobs.len(), 1, "its one chunk, streamed by the host");
    assert!(cx.find(VIDEO).is_none());
    cx.simulate_click(SCREEN);
    cx.run_until_parked();
    assert!(
        matches!(
            cx.find(VIDEO),
            Some(wire::Node::Video { paused: false, .. })
        ),
        "pressed, it plays as a piece of its own"
    );
    assert!(cx.find(POSTER).is_none());
    cx.simulate_click(SCREEN);
    cx.run_until_parked();
    assert!(
        matches!(cx.find(VIDEO), Some(wire::Node::Video { paused: true, .. })),
        "a press again pauses it"
    );
    cx.simulate_media_state(VIDEO, told(view::MediaStatus::Gone));
    cx.run_until_parked();
    assert!(
        cx.find(POSTER).is_some() && cx.find(VIDEO).is_none(),
        "played to its end by an app that tells no length, it shows its first picture again"
    );
}

#[test]
fn a_video_says_how_far_it_is_and_at_its_end_stands_there_to_be_taken_back() {
    let at = |status, at_ms| view::MediaState {
        at_ms,
        length_ms: 8_000,
        ..told(status)
    };
    let mut cx = video_page();
    cx.simulate_click("files-video-screen");
    cx.run_until_parked();
    assert!(cx.find("files-video-line/line").is_none());
    cx.simulate_media_state("files-video", at(view::MediaStatus::Live, 3_000));
    assert!(
        cx.has_text("0:03") && cx.has_text("0:08"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_media_state("files-video", at(view::MediaStatus::Gone, 8_000));
    cx.simulate_focus("files-video-line/line");
    cx.simulate_key_down("files-video-line/line", "home");
    let Some(wire::Node::Video {
        paused, commands, ..
    }) = cx.find("files-video")
    else {
        panic!("it stands at its end: {:?}", cx.texts());
    };
    let start = wire::PlayCommand::GoTo { at_ms: 0 };
    assert_eq!((*paused, commands.as_slice()), (false, [start].as_slice()));
}

#[test]
fn a_picture_that_moves_says_how_far_it_is_and_one_that_stands_says_nothing() {
    let (mut cx, _, _) = picture_page(PNG.len() + 8);
    assert!(cx.find("files-picture-line/line").is_none());
    let state = view::MediaState {
        playback: view::Playback::Playing,
        at_ms: 1_000,
        length_ms: 3_000,
        ..told(view::MediaStatus::Live)
    };
    cx.simulate_media_state("files-picture", state);
    assert!(cx.find("files-picture-line/line").is_some());
    cx.simulate_click("Pause");
    let Some(wire::Node::Image { plays, .. }) = cx.find("files-picture") else {
        panic!("no picture: {:?}", cx.texts());
    };
    let asked = &plays.as_ref().unwrap().commands;
    assert_eq!(asked.as_slice(), [wire::PlayCommand::Hold]);
}

#[test]
fn a_video_the_host_cannot_play_says_so_in_place_of_its_screen() {
    let mut cx = video_page();
    cx.simulate_media_state("files-video-poster", told(view::MediaStatus::Unsupported));
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(this_device_doesnt_play_videos)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files-video-poster").is_none());
    assert!(cx.find("files-video-screen").is_none());
}

#[test]
fn a_video_that_failed_plays_again_on_a_press() {
    let mut cx = video_page();
    cx.simulate_click("files-video-screen");
    cx.run_until_parked();
    cx.simulate_media_state("files-video", told(view::MediaStatus::Busy));
    cx.run_until_parked();
    assert!(cx.has_text(say!(video_didnt_play)), "{:?}", cx.texts());
    assert!(cx.find("files-video").is_none());
    cx.simulate_click("files-video-again");
    cx.run_until_parked();
    assert!(!cx.has_text(say!(video_didnt_play)), "{:?}", cx.texts());
    assert!(
        matches!(
            cx.find("files-video"),
            Some(wire::Node::Video { paused: false, .. })
        ),
        "the press plays it again"
    );
}

fn open_dot(cx: &mut TestAppContext) {
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    cx.simulate_click("files/entry/dot.png");
    cx.run_until_parked();
}

#[test]
fn save_hands_the_host_the_files_name_and_chunks_and_says_it_saved() {
    let net = seeded();
    let mut cx = desktop(&net);
    let saved = Rc::new(RefCell::new(Vec::new()));
    let held = saved.clone();
    cx.host().handle::<methods::FileSave>(move |file| {
        held.borrow_mut().push(file);
        Ok(true)
    });
    open_dot(&mut cx);
    assert!(
        cx.has_text("Download"),
        "Save is what a form that writes the file says"
    );
    cx.simulate_click("files/save");
    cx.run_until_parked();
    let saved = saved.borrow();
    let [file] = &saved[..] else {
        panic!("one save asked: {saved:?}");
    };
    assert_eq!(file.name, "dot.png");
    assert_eq!(
        file.blobs.len(),
        1,
        "the picture's one chunk, read by the host"
    );
    let said = words::note(&Note::Saved("dot.png".into()));
    assert!(shows(&cx, &said), "{:?}", cx.texts());
}

#[test]
fn a_save_is_seen_to_go_until_the_host_answers() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.host().never::<methods::FileSave>();
    open_dot(&mut cx);
    cx.simulate_click("files/save");
    cx.run_until_parked();
    assert!(cx.interactivity("files/save").aria.busy);
    cx.host().handle::<methods::FileSave>(|_| Ok(true));
    cx.host().answer_held::<methods::FileSave>();
    cx.run_until_parked();
    assert!(!cx.interactivity("files/save").aria.busy);
    assert_eq!(cx.answers(), [(1, "Downloaded dot.png")]);
}

#[test]
fn a_save_the_host_declines_notes_nothing() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.host().handle::<methods::FileSave>(|_| Ok(false));
    open_dot(&mut cx);
    cx.simulate_click("files/save");
    cx.run_until_parked();
    let said = words::note(&Note::Saved("dot.png".into()));
    assert!(!shows(&cx, &said), "{:?}", cx.texts());
}

#[test]
fn a_refused_save_says_why() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.host()
        .refuse::<methods::FileSave>("host_fault", "the disk is full");
    open_dot(&mut cx);
    cx.simulate_click("files/save");
    cx.run_until_parked();
    assert!(shows(&cx, "the disk is full"), "{:?}", cx.texts());
}

#[test]
fn a_folder_offers_no_save_and_its_files_do() {
    let net = seeded();
    let mut cx = desktop(&net);
    open_home(&mut cx);
    assert!(cx.find("files/save").is_none());
    cx.simulate_click("files/entry/notes.txt");
    cx.run_until_parked();
    assert!(cx.find("files/save").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_file_the_reader_cannot_write_still_offers_save() {
    let net = seeded();
    let mut cx = desktop(&net);
    cx.simulate_click("files/place/everything");
    cx.run_until_parked();
    cx.simulate_click("files/entry/home");
    cx.run_until_parked();
    cx.simulate_click("files/entry/ada");
    cx.run_until_parked();
    cx.simulate_click("files/entry/diary.txt");
    cx.run_until_parked();
    assert!(cx.find("files/begin/edit").is_none(), "ada's alone");
    assert!(cx.find("files/save").is_some(), "{:?}", cx.texts());
}

// A screen's op waits for approval and is then sent as the reader: one to a program the network
// does not run says so and is offered again.
#[test]
fn a_screens_op_is_sent_as_the_reader_once_approved() {
    let net = seeded();
    let mut cx = desktop(&net);
    commit(
        &net,
        net.me(),
        "A pinger",
        vec![put(&net, "/home/dev/pinger.spec.json", PINGER.as_bytes())],
    );
    open_home(&mut cx);
    cx.simulate_click("files/entry/pinger.spec.json");
    cx.run_until_parked();
    cx.simulate_click("files-screen-/home/dev/pinger.spec.json-send");
    cx.run_until_parked();
    assert!(cx.has_text("Send an op to nothing?"), "{:?}", cx.texts());
    cx.simulate_click("files-screen-/home/dev/pinger.spec.json-approval-approve");
    cx.run_until_parked();
    assert!(
        cx.has_text("This workspace runs no program called nothing."),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.has_text("This view sends no ops."));
    cx.simulate_click("files-screen-/home/dev/pinger.spec.json-send");
    cx.run_until_parked();
    let is_offered_again = cx.has_text("Send an op to nothing?");
    assert!(is_offered_again, "{:?}", cx.texts());
    assert!(!cx.has_text("Reject"), "a file asks nobody");
}

#[test]
fn a_markdown_files_fences_draw_as_their_pictures() {
    let net = with_pictures();
    let mut cx = desktop(&net);
    cx.host().measure_text();
    open_home(&mut cx);
    cx.simulate_click("files/entry/plan.md");
    cx.run_until_parked();
    shows_the_plans_pictures(&mut cx);
}

#[test]
fn a_pane_is_titled_by_the_name_the_sidebar_gives_what_it_shows() {
    let net = seeded();
    let mut cx = desktop(&net);
    let last = |cx: &TestAppContext| cx.host().requests::<HostTitle>().pop();
    let routes = cx.host().stream::<HostRoute>();
    for (path, title) in [
        ("home/dev", say!(home)),
        ("home/dev/docs", "docs"),
        ("home/dev/docs/plan.md", "plan.md"),
        ("shared", words::place(Place::Shared).0),
        ("home/dev", say!(home)),
    ] {
        routes.send(path.to_owned());
        cx.run_until_parked();
        assert_eq!(last(&cx).as_deref(), Some(title), "{path}");
    }
}

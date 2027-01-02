//! The phone's screens over the seeded network: each screen's states, the
//! sheets and Back, a write committed from a sheet, and the sweep at the
//! three phone widths.
use std::cell::RefCell;
use std::rc::Rc;

use files::DiffKind;
use view::methods::{ClipboardWrite, FilePreview, Submit, refusal::NEEDS_GESTURE};
use view::testing::sweep;

use super::desktop::{answers_held_reads, holds_reads, page};
use super::*;
use crate::words;
use view::file_preview::Preview;

fn tap(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

#[test]
fn the_root_lists_the_places_and_the_newest_snapshot() {
    let net = seeded();
    let cx = phone(&net);
    assert!(cx.has_text(say!(files)), "{:?}", cx.texts());
    assert!(cx.has_text("/home/dev"));
    assert!(cx.has_text(say!(anyone_with_account_can_edit)));
    assert!(
        cx.has_text("Say more"),
        "the history row names the newest snapshot"
    );
    assert!(
        cx.back_handler().is_none(),
        "at the root Back leaves the program"
    );
}

#[test]
fn a_folder_screen_lists_its_entries_and_back_returns_to_the_places() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    tap(&mut cx, "files-path");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["/home/dev"]);
    assert!(cx.back_handler().is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.has_text("Places"));
    assert!(!cx.has_text("notes.txt"));
}

#[test]
fn back_before_the_folder_is_read_leaves_the_page_as_it_is() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    let stood = cx.texts().join("|");
    holds_reads(&cx);
    tap(&mut cx, "files/entry/docs");
    assert_eq!(cx.texts().join("|"), stood);
    assert!(
        cx.find("files-coming").is_some(),
        "a read that lasts is said"
    );
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("files-coming").is_none());
    answers_held_reads(&mut cx, &net);
    assert_eq!(cx.texts().join("|"), stood, "the folder let go never shows");
    assert_eq!(page(&cx).as_deref(), Some("home/dev"));
}

#[test]
fn another_row_pressed_before_the_first_is_read_opens_from_the_page_on_the_screen() {
    let net = seeded();
    let more = Change::Mkdir {
        path: "/home/dev/more".into(),
    };
    commit(&net, net.me(), "Make room", vec![more]);
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    holds_reads(&cx);
    tap(&mut cx, "files/entry/docs");
    tap(&mut cx, "files/entry/more");
    answers_held_reads(&mut cx, &net);
    assert_eq!(page(&cx).as_deref(), Some("home/dev/more"));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(page(&cx).as_deref(), Some("home/dev"));
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn a_file_screen_shows_what_it_is_and_its_text() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/notes.txt");
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(cx.has_text(words::kind(&file(), Preview::Text)));
    assert!(cx.has_text(&view::design::byte_size(NOTES.len() as u64)));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    tap(&mut cx, "files-path");
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["/home/dev/notes.txt"]);
}

#[test]
fn a_spec_file_screen_draws_the_screen_it_describes() {
    let net = seeded();
    commit(
        &net,
        net.me(),
        "A greeter",
        vec![put(&net, "/home/dev/greeter.spec.json", GREETER.as_bytes())],
    );
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/greeter.spec.json");
    assert!(cx.has_text("Said: nothing"), "{:?}", cx.texts());
    assert!(cx.has_text(words::kind(&file(), Preview::Spec)));
    tap(&mut cx, "files-screen-/home/dev/greeter.spec.json-go");
    assert!(cx.has_text("Said: hi"), "{:?}", cx.texts());
}

#[test]
fn a_schema_file_screen_draws_its_shapes() {
    let net = seeded();
    commit(
        &net,
        net.me(),
        "A record",
        vec![put(&net, "/home/dev/001.schema", MESSAGING_001.as_bytes())],
    );
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/001.schema");
    assert!(cx.has_text("(Op, Answer)"), "{:?}", cx.texts());
    assert!(cx.has_text(words::kind(&file(), Preview::Schema)));
    tap(&mut cx, "files-schema-Op/Post/2");
    assert!(cx.find("files-schema-Op/Post/2-opened").is_some());
}

#[test]
fn an_image_screen_shows_its_picture() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/entry/dot.png");
    assert!(
        cx.has_text(words::kind(&file(), Preview::Picture)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files-picture").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_link_to_a_file_that_is_gone_leads_on_to_the_folder_it_was_in() {
    let net = seeded();
    let mut cx = phone(&net);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("home/dev/docs/lost/gone.txt".into());
    cx.run_until_parked();
    assert!(cx.has_text("gone.txt"), "{:?}", cx.texts());
    assert!(cx.has_text(say!(nothing_is_at_this_path)));
    tap(&mut cx, "files-gone-folder");
    assert!(cx.has_text("lost"), "{:?}", cx.texts());
    assert!(
        cx.has_text(say!(nothing_is_at_this_path)),
        "the folder is gone as well"
    );
    tap(&mut cx, "files-gone-folder");
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
}

#[test]
fn a_file_the_phone_cannot_show_is_downloaded_from_under_the_words_that_say_so() {
    let net = seeded();
    let mut cx = phone(&net);
    cx.host().never::<view::methods::FileSave>();
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/entry/blob.bin");
    assert!(cx.has_text(words::not_shown(true)), "{:?}", cx.texts());
    tap(&mut cx, "files-not-shown-save");
    assert_eq!(cx.host().requests::<view::methods::FileSave>().len(), 1);
}

#[test]
fn an_empty_folder_says_what_would_fill_it() {
    let net = seeded();
    net.at(T0 + 240_000);
    commit(
        &net,
        net.me(),
        "Make room",
        vec![Change::Mkdir {
            path: "/home/dev/empty".into(),
        }],
    );
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/empty");
    assert!(cx.has_text(say!(nothing_here_yet)), "{:?}", cx.texts());
    assert!(cx.has_text(say!(make_folder_or_text_file)));
}

#[test]
fn the_actions_sheet_offers_the_folders_writes_and_back_closes_it() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/actions");
    assert!(cx.has_text("New folder"), "{:?}", cx.texts());
    assert!(cx.has_text("New text file"));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("files/actions-sheet").is_none());
    assert!(
        cx.has_text("notes.txt"),
        "Back closed the sheet, not the folder"
    );
}

#[test]
fn the_actions_control_is_not_drawn_as_the_phones_ellipsis() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    let row = format!("{:?}", cx.node("files-folder-title"));
    assert!(!row.contains("icons/ellipsis.svg"), "{row}");
    let actions = format!("{:?}", cx.node("files/actions"));
    assert!(actions.contains("icons/ellipsis-vertical.svg"), "{actions}");
    let name = &cx.interactivity("files/actions").aria.label;
    assert_eq!(name.as_deref(), Some(say!(actions)));
}

#[test]
fn a_folder_the_reader_cannot_write_has_no_actions() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/everything");
    assert!(cx.has_text("shared"), "{:?}", cx.texts());
    assert!(
        cx.find("files/actions").is_some(),
        "no list covers the root"
    );
    tap(&mut cx, "files/entry/home");
    assert!(cx.has_text("ada"), "{:?}", cx.texts());
    assert!(
        cx.find("files/actions").is_none(),
        "what is made in /home is a home, the network's"
    );
    tap(&mut cx, "files/entry/ada");
    assert!(cx.has_text("diary.txt"), "{:?}", cx.texts());
    assert!(cx.find("files/actions").is_none(), "ada listed her home");
}

#[test]
fn a_picked_file_is_uploaded_from_its_sheet() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/shared");
    net.device(&[("photo.png", &PNG)]);
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/upload");
    assert!(cx.has_text("photo.png"), "{:?}", cx.texts());
    tap(&mut cx, "files/write/submit");
    assert!(cx.has_text("Done: Upload photo.png"), "{:?}", cx.texts());
    tap(&mut cx, "files/entry/photo.png");
    assert!(cx.find("files-picture").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_new_text_file_is_committed_from_its_sheet() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "hello.md");
    cx.simulate_input("files/write/text", "hi from a phone");
    tap(&mut cx, "files/write/submit");
    assert!(cx.has_text("hello.md"), "{:?}", cx.texts());
    assert!(cx.has_text("Done: Write hello.md"));
    assert!(cx.find("files/write").is_none());
}

#[test]
fn a_new_text_file_from_its_sheet_carries_the_list_picked() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "open.md");
    tap(&mut cx, "files/write/list/anyone");
    tap(&mut cx, "files/write/submit");
    assert!(cx.find("files/write").is_none());
    let (list, _) = list_at(&net, "/shared/open.md");
    assert_eq!(list, Some(files::Ownership::Anyone));
    assert_eq!(
        guard_at(&net, "/shared/open.md"),
        (
            Some("/shared/open.md".into()),
            Some(ownership::Writers::Anyone)
        )
    );
}

#[test]
fn a_file_removed_from_its_sheet_returns_to_its_folder() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/notes.txt");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/remove");
    tap(&mut cx, "files/write/submit");
    assert!(cx.has_text("docs"), "{:?}", cx.texts());
    assert!(!cx.has_text("notes.txt"));
}

#[test]
fn an_edit_from_its_sheet_shows_the_new_text() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/notes.txt");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/edit");
    cx.simulate_input("files/write/text", "written on a phone");
    tap(&mut cx, "files/write/submit");
    assert!(cx.has_text("written on a phone"), "{:?}", cx.texts());
    assert!(cx.find("files/write").is_none());
}

#[test]
fn cancel_closes_a_form_with_nothing_committed() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/new-folder");
    cx.simulate_input("files/write/name", "never");
    tap(&mut cx, "files/write/cancel");
    assert!(cx.find("files/write").is_none());
    assert!(!cx.has_text("never"), "{:?}", cx.texts());
}

#[test]
fn the_history_opens_a_snapshot_with_what_it_changed() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/history");
    assert!(cx.has_text("Share the readme"), "{:?}", cx.texts());
    tap(&mut cx, "files/snapshot/3");
    assert!(cx.has_text("Say more"));
    assert!(cx.has_text("/home/dev/notes.txt"), "{:?}", cx.texts());
    assert!(cx.has_text(words::diff_kind(DiffKind::Modified)));
}

#[test]
fn a_file_a_snapshot_changed_opens() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/history");
    tap(&mut cx, "files/snapshot/2");
    assert!(!cx.has_text("Number in Explorer"));
    tap(&mut cx, "files/change:/shared/readme.txt");
    assert!(cx.has_text("read me"), "{:?}", cx.texts());
}

#[test]
fn a_deletes_button_says_delete_and_then_that_it_goes() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/notes.txt");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/remove");
    let says = |cx: &TestAppContext| {
        let submit = cx.interactivity("files/write/submit");
        (submit.aria.label.clone(), submit.aria.busy)
    };
    assert_eq!(says(&cx), (Some(say!(delete).into()), false));
    cx.host().never::<Submit<files::Files>>();
    tap(&mut cx, "files/write/submit");
    assert_eq!(says(&cx), (Some(say!(deleting).into()), true));
}

#[test]
fn a_video_shows_its_first_picture() {
    let net = seeded();
    let clip = vec![put(&net, "/shared/clip.mov", &NOT_TEXT)];
    commit(&net, net.me(), "A clip", clip);
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/entry/clip.mov");
    assert!(cx.find("files-video-poster").is_some(), "{:?}", cx.texts());
}

fn a_clips_page(net: &Network) -> TestAppContext {
    let clip = vec![put(net, "/shared/clip.mov", &NOT_TEXT)];
    commit(net, net.me(), "A clip", clip);
    let mut cx = phone(net);
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/entry/clip.mov");
    cx
}

fn failed(cx: &mut TestAppContext, why: &str) {
    let state = view::MediaState {
        status: view::MediaStatus::Failed,
        detail: why.into(),
        ..Default::default()
    };
    cx.simulate_media_state("files-video", state);
    cx.run_until_parked();
}

#[test]
fn a_video_the_page_cannot_play_opens_in_the_phones_viewer_on_that_press() {
    let net = seeded();
    let mut cx = a_clips_page(&net);
    cx.host().handle::<FilePreview>(|_| Ok(true));
    tap(&mut cx, "files-video-screen");
    failed(&mut cx, "The system can't play this video");
    let asked = cx.host().requests::<FilePreview>();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].files[0].name, "clip.mov");
    assert!(!cx.has_text("The system can't play this video"));
    let still = view::MediaState {
        status: view::MediaStatus::Unsupported,
        ..Default::default()
    };
    cx.simulate_media_state("files-video-poster", still);
    cx.run_until_parked();
    assert!(!cx.has_text(say!(this_device_doesnt_play_videos)));
    tap(&mut cx, "files-video-screen");
    assert_eq!(cx.host().requests::<FilePreview>().len(), 2);
    assert!(cx.find("files-video").is_none(), "no second try in place");
}

#[test]
fn a_video_that_stops_on_a_phone_says_why_and_the_next_press_opens_the_viewer() {
    let net = seeded();
    let mut cx = a_clips_page(&net);
    cx.host().handle::<FilePreview>(|_| Ok(true));
    tap(&mut cx, "files-video-screen");
    let live = view::MediaState {
        status: view::MediaStatus::Live,
        ..Default::default()
    };
    cx.simulate_media_state("files-video", live);
    failed(&mut cx, "This file is incomplete");
    assert!(cx.has_text("This file is incomplete"), "{:?}", cx.texts());
    assert!(cx.host().requests::<FilePreview>().is_empty());
    tap(&mut cx, "files-video-again");
    assert_eq!(cx.host().requests::<FilePreview>().len(), 1);
}

#[test]
fn a_viewer_that_wants_a_fresh_press_says_so_and_takes_the_next_one() {
    let net = seeded();
    let mut cx = a_clips_page(&net);
    cx.host()
        .refuse::<FilePreview>(NEEDS_GESTURE, "needs a press");
    tap(&mut cx, "files-video-screen");
    failed(&mut cx, "The system can't play this video");
    assert!(cx.has_text(say!(open_to_try_again)), "{:?}", cx.texts());
    cx.host().handle::<FilePreview>(|_| Ok(true));
    tap(&mut cx, "files-video-again");
    assert_eq!(cx.host().requests::<FilePreview>().len(), 2);
    assert!(!cx.has_text(say!(open_to_try_again)), "{:?}", cx.texts());
}

#[test]
fn a_reader_signed_out_has_no_home_to_open() {
    let net = seeded();
    let signed_out = Session {
        account: None,
        ..net.session()
    };
    let cx = opened_as(&net, signed_out, true);
    assert!(cx.has_text(say!(each_account_has_one)), "{:?}", cx.texts());
}

#[test]
fn every_screen_and_sheet_fits_a_phone() {
    let net = seeded();
    let mut cx = phone(&net);
    sweep(&mut cx, |cx| {
        tap(cx, "files/place/home");
        tap(cx, "files/actions");
        tap(cx, "files/begin/new-folder");
        cx.simulate_input("files/write/name", "a/b");
        tap(cx, "files/write/submit");
        cx.simulate_back();
        cx.run_until_parked();
        tap(cx, "files/entry/notes.txt");
        tap(cx, "files/actions");
        tap(cx, "files/begin/edit");
        cx.simulate_back();
        cx.run_until_parked();
        cx.simulate_back();
        cx.run_until_parked();
        cx.simulate_back();
        cx.run_until_parked();
        tap(cx, "files/place/shared");
        tap(cx, "files/entry/dot.png");
        cx.simulate_back();
        cx.run_until_parked();
        cx.simulate_back();
        cx.run_until_parked();
        tap(cx, "files/place/history");
        tap(cx, "files/snapshot/2");
        cx.simulate_back();
        cx.run_until_parked();
        cx.simulate_back();
        cx.run_until_parked();
    });
}

#[test]
fn a_markdown_file_screen_draws_its_document() {
    let net = with_guide();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/docs");
    tap(&mut cx, "files/entry/guide.md");
    assert!(cx.find("files-markdown-0-h").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files-markdown-2-table").is_some());
    assert!(cx.find("files-markdown-5-quote").is_some());
    assert!(!cx.texts().iter().any(|text| text.contains("|---|")));
}

#[test]
fn a_files_actions_sheet_saves_it_and_closes() {
    let net = seeded();
    let mut cx = phone(&net);
    let saved = Rc::new(RefCell::new(Vec::new()));
    let held = saved.clone();
    cx.host().handle::<view::methods::FileSave>(move |file| {
        held.borrow_mut().push(file.name);
        Ok(true)
    });
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/entry/dot.png");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/save");
    assert_eq!(*saved.borrow(), ["dot.png"]);
    assert!(cx.find("files/actions-sheet").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_refused_download_says_why_over_the_page_and_over_the_places() {
    let net = seeded();
    let mut cx = phone(&net);
    cx.host()
        .refuse::<view::methods::FileSave>("host_fault", "no room on this phone");
    tap(&mut cx, "files/place/shared");
    tap(&mut cx, "files/entry/dot.png");
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/save");
    assert!(cx.lies_over_content("files-note"), "{:?}", cx.texts());
    tap(&mut cx, "files-note-dismiss");
    assert!(cx.find("files-note").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_markdown_files_fences_draw_as_their_pictures() {
    let net = with_pictures();
    let mut cx = phone(&net);
    cx.host().measure_text();
    tap(&mut cx, "files/place/home");
    tap(&mut cx, "files/entry/plan.md");
    shows_the_plans_pictures(&mut cx);
}

#[test]
fn at_the_largest_letters_a_picked_file_has_its_whole_name_and_its_size_a_line_to_go_to() {
    let net = seeded();
    let mut cx = phone(&net);
    tap(&mut cx, "files/place/shared");
    net.device(&[("photo.png", &PNG)]);
    tap(&mut cx, "files/actions");
    tap(&mut cx, "files/begin/upload");
    let is_cut = |cx: &TestAppContext| cx.cut().contains(&"photo.png".to_owned());
    assert!(is_cut(&cx), "{:?}", cx.cut());
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    assert_eq!(cx.cut(), Vec::<String>::new());
    let row = cx.style("files/upload/0");
    assert_eq!(row.flex_wrap, Some(view::wire::gpui::FlexWrap::Wrap));
}

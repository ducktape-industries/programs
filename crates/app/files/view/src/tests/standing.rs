//! What another put, moved or deleted while a form was open: nobody's file is written over, no
//! folder comes back, and the form says what is in its way and goes on from there.
use view::methods::Submit;

use super::desktop::held;
use super::*;
use crate::words;

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn begun(net: &Network, page: &[&str], write: &str) -> TestAppContext {
    let mut cx = desktop(net);
    press(&mut cx, "files/place/home");
    for entry in page {
        press(&mut cx, &format!("files/entry/{entry}"));
    }
    press(&mut cx, &format!("files/begin/{write}"));
    cx
}

fn named(cx: &mut TestAppContext, name: &str) {
    cx.simulate_input("files/write/name", name);
}

fn submit(cx: &mut TestAppContext) {
    press(cx, "files/write/submit");
}

fn theirs(net: &Network, change: Change) -> Option<files::BlobId> {
    let ada = net.person("ada");
    Some(commit(net, ada, "Hers", vec![change]))
}

fn node_at(net: &Network, path: &str) -> Option<files::NodeRow> {
    let paths = vec![path.to_owned()];
    match net.query(files::PROGRAM, &files::Query::Entries { paths }) {
        Ok(files::Reply::Entries(entries)) => Some(entries.into_iter().next()??.node),
        other => panic!("files answers what stands: {other:?}"),
    }
}

fn mkdir(path: &str) -> Change {
    Change::Mkdir { path: path.into() }
}

fn removed(path: &str) -> Change {
    Change::Remove { path: path.into() }
}

fn moved(from: &str, to: &str) -> Change {
    Change::Move {
        from: from.into(),
        to: to.into(),
    }
}

pub(crate) fn network_answers(net: &Network, cx: &mut TestAppContext) {
    let (kind, target) = ("op.submit", Some(files::PROGRAM));
    let answers = net.clone();
    cx.host()
        .answer_with(kind, target, move |op| answers.answer(kind, target, op));
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
}

const NOTES_AT: &str = "/home/dev/notes.txt";

#[test]
fn a_name_taken_meanwhile_is_said_on_its_field_and_another_goes_through() {
    let net = seeded();
    let mut cx = begun(&net, &[], "new-folder");
    named(&mut cx, "plan");
    let hers = theirs(&net, mkdir("/home/dev/plan"));
    submit(&mut cx);
    assert!(cx.find("files/write/problem").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("A folder of this name is here"));
    assert!(cx.find("files/write/refused").is_none());
    assert_eq!(head(&net), hers);
    named(&mut cx, "plans");
    submit(&mut cx);
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert!(node_at(&net, "/home/dev/plans").is_some());
}

#[test]
fn a_name_taken_as_the_form_was_sent_is_said_the_same() {
    let net = seeded();
    let mut cx = begun(&net, &[], "new-folder");
    named(&mut cx, "plan");
    cx.host().never::<Submit<files::Files>>();
    submit(&mut cx);
    theirs(&net, mkdir("/home/dev/plan"));
    network_answers(&net, &mut cx);
    assert!(cx.find("files/write/problem").is_some(), "{:?}", cx.texts());
    assert!(cx.find("files/write/refused").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_new_file_never_goes_over_one_that_is_there() {
    let net = seeded();
    let stood = held(&net, NOTES_AT);
    let mut cx = begun(&net, &[], "new-file");
    named(&mut cx, "notes.txt");
    cx.simulate_input("files/write/text", "mine");
    submit(&mut cx);
    assert!(
        cx.has_text("A file of this name is here"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(held(&net, NOTES_AT), stood);
    named(&mut cx, "more notes.txt");
    submit(&mut cx);
    assert_eq!(held(&net, "/home/dev/more notes.txt"), b"mine");
}

#[test]
fn a_folder_gone_meanwhile_is_said_and_never_made_again() {
    for write in ["new-file", "new-folder"] {
        let net = seeded();
        let mut cx = begun(&net, &["docs"], write);
        named(&mut cx, "today");
        let hers = theirs(&net, removed("/home/dev/docs"));
        for _ in 0..2 {
            submit(&mut cx);
            let said = words::not_there("/home/dev/docs");
            assert!(shows(&cx, &said), "{write}: {:?}", cx.texts());
            assert_eq!(head(&net), hers, "{write}");
        }
    }
}

#[test]
fn a_folder_whose_name_a_file_took_is_said_gone() {
    let net = seeded();
    let mut cx = begun(&net, &["docs"], "new-file");
    named(&mut cx, "today");
    theirs(&net, removed("/home/dev/docs"));
    let hers = theirs(&net, put(&net, "/home/dev/docs", b"hers"));
    submit(&mut cx);
    let said = words::not_there("/home/dev/docs");
    assert!(shows(&cx, &said), "{:?}", cx.texts());
    assert_eq!(head(&net), hers);
}

#[test]
fn what_changed_under_a_removal_is_said_and_the_next_press_removes_it() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "remove");
    let hers = theirs(&net, put(&net, NOTES_AT, b"hers"));
    submit(&mut cx);
    let said = "ada changed notes.txt after you opened this, so it was not deleted.";
    assert!(shows(&cx, said), "{:?}", cx.texts());
    assert_eq!(head(&net), hers);
    submit(&mut cx);
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert_eq!(node_at(&net, NOTES_AT), None);
}

#[test]
fn removed_by_both_is_shown_as_done() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "remove");
    let hers = theirs(&net, removed(NOTES_AT));
    submit(&mut cx);
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert!(shows(&cx, "notes.txt was deleted already"));
    assert_eq!(head(&net), hers);
}

#[test]
fn an_upload_says_what_it_would_now_replace_and_the_next_press_sends_it() {
    let net = seeded();
    net.device(&[("new.txt", b"mine"), ("notes.txt", b"mine too")]);
    let mut cx = begun(&net, &[], "upload");
    let replacing = |cx: &TestAppContext| {
        let texts = cx.texts();
        let replaces = |text: &&String| text.contains(say!(replaces_file_there));
        texts.iter().filter(replaces).count()
    };
    assert_eq!(replacing(&cx), 1);
    let hers = theirs(&net, put(&net, "/home/dev/new.txt", b"hers"));
    submit(&mut cx);
    assert!(
        shows(&cx, say!(this_folder_changed_after_you)),
        "{:?}",
        cx.texts()
    );
    assert_eq!(replacing(&cx), 2);
    assert_eq!(head(&net), hers);
    submit(&mut cx);
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert_eq!(held(&net, "/home/dev/new.txt"), b"mine");
    assert_eq!(held(&net, NOTES_AT), b"mine too");
}

#[test]
fn a_picked_file_whose_name_a_folder_took_stays_out_and_the_rest_go_as_they_are() {
    let net = seeded();
    net.device(&[("a.txt", b"first"), ("b.txt", b"second")]);
    let mut cx = begun(&net, &[], "upload");
    theirs(&net, mkdir("/home/dev/a.txt"));
    submit(&mut cx);
    assert!(
        shows(&cx, "A folder of this name is here"),
        "{:?}",
        cx.texts()
    );
    submit(&mut cx);
    assert_eq!(held(&net, "/home/dev/b.txt"), b"second");
    let there = node_at(&net, "/home/dev/a.txt");
    assert!(
        matches!(there, Some(files::NodeRow::Dir { .. })),
        "{there:?}"
    );
}

#[test]
fn a_link_taking_a_picked_name_stays_a_link_on_the_next_press() {
    let net = seeded();
    net.device(&[("a.txt", b"first"), ("b.txt", b"second")]);
    let mut cx = begun(&net, &[], "upload");
    let path = "/home/dev/a.txt";
    theirs(&net, links::link(path, NOTES_AT));
    submit(&mut cx);
    assert!(
        shows(&cx, say!(link_of_this_name_is_here)),
        "{:?}",
        cx.texts()
    );
    submit(&mut cx);
    assert_eq!(held(&net, "/home/dev/b.txt"), b"second");
    assert_eq!(held(&net, path), NOTES.as_bytes());
}

#[test]
fn an_upload_never_makes_its_folder_again() {
    let net = seeded();
    net.device(&[("new.txt", b"mine")]);
    let mut cx = begun(&net, &["docs"], "upload");
    let hers = theirs(&net, removed("/home/dev/docs"));
    for _ in 0..2 {
        submit(&mut cx);
        let said = words::not_there("/home/dev/docs");
        assert!(shows(&cx, &said), "{:?}", cx.texts());
        assert_eq!(head(&net), hers);
    }
}

#[test]
fn a_move_goes_into_a_folder_newer_than_the_file() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "rename");
    theirs(&net, mkdir("/home/dev/kept"));
    named(&mut cx, "/home/dev/kept/notes.txt");
    submit(&mut cx);
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert!(node_at(&net, "/home/dev/kept/notes.txt").is_some());
}

#[test]
fn a_file_edited_meanwhile_moves_with_its_new_text() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "rename");
    theirs(&net, put(&net, NOTES_AT, b"hers"));
    named(&mut cx, "/home/dev/kept.txt");
    submit(&mut cx);
    assert_eq!(held(&net, "/home/dev/kept.txt"), b"hers");
    assert_eq!(node_at(&net, NOTES_AT), None);
}

#[test]
fn a_rename_never_goes_over_a_file() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "rename");
    let hers = theirs(&net, put(&net, "/home/dev/kept.txt", b"hers"));
    named(&mut cx, "/home/dev/kept.txt");
    submit(&mut cx);
    assert!(
        cx.has_text("A file of this name is here"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(head(&net), hers);
}

#[test]
fn what_both_rename_goes_by_the_first_name() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "rename");
    let hers = theirs(&net, moved(NOTES_AT, "/home/dev/hers.txt"));
    named(&mut cx, "/home/dev/mine.txt");
    submit(&mut cx);
    assert!(shows(&cx, &words::not_there(NOTES_AT)), "{:?}", cx.texts());
    assert_eq!(head(&net), hers);
}

#[test]
fn a_form_closed_as_it_was_sent_says_what_did_not_land_and_asks_for_no_press() {
    let net = seeded();
    let mut cx = begun(&net, &["notes.txt"], "remove");
    cx.host().never::<Submit<files::Files>>();
    submit(&mut cx);
    press(&mut cx, "files/write/cancel");
    let hers = theirs(&net, put(&net, NOTES_AT, b"hers"));
    network_answers(&net, &mut cx);
    let said = "ada changed notes.txt after you opened this, so it was not deleted.";
    assert!(shows(&cx, said), "{:?}", cx.texts());
    assert_eq!(head(&net), hers);
}

#[test]
fn a_home_nothing_was_written_to_takes_its_first_folder_and_file() {
    let net = unwritten();
    let mut cx = begun(&net, &[], "new-folder");
    named(&mut cx, "plans");
    submit(&mut cx);
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert!(node_at(&net, "/home/dev/plans").is_some());

    let net = unwritten();
    let mut cx = begun(&net, &[], "new-file");
    named(&mut cx, "notes.txt");
    cx.simulate_input("files/write/text", "first");
    submit(&mut cx);
    assert_eq!(held(&net, NOTES_AT), b"first", "{:?}", cx.texts());
}

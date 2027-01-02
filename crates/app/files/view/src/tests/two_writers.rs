//! One text file edited by two at once, through the real program: what each wrote stands, and no text
//! goes with its sheet.
use files::NodeRow;
use view::methods::{Haptic, HostHaptic, OpPut, Putting, Submit};
use view::testing::refused;

use super::*;

const PATH: &str = "/home/dev/notes.txt";

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

/// dev's form over the notes as they are, open before anyone else changed them.
fn editing(net: &Network) -> TestAppContext {
    let mut cx = desktop(net);
    for id in [
        "files/place/home",
        "files/entry/notes.txt",
        "files/begin/edit",
    ] {
        press(&mut cx, id);
    }
    assert_eq!(cx.field_text("files/write/text").as_deref(), Some(NOTES));
    cx
}

fn save(cx: &mut TestAppContext, text: &str) {
    cx.simulate_input("files/write/text", text);
    press(cx, "files/write/submit");
}

fn failures(cx: &TestAppContext) -> usize {
    let felt = cx.host().requests::<HostHaptic>();
    felt.iter()
        .filter(|haptic| matches!(haptic, Haptic::Failed))
        .count()
}

fn theirs(net: &Network, change: Change) -> files::BlobId {
    commit(net, net.me(), "Elsewhere", vec![change])
}

fn stands(net: &Network) -> Option<String> {
    let asked = files::Query::Read {
        path: PATH.into(),
        at: None,
        offset: 0,
        len: files::CHUNK_SIZE,
    };
    match net.query(files::PROGRAM, &asked) {
        Ok(files::Reply::Contents(held)) => Some(String::from_utf8(held.bytes).unwrap()),
        _ => None,
    }
}

fn runs(net: &Network) -> bool {
    let paths = vec![PATH.into()];
    match net.query(files::PROGRAM, &files::Query::Entries { paths }) {
        Ok(files::Reply::Entries(entries)) => {
            let entry = entries.into_iter().next().flatten();
            matches!(
                entry.map(|entry| entry.node),
                Some(NodeRow::File { exec: true, .. })
            )
        }
        other => panic!("files answers an entry: {other:?}"),
    }
}

#[test]
fn what_each_of_them_changed_stands_after_both_committed() {
    let net = seeded();
    let mut cx = editing(&net);
    let mut change = put(&net, PATH, b"hello\nfrom dev\nand from ada");
    if let Change::Put { exec, .. } = &mut change {
        *exec = true;
    }
    theirs(&net, change);
    save(&mut cx, "hello there\nfrom dev");
    let both = "hello there\nfrom dev\nand from ada";
    assert_eq!(stands(&net).as_deref(), Some(both));
    assert!(runs(&net), "and what else was changed of the file");
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert_eq!(failures(&cx), 0, "a save that landed is not felt as failed");
}

#[test]
fn words_both_changed_stand_as_each_wrote_them_and_the_person_is_asked_nothing() {
    let net = seeded();
    let mut cx = editing(&net);
    theirs(&net, put(&net, PATH, b"hey\nfrom dev"));
    save(&mut cx, "good day\nfrom dev");
    assert_eq!(stands(&net).as_deref(), Some("hey\ngood day\nfrom dev"));
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert_eq!(failures(&cx), 0, "a save that landed is not felt as failed");
}

#[test]
fn a_file_removed_meanwhile_is_said_and_the_next_commit_puts_it_back() {
    let net = seeded();
    let mut cx = editing(&net);
    let elsewhere = theirs(&net, Change::Remove { path: PATH.into() });
    save(&mut cx, "mine");
    assert_eq!(head(&net), Some(elsewhere), "nothing was written");
    assert!(
        cx.has_text(say!(someone_removed_this_file_while)),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "files/write/submit");
    assert_eq!(stands(&net).as_deref(), Some("mine"));
}

#[test]
fn a_form_closed_while_it_commits_comes_back_with_its_text_where_it_did_not_land() {
    let net = seeded();
    let mut cx = editing(&net);
    cx.host().never::<Submit<files::Files>>();
    save(&mut cx, "hello there\nfrom dev");
    press(&mut cx, "files/write/cancel");
    assert!(cx.find("files/write").is_none());
    press(&mut cx, "files/begin/rename");
    theirs(&net, put(&net, PATH, b"hey\nfrom dev"));
    cx.host()
        .handle::<Submit<files::Files>>(|_| Ok(refused("stale", "the path moved")));
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
    assert!(cx.find("files/write/text").is_none(), "the next form stays");
    press(&mut cx, "files/write/cancel");
    let both = "hey there\nfrom dev";
    assert_eq!(cx.field_text("files/write/text").as_deref(), Some(both));
}

#[test]
fn a_form_closed_while_its_text_goes_up_commits_nothing() {
    let net = seeded();
    let mut cx = editing(&net);
    let stood = head(&net);
    let puts = cx.host().feeds::<OpPut>();
    save(&mut cx, "hello there\nfrom dev");
    press(&mut cx, "files/write/cancel");
    puts.send(Putting::Held(vec![[7; 32]]));
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<files::Files>>().is_empty());
    assert_eq!(head(&net), stood, "nothing was written");
    assert!(
        shows(&cx, say!(stopped_before_it_was_sent)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
}

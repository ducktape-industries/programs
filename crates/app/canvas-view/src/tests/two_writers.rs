//! A canvas whose file another moved, removed or changed, as the person drawing on it meets it.
use canvas_document::testing::{Stands, group};

use super::edits::{MIDDLE, boxed, drags, goes_to_the_desk, puts};
use super::*;

fn put_at(cx: &TestAppContext) -> Vec<String> {
    let ops = cx.host().requests::<Submit<files_trait::Asked>>();
    let changes = ops.into_iter().flat_map(|op| {
        let files_trait::Op::Commit(commit) = op;
        commit.changes
    });
    changes
        .map(|change| match change {
            Change::Put { path, .. } => path,
            other => panic!("a canvas only puts: {other:?}"),
        })
        .collect()
}

#[test]
fn a_canvas_whose_file_went_says_what_is_not_saved_and_a_press_saves_it_there() {
    let mut cx = opened(Some(file(&boxed())));
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    cx.host()
        .handle::<Query<files_trait::Asked>>(|query| match query {
            files_trait::Query::Stands { .. } | files_trait::Query::Stat { .. } => {
                Ok(nothing_stands())
            }
            files_trait::Query::Held { .. } => Ok(Reply::Held(None)),
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    let gone = "main.grida was moved, renamed or removed.";
    assert!(cx.has_text(gone), "{:?}", cx.texts());
    assert!(cx.find(DESK).is_some(), "what is drawn stays at hand");
    drags(&mut cx, MIDDLE, (60., 0.));
    let unsaved =
        format!("Your changes aren't saved. {gone} Trying again saves the whole canvas there.");
    assert!(cx.has_text(&unsaved), "{:?}", cx.texts());
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(
        put_at(&cx),
        Vec::<String>::new(),
        "no ghost of it by itself"
    );
    cx.simulate_click("canvas/kept-retry");
    cx.run_until_parked();
    assert_eq!(put_at(&cx), [MAIN]);
    let whole = put.borrow().last().cloned().unwrap();
    assert_eq!(whole.children("one"), ["r"], "{whole:?}");
}

/// Another saves `hers` in the place of the file.
fn saves(cx: &mut TestAppContext, hers: &Document) {
    const HERS: BlobId = BlobId::Sha256([40; 32]);
    const HER_CHUNK: BlobId = BlobId::Sha256([41; 32]);
    let hers = file(hers);
    let size = hers.len() as u64;
    cx.host().handle::<Query<files_trait::Asked>>(move |query| {
        Ok(match query {
            files_trait::Query::Stands { path } | files_trait::Query::Stat { path, .. } => {
                let mut entry = stored(path, b"");
                entry.node = Node::File {
                    file: HERS,
                    size,
                    exec: true,
                };
                entry.meta.insert("note".into(), "Hers".into());
                Reply::Stood(files_trait::Stood {
                    snapshot: None,
                    entry: Some(entry),
                })
            }
            files_trait::Query::Held { .. } => Reply::Held(Some(Held {
                size,
                meta: Default::default(),
                sealed: false,
                pieces: vec![Piece {
                    blob: HER_CHUNK,
                    len: size,
                }],
            })),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<BlobGet>(move |_| Ok(Some(hers.to_vec())));
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
}

/// A box called `name`, on the frame it stands in.
fn a_box(id: &str, name: &str) -> Stands {
    rectangle(id, [10., 10., 20., 20.], |_| {}).called(name)
}

/// The frame with these in it.
fn holding(under: impl IntoIterator<Item = Stands>) -> Document {
    let one = container("one", [0., 0., 400., 200.], |_| {}).called("One");
    canvas([("s", vec![one.with(under)])])
}

/// The box in the middle.
fn middle() -> Stands {
    rectangle("r", [100., 50., 200., 100.], |_| {}).called("Box")
}

#[test]
fn what_another_drew_comes_onto_the_desk_and_an_undo_here_leaves_it() {
    let mut cx = opened(Some(file(&boxed())));
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    let hers = holding([middle(), a_box("h", "Hers")]);
    saves(&mut cx, &hers);
    cx.simulate_click("canvas/turns:one");
    cx.run_until_parked();
    assert!(cx.has_text("Hers"), "{:?}", cx.texts());
    assert!(put.borrow().is_empty(), "what came in is not written back");
    drags(&mut cx, MIDDLE, (60., 0.));
    let saved = put.borrow().last().cloned().unwrap();
    let ops = cx.host().requests::<Submit<files_trait::Asked>>();
    let files_trait::Op::Commit(commit) = ops.last().unwrap();
    let Change::Put { exec, meta, .. } = &commit.changes[0] else {
        panic!("a canvas only puts");
    };
    assert!(*exec);
    assert_eq!(meta["note"], "Hers");
    assert_eq!(saved.name("h").as_deref(), Some("Hers"));
    assert_eq!(saved.children("one"), ["r", "h"]);
}

#[test]
fn what_another_puts_into_a_group_stands_in_it_after_an_edit_here() {
    let fellow = || a_box("i", "Its fellow");
    let before = holding([middle(), a_box("h", "Hers"), fellow()]);
    let both = group("g").called("Both");
    let in_a_new_group = holding([middle(), both.with([a_box("h", "Hers"), fellow()])]);
    let holds = container("h", [0., 0., 90., 90.], |_| {}).called("Holds");
    let in_one_that_changed = holding([holds.with([fellow()]), middle()]);
    for hers in [in_a_new_group, in_one_that_changed] {
        let mut cx = opened(Some(file(&before)));
        let put = puts(&cx);
        goes_to_the_desk(&mut cx);
        saves(&mut cx, &hers);
        drags(&mut cx, MIDDLE, (60., 0.));
        let mut saved = put.borrow().last().cloned().expect("the drag is saved");
        let moved = saved.nodes.insert("r".to_owned(), hers.nodes["r"].clone());
        assert_ne!(moved, saved.nodes.get("r").cloned());
        assert_eq!(saved, hers, "all else is as it was left");
    }
}

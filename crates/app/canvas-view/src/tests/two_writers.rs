//! A canvas whose file another moved, removed or changed, as the person drawing on it meets it.
use super::edits::{BOXED, MIDDLE, drags, goes_to_the_desk, puts};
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
    let mut cx = opened(Some(BOXED));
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
    assert_eq!(whole["nodes"]["r"]["note"], json!("kept"), "{whole}");
}

/// Another saves `hers` in the place of the file.
fn saves(cx: &mut TestAppContext, hers: &Value) {
    const HERS: BlobId = BlobId::Sha256([40; 32]);
    const HER_CHUNK: BlobId = BlobId::Sha256([41; 32]);
    let hers = hers.to_string();
    let size = hers.len() as u64;
    cx.host().handle::<Query<files_trait::Asked>>(move |query| {
        Ok(match query {
            files_trait::Query::Stands { path } | files_trait::Query::Stat { path, .. } => {
                let mut entry = stored(path, "");
                entry.node = Node::File {
                    file: HERS,
                    size,
                    exec: false,
                };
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
        .handle::<BlobGet>(move |_| Ok(Some(hers.as_bytes().to_vec())));
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
}

/// A box called `name`, on the frame it stands in.
fn a_box(name: &str) -> Value {
    json!({"type": "rectangle", "name": name, "layout_positioning": "absolute", "layout_inset_left": 10, "layout_inset_top": 10, "layout_target_width": 20, "layout_target_height": 20})
}

/// The file as another left it, `changed` since.
fn hers(file: &str, changed: impl FnOnce(&mut Value)) -> Value {
    let mut hers: Value = serde_json::from_str(file).unwrap();
    hers["clock"] = json!(4);
    changed(&mut hers["nodes"]);
    hers
}

#[test]
fn what_another_drew_comes_onto_the_desk_and_an_undo_here_leaves_it() {
    let mut cx = opened(Some(BOXED));
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    let hers = hers(BOXED, |nodes| {
        nodes["h"] = a_box("Hers");
        nodes["__doc_meta__"]["links"]["one"] = json!(["r", "h"]);
    });
    saves(&mut cx, &hers);
    cx.simulate_click("canvas/turns:one");
    cx.run_until_parked();
    assert!(cx.has_text("Hers"), "{:?}", cx.texts());
    assert!(put.borrow().is_empty(), "what came in is not written back");
    drags(&mut cx, MIDDLE, (60., 0.));
    let saved = put.borrow().last().cloned().unwrap();
    assert_eq!(saved["nodes"]["h"]["name"], json!("Hers"));
    assert_eq!(
        saved["nodes"]["__doc_meta__"]["links"]["one"],
        json!(["r", "h"])
    );
}

#[test]
fn what_another_puts_into_a_group_stands_in_it_after_an_edit_here() {
    let one = hers(BOXED, |nodes| {
        nodes["h"] = a_box("Hers");
        nodes["i"] = a_box("Its fellow");
        nodes["__doc_meta__"]["links"]["one"] = json!(["r", "h", "i"]);
    });
    let file: &'static str = one.to_string().leak();
    let in_a_new_group = hers(file, |nodes| {
        nodes["g"] = json!({"type": "group", "name": "Both"});
        nodes["__doc_meta__"]["links"]["one"] = json!(["r", "g"]);
        nodes["__doc_meta__"]["links"]["g"] = json!(["h", "i"]);
    });
    let in_one_that_changed = hers(file, |nodes| {
        nodes["h"] = json!({"type": "container", "name": "Holds", "layout_positioning": "absolute", "layout_target_width": 90, "layout_target_height": 90});
        nodes["__doc_meta__"]["links"]["one"] = json!(["h", "r"]);
        nodes["__doc_meta__"]["links"]["h"] = json!(["i"]);
    });
    for hers in [in_a_new_group, in_one_that_changed] {
        let mut cx = opened(Some(file));
        let put = puts(&cx);
        goes_to_the_desk(&mut cx);
        saves(&mut cx, &hers);
        drags(&mut cx, MIDDLE, (60., 0.));
        let mut saved = put.borrow().last().cloned().expect("the drag is saved");
        assert_ne!(saved["nodes"]["r"], hers["nodes"]["r"]);
        saved["nodes"]["r"] = hers["nodes"]["r"].clone();
        assert_eq!(saved["nodes"], hers["nodes"], "all else is as it was left");
    }
}

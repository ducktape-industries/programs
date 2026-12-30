//! A canvas whose file another moved or removed, as the person drawing on it meets it.
use super::*;

const DRAWN: &str = r#"{"clock":3,"nodes":{"a":{"type":"rect","x":1}},"scenes":["s"]}"#;

const MOVES: &str = r#"{"type":"push","clientClock":1,"diff":{"nodes":{"a":{"op":"patch","fields":{"x":{"op":"put","value":2}}}}}}"#;

fn puts(cx: &TestAppContext) -> Vec<String> {
    let ops = cx
        .host()
        .requests::<Submit<files_trait::Asked>>()
        .into_iter();
    let changes = ops.flat_map(|op| match op {
        files_trait::Op::Commit(files_trait::Commit { changes, .. }) => changes,
        other => panic!("a canvas only commits: {other:?}"),
    });
    changes
        .map(|change| match change {
            files_trait::Change::Put { path, .. } => path,
            other => panic!("a canvas only puts: {other:?}"),
        })
        .collect()
}

#[test]
fn a_canvas_whose_file_went_says_what_is_not_saved_and_a_press_saves_it_there() {
    let mut cx = opened(Some(DRAWN));
    connect(&mut cx);
    cx.run_until_parked();
    cx.host()
        .handle::<Query<files_trait::Asked>>(|query| match query {
            files_trait::Query::Stands { .. } | files_trait::Query::Stat { .. } => {
                Ok(nothing_stands())
            }
            files_trait::Query::Held { .. } => Ok(Reply::Held(None)),
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host()
        .ends::<OpPut>(|put| Ok(Putting::Held(vec![[7; 32]; put.blobs.len()])));
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    let gone = "main.grida was moved, renamed or removed.";
    assert!(cx.has_text(gone), "{:?}", cx.texts());
    let answered = settle(&mut cx, SocketEvent::Text(MOVES.into()));
    assert_eq!(sent(&answered), Vec::<Value>::new(), "his stroke stays his");
    let unsaved =
        format!("Your changes aren't saved. {gone} Trying again saves the whole canvas there.");
    assert!(cx.has_text(&unsaved), "{:?}", cx.texts());
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(puts(&cx), Vec::<String>::new(), "no ghost of it by itself");
    cx.simulate_click("canvas/kept-retry");
    cx.run_until_parked();
    assert_eq!(puts(&cx), [path_of(ROOM)]);
}

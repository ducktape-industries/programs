//! What is read of a canvas's file after a save of one's own: which file stands there now, and
//! none of what is in it.
use super::*;

const SAVED: BlobId = BlobId::Sha256([8; 32]);

const SENT: [u8; 32] = [9; 32];

fn drawn(shapes: usize) -> &'static str {
    let nodes = (0..shapes).map(|at| (format!("n{at}"), json!({"type": "rect", "x": at})));
    let nodes: serde_json::Map<String, Value> = nodes.collect();
    let file = json!({"clock": 3, "nodes": nodes, "scenes": ["s"]});
    Box::leak(file.to_string().into_boxed_str())
}

fn chunk(blob: BlobId, size: u64) -> Reply {
    let span = Span {
        blob,
        from: 0,
        len: size,
    };
    Reply::Spans(Some(Spans {
        size,
        meta: Default::default(),
        spans: vec![span],
    }))
}

fn takes_a_save(cx: &mut TestAppContext, before: &'static str) {
    let is_saved = Rc::new(Cell::new(false));
    let lands = is_saved.clone();
    cx.host().ends::<OpPut>(|_| Ok(Putting::Held(vec![SENT])));
    cx.host().handle::<Submit<files::Files>>(move |_| {
        lands.set(true);
        Ok(view::testing::applied(Vec::new()))
    });
    let size = before.len() as u64;
    cx.host().handle::<Query<files::Files>>(move |query| {
        let file = match is_saved.get() {
            true => SAVED,
            false => OBJECT,
        };
        Ok(match query {
            files::Query::Entries { paths } => {
                let node = NodeRow::File {
                    file,
                    size,
                    exec: false,
                };
                let entry = |path| EntryRow {
                    path,
                    node: node.clone(),
                    meta: Default::default(),
                };
                Reply::Entries(paths.into_iter().map(|path| Some(entry(path))).collect())
            }
            files::Query::Stat { path, .. } => Reply::Stat {
                snapshot: None,
                entry: Some(files::EntryInfo {
                    path,
                    node: files::Node::File {
                        file,
                        size,
                        exec: false,
                    },
                    meta: Default::default(),
                }),
            },
            files::Query::Spans { file: SAVED, .. } => chunk(BlobId::Sha256(SENT), size),
            files::Query::Spans { .. } => chunk(CHUNK, size),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

#[test]
fn a_save_of_ones_own_is_known_by_what_was_sent_and_not_read_back() {
    let moves = r#"{"type":"push","clientClock":1,"diff":{"nodes":{"n0":{"op":"patch","fields":{"x":{"op":"put","value":7}}}}}}"#;
    for shapes in [1, 400] {
        let before = drawn(shapes);
        let mut cx = opened(Some(before));
        connect(&mut cx);
        takes_a_save(&mut cx, before);
        let read = cx.host().requests::<BlobGet>().len();
        let answered = settle(&mut cx, SocketEvent::Text(moves.into()));
        let saved =
            json!({"type": "push_ok", "serverClock": 4, "clientClock": 1, "result": "commit"});
        assert_eq!(sent(&answered).last(), Some(&saved), "of {shapes} shapes");
        let read_since = cx.host().requests::<BlobGet>().len() - read;
        assert_eq!(read_since, 0, "of {shapes} shapes");
    }
}

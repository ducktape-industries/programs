//! What is read of a canvas's file after a save of one's own: which file stands there now, and
//! none of what is in it.
use super::edits::{MIDDLE, boxed, drags, goes_to_the_desk, puts};
use super::*;

const SENT: [u8; 32] = [9; 32];

fn chunk(blob: BlobId, size: u64) -> Reply {
    let span = Piece { blob, len: size };
    Reply::Held(Some(Held {
        size,
        meta: Default::default(),
        sealed: false,
        pieces: vec![span],
    }))
}

/// Files that take every save: the file at `MAIN` is another after each.
pub struct Files {
    saves: Rc<Cell<u8>>,
}

fn object(saves: u8) -> BlobId {
    match saves {
        0 => OBJECT,
        saves => BlobId::Sha256([100 + saves; 32]),
    }
}

impl Files {
    pub fn holding(cx: &TestAppContext, before: &[u8]) -> Files {
        let saves = Rc::new(Cell::new(0));
        let lands = saves.clone();
        cx.host().handle::<Submit<files_trait::Asked>>(move |_| {
            lands.set(lands.get() + 1);
            Ok(view::testing::applied(Vec::new()))
        });
        let size = before.len() as u64;
        let stands = saves.clone();
        cx.host().handle::<Query<files_trait::Asked>>(move |query| {
            let file = object(stands.get());
            Ok(match query {
                files_trait::Query::List { .. } => listing(&[], None),
                files_trait::Query::Stands { path } | files_trait::Query::Stat { path, .. } => {
                    Reply::Stood(files_trait::Stood {
                        snapshot: None,
                        entry: Some(EntryInfo {
                            path,
                            node: Node::File {
                                file,
                                size,
                                exec: false,
                            },
                            meta: Default::default(),
                        }),
                    })
                }
                files_trait::Query::Held { file: OBJECT, .. } => chunk(CHUNK, size),
                files_trait::Query::Held { .. } => chunk(BlobId::Sha256(SENT), size),
                other => panic!("unexpected query: {other:?}"),
            })
        });
        Files { saves }
    }

    /// The save that was sent is in the file, and its reader hears of it.
    pub fn lands(&self, cx: &mut TestAppContext) {
        cx.host().stand::<files_trait::Asked>().moved();
        cx.run_until_parked();
    }

    fn count(&self) -> u8 {
        self.saves.get()
    }
}

#[test]
fn a_save_of_ones_own_is_known_by_what_was_sent_and_not_read_back() {
    let boxed = file(&boxed());
    let mut cx = opened(Some(boxed));
    let put = puts(&cx);
    let files = Files::holding(&cx, boxed);
    goes_to_the_desk(&mut cx);
    let read = cx.host().requests::<BlobGet>().len();
    for saves in 1..=3 {
        drags(&mut cx, MIDDLE, (6., 0.));
        files.lands(&mut cx);
        assert_eq!(files.count(), saves);
        assert_eq!(put.borrow().len(), usize::from(saves));
    }
    let read_since = cx.host().requests::<BlobGet>().len() - read;
    assert_eq!(read_since, 0);
}

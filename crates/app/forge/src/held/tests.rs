//! What forge answers of the objects it holds, over the mock host.
use gitcore::{Hash, Kind, Object, Oid, WriteObjects};
use program::{ExecCtx, MockHost};

use super::reaches;
use crate::Bounds;
use crate::objects::{ObjectWriter, blob_id_of};
use crate::state::BOUNDS;

const WALK: u64 = 4;

fn bounds() -> Bounds {
    Bounds {
        max_objects: 64,
        max_delta_depth: 8,
        max_object_size: 1 << 20,
        push_walk: WALK,
        fetch_walk: 64,
        merge_cost: 64,
        page_size: 16,
        log_walk: 64,
        tree_walk: 64,
        diff_bytes: 1 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 1 << 16,
    }
}

fn host() -> MockHost {
    let host = MockHost::default();
    BOUNDS.put(&at(&host, 1), &bounds());
    host
}

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env("forge");
    env.height = height;
    host.exec(env)
}

fn stored(ctx: &ExecCtx, body: &[u8]) -> Oid {
    let oid = gitcore::oid_of(Hash::Sha1, Kind::Blob, body).unwrap();
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1);
    writer
        .keep(oid, Object::new(Kind::Blob, body.to_vec()))
        .unwrap();
    writer.flush(None, false).unwrap();
    oid
}

#[test]
fn an_object_forge_holds_but_cannot_read_fails_reaches_and_one_it_lacks_names_nothing() {
    let host = host();
    let ctx = at(&host, 5);
    let lost = stored(&ctx, b"lost\n");
    host.borrow_mut().blobs.remove(&blob_id_of(&lost));
    let unread = reaches(&ctx, &[lost.as_bytes().to_vec()]).unwrap_err();
    assert!(
        unread.message.contains(&lost.to_string()),
        "{}",
        unread.message
    );
    let named = reaches(&ctx, &[vec![9; 20]]).unwrap();
    assert_eq!(named, vec![Vec::<Vec<u8>>::new()]);
}

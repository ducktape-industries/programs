//! An agent's own commit to files ends the agent's custody of the chunks it names, once it applied
//! and of nothing else; the commit stands whatever the blobs program says to that.
use super::schedule::{refused, schemed, succeeded, turn};
use super::*;
use blob::contract::Op as Blobs;

const ENDED: &[u8] = b"ended/";

struct Custody;

impl ::program::Program for Custody {
    const NAME: &'static str = "blobs";
    type Op = Blobs;
    type Query = ();
    type Reply = Vec<(u64, BlobId)>;

    fn execute(ctx: &::program::ExecCtx, op: Blobs) -> Result<(), ::program::Error> {
        let Blobs::Taken { blobs } = op else {
            return Err(::program::invalid("only what was taken is told here"));
        };
        let by = ctx.sender_account()?;
        for blob in &blobs {
            let key = [ENDED, blob.digest()].concat();
            ctx.put(key, &(by, *blob));
        }
        ctx.set_return_data(abi::encode(&(blobs.len() as u64)));
        Ok(())
    }

    fn query(ctx: &::program::QueryCtx, _: ()) -> Result<Self::Reply, ::program::Error> {
        let ended = ctx.scan(::program::Range::prefix(ENDED));
        Ok(ended
            .iter()
            .map(|entry| abi::decode(&entry.value).unwrap())
            .collect())
    }
}

fn commit(chunk: &BlobId, path: &str) -> Value {
    let content =
        json!({ "chunks": { "size": 5, "chunks": [{ "sha256": abi::hex(chunk.digest()) }] } });
    let put = json!({ "put": { "path": path, "exec": false, "meta": [], "content": content } });
    let op = json!({ "commit": { "base": null, "message": "a note", "changes": [put] } });
    json!({ "program": files::PROGRAM, "op": op })
}

#[test]
fn an_agents_commit_ends_its_custody_of_the_chunks_files_took() {
    let mut world = schemed();
    world.chain.seat::<Custody>("blobs");
    let chain = &world.chain;
    let thread = world.opened("m1", "keep a note", Some(WINDOW));
    let kept = chain.put_blob(files::CHUNK, b"notes".to_vec()).unwrap();
    let left = chain.put_blob(files::CHUNK, b"drops".to_vec()).unwrap();
    let ended = || chain.query::<(), Vec<(u64, BlobId)>>("blobs", &()).unwrap();

    turn(
        &world,
        3,
        &[("c1", "network_call", commit(&left, "relative.txt"))],
    );
    refused(chain, thread, "c1");
    assert!(ended().is_empty(), "a refused commit took nothing");

    turn(
        &world,
        6,
        &[("c2", "network_call", commit(&kept, "/shared/note.txt"))],
    );
    succeeded(chain, thread, "c2");
    assert_eq!(ended(), [(world.agent, kept)]);
}

#[test]
fn a_commit_stands_where_custody_is_not_ended() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "keep a note", Some(WINDOW));
    let kept = chain.put_blob(files::CHUNK, b"notes".to_vec()).unwrap();
    turn(
        &world,
        3,
        &[("c1", "network_call", commit(&kept, "/shared/note.txt"))],
    );
    succeeded(chain, thread, "c1");
}

//! `blob_put`, a blob the agent puts in its call's own run, as harness puts its own: text it
//! gives or a file of `files` read whole, of any kind, for later ops to name, such as the body of
//! an egress request.
use std::fmt;

use ::program::{BlobId, Error, ExecCtx, HashKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::{snapshot, snapshot_schema, with_file};
use super::{Run, Seat, Tool, object};

const HELD: &str = "on the network from this call on: the run that put it is recorded on the chain, so any later op may name it, and egress takes it as a request's body part. To make it code the network may run (kind program), send the blobs program {\"put\": {\"blobs\": [entry]}} with this answer's entry as it is: its len is the framed length the blobs program records, and a Put whose len is wrong is never held. Until a Put of it is held, the blobs program's Held query answers null for it.";

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Hash {
    #[default]
    Sha256,
    Sha1,
}

impl From<Hash> for HashKind {
    fn from(hash: Hash) -> HashKind {
        match hash {
            Hash::Sha256 => HashKind::Sha256,
            Hash::Sha1 => HashKind::Sha1,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Given {
    kind: String,
    content: Option<String>,
    source: Option<String>,
    snapshot: Option<String>,
    #[serde(default)]
    hash: Hash,
}

pub(crate) enum Bytes {
    Content(String),
    Source { path: String, at: Option<String> },
}

pub(crate) enum Unsourced {
    Both,
    Neither,
    SnapshotWithContent,
}

impl fmt::Display for Unsourced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Unsourced::Both => "give content or source, not both",
            Unsourced::Neither => "give content or source",
            Unsourced::SnapshotWithContent => {
                "a snapshot goes with source: it names the snapshot the file is read at"
            }
        })
    }
}

#[derive(Deserialize)]
#[serde(try_from = "Given")]
pub(crate) struct PutArgs {
    kind: String,
    bytes: Bytes,
    hash: Hash,
}

impl TryFrom<Given> for PutArgs {
    type Error = Unsourced;

    fn try_from(given: Given) -> Result<PutArgs, Unsourced> {
        let bytes = match (given.content, given.source, given.snapshot) {
            (Some(_), Some(_), _) => return Err(Unsourced::Both),
            (None, None, _) => return Err(Unsourced::Neither),
            (Some(_), None, Some(_)) => return Err(Unsourced::SnapshotWithContent),
            (Some(content), None, None) => Bytes::Content(content),
            (None, Some(path), at) => Bytes::Source { path, at },
        };
        Ok(PutArgs {
            kind: given.kind,
            bytes,
            hash: given.hash,
        })
    }
}

fn named(id: &BlobId) -> (String, Value) {
    let digest = abi::hex(id.digest());
    let scheme = match id.kind() {
        HashKind::Sha256 => "sha256",
        HashKind::Sha1 => "sha1",
    };
    (format!("{scheme}:{digest}"), json!({ scheme: digest }))
}

pub(crate) struct Put;

impl Tool for Put {
    const NAME: &'static str = "blob_put";
    const DOING: &'static str = "putting bytes on the network";
    const ICON: &'static str = "upload";
    const DESCRIPTION: &'static str = "Put a blob of any kind on the network, in this call's own run: content as its UTF-8 bytes, or source, a file of the network's filesystem read whole at snapshot or the newest. It answers the blob's id as `blob` and as `in_network_call`, the form a network_call op names it in: the body of an egress request (kind part), a pods input, a files chunk. It also answers `entry`, the blob as a blobs-program Put names it (id, kind and len, the framed length), to send as it is in blobs {\"put\": {\"blobs\": [entry]}}. The blob is on the network from this call on, so any later op may name it; until a Put of that entry is held, the blobs program's Held query answers null for it. The whole content is read and put inside one block, and everybody on the network waits for that block: a file of 94 MB held one up for ten seconds. A network that limits what a run holds refuses it. For a source of more than a few MB take one of these instead, which cost nobody anything. To have a file on a computer, fetch it there as it stands (files' guide, `## Take a file to a computer and back`), never by an id made for it here. As a request's body, name the blobs the file stands in already, in order: files' query spans answers them, and egress joins a body's blobs, whatever their kind. Where one blob of it is needed, such as a program's code, fetch it on a computer and put it from there with `ducktape blob put <kind> <path>`.";
    const WRITES: bool = true;
    type Args = PutArgs;

    fn schema() -> Value {
        object(
            json!({
                "kind": { "type": "string", "description": "the blob's kind, one word: part for an egress request's body, or program, chunk, any other" },
                "content": { "type": "string", "description": "the blob's bytes as text, put as UTF-8; give this or source" },
                "source": { "type": "string", "description": "an absolute file path of the network's filesystem, whose whole file is the blob's bytes; give this or content" },
                "snapshot": snapshot_schema(),
                "hash": { "type": "string", "enum": ["sha256", "sha1"], "description": "the hash the blob's id is taken with; sha256 if omitted. The network frames a blob as git frames an object, so sha1 with kind blob answers the git blob id of the same bytes: how to check, with no git at hand, that a file is the blob a sha1 repository holds" },
            }),
            &["kind"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: PutArgs) -> Result<Run, Error> {
        let (kind, hash) = (args.kind, args.hash);
        match args.bytes {
            Bytes::Content(content) => put(ctx, &kind, hash, content.into_bytes()),
            Bytes::Source { path, at } => {
                let at = snapshot(&at)?;
                with_file(ctx, seat.agent, path, at, move |ctx, body| {
                    put(ctx, &kind, hash, body)
                })
            }
        }
    }
}

fn put(ctx: &ExecCtx, kind: &str, hash: Hash, body: Vec<u8>) -> Result<Run, Error> {
    let size = body.len();
    let id = ctx.blob_put(hash.into(), kind, body)?;
    let (blob, in_network_call) = named(&id);
    let framed_len = ::blob::header(kind, size as u64).len() + size;
    let entry = json!({ "id": in_network_call, "kind": kind, "len": framed_len });
    Ok(Run::Done(json!({
        "blob": blob,
        "size": size,
        "kind": kind,
        "in_network_call": in_network_call,
        "entry": entry,
        "held": HELD,
    })))
}

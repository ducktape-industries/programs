//! The link_contents contract: which of the network's blobs hold what stands at one of a program's own
//! duck:// link paths, for a reader that shows, plays or saves it and knows nothing of the program. The
//! reader asks a range at a time and fetches the blobs itself, each checked by its own id.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const QUERY: &str = "link_contents";

/// One link path, decoded, and the range of its bytes the reader wants: past the end there is none.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkContents {
    pub path: Vec<String>,
    pub offset: u64,
    pub len: u64,
}

/// Where a range of bytes lies: `len` bytes of the blob from `from`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Span {
    pub blob: BlobId,
    pub from: u64,
    pub len: u64,
}

/// What stands at the path: how many bytes it has in all, and the spans that hold the range asked, in order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkedContents {
    /// The program's own name for these bytes: another once they change, the same for as long as they stand.
    pub version: Vec<u8>,
    pub size: u64,
    pub spans: Vec<Span>,
}

#[cfg(feature = "json")]
pub fn query(path: &[String], offset: u64, len: u64) -> serde_json::Value {
    serde_json::json!({ QUERY: { "path": path, "offset": offset, "len": len } })
}

/// What a program answered: none of its own where its reply is no answer to [`query`].
#[cfg(feature = "json")]
pub fn read(reply: &serde_json::Value) -> Option<Option<LinkedContents>> {
    let said = reply.get(QUERY)?;
    if said.is_null() {
        return Some(None);
    }
    let spans = said.get("spans")?.as_array()?.iter().map(span);
    Some(Some(LinkedContents {
        version: abi::unhex(said.get("version")?.as_str()?)?,
        size: said.get("size")?.as_u64()?,
        spans: spans.collect::<Option<_>>()?,
    }))
}

#[cfg(feature = "json")]
fn span(said: &serde_json::Value) -> Option<Span> {
    Some(Span {
        blob: blob(said.get("blob")?)?,
        from: said.get("from")?.as_u64()?,
        len: said.get("len")?.as_u64()?,
    })
}

#[cfg(feature = "json")]
fn blob(said: &serde_json::Value) -> Option<BlobId> {
    let (hash, digest) = said.as_object()?.iter().next()?;
    let digest = abi::unhex(digest.as_str()?)?;
    match hash.as_str() {
        "sha256" => Some(BlobId::Sha256(digest.try_into().ok()?)),
        "sha1" => Some(BlobId::Sha1(digest.try_into().ok()?)),
        _ => None,
    }
}

#[cfg(all(test, feature = "json"))]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(blob: serde_json::Value) -> serde_json::Value {
        let spans = json!([{ "blob": blob, "from": 3, "len": 4 }]);
        json!({ "link_contents": { "version": "0aff", "size": 9, "spans": spans } })
    }

    #[test]
    fn an_answer_reads_as_the_spans_that_hold_the_range() {
        let ids = [
            (
                json!({ "sha256": "07".repeat(32) }),
                BlobId::Sha256([7; 32]),
            ),
            (json!({ "sha1": "07".repeat(20) }), BlobId::Sha1([7; 20])),
        ];
        for (said, blob) in ids {
            let spans = vec![Span {
                blob,
                from: 3,
                len: 4,
            }];
            let held = LinkedContents {
                version: vec![0x0a, 0xff],
                size: 9,
                spans,
            };
            assert_eq!(read(&answer(said)), Some(Some(held)));
        }
    }

    #[test]
    fn nothing_at_the_path_is_an_answer_and_a_reply_to_something_else_is_none() {
        assert_eq!(read(&json!({ "link_contents": null })), Some(None));
        let others = [
            json!({ "stat": null }),
            json!({ "link_contents": { "version": "0aff", "size": 9 } }),
            answer(json!({ "sha256": "07" })),
            answer(json!({ "blake3": "07".repeat(32) })),
        ];
        for other in others {
            assert_eq!(read(&other), None, "{other}");
        }
    }
}

//! What blobs tells an agent of its ops and queries. Both enums are blob's contract, defined in
//! the blob crate, so markers carry each variant's words and a working value of it.
use ::program::schema::Return;
use ::program::tools::{Described, Tool, example};
use abi::BlobId;

use crate::{Entry, Op, Query};

pub(crate) struct Ops;

pub(crate) struct Queries;

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

fn query(variant: &'static str, description: &'static str, value: Query) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: variant,
        deprecated: None,
    }
}

fn blob() -> BlobId {
    BlobId::Sha256([0; 32])
}

impl Described for Ops {
    const RETURNS: &'static [Return] = <crate::Contract as ::program::Interface>::RETURNS;
    const ABOUT: &'static str = "How content too large for an op gets onto the network and stays there until a program takes it: program code, file chunks, request bodies. The bytes travel beside the frame that puts them (an agent's blob_put sends both); Put records them in custody by id, kind and framed length, and the op that uses them names the blob's id. Custody of blobs: an account puts a numbered bundle of blobs by id, framed length and kind, each current validator's node key receipts it once its node holds every blob, and a quorum of receipts marks the bundle held; once a program holds a blob, its putter ends its bundles' custody of it with Taken, or of every blob of a kind across a range of its bundles with Release.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Put",
                "Put a bundle of one or more blobs, each by id, framed length and kind (one word, such as program or chunk), as the sender. The framed length counts what the id is the hash of: the header (the kind, a space, the content's length in decimal, a zero byte) and then the content, so 5 bytes of kind part are 12. An agent's blob_put answers entry, which names all three and goes here as it is. No validator receipts a blob named by another length, so its bundle is never held. Returns the bundle's number; its custody starts receipted by no one.",
                Op::Put {
                    blobs: vec![Entry {
                        id: blob(),
                        len: 1024,
                        kind: "chunk".into(),
                    }],
                },
            ),
            op(
                "Receipt",
                "A current validator's node key says its node holds every blob of bundle, once per key; the receipt that brings the current validators' receipts to a quorum marks the bundle held from this height. A key that receipted it already is taken again only when validators left since and the receipts of those who stay are a quorum, which marks it held.",
                Op::Receipt { bundle: 0 },
            ),
            op(
                "Taken",
                "End the sender's own bundles' custody of each listed blob that stays readable without it, which is when a program holds it on a line; from then on the program's lines alone keep it, and a blob no program holds keeps its bundles. Each bundle it leaves names it no more, and one left naming nothing is deleted. Only a bundle's putter ends its custody. Returns how many blobs left the sender's bundles.",
                Op::Taken {
                    blobs: vec![blob()],
                },
            ),
            op(
                "Release",
                "End the sender's own bundles' custody, over bundles numbered from up to but not including to, of every blob of kind they name, whether or not a program holds it; a blob nothing else holds is then dropped by every node. Those bundles name no blob of kind any more, and one left naming nothing is deleted. It reads only the sender's own bundles, through their index by putter, so bundles another account put cost it nothing; a bundle recorded before that index is found once Index has reached it. One frame spends a page of 1024 on the sender's bundles in the range, one for each bundle it reads and one for each blob of kind it ends, and stops after the bundle that reaches it. Returns released, how many claims the sender's bundles dropped, and next, the bundle to send as from to go on, or null once the range is walked.",
                Op::Release {
                    from: 0,
                    to: 100,
                    kind: "output".into(),
                },
            ),
            op(
                "Index",
                "Index the bundles recorded before blobs indexed each one as it was put, at most limit of them after the last this walk reached, so Release finds them and Held and Taken read only the rows they are about. Anyone, and an upgrade walks it by itself; running it again after the end changes nothing. Returns whether the walk reached the last bundle.",
                Op::Index { limit: 1024 },
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            query(
                "Held",
                "Where a blob is held: the first held bundle that names it, with its framed length (Put says what it counts), kind and the height it was held since; null while no bundle naming it is held.",
                Query::Held { blob: blob() },
            ),
            query(
                "Bundle",
                "Bundle n: who put it and at what height, its blobs (each by id, framed length and kind), and its custody (the keys that receipted it, or the height it was held since); null for no such bundle.",
                Query::Bundle { n: 0 },
            ),
        ]
    }
}

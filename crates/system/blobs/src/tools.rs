//! What blobs tells an agent of its ops and queries. Both enums are blob's contract, defined in
//! the blob crate, so markers carry each variant's words and a working value of it.
use ::program::schema::Return;
use ::program::tools::{Described, Tool, example};
use abi::BlobId;
use abi::stowed::Unstowed;

use crate::storage::{Label, Page, Storage};
use crate::{Entry, Op, Query};

pub const ENDS: &str = "\
    Put later\nReceipt at_once\nTaken at_once\nRelease at_once\nIndex at_once\nList at_once\n\
    Unlist at_once\nCopies at_once\nStow at_once\nStand at_once\nOffer at_once\n";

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
    BlobId::Sha256([0x5a; 32])
}

const LABEL: Label = [0; 32];

impl Described for Ops {
    const RETURNS: &'static [Return] = <crate::Contract as ::program::Interface>::RETURNS;
    const ABOUT: &'static str = "How content too large for an op gets onto the network and stays there until a program takes it: program code, file chunks, request bodies. The bytes travel beside the frame that puts them (an agent's blob_put sends both); Put records them in custody by id, kind and framed length, and the op that uses them names the blob's id. Custody of blobs: an account puts a numbered bundle of blobs by id, framed length and kind, each current validator's node key receipts it once its node holds every blob, and a quorum of receipts marks the bundle held; once a program holds a blob, its putter ends its bundles' custody of it with Taken, or of every blob of a kind across a range of its bundles with Release. Storages: places outside the validators' disks, each run by a program on one halo node, that keep the bodies no block reads, such as file chunks. The validators' vote lists one (List), takes one off (Unlist) and says how many must have a body before a validator deletes its own (Copies, 0 for never, which also brings every body back). Storages answers which the network lists and how each does, and Stowage how far the node you ask is. Which storage has which body is never on chain: each validator asks the storages itself.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Put",
                "Put a bundle of one or more blobs, each by id, framed length and kind (one word, such as program or chunk), as the sender. The framed length counts what the id is the hash of: the header (the kind, a space, the content's length in decimal, a zero byte) and then the content, so 5 bytes of kind part are 12. An agent's blob_put answers entry, which names all three and goes here as it is. No validator receipts a blob named by another length, so its bundle is never held. Returns the bundle's number. Where the validators hold every blob of it already, by bundles put before, it is held as it lands, and that is its end; else its custody starts receipted by no one, and its end comes once a quorum of the validators holds the bundle, or its putter lets it go before.",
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
                "Let the network drop blobs you put that nothing uses. To drop one, ask Held with its id, which answers the bundle n it is in and its kind, and release from n to n + 1 of that kind: only the account that put it may, so for a person's blob ask them to sign this op. Ends the sender's own bundles' custody, over bundles numbered from up to but not including to, of every blob of kind they name, whether or not a program holds it; a blob nothing else holds is then dropped by every node. Those bundles name no blob of kind any more, and one left naming nothing is deleted. It reads only the sender's own bundles, through their index by putter, so bundles another account put cost it nothing; a bundle recorded before that index is found once Index has reached it. One frame spends a page of 1024 on the sender's bundles in the range, one for each bundle it reads and one for each blob of kind it ends, and stops after the bundle that reaches it. Returns released, how many claims the sender's bundles dropped, and next, the bundle to send as from to go on, or null once the range is walked.",
                Op::Release {
                    from: 12,
                    to: 13,
                    kind: "output".into(),
                },
            ),
            op(
                "Index",
                "Index the bundles recorded before blobs indexed each one as it was put, at most limit of them after the last this walk reached, so Release finds them and Held and Taken read only the rows they are about. Any account, and an upgrade walks it by itself; running it again after the end changes nothing. Returns whether the walk reached the last bundle.",
                Op::Index { limit: 1024 },
            ),
            op(
                "List",
                "List a storage, or change what the one of this name is: its name, the label its program wrote into the place, the program that runs it, the halo node it runs on and the lane it answers on there. From then on it has every body no block reads, those held before too, and blocks are refused them. A place already listed under another name is refused, and so is the network's first storage while blocks of a program still read such bodies (Readers). The validators' vote alone.",
                Op::List {
                    storage: Storage {
                        name: "nas".into(),
                        label: LABEL,
                        program: "ducktape-industries/storage-folder".into(),
                        node: vec![0; 32],
                        lane: "ducktape-industries/storage-folder/bodies".into(),
                    },
                },
            ),
            op(
                "Unlist",
                "Take the storage of this name off the list: nothing asks it for a body any more and its copies count no more, so bodies that it alone has cannot be read until its place is listed again. Nothing it has is deleted. Read Stowage first: what validators let go of (gone) against what each other storage has. The validators' vote alone.",
                Op::Unlist { name: "nas".into() },
            ),
            op(
                "Copies",
                "Say how many listed storages must have a body before a validator deletes its own; 0, as a network begins, is never, and brings every deleted body back to the validators. The validators' vote alone.",
                Op::Copies { copies: 1 },
            ),
            op(
                "Stow",
                "The next page of the pass over what programs held before the network's first storage, as the validator's node found it: the blobs past after, which is where stowing in Storages stands, up to last (null for the end), at most 64, each with the kind and length of its body, that a holder says no block reads. Once a quorum of the validators said the same page, those bodies may be in storages alone. A current validator's node key, whose node sends it by itself.",
                Op::Stow {
                    page: Page {
                        after: None,
                        last: None,
                        kinds: 1,
                        blobs: vec![Unstowed {
                            id: blob(),
                            kind: "chunk".into(),
                            len: 1024,
                        }],
                    },
                },
            ),
            op(
                "Stand",
                "Why the storage of this label stopped taking and giving bodies, or null as it starts working. Only the program the storage is listed with.",
                Op::Stand {
                    label: LABEL,
                    stopped: Some("the disk is not mounted".into()),
                },
            ),
            op(
                "Offer",
                "Say that the sending program runs storages, under this title, so the storages screen offers it; null takes it back. A program alone.",
                Op::Offer {
                    title: Some("Folder".into()),
                },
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
                Query::Bundle { n: 12 },
            ),
            query(
                "Storages",
                "Every storage the network lists, each with what its program last said of how it does: null where it said nothing, else the block it said so and why it stopped, if it did. copies is how many storages must have a body before a validator deletes its own (0 for never), and stowing how far the pass over what was held before the first storage is (null where none was ever listed).",
                Query::Storages,
            ),
            query(
                "Stowed",
                "What the network keeps of each blob, at most 64 a query: its kind, its length, the block its custody began (since) and who holds it (Unread where no block reads it, Read where one does, Uploaded where only a bundle names it); null for a blob a block may read as any other.",
                Query::Stowed {
                    blobs: vec![blob()],
                },
            ),
            query(
                "Offers",
                "The programs that run storages, each with its title.",
                Query::Offers,
            ),
            query(
                "Stowage",
                "How the node that answers is with the bodies no block reads: here counts those on its disk, gone those that are not (deleted, or still on their way back), and storages what each storage told it that it has, with why it did not answer when last asked. Another validator may be further or less far.",
                Query::Stowage,
            ),
            query(
                "Readers",
                "The programs whose blocks read bodies every holder says no block reads, by the code each runs now. The network's first storage is not listed while there is one: update it to read them by a query or $reads.",
                Query::Readers,
            ),
        ]
    }
}

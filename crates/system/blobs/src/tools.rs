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
    const ABOUT: &'static str = "Where what is too large for an op waits until a program takes it over: a request's body, a program's code, a file's contents. Mostly another tool does this for you, and a document or picture somebody wants kept goes into files, never here. Reach for it to put something large by hand (the tool blob_put, or `ducktape blob put` in a command), to see whether an upload has arrived (Held), to end one that nobody uses, since it stays on every validator's disk until then, and when those disks fill up: the contents of files can lie in a folder or a bucket instead (Storages, Stowage). The guide has ## Put something large on the network, ## Let go of what you put and ## Keep large contents off the validators' disks.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Put",
                "Put a bundle of one or more blobs, each by id, framed length and kind (one word, such as program or chunk). It says what the network is to keep; the bytes come beside it, so send the entry an agent's blob_put answers as it is, and let `ducktape blob put` send it for a file. The framed length counts what the id is the hash of: the kind, a space, the content's length in decimal, a zero byte and then the content, so 5 bytes of kind part are 12. A bundle that names another length is never held. Returns the bundle's number, and its end comes once a quorum of the validators holds it or its putter lets it go; where they hold every blob of it already, it is held as it lands.",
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
                "A current validator's node key alone, whose node sends it by itself: its node holds every blob of bundle. The receipt that brings the validators' receipts to a quorum marks the bundle held from this height. A key that receipted it already is taken again only when validators left since and the receipts of those who stay are a quorum.",
                Op::Receipt { bundle: 0 },
            ),
            op(
                "Taken",
                "End your own uploads of blobs a program holds by now, which is the safe way to clean up: from then on the program alone keeps each, and one no program holds stays as it is. A bundle left naming nothing is deleted. Returns how many blobs left your bundles, 0 where no program holds any. Only the account that put a bundle ends it.",
                Op::Taken {
                    blobs: vec![blob()],
                },
            ),
            op(
                "Release",
                "Drop your own uploads of one kind for good, whether or not a program holds them: over your bundles numbered from up to but not including to. For one blob ask Held, which answers its bundle n and its kind, and release from n to n + 1. A blob nothing else holds is then dropped by every node, so leave kind program and chunk to Taken: running code or a file may stand on that upload alone. Only the account that put a bundle may, so for a person's ask them to sign. One op ends about a page of 1024 and returns released, how many it dropped, and next, the bundle to send as from to go on, or null once the range is walked.",
                Op::Release {
                    from: 12,
                    to: 13,
                    kind: "output".into(),
                },
            ),
            op(
                "Index",
                "Sent by itself as an upgrade walks: indexes the bundles recorded before blobs indexed each one as it was put, at most limit of them after the last this walk reached, so Release finds them. Any account may, and again after the end it changes nothing. Returns whether the walk reached the last bundle.",
                Op::Index { limit: 1024 },
            ),
            op(
                "List",
                "Have the network keep the contents of files in a storage too, or change what the one of this name is: its name, the label its program wrote into the place, the program that runs it, the computer it runs on and the lane it answers on there. From then on it takes every body no block reads, those held before too. Nothing is deleted from the validators until Copies says so. The validators' vote alone, asked through approvals with target vote and role blobs. Refused for a place already listed under another name, and for the network's first storage while blocks of a program still read such bodies (Readers).",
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
                "Take the storage of this name off the list: nothing asks it for a body any more and its copies count no more, so what it alone has can't be read until its place is listed again. Nothing it has is deleted. Before the last one, set Copies to 0 and wait until Stowage says nothing is gone. The validators' vote alone.",
                Op::Unlist { name: "nas".into() },
            ),
            op(
                "Copies",
                "Say how many listed storages must have a body before a validator deletes its own. 0, as a network begins, deletes nothing and brings every deleted body back to the validators. With 1 a file lies in one storage alone, and is lost with it. The validators' vote alone.",
                Op::Copies { copies: 1 },
            ),
            op(
                "Stow",
                "A current validator's node key alone, whose node sends it by itself: the next page of the pass over what programs held before the network's first storage, as that node found it: the blobs past after, which is where stowing in Storages stands, up to last (null for the end), at most 64, each with the kind and length of its body, that a holder says no block reads. Once a quorum of the validators said the same page, those bodies may be in storages alone.",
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
                "The program a storage is listed with alone: why the storage of this label stopped taking and giving bodies, or null as it starts working.",
                Op::Stand {
                    label: LABEL,
                    stopped: Some("the disk is not mounted".into()),
                },
            ),
            op(
                "Offer",
                "A program that runs storages alone, as itself: offer them under this title, so Nodes shows them; null takes it back.",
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
                "Whether an upload has arrived: the first bundle the validators hold that names the blob, with its framed length, its kind and the height it was held since. null while none is held, and for what the tool blob_put put, which a later op may name all the same.",
                Query::Held { blob: blob() },
            ),
            query(
                "Bundle",
                "One upload by its number: who put it and when, its blobs, and which validators hold it yet or since when a quorum does; null for no such bundle. For one that never arrives, the validators missing here are off or lack room.",
                Query::Bundle { n: 12 },
            ),
            query(
                "Storages",
                "The storages this network keeps contents in, each with whether it works: null where its program said nothing yet, else since which block, and why it stopped if it did. copies is how many must have a body before a validator deletes its own (0 for never), and stowing how far the pass over what was held before the first storage is (null where none was ever listed). Empty on a new network, whose validators keep everything.",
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
                "The programs that run storages here, each with its title: what a place for the contents of files can be, such as a folder on a computer or a bucket. The program's own words say how one is set up.",
                Query::Offers,
            ),
            query(
                "Stowage",
                "How much of what no block reads lies where, as the node that answers sees it: here counts what is on its disk, gone what is not (deleted, or still on its way back), and storages what each told it that it has, with why one did not answer. Another validator may be further or less far. Read it before Copies and Unlist.",
                Query::Stowage,
            ),
            query(
                "Readers",
                "The programs whose blocks still read contents that are to lie in storages, by the code each runs now. The network's first storage is not listed while there is one: that program is updated first.",
                Query::Readers,
            ),
        ]
    }
}

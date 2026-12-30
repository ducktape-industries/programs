//! What blobs tells an agent of its ops and queries. Both enums are blob's contract, defined in
//! the blob crate, so markers carry each variant's words and a working value of it.
use ::program::schema::Return;
use ::program::tools::{Described, Tool, example, of_role};

use crate::storage::{Label, Storage};
use crate::{Op, Query};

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

const LABEL: Label = [0; 32];

impl Described for Ops {
    const RETURNS: &'static [Return] = <crate::Contract as ::program::Interface>::RETURNS;
    const ABOUT: &'static str = "Where what is too large for an op waits until a program takes it over: a request's body, a program's code, a file's contents. Mostly another tool does this for you, and a document or picture somebody wants kept goes into files, never here. Reach for it to put something large by hand (the tool blob_put, or `ducktape blob put` in a command), to see whether an upload has arrived (Held), to end one that nobody uses, since it stays on every validator's disk until then, and when those disks fill up: the contents of files can lie in a folder or a bucket instead (Storages, Stowage). The guide has ## Put something large on the network, ## Let go of what you put and ## Keep large contents off the validators' disks.";

    fn tools() -> Vec<Tool> {
        vec![
            of_role::<blobs_role::Op>("Put"),
            of_role::<blobs_role::Op>("Receipt"),
            of_role::<blobs_role::Op>("Taken"),
            of_role::<blobs_role::Op>("Release"),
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
            of_role::<blobs_role::Op>("Stow"),
            of_role::<blobs_role::Op>("Stand"),
            of_role::<blobs_role::Op>("Offer"),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            of_role::<blobs_role::Query>("Held"),
            of_role::<blobs_role::Query>("Bundle"),
            of_role::<blobs_role::Query>("Storages"),
            of_role::<blobs_role::Query>("Stowed"),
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

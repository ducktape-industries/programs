//! What halo tells an agent of its ops and queries. Both enums are the halo role's, defined in
//! abi, so markers carry each variant's words and a working value of it.
use ::program::tools::{Described, Tool, example};

use crate::{Capability, Class, Code, Op, Query};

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
    answered(variant, variant, description, value)
}

fn answered(
    variant: &'static str,
    reply: &'static str,
    description: &'static str,
    value: Query,
) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply,
        deprecated: None,
    }
}

fn lane() -> String {
    "files".into()
}

fn node_key() -> Vec<u8> {
    vec![7; 32]
}

impl Described for Ops {
    const ABOUT: &'static str = "What every halo runs: the lanes halo carries (a name with a wire id, the class its streams are served at most, whether it is served and whether the founding pinned it), the nodes that list themselves by their own key with their owner, and the program code placed on each node with the capabilities it grants. A lane opens, changes or closes by the validators' vote or by the program its name is namespaced under; a node's owner decides what is placed on it.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Open",
                "List name, 1 to 64 printable ASCII bytes not listed yet, at the next id, served and not pinned. An id is handed out once, in order from 0, and the 256 a lane byte holds are all there are.",
                Op::Open {
                    name: lane(),
                    cap: Class::Member,
                },
            ),
            op(
                "Set",
                "Change a listed lane's cap and whether it is served; its id stays. A pinned lane is never paused.",
                Op::Set {
                    name: lane(),
                    cap: Class::Client,
                    enabled: true,
                },
            ),
            op(
                "Close",
                "Unlist a lane; its id is never handed out again. A pinned lane is never closed.",
                Op::Close { name: lane() },
            ),
            op(
                "Register",
                "List the signing key as a node and ask an account to own it, the one account that decides what runs on it once its Claim binds it; listed already, the owner stays until the asked account claims it, and it keeps its since.",
                Op::Register { owner: 15 },
            ),
            op(
                "Leave",
                "Unlist the signing key; refused while any placement is still on it.",
                Op::Leave,
            ),
            op(
                "Place",
                "Place a program's halo code (a blob of kind program) on a listed node, with the capabilities it may use there, optionally the folder on that computer its process and workdir act in (a scratch folder of its own if none), and, where it grants listen, the ports its residents bind (each tcp or udp, none held by another placement on that node). Only the node's owner or the validators' vote places.",
                Op::Place {
                    node: node_key(),
                    program: "compute".into(),
                    code: abi::BlobId::Sha256([0; 32]),
                    grants: vec![Capability::Process, Capability::Workdir, Capability::Submit],
                    folder: Some("/home/me/work".into()),
                    listen: vec![],
                },
            ),
            op(
                "Unplace",
                "Take a placement away: its node's owner, the node's own key or the validators' vote.",
                Op::Unplace { id: 0 },
            ),
            op(
                "Code",
                "Set the halo code a program's placements run now and the capabilities it needs, or clear it: the validators' vote only. A founded network starts with what its founding packed.",
                Op::Code {
                    program: "compute".into(),
                    code: Some(Code {
                        code: abi::BlobId::Sha256([0; 32]),
                        len: 0,
                        grants: vec![Capability::Process, Capability::Workdir, Capability::Submit],
                    }),
                },
            ),
            op(
                "Claim",
                "Own a node whose Register asks your account: you alone then place on it. A new owner's Claim is refused while the node still holds placements; its own key unplaces them first.",
                Op::Claim { node: node_key() },
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            query(
                "Lanes",
                "Every listed lane, in id order: its name, id, cap, whether it is served and pinned, and the block that opened it.",
                Query::Lanes,
            ),
            query(
                "Lane",
                "One lane by name, or null when none is listed under it.",
                Query::Lane { name: lane() },
            ),
            query(
                "Nodes",
                "Listed nodes in key order after a key, at most limit (100 if omitted), with next to read on.",
                Query::Nodes {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Node",
                "One node by key, or null.",
                Query::Node { key: node_key() },
            ),
            query(
                "Placements",
                "The placements on one node in id order after an id, at most limit (100 if omitted), with next to read on.",
                Query::Placements {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Placement",
                "One placement by id, or null.",
                Query::Placement { id: 0 },
            ),
            answered(
                "NodesOf",
                "Nodes",
                "The nodes one account owns, in key order after a key, at most limit (100 if omitted), with next to read on.",
                Query::NodesOf {
                    owner: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Code",
                "The halo code a program's placements run now, with the capabilities it needs, or null: what to place on a node for it.",
                Query::Code {
                    program: "compute".into(),
                },
            ),
            query(
                "Listening",
                "The ports a placement binds, as its Place granted them; none where it grants no listen.",
                Query::Listening { id: 0 },
            ),
        ]
    }
}

//! What halo tells an agent of its ops and queries. Both enums are the halo role's, defined in
//! abi, so markers carry each variant's words and a working value of it.
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example};

use crate::{Capability, Class, Code, Grants, Migrated, Op, Query, Terms};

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
    const RETURNS: &'static [Return] = &[returns::<Vec<Migrated>>("Migrate")];
    const ABOUT: &'static str = "What every halo runs: the lanes halo carries (a name with a wire id, the class its streams are served at most, whether it is served and whether the founding pinned it), the nodes that list themselves by their own key with the grants each one's computer accepts, and the slots the network places on them, each running its program's code as the validators' vote approved it, with its grants. A lane opens, changes or closes by the validators' vote or by the program its name is namespaced under; the placement ACL or the vote decides what runs where, and a node's owner is only the record of who admitted it.";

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
                "List the signing key as a node and ask an account to claim it, the record of who admitted the machine; listed already, the owner stays until the asked account claims it, and it keeps its since.",
                Op::Register { owner: 15 },
            ),
            op(
                "Leave",
                "Unlist the signing key with the slots on it and their ports, a page of slots at a time: while more remain it stays listed, and Leave again goes on.",
                Op::Leave,
            ),
            op(
                "Unplace",
                "Take a slot away, with its terms and ports: the placement ACL, the node's own key or the validators' vote.",
                Op::Unplace { id: 0 },
            ),
            op(
                "Code",
                "Set the halo code every slot of a program runs and the capabilities it needs, or clear it: the validators' vote only. Refused when the network's blobs do not hold the code as a program blob, or while a computer it runs on accepts none of a grant it adds (naming each such node); clearing it is refused while it still runs anywhere. A founded network starts with what its founding packed.",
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
                "Claim a node whose Register asks your account, as the record of who admitted it; its slots stay, since they are the network's.",
                Op::Claim { node: node_key() },
            ),
            op(
                "PlaceOn",
                "Run a program's approved halo code on a listed node: the placement ACL or the validators' vote. Optionally one folder name under the node's own root that its process and workdir act in (the program's name if none). Refused when no code is approved for the program, when the network's blobs do not hold that code as a program blob (no node could load it), or when the node's computer accepts none of a grant that code needs. A second PlaceOn of the same program on that node keeps its id and terms.",
                Op::PlaceOn {
                    node: node_key(),
                    program: "compute".into(),
                    folder: None,
                },
            ),
            op(
                "Placers",
                "Name the ownership policy whose admitted accounts place, unplace and rule terms beside the validators' vote (the placement ACL), or none: the validators' vote only.",
                Op::Placers { policy: Some(150) },
            ),
            op(
                "Terms",
                "Rule one slot's terms, or clear them: the labels a want names it by, whether it takes only wants naming one of them (reserved), and the accounts that may call it (anyone when none). The placement ACL or the validators' vote.",
                Op::Terms {
                    id: 0,
                    terms: Some(Terms {
                        labels: vec!["trusted".into()],
                        reserved: false,
                        callers: None,
                    }),
                },
            ),
            op(
                "Migrate",
                "Move at most limit placements kept in the old shape to slots: one whose program's approved code needs no grant it was not given and its computer accepts keeps its id, folder, ports, terms and maker and runs that code; any other is taken away, for the placement ACL or the vote to place again knowingly. Until it moves, a placement reads and is placed, ruled and taken away as a slot running the code it ran. Answers what it did with each (Same, Recoded from the code it ran, or Unplaced and why), empty once none remain. Once none remain it also gives each program with approved code and no grants row a row with that code's grants, at most limit a call, and never writes over a row that exists. Anyone.",
                Op::Migrate { limit: 100 },
            ),
            op(
                "Optional",
                "Name the grants a program's halo code is handed beyond the ones its Code needs, on each node whose computer accepts them, or none to clear them: the validators' vote only. A node that accepts none of them still runs the code with its own grants.",
                Op::Optional {
                    program: "workspace".into(),
                    grants: vec![Capability::Screen, Capability::Input],
                },
            ),
            op(
                "Grants",
                "Set a program's grants row, or none to clear it: the grants its node code is handed and the other programs, by name, its node signature may reach besides its own. The validators' vote only. A node runs a slot only while its program has a row, and a computer the program runs on must accept every grant named. Clearing is refused while the program still runs in a slot.",
                Op::Grants {
                    program: "compute".into(),
                    grants: Some(Grants {
                        grants: vec![Capability::Process, Capability::Submit],
                        targets: vec!["blobs".into()],
                    }),
                },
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
                "The slots on one node in id order after an id, each with its program's approved code and grants, at most limit (100 if omitted), with next to read on.",
                Query::Placements {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Placement",
                "One slot by id with its program's approved code and grants, or null.",
                Query::Placement { id: 0 },
            ),
            query(
                "Terms",
                "One slot's terms as the placement ACL ruled them, or null: none ruled.",
                Query::Terms { id: 0 },
            ),
            query(
                "Machine",
                "The grants a node's computer accepts as it told them, or null: it told none, and accepts every grant but screen and input.",
                Query::Machine { key: node_key() },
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
                "The halo code every slot of a program runs now, with the capabilities it needs, or null.",
                Query::Code {
                    program: "compute".into(),
                },
            ),
            query(
                "Codes",
                "The approved halo codes, each a program with its code and the capabilities it needs, in key order after a program, at most limit (100 if omitted), with next to read on.",
                Query::Codes {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Optional",
                "The grants a program's halo code is handed beyond its own on each node that accepts them, empty when the vote named none.",
                Query::Optional {
                    program: "workspace".into(),
                },
            ),
            query(
                "Grants",
                "A program's grants row: the grants its node code is handed and the other programs its node signature may reach, or none when the vote set none.",
                Query::Grants {
                    program: "compute".into(),
                },
            ),
        ]
    }
}

//! What crosspond tells an agent of its ops and queries. Its Op and Query are the crosspond role's,
//! defined in abi, so markers carry each variant's words and a working value of it.
use ::program::tools::{Described, Tool, example};

use crate::{
    Acked, CertificateKind, ChannelId, Foreign, Header, Holder, NetworkId, Op, Query, StateProof,
};

pub(crate) struct Ops;

pub(crate) struct Queries;

const NETWORK: NetworkId = [7; 32];

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
    }
}

fn query(variant: &'static str, description: &'static str, value: Query) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: variant,
    }
}

fn validators() -> Vec<Vec<u8>> {
    vec![vec![1; 32], vec![2; 32]]
}

impl Described for Ops {
    const ABOUT: &'static str = "Links this network to other ducktape networks, so an account here can run an op on a program there and an account there can run one here: one row per link, the packets this network owes each link, the receipts of the packets it took, and a light client of each linked network that checks every packet delivered from it before it runs.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Open",
                "Link this network to another, by its id (the digest of its genesis block), its name (the one its validators sign under), its epoch length in blocks, and the epoch, certificate kind and validator keys trusted from now on. The one kind is Ed25519SimplexFinalize: ed25519 signatures over `<name>_FINALIZE` in a simplex finalization certificate. The validators' vote, or the holder it named (Hold); refused already_exists for a network linked and open, and invalid_input for an empty or doubled validator set or an epoch of no blocks. On a closed link it opens the link again from the trust given, holding no header, and keeps its sequence numbers, the packets it owes and the receipts it holds.",
                Op::Open {
                    network: NETWORK,
                    name: "othernet".into(),
                    epoch_length: 64,
                    epoch: 0,
                    kind: CertificateKind::Ed25519SimplexFinalize,
                    validators: validators(),
                },
            ),
            op(
                "Repin",
                "Trust this validator set, signing with this certificate kind, at this epoch of a linked network from now on, for a link whose headers stall because that network's set changed too much. The validators' vote, or the holder it named.",
                Op::Repin {
                    network: NETWORK,
                    epoch: 3,
                    kind: CertificateKind::Ed25519SimplexFinalize,
                    validators: validators(),
                },
            ),
            op(
                "Close",
                "Close a link: it takes no send, header or delivery until an Open opens it again. The validators' vote, or the holder it named.",
                Op::Close { network: NETWORK },
            ),
            op(
                "Port",
                "Set the networks whose packets may run on the program bound to role here, kept sorted and once each; an empty from closes the port. The validators' vote, or the holder it named.",
                Op::Port {
                    role: "chat".into(),
                    from: vec![NETWORK],
                },
            ),
            op(
                "Send",
                "Send op, the borsh of an op of the program bound to port on the network to, as the sending account: it runs there as this account of this network, unless deadline (unix ms) passes first. Any account, as itself; a user of another network is refused. Refused capacity for a packet larger than the link takes. Returns the packet's sequence number, which Status follows.",
                Op::Send {
                    to: NETWORK,
                    port: "chat".into(),
                    op: vec![24, 0],
                    deadline: None,
                },
            ),
            op(
                "SendFor",
                "Send as Send does, for one of the accounts of the program bound to the port role here; the packet names that program as via. That program alone. Returns the packet's sequence number.",
                Op::SendFor {
                    to: NETWORK,
                    port: "chat".into(),
                    op: vec![24, 0],
                    deadline: None,
                    account: 18,
                },
            ),
            op(
                "Header",
                "Move a link's trust to a later epoch of the other network, by the first block of that epoch, its validators' finalization of the certificate kind the link trusts, the roots it settles and the validator set its state records, with that record's proof. Anyone; the light client's checks decide, and a header signed by a third or less of the set the link trusts is not_yet. A kind this network's crosspond does not name does not decode.",
                Op::Header {
                    from: NETWORK,
                    header: Header {
                        kind: CertificateKind::Ed25519SimplexFinalize,
                        block: Vec::new(),
                        certificate: Vec::new(),
                        roots: Vec::new(),
                        validators: validators(),
                        validators_proof: StateProof {
                            location: 0,
                            proof: Vec::new(),
                        },
                    },
                },
            ),
            op(
                "DeliverProven",
                "Deliver packets another network committed, each with its proof at the epoch of the header the link holds, in rising sequence order, with low: the other network's low-water row for this network and its proof under the same header, or null. Each next packet expected runs on the program bound to its port as the foreign user that sent it. A proven n prunes the receipts below it whose result is written, once the link was proven no higher n. Anyone; a proof that does not hold refuses the frame, which may carry no packets.",
                Op::DeliverProven {
                    from: NETWORK,
                    epoch: 3,
                    low: None,
                    packets: Vec::new(),
                },
            ),
            op(
                "Hold",
                "Name who, beside the validators' vote, sends Open, Repin, Close and Port: Vote (the vote alone), one Account, or any of several Accounts. The validators' vote alone, which can always name another holder; a list of no accounts is refused invalid_input.",
                Op::Hold {
                    holder: Holder::Account(17),
                },
            ),
            op(
                "Acked",
                "Take the other network's acks of packets this network owes it: its settled rows, each taken only with an op proof under that network's crosspond root at the epoch of a header the link holds or the acks carry, and only for the very packet still owed; it then leaves the outbox and its status is Done with the other network's result. An ack or header that does not hold refuses the whole frame. Anyone; the proofs decide.",
                Op::Acked {
                    from: NETWORK,
                    acked: Acked {
                        epoch: 3,
                        header: None,
                        acks: Vec::new(),
                    },
                },
            ),
            op(
                "Bind",
                "Bind a port to the program that sends this, which then opens channels from it and takes the channels other networks open to it. callback is the bytes crosspond puts before each Callback's borsh, so it reads as one of that program's ops. Any program, for itself, except that a port named like a role binds only to the program that fills the role (unauthorized otherwise); refused already_exists for a port bound to another program, and the program a port is bound to binds it again with another callback.",
                Op::Bind {
                    port: "chat".into(),
                    callback: vec![40],
                },
            ),
            op(
                "OpenChannel",
                "Open channel number of port to to_port on a linked network. account null sends as the program's own account; an account names one of this network's accounts, which only the program filling the role named like port may do, as with SendFor. The channel is named the same on both networks by this network's id, port and number. It takes Transmit at once; the other network's program bound to to_port takes or refuses it, and crosspond tells this port's program Opened. The program port is bound to alone; refused already_exists for a number the port opened already. Returns the Open packet's sequence number.",
                Op::OpenChannel {
                    port: "chat".into(),
                    number: 1,
                    to: NETWORK,
                    to_port: "chat".into(),
                    account: Some(18),
                },
            ),
            op(
                "Transmit",
                "Send data on a channel by deadline (a block time) or with none, as OpenChannel names its account. The other network's program bound to the channel's port gets it as Recv, as that account, and its output is the ack; this port's program gets Ack, or Timeout when the packet arrived past its deadline. The program the channel's port here is bound to alone; refused wrong_state on a refused channel. Returns the packet's sequence number.",
                Op::Transmit {
                    channel: ChannelId {
                        opener: NETWORK,
                        port: "chat".into(),
                        number: 1,
                    },
                    data: vec![1, 2],
                    deadline: None,
                    account: Some(18),
                },
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            query(
                "Link",
                "A link's row: the other network's name and epoch length, the epoch trusted and the header held, the next sequence numbers in and out, why an earlier build's scheduled relay last failed (no op writes it now), whether it is closed, and the validator set it trusts; null for a network not linked.",
                Query::Link { network: NETWORK },
            ),
            query(
                "Outbound",
                "The packets this network owes to a network, after a sequence number, in order.",
                Query::Outbound {
                    to: NETWORK,
                    after: 0,
                },
            ),
            query(
                "Receipts",
                "The receipts kept for packets taken from a network, after a sequence number, in order; a receipt whose run has not replied holds no result.",
                Query::Receipts {
                    from: NETWORK,
                    after: 0,
                },
            ),
            query(
                "Status",
                "A sent packet's status: Pending, Refused with the reason, or Done with the other network's result; null for none.",
                Query::Status {
                    to: NETWORK,
                    seq: 1,
                },
            ),
            query(
                "Ports",
                "Each open port, by role, and the networks it takes packets from.",
                Query::Ports,
            ),
            query(
                "Name",
                "The name last heard for a user of another network; null while none was heard.",
                Query::Name(Foreign {
                    network: NETWORK,
                    account: 18,
                }),
            ),
            query(
                "Named",
                "The accounts of a network last heard under a name.",
                Query::Named {
                    network: NETWORK,
                    name: "alice".into(),
                },
            ),
            query(
                "Home",
                "This network's id, the digest of its genesis block.",
                Query::Home,
            ),
            query(
                "Linked",
                "The ids of every link whose last Open named it so, closed links too.",
                Query::Linked {
                    name: "othernet".into(),
                },
            ),
            query(
                "Holder",
                "Who, beside the validators' vote, opens, repins and closes links and sets ports: Vote until a Hold names another.",
                Query::Holder,
            ),
            query(
                "Alias",
                "The user of another network an account number here stands for, as Foreign::alias names it; null until a packet of theirs was taken.",
                Query::Alias(
                    Foreign {
                        network: NETWORK,
                        account: 18,
                    }
                    .alias(),
                ),
            ),
            query(
                "Channel",
                "A channel's row: this network's port, the other network and its port, and its state (Opening, Accepting, Open or Refused with the refusal); null for a channel this network holds none of.",
                Query::Channel(ChannelId {
                    opener: NETWORK,
                    port: "chat".into(),
                    number: 1,
                }),
            ),
            query(
                "Bound",
                "The program a port is bound to and its callback bytes; null for a port no program bound.",
                Query::Bound {
                    port: "chat".into(),
                },
            ),
        ]
    }
}

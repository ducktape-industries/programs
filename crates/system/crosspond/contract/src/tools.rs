//! What crosspond tells an agent of its ops and queries. Its Op and Query are the crosspond role's,
//! defined in abi, so markers carry each variant's words and a working value of it.
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example};

use awaits_contract::{CallBrought, CallCame, WorkEnd};

use crate::{
    Acked, Beginning, CertificateKind, Door, Header, Holder, LinkId, NetworkId, Op, Query,
    READS_CARDS, Relay, StandingRow, StateProof, Tried, Way,
};

pub const ENDS: &str = "\
    Open at_once\nRepin at_once\nClose at_once\nPort at_once\nSend later\n\
    SendFor later\nHeader at_once\nDeliverProven at_once\nHold at_once\n\
    Acked at_once\nRelays at_once\nJoin at_once\nHalos at_once\nDoor at_once\n\
    Confirm at_once\nGenesis at_once\nLink at_once\nIntroduce at_once\nConnect later\n\
    DiscoveryFailed at_once\nDiscovered at_once\nSendAbout later\nRows at_once\n\
    ServeRows at_once\nCarryOn at_once\nDeliverCarded at_once\nPeerReads at_once\n\
    DeliverPictures at_once\nSpoken at_once\nHeard at_once\nOffer at_once\n\
    Withdraw at_once\nRequest later\nClaim at_once\nServe at_once\nReceived at_once\n\
    Failed at_once\nCancel at_once\nSaid at_once\nUnspoken at_once\nPeriod at_once\n\
    Meet at_once\nMeets at_once\nReported at_once\nWritten at_once\nLetters at_once\n\
    Learn at_once\nRecorded at_once\nUnrecorded at_once\nStands at_once\nStand at_once\n\
    Stuck at_once\nClosed at_once\nEnd at_once\nTold at_once\nLater at_once\n\
    Settle at_once\nWatch at_once\nBringCard at_once\nBringCards at_once\n\
    Run at_once\nEnded at_once\nJoinFounded at_once\n\
    Wrote at_once\nReach later\nSeek at_once\nCloseAll at_once\n";

pub struct Ops;

pub struct Queries;

const NETWORK: NetworkId = [7; 32];
const LINK: LinkId = 2;

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

/// An op this build refuses, kept because the letters between linked networks carry the whole of
/// `Op`, whose layout only ever grows at its end.
fn refused(variant: &'static str, why: &'static str) -> Tool {
    Tool {
        variant,
        description: "Refused wrong_state.",
        example: None,
        reply: "",
        deprecated: Some(why),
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

fn answered_as(
    reply: &'static str,
    variant: &'static str,
    description: &'static str,
    value: Query,
) -> Tool {
    Tool {
        reply,
        ..query(variant, description, value)
    }
}

fn validators() -> Vec<Vec<u8>> {
    vec![vec![1; 32], vec![2; 32]]
}

fn proof() -> StateProof {
    StateProof {
        location: 0,
        proof: Vec::new(),
    }
}

fn header() -> Header {
    Header {
        kind: CertificateKind::Ed25519SimplexFinalize,
        block: Vec::new(),
        certificate: Vec::new(),
        roots: Vec::new(),
        roots_proof: Vec::new(),
        validators: validators(),
        validators_proof: proof(),
    }
}

fn rows(rows: Vec<crate::Row>) -> crate::Rows {
    crate::Rows {
        height: 3,
        header: None,
        rows,
    }
}

impl Described for Ops {
    const RETURNS: &'static [Return] = &[
        returns::<LinkId>("Open"),
        returns::<u64>("Send"),
        returns::<u64>("SendFor"),
        returns::<u64>("SendAbout"),
        returns::<LinkId>("Join"),
        returns::<LinkId>("JoinFounded"),
        returns::<LinkId>("Link"),
        returns::<u64>("Request"),
        returns::<Tried>("Seek"),
    ];
    const ABOUT: &'static str = "How this network works with other ducktape networks: link to one, run an op on a program there, or let accounts there act here. The room where the people of both networks talk is a pond, which chat's open_pond opens over a link. Who decides which networks this one is linked with is Holder's to say and Hold's to change, not a write list: the validators' vote, until Hold names someone who then decides without one. Links this network to other ducktape networks, so an account here can run an op on a program there and an account there can run one here: one row per link, each named by a handle of this network's own (its LinkId) and knowing the other end's handle once confirmed, the packets this network owes each link, the receipts of the packets it took, and a light client of each linked network that checks every packet delivered from it before it runs.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Open",
                "Open a new link to another network, by its id (the digest of its genesis block, a label), its name (the one its validators sign under), its epoch length in blocks, and the epoch, certificate kind and validator keys trusted from now on; peer is the other end's link when it opened first (the Try step), or null (the Init step, which a Confirm then completes). The one kind is Ed25519SimplexFinalize: ed25519 signatures over `<name>_FINALIZE` in a simplex finalization certificate. Every Open is a new link with a new handle, even to a network already linked; refused already_exists for a peer that network paired with a link here before, open or closed, so no packet of it runs twice. Its Opened row names the network, the peer and the hash of the validators it pins, for the other end to prove. The validators' vote, or the holder it named (Hold); invalid_input for an empty or doubled validator set or an epoch of no blocks. Returns the link's handle. Nothing crosses it yet: Relays, Port and the other network's own side come after, in the order the guide's section `## Linking with another network` gives, with what to ask the people there for.",
                Op::Open {
                    network: NETWORK,
                    name: "othernet".into(),
                    epoch_length: 64,
                    epoch: 0,
                    kind: CertificateKind::Ed25519SimplexFinalize,
                    validators: validators(),
                    peer: None,
                },
            ),
            op(
                "Repin",
                "Trust this validator set, signing with this certificate kind, at this epoch of a link's network from now on, for a link whose headers stall because that network's set changed too much. The validators' vote, or the holder it named.",
                Op::Repin {
                    link: LINK,
                    epoch: 3,
                    kind: CertificateKind::Ed25519SimplexFinalize,
                    validators: validators(),
                },
            ),
            op(
                "Close",
                "Close a link for good: it takes no send, header or delivery again, and a later Open makes a new link. It ends all the link holds, a page a block until nothing is left (End): each packet it owes leaves the outbox with status Closed, and a SendFor's told op goes to its program with a Delivery refused wrong_state. The validators' vote, or the holder it named.",
                Op::Close { link: LINK },
            ),
            op(
                "CloseAll",
                "Close every link this network has, as Close does each, and let no new one come by itself: what a network that is about to end does, so that no other network goes on waiting for it. The Door shuts and a link Reach is still opening is given up at once; the open links close one a block, the first with this op, and crosspond books the rest itself. Each other end hears it from this network's halos and closes its own: Untold lists the links whose other end has yet to, so keep a computer that runs crosspond up until it is empty. With no link open it shuts the Door alone. A link opened before the last one is closed closes with them; one opened after that stays open. The validators' vote, or the holder it named.",
                Op::CloseAll,
            ),
            op(
                "Port",
                "Set the links whose packets may run on the program bound to role here, kept sorted and once each; from is the whole list, so read Ported first and keep the links it names; an empty from closes the port. A protocol role whose program takes it from every link (EveryLink) needs no port, and one that would shut a link out of it is refused wrong_state: only other code or another program in the role does that. The validators' vote, or the holder it named.",
                Op::Port {
                    role: "chat".into(),
                    from: vec![LINK],
                },
            ),
            op(
                "Send",
                "Send op, the borsh of an op of the program bound to port on the other end of link to, as the sending account: it runs there as the account that network issues this account over that link, unless deadline (unix ms) passes first. Any account, as itself; refused not_yet on a link not confirmed yet, capacity for a packet larger than the link takes. Returns the packet's sequence number, which Status follows. It ends with what the op came to there: its answer or refusal, the end the program there says later where the answer is not one and both networks carry ends, or the link closing first.",
                Op::Send {
                    to: LINK,
                    port: "chat".into(),
                    op: vec![24, 0],
                    deadline: None,
                },
            ),
            op(
                "SendFor",
                "Send as Send does, for one of the accounts of the program bound to the port role here; the packet names that role as via. told, when given, is the start of an op of that program: once the packet's ack lands, or a Close of its link ends it, crosspond sends it there with the borsh of a Delivery { to, seq, result } appended. That program alone. Returns the packet's sequence number, and ends as Send does.",
                Op::SendFor {
                    to: LINK,
                    port: "chat".into(),
                    op: vec![24, 0],
                    deadline: None,
                    account: 18,
                    told: None,
                },
            ),
            op(
                "Header",
                "Move a link's header to a later block of the other network and its trust to that block's epoch, by any block its validators finalized, their finalization of the certificate kind the link trusts, the roots it settles and the validator set its state records, with that record's proof. Any account, or a node an account claimed; the light client's checks decide, and a header signed by a third or less of the set the link trusts is not_yet; one proving an earlier height than the header held is stale, and the one it holds again changes nothing. A kind this network's crosspond does not name does not decode.",
                Op::Header {
                    link: LINK,
                    header: header(),
                },
            ),
            op(
                "DeliverProven",
                "Deliver packets the other end of a confirmed link committed to it, each with its proof under the crosspond root at the height the height field carries: the root of the header the link holds, or of the header the frame carries, which is checked as Header checks one and moves the link only when it proves a later height; in rising sequence order, with low: the other end's low-water row for its link and its proof under the same header, or null. Each next packet expected runs on the program bound to its port, acting as the account identity issues its sender over this link. A proven n prunes the receipts below it whose result is written, once the link was proven no higher n. Any account, or a node an account claimed; a proof that does not hold refuses the frame, which may carry no packets.",
                Op::DeliverProven {
                    link: LINK,
                    height: 3,
                    header: None,
                    low: None,
                    packets: Vec::new(),
                },
            ),
            op(
                "Hold",
                "Name who decides, without a vote each time, which networks this one is linked with: who, beside the validators' vote, sends Open, Repin, Close, CloseAll, Port, Relays, Halos and Door: Vote (the vote alone), one Account, or any of several Accounts. The validators' vote alone, which can always name another holder; a list of no accounts is refused invalid_input.",
                Op::Hold {
                    holder: Holder::Account(17),
                },
            ),
            op(
                "Acked",
                "Take the other end's acks of packets this network owes over a link: its settled rows, each taken only with an op proof under that network's crosspond root at the height a header the link holds or the acks carry proves (the height field carries it), and only for the very packet still owed; it then leaves the outbox and its status is Done with the other network's result. An ack or header that does not hold refuses the whole frame. Any account, or a node an account claimed; the proofs decide.",
                Op::Acked {
                    link: LINK,
                    acked: Acked {
                        height: 3,
                        header: None,
                        acks: Vec::new(),
                    },
                },
            ),
            op(
                "Relays",
                "Name the other network's halos for a link, each by its node key and the halo address it is reached at (empty for one reached by a punch, through the coordinators its network meets at): this network's relay opens its stream to one of them, and takes streams for the link only from them. Sorted, once each by key; an empty list removes them. The validators' vote, or the holder it named.",
                Op::Relays {
                    link: LINK,
                    relays: vec![Relay {
                        key: vec![3; 32],
                        at: "relay.othernet.example:9100".into(),
                    }],
                },
            ),
            op(
                "Join",
                "Open a new link here on the other network's own proof, with no vote, while the Door is set (the Try step): network must be the genesis digest of name (the name its validators sign under) at its genesis time (unix ms), as it is for a network founded before its genesis block said what it began with (any other sends JoinFounded); header is checked as Header checks one, under the validators it carries; opened proves, under that header's crosspond root, the Opened row of the other network's link peer: open to this network, with no peer yet, pinning the hash of this network's own validators; and halos_proof that the other network's Halos row holds exactly halos, none fewer than one. The new link trusts that header's epoch and validators, knows peer as its other end, takes packets for the Door's roles and names those halos as its Relays; the Door's welcome, if any, then goes to the program filling its role with the new link's handle appended, a refusal there absorbed. A Join never blocks another: a twin of a network is another link. Any account, or a node an account claimed; refused wrong_state while the Door is shut, already_exists for a peer that network paired with a link here before, invalid_input for a proof that does not hold. Returns the link's handle.",
                Op::Join {
                    network: NETWORK,
                    name: "othernet".into(),
                    genesis: 1_790_000_000_000,
                    epoch_length: 64,
                    header: header(),
                    peer: 5,
                    opened: proof(),
                    halos: vec![Relay {
                        key: vec![3; 32],
                        at: "relay.othernet.example:9100".into(),
                    }],
                    halos_proof: proof(),
                },
            ),
            op(
                "JoinFounded",
                "Open a new link here as Join does, for a network whose genesis block says what it began with, so its id is made from that too: beginning is the protocol version and the consensus epoch length it was founded with and, from version 21, the validators it was founded with, and network must be the digest of the genesis block that beginning, name and the genesis time make. From version 21 the new link trusts those first validators and header must follow from them, so no other network joins under its id: links are the headers that hand over from them to the validators that sign header, oldest first, and none while enough of the first ones still sign it. Before version 21 beginning.validators and links are empty and header is checked under the validators it carries, as a Join's is. A network's relay sends this by itself once its link has the other end's relays. opened, halos, halos_proof, what the new link takes, the Door's welcome, who may send it, the refusals and the answer are Join's.",
                Op::JoinFounded {
                    network: NETWORK,
                    name: "othernet".into(),
                    genesis: 1_790_000_000_000,
                    beginning: Beginning {
                        version: 21,
                        epoch_length: 64,
                        validators: vec![vec![4; 32]],
                    },
                    links: Vec::new(),
                    header: header(),
                    peer: 5,
                    opened: proof(),
                    halos: vec![Relay {
                        key: vec![3; 32],
                        at: "relay.othernet.example:9100".into(),
                    }],
                    halos_proof: proof(),
                },
            ),
            op(
                "Halos",
                "Name the halos that may speak for this network on its links, each by its node key and the halo address it is reached at (empty for one reached only by a punch). A named halo speaks while halo's placements say it runs crosspond, and stops when it does not; Hosts lists both facts. Running crosspond is not enough to be one: a halo that speaks can end this network's fetches and stop a link's letters. Linked networks learn the ones that speak and reach this network there. Sorted, once each by key. The validators' vote, or the holder it named.",
                Op::Halos {
                    halos: vec![Relay {
                        key: vec![3; 32],
                        at: "halo.thisnet.example:9100".into(),
                    }],
                },
            ),
            op(
                "Door",
                "Set the door: the roles a network that joins on its own proof (Join) is ported to, kept sorted and once each, and an optional welcome: the start of an op of the program filling welcome.role, which crosspond sends it, as crosspond, with the new link's handle appended once a Join is admitted. null shuts the door, and Join is refused while it is shut. A link that joined keeps the roles it joined with. The validators' vote, or the holder it named.",
                Op::Door {
                    door: Some(Door {
                        roles: vec!["chat".into()],
                        welcome: None,
                    }),
                },
            ),
            op(
                "Confirm",
                "Complete a link this network opened with no peer (the Ack step): header is checked under the validators the link trusts, and opened proves, under its crosspond root, the Opened row of the other network's link peer: open to this network, naming this link as its peer, pinning the hash of this network's own validators. The link then knows peer as its other end and sends. Any account, or a node an account claimed, usually the relay; already_exists for a link confirmed already or a peer paired here before, invalid_input for a proof that does not hold.",
                Op::Confirm {
                    link: LINK,
                    peer: 5,
                    header: header(),
                    opened: proof(),
                },
            ),
            op(
                "Genesis",
                "Keep this network's genesis for its relay's Join, on a network whose crosspond came after its founding and so holds none: time is the network's genesis time, as `ducktape status` shows it, which must give this network's own id, from its name alone or with what valset records it began with; epoch_length is its consensus epoch length, which consensus keeps. Sent again with the same time, it replaces the epoch length. The validators' vote, or the holder it named; invalid_input for a time that is not this network's or an epoch of no blocks.",
                Op::Genesis {
                    time: 1_793_681_541_919,
                    epoch_length: 64,
                },
            ),
            op(
                "Link",
                "Open the link to a network this network's founding offered (Offered lists them), exactly as an anchored link opens at founding: a link with no peer that trusts the offered epoch and validators, the offered relays as its Relays, and the offered roles ported to it. The offer stays. The validators' vote, or the holder it named (Hold); not_found for a network no offer names, already_exists while a link to that network is open (To lists it and it is not closed). Returns the link's handle.",
                Op::Link { network: NETWORK },
            ),
            op(
                "Reach",
                "Link this network with one its founding offered (Offered lists them) without anybody copying a key or an address: crosspond asks that network's public node at origin, over the public web (egress's service http), who speaks for it now and where they meet, and opens the link as Link does once that is proven under a header the offered network's own validators signed. The node at origin is trusted with nothing. The validators' vote, or the holder it named (Hold); not_found for a network no offer names, already_exists while a link to it is open. It ends once the link is open, or with why the try opened none, which Reaching keeps; Seek tries again.",
                Op::Reach {
                    network: NETWORK,
                    origin: "https://pond.example".into(),
                },
            ),
            op(
                "Seek",
                "Try again to open a link Reach was sent for: asks the same public node once more. Any account, or a node an account claimed, since the vote for the link stands until it is open. Returns the link's handle, or why this try opened none; not_found where no link is being opened to that network.",
                Op::Seek { network: NETWORK },
            ),
            refused(
                "Introduce",
                "An earlier build prepared here a link an agent then asked its founder for. The validators' vote opens it with Reach.",
            ),
            refused(
                "Connect",
                "An earlier build had the relay fetch the other network's halos here, once its founder had granted it the public web. Reach asks through egress, so the relay needs no such grant.",
            ),
            refused(
                "DiscoveryFailed",
                "An earlier build's relay told here why it could not fetch the other network's halos. Reaching keeps why a try opened no link.",
            ),
            refused(
                "Discovered",
                "An earlier build's relay brought the other network's halos here. Reach fetches and proves them itself.",
            ),
            op(
                "SendAbout",
                "Send as SendFor does, carrying the cards (name, picture, what the account is, when its card changed) of the sending account and then of each account of about, in that order, as many as one relay frame to that network takes beside the packet; accounts of other networks are skipped. The cards are committed beside every packet; they ride to a network whose crosspond proved it reads them (PeerReads), and to any other the packet goes as SendFor sends it. The program bound to the port role alone. Returns the packet's sequence number, and ends as Send does.",
                Op::SendAbout {
                    to: LINK,
                    port: "chat".into(),
                    op: vec![24, 0],
                    deadline: None,
                    account: 18,
                    told: None,
                    about: vec![15, 21],
                },
            ),
            op(
                "Rows",
                "Take rows of the other end's crosspond, each as the bytes it stands in there with its proof under that network's crosspond root at height, by the header the link holds or the one the frame carries. Every relay carries a link by this op: a packet owed here (out/), run on the program bound to its port role as the account this network issues its sender, with the cards of the accounts it carries (people/, or cards/ from an older network); the ack of a packet sent from here (settled/), which ends it with its status and tells a SendFor's program; the lowest packet still owed (low/); what the other network reads (reads), where it meets (meeting), which halos relay for it (halos, kept as the link's Relays), where its end stands (taken/), the versions it speaks in a protocol role this network hears (spoken/) and that it closed the link (closed/), which closes it here. A row of a kind this network has no name for is passed over, and so is a field added at a row's end. Packets run once each and in their order: a packet ahead of the next is refused not_yet, one taken again changes nothing. Any account, or a node an account claimed; a proof that does not hold refuses the frame whole. A closed link takes acks, and until the other end is proven closed too, what that end says of itself: reads, meeting, halos and closed/.",
                Op::Rows {
                    link: LINK,
                    rows: rows(vec![crate::Row {
                        key: crate::reads_key(),
                        value: vec![crate::READS_CARDS],
                        proof: proof(),
                    }]),
                },
            ),
            refused(
                "ServeRows",
                "An earlier build kept here that each request of a linked network was served, and served no request twice, so one whose bytes were cut on their way was lost. A relay now judges each ask by its own network's rows, as often as it is asked, and lands nothing.",
            ),
            op(
                "CarryOn",
                "The next page of what crosspond's rows from earlier builds need. An upgrade starts it and crosspond books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed.",
                Op::CarryOn,
            ),
            op(
                "DeliverCarded",
                "Deliver packets as DeliverProven does, each with the cards the other end committed beside it and their proof under the same root. Each packet taken first gives identity the card of every account it carries, the sender's issuing the account it runs as. A card whose picture this network doesn't hold yet goes to identity without it and waits for its picture (Waiting, DeliverPictures). Any account, or a node an account claimed; a proof that does not hold refuses the frame.",
                Op::DeliverCarded {
                    link: LINK,
                    height: 3,
                    header: None,
                    low: None,
                    packets: Vec::new(),
                },
            ),
            op(
                "PeerReads",
                "Take what the other end of a link reads: its Reads row, the highest packet shape its crosspond reads (1: packets with cards), proven under its crosspond root at height, by the header the link holds or the one the frame carries. A lower level than the one kept changes nothing. Any account, or a node an account claimed; a proof that does not hold refuses the frame.",
                Op::PeerReads {
                    link: LINK,
                    height: 3,
                    header: Some(header()),
                    level: crate::READS_CARDS,
                    proof: proof(),
                },
            ),
            op(
                "DeliverPictures",
                "Bring the pictures that cards from a link wait for: each is kept on this network as a blob of its kind and bytes, which must be the picture the account's waiting card names, and that card then goes to identity whole. A picture no card waits for, or not the one it names, refuses the frame. Any account, or a node an account claimed; the link must be open.",
                Op::DeliverPictures {
                    link: LINK,
                    pictures: vec![crate::Picture {
                        account: 18,
                        kind: "picture".into(),
                        body: vec![1, 2, 3],
                    }],
                },
            ),
            op(
                "Spoken",
                "Keep the versions of a protocol role (crosspond/<name>) this network speaks, read from the ducktape.protocols section of the code of the program bound to that role now, and whether that code takes the role from every link (EveryLink); with no such program or section the kept rows go. A role that comes to be open to every link is told to its program at once, which can then reach them all. Any account, or a node an account claimed: what it keeps is read from the code, never from the frame. This network's halos land it when the code changes.",
                Op::Spoken {
                    role: "crosspond/release".into(),
                },
            ),
            op(
                "Heard",
                "Take the versions of a protocol role the other end of a link speaks: its Spoken row, proven under its crosspond root at height, by the header the link holds or the one the frame carries. Kept with that height, only for a role open to that link (a Port names the link for it, it joined while the door named it, or the role's program takes it from every link), one this network asks it for with Learn or already keeps, and each version whose record this network does not hold then waits for it (Recorded); a proof below the height kept is refused stale, so an older proof never rolls the versions back. Any account, or a node an account claimed; a proof that does not hold refuses the frame. The other network's relay lands it here each time its Spoken row changes.",
                Op::Heard {
                    link: LINK,
                    role: "crosspond/release".into(),
                    versions: vec![[3; 32]],
                    height: 3,
                    header: Some(header()),
                    proof: proof(),
                },
            ),
            op(
                "Offer",
                "Offer held blobs, each by its id and length, to a link for a protocol role: a halo of that link's network may then fetch each once per request it proves. Only the program bound to the role; a blob not held here refuses the frame. An offer stands until Withdraw.",
                Op::Offer {
                    link: LINK,
                    port: "crosspond/release".into(),
                    blobs: vec![(abi::BlobId::Sha256([4; 32]), 1024)],
                },
            ),
            op(
                "Withdraw",
                "Withdraw blobs offered to a link for a protocol role, with the note of each request they served. Only the program bound to the role.",
                Op::Withdraw {
                    link: LINK,
                    port: "crosspond/release".into(),
                    blobs: vec![abi::BlobId::Sha256([4; 32])],
                },
            ),
            op(
                "Request",
                "Ask a link's network for a blob it offered for a protocol role, by its id and length, and answer the request's number. One halo of this network claims it, fetches the bytes once and ends it Received once blobs holds them, or Failed; told, when given, is the asking program's own op prefix it is sent with a Carried when it ends, and the request's row goes once it applies that. Hold the blob on a line of your own (blob_hold_on) in that op, since the halo that brought it lets go of it once a program holds it; without told, or when it refuses, the row stays until Cancel. It ends as the bytes come or cannot. Only the program bound to the role.",
                Op::Request {
                    link: LINK,
                    port: "crosspond/release".into(),
                    blob: abi::BlobId::Sha256([4; 32]),
                    len: 1024,
                    told: None,
                },
            ),
            op(
                "Claim",
                "Take an open request to fetch, as the halo whose node key signs. Only a halo this network names in Halos.",
                Op::Claim { request: 1 },
            ),
            refused(
                "Serve",
                "An earlier build kept here that a linked network's request was served, and served no request twice, so one whose bytes were cut on their way was lost. A relay now judges each ask by its own network's rows, as often as it is asked, and lands nothing.",
            ),
            op(
                "Received",
                "End a claimed request as received, once blobs holds its blob here. Only the halo that claimed it.",
                Op::Received { request: 1 },
            ),
            op(
                "Failed",
                "End a claimed request as failed, with why; asking again is a new request. Only the halo that claimed it.",
                Op::Failed {
                    request: 1,
                    why: "the stream closed".into(),
                },
            ),
            op(
                "Cancel",
                "Cancel an open or claimed request, or drop one that ended. Only the program that asked.",
                Op::Cancel { request: 1 },
            ),
            refused(
                "Said",
                "An earlier build's relay kept here what it had told a link once its letter was written, whether or not the other end heard it. A protocol role is now told a link until the other end's proven standing reaches the height the role's Spoken row was written at.",
            ),
            op(
                "Unspoken",
                "End the wait to hear a protocol role, newly ported to a link, joined with or asked with Learn, once the other network's relay answered it keeps no Spoken row of it, and keep that answer (Hears says unspoken) until the role is heard or asked again: its relay tells this network when it starts. Only a halo this network names in Halos; not_found when no wait is open.",
                Op::Unspoken {
                    link: LINK,
                    role: "crosspond/release".into(),
                },
            ),
            op(
                "Period",
                "Bound how long, in ms of this network's block time, a link trusts a validator set of its network: once this network's block time is more than period past the time of the other network's block that last moved the trust (or of the Open or Repin that pinned it), the link takes no header until a Repin; null (every link's default) removes the bound. A link with a period and no known baseline takes no header either. The validators' vote, or the holder it named; not_found for no link.",
                Op::Period {
                    link: LINK,
                    period: Some(14 * 24 * 60 * 60 * 1000),
                },
            ),
            op(
                "Meet",
                "Copy the coordinators halo names for this network (its Coordinators: sequence and list) into crosspond's Meeting row when they differ from it, so a linked network can prove where this network's nodes meet and reach a halo of it that names no address by a punch. Any account, or a node an account claimed; it writes nothing when they are the same.",
                Op::Meet,
            ),
            op(
                "Meets",
                "Take the coordinators the other end of a link meets at: its Meeting row, proven under its crosspond root at height, by the header the link holds or the one the frame carries. The link need only be open, not yet confirmed. Kept only when its sequence is newer than the one kept; this network's relay keeps them on its lane, so its node asks them to introduce the link's relays that name no address. Any account, or a node an account claimed; a proof that does not hold refuses the frame.",
                Op::Meets {
                    link: LINK,
                    height: 3,
                    header: Some(header()),
                    meeting: crate::Coordinators {
                        sequence: 1,
                        list: vec![crate::Coordinator {
                            key: vec![4; 32],
                            at: "relay.example.org:9100".into(),
                        }],
                    },
                    proof: proof(),
                },
            ),
            op(
                "Reported",
                "Take where the other end of a link stands: its taken row (the next packet it takes from here, the epoch and set it trusts of this network and the newest header of it it holds, the lowest packet it still owes here, the height its next packet, lowest owed packet or trusted validators last changed, or it last said this again unheard, and the change of this end's row it holds), proven under its crosspond root at height, by the header the link holds or the one the frame carries. Kept when proven at a later height than the one kept; this network's relay reads it to know what to carry to that end, and this end's own taken row then names the change it holds. Any account, or a node an account claimed; a proof that does not hold refuses the frame, and a link with no peer refuses it.",
                Op::Reported {
                    link: LINK,
                    height: 3,
                    header: Some(header()),
                    taken: crate::Taken {
                        next_in: 5,
                        epoch: 0,
                        validators: vec![vec![1; 32]],
                        header: Some(2),
                        low_out: 3,
                        at: 2,
                        reported: Some(1),
                    },
                    proof: proof(),
                },
            ),
            refused(
                "Written",
                "An earlier build's relay kept here that a letter was written. Wrote keeps the letter a halo wrote, and the other end's Closed keeps that it knows a link closed.",
            ),
            op(
                "Letters",
                "Keep the letter formats the other end of a link says it knows, each the sha256 of a record of the letter its relay writes, and met: the newest of them this network's relay also knows, which it writes in, or null for none in common, when it writes nothing. A halo this network names in Halos lands it when the other end's relay opens back saying the formats it knows, or writes in one this network did not have; at most 64 formats. It lands it with none known when the other end's relay opens the stream that asks and waits, which only a build that predates letters does: that end is written nothing and is told what it is owed when it asks.",
                Op::Letters {
                    link: LINK,
                    known: vec![[7; 32]],
                    met: Some([7; 32]),
                },
            ),
            op(
                "Learn",
                "Ask the other end of a link what it speaks in a protocol role, ported here or not: opens the wait to hear it, which this network's relay carries and the other network's relay answers with Heard, or Unspoken when it keeps no Spoken row of it; each version heard whose record this network does not hold then waits for its record (Recorded, or Unrecorded when the link holds none). Asking again asks for a newer proof and again for the records the link answered it held none of. Any account, or a node an account claimed; the link must be open, the role a protocol role (crosspond/<name>, else invalid_input). Hears reads where the ask stands.",
                Op::Learn {
                    link: LINK,
                    role: "crosspond/release".into(),
                },
            ),
            op(
                "Recorded",
                "Keep the record of a protocol version this network waits for from a link: the baseline JSON of its (Op, Answer) borsh schema, whose sha256 must be version (invalid_input otherwise), kept once for the network by its version for Record. Only while that version waits for its record from that link, as one the link proved it speaks (not_found otherwise, so another network cannot grow this one's rows). Any account, or a node an account claimed: the hash decides. The other network's relay lands it, one record a frame.",
                Op::Recorded {
                    link: LINK,
                    version: [3; 32],
                    record: "{}\n".into(),
                },
            ),
            op(
                "Unrecorded",
                "End the wait for a protocol version's record from a link once the other network's relay answered it holds none, and keep that answer (Hears lists the version as unrecorded) until Learn asks for the role again. Only a halo this network names in Halos; not_found when no such wait is open.",
                Op::Unrecorded {
                    link: LINK,
                    version: [3; 32],
                },
            ),
            op(
                "Stands",
                "Keep what the other end of a link proves it told every link: how it reads packets (Reads), where its nodes meet (Meeting) and which halos relay for it (Halos, which then are the link's relays), each a row under its crosspond root at height. The other network's relay lands it once per change. Any account, or a node an account claimed: the proofs decide; an older row than the one kept changes nothing.",
                Op::Stands {
                    link: LINK,
                    height: 96,
                    header: None,
                    rows: vec![StandingRow::Reads {
                        level: READS_CARDS,
                        proof: proof(),
                    }],
                },
            ),
            op(
                "Stand",
                "Write this network's standing row of a link again, at this height, when what every link is told changed since, what a protocol role speaks among them, or when an epoch of this network passed since it was written to the other end and that end has not proven it took it: the next letter then carries it as new, and the other end answers it. Any account, or a node an account claimed: it says only what crosspond already holds, and writes nothing otherwise.",
                Op::Stand { link: LINK },
            ),
            op(
                "Stuck",
                "Say why a link's letters do not get through, as Link then answers in refused: way is Writing for those the halo that lands it writes and Reading for those this network reads, and why the reason, or null once one got through. Link names a reason for Writing only while every halo that speaks for this network has one. Only a halo this network names in Halos.",
                Op::Stuck {
                    link: LINK,
                    way: Way::Writing,
                    why: Some("no relay of the linked network answers: wss://halo.example".into()),
                },
            ),
            op(
                "Closed",
                "Close this end of a link the other end closed: proof holds the other network's closed row of the link under its crosspond root at height. Ends all the link holds here, as Close does; over a link closed here first it says the other end knows, and this network's relay tells it no more. Any account, or a node an account claimed: the proof decides.",
                Op::Closed {
                    link: LINK,
                    height: 96,
                    header: None,
                    proof: proof(),
                },
            ),
            op(
                "End",
                "End the next page of what a closed link still holds: packets owed, blobs asked for, offers, waiting cards and waits, each sender told. crosspond books it itself block by block after a Close until nothing is left. Any account, or a node an account claimed; the link must be closed.",
                Op::End { link: LINK },
            ),
            op(
                "Told",
                "Keep the newest letter format this network's relay reads, once for each new one, and write the link's standing anew at this height: the relay names its formats to the other end with that standing until the other end proves it holds it. Only a halo this network names in Halos.",
                Op::Told {
                    link: LINK,
                    newest: [7; 32],
                },
            ),
            op(
                "Later",
                "Say, while a packet runs in this program as a message of crosspond's, that its outcome comes after the run (a packet to a protocol role, or one the program filling the same role sent there; any other runs as a call, which its program defers itself): message is the message number of the run's own cause, the message crosspond handed the packet over in. The packet then settles, and the other network hears what became of it, only with the Settle that names the same number, however many blocks later; the packets after it go on. A run that fails settles with its refusal as any does. Only the program filling the packet's port, in that run.",
                Op::Later { message: 41 },
            ),
            op(
                "Settle",
                "End the wait a Later opened: result is the packet's outcome, Ok with the answer in the port's own wire or the refusal, which the other network hears as if the run had just ended with it. Once the link is closed no one hears it and the wait only ends. Only the program filling the packet's port; not_found for a message no packet waits under.",
                Op::Settle {
                    message: 41,
                    result: Ok(Vec::new()),
                },
            ),
            op(
                "Watch",
                "Be told when a link closes, for work that waits on the other network with no packet or request outstanding here (those are told of their own ends): told, an op of the program filling port, is sent to it once, as the close ends the link's work, and a refusal of it holds nothing up. One watch a link and port; a newer one takes its place. Only the program filling port, a protocol role; the link must be open.",
                Op::Watch {
                    link: LINK,
                    port: "crosspond/release".into(),
                    told: vec![1, 0],
                },
            ),
            op(
                "BringCard",
                "Bring each linked network that was given an older card of account the one it has now, beside a packet to crosspond itself there, a page of links after `after`, booking the next page. identity sends it as an account's name, picture or standing changes; any account, or a node an account claimed, may, since a network never given the account's card, one that has the newest and one that reads no such packet are sent nothing.",
                Op::BringCard {
                    account: 18,
                    after: None,
                },
            ),
            op(
                "BringCards",
                "Bring a linked network the card of each account it was given an older one of, a page of accounts after `after`, booking the next page. crosspond books it once the other end proves it takes such packets, for what changed before; any account, or a node an account claimed, may send it.",
                Op::BringCards {
                    link: LINK,
                    after: None,
                },
            ),
            op(
                "Run",
                "Run a packet to a role that speaks no protocol, sent by an account of the other network and not by the program filling that role there: call its op as the account issued here, ask for the call's end, and settle the packet with its answer, once the other end took the word that the end comes later where it does. crosspond sends it to itself.",
                Op::Run {
                    link: LINK,
                    seq: 41,
                    packet: [7; 32],
                    account: 18,
                    port: "ducktape-industries/task".into(),
                    op: Vec::new(),
                },
            ),
            op(
                "Ended",
                "What came of a packet's op after the packet's own run: its end, which goes to the other network in a packet to its crosspond, or its answer where the run was cut short, which settles the packet. The awaits program alone.",
                Op::Ended {
                    link: LINK,
                    seq: 41,
                    packet: [7; 32],
                    brought: CallBrought {
                        call: awaits_contract::AwaitedCall {
                            program: "ducktape-industries/task".into(),
                            ticket: 96,
                        },
                        came: CallCame::End(WorkEnd::done("change 12 merged into main")),
                    },
                },
            ),
            op(
                "Wrote",
                "Keep the letter the sending halo last wrote the other end of a link, so that no halo of this network writes it again before this network's next epoch: letter is the sha256 of the borsh of all it told (its own standing, packets, acks, what its roles speak and its asks) and the format it was written in, stood the at and reported of the standing it carried, null where it carried none. A letter that carried one ends the mark that the other end said its own standing again. Only a halo this network names in Halos; the link must be open, or closed here and not yet proven closed at its other end.",
                Op::Wrote {
                    link: LINK,
                    letter: [7; 32],
                    stood: Some(crate::Stood {
                        at: 96,
                        reported: Some(2),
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
                "Link",
                "A link's row: the other network's id, the other end's link (null until confirmed), the other network's name and epoch length, the epoch trusted and the height its header proves, the next sequence numbers in and out, refused (why the last letters over the link did not get through, null once they do: a link just opened or paired may name a reason until its next letter, so read it again before you call the link broken), whether it is closed, and the validator set it trusts; null for a handle no link has.",
                Query::Link { link: LINK },
            ),
            query(
                "Outbound",
                "The packets this network owes over a link after sequence number after, in order, at most limit (64 if omitted or larger); next names the after to go on from while more are owed.",
                Query::Outbound {
                    to: LINK,
                    after: 0,
                    limit: None,
                },
            ),
            query(
                "Receipts",
                "The receipts kept for packets taken over a link, after a sequence number, in order; a receipt whose run has not replied holds no result. It answers every one: Receipted answers them a page at a time.",
                Query::Receipts {
                    from: LINK,
                    after: 0,
                },
            ),
            query(
                "Receipted",
                "The receipts kept for packets taken over a link, after a sequence number, in order, at most `limit` (64 if omitted or larger); a receipt whose run has not replied holds no result; next is the after to go on from while more are kept.",
                Query::Receipted {
                    from: LINK,
                    after: 0,
                    limit: Some(8),
                },
            ),
            query(
                "Status",
                "A sent packet's status: Pending, Refused with the reason, Done with the other network's result, or Closed when its link closed before its ack came back; null for none, and for one older than the last 64 its sender had ended on that link.",
                Query::Status { to: LINK, seq: 1 },
            ),
            query(
                "Ports",
                "Each open port, by role, and the links it takes packets from. It answers every one: Ported answers them a page at a time.",
                Query::Ports,
            ),
            query(
                "Ported",
                "The open ports by role after `after`, at most `limit` (64 if omitted or larger), each with the links it takes packets from; next is the role to go on after while more are open.",
                Query::Ported {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Links",
                "Every link by handle after `after`, closed ones too, at most `limit` (64 if omitted or larger): the other network's id and name, whether the link is closed, refused (why its last letters did not get through, as Link says it) and roles, each role this network takes packets for over it, whether a port names the link, it joined while the door named the role or the role's program takes it from every link; next is the link to go on after. Link answers one link's whole row.",
                Query::Links {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Home",
                "This network's id, the digest of its genesis block.",
                Query::Home,
            ),
            query(
                "Linked",
                "The links whose network's name is name, closed links too, after `after`, at most `limit` (64 if omitted or larger); next names the link to go on after.",
                Query::Linked {
                    name: "othernet".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            answered_as(
                "Linked",
                "To",
                "The links to the network whose id is network, closed links too, after `after`, at most `limit` (64 if omitted or larger); next names the link to go on after. Answered as Linked.",
                Query::To {
                    network: NETWORK,
                    after: None,
                    limit: Some(8),
                },
            ),
            answered_as(
                "Linked",
                "Takes",
                "The open links this network takes packets for role from, whether a Port names the link for it, the link joined while the door did or the role's program takes it from every link: whom a program filling the role can tell something. The links after `after`, at most `limit` (64 if omitted or larger): a page can hold fewer while next names the link to go on after, and none only at the end. Answered as Linked.",
                Query::Takes {
                    role: "crosspond/profile".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Holder",
                "Who, beside the validators' vote, opens, repins and closes links and sets ports: Vote until a Hold names another.",
                Query::Holder,
            ),
            query(
                "Relays",
                "Each link's relays, by link after `after`, at most `limit` links (64 if omitted or larger); next names the link to go on after.",
                Query::Relays {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Door",
                "The door: the roles a network that joins on its own proof is ported to; null while it is shut, and Join is refused.",
                Query::Door,
            ),
            query(
                "Halos",
                "The halos the holder named to speak for this network on its links, as Halos named them; empty for none. Hosts says which of them run crosspond.",
                Query::Halos,
            ),
            query(
                "Hosts",
                "Each halo that Halos names or that runs crosspond, by node key after `after`, at most `limit` (64 if omitted or larger): it speaks for this network on its links while both named and runs are true. named alone is one that lost its placement, which halo's PlaceOn gives back, or whose slot sits idle until its computer offers the grant it lacks; runs alone is one the holder has not named, which Halos does. next names the key to go on after, and a page can hold fewer than limit, or none, while it does.",
                Query::Hosts {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Low",
                "The newest low-water mark this network keeps for a link: below it every packet the other end sent over it has its receipt pruned; null for none yet.",
                Query::Low { to: LINK },
            ),
            query(
                "Offered",
                "The links this network's founding offered, each as its anchor (the network's id and name, epoch length, the epoch and validators to trust, its relays and the roles ported to it), by network id after `after`, at most `limit` (64 if omitted or larger); next names the network to go on after. To names the links opened to a network.",
                Query::Offered {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Genesis",
                "This network's genesis as crosspond kept it: its name, its genesis time and its epoch length, what another network's Open of a link here names; null before crosspond's init ran, and the epoch length null where founding named none.",
                Query::Genesis,
            ),
            query(
                "Introduction",
                "The introduction an earlier build's founding prepared, until a link to that network is open; null without one. Its origin is what Reach takes.",
                Query::Introduction,
            ),
            query(
                "PeerReads",
                "What the other end of a link proved it reads (1: packets with cards; 2: packets to crosspond itself that bring changed cards as well); null until it proved any.",
                Query::PeerReads { link: LINK },
            ),
            query(
                "Cards",
                "The cards this network committed beside a packet it owes over a link; null for a packet sent without cards or no longer owed.",
                Query::Cards { to: LINK, seq: 1 },
            ),
            query(
                "Waiting",
                "The accounts from a link whose card waits for its picture, each with the picture its card names, by account after `after`, at most `limit` (64 if omitted or larger); next names the account to go on after. DeliverPictures brings them.",
                Query::Waiting {
                    link: LINK,
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Spoken",
                "The versions of a protocol role this network keeps that it speaks, oldest first, which other networks prove; null for none.",
                Query::Spoken {
                    role: "crosspond/release".into(),
                },
            ),
            answered_as(
                "Spoken",
                "Speaking",
                "The versions of a protocol role the code of the program bound to it now says it speaks, oldest first: what Spoken would keep; null for none.",
                Query::Speaking {
                    role: "crosspond/release".into(),
                },
            ),
            answered_as(
                "Spoken",
                "Heard",
                "The versions of a protocol role the other end of a link proved it speaks, oldest first; null until it proved any.",
                Query::Heard {
                    link: LINK,
                    role: "crosspond/release".into(),
                },
            ),
            query(
                "Offers",
                "The blobs offered to a link for a protocol role, each with its length, after `after`, at most `limit` (64 if omitted or larger); next names the blob to go on after.",
                Query::Offers {
                    link: LINK,
                    port: "crosspond/release".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Carriage",
                "A blob request: its link, role, blob and length, the program that asked and its told prefix, and whether Open, Claimed by a halo's key, Received, Failed or Cancelled; null for none, and once its asker took the news of its end.",
                Query::Carriage { request: 1 },
            ),
            answered_as(
                "Carriages",
                "Open",
                "The requests no halo has claimed yet, by number after `after`, at most `limit` (64 if omitted or larger); next names the request to go on after.",
                Query::Open {
                    after: None,
                    limit: Some(8),
                },
            ),
            answered_as(
                "Carriages",
                "Claimed",
                "The requests the halo of a node key claimed and has not ended, by number after `after`, at most `limit` (64 if omitted or larger); next names the request to go on after.",
                Query::Claimed {
                    key: vec![5; 32],
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Trust",
                "How long a link trusts its validator set: period, the bound Period set in ms (null for none, the default), and since, the block time in ms the trust counts from (the other network's block that last moved it, or the Open or Repin that pinned it; null when not known yet); null for a handle no link has.",
                Query::Trust { link: LINK },
            ),
            query(
                "Delegated",
                "The incoming link while crosspond is running a delivery for the matching remote role, or null. A receiver uses the message number in its kernel cause after checking that the emitter is crosspond, never a number in the delivered op.",
                Query::Delegated {
                    message: 1,
                    port: "push".into(),
                },
            ),
            query(
                "Meeting",
                "The coordinators this network's nodes meet at, as Meet last copied them from halo: sequence and list; null before any.",
                Query::Meeting,
            ),
            answered_as(
                "Meeting",
                "Meets",
                "The coordinators the other end of a link proved it meets at, sequence and list; null until it proved any.",
                Query::Meets { link: LINK },
            ),
            answered_as(
                "Letters",
                "Letters",
                "The letter formats the other end of a link said it knows and the newest of them this network's relay writes (met; null when none is in common and nothing is written); null until it said any. None known is an end that predates letters: it is written nothing and is told what it is owed when it asks.",
                Query::Letters { link: LINK },
            ),
            query(
                "Hears",
                "Where this network stands with each protocol role it hears from a link, ported, joined with or asked with Learn, by role after `after`, at most `limit` (64 if omitted or larger): waiting while a wait to hear it is open, unspoken once the link answered it keeps no Spoken row of it, the height and versions it proved, and of those the versions whose records are still awaited (recording) and those the link answered it holds no record of (unrecorded); next names the role to go on after. Record reads each version's record.",
                Query::Hears {
                    link: LINK,
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Record",
                "The record of a version of a protocol role: the baseline JSON of its (Op, Answer) borsh schema, whose sha256 is the version, from the code of the program bound to the role here (its ducktape.records section) or as a link's relay landed it with Recorded; null for neither. An adapter for that version is written from it.",
                Query::Record {
                    role: "crosspond/release".into(),
                    version: [3; 32],
                },
            ),
            query(
                "EveryLink",
                "Whether the program bound to a protocol role now says in its code that it takes the role from every linked network, with no Port and no door naming it: that program, and told, the op of its own crosspond sends it with a link once the link's other end is known; null where each network opens the role itself. Links lists such a role on every open link.",
                Query::EveryLink {
                    role: "crosspond/profile".into(),
                },
            ),
            query(
                "Reaching",
                "How the link Reach was sent for to a network stands until it is open: the public node asked, the number of the newest attempt, which each Reach and each Seek takes anew, and why that one opened none (null while it is under way); null where none is being opened, or it is open (To names it).",
                Query::Reaching { network: NETWORK },
            ),
            answered_as(
                "Linked",
                "Untold",
                "The links closed here whose other end has yet to prove it closed too, after `after`, at most `limit` (64 if omitted or larger); next names the link to go on after. This network's halos tell each of them once an epoch until it answers, so a network about to end keeps one of them up until there is none. A network that is gone for good never answers: Link's refused says why a link's letters do not get through, and a Relays with no relay ends the telling. Answered as Linked.",
                Query::Untold {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Called",
                "What this network calls the network over a link, by which an account of it is told from everyone else's: its name alone, harbor, or where that says too little its name and the first digits of its id, harbor-5b82d975, as its duck:// links begin. It says too little where this network, or another it was linked with earlier, goes by the same name, and where the name itself ends like an id. The digits are eight, or as many more as tell it from an earlier one of its name. It never changes once the link is open, so a network linked later takes no other's name. Null for a handle no link has and for a name no duck:// link can begin with (anything but a-z, 0-9 and -): say link <n> there. identity says it of each account of a linked network (Faces' home).",
                Query::Called { link: LINK },
            ),
            answered_as(
                "Linked",
                "LinkedAs",
                "The links to the network that Called answers called for, closed links too, after `after`, at most `limit` (64 if omitted or larger); next names the link to go on after. Answered as Linked.",
                Query::LinkedAs {
                    called: "harbor-5b82d975".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
        ]
    }
}

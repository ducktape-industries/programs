//! What crosspond tells an agent of its ops and queries: markers carry each variant's words and a working
//! value of it, and the role's own are said once, in `crosspond_role`.
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example, of_role};
use crosspond_role as role;

use awaits_role::{CallBrought, CallCame, WorkEnd};

use crate::{
    Acked, Asks, Beginning, CertificateKind, Decision, Header, Holder, LinkId, NetworkId, Op,
    Position, Query, READS_CARDS, Relay, StandingRow, StateProof, Tried, Way,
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
    Wrote at_once\nReach later\nSeek at_once\nCloseAll at_once\nDecide at_once\nOpenDoor at_once\n\
    OpenLike at_once\nUnpaired at_once\nSetDoor at_once\nConnectWith later\n\
    Accept at_once\nRefuse at_once\nAskToJoin at_once\nFounded at_once\n\
    Declined at_once\nUnreached at_once\nDecline at_once\nAskOwners at_once\nVoted at_once\n\
    LookAgain at_once\n";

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

fn brought() -> CallBrought {
    CallBrought {
        call: awaits_role::AwaitedCall {
            program: "ducktape-industries/task".into(),
            ticket: 96,
        },
        came: CallCame::End(WorkEnd::done("change 12 merged into main")),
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
        returns::<LinkId>("Founded"),
        returns::<u64>("Request"),
        returns::<Tried>("Seek"),
    ];
    const ABOUT: &'static str = "The links between this network and other ducktape networks. Reach for it when somebody wants to work with people on another one: talk with them, take their apps and updates, mirror their code, or do something there. Read Connections first: which networks are linked, what each may use here and this one there, who asks to be, and why one is stuck. A link only carries: the shared room is chat's OpenPond, updates are release's, mirrors are forge-sync's. Queries don't cross it, so nobody here can look something up there, and what is no ducktape network is egress's. Each network decides its own side, so its people have a part in linking too. Whom Holder names opens and ends links here, else the validators' vote (valset's Propose). In the guide: `## Link with another network`, `## Answer a network that asks`, `## Say who can connect`, `## What each side can do over a link`, `## In a linked room` before you write in one, `## When nothing arrives`, `## End a link`.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Open",
                "Open a new link to another network by values its people give you: the way for one whose crosspond answers no Address (ConnectWith takes one) and that was not offered as this network was founded (Reach). network is its crosspond Home, name and epoch_length its Genesis, validators its valset Validators, and epoch the one it is in now. peer is that network's link to this one where it opened one first, else null. Nothing crosses yet: send Relays and Accept next while the other side does its part, as the guide's `### Link with a network whose Crosspond knows no address` says step by step. Read Links before, since every Open makes a new link, to a network linked already too. Whoever decides about links (Holder), or the validators' vote. Refused already_exists for a peer that is paired with a link here, invalid_input for no validators, one named twice or an epoch of no blocks. Answers the new link's number.",
                Op::Open {
                    network: NETWORK,
                    name: "harbor".into(),
                    epoch_length: 64,
                    epoch: 0,
                    kind: CertificateKind::Ed25519SimplexFinalize,
                    validators: validators(),
                    peer: None,
                },
            ),
            op(
                "Repin",
                "Trust another network's validators anew, as they are today, over the link you have. It is for a link that takes nothing any more because that network replaced two thirds or more of its validators at once, or because the link's Period ran out (Trust). Get epoch and validators from its people, as for Open. The link keeps its number, its roles and what it still owes. Whoever decides about links (Holder), or the validators' vote.",
                Op::Repin {
                    link: LINK,
                    epoch: 3,
                    kind: CertificateKind::Ed25519SimplexFinalize,
                    validators: validators(),
                },
            ),
            of_role::<role::Op>("Close"),
            of_role::<role::Op>("CloseAll"),
            of_role::<role::Op>("OpenLike"),
            op(
                "Decide",
                "Say by a network's id what it may do here, whether a link to it is open yet or not. take names it for one role, over every link to that network, now and later; role is one Port names. welcome, null for none, is the start of an op of the program that fills the role, which crosspond sends once with a link's number added, as soon as a link to that network has its other end: chat's greeting says the first words in the shared room. stop_taking shuts that role to it again, however it was opened, and the rest of the link goes on. part closes every link to it, gives up one still being reached for, and forgets each yes and each no given to it, so that it is a stranger again. RoleFrom answers what stands. Whoever decides about links (Holder), or the validators' vote. Refused wrong_state for stop_taking a role whose program takes every link (EveryLink): only part ends that.",
                Op::Decide {
                    network: NETWORK,
                    decision: Decision::Take {
                        role: "crosspond/messaging".into(),
                        welcome: None,
                    },
                },
            ),
            op(
                "Port",
                "Say which linked networks may use one role here, and so what their people can do on this network. role is crosspond/messaging (write in the shared room and ask the agents in it), crosspond/release (apps and their updates), crosspond/forge-sync (copies of the repositories forge-sync's Share picks for each), or any other role programs' Filled names, such as forge, whose program then takes from them every op that any account may send. from replaces the whole list: the networks these links lead to are named for the role, over each link to them now and later, and it shuts to every other one that was named for it, so read Ported first and keep its links; an empty one shuts it to all of those. Whoever has it by the door keeps it. It opens this side alone: the other network opens its own. For one network, Accept and Decide say the same by its id and leave the others as they are. A role whose program takes every link by itself (EveryLink) needs no port. Whoever decides about links (Holder), or the validators' vote. Refused not_found for a number no link has, wrong_state for a closed link and for shutting a network out of a role whose program takes every link.",
                Op::Port {
                    role: "crosspond/messaging".into(),
                    from: vec![LINK],
                },
            ),
            of_role::<role::Op>("Send"),
            op(
                "SendFor",
                "A program's own: the one that fills the role port here sends an op to the program of that role there, for one of its accounts, and the packet names that role as via. told, when given, is the start of an op of that program: crosspond sends it with the borsh of a Delivery { to, seq, result } added, once the answer comes or the link closes. Everything else is as for Send.",
                Op::SendFor {
                    to: LINK,
                    port: "push".into(),
                    op: vec![24, 0],
                    deadline: None,
                    account: 18,
                    told: None,
                },
            ),
            op(
                "Header",
                "Relay work: a later block of the other network with its validators' signatures, by which this one proves what comes after. Any account may send it, since the proofs decide: not_yet where a third or fewer of the validators the link trusts signed it, stale for an earlier block than the one held.",
                Op::Header {
                    link: LINK,
                    header: header(),
                },
            ),
            op(
                "DeliverProven",
                "Relay work: packets of the other network, each with its proof. A relay built before Rows sends it; one of today sends Rows. Any account; the proofs decide.",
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
                "The validators' vote alone sends it: give an account, or several any of which acts alone, the say over this network's links, so that linking takes no vote each time. They then send Open, Link, Reach, Repin, Period, Relays, Decide, Port, Door, Halos, Genesis, Close and CloseAll. {\"holder\": \"vote\"} takes it back, and the vote can send them all itself at any time. Give it to somebody you would trust with a vote, since the holder also chooses whose keys this network believes for another one. Refused invalid_input for an empty list.",
                Op::Hold {
                    holder: Holder::Account(17),
                },
            ),
            op(
                "Acked",
                "Relay work: the other network's answers to packets sent from here, each with its proof. A relay built before Rows sends it; one of today sends Rows. Any account; the proofs decide.",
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
                "Name the other network's computers that carry the link, as its Halos lists them: each node key with the host:port it is reached at, at least one with an address on a new link. The list replaces the one that stands. Once letters go both ways, that network keeps it current itself, so send it only on a new link, or where all its computers moved at once. An empty list stops writing to a network that is gone for good. Whoever decides about links (Holder), or the validators' vote.",
                Op::Relays {
                    link: LINK,
                    relays: vec![Relay {
                        key: vec![3; 32],
                        at: "halo.harbor.example:9100".into(),
                    }],
                },
            ),
            Tool {
                description: "Refused unauthorized.",
                ..refused(
                    "Join",
                    "How a network founded before version 21 asked to join. Its id is made of public facts alone and names no validators, so anyone can found a network under it: the validators' vote links it with Open, naming the validators that speak for it. A network founded on version 21 or later joins with JoinFounded.",
                )
            },
            op(
                "JoinFounded",
                "Relay work: the other network links itself to this one by its own proof, with nobody here voting, while the Door is set. network is the digest of its genesis block, made of name, genesis and beginning, which names the validators it was founded with, so no other network can link under that id; links are the headers that lead from those to the validators who sign header, oldest first. The new link gets the Door's roles and its welcome. That network's halos send it by themselves once it has opened a link here and knows this network's halos; any account may, since the proofs decide. Refused wrong_state while the Door is shut, already_exists for a link paired here before, invalid_input for a proof that does not hold, unauthorized for a network founded before protocol version 21, whose id names no validators, and not_yet where nothing leads from its first validators to today's: those two are linked by this network's own Open. Answers the link's number.",
                Op::JoinFounded {
                    network: NETWORK,
                    name: "harbor".into(),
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
                        at: "halo.harbor.example:9100".into(),
                    }],
                    halos_proof: proof(),
                },
            ),
            op(
                "AskToJoin",
                "Relay work: JoinFounded for a network whose people have to be asked here first (SetDoor ask), with what it asks for and why, as its crosspond proves both. It waits, and is let in or refused by an Accept, a Decline or a Refuse here. Refused waits-for-an-answer where it waits already with nothing new to say, and capacity while 64 networks wait.",
                Op::AskToJoin {
                    network: NETWORK,
                    name: "harbor".into(),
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
                        at: "halo.harbor.example:9100".into(),
                    }],
                    halos_proof: proof(),
                    asks: Asks {
                        roles: vec!["crosspond/messaging".into()],
                        why: "Our two shops share suppliers.".into(),
                    },
                    asks_proof: proof(),
                },
            ),
            op(
                "Founded",
                "Relay work, only for a computer that carries this network's links (Hosts): the network of a ConnectWith was reached, and this is what it proves of itself. It is believed where the validators that sign header are the ones the address was made under, or follow by links from the ones its id names. The link opens, and waits until that network links back.",
                Op::Founded {
                    network: NETWORK,
                    name: "harbor".into(),
                    genesis: 1_790_000_000_000,
                    beginning: Beginning {
                        version: 21,
                        epoch_length: 64,
                        validators: vec![vec![4; 32]],
                    },
                    links: Vec::new(),
                    header: header(),
                    halos: vec![Relay {
                        key: vec![3; 32],
                        at: "halo.harbor.example:9100".into(),
                    }],
                    halos_proof: proof(),
                },
            ),
            op(
                "Declined",
                "Relay work: the network a link waits for keeps this one out, by the row it proves that with. The link closes, and the ConnectWith that opened it ends.",
                Op::Declined {
                    link: LINK,
                    header: header(),
                    refused: vec![0, 0, 0, 0],
                    proof: proof(),
                },
            ),
            op(
                "Unreached",
                "Relay work, only for a computer that carries this network's links (Hosts): why the newest attempt of a ConnectWith reached no computer of the other network, or none that proves whose it is. LookAgain tries again.",
                Op::Unreached {
                    network: NETWORK,
                    attempt: 1,
                    why: "none of its computers answered".into(),
                },
            ),
            op(
                "AskOwners",
                "crosspond's own run: put a network's request before whoever holds this network's links, apart from the run it came in, so that nothing of asking undoes that one.",
                Op::AskOwners {
                    network: NETWORK,
                    asked: 3,
                },
            ),
            op(
                "Voted",
                "The awaits program's own: how the validators' vote on a network's request ended.",
                Op::Voted {
                    network: NETWORK,
                    asked: 3,
                    brought: brought(),
                },
            ),
            op(
                "Halos",
                "Name the computers that carry this network's links: each node key with the host:port it is reached at from outside, empty for one that has none. One carries only while crosspond is placed on it too (halo's PlaceWithin); Hosts shows both. The list replaces the one that stands, and linked networks hear of it by themselves, of the first 64 by key where it holds more. A computer that carries can stop what crosses, so name only ones you trust with that. Anyone at all is told these addresses, on a network that answers its own alone too, since linked networks dial them: leave at empty for a computer in somebody's home, unless they agree. Whoever decides about links (Holder), or the validators' vote.",
                Op::Halos {
                    halos: vec![Relay {
                        key: vec![3; 32],
                        at: "halo.example.org:9100".into(),
                    }],
                },
            ),
            op(
                "OpenDoor",
                "Let other networks link with this one by themselves, with nobody here voting on each. roles is all a newcomer gets. crosspond/messaging is the one room the two networks share: its people write to nobody here directly until chat's LetDirect says so. greeting is the op that greets each newcomer, as JSON like any other op: op goes to the program that fills greeting.role and ends with a link, given as 0, where each newcomer's own is put. Such a one is chat's Pond, and where it tags an agent, that agent takes a turn as each newcomer comes. null greets nobody, and the room opens with the newcomer's own first message. Either way a question that tags nobody reaches an agent there only where one's settings have it listen in such rooms (chat's guide has the steps). Sent again it replaces the door there was, and Door with null shuts it. Only a network founded on protocol version 21 or later comes in so; with an older one the people of both enter each other's address (ConnectWith). One that came in keeps its roles whatever the door is later. valset's Door is another one: it lets computers into this network. Refused invalid_input where op does not end with link 0. Whoever decides about links (Holder), or the validators' vote.",
                Op::OpenDoor {
                    roles: vec!["crosspond/messaging".into()],
                    greeting: None,
                },
            ),
            op(
                "Door",
                "Shut the door with null, so that no other network links with this one by itself: only one somebody here names does (ConnectWith, Accept). SetDoor says the same, and can have a network ask instead. Who came in stays, with the roles it has. OpenDoor opens it. A door given here opens it too, as builds from before OpenDoor do: its welcome's op is then written as bytes and without its last field, the link. Whoever decides about links (Holder), or the validators' vote.",
                Op::Door { door: None },
            ),
            op(
                "SetDoor",
                "Say what becomes of a network that asks to connect and that nobody here has named. shut: it is told no, and nobody here hears of it. ask: it waits, and whoever holds this network's links (Holder) is asked for a yes or a no, the first in line at a time, at most 64 waiting. open: each is let in by itself and may use roles here; greeting is as OpenDoor's. A network somebody here named (ConnectWith, Accept, Decide) is let in whatever this says. Whoever is connected stays. Shut also forgets what waits, which is how a flood of requests is stopped. Whoever holds this network's links, or the validators' vote.",
                Op::SetDoor {
                    door: Position::Ask,
                },
            ),
            op(
                "ConnectWith",
                "Connect with another network by its address, which its people copy from its Crosspond screen, or an agent there reads with the query Address. roles are all this network lets it use here once it is connected, by the names the query Usable answers: name at least one, and one it could use before that you leave out is off. why, a sentence or two, is what its people read when they are asked. Usable's one_sided says which roles work with a yes from one side alone: for every other one each network says yes for itself. It answers once the other network has linked back, which its people may take days for, or with why it did not; Connection says how it stands meanwhile, and LookAgain tries again. The address ends in letters that name the network's computers and prove whom it leads to, and lets nobody in by itself. Never send a link that invites a person: everybody would read its secret here. Whoever holds this network's links, or the validators' vote.",
                Op::ConnectWith {
                    address: "duck://example-0a1b2c3d#AQEB".into(),
                    roles: vec!["crosspond/messaging".into()],
                    why: "Our two shops share suppliers, and we would like one room to talk in."
                        .into(),
                },
            ),
            op(
                "LookAgain",
                "Look once more for a network that ConnectWith reached no computer of (Connection's connecting, unreached), once what kept it from them is mended. Its people are asked nothing twice, and nobody here votes again. Connection says what the new try finds. Any account may send it. Refused not_found for a network this one connects with no more, wrong_state for one that was found already or whose people said no.",
                Op::LookAgain { network: NETWORK },
            ),
            op(
                "Accept",
                "Say yes to a network that asks, by its id: to connect at all, or to use one more role here. roles are those of what it asks for that it may use; the others it asks for are answered with a no. asked is the number of the request this answers (Connection's asks), and the op is refused once that request is over, so that an old answer decides nothing; null decides by hand, also for a network that has not asked yet and is then let in when it does. A role that no program here fills is refused. Decide changes one role later. Whoever holds this network's links, or the validators' vote.",
                Op::Accept {
                    network: NETWORK,
                    roles: vec!["crosspond/messaging".into()],
                    asked: Some(3),
                },
            ),
            op(
                "Decline",
                "Say no to what a network asks, by the number of its request (Connection's asks). One that asks to connect is kept out from then on, as by Refuse; for one that is connected, the roles it asked for stay shut and nobody here is asked about them again. Refused wrong_state once that request is over. Whoever holds this network's links, or the validators' vote.",
                Op::Decline {
                    network: NETWORK,
                    asked: 3,
                },
            ),
            op(
                "Refuse",
                "Keep a network out by its id: every link to it closes, what it was let use is forgotten, and whatever it asks from then on is refused with nobody here hearing of it. KeptOut lists who is. ConnectWith, Accept or a Decide that takes a role lets it in again, and a Decide part forgets the refusal alone. Whoever holds this network's links, or the validators' vote.",
                Op::Refuse { network: NETWORK },
            ),
            op(
                "Confirm",
                "Relay work: completes a link this network opened, by the proof that the other network has linked back. Any account may send it. Refused already_exists for one completed before, invalid_input for a proof that does not hold.",
                Op::Confirm {
                    link: LINK,
                    peer: 5,
                    header: header(),
                    opened: proof(),
                },
            ),
            op(
                "Genesis",
                "Only for a network whose crosspond was added after it was founded, where the query Genesis answers null: keep when it was founded, so that a network with an open door can take a link from this one. time is its genesis time in unix ms, as `ducktape status` on one of its computers shows it, and epoch_length its blocks an epoch. Whoever decides about links (Holder), or the validators' vote. Refused invalid_input, naming both ids, for a time that does not give this network's id.",
                Op::Genesis {
                    time: 1_793_681_541_919,
                    epoch_length: 64,
                },
            ),
            op(
                "Link",
                "Open a link this network's founding offered (Offered) with the computers that offer names. Prefer Reach, which asks that network who carries its links today. Whoever decides about links (Holder), or the validators' vote. Refused not_found for a network no offer names, already_exists while a link to it is open (To). Answers the link's number.",
                Op::Link { network: NETWORK },
            ),
            op(
                "Reach",
                "Link with a network that this one's founding offered (Offered), with nobody copying a key or an address: crosspond asks that network's public node at origin who carries its links now, and believes only what its own validators signed. It ends with the link open, or with why this try opened none, which Reaching keeps: once that is mended, Seek tries again. It goes over the public web, so egress must have that on. Whoever decides about links (Holder), or the validators' vote. While a link to that network is open it does nothing and ends at once. Refused not_found for a network no offer names, invalid_input for an origin that is no web address.",
                Op::Reach {
                    network: NETWORK,
                    origin: "https://harbor.example".into(),
                },
            ),
            of_role::<role::Op>("Seek"),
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
                "A program's own: as SendFor, with the cards (name, picture, what kind of account it is) of the sender and of each account in about beside the packet, as many as fit. A network that reads no cards gets the packet alone.",
                Op::SendAbout {
                    to: LINK,
                    port: "push".into(),
                    op: vec![24, 0],
                    deadline: None,
                    account: 18,
                    told: None,
                    about: vec![15, 21],
                },
            ),
            op(
                "Rows",
                "Relay work, and the one op by which a computer carries a link: rows of the other network's crosspond with their proofs. By it packets run here, answers come back, and this network learns where the other stands, who carries for it and that it closed. Any account may send it: a proof that does not hold refuses the frame whole, a packet ahead of the next one is not_yet, and one taken again changes nothing. The guide's `## What one network proves to another` names each row.",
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
                "Upkeep that crosspond books by itself: as an epoch opens, another look at each link that waits on its other end, and after an upgrade the next page of what rows of earlier builds need. Nobody has to send it; any account may.",
                Op::CarryOn,
            ),
            op(
                "DeliverCarded",
                "Relay work: packets of the other network with the cards of their accounts. A relay built before Rows sends it; one of today sends Rows. Any account; the proofs decide.",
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
                "Relay work: which packets the other network can read. A relay built before Rows sends it; one of today sends Rows. Any account; the proof decides.",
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
                "Relay work: brings the pictures that cards from a link still wait for (Waiting). Any account may send it while the link is open; one no card waits for, or not the one it names, refuses the frame.",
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
                "Relay work: writes down which versions of a protocol role this network speaks, read from the code of the program that fills it, so that linked networks can prove them. A halo sends it as that code changes; any account may.",
                Op::Spoken {
                    role: "crosspond/release".into(),
                },
            ),
            op(
                "Heard",
                "Relay work: the versions of a protocol role the other network speaks. A relay built before Rows sends it; one of today sends Rows. Any account; the proof decides.",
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
                "A program's own: the one that fills the protocol role port lets a link's network fetch these blobs, by id and length, as often as it asks while it may use port here: what it asks for while crosspond keeps it out ends as failed. Hold each for as long as you offer it, since crosspond holds none; Withdraw ends the offer. Refused not_found for a blob not held here at that length.",
                Op::Offer {
                    link: LINK,
                    port: "crosspond/release".into(),
                    blobs: vec![(abi::BlobId::Sha256([4; 32]), 1024)],
                },
            ),
            op(
                "Withdraw",
                "A program's own: the one that fills the protocol role port ends its offers of these blobs to a link.",
                Op::Withdraw {
                    link: LINK,
                    port: "crosspond/release".into(),
                    blobs: vec![abi::BlobId::Sha256([4; 32])],
                },
            ),
            op(
                "Request",
                "A program's own: the one that fills the protocol role port asks a link's network for a blob it offers, by sha256 id and length, and a computer here fetches it. Answers the request's number, and ends as the blob is here or can't be had. told, when given, is the start of an op crosspond then sends the program with the borsh of a Carried { request, blob, state } added: hold the blob in that op on a line of your own (blob_hold_on), since whoever brought it lets go. With no told, read Carriage and Cancel the request once done.",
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
                "Relay work, only for a computer that carries this network's links (Hosts): take an open request to fetch. Refused wrong_state once another took it.",
                Op::Claim { request: 1 },
            ),
            refused(
                "Serve",
                "An earlier build kept here that a linked network's request was served, and served no request twice, so one whose bytes were cut on their way was lost. A relay now judges each ask by its own network's rows, as often as it is asked, and lands nothing.",
            ),
            op(
                "Received",
                "Relay work, only for a computer that carries this network's links (Hosts): the one that claimed a request says its blob is here. Refused not_yet before blobs holds it.",
                Op::Received { request: 1 },
            ),
            op(
                "Failed",
                "Relay work, only for a computer that carries this network's links (Hosts): the one that claimed a request says why the blob will not come. Asking again is a new request.",
                Op::Failed {
                    request: 1,
                    why: "the stream closed".into(),
                },
            ),
            op(
                "Cancel",
                "A program's own: the one that asked ends its request, or drops the row of one that is over.",
                Op::Cancel { request: 1 },
            ),
            refused(
                "Said",
                "An earlier build's relay kept here what it had told a link once its letter was written, whether or not the other end heard it. A protocol role is now told a link until the other end's proven standing reaches the height the role's Spoken row was written at.",
            ),
            op(
                "Unspoken",
                "Relay work, only for a computer that carries this network's links (Hosts): note that the other network speaks nothing in a role this one waits to hear (Hears).",
                Op::Unspoken {
                    link: LINK,
                    role: "crosspond/release".into(),
                },
            ),
            op(
                "Period",
                "Bound how long, in ms, a link goes on trusting the validators it knows while the other network proves nothing newer: past that it takes nothing until a Repin. null, how every link starts, takes the bound away. A link nothing crosses for that long runs out too, so set it only where something does. Whoever decides about links (Holder), or the validators' vote. Refused not_found for no such link.",
                Op::Period {
                    link: LINK,
                    period: Some(14 * 24 * 60 * 60 * 1000),
                },
            ),
            op(
                "Meet",
                "Relay work: copies out of halo where this network's nodes meet, and which computers named in Halos run crosspond now, for linked networks to prove. A halo sends it as either changes; any account may.",
                Op::Meet,
            ),
            op(
                "Meets",
                "Relay work: where the other network's nodes meet. A relay built before Rows sends it; one of today sends Rows. Any account; the proof decides.",
                Op::Meets {
                    link: LINK,
                    height: 3,
                    header: Some(header()),
                    meeting: crate::Coordinators {
                        sequence: 1,
                        list: vec![crate::Coordinator {
                            key: vec![4; 32],
                            at: "meet.harbor.example:9100".into(),
                        }],
                    },
                    proof: proof(),
                },
            ),
            op(
                "Reported",
                "Relay work: where the other end of a link stands. A relay built before Rows sends it; one of today sends Rows. Any account; the proof decides.",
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
                "Relay work, only for a computer that carries this network's links (Hosts): keep which letter formats a link's other end reads, at most 64, and the newest both know.",
                Op::Letters {
                    link: LINK,
                    known: vec![[7; 32]],
                    met: Some([7; 32]),
                },
            ),
            op(
                "Learn",
                "Ask which versions of a protocol role a linked network speaks, open to it here or not, and for the record of each version this network lacks: what to read before you write a program that talks with theirs. The answer comes later by itself: Hears says where it stands, and Record holds each version's shapes. Any account; asking again asks anew. Refused invalid_input for a role not named crosspond/<name>, wrong_state for a closed link.",
                Op::Learn {
                    link: LINK,
                    role: "crosspond/release".into(),
                },
            ),
            op(
                "Recorded",
                "Relay work: the record of a protocol version this network asked for. Any account may bring it, since it must hash to that version (invalid_input otherwise); not_found where none waits for it.",
                Op::Recorded {
                    link: LINK,
                    version: [3; 32],
                    record: "{}\n".into(),
                },
            ),
            op(
                "Unrecorded",
                "Relay work, only for a computer that carries this network's links (Hosts): note that the other network holds no record of a protocol version (Hears).",
                Op::Unrecorded {
                    link: LINK,
                    version: [3; 32],
                },
            ),
            op(
                "Stands",
                "Relay work: what the other network tells every link of itself. A relay built before Rows sends it; one of today sends Rows. Any account; the proofs decide.",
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
                "Relay work: says where this end of a link stands anew, where that changed or went unheard for an epoch, so that the next letter carries it. Any account may send it; it writes nothing otherwise.",
                Op::Stand { link: LINK },
            ),
            op(
                "Stuck",
                "Relay work, only for a computer that carries this network's links (Hosts): say why a link's letters do not get through, which Link then answers in refused, or null once one did. way is away where the other network's computers are off or cut off, as the coordinator they meet at says, and not where one is on and only not reached: while every computer that carries the links says so, each packet that waits is announced once as away at its address, sent/<link>/<seq>.",
                Op::Stuck {
                    link: LINK,
                    way: Way::Away,
                    why: Some("none of its computers is on right now".into()),
                },
            ),
            op(
                "Closed",
                "Relay work: the other network closed this link, which closes it here. A relay built before Rows sends it; one of today sends Rows. Any account; the proof decides.",
                Op::Closed {
                    link: LINK,
                    height: 96,
                    header: None,
                    proof: proof(),
                },
            ),
            op(
                "End",
                "Upkeep that crosspond books by itself after a Close: ends the next page of what the link still held. Nobody has to send it; any account may. Refused wrong_state for an open link.",
                Op::End { link: LINK },
            ),
            op(
                "Unpaired",
                "Relay work, only for a computer that carries this network's links (Hosts): the other network answered that no link of its own is paired with this one, which closed before its other end was known, so nobody there is left to tell and Untold lists it no more. Refused wrong_state for an open link and for one whose other end is known.",
                Op::Unpaired { link: LINK },
            ),
            op(
                "Told",
                "Relay work, only for a computer that carries this network's links (Hosts): keep the newest letter format it reads, so that the other end is told.",
                Op::Told {
                    link: LINK,
                    newest: [7; 32],
                },
            ),
            op(
                "Later",
                "A program's own, sent while a packet to a protocol role runs in it: the answer comes after this run, with the Settle that names the same message, the number of the run's own cause. Packets after it go on, and a run that fails is answered with its refusal all the same. Refused not_found outside such a run.",
                Op::Later { message: 41 },
            ),
            op(
                "Settle",
                "A program's own: the answer to a packet it said Later of, in the port's own wire, or a refusal. The other network hears it as if the run had just ended so. Refused wrong_state for a packet it said no Later of.",
                Op::Settle {
                    message: 41,
                    result: Ok(Vec::new()),
                },
            ),
            op(
                "Watch",
                "A program's own: the one that fills the protocol role port names the op it is sent once as this link closes. It is for work that waits on the other network with no packet or request outstanding, since those are told of their own ends. One a link and role: a newer one takes its place. Refused wrong_state for a closed link.",
                Op::Watch {
                    link: LINK,
                    port: "crosspond/release".into(),
                    told: vec![1, 0],
                },
            ),
            of_role::<role::Op>("BringCard"),
            op(
                "BringCards",
                "Upkeep that crosspond books by itself once a linked network takes changed cards: brings it those that changed before. Nobody has to send it; any account may.",
                Op::BringCards {
                    link: LINK,
                    after: None,
                },
            ),
            op(
                "Run",
                "crosspond's own, refused from anyone else: runs a packet's op on the program that fills its role and answers for it.",
                Op::Run {
                    link: LINK,
                    seq: 41,
                    packet: [7; 32],
                    account: 18,
                    port: "forge".into(),
                    op: Vec::new(),
                },
            ),
            op(
                "Ended",
                "awaits' own, refused from anyone else: brings crosspond how a packet's op ended, for the other network to hear.",
                Op::Ended {
                    link: LINK,
                    seq: 41,
                    packet: [7; 32],
                    brought: brought(),
                },
            ),
            op(
                "Wrote",
                "Relay work, only for a computer that carries this network's links (Hosts): keep which letter it last wrote over a link, so that none is written twice in an epoch.",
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
            of_role::<role::Query>("Link"),
            query(
                "Outbound",
                "What this network still owes a link's other end: the packets not answered yet, in order. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Outbound {
                    to: LINK,
                    after: 0,
                    limit: None,
                },
            ),
            query(
                "Receipts",
                "Every packet taken over a link after a number, with its result, all at once: read Receipted, which answers a page.",
                Query::Receipts {
                    from: LINK,
                    after: 0,
                },
            ),
            query(
                "Receipted",
                "The packets taken over a link and what came of each here, in order; no result where one still runs. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Receipted {
                    from: LINK,
                    after: 0,
                    limit: Some(8),
                },
            ),
            of_role::<role::Query>("Status"),
            query(
                "Ports",
                "Every role opened with Port and its links, all at once: read Ported, which answers a page.",
                Query::Ports,
            ),
            query(
                "Ported",
                "The roles opened with Port, each with its whole list of links: read it before you send Port, which replaces that list. A role that came with the Door or that takes every link stands only in Links' roles, and OpenedBy tells which. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Ported {
                    after: None,
                    limit: Some(8),
                },
            ),
            of_role::<role::Query>("Links"),
            query(
                "Home",
                "This network's id, which another network's people need to link with it.",
                Query::Home,
            ),
            query(
                "Linked",
                "The links, closed ones too, to networks that call themselves name, which two may; LinkedAs finds one by what it is called here. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Linked {
                    name: "harbor".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            of_role::<role::Query>("To"),
            answered_as(
                "Linked",
                "Takes",
                "The open links whose packets a role takes here, by its Port, by the Door they came through or because its program takes every link: whom a program that fills the role can tell something. A page can hold fewer than limit while next names a link. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Takes {
                    role: "crosspond/profile".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            of_role::<role::Query>("Holder"),
            query(
                "Relays",
                "Who carries for each linked network: the computers its link knows now. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Relays {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Door",
                "What a network gets that links with this one by itself: the roles and the welcome. null while the door is shut, when only an op here opens a link.",
                Query::Door,
            ),
            query(
                "Halos",
                "The computers named to carry this network's links, which another network's people need to link with it. Hosts says which of them do.",
                Query::Halos,
            ),
            query(
                "Hosts",
                "Which computers can carry this network's links, by node key. One does while named (Halos names it) and runs (crosspond is placed on it) are both true. named alone lost its placement, which halo's PlaceWithin gives back, or its slot waits for something its computer has to allow; runs alone needs Halos. A page can hold fewer than limit, or none, while next names a key. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Hosts {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Low",
                "The packet number below which this network holds the other end's answer to all it sent over a link, by which that end drops their receipts; null before any.",
                Query::Low { to: LINK },
            ),
            query(
                "Offered",
                "The networks this one's founding offered to link with, each with its id, name, the roles the link would carry (ports) and what it would trust. To names the link once there is one, and Reach opens it. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Offered {
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Genesis",
                "This network's name, founding time and epoch length, which another network's people need to link with it. null on one whose crosspond was added later and got no Genesis op yet; the epoch length is null where the founding named none.",
                Query::Genesis,
            ),
            query(
                "Introduction",
                "What an earlier build's founding prepared for a link, whose origin is what Reach takes; null without one and once that link is open.",
                Query::Introduction,
            ),
            query(
                "PeerReads",
                "Which packets a link's other end proved it reads: 1 for packets with cards, 2 for ones that bring changed cards as well; null until it proved any.",
                Query::PeerReads { link: LINK },
            ),
            query(
                "Cards",
                "The cards sent along with a packet still owed over a link; null for one without, or answered already.",
                Query::Cards { to: LINK, seq: 1 },
            ),
            query(
                "Waiting",
                "The accounts of a link's network whose picture has not come yet, each with the picture its card names. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Waiting {
                    link: LINK,
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Spoken",
                "The versions of a protocol role this network has written down that it speaks, oldest first, as other networks prove them; null for none.",
                Query::Spoken {
                    role: "crosspond/release".into(),
                },
            ),
            answered_as(
                "Spoken",
                "Speaking",
                "The versions of a protocol role the code of its program speaks right now, oldest first: what Spoken will hold; null for none.",
                Query::Speaking {
                    role: "crosspond/release".into(),
                },
            ),
            answered_as(
                "Spoken",
                "Heard",
                "The versions of a protocol role a link's other end proved it speaks, oldest first; null until it proved any, which Learn asks for.",
                Query::Heard {
                    link: LINK,
                    role: "crosspond/release".into(),
                },
            ),
            query(
                "Offers",
                "The blobs a protocol role's program offers to a link, each with its length. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Offers {
                    link: LINK,
                    port: "crosspond/release".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Carriage",
                "How a request for a blob stands: Open, Claimed by a computer's key, Received, Failed with why, or Cancelled, with what was asked and by which program. null for none, and once the asker took the news of its end.",
                Query::Carriage { request: 1 },
            ),
            answered_as(
                "Carriages",
                "Open",
                "The requests for blobs that no computer has claimed yet. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Open {
                    after: None,
                    limit: Some(8),
                },
            ),
            answered_as(
                "Carriages",
                "Claimed",
                "The requests for blobs that one computer, by its node key, claimed and has not ended. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Claimed {
                    key: vec![5; 32],
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Trust",
                "How long a link goes on trusting the validators it knows: period in ms, null for no end, as every link starts, and since, the block time in ms it counts from, null where not known yet. null for a number no link has.",
                Query::Trust { link: LINK },
            ),
            query(
                "Delegated",
                "For a program that takes packets: the link the message it is handling came over, where the program of the same role there sent it, or null for one an account sent. message is the number in the program's own cause, never one in the op.",
                Query::Delegated {
                    message: 1,
                    port: "push".into(),
                },
            ),
            query(
                "Meeting",
                "Where this network's nodes meet, as linked networks are told: the coordinators halo names; null before any.",
                Query::Meeting,
            ),
            of_role::<role::Query>("Meets"),
            answered_as(
                "Letters",
                "Letters",
                "The letter formats a link's other end reads, and met, the newest of them both ends know; a met of null means that nothing can be written until one side updates. null until that end said any.",
                Query::Letters { link: LINK },
            ),
            query(
                "Hears",
                "What a linked network speaks in each protocol role this one hears from it. waiting: no answer yet; unspoken: it speaks none; else the versions it proved, with those whose records are still awaited (recording) or that it holds none of (unrecorded). Record reads each version's shapes. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::Hears {
                    link: LINK,
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "Record",
                "The op and answer of a protocol role in one version, as the JSON of their borsh shapes: what a program that talks with that version is written from. null where neither the role's program here nor a linked network brought it, which Learn asks for.",
                Query::Record {
                    role: "crosspond/release".into(),
                    version: [3; 32],
                },
            ),
            query(
                "EveryLink",
                "Whether a role's program takes it from every linked network by its own code, with no Port: that program, and the op crosspond tells it a new link by. null where each network opens the role itself.",
                Query::EveryLink {
                    role: "crosspond/profile".into(),
                },
            ),
            query(
                "Reaching",
                "How a link that Reach was sent for stands while it is not open: the node asked, the number of the newest try, and why that one opened none, null while it is under way. null where none is being opened, or it is open (To).",
                Query::Reaching { network: NETWORK },
            ),
            query(
                "Position",
                "What becomes of a network that asks to connect and that nobody here has named: shut, ask or open, with the roles an open door gives (SetDoor).",
                Query::Position,
            ),
            query(
                "Connections",
                "Each network this one is connected with, connects with or has answered, by its id: its name, its newest open link, what it may use here (ours) and what this network may use there (theirs, null until it proved it), what it asks for (asks, with the number Accept and Decline take), how a ConnectWith to it stands (connecting) and why nothing gets through (stuck: while connecting is asking, why its people have not been asked). In ours and theirs, named is a yes to that network, door a yes the door gave by itself, declined a no. A page: on from after, at most limit (64 if omitted or larger).",
                Query::Connections {
                    after: None,
                    limit: Some(20),
                },
            ),
            answered_as(
                "Connections",
                "Asking",
                "Only the networks that wait here for an answer, as Connections lists each.",
                Query::Asking {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Connection",
                "One network as Connections lists it, by its id; null where nothing was ever said to it or by it.",
                Query::Connection { network: NETWORK },
            ),
            query(
                "LinkPreviews",
                "What links into crosspond are called, by the parts after the program: [network, <id>], the id in 64 hex digits, reads as that network's name, whether it is connected, asks to be or is kept out, [link, <n>] as the name of the network that link leads to, and [channel, <id>, https, <its public node>] as the switch for the channel both networks share, for one this network was offered as it was founded or a link is open to; null for one this network knows nothing of and for any other path. One unless page says more; go on with next.",
                Query::LinkPreviews(::store::labels::LinkPreviews {
                    paths: vec![vec!["network".into(), abi::hex(&NETWORK)]],
                    page: ::store::PageRequest::first(20),
                }),
            ),
            query(
                "LinkActions",
                "What reader may send from the switch for the channel this network shares with another one, whose link is [channel, <id>, https, <its public node>] with the id in 64 hex digits: Turn on, which links the two networks where no link is open and lets that one's messages in here; Turn off, which lets them in no more and leaves the link; and Try again where the last try opened no link, which any account may. The first two are the reader's own vote where theirs is all it takes, else a request to everybody who votes. Empty for a network this one was neither offered as it was founded nor has a link open to, and for every other path.",
                Query::LinkActions {
                    path: vec![
                        "channel".into(),
                        abi::hex(&NETWORK),
                        "https".into(),
                        "net.example.org".into(),
                    ],
                    reader: 7,
                },
            ),
            query(
                "KeptOut",
                "The networks Refuse or a Decline keeps out, with the name each went by.",
                Query::KeptOut {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Address",
                "This network's address, for whoever wants to connect with it: give it to people of the other network, who paste it on their Crosspond screen or send ConnectWith with it. It names this network, its computers and who validates it now, and lets nobody in: SetDoor and Accept decide that. Read it anew each time, since it goes out of date with the computers in it. null while no computer carries this network's links (Hosts).",
                Query::Address,
            ),
            query(
                "Usable",
                "The roles a linked network can be let use here, each with the title and the sentence crosspond says of it. A protocol role crosspond has no words for goes by its own name, with no sentence. from_all is taken from every linked network by its program and needs no yes; one_sided works with a yes here alone, without one at the other network.",
                Query::Usable,
            ),
            query(
                "RoleFrom",
                "Whether another network's packets for role are taken here, by that network's id. open is the newest open link they are taken over, once its other end is known, whatever opened the role to them: this network naming it, the door it came in through or the role's own program (EveryLink). decided says whether this network named it for the role, by whichever op (Accept, ConnectWith, Decide, Port): with open null the yes is given and waits for a link.",
                Query::RoleFrom {
                    network: NETWORK,
                    role: "crosspond/messaging".into(),
                },
            ),
            query(
                "LinkedWith",
                "How this network is linked with another, by that network's id: open is the newest open link to it, null once every link to it is closed. Null where the two were never linked, and while the first link is still being opened, its other end not known yet: Reaching says how that stands, and To lists every link.",
                Query::LinkedWith { network: NETWORK },
            ),
            of_role::<role::Query>("Untold"),
            of_role::<role::Query>("Unlinked"),
            query(
                "Called",
                "What a linked network is called on this one, and the name to use for it: its own (harbor), or with the first digits of its id where another goes by that name already (harbor-5b82d975). It never changes. null for a number no link has, and for a name no duck:// link can begin with: say link 3 there.",
                Query::Called { link: LINK },
            ),
            answered_as(
                "Linked",
                "LinkedAs",
                "The links, closed ones too, to the network that is called so here, as Called answers it. A page: on from `after`, at most `limit` (64 if omitted or larger); next goes on.",
                Query::LinkedAs {
                    called: "harbor-5b82d975".into(),
                    after: None,
                    limit: Some(8),
                },
            ),
            query(
                "OpenedBy",
                "What lets a linked network use one role here: name, this network named it for the role (ConnectWith, Accept, Decide, Port, or as it opened the link); door, it came in by itself through the Door, which gives the role to every newcomer; program, the role's program takes every link (EveryLink). The first of these that holds, so name where a link the door let in was named since. null where the role is not open to the link, the link is closed, or there is none. A program that fills a role may give a newcomer less than a network named for it: chat opens the shared room by itself only for one that is named.",
                Query::OpenedBy {
                    link: LINK,
                    role: "crosspond/messaging".into(),
                },
            ),
        ]
    }
}

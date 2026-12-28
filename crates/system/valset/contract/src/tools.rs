//! What valset tells an agent of its ops and queries: a marker carries each variant's words and a
//! working value of it, apart from the shapes core reads.
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example};

use crate::{Motion, Op, PageRequest, Query, Voted};

pub const ENDS: &str = "\
    Enroll at_once\nLeave at_once\nVote later\nSetHalo at_once\nClearHalo at_once\n\
    Declare at_once\nWithdrawInvite at_once\nUnvote at_once\nCarry at_once\nLapse at_once\n\
    Tell at_once\nVoteSince later\nAsk later\nDecline at_once\nTellAsked at_once\n\
    CarryTogether at_once\nBegun at_once\nReplaceAsked at_once\nCarryOn at_once\n\
    TellPassed at_once\nTakenOut at_once\n";

pub struct Ops;

const KEY: [u8; 32] = [7; 32];

fn told(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

impl Described for Ops {
    const RETURNS: &'static [Return] = &[
        returns::<Voted>("Vote"),
        returns::<Voted>("Unvote"),
        returns::<Voted>("VoteSince"),
    ];
    const ABOUT: &'static str = "The network's governance: who validates, who may join, and the votes that make changes no single account may. Use it to see which computers belong to the network, by key (Members), to let one in, and when a change needs the validators' vote (a system program's upgrade, a role program's op): each validator casts their own vote, so ask for it with Ask, or through approvals, naming the person who manages each validator's computer, on a small network often the very person who asked you. Who validates and who resides on the network, by ed25519 key: a key enrolls as a resident through an open door or with a validator's invite, and the validators' vote, by more than two thirds of them, promotes, demotes or removes a member (a computer that was sold or lost goes out of the network whole by halo's TakeOut, this with it), opens or closes the door, says whether whoever holds no account here may read (QueryPolicy), sets the protocol schedule, puts up the web app every node serves, limits what a run and a block may spend, moves the member cap or the block time, or sends a role's program an op. The guide's ## Letting a computer in says what both sides do.";

    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Enroll",
                "Enroll the signing key as a resident, with the address its node answers at, if it has one, and its halo, the host:port other members dial (no loopback or unspecified host). A node with no address others can dial, such as one behind a home router, gives an empty halo: members then meet it by its key, as after ClearHalo, through the network's coordinators. A member that enrolls again replaces its address and halo. While the door is closed it takes an invite a validator signed for this network, unexpired and not yet redeemed; refused once the network holds as many members as its cap (MemberCap).",
                Op::Enroll {
                    address: Some("wss://node.example:443".into()),
                    halo: "node.example:9100".into(),
                    invite: None,
                },
            ),
            told(
                "Leave",
                "The signing key gives up its membership, its pending promote, demote and remove motions gone with it, and the votes it cast; a motion that then holds more than two thirds of the validators left is enacted at once. The last validator cannot leave. The computer stays on halo's list if it is there and goes on running what is placed on it; halo's TakeOut takes it out of the network whole, this with it.",
                Op::Leave,
            ),
            told(
                "Vote",
                "Use it for any change only the validators together may make, such as upgrading a system program (a Role op to programs) or admitting a member; where the validators are people, ask them all at once with Ask, or with a Role op through approvals as a vote target, which brings what the op came to back to you. Vote for a motion, as a validator's node key or as the account that manages the active program account a validator's node key sits on (each validator it manages votes, except on UpgradeVouched, which an account that manages several is refused). A motion passes once more than two thirds of the seated validators voted for it (n - (n - 1) / 3 of n), and is enacted at once: Promote a resident, Demote or Remove a member but never the last validator (Remove takes its membership alone: a Role op to halo, TakeOut, takes the computer out of the network whole, off halo's list and out of what every program kept of it), open or close the Door, set whom the network answers with Queries (Signed, any key that signs; Open, unsigned queries too; Closed, its own accounts and computers alone, which shuts the Door in the same op, keeps it shut while it stands, and is refused before protocol 23 is in force, since a node from before it goes on answering anyone; a motion naming the current policy is refused), import a ledger's protocol history once, choose a later protocol and its activation block with Upgrade or, at the first block it can begin once the vote passes, with Begin (each refused while fewer than a quorum of the validators' nodes say they execute it, naming the others; where the protocol in force is older than the one nodes began to say it at, vote UpgradeVouched instead, and only if the node you validate with executes that version: a node that does not stops there. It speaks for one node, so whoever manages several validators votes it with each node's own key, ducktape vote protocol upgrade on each), move every node and halo to a new core with CoreUpdate (previous, the number the Decisions query answers now, and each platform's node and halo binary, every one held here at its length; it is refused, and its votes are void, once any later decision passed; the protocol version stays as it is, until an Upgrade begins a newer one that core executes), name binaries for the latest adopted protocol version alone with Core, refused while a CoreUpdate is the latest decision, put up the web app every node serves under /app with Web (its archive held here as a blob of kind web; the one it replaces stays held, so a vote for that one goes back), or put it up with WebUpdate in place of the web app that vote names as previous, void once the network serves another, move a Setting (Limits: the fuel one frame may spend, one for each instruction it runs and about one for each nanosecond a node works for it, the memory_bytes one run may hold and the block_fuel one block may spend, all three at once, or null to run without limits, never below what a vote itself needs to run; BlockTime: the milliseconds between blocks; PreparationMemory: the bytes a validator's node may use to prepare one new code; these three in force from the first block of the next epoch; MemberCap: the most members the network admits, 1 to 1024, at once; each refused while the protocol this epoch ends on does not enforce it, and for what already stands), send a Role's program op as the vote, or vote for several of these at once with Together, whose parts are core, web and role: one vote and one count for all of them, after which the core and the web app are taken up, then each role part's op is sent in the order given, and a part that can no longer be carried out is left out, with why in Decision; a role part's with names the programs whose change in an earlier part it is for, and it is sent only if none of them was left out. A validator stands by its latest word: its vote takes back its own vote for any other motion that changes nothing this one does not change too, such as an older core or older code for the same programs, and once a motion passes every such other one is over. Answers how it stands: counted with votes and needed, or enacted. For a Role op enacted means it was sent: what became of it is the vote's end, and Decision answers it for the same motion. A vote stays until the motion passes, Unvote takes it back, its validator loses its seat or a later decision leaves the motion no way to pass. The vote's end comes to its caller when the motion passes, with what its op came to in the role's program, or when it can't pass any more, with why. For a motion you read as waiting, or were asked to vote on, send VoteSince: a Vote that comes after it passed opens it anew.",
                Op::Vote(Motion::Door { open: false }),
            ),
            told(
                "SetHalo",
                "Set the signing member's halo, the host:port other members dial.",
                Op::SetHalo {
                    halo: "node.example:9100".into(),
                },
            ),
            told(
                "ClearHalo",
                "The signing enrolled member explicitly has no direct halo address. Its registered address and membership stay unchanged; SetHalo, or enrolling again with a halo address, undoes this, as do leaving or removal; enrolling again with an empty halo leaves it so. Other members reach it through the existing relay or punch path.",
                Op::ClearHalo,
            ),
            told(
                "Declare",
                "The signing member declares the node-wire extensions its node reads, replacing what it declared before; an empty list clears it. Each name is 1 to 64 bytes of a-z, 0-9 and -, and one declaration names at most 100 (halo's lane-name and page bounds). Peers read every member's declaration and use an extension only with a peer that declares it, so a node declares one only while it runs code that reads it. A node declares stated (stated fetch) itself through $carrier.",
                Op::Declare {
                    speaks: vec!["stated".into()],
                },
            ),
            told(
                "WithdrawInvite",
                "The validator that signed an invite takes it back by its nonce, before anyone redeems it: whoever holds the invite can no longer enroll with it. Refused once it was redeemed or withdrawn.",
                Op::WithdrawInvite { nonce: [7; 16] },
            ),
            told(
                "Unvote",
                "Take back what you voted for a motion that has not passed: as a validator's node key its own vote, as the account that manages validators' accounts each vote cast for them. A motion no validator votes for any more is gone. Refused once the motion passed, naming the block; where none of those votes stands it changes nothing. Answers counted, with the votes left and needed.",
                Op::Unvote(Motion::Door { open: true }),
            ),
            told(
                "Carry",
                "valset's own: the run a passed Role motion's op goes out to the role's program in. Refused from anyone else.",
                Op::Carry {
                    role: "programs".into(),
                    op: vec![0],
                },
            ),
            told(
                "Lapse",
                "valset's own, booked for the block a protocol motion begins at: each open motion that can no longer pass ends. Refused from anyone else.",
                Op::Lapse,
            ),
            told(
                "Tell",
                "This program's own, refused from anyone else: it books one for the next block after an op that moved a vote or a seat, and the run tells each account that manages a validator still to vote, through the notifications role. The run is apart from the vote, so nothing it is refused costs a vote.",
                Op::Tell,
            ),
            told(
                "VoteSince",
                "Vote for a motion as you knew the network once block since had run: the height the Waiting page answered, or the block before the one you were asked in. It is Vote in all but one thing: where the motion passed in a later block, others decided it while you were at it, so nothing is voted and it answers enacted, where a Vote would open the motion again with yours alone. Decision with the same motion says at which block it passed and what became of it.",
                Op::VoteSince {
                    motion: Motion::Door { open: true },
                    since: 5_820_000,
                },
            ),
            told(
                "Ask",
                "Use it to have the validators' people vote for a motion, any of Vote's: each account that manages a validator still to vote gets one request at the approvals role, whose Approve sends that person's own vote and whose Decline sends Decline. note is what the motion brings, in plain words with no ids, and stands on the request under a headline that names you and the motion; valset adds what a vote does, whether it can be taken back and what declining means. valset withdraws what still waits once the motion passes or can pass no more, and asks a validator seated meanwhile. An ask takes the place of an earlier one that changes nothing the new one does not change too (an older core, web app or rules, or older code for the same programs), and the files a motion brings are held here while it is asked. Where an Upgrade or a Begin is decided first, or the last decision is not active yet, a core is asked for once that one is active. Asked again, a motion asks those who declined it once more; a request still open that says the same, the same account asking with the same note, stays as it is. It is over, for whoever asked, once the motion passed (and its op ran), can pass no more, had its place taken, or was declined by someone it cannot pass without. Any account. Refused where nothing fills the approvals role, where Vote would refuse the motion, and where nobody is left to ask. The Asked query tells whose answer it waits on.",
                Op::Ask {
                    motion: Motion::Door { open: true },
                    note: "Anyone can then add a computer without an invite.".into(),
                },
            ),
            told(
                "Decline",
                "Turn down the request to vote for a motion (Ask), as the account it was asked of: it leaves your list, and you hear of the motion again only if someone asks for it anew. It is no vote against it: a motion passes by the votes for it alone. Declined already, it stays so. Refused where no request for the motion waits on you.",
                Op::Decline(Motion::Door { open: true }),
            ),
            told(
                "TellAsked",
                "Ask who has still to vote for each motion Ask asked for, and take back each request nobody has to answer any more. valset sends it itself, a page a run, as a vote or a seat moves and as a decision people wait for is active. Send it with after null once you took a validator's votes on (identity's AddKey put its node key on an account you manage), so that each vote already open is asked of you too. Refused from whoever votes for no validator, and with an after from anyone but valset.",
                Op::TellAsked { after: None },
            ),
            told(
                "CarryTogether",
                "valset's own: the run a passed Together's Role parts go out to their programs in. Refused from anyone else.",
                Op::CarryTogether(vec![crate::Part::Role {
                    role: "programs".into(),
                    op: vec![0],
                    with: Vec::new(),
                }]),
            ),
            told(
                "Begun",
                "valset's own, booked for the block newer rules begin at: announces them at valset/rules. Refused from anyone else.",
                Op::Begun,
            ),
            told(
                "TellPassed",
                "Sent by valset itself, once a vote that passed has been carried out and a part of it was not: tells who asked for the vote and the people who vote what was left out. Refused from anyone else.",
                Op::TellPassed { vote: vec![7; 32] },
            ),
            told(
                "TakenOut",
                "Sent by the program that fills the halo role, as its TakeOut takes a computer out of the network whole, once for each key the computer has: a member's key leaves as it would by its own Leave, under the same refusals, which then refuse the TakeOut, and a vote to take that key out that still waits is dropped with the requests for it. A key that is no member's has no seat to give up. Refused from anyone else.",
                Op::TakenOut { key: KEY.to_vec() },
            ),
            told(
                "ReplaceAsked",
                "valset's own, a page a run: takes back the requests for motions that change nothing the motion does not change too, where one frame could not look at all of them. Refused from anyone else.",
                Op::ReplaceAsked {
                    motion: Motion::Door { open: true },
                    since: 0,
                    after: ("web".into(), vec![0; 32]),
                },
            ),
            told(
                "CarryOn",
                "The next page of what valset's rows from earlier builds need. An upgrade starts it and valset books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account.",
                Op::CarryOn,
            ),
        ]
    }
}

pub(crate) fn validators() -> Query {
    Query::Validators
}

pub(crate) fn members() -> Query {
    Query::Members
}

pub(crate) fn memberships() -> Query {
    Query::Memberships {
        page: PageRequest::default(),
    }
}

pub(crate) fn membership() -> Query {
    Query::Membership { key: KEY.to_vec() }
}

pub(crate) fn motions() -> Query {
    Query::Motions {
        page: PageRequest::default(),
    }
}

pub(crate) fn voices() -> Query {
    Query::Voices { key: KEY.to_vec() }
}

pub(crate) fn query_policy() -> Query {
    Query::QueryPolicy
}

pub(crate) fn halo_cleared() -> Query {
    Query::HaloCleared
}

pub(crate) fn protocol_start() -> Query {
    Query::ProtocolStart
}

pub(crate) fn upgrades() -> Query {
    Query::Upgrades {
        page: PageRequest::default(),
    }
}

pub(crate) fn speaks() -> Query {
    Query::Speaks { key: KEY.to_vec() }
}

pub(crate) fn core() -> Query {
    Query::Core { version: 2 }
}

pub(crate) fn decision() -> Query {
    Query::Decision {
        motion: Motion::Role {
            role: "programs".into(),
            op: vec![0],
        },
    }
}

pub(crate) fn waiting() -> Query {
    Query::Waiting {
        page: PageRequest::default(),
    }
}

pub(crate) fn web() -> Query {
    Query::Web
}

pub(crate) fn protocol_at() -> Query {
    Query::ProtocolAt { height: 1200 }
}

pub(crate) fn limits() -> Query {
    Query::Limits
}

pub(crate) fn running() -> Query {
    Query::Running {
        page: PageRequest::default(),
    }
}

pub(crate) fn decisions() -> Query {
    Query::Decisions
}

pub(crate) fn member_cap() -> Query {
    Query::MemberCap
}

pub(crate) fn block_time() -> Query {
    Query::BlockTime
}

pub(crate) fn preparation_memory() -> Query {
    Query::PreparationMemory
}

pub(crate) fn turns() -> Query {
    Query::Turns
}

pub(crate) fn ballots() -> Query {
    Query::Ballots {
        page: PageRequest::default(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec![crate::OBJECT.into(), "07".repeat(32)]],
        page: PageRequest::default(),
    })
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(::store::standings::LinkStandings {
        paths: vec![vec![crate::OBJECT.into(), "07".repeat(32)]],
        page: PageRequest::default(),
    })
}

pub(crate) fn rules_asked() -> Query {
    Query::RulesAsked
}

pub(crate) fn passed() -> Query {
    Query::Passed { vote: vec![7; 32] }
}

pub(crate) fn all_passed() -> Query {
    Query::AllPassed {
        page: PageRequest::default(),
    }
}

pub(crate) fn asked() -> Query {
    Query::Asked {
        page: PageRequest::default(),
    }
}

pub(crate) fn door() -> Query {
    Query::Door
}

pub(crate) fn words() -> Query {
    use notifications_contract::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::OBJECT, "07".repeat(32))
                    .expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 18,
            reason: Reason::Assignment,
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(21),
            cause: Cause::Direct,
            height: 4_200_000,
        })),
    }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["core".into()]],
        page: PageRequest::default(),
    })
}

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
    TellPassed at_once\nTakenOut at_once\n\
    CastEntrusted at_once\nCastRefused at_once\n\
    EpochOpened at_once\nAskFrom later\nTellAskers at_once\n";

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
    const ABOUT: &'static str = "Which computers make up this network, and the votes that decide what no single account may. Reach for it when somebody wants to open the network to the public, reach it away from home or change who may join or read it, wants another computer in the network or one out of it, asks what is lost when the computer it runs on breaks, asks who decides or validates here, wants to change what the whole network runs on (how fast blocks come, its limits, its own software), or when an op was refused because only the validators' vote may do it. A change passes with more than two thirds of the validators, and Ask puts it before every person whose vote it needs, with what it brings in your words: on a small network that is often the very person who asked you. Asked says whom one waits on, Decision what came of it. Its members are computers: people and agents are accounts, which identity invites; what a computer does here, and taking one out for good, is halo's; which programs run is programs'. In the guide: `## Opening the network to the public`, `## Letting a computer in`, `## Be ready to lose the only computer`, `## Make a computer a validator, or take it out`, `## Have the validators decide something`, `## Change what the network runs on`, `## When a vote does not pass`.";

    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Enroll",
                "A computer's own, signed by its node key as it joins, which `ducktape run --join` sends: nobody sends it for a computer. It becomes a resident, which follows the network and does not vote. address is where its node answers, if anywhere, and halo the host:port other computers reach it at, never a loopback one; empty for one behind a home router, which the others then meet by its key. A member that enrolls again replaces both. Refused while the network is full (MemberCap), and, while the Door is closed, without an invite a validator signed for this network that has not expired, been used or been taken back: the guide's `## Letting a computer in` says how one is made.",
                Op::Enroll {
                    address: Some("wss://node.example:443".into()),
                    halo: "node.example:9100".into(),
                    invite: None,
                },
            ),
            told(
                "Leave",
                "A computer's own, signed by its node key: it gives up its membership, the votes it cast and every waiting motion about it. A motion that then has enough of the validators left passes at once, a promote once its computer said that it follows the network. Refused for the last validator, and, where other validators changed in this epoch already, for one whose leaving would keep phones and linked networks from following the network: keep the computer on and send it again from the block the refusal names. The computer stays on halo's list and goes on with what is placed on it, so to take one out of the network for good send halo's TakeOut instead, which does this too.",
                Op::Leave,
            ),
            told(
                "Vote",
                "Use it for any change only the validators together may make, such as upgrading a system program (a Role op to programs) or admitting a member; where the validators are people, ask them all at once with Ask, or with a Role op through approvals as a vote target, which brings what the op came to back to you. Vote for a motion, as a validator's node key, or as the person whose account a validator's node key sits on or who manages the active program account it sits on (each such validator votes, except on UpgradeVouched, which an account with several is refused). A motion passes once more than two thirds of the seated validators voted for it (n - (n - 1) / 3 of n), and is enacted at once, but for a Promote and for a change of validators that comes too soon after others. Promote a resident (it waits after its votes for the computer's own node to say that it follows the network, however long that takes, while the network runs on as before, so the vote that completes them answers counted with votes at needed, and the computer is a validator once its word came; refused for a computer that never said so, and on a network with no limit on a run's memory, where two validators could come to different results: Seating says how one stands; with two or three validators a network stops whenever one of them is off, so say that to whoever decides, and propose it by yourself only once Candidates counts enough computers), Demote or Remove a member but never the last validator (a phone or a linked network follows the network from one epoch's validators to the next ones only while more than a third of those it knows sign on, so where seats changed in this epoch already, a Promote, a Demote, a Remove or a TakeOut that would leave too few of them is kept with its votes and carried out by itself as the next epoch opens: Waiting answers the block as from, and a computer that is to go stays on until it is gone from EpochValidators; Remove takes its membership alone: a Role op to halo, TakeOut, takes the computer out of the network whole, off halo's list and out of what every program kept of it), open or close the Door, set whom the network answers with Queries (Signed, any key that signs; Open, unsigned queries too; Closed, its own accounts and computers alone, which shuts the Door in the same op, keeps it shut while it stands, and is refused before protocol 23 is in force, since a node from before it goes on answering anyone; a motion naming the current policy is refused), import a ledger's protocol history once, choose a later protocol and its activation block with Upgrade or, at the first block it can begin once the vote passes, with Begin (each refused while fewer than a quorum of the validators' nodes say they execute it, naming the others; where the protocol in force is older than the one nodes began to say it at, vote UpgradeVouched instead, and only if the node you validate with executes that version: a node that does not stops there. It speaks for one node, so whoever manages several validators votes it with each node's own key, ducktape vote protocol upgrade on each), move every node and halo to a new core with CoreUpdate (previous, the number the Decisions query answers now, and each platform's node and halo binary, every one held here at its length; it is refused, and its votes are void, once any later decision passed; the protocol version stays as it is, until an Upgrade begins a newer one that core executes), name binaries for the latest adopted protocol version alone with Core, refused while a CoreUpdate is the latest decision, put up the web app every node serves under /app with Web (its archive held here as a blob of kind web; the one it replaces stays held, so a vote for that one goes back), or put it up with WebUpdate in place of the web app that vote names as previous, void once the network serves another, move a Setting (Limits, never null while more than one computer validates: the fuel one frame may spend, one for each instruction it runs and about one for each nanosecond a node works for it, the memory_bytes one run may hold, well below the memory of the smallest computer that validates, and the block_fuel one block may spend, all three at once, or null to run without limits, never below what a vote itself needs to run; BlockTime: the milliseconds between blocks; PreparationMemory: the bytes a validator's node may use to prepare one new code; these three in force from the first block of the next epoch; MemberCap: the most members the network admits, 1 to 1024, at once; each refused while the protocol this epoch ends on does not enforce it, and for what already stands), send a Role's program op as the vote, or vote for several of these at once with Together, whose parts are core, web and role: one vote and one count for all of them, after which the core and the web app are taken up, then each role part's op is sent in the order given, and a part that can no longer be carried out is left out, with why in Decision; a role part's with names the programs whose change in an earlier part it is for, and it is sent only if none of them was left out. A validator stands by its latest word: its vote takes back its own vote for any other motion that changes nothing this one does not change too, such as an older core or older code for the same programs, and once a motion passes every such other one is over. Answers how it stands: counted with votes and needed, or enacted. For a Role op enacted means it was sent: what became of it is the vote's end, and Decision answers it for the same motion. A vote stays until the motion passes, Unvote takes it back, its validator loses its seat or a later decision leaves the motion no way to pass. The vote's end comes to its caller when the motion passes, with what its op came to in the role's program, or when it can't pass any more, with why. For a motion you read as waiting, or were asked to vote on, send VoteSince: a Vote that comes after it passed opens it anew.",
                Op::Vote(Motion::Door { open: false }),
            ),
            told(
                "SetHalo",
                "A member computer's own, signed by its node key: the host:port other computers reach it at, in place of the one it had. No loopback or unspecified host.",
                Op::SetHalo {
                    halo: "node.example:9100".into(),
                },
            ),
            told(
                "ClearHalo",
                "A member computer's own, signed by its node key: it has no address others can reach it at, so they meet it by its key. The address it had stays registered, and SetHalo, or enrolling again with one, puts it in use again.",
                Op::ClearHalo,
            ),
            told(
                "Declare",
                "A node's own, signed by its node key without anybody asking: what it can do that others wait for, in place of what it declared before; an empty list clears it. found-by-link says that a coordinator the network chose (halo's OpenByLink) takes the network's card from it, so the network's link leads there. The others are node-wire extensions it reads (such as stated, stated fetch), which its peers use only with a node that declares them, so none declares what its code can't read. At most 100 names of 1 to 64 bytes of a-z, 0-9 and -.",
                Op::Declare {
                    speaks: vec!["stated".into()],
                },
            ),
            told(
                "WithdrawInvite",
                "The validator's own that signed the invite, by its node key: takes the invite back by its nonce, so that whoever holds its text can no longer join with it. Refused once it was used or taken back.",
                Op::WithdrawInvite { nonce: [7; 16] },
            ),
            told(
                "Unvote",
                "Take back a vote for a motion that has not passed yet. Sent as a validator's node key it takes back that one's vote, as an account every vote cast for the validators it votes for. A motion nobody votes for any more is gone. Answers counted, with the votes left and needed, and changes nothing where none of yours stands. Refused once the motion passed, naming the block: what passed is undone only by another vote.",
                Op::Unvote(Motion::Door { open: true }),
            ),
            told(
                "Carry",
                "valset's own, refused from anyone else: sends the op of a Role motion that passed to the program filling the role.",
                Op::Carry {
                    role: "programs".into(),
                    op: vec![0],
                },
            ),
            told(
                "Lapse",
                "valset's own, refused from anyone else: ends the motions that can pass no more, at the block a protocol motion names.",
                Op::Lapse,
            ),
            told(
                "Tell",
                "valset's own, refused from anyone else: tells each account that votes for a validator still to vote, through the notifications role, in a run apart from the vote.",
                Op::Tell,
            ),
            told(
                "VoteSince",
                "Vote for a motion you read as waiting or were asked to vote on. since is the last block you knew the network at: the height Waiting answered, or the block before the one you were asked in. It is Vote but for one thing: where the motion passed after since, nothing is voted and it answers enacted, where a Vote would open the motion again with yours alone. Decision with the same motion says when it passed and what came of it.",
                Op::VoteSince {
                    motion: Motion::Door { open: true },
                    since: 5_820_000,
                },
            ),
            told(
                "Ask",
                "Use it to have the validators' people vote for a motion, any of Vote's: each account that votes for a validator still to vote gets one request at the approvals role, whose Approve sends that person's own vote and whose Decline sends Decline. Whoever entrusted you with vote of valset (identity's Entrust) is not asked: their vote is cast at the end of the block, unless they said no to this motion or voted themselves for one it takes the place of. Send it as yourself: one sent as somebody else is refused. note is what the motion brings, in plain words with no ids, and stands on the request under a headline that names you and the motion; valset adds what a vote does, whether it can be taken back and what declining means. valset withdraws what still waits once the motion passes or can pass no more, and asks a validator seated meanwhile. An ask takes the place of an earlier one that changes nothing the new one does not change too (an older core, web app or rules, or older code for the same programs), and the files a motion brings are held here while it is asked. Where an Upgrade or a Begin is decided first, or the last decision is not active yet, a core is asked for once that one is active. Asked again, a motion asks those who declined it once more; a request still open that says the same, the same account asking with the same note, stays as it is. It is over, for whoever asked, once the motion passed (and its op ran), can pass no more, had its place taken, or was declined by someone it cannot pass without: your call ends then, and an account that asked by no call is told by a notice, on its phone too, which opens the vote. Any account. Refused where nothing fills the approvals role, where Vote would refuse the motion, and where nobody is left to ask, as once a change of validators has its votes and only waits for the new one's computer or for the next epoch. The Asked query tells whose answer it waits on.",
                Op::Ask {
                    motion: Motion::Door { open: true },
                    note: "Anyone can then add a computer without an invite.".into(),
                },
            ),
            told(
                "AskFrom",
                "Ask, by somebody who says where they are: from is the duck:// link that the notice of how it ended opens, in place of the vote. Use it where the asker goes on from that place once people agreed, such as the page a link to it was asked for on. All else is as with Ask. Refused too where from is no duck:// link, leads into another network, or names only a program.",
                Op::AskFrom {
                    motion: Motion::Door { open: true },
                    note: "Anyone can then add a computer without an invite.".into(),
                    from: "duck://example-0a1b2c3d/@ducktape-industries/pages/7".into(),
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
                "valset's own, refused from anyone else: sends the ops of the Role parts of a Together that passed to their programs, in their order.",
                Op::CarryTogether(vec![crate::Part::Role {
                    role: "programs".into(),
                    op: vec![0],
                    with: Vec::new(),
                }]),
            ),
            told(
                "Begun",
                "valset's own, refused from anyone else: announces at valset/rules that newer rules have begun.",
                Op::Begun,
            ),
            told(
                "TellPassed",
                "valset's own, refused from anyone else: tells who asked for a vote that passed, and the people who vote, which part of it was not done.",
                Op::TellPassed { vote: vec![7; 32] },
            ),
            told(
                "TellAskers",
                "valset's own, refused from anyone else: tells each account that asked for this vote how it ended, where no call of theirs heard it.",
                Op::TellAskers { vote: vec![7; 32] },
            ),
            told(
                "TakenOut",
                "The halo role's program's own, refused from anyone else: sent for each key of a computer that halo's TakeOut takes out of the network. A member's key leaves as by its own Leave, and what that refuses refuses the TakeOut, a change of validators too soon after others among it; a vote on halo's TakeOut waits for the next epoch instead, as a Demote does. A vote that waits to take the key out goes with it.",
                Op::TakenOut { key: KEY.to_vec() },
            ),
            told(
                "CastEntrusted",
                "valset's own, at the end of the block in which by asked for the motion (Ask) or voted for it: casts the vote of each person who entrusted by with vote of valset (identity's Entrust) and has neither voted nor said no to it, then asks whoever has still to vote. Refused from anyone else.",
                Op::CastEntrusted {
                    motion: Motion::Door { open: true },
                    by: 21,
                },
            ),
            told(
                "CastRefused",
                "The scheduler's word to valset that its CastEntrusted was refused, with why: valset then asks each person who has still to vote, as it does where nobody entrusted a vote. Refused from anyone else.",
                Op::CastRefused {
                    motion: Motion::Door { open: true },
                    refused: scheduler_contract::RunRefused {
                        entry: 7,
                        refusal: abi::Refusal::new("wrong_state", "the motion can pass no more"),
                    },
                },
            ),
            told(
                "EpochOpened",
                "valset's own, refused from anyone else: booked for the block an epoch opens at, it carries out a change of validators that had its votes and waited for that epoch (Waiting, from), and books itself again while more wait. Where a validator that goes leaves several votes on halo's TakeOut with enough, it does those one after another, from the next block on.",
                Op::EpochOpened,
            ),
            told(
                "ReplaceAsked",
                "valset's own, refused from anyone else: takes back, a page a run, the requests for motions that a newer one replaces.",
                Op::ReplaceAsked {
                    motion: Motion::Door { open: true },
                    since: 0,
                    after: ("web".into(), vec![0; 32]),
                },
            ),
            told(
                "CarryOn",
                "Nothing to send: valset moves its rows from earlier builds a page a run after an upgrade and books each next page itself. Any account may send it to move one page more; it writes nothing once all are moved.",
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

pub(crate) fn candidates() -> Query {
    Query::Candidates
}

pub(crate) fn seating() -> Query {
    Query::Seating { key: KEY.to_vec() }
}

pub(crate) fn epoch_validators() -> Query {
    Query::EpochValidators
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
    use notifier_trait::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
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

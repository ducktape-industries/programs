//! What valset tells an agent of its ops and queries: the role's own words where the role asks it, and
//! for each of the rest a marker with its words and a working value, apart from the shapes core reads.
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example, of_role};

use crate::{Motion, Op, PageRequest, Query, Voted};

pub const ENDS: &str = "\
    Enroll at_once\nLeave at_once\nVote later\nSetHalo at_once\nClearHalo at_once\n\
    Declare at_once\nWithdrawInvite at_once\nUnvote at_once\nCarry at_once\nLapse at_once\n\
    Tell at_once\nVoteSince later\nAsk later\nDecline at_once\nTellAsked at_once\n\
    CarryTogether at_once\nBegun at_once\nReplaceAsked at_once\nCarryOn at_once\n\
    TellPassed at_once\nTakenOut at_once\n\
    CastEntrusted at_once\nCastRefused at_once\n\
    EpochOpened at_once\nAskFrom later\nTellAskers at_once\nPropose later\n\
    TellEnded at_once\nEndedTold at_once\n";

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
    const ABOUT: &'static str = "Which computers make up this network, and the votes that decide what no single account may. Reach for it when somebody wants to open the network to the public, reach it away from home or change who may join or read it, wants another computer in the network or one out of it, asks what is lost when the computer it runs on breaks, asks who decides or validates here, wants to change what the whole network runs on (how fast blocks come, its limits, its own software), wants to end the network for everyone in it, or when an op was refused because only the validators' vote may do it. A change passes with more than two thirds of the validators, and Propose puts it before every person whose vote it needs, with what it brings in your words: on a small network that is often the very person who asked you. Votes says whom one waits on and what came of it. Its members are computers: people and agents are accounts, which identity invites; what a computer does here, and taking one out for good, is halo's; which programs run is programs'. In the guide: `## Opening the network to the public`, `## Letting a computer in`, `## Be ready to lose the only computer`, `## Make a computer a validator, or take it out`, `## Have the validators decide something`, `## Change what the network runs on`, `## End the network for everyone`, `## When a vote does not pass`.";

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
            of_role::<validators_role::Op>("Leave"),
            of_role::<validators_role::Op>("Vote"),
            of_role::<validators_role::Op>("SetHalo"),
            of_role::<validators_role::Op>("ClearHalo"),
            told(
                "Declare",
                "A node's own, signed by its node key without anybody asking: what it can do that others wait for, in place of what it declared before; an empty list clears it. found-by-link says that a coordinator the network chose (halo's OpenByLink) takes the network's card from it, so the network's link leads there. browsers-by-address says that it tells no browser where it is, since a member is registered at a web address and public links are read there. The others are node-wire extensions it reads (such as stated, stated fetch), which its peers use only with a node that declares them, so none declares what its code can't read. At most 100 names of 1 to 64 bytes of a-z, 0-9 and -.",
                Op::Declare {
                    speaks: vec!["stated".into()],
                },
            ),
            of_role::<validators_role::Op>("WithdrawInvite"),
            of_role::<validators_role::Op>("Unvote"),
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
            of_role::<validators_role::Op>("VoteSince"),
            told(
                "Ask",
                "Propose with no from: motion and note, whom it asks and how it ends are as there.",
                Op::Ask {
                    motion: Motion::Door { open: true },
                    note: "Anyone can then add a computer without an invite.".into(),
                },
            ),
            told(
                "AskFrom",
                "Propose with a from: motion, note and from are as there.",
                Op::AskFrom {
                    motion: Motion::Door { open: true },
                    note: "Anyone can then add a computer without an invite.".into(),
                    from: "duck://example-0a1b2c3d/@ducktape-industries/pages/7".into(),
                },
            ),
            told(
                "Decline",
                "Turn down the request to vote for a motion (Propose), as the account it was asked of: it leaves your list, and you hear of the motion again only if someone asks for it anew. It is no vote against it: a motion passes by the votes for it alone. Declined already, it stays so. Refused where no request for the motion waits on you.",
                Op::Decline(Motion::Door { open: true }),
            ),
            told(
                "TellAsked",
                "Ask who has still to vote for each motion people were asked to vote for, and take back each request nobody has to answer any more. valset sends it itself, a page a run, as a vote or a seat moves, as a decision people wait for is active and as somebody comes to vote for a validator (its node key came to an account of theirs, or they were handed that account), so nobody has to. Only where no program fills the network's subscriptions role does valset hear nothing of who comes to vote: send it with after null then, once you took a validator's votes on, so that each vote already open is asked of you too. Refused from whoever votes for no validator, and with an after from anyone but valset.",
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
                "TellEnded",
                "valset's own, refused from anyone else: tells the next people of the network that it is over, by whom (Vote's motion end), or takes that back where it goes on after all, and books the ones after them; after is where the last ones ended, null for the first.",
                Op::TellEnded { after: None },
            ),
            told(
                "EndedTold",
                "valset's own, refused from anyone else: keeps that everyone had the time to hear that the network is over (told, in what Settings answers of the end), where the end said in block height still stands.",
                Op::EndedTold { height: 41 },
            ),
            of_role::<validators_role::Op>("TakenOut"),
            told(
                "CastEntrusted",
                "valset's own, at the end of the block in which by asked for the motion (Propose) or voted for it: casts the vote of each person who entrusted by with vote of valset (identity's Entrust) and has neither voted nor said no to it, then asks whoever has still to vote. Refused from anyone else.",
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
                    refused: scheduler_role::RunRefused {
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
            of_role::<validators_role::Op>("Propose"),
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

pub(crate) fn web() -> Query {
    Query::Web
}

pub(crate) fn limits() -> Query {
    Query::Limits
}

pub(crate) fn running() -> Query {
    Query::Running {
        page: PageRequest::default(),
    }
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

//! What everybody asks of whichever program fills the role `validators`: which computers make up the
//! network, who votes for those that validate, how its votes stand and what it runs by.
mod asking;
mod computers;
pub mod examples;
mod few;
mod followed;
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
mod motion;
mod passed;
pub mod protocol;
mod settings;
mod votes;
pub mod web;

use ::program::{Feature, Interface};
pub use abi::carrier::Runs;
pub use abi::kernel::validators::{Genesis, Limits, MAX_MEMBERS, Member, QueryPolicy};
pub use abi::open::{Later, Open};
pub use asking::{
    computer, computers, in_force, limits, placed_computer, placed_settings, settings, validates,
    validators, voters,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use computers::{
    BROWSERS_BY_ADDRESS, COMPUTERS, Computer, Role, Seating, Voter, WhichComputers,
};
pub use few::{Few, GOES_ON_WITH_ONE_AWAY, LOSES_TWO_AND_SPARES_ONE};
pub use followed::{follows, may_be_away};
pub use motion::{
    Begin, CoreUpdate, Motion, Part, Setting, WebUpdate, stops_after, validators_after,
};
pub use passed::{Done, Passed, programs_changed, programs_op, taken_out};
use protocol::{Activation, Core, Turns};
pub use settings::{Ended, NextBlockTime, NextLimits, Settings};
pub use store::{PageRequest, PageResponse, PageRows};
pub use votes::{
    ADOPTED_KIND, Adopted, Decision, OBJECT, Outcome, PassedVote, Request, VOTE, VOTED_KIND,
    VoteCame, VoteEnd, VoteStands, Voted, Waiting, WhichVotes, request_key,
};

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A computer leaves the network.
    #[tool_op(ends = at_once, description = "A computer's own, signed by its node key: it gives up its membership, the votes it cast and every waiting motion about it. A motion that then has enough of the validators left passes at once, a promote once its computer said that it follows the network. Refused for the last validator, and, where other validators changed in this epoch already, for one whose leaving would keep phones and linked networks from following the network: keep the computer on and send it again from the block the refusal names. The computer stays on halo's list and goes on with what is placed on it, so to take one out of the network for good send halo's TakeOut instead, which does this too.", example = crate::examples::leave)]
    Leave = 1,
    /// A vote for a motion.
    #[tool_op(ends = later, returns = Voted, description = "Use it for any change only the validators together may make, such as upgrading a system program (a Role op to programs) or admitting a member; where the validators are people, ask them all at once with Propose, or with a Role op through approvals as a vote target, which brings what the op came to back to you. Vote for a motion, as a validator's node key, or as the person whose account a validator's node key sits on or who manages the active program account it sits on (each such validator votes, except on UpgradeVouched, which an account with several is refused). A motion passes once more than two thirds of the seated validators voted for it (n - (n - 1) / 3 of n), and is enacted at once, but for a Promote and for a change of validators that comes too soon after others. Promote a resident (it waits after its votes for the computer's own node to say that it follows the network, however long that takes, while the network runs on as before, so the vote that completes them answers counted with votes at needed, and the computer is a validator once its word came; refused for a computer that never said so, and on a network with no limit on a run's memory, where two validators could come to different results: Computers says how one stands, as seating; with two or three validators a network stops whenever one of them is off, so say that to whoever decides, and propose it by yourself only once six computers together validate or could, by Computers), Demote or Remove a member but never the last validator (a phone or a linked network follows the network from one epoch's validators to the next ones only while more than a third of those it knows sign on, so where seats changed in this epoch already, a Promote, a Demote, a Remove or a TakeOut that would leave too few of them is kept with its votes and carried out by itself as the next epoch opens: Votes answers the block as from, and a computer that is to go stays on until Computers says that it signs no more; Remove takes its membership alone: a Role op to halo, TakeOut, takes the computer out of the network whole, off halo's list and out of what every program kept of it), open or close the Door, set whom the network answers with Queries (Signed, any key that signs; Open, unsigned queries too; Closed, its own accounts and computers alone, which shuts the Door in the same op, keeps it shut while it stands, and is refused before protocol 23 is in force, since a node from before it goes on answering anyone; a motion naming the current policy is refused), import a ledger's protocol history once, choose a later protocol and its activation block with Upgrade or, at the first block it can begin once the vote passes, with Begin (each refused while fewer than a quorum of the validators' nodes say they execute it, naming the others; where the protocol in force is older than the one nodes began to say it at, vote UpgradeVouched instead, and only if the node you validate with executes that version: a node that does not stops there. It speaks for one node, so whoever manages several validators votes it with each node's own key, ducktape vote protocol upgrade on each), move every node and halo to a new core with CoreUpdate (previous, the decisions of settings as you write it, and each platform's node and halo binary, every one held here at its length; it is refused, and its votes are void, once any later decision passed; the protocol version stays as it is, until an Upgrade begins a newer one that core executes), name binaries for the latest adopted protocol version alone with Core, refused while a CoreUpdate is the latest decision, put up the web app every node serves under /app with Web (its archive held here as a blob of kind web; the one it replaces stays held, so a vote for that one goes back), or put it up with WebUpdate in place of the web app that vote names as previous, void once the network serves another, move a Setting (Limits, never null while more than one computer validates: the fuel one frame may spend, one for each instruction it runs and about one for each nanosecond a node works for it, the memory_bytes one run may hold, well below the memory of the smallest computer that validates, and the block_fuel one block may spend, all three at once, or null to run without limits, never below what a vote itself needs to run; BlockTime: the milliseconds between blocks; PreparationMemory: the bytes a validator's node may use to prepare one new code; these three in force from the first block of the next epoch; MemberCap: the most members the network admits, 1 to 1024, at once; each refused while the protocol this epoch ends on does not enforce it, and for what already stands), send a Role's program op as the vote, or vote for several of these at once with Together, whose parts are core, web and role: one vote and one count for all of them, after which the core and the web app are taken up, then each role part's op is sent in the order given, and a part that can no longer be carried out is left out, with why in its passed of Votes; a role part's with names the programs whose change in an earlier part it is for, and it is sent only if none of them was left out), or say with End that the network is over (ended true): everybody in it but who ended it gets a notice, and Settings answers from then on that it ended, by whom and when; it stops nothing by itself, so take the computers off after it, but only once that ended has told true, about a minute and a half on: a computer that goes off sooner takes with it the notices that are not out yet. ended false says that it goes on after all, where it was said by mistake. A validator stands by its latest word: its vote takes back its own vote for any other motion that changes nothing this one does not change too, such as an older core or older code for the same programs, and once a motion passes every such other one is over. Answers how it stands: counted with votes and needed, or enacted. For a Role op enacted means it was sent: what became of it is the vote's end, and Votes answers it by the motion's sha256. A vote stays until the motion passes, Unvote takes it back, its validator loses its seat or a later decision leaves the motion no way to pass. The vote's end comes to its caller when the motion passes, with what its op came to in the role's program, or when it can't pass any more, with why. For a motion you read as waiting, or were asked to vote on, send VoteSince: a Vote that comes after it passed opens it anew.", example = crate::examples::vote)]
    Vote(Motion) = 2,
    /// Where the others reach the computer that sends it.
    #[tool_op(ends = at_once, description = "A member computer's own, signed by its node key: the host:port other computers reach it at, in place of the one it had. No loopback or unspecified host.", example = crate::examples::set_halo)]
    SetHalo { halo: String } = 3,
    /// The others meet the computer that sends it by its key alone.
    #[tool_op(ends = at_once, description = "A member computer's own, signed by its node key: it has no address others can reach it at, so they meet it by its key. The address it had stays registered, and SetHalo, or enrolling again with one, puts it in use again.", example = crate::examples::clear_halo)]
    ClearHalo = 4,
    /// Takes back an invite of a computer.
    #[tool_op(ends = at_once, description = "The validator's own that signed the invite, by its node key: takes the invite back by its nonce, so that whoever holds its text can no longer join with it. Refused once it was used or taken back.", example = crate::examples::withdraw_invite)]
    WithdrawInvite { nonce: [u8; 16] } = 6,
    /// Takes back the votes the signer cast for the motion.
    #[tool_op(ends = at_once, returns = Voted, description = "Take back a vote for a motion that has not passed yet. Sent as a validator's node key it takes back that one's vote, as an account every vote cast for the validators it votes for. A motion nobody votes for any more is gone. Answers counted, with the votes left and needed, and changes nothing where none of yours stands. Refused once the motion passed, naming the block: what passed is undone only by another vote.", example = crate::examples::unvote)]
    Unvote(Motion) = 7,
    /// A vote as its sender knew the network once block `since` had run.
    #[tool_op(ends = later, returns = Voted, description = "Vote for a motion you read as waiting or were asked to vote on. since is the last block you knew the network at: the height Votes answered, or the block before the one you were asked in. It is Vote but for one thing: where the motion passed after since, nothing is voted and it answers enacted, where a Vote would open the motion again with yours alone. Votes, by the motion's sha256, says when it passed and what came of it.", example = crate::examples::vote_since)]
    VoteSince { motion: Motion, since: u64 } = 11,
    /// The halo role's program takes the computer of this key out of the network.
    #[tool_op(ends = at_once, description = "The halo role's program's own, refused from anyone else: sent for each key of a computer that halo's TakeOut takes out of the network. A member's key leaves as by its own Leave, and what that refuses refuses the TakeOut, a change of validators too soon after others among it; a vote on halo's TakeOut waits for the next epoch instead, as a Demote does. A vote that waits to take the key out goes with it.", example = crate::examples::taken_out)]
    TakenOut { key: Vec<u8> } = 20,
    /// Asks everybody who has still to vote for the motion, with what it brings in `note`.
    #[tool_op(ends = later, description = "Use it to have the validators' people vote for a motion, any of Vote's: each account that votes for a validator still to vote gets one request at the approvals role, which sends that person's own vote where they approve it and says their no where they decline. Whoever entrusted you with the op vote of the program at this role is not asked: their vote is cast at the end of the block, unless they said no to this motion or voted themselves for one it takes the place of. Send it as yourself: one sent as somebody else is refused. from is the duck:// link of the page, message or task here that you ask from, which the notice of how it ended opens; with null, for want of such a place, it opens the vote. One that is no such link, leads into another network or names only a program is refused. note is what the motion brings, in plain words with no ids, and stands on the request under a headline that names you and the motion, with what a vote does, whether it can be taken back and what declining means. What still waits is withdrawn once the motion passes or can pass no more, and a validator seated meanwhile is asked too. An ask takes the place of an earlier one that changes nothing the new one does not change too (an older core, web app or rules, or older code for the same programs), and the files a motion brings are held here while it is asked. Where an Upgrade or a Begin is decided first, or the last decision is not active yet, a core is asked for once that one is active. Asked again, a motion asks those who declined it once more; a request still open that says the same, the same account asking with the same note, stays as it is. It is over, for whoever asked, once the motion passed (and its op ran), can pass no more, had its place taken, or was declined by someone it cannot pass without: your call ends then, and an account that asked by no call is told by a notice, on its phone too. Any account. Refused where nothing fills the approvals role, where Vote would refuse the motion, and where nobody is left to ask, as once a change of validators has its votes and only waits for the new one's computer or for the next epoch. Votes tells whose answer it waits on.", example = crate::examples::propose)]
    Propose {
        motion: Motion,
        note: String,
        from: Option<String>,
    } = 26,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The binaries voted for a protocol version. The command goes on without.
    #[ask(Reply::Core(Option<Core>))]
    #[tool_query(description = "The program the network's computers run, as a vote chose it for a protocol version: its node and halo binary for each platform, each a blob held here by sha256 and length. Null where a vote chose none for that version. Computers says which computers run it.", example = crate::examples::core)]
    Core { version: u64 } = 12,
    /// The protocol version in force at a block. The command goes on without.
    #[ask(Reply::ProtocolAt(Option<Activation>))]
    #[tool_query(description = "Which protocol version holds at a block and the block it began at, by what was voted so far; a height to come answers a version still to begin. Null before the first one.", example = crate::examples::protocol_at)]
    ProtocolAt { height: u64 } = 14,
    /// What came of a motion that passed. The command goes on without.
    #[ask(Reply::Decision(Option<Decision>))]
    #[tool_query(description = "What came of a motion that passed: the block it passed in, and whether the program it went to applied its op (applied), refused it with a code and why (refused), or has yet to answer (sent). A Together answers each, one outcome a part in order. What the program at this role carries out itself is applied as it passes. Null for a motion that never passed as you wrote it.", example = crate::examples::decision)]
    Decision { motion: Motion } = 15,
    /// The motions that have a vote and wait for more. The command goes on without.
    #[ask(Reply::Waiting { needed: u64, page: PageResponse<Open<Waiting>> })]
    #[tool_query(description = "The motions that have a vote and wait for more, a page at a time, each with the validators that voted for it, and needed, how many votes pass one. One that has as many waits for no vote more: a Promote for its computer to say that it is on and has caught up, or, where from holds a block, any change of validators for the epoch that opens there, since too many seats changed in this one already. Votes has those nobody has voted for yet too. Each stands in its own bytes, so a reader passes over a kind it does not know. A page can be empty and still have a next. height is the block it was read at, which VoteSince takes.", example = crate::examples::waiting)]
    Waiting { page: PageRequest } = 16,
    /// How often the network decided what its computers run.
    #[ask(Reply::Decisions(u64))]
    #[tool_query(description = "How many times the network has decided what its computers run or which protocol version they follow. A core_update names this number as its previous, so it is void once anything else is decided: read it right before you write one.", example = crate::examples::decisions)]
    Decisions = 19,
    /// How far the validators are with the core voted last. The command goes on without.
    #[ask(Reply::Turns(Option<Open<Turns>>))]
    #[tool_query(description = "How far the validators are with the core a vote chose last, which they take up in turn. away: those that left to become it and are not back, in order; signed: whether one has signed a block as it, and until then only one goes at a time; failed: the first that went back, and why, after which none goes until another vote. decision and version name the vote and where core has its files, source what builds them again. Null while no vote chose one, or where the rules in force have no word for it.", example = crate::examples::turns)]
    Turns = 23,
    /// What there is of each computer of the network.
    #[ask(Reply::Computers(PageRows<Open<Computer>>))]
    #[tool_query(description = "What there is of the network's computers, in key order, a page at a time. of is one of: all; validators, those that vote now; epoch, those whose signatures the blocks of this epoch carry; these, by their keys, where a key that is none has no row. Each has key, its node's; role, validator or resident, null for one that left and still signs this epoch; address, where its node answers; halo, the host:port others reach it at, empty for one they meet by its key; signs, whether this epoch's blocks carry its signature; speaks, what its node declares it can do, such as found-by-link, for as long as the network's link leads there, and browsers-by-address, for as long as it tells no browser where it is, since public links are read at the network's web address; runs, what its node says it runs: the commit it was built from, the core a vote chose that it became, the highest protocol version it can follow and caught_up, the last block at which it said that it follows the network, null as a whole before it said anything; and, of a resident, seating, for whoever is about to vote for its Promote: refused, why that vote is refused now, null where it can pass; caught_up; and awaited, the block from which its word is waited for while a vote for it is open. A computer a vote seats or unseats is a validator, or none, at once, and signs, or no longer does, once the next epoch opens, so one that is to be turned off stays on until it signs no more. Whatever is held against a proof of a block later asks for epoch, since two votes in one epoch can leave validators no block was ever signed by. A network is better run by six validators: with two or three it stops whenever one is off. While the validators and the residents whose vote can pass are fewer than six together, propose no Promote by yourself, and have all of them on before the first vote, since a node says once that it has caught up and may be off by now. Whose a computer is and what it does is halo's to answer, and who votes for it Voters'.", example = crate::examples::computers)]
    Computers {
        of: WhichComputers,
        page: PageRequest,
    } = 36,
    /// Who votes for each validator.
    #[ask(Reply::Voters(Vec<Open<Voter>>))]
    #[tool_query(description = "Who votes for each validator, in key order: key, its node's; computer, the account that key sits on, null where it sits on none; votes, whose vote counts for it, null where its node's key alone votes. A person may vote for several. To have them vote send Propose, which finds them itself.", example = crate::examples::voters)]
    Voters = 37,
    /// The votes that wait, that people are asked for, or that passed.
    #[ask(Reply::Votes { needed: u64, page: PageResponse<Open<VoteStands>> })]
    #[tool_query(description = "How votes stand, a page at a time. of is one of: open, those with a vote or an ask that have not passed; passed, those that passed, the last one first; these, by id, the sha256 of the motion's bytes, which a link vote/<sha256 in hex> holds, where one nobody voted or asked for has no row. needed is how many votes pass one. Each has the motion in its own bytes, so a reader passes over a kind it does not know, null where only the decision was kept; voters, the validators still seated that voted for it; from, the block it is carried out from, where it has its votes and waits for the epoch that opens there, since too many seats changed in this one already; asked, who asked for it (Propose), with which note, waits_on, the accounts that have not answered, and declined, those that turned it down (whose vote went from it to a motion that changes this and more is in neither, and is asked again where that one leaves it out); and passed, once it did: at, when, asked_by, decision, the block and whether the program it went to applied its op (applied), refused it with a code and why (refused) or has yet to answer (sent), one outcome a part of a together (each), answered, the block of the last answer, and left_out, the programs whose changes the programs role did not take. One that has as many votes as needed and is open still waits for no vote more: a promote for its computer to say that it is on and has caught up, or for from. One that was asked for, with waits_on and declined empty, waits for something else first: a core for the last decision to begin, newer rules for enough validators that can follow them. An ask for newer rules takes the place of an earlier one, so read open before you ask for some. A page can be empty and still have a next. height is the block it was read at, which vote_since takes.", example = crate::examples::votes)]
    Votes { of: WhichVotes, page: PageRequest } = 38,
    /// What the network runs by, its protocol as of a block, null for now.
    #[ask(Reply::Settings(Open<Settings>))]
    #[tool_query(description = "What the network runs by, in one answer. queries: who may read it; signed, anyone whose key signs the question; open, unsigned questions too; closed, its own accounts and computers alone, and nobody new gets in without an invite, here or at identity. limits: the fuel of one frame, the memory_bytes of one run and the block_fuel of one block, null for none. block_time: the milliseconds between blocks, null where it keeps the time it was founded with, which its node's status answers. next_limits and next_block_time: what a vote has coming of each and from, the block it begins at. start: what the network began with, null on one that has not recorded it. web: the page every node serves to a browser under /app, archive, the blob of kind web a vote put up, and before, the one it replaced, held so that a vote can go back to it; null while each node serves the page it came with. protocol: the version in force at block at_height, null for now, and the block it began at; a height to come answers a version still to begin. core: the binaries a vote chose for that version, a node and a halo for each platform, each a blob held here. turns: how far the validators are with the core voted last, which they take up in turn, null while no vote chose one. decisions: how many times the network decided what its computers run or which protocol version they follow, which a core_update names as its previous, null where nobody decides that by a vote. ended: null while the network goes on; once it is over, by, the account whose approval was the last the vote took, null where that was nobody's, at, when, height, the block, and told: whether the last notice of it was made and the usual time for one to reach a phone has passed since, which is no proof that a phone rang. Whoever runs the last computer keeps it on until then, and goes on without it where it stays false for minutes. Each is moved by a vote: Propose the motion queries, setting, web_update, begin, core_update or end.", example = crate::examples::settings)]
    Settings { at_height: Option<u64> } = 39,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Core(Option<Core>) = 11,
    ProtocolAt(Option<Activation>) = 13,
    Decision(Option<Decision>) = 14,
    Waiting {
        needed: u64,
        page: PageResponse<Open<Waiting>>,
    } = 15,
    Decisions(u64) = 18,
    Turns(Option<Open<Turns>>) = 22,
    Computers(PageRows<Open<Computer>>) = 35,
    Voters(Vec<Open<Voter>>) = 36,
    Votes {
        needed: u64,
        page: PageResponse<Open<VoteStands>>,
    } = 37,
    Settings(Open<Settings>) = 38,
}

/// The validators role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::VALIDATORS);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = &[
        Feature {
            name: "votes",
            without: "what the validators would decide together stays on this network as it was founded",
            asked: &[
                "op Vote",
                "op VoteSince",
                "op Unvote",
                "op Propose",
                "query Votes",
                "query Voters",
            ],
        },
        Feature {
            name: "core-updates",
            without: "whoever runs a computer of this network updates Ducktape on it themselves",
            asked: &["query Decisions"],
        },
        Feature {
            name: "leaving",
            without: "a computer that is gone stays on this network's list until the validators take it out",
            asked: &["op Leave", "op TakenOut"],
        },
        Feature {
            name: "addresses",
            without: "a computer keeps the address it joined this network with",
            asked: &["op SetHalo", "op ClearHalo"],
        },
        Feature {
            name: "invites",
            without: "an invite for a computer cannot be taken back on this network",
            asked: &["op WithdrawInvite"],
        },
        Feature {
            name: "older-questions",
            without: "settings and votes answer this on this network",
            asked: &[
                "query Core",
                "query ProtocolAt",
                "query Decision",
                "query Waiting",
                "query Turns",
            ],
        },
    ];
}

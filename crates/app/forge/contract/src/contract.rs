//! Borsh is the program contract; the view links these types as they are.
#![allow(deprecated)]

use ::program::{BlobId, HashKind};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeMap;

pub use crate::read_contract::*;
pub use crate::review_contract::*;
pub use ::program::Principal;
pub use forge_trait::{CheckState, CommitStatus, Revision, Verdict, Watched};
pub use store::{PageRequest, PageResponse, PageRows};

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Bounds {
    pub max_objects: u64,
    pub max_delta_depth: u64,
    pub max_object_size: u64,
    pub push_walk: u64,
    pub fetch_walk: u64,
    pub merge_cost: u64,
    pub page_size: u32,
    /// Maximum commits in a history/compare walk; a log's `exclude` side
    /// walks under its own budget of the same size.
    pub log_walk: u64,
    pub tree_walk: u64,
    /// Aggregate object bytes read by a query (including trees and commits).
    pub diff_bytes: u64,
    /// Largest blob displayed inline. Larger blobs return a header.
    pub blob_bytes: u64,
    /// Maximum encoded change or review record.
    pub record_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Settings {
    pub head: Vec<u8>,
    pub allow_force: bool,
    pub allow_delete: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            head: b"refs/heads/main".to_vec(),
            allow_force: false,
            allow_delete: false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Repo {
    pub hash: HashKind,
    /// The account that created the repository: a person's, a program's own
    /// or an agent's.
    pub owner: Principal,
    pub settings: Settings,
    pub refs_count: u64,
    pub last_activity: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Where this network's code lives, is reviewed and is merged: its git host. Reach for it whenever somebody speaks of a repository, a project's code, a bug in it, a branch, a pull request (a change here), a review, a release tag, or who may push. A project they name in passing is most often a repository here: look for the name with forge_repos before you ask what it is. Everyone on the network reads every repository, so code only some may see goes into a sealed folder of files instead. forge runs no tests: the program in the role ci does (forge-ci, where it runs), and forge shows how each came out. Code is mended with forge_commit on a branch of its own, then forge_change_open; the op merge_ask merges a change once it is reviewed, and the query merge_standing says why one does not merge. Cite code as duck://<network>/@ducktape-industries/forge/<repo>/blob/<commit>/<path>/L<first>-L<last>, with the full commit id a read here answered. Its guide goes through the ordinary days: ## Fix something in a repository, ## Review a change, ## Hold a branch to reviews and checks, and, for whoever wants a repository on their own machine, ## A repository on a person's computer. Outside the forge_ tools, names of branches, refs and paths are bytes, written {\"utf8\": \"refs/heads/main\"}, commit ids are full, and a field that takes a Revision is {\"ref\": <such a name>} or {\"oid\": \"<commit id>\"}."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Create a repository you own: you alone put code in it until you let someone in (the query Access says how), and everyone on the network reads it, so what only some may see goes into a sealed folder of files instead. Its name is unique, every op names it and nothing renames it: a plain name, or ~<account>/<name> in an account's own space, where that account alone creates (and, where a program fills the access role, whom it lists there on the key ~<account>). hash is sha1, as nearly every git project has it, or sha256. forge_commit makes a repository that is not there yet by itself.", example = crate::examples::create)]
    Create { repo: String, hash: HashKind },
    #[tool_op(ends = at_once, description = "Set every one of a repository's settings at once, whatever stood: its head branch (the default one), and whether a push may force and may delete refs. SettingsEdit changes the ones it names and leaves the rest. Whoever may change the repository's settings.", example = crate::examples::configure)]
    Configure { repo: String, settings: Settings },
    #[tool_op(ends = later, description = "For a git client: one git push as git itself sends it, whole, in one run. An agent commits with forge_commit, and puts a tag or a branch at a commit forge holds with Receive. request is git's receive-pack pkt-lines (`<old> <new> <ref>\\0report-status`, then 0000) and pack a held blob of kind pack. Each ref moves where you may push, the repository's settings allow it, it fast-forwards unless force is allowed, and it is no protected branch of a repository that requires a review or a status, which only merges move (one that isn't there yet takes its first push). Refused whole when it brings a new file larger than the network's limit (FileLimit), naming the file, or makes a ref under or over the name of another (refs/heads/a/b beside refs/heads/a), since git can clone no repository that has both. One run has room for a few thousand objects or some tens of refs; Receive takes a larger push. Returns git's report. Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", example = crate::examples::push)]
    Push {
        repo: String,
        request: Vec<u8>,
        pack: Option<BlobId>,
    } = 4,
    /// The client publishes immutable objects first. Consensus only checks both heads.
    #[tool_op(ends = later, description = "Land a merge commit you built with git and pushed yourself; to have forge build the merge, as nearly every change wants, send MergeAsk. Moves into (a full ref name, like refs/heads/main) to result while into is at expected_into and from (a ref or a commit id) at expected_from, all three full commit ids, and marks change merged when one is named, deleting its source branch unless that branch is protected or another open change has it as its source or target. Refused for a result that does not hold expected_into, since what landed there would be dropped; in a repository that requires review (RequireReview), without its approval and for a result that is not the approved source itself; and in a repository that requires statuses, whose changes merge through MergeAsk alone. A change merged already from expected_from answers that merge. Whoever may push to the repository. Returns Merged. Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", returns = OpReply, example = crate::examples::merge)]
    Merge {
        repo: String,
        into: Vec<u8>,
        from: Revision,
        expected_into: String,
        expected_from: String,
        result: String,
        change: Option<u64>,
    },
    #[tool_op(ends = later, description = "Open a change (a pull request): propose that what from holds goes into the branch into. The tool forge_change_open sends it and has the change's conversation reach yours. from is a branch, or a commit id, which may be one you committed to a repository of your own because you may not push here. The reviewers and whoever its body mentions are told; a change that asks nobody but its author for a review is told to the repository's owners, and only where its author may not push there. Any account may. Returns the change's number, by which everything after names it. Ends when the last check of its head has, or says that none run; Statuses says how each stands.", returns = OpReply, example = crate::examples::open)]
    ChangeOpen {
        repo: String,
        from: Revision,
        into: Vec<u8>,
        title: String,
        body: String,
        reviewers: Vec<Principal>,
    },
    #[tool_op(ends = at_once, description = "Put a change's title, body or reviewers whole, whatever stands there by now; a field left null stays. To change what you read, send ChangeAmend, which loses nothing someone else did since. Its author, or whom they let in on it.", returns = OpReply, example = crate::examples::edit)]
    ChangeEdit {
        repo: String,
        n: u64,
        title: Option<String>,
        body: Option<String>,
        reviewers: Option<Vec<Principal>>,
    },
    #[tool_op(ends = at_once, description = "Close a change without merging it, for good: nothing opens it again. One that is only not ready leaves its merge line with MergeLeave and stays open. One closed already stays as it is and tells nobody again; one merged is refused, naming who merged it. Its author, or whoever may push to the repository.", returns = OpReply, example = crate::examples::close)]
    ChangeClose { repo: String, n: u64 },
    #[tool_op(ends = at_once, description = "Review a change: a verdict (Approve, RequestChanges or Comment), a body, and comments at lines, all in one. commit_oid is the head you read, forge_change's source_head, and base_oid its target_head, which a comment on the old side needs. A comment stands at a path, a side (new: the file as the change leaves it; old: as it was) and a line counted from 1. Any account may review, but where the repository requires a review only an Approve from a reviewer the change names, other than its author, lets it merge: it covers commit_oid, and each later commit that only merges the target in cleanly. A Comment that says it is fine approves nothing. The author is told of each, and an Approve or a RequestChanges gives them the turn. A merged or closed change still takes one. The Approve or RequestChanges that is your newest review there, sent again word for word, adds nothing and answers its id. Returns the review's id.", returns = OpReply, example = crate::examples::review)]
    ReviewSubmit {
        repo: String,
        n: u64,
        review: ReviewDraft,
    },
    #[tool_op(ends = at_once, description = "For a git client: store a whole pack's objects in one run without moving a ref, as a part of a push sent in several, or the result a Merge will name. One run has room for a few thousand objects; Receive goes on where a run ended. forge keeps each object until a ref reaches it, however long that takes, or until you drop it with Unstage. Whoever may push to the repository.", example = crate::examples::stage)]
    Stage { repo: String, pack: BlobId },
    // forge builds the merge itself: one squash commit on `into`'s head, under `Merge`'s CAS.
    #[tool_op(ends = later, description = "Merge at once, with a message of your own or from a branch that is no change, in a repository that requires no status; MergeAsk merges a change in any repository and asks for less. forge builds one squash commit of from (a ref or a commit id) on the head of into (a full ref name) and moves into there, while they are at expected_from and expected_into, both full commit ids. message null takes change's title and body; without a change it has to be given. It marks change merged and deletes its source branch unless that branch is protected or another open change has it as its source or target. Refused, naming each path, where both sides changed one place; without the approval a repository that requires review asks for (RequireReview); and in a repository that requires statuses. A change merged already from expected_from answers that merge when message is null, and is otherwise refused, naming who merged it. Whoever may push to the repository. Returns Merged. Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", returns = OpReply, example = crate::examples::squash)]
    SquashMerge {
        repo: String,
        into: Vec<u8>,
        from: Revision,
        expected_into: String,
        expected_from: String,
        message: Option<String>,
        change: Option<u64>,
    },
    // forge rebuilds change `n` on `onto` as one squash commit, and the change's source moves
    // to it, under a CAS on `expected_head`.
    #[tool_op(ends = later, description = "Rebuild change n as one commit on onto (a ref or a commit id) and move the change's own branch there, while its head is still expected_head, a full commit id. A merge needs none of this: forge merges onto the target's newest commit whatever the branch was made from. An approval does not cover the new head. Refused where both sides changed one place, naming the paths, and where the change's source is a protected branch. Whoever may push to the repository and is let in on the change. Returns Rebased. Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", returns = OpReply, example = crate::examples::rebase)]
    Rebase {
        repo: String,
        n: u64,
        onto: Revision,
        expected_head: String,
    },
    // Change `n` takes `from` as its source; its number, reviews and channel stay.
    #[tool_op(ends = later, description = "Give change n another source: a branch, or a commit id, which nothing pushed later moves. So a change opened from a commit gets its next version by this. Where it goes in stays (ChangeRetarget moves that), and so do its number, reviews and conversation. Its author, or whom they let in on it. Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", returns = OpReply, example = crate::examples::repoint)]
    ChangeRepoint {
        repo: String,
        n: u64,
        from: Revision,
    },
    // A branch still at `expected`, that no protection covers and no open change names, goes.
    #[tool_op(ends = at_once, description = "Delete a branch (its full ref name, like refs/heads/old) that is still at expected, a full commit id. A merge deletes its change's branch by itself, and Prune clears away every branch whose work landed. Refused for a protected branch, the repository's head among them, and for one an open change names. It works also where the settings refuse a delete by push. One deleted already changes nothing. Whoever may push to the repository.", example = crate::examples::delete_branch)]
    DeleteBranch {
        repo: String,
        branch: Vec<u8>,
        expected: String,
    },
    #[tool_op(ends = at_once, description = "Protect a branch from deletion and rebases and, where the repository requires a review or a status (RequireReview, RequireStatus), from every push, so that only merges move it; or, with protected false, stop. In any other repository whoever may push still moves it: Archive is what stops all writing. A repository's head is always protected. Whoever may change the repository's settings.", example = crate::examples::protect)]
    Protect {
        repo: String,
        branch: Vec<u8>,
        protected: bool,
    },
    /// The sender's status of a commit in one context (e.g. `ci/test`).
    #[tool_op(ends = at_once, description = "Report how a check of yours came out on a commit, in a context that names the check (like ci/test): Pending, Passed, Failed, Errored or Superseded (by the commit whose run took its place), with an optional url to its log. It shows on the commit and on every change at it. It is recorded as yours, and only the account a repository's RequireStatus names counts for its merges. Any account may.", example = crate::examples::status)]
    Status {
        repo: String,
        commit: String,
        context: String,
        state: CheckState,
        url: Option<String>,
    } = 19,
    #[deprecated(
        note = "each of them has its owner on record at ownership as it is made, so nothing is sent in this one's place"
    )]
    #[tool_op(ends = at_once, description = "Refused: it gave repositories, changes and reviews from before ownership kept owners a record there, and each of them has one as it is made.", returns = Option<Vec<u8>>)]
    AdoptOwners {
        kind: String,
        after: Option<Vec<u8>>,
        limit: u64,
    } = 23,
    // An archived repository leaves `Repos`, refuses every op but this one and still answers
    // every read and clone; `archived: false` restores it.
    #[tool_op(ends = at_once, description = "Make a repository read only, as for a project that is over: it leaves Repos and refuses every op but this one, while every read and clone still answers. archived false brings it back; one that stands so already changes nothing. Whoever may change the repository's settings.", example = crate::examples::archive)]
    Archive { repo: String, archived: bool } = 24,
    #[tool_op(ends = later, description = "Start what the repository keeps for an event by name: the program in the role ci runs the workflow files whose dispatch names event_type, at the commit at (a branch's newest, or a full commit id forge holds), with payload as given, once it is turned on for the repository. Whoever subscribes to the repository hears of it. Whoever may push to the repository. Ends when the last check it started has, or says why none runs; Statuses says how each stands.", example = crate::examples::dispatch)]
    Dispatch {
        repo: String,
        event_type: String,
        payload: Vec<u8>,
        at: Revision,
    },
    #[tool_op(ends = at_once, description = "Let in only what was reviewed, in this repository from now on and for its owner too: a change merges once a reviewer it names, other than its author, approved its source head and sent no RequestChanges after (the target may have moved since), and pushes to the head and to the protected branches (Protect) are refused, so nothing gets there but by such a merge. A branch that isn't there yet takes its first push. required false ends it. Whoever may change the repository's settings.", example = crate::examples::require_review)]
    RequireReview { repo: String, required: bool } = 29,
    #[tool_op(ends = at_once, description = "Merge only what passed this check, in this repository from now on: MergeAsk then lands a change once the commit it builds has a Passed status in context from reporter, and Merge, SquashMerge and pushes to a protected branch are refused. context is the check's name, which forge-ci makes of the workflow file and its job (tests.toml#unit); reporter is the account whose word counts, forge-ci's own (identity's Who, by its program, answers it), or forge's, which stands for whatever program fills the role ci. Require a check only once its workflow file is on the target branch, or no change could pass. Refused for a check of forge-ci's while forge-ci is not turned on for the repository. required false ends it: changes merge without it, and the check goes on running until forge-ci's Withdraw turns it off, as the answer's still_runs then says. Whoever may change the repository's settings.", returns = OpReply, example = crate::examples::require_status)]
    RequireStatus {
        repo: String,
        context: String,
        reporter: Principal,
        required: bool,
    } = 31,
    #[tool_op(ends = later, description = "What a forge_* tool sends: its arguments as the tool takes them (a branch, a full ref or a commit id as text), run as the op they make (ChangeOpen; ReviewSubmit with the verdict Comment, pinned to the change's current head; ChangeClose), or for a commit built by forge and pushed as the sender, answered as the JSON text the tool shows (json) and the number of the change it acted on (number). Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", returns = crate::tool::ToolSaid, example = crate::examples::tool_op)]
    Tool(crate::tool::ToolOp) = 33,
    #[tool_op(ends = later, description = "Merge change n: the one op for it, whatever the repository requires. expected_from is the full id of the source head that was reviewed. Send it as soon as that is approved, with checks still running: the change takes its place in its target's merge line and waits there for them. forge builds its squash on the target's newest commit (for one behind others, on the last squash in front of it that has not failed), and once every status the repository requires is Passed on that, moves the target there, marks the change merged and deletes its source branch unless that branch is protected or another open change has it as its source or target. With nothing required it lands at once. It leaves the line when a required status ends Failed, Errored or Superseded on its squash, when its source moves, unless that only merged the target in without a clash, when it is closed, by MergeLeave, and at once where it conflicts, unless what stands in front of it may settle that. Refused where the source is not at expected_from; where the repository requires a review and none covers that head; and where a required status is Failed on the head itself, naming it: push a fix, or run that check again. One that is pending, missing, Errored or Superseded there holds nothing back. Whoever may push to the repository. Returns Merged when it landed, Change while it waits in its line, Left with the reason when it is out already. Asked again while it waits it keeps its place and tells nobody. Asked again after it left it comes back in front of all that asked later than it first did and are not tested yet, and at the end only where a status that ended Failed or MergeLeave took it out. Ends when the change merged or left its line, and says why it left. While it is open MergeStanding says how it stands and why it left the line; once it is not, Change says whether it merged.", returns = OpReply, example = crate::examples::merge_ask)]
    MergeAsk {
        repo: String,
        n: u64,
        expected_from: String,
    } = 35,
    #[tool_op(ends = at_once, description = "Take change n out of its target's merge line; it stays open, and MergeAsk puts it back at the end. One that is in no line changes nothing; one merged is refused, naming who merged it. Its author, or whoever may push to the repository. Returns Change.", returns = OpReply, example = crate::examples::merge_leave)]
    MergeLeave { repo: String, n: u64 },
    #[tool_op(ends = at_once, description = "Only forge sends it: the next step of a merge line, which builds one squash, lands the front change or takes it out saying why, and books the step after, each a run of its own.", example = crate::examples::merge_stage)]
    MergeStage { repo: String, into: Vec<u8> },
    #[tool_op(ends = at_once, description = "Send every open change that goes into the branch from (a full ref name, like refs/heads/dev) into the branch into instead, which must exist: one op for them all, whoever opened them; ChangeRetarget moves one by its number. It moves limit changes a block and sends itself the next page; after changes nothing, since a change it moved is no longer listed under from. Refused while from's merge line holds a change. Numbers, reviews and conversations stay. Whoever may push to the repository. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::retarget)]
    Retarget {
        repo: String,
        from: Vec<u8>,
        into: Vec<u8>,
        after: Option<Vec<u8>>,
        limit: u64,
    } = 48,
    #[tool_op(ends = at_once, description = "Clear away the branches whose work is in: delete every ref whose name starts with prefix (refs/heads/ for branches, refs/tags/ for tags) that the repository's head reaches, or that a merged change recorded as its source at that very commit. The head, a protected branch and one an open change has as its source or target stay, and so does one it cannot decide within the founded bounds. It takes limit refs a block from after and sends itself the next page. Whoever may push to the repository. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::prune)]
    Prune {
        repo: String,
        prefix: Vec<u8>,
        after: Option<Vec<u8>>,
        limit: u64,
    },
    #[tool_op(ends = at_once, description = "What an ownership program that was built before the trait `resource` told it (changed_hands) sends: an item of forge's was handed over, so forge reads the repository's owner again from ownership's record and lists it under them. An event about any other item changes nothing. Any account may, since only the record says whose it is.", example = crate::examples::transferred)]
    Transferred { event: KeyEvent } = 53,
    #[tool_op(ends = at_once, description = "Limit how many bytes a new file in git holds on this network, in every repository, or lift the limit with null; a founding sets none. From then on whatever would store a larger file (a push, a commit, a merge, a rebase) is refused whole, naming the file's path, its size and the limit. A file forge stores already stays: it reads, it clones and a push may bring it again. The validators' vote or an account holding forge's name (programs' Names). FileLimit answers it.", example = crate::examples::set_file_limit)]
    SetFileLimit { bytes: Option<u64> },
    #[tool_op(ends = at_once, description = "For a git client that breaks off an upload: give up what you staged in repo, every upload of yours there still under way. What nothing else names then goes over the next blocks. Returns whether more of yours is left there than one run dropped: send it again while it answers true.", returns = bool, example = crate::examples::unstage)]
    Unstage { repo: String },
    #[tool_op(ends = at_once, description = "Only a program that has just come into the role ci sends it, once: forge tells it each squash that waits for its word, and puts away what forge kept while it ran checks itself, whose pending statuses become superseded. limit rows a block from after, sending itself the next page. Any account may; once nothing is left it changes nothing. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::let_checks_go)]
    LetChecksGo { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(
        ends = at_once,
        description = "forge sends this itself, and nobody has to: the next page of the work a moved or deleted branch, an ended change or an upgrade leaves, which counts what is still named and lets go of what is not. Sent while a page is booked, it works on one more; once nothing waits it writes nothing. Any account may."
    )]
    CarryOn,
    #[tool_op(ends = later, description = "Put a tag or a branch at a commit forge holds, or move one, with pack null: a version v1.0 is the ref refs/tags/v1.0 from old null to new, the commit's full id. new null deletes a ref. Each ref moves from old to new under the rules a Push has (whoever may push, a fast-forward unless force is allowed, no protected branch of a repository that requires a review or a status, but for its first push), and one that may not says why in refused, moving nothing (stale info: it is not at old). With a pack it takes a git push of any size, for a git client: the entries of a held pack from the byte pack.from on (0 the first time), each after every object it names and after the base of its delta, named by its id; shallow names the commits pushed without their parents. Returns Received: next is the byte to send the same op from again, or null once the whole pack is in, before which no ref moves; refs answers the first of those asked, as many as the run came to: send the rest again, without the pack. forge keeps what it stored until a ref reaches it, or until you drop it with Unstage. Refused whole when it brings a new file larger than the network's limit (FileLimit), naming the file. Whoever may push to the repository. Ends when the last check it started has, where CI runs some for it; Statuses says how each stands.", returns = Received, example = crate::examples::receive)]
    Receive {
        repo: String,
        pack: Option<PackFrom>,
        shallow: Vec<String>,
        refs: Vec<RefMove>,
    },
    #[tool_op(ends = at_once, description = "Set how many changes of each merge line of repo are tested at once: its depth, 1 or more, 1 where it was never set. Raise it where finished changes queue for their turn and there are computers to test them side by side. At 3 the first three are tested, each on the squash of the one in front of it: the second as if the first had landed, the third as if both had. So each still lands on exactly what was tested and in the order asked, and where one leaves, those behind it are tested again without it. One that fails behind the front waits there for its turn to leave, since the fault may be of one in front of it, but counts for nothing here: those behind it are tested without it at once, and the next change has its turn. Neither does one with no check left to run: it passed behind the front, or waits only for a check that still runs at its own head, and the next change is tested on its squash. It counts from the next step of each line on, and a lower depth throws no test away. Whoever may change the repository's settings. MergeTested answers it.", example = crate::examples::set_merge_depth)]
    SetMergeDepth { repo: String, depth: u64 },
    #[tool_op(ends = at_once, description = "Only the scheduler sends it: why a step forge booked for the merge line of repo into into was refused whole. The change that step was working on takes the refusal: the front one leaves the line with it, and so does any whose source moved and whose new head the step was to read, while one behind the front whose squash it was to build waits without one.", example = crate::examples::merge_stage_refused)]
    MergeStageRefused {
        repo: String,
        into: Vec<u8>,
        refused: scheduler_role::RunRefused,
    },
    #[tool_op(ends = at_once, description = "Change what you changed of a change and leave the rest as it stands by now. title sets it. body names in over the whole body you wrote yours from, as forge_change showed it, and in text the whole new one: what you changed of it goes into the body that stands by now, so nothing someone else wrote since is lost, and where you both changed the same words both are there, theirs first. Given a piece of the body as over, it finds nothing to replace and adds text at the end. add asks more reviewers and remove takes some off; whoever else is asked stays. An op that changes nothing by then writes and tells nothing; one that asks for no change at all is refused. Its author, or whom they let in on it.", returns = OpReply, example = crate::examples::amend)]
    ChangeAmend {
        repo: String,
        n: u64,
        title: Option<String>,
        body: Option<Rewrite>,
        add: Vec<Principal>,
        remove: Vec<Principal>,
    },
    #[tool_op(ends = at_once, description = "Change a repository's settings: its head branch (the default one), whether pushes may force, whether they may delete refs. A field left null stays, so two people who change different ones both keep theirs. head names a ref the repository has, or any while it has none. Whoever may change the repository's settings.", example = crate::examples::settings_edit)]
    SettingsEdit {
        repo: String,
        head: Option<Vec<u8>>,
        allow_force: Option<bool>,
        allow_delete: Option<bool>,
    } = 62,
    #[tool_op(
        ends = at_once,
        description = "From a program only: drop the watch it kept from before, which is told until then. Send it once you are subscribed at the subscriptions role, where this forge announces each event. One that still tells watches alone has no such op, so a program that sends it is updated after forge."
    )]
    #[deprecated(
        note = "only a program whose watch is kept from before the subscriptions role sends it"
    )]
    DropWatch,
    #[tool_op(ends = at_once, description = "Send change n into another branch, into (a full ref name, like refs/heads/main), which must exist: where it goes in moves, and what it brings, its number, reviews and conversation stay. Retarget moves every open change of one branch at once; ChangeRepoint gives a change another source. Refused while it waits in its merge line (MergeLeave takes it out). Its author, or whom they let in on it. Returns Change.", returns = OpReply, example = crate::examples::change_retarget)]
    ChangeRetarget { repo: String, n: u64, into: Vec<u8> },
    #[tool_op(ends = at_once, description = "forge books this itself, and nobody has to send it: announce change n as approved, or as approved no more, where that moved since it was last announced. Nothing where it did not, or once the change is over. Any account may.", example = crate::examples::tell_approval)]
    TellApproval { repo: String, n: u64 },
    #[tool_op(ends = at_once, description = "Say that a repository here is a copy of one that lives elsewhere, at being its link (duck://… or https://…); null says that it lives here. What only copies it can't take a change, so from then on ChangeOpen there is refused and names that link. forge-sync says it of each mirror by itself, as it syncs. Whoever may change the repository's settings.", example = crate::examples::lives_at)]
    LivesAt { repo: String, at: Option<String> },
}

/// A text, and the whole text it was written from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rewrite {
    pub over: String,
    pub text: String,
}

/// A held pack and the byte of it a run takes entries from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PackFrom {
    pub pack: BlobId,
    pub from: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefMove {
    pub name: Vec<u8>,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// The refs one [`Op::Receive`] decided, and the byte of the pack the next one goes on from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Received {
    pub refs: Vec<RefDecided>,
    pub next: Option<u64>,
}

/// A ref that moved, or why it did not.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefDecided {
    pub name: Vec<u8>,
    pub refused: Option<String>,
}

impl Op {
    pub fn repo(&self) -> Option<&str> {
        match self {
            Op::Create { repo, .. }
            | Op::RequireReview { repo, .. }
            | Op::RequireStatus { repo, .. }
            | Op::SetMergeDepth { repo, .. }
            | Op::Configure { repo, .. }
            | Op::SettingsEdit { repo, .. }
            | Op::LivesAt { repo, .. }
            | Op::Push { repo, .. }
            | Op::Receive { repo, .. }
            | Op::Merge { repo, .. }
            | Op::ChangeOpen { repo, .. }
            | Op::ChangeEdit { repo, .. }
            | Op::ChangeAmend { repo, .. }
            | Op::ChangeClose { repo, .. }
            | Op::ReviewSubmit { repo, .. }
            | Op::Stage { repo, .. }
            | Op::SquashMerge { repo, .. }
            | Op::Rebase { repo, .. }
            | Op::ChangeRepoint { repo, .. }
            | Op::ChangeRetarget { repo, .. }
            | Op::DeleteBranch { repo, .. }
            | Op::Protect { repo, .. }
            | Op::Status { repo, .. }
            | Op::Archive { repo, .. }
            | Op::Dispatch { repo, .. }
            | Op::MergeAsk { repo, .. }
            | Op::MergeLeave { repo, .. }
            | Op::MergeStage { repo, .. }
            | Op::MergeStageRefused { repo, .. }
            | Op::Retarget { repo, .. }
            | Op::Prune { repo, .. } => Some(repo),
            Op::Tool(tool) => Some(tool.repo()),
            Op::DropWatch
            | Op::AdoptOwners { .. }
            | Op::SetFileLimit { .. }
            | Op::Transferred { .. }
            | Op::Unstage { .. }
            | Op::LetChecksGo { .. }
            | Op::TellApproval { .. }
            | Op::CarryOn => None,
        }
    }
}

pub fn repo_key(repo: &str) -> String {
    repo.to_owned()
}

pub fn settings_key(repo: &str) -> String {
    format!("{repo}/settings")
}

pub fn change_key(repo: &str, n: u64) -> String {
    format!("{repo}/changes/{n}")
}

pub fn owned_repo_key(repo: &str) -> Vec<u8> {
    crate::tables::CUSTODY.key(&repo.to_owned())
}

pub fn owned_settings_key(repo: &str) -> Vec<u8> {
    crate::tables::SETTINGS_CUSTODY.key(&repo.to_owned())
}

pub fn owned_change_key(repo: &str, n: u64) -> Vec<u8> {
    crate::tables::AUTHORSHIP.key(&(repo.to_owned(), n))
}

pub fn space_key(account: ::program::AccountNumber) -> String {
    format!("~{account}")
}

pub fn space_named(segment: &str) -> Option<::program::AccountNumber> {
    let digits = segment.strip_prefix('~')?;
    let account: ::program::AccountNumber = digits.parse().ok()?;
    let canonical = account.to_string() == digits;
    canonical.then_some(account)
}

pub fn space_of(repo: &str) -> Option<::program::AccountNumber> {
    let (space, _) = repo.split_once('/')?;
    space_named(space)
}

pub fn repo_segments(repo: &str) -> Vec<&str> {
    repo.split('/').collect()
}

pub fn repo_in(tail: &[String]) -> Option<(String, &[String])> {
    forge_trait::links::repo_in(tail).filter(|(repo, _)| valid_repo_name(repo))
}

/// A key forge names in the access program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessKey {
    /// An account's space: who may create repositories in it.
    Space(::program::AccountNumber),
    /// A repository: who may push and merge.
    Repo(String),
    /// A repository's settings.
    Settings(String),
    /// A change of a repository.
    Change { repo: String, n: u64 },
}

pub fn key_of(key: &str) -> Option<AccessKey> {
    if valid_repo_name(key) {
        return Some(AccessKey::Repo(key.to_owned()));
    }
    if let Some(account) = space_named(key) {
        return Some(AccessKey::Space(account));
    }
    let settings = key
        .strip_suffix("/settings")
        .filter(|repo| valid_repo_name(repo));
    if let Some(repo) = settings {
        return Some(AccessKey::Settings(repo.to_owned()));
    }
    let (repo, n) = key.rsplit_once("/changes/")?;
    let n = n.parse().ok()?;
    valid_repo_name(repo).then(|| AccessKey::Change {
        repo: repo.to_owned(),
        n,
    })
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum Service {
    ReceivePack,
    UploadPack,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(crate::Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Repos { height: u64, page: PageResponse<RepoInfo> })]
    #[tool_query(description = "Every repository but the archived ones, by latest activity: name, hash, owner, settings, ref count. Limits run 1 to the founded page size.", example = crate::examples::repos)]
    Repos { page: PageRequest },
    #[ask(Reply::Repo { height: u64, repo: RepoInfo, bounds: Bounds })]
    #[tool_query(description = "One repository's record (the account that created it, its settings, its hash) and the founded bounds (page size, walk and byte limits). Whose it is now, and who may push, is Access'.", example = crate::examples::one_repo)]
    Repo { repo: String },
    #[ask(Reply::Refs { height: u64, page: PageResponse<RefInfo> })]
    #[tool_query(description = "A repository's refs in byte-name order, each name as bytes with its target oid.", example = crate::examples::refs)]
    Refs { repo: String, page: PageRequest },
    #[ask(bytes)]
    #[tool_query(description = "For a git client: the ref advertisement of a service, as git's raw bytes, not a Reply. Read refs with Refs or RefNames.", example = crate::examples::advertise)]
    Advertise { repo: String, service: Service },
    #[ask(bytes)]
    #[tool_query(description = "For a git client: an upload-pack (protocol v2) request answered with git's raw bytes, not a Reply. Read history with Log and files with Tree and Blob.", example = crate::examples::upload)]
    Upload { repo: String, request: Vec<u8> },
    /// The history `from` reaches, less what `exclude` reaches (`git log
    /// exclude..from`): a change's own commits exclude its target.
    #[ask(Reply::Log { height: u64, tip: String, page: PageResponse<CommitInfo> })]
    #[tool_query(description = "The commits from reaches, less what exclude reaches (git log exclude..from), newest first: oid, tree, parents, message, author and committer.", example = crate::examples::log)]
    Log {
        repo: String,
        from: Revision,
        exclude: Option<Revision>,
        page: PageRequest,
    },
    #[ask(Reply::Tree { height: u64, tree: String, page: PageResponse<TreeInfo> })]
    #[tool_query(description = "The entries of a directory at the oid of a commit, a tree or a tag of one; path [] is the root.", example = crate::examples::tree)]
    Tree {
        repo: String,
        at: String,
        path: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::Blob { height: u64, blob: BlobView })]
    #[tool_query(description = "A file by blob oid: its size, whether it is text, and the bytes of text alone, whole or a byte range. A binary file answers content binary with no bytes, whatever range is asked: git clone the repository for those (a sparse checkout for a few files). A file over Bounds.blob_bytes answers oversize with no bytes until a range is asked, and each range of it is text or binary on its own bytes.", example = crate::examples::blob)]
    Blob {
        repo: String,
        oid: String,
        range: Option<ByteRange>,
    },
    /// None base means the empty tree, for a root commit's diff.
    #[ask(Reply::Diff { height: u64, base: Option<String>, head: String, total_files: u64, page: PageResponse<FileDiff> })]
    #[tool_query(description = "What changed from base (null: the empty tree) to head, per file with hunks, or one file when path is given. A change's diff has as its base the one Compare answers of its source into its target, and as its head its source head; a merged one's goes from its target_head to the commit it merged as. A page holds limit files (with a path, limit lines of that file) at most Bounds.blob_bytes of line bytes and no more than one question reads; a file cut short goes on in the next page, its header repeated. Files come in the order of their paths, however many there are; total_files says how many, or 0 beside files where they are too many to count in one question: then the page whose next is null says it.", example = crate::examples::diff)]
    Diff {
        repo: String,
        base: Option<String>,
        head: String,
        path: Option<Vec<u8>>,
        page: PageRequest,
    },
    #[ask(Reply::Compare { height: u64, comparison: Comparison })]
    #[tool_query(description = "How two revisions stand to each other: their resolved heads, the merge base, how many commits from is ahead and behind, and mergeability: UpToDate (into holds from already), FastForward, Diverged or Unrelated. It does not say whether diverged ones merge cleanly: the merge finds that. How a change merges is MergeStanding's to say.", example = crate::examples::compare)]
    Compare {
        repo: String,
        from: Revision,
        into: Revision,
    },
    #[ask(Reply::Changes { height: u64, page: PageResponse<ChangeSummary> })]
    #[tool_query(description = "A repository's changes in number order, filtered by author, involvement or state: author, endpoints, counts and verdicts. Each page counts matching changes and reads current records. Resume after the last returned number across forge writes; earlier numbers are not revisited.", example = crate::examples::changes)]
    Changes {
        repo: String,
        filter: ChangeFilter,
        page: PageRequest,
    } = 11,
    /// The change, its two heads and a page of its reviews.
    #[ask(Reply::Change { height: u64, change: Change, source_head: Option<String>, target_head: Option<String>, reviews: PageResponse<Review> })]
    #[tool_query(description = "One change: its record and body, its source and target heads (fixed after closing or merging), and a page of its reviews, each whole with its comments at lines.", example = crate::examples::change)]
    Change {
        repo: String,
        n: u64,
        page: PageRequest,
    },
    #[ask(Reply::Closure { height: u64, listed: Vec<Listed>, next: Walk })]
    #[tool_query(description = "For a fetch: the objects a walk's wants reach less what its haves reach, a page at a time; send next back for the rest.", example = crate::examples::closure)]
    Closure { repo: String, walk: Walk } = 14,
    // A repository's protected branches, in byte-name order; its head is protected besides.
    #[ask(Reply::Protected { height: u64, page: PageResponse<Vec<u8>> })]
    #[tool_query(description = "A repository's protected branches in byte order; its head is protected besides.", example = crate::examples::protected)]
    Protected { repo: String, page: PageRequest },
    // the refs whose name starts with `prefix` ("" for every ref), byte-name order, names as text
    #[ask(Reply::RefNames { height: u64, page: PageResponse<RefName> })]
    #[tool_query(description = "The refs whose name starts with prefix (\"\" for every ref), names as text, with their target oids.", example = crate::examples::ref_names)]
    RefNames {
        repo: String,
        prefix: String,
        page: PageRequest,
    },
    // what `Diff` answers less the hunks: each file's paths as text, kinds, sizes and line counts
    #[ask(Reply::DiffStat { height: u64, base: Option<String>, head: String, total_files: u64, page: PageResponse<FileStat> })]
    #[tool_query(description = "What Diff answers less the hunks, each changed file once and limit files a page, or as many as one question reads: each file's path as text, status, kinds, sizes and line counts. total_files is as Diff has it.", example = crate::examples::diff_stat)]
    DiffStat {
        repo: String,
        base: Option<String>,
        head: String,
        page: PageRequest,
    },
    // every status of a commit, by reporter, then context
    #[ask(Reply::Statuses { height: u64, page: PageResponse<CommitStatus> })]
    #[tool_query(description = "How the tests and other checks of a commit stand, whoever runs them: every status of it, by reporter then context, with state, url and height.", example = crate::examples::statuses)]
    Statuses {
        repo: String,
        commit: String,
        page: PageRequest,
    } = 19,
    // whether a repository is archived
    #[ask(Reply::Archived { height: u64, archived: bool })]
    #[tool_query(description = "Whether a repository is archived.", example = crate::examples::archived)]
    Archived { repo: String } = 22,
    // the archived repositories, in name order: what `Repos` leaves out
    #[ask(Reply::ArchivedRepos { height: u64, page: PageResponse<RepoInfo> })]
    #[tool_query(description = "The archived repositories, which Repos leaves out, in name order.", example = crate::examples::archived_repos)]
    ArchivedRepos { page: PageRequest },
    // `Closure` less the trees: the commits the walk reaches, newest first, and the tags, trees
    // and blobs a want names itself; the client expands each commit's tree against its parents'
    // from tree bodies it reads itself (`gitcore::walk::Trees`). Answers `Reply::Closure`.
    #[ask(Reply::Closure { height: u64, listed: Vec<Listed>, next: Walk })]
    #[tool_query(description = "Closure less the trees: the commits a walk reaches, newest first, and the tags, trees and blobs a want names itself; send next back for the rest.", example = crate::examples::history)]
    History { repo: String, walk: Walk },
    // `History` cut `deepen` commits below each want, for a shallow fetch (`git fetch --depth`),
    // and the boundary that leaves (`gitcore::walk::shallow_history`).
    #[ask(Reply::Shallow { height: u64, listed: Vec<Listed>, next: DeepWalk, shallow: Vec<String>, unshallow: Vec<String> })]
    #[tool_query(description = "For a shallow fetch (git fetch --depth): History cut deepen commits below each want, and once its depths are walked the boundary, shallow (new) and unshallow (the client's, now passed); send next back for the rest.", example = crate::examples::shallow)]
    Shallow { repo: String, walk: DeepWalk },
    // Each of `from` against `into`, in order, as `Compare` answers one: a branch that cannot be
    // counted (past the walk bound, or no such ref) is refused alone. The answer may come to the
    // first of `from` alone, one at least, where the rest are past what one question reads.
    #[ask(Reply::Compares { height: u64, into: String, compared: Vec<Compared> })]
    #[tool_query(description = "Many branches against one head in one read: for each, what Compare answers, or why it could not be counted. The answer may come to the first of from alone, one at least, where the rest are past what one question reads: ask for those again.", example = crate::examples::compares)]
    Compares {
        repo: String,
        into: Revision,
        from: Vec<Revision>,
    },
    #[ask(Reply::ReviewRequests { height: u64, page: PageResponse<ChangeSummary> })]
    #[tool_query(description = "The open changes, across every repository, that wait for principal's review of their current head. principal is whose review they ask for: when a person asks you what waits for them, their account, not yours. Paged over the changes principal is involved in. A page can be empty with a next cursor: go on until next is null.", example = crate::examples::review_requests)]
    ReviewRequests {
        principal: Principal,
        page: PageRequest,
    },
    #[ask(Reply::Bounds { height: u64, bounds: Bounds })]
    #[tool_query(description = "The founded bounds (page size, walk and byte limits), with no repository named.", example = crate::examples::bounds)]
    Bounds = 29,
    #[ask(Reply::ReviewRequired { height: u64, required: bool })]
    #[tool_query(description = "Whether the repository merges only what a named reviewer other than the author approved (RequireReview).", example = crate::examples::review_required)]
    ReviewRequired { repo: String },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Plain-text labels of links, sorted and deduplicated, a page at a time: [repo, change number] and [repo, change, change number] read as the change's title and state, and [repo, change, change number, seq] as the message seq of its conversation: the change's name, the message's author and its words, or a program's own notice by its words alone. [repo] reads as the repository's name, [repo, ref, refs, heads, main] as branch main in it and [repo, ref, refs, tags, v1] as tag v1 in it, whether or not that ref is there yet, [repo, commit, commit id] and [repo, commit, commit id, check, context] by the short commit, and lines of a file at a commit by the file's name. Missing or unsupported targets have a null label. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Entries { height: u64, entries: Vec<ObjectEntry> })]
    #[tool_query(description = "For a fetch: how Forge stores each named object, loose (read it as the blob whose id is its oid) or packed (its kind, size, delta base and a slice of its pack entry's bytes). Packed bytes stop at the founded diff bytes, and the answer where one question's reads do, at one object at least: ask for the rest again; first_entry_from resumes the first object's entry at that byte.", example = crate::examples::entries)]
    Entries {
        repo: String,
        oids: Vec<String>,
        first_entry_from: u64,
    },
    #[ask(Reply::Lines { height: u64, page: PageResponse<(LineRead, Option<FileLines>)> })]
    #[tool_query(description = "Lines of files at commits, a batch of reads sorted and deduplicated, a page at a time. Each read names a repository, the oid of a commit, a tree or a tag of one as at, a file path and lines first..=last counted from 1, and answers the file's blob oid, whether it is text, its line count and those lines cut at its end, or null where the repository, commit or file is not there or the range does not count from 1 in order. A file over the founded blob_bytes answers Oversize and a binary one Binary, both with no lines. A page holds limit reads and at most blob_bytes of line bytes; resume the same reads with next.", example = crate::examples::lines)]
    Lines {
        reads: Vec<LineRead>,
        page: PageRequest,
    } = 34,
    #[ask(Reply::StatusRequired { height: u64, page: PageResponse<(String, Principal)> })]
    #[tool_query(description = "The statuses this repository's merge lines require on the commit they land: each context and whose status it must be, a page at a time.", example = crate::examples::status_required)]
    StatusRequired { repo: String, page: PageRequest },
    #[ask(Reply::RepoCards { height: u64, page: PageResponse<RepoCard> })]
    #[tool_query(description = "Every repository but the archived ones, by latest activity, as a listing shows it: its record, how many branches and tags it has, its open changes from a branch, and the commit its head branch points at (oid, summary, author, the statuses the repository requires counted on it, a required one not reported yet as pending, and the first paragraph of the README there, each one line of at most 350 characters), or no commit for an unborn head or one this node cannot read. Limits run 1 to the founded page size.", example = crate::examples::repo_cards)]
    RepoCards { page: PageRequest },
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[tool_query(description = "A preview of the link to path (its decoded components): a code link's lines from its first, at most lines of them and none past its last; what LinkPreviews says of a change, a commit, a branch or anything else; null where the link names nothing forge holds.", example = crate::examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::Tool { height: u64, json: String })]
    #[tool_query(description = "What a forge_* tool answers: its arguments as the tool takes them (a branch, a tag, a full ref or a commit id as text, the head branch where it is omitted; paths as text), and its answer as the JSON text the tool shows.", example = crate::examples::tool)]
    Tool(crate::tool::ToolQuery),
    #[ask(Reply::Review { height: u64, review: Review })]
    #[tool_query(description = "One review of a change whole, by its id, counted from 1: its verdict, its body and its comments, each with its path, side and line.", example = crate::examples::review_query)]
    Review { repo: String, n: u64, id: u64 },
    #[ask(Reply::Boundaries { height: u64, boundaries: Vec<String> })]
    #[tool_query(description = "Which of the commits asked of (at most the founded page size) forge holds without a parent, each a shallow boundary a push named that every history walk stops at; the others, and oids it holds no commit for, are left out.", example = crate::examples::boundaries)]
    Boundaries { repo: String, oids: Vec<String> },
    #[ask(Reply::MergeLine { height: u64, staged: Option<StagedMerge>, page: PageResponse<MergeWaiting> })]
    #[tool_query(description = "A target branch's merge line: the squash staged for its front change (null while none is), and the changes waiting, front first, each with the source head it was asked at and who asked, a page at a time. MergeTested answers the squashes behind the front one's.", example = crate::examples::merge_line)]
    MergeLine {
        repo: String,
        into: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: a change's access, anyone reading and posting; null where kind and id name no change.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 48,
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: a change's title, <repo> #<n>: <title>, and its link path, [<repo>, change, <n>]; null where kind and id name no change.", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Conversation(Option<resource_trait::Resource>))]
    #[tool_query(description = "Where change n's conversation is: its resource in conversations, kind change and id <repo>:<n>; null where there is no such change.", example = crate::examples::conversation)]
    Conversation { repo: String, n: u64 },
    #[ask(Reply::Reaches { height: u64, children: Vec<Vec<Vec<u8>>> })]
    #[tool_query(description = "The objects each of oids names, in order: a commit's tree and parents and, where Rebase made it, the head it was rebased from, a tree's entries, a tag's object, and a packed object's delta base; none for a blob or an object forge does not hold. At most push_walk oids, and the answer may come to the first of them alone, one at least, where the rest are past what one question reads: ask for those again. An object forge holds that this node cannot read, or that does not parse, is refused naming it.", example = crate::examples::reaches)]
    Reaches { oids: Vec<Vec<u8>> } = 52,
    #[ask(Reply::Unreached { height: u64, unreached: Unreached, newest_named: Option<u64> })]
    #[tool_query(description = "What forge let go of because no ref, change, review, merge line or upload reached it: how many objects (released) and their bytes (released_bytes). gone, done and open tell of the passes earlier builds ran for it, and newest_named is always null.", example = crate::examples::unreached_state)]
    Unreached,
    #[ask(Reply::Commits { height: u64, commits: Vec<HeldCommit>, next: Option<Vec<u8>> })]
    #[tool_query(description = "Every commit forge holds, a page at a time in oid order: the loose ones (packed false, the objects a flush stored) or the packed ones (packed true, the objects of the packs forge holds), each with its parents, author, author time and summary line. A page reads limit objects, at most push_walk or as many as one question reads, and skips what is not a commit; next is the raw key to resume after, null after the last page. An object forge holds that this node cannot read, or that does not parse, is refused naming it.", example = crate::examples::commits)]
    Commits {
        packed: bool,
        after: Option<Vec<u8>>,
        limit: u64,
    },
    #[ask(Reply::RefsAfter { height: u64, refs: Vec<RefName>, more: bool })]
    #[tool_query(description = "A repository's refs after the name after (null: from the first) in byte-name order, names as text with their target oids: at most limit, up to the founded page size, and whether more follow. Its cursor is a ref name, not a listing, so forge's writes do not restart a walk: resume after the last name it answered.", example = crate::examples::refs_after)]
    RefsAfter {
        repo: String,
        after: Option<String>,
        limit: u64,
    },
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the changes a reader's links [repo, change number] or [repo, change, change number] name stand, a page at a time: merged, closed, or open and waiting on the account whose move it is (the first of its reviewers it still asks for a review, as ReviewRequests lists them, else its author) or on its checks while it is in its merge line, each with when it last moved. Null for any other target. An omitted limit returns one reference.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Link(Option<resource_trait::before::Linked>))]
    #[tool_query(description = "For conversations: the change a change link's tail names, [repo, number] or [repo, change, number], or [repo, change, number, seq] for the message seq of its conversation.", example = crate::examples::link)]
    Link { tail: Vec<String> },
    #[ask(Reply::MergeLeft { height: u64, left: Option<MergeLeft> })]
    #[tool_query(description = "Why change n last left a merge line without landing, the target it was asked into and the height it left at, kept until it is asked again or its source moves; null otherwise.", example = crate::examples::merge_left)]
    MergeLeft { repo: String, n: u64 },
    #[ask(Reply::RepoCount { height: u64, repos: u64 })]
    #[tool_query(description = "How many repositories are not archived: how many Repos and RepoCards list over all their pages. Refused where the repositories made before forge counted them are not all indexed yet (the walk an upgrade starts).", example = crate::examples::repo_count)]
    RepoCount,
    #[ask(Reply::OwnedRepos { height: u64, page: PageResponse<RepoCard> })]
    #[tool_query(description = "One owner's repositories but the archived ones, by latest activity, each as RepoCards shows it. The owner is whom the ownership role records now: an account, a program (read as the account it acts as), a group or the validators' vote; a repository handed over is listed under its new owner, though its record's owner stays the account that created it. Refused where the repositories made before forge kept this list are not all indexed yet (the walk an upgrade starts). Limits run 1 to the founded page size.", example = crate::examples::owned_repos)]
    OwnedRepos {
        owner: ownership_role::Party,
        page: PageRequest,
    },
    #[ask(Reply::FileLimit { height: u64, bytes: Option<u64> })]
    #[tool_query(description = "The most bytes a new file in git holds on this network, which SetFileLimit sets; null while none is set.", example = crate::examples::file_limit)]
    FileLimit,
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a review asked for: who asks, the change and its link); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::Admits { height: u64, admitted: bool })]
    #[tool_query(description = "Whether repo lets account push (which merges too), or change its settings, as forge itself decides it for an op the account sends. A program that acts on a repository for an account asks here first.", example = crate::examples::admits)]
    Admits {
        repo: String,
        account: u64,
        right: Right,
    },
    #[ask(Reply::Folder { height: u64, page: PageResponse<Open<FolderFile>> })]
    #[tool_query(description = "A page of the files directly in the folder path of repo at the oid at of a commit, a tree or a tag of one, in name order, each with its text; with into, the files merging at into it would leave there, merged three ways from their merge base, one that does not merge saying so, and at and into are then each the oid of a commit or of a tag of one. Folders and symbolic links in it are left out, and a folder that is not there has no files.", example = crate::examples::folder)]
    Folder {
        repo: String,
        at: String,
        into: Option<String>,
        path: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::ChangesListed(PageRows<ChangeSummary>))]
    #[tool_query(description = "A repository's changes from the newest opened to the oldest, filtered as Changes filters them. A page reads no more changes than its limit, so one that few match may answer fewer, even none, and still name a next: go on with it.", example = crate::examples::changes_listed)]
    ChangesListed {
        repo: String,
        filter: ChangeFilter,
        page: PageRequest,
    },
    #[ask(Reply::RepoCard(RepoCard))]
    #[tool_query(description = "One repository as RepoCards shows it: its record, its branches, tags and open changes counted, and the commit its head points at with its checks.", example = crate::examples::repo_card)]
    RepoCard { repo: String },
    #[ask(Reply::RefsUnder(PageRows<RefInfo>))]
    #[tool_query(description = "A repository's refs whose name starts with the bytes prefix, in byte-name order, each name as bytes with its target oid. refs/heads/ lists its branches and refs/tags/ its tags. RefsBack answers them from the last back.", example = crate::examples::refs_under)]
    RefsUnder {
        repo: String,
        prefix: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::RefsNamed(Vec<RefInfo>))]
    #[tool_query(description = "The refs of a repository that bear one of the full names asked, as bytes, in the order asked; a name no ref bears is left out.", example = crate::examples::refs_named)]
    RefsNamed { repo: String, names: Vec<Vec<u8>> },
    #[ask(Reply::MergeTested { height: u64, depth: u64, page: PageResponse<Open<MergeTested>> })]
    #[tool_query(description = "What a target branch's merge line is testing: how many of its changes are tested at once (depth, which SetMergeDepth sets), and for each change whose turn to be tested came, front first, a page at a time, its squash and the commit it stands on (Staged), or why it has none on that commit (Refused): one behind the front waits so until those in front of it land, when it leaves, or one of them leaves, when it is built again.", example = crate::examples::merge_tested)]
    MergeTested {
        repo: String,
        into: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::MergeStanding(Open<MergeStanding>))]
    #[tool_query(description = "Why change n of repo does not merge, or how it would now. way is Blocked, with why; Waiting, in its merge line; or the op that merges it where it stands, by its name and with the heads it expects: Merge (the target fast-forwards, its result the source's commit), SquashMerge, or MergeAsk where the repository requires statuses, which merges it in either other case too. Beside it, whether the repository merges only what a named reviewer approved, and why the change, still open, last left its merge line. It judges the change, not you: whether you may merge is Admits', and whether a squash conflicts is found by the op that builds it.", example = crate::examples::merge_standing)]
    MergeStanding { repo: String, n: u64 },
    #[ask(Reply::Access { height: u64, push: Guarded, settings: Guarded })]
    #[tool_query(description = "Who owns repo and how its owner lets someone in: the key of the ownership program that a push answers to and the one a change of its settings does, each with its owner and the policy it is linked to, null where nothing guards it and anyone may. The owner lets an account push, or stops letting it, with ownership's LetWrite of the push key, program being this one, and hands the repository over with Transfer of every key it has. A repository from before settings had a key of their own answers the push key twice: whoever is let in there may change its settings too, and it is handed over once. Whether one account may is Admits'.", example = crate::examples::access)]
    Access { repo: String },
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: <repo>/change/<n> Comes while the change is open and Came once it is merged or closed; <repo>/commit/<commit>/check/<context> Comes until that check has ended there, and <repo>/commit/<commit> until every check told of there has; <repo> and <repo>/ref/<ref> always Comes, at the next move of a ref. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::RefsUnder(PageRows<RefInfo>))]
    #[tool_query(description = "What RefsUnder answers, from the last name back: a repository's refs whose name starts with the bytes prefix, in falling byte-name order. Names that end in a number of one length, as release tags do, come newest first: refs/tags/release/ with limit 1 answers the newest.", example = crate::examples::refs_back)]
    RefsBack {
        repo: String,
        prefix: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::MergeAskedAt(Option<u64>))]
    #[tool_query(description = "The height at which the merge of change n was asked for: the MergeAsk, Merge or SquashMerge that landed it, or that waits in its merge line. A merge line lands a change long after that, so whoever wants to know whether the person who merged it sent that op themselves asks identity's DoneBy with this height. Null while no merge was asked for, and for a change that landed before forge kept it.", example = crate::examples::merge_asked_at)]
    MergeAskedAt { repo: String, n: u64 },
    #[ask(Reply::LinkThings(::store::things::Things))]
    #[tool_query(description = "The change or repository each link into forge is in, as a line of a list keeps it, a page at a time: a change and what is said on it answer the change, by its repository, number and title; any other place in a repository answers the repository by its name. Null for what forge has none of.", example = crate::examples::link_things)]
    LinkThings(::store::things::LinkThings),
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "What text finds in forge, for whoever looks for something without saying which program keeps it: the repositories whose name holds every word of it, the last maybe only begun, and then, newest first, the changes whose number and title do, each as its link, its name and whether it is archived, or how the change stands. Repos and Changes list them all. A page may hold fewer than its limit, or none, and still have next. Refused until the walk an upgrade starts has put what stood before it in the index.", example = crate::examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::LinksInside(::store::found::Inside))]
    #[tool_query(description = "The files whose text holds each of several texts, in every repository as its default branch has it now, for whoever looks for something without saying which program keeps it: each file with a line that has every word of the text, as the link that opens it at that line, the line from the word found on, and its repository and path. It reads about 1 MiB in all, the repositories written to last first, each whole or not at all, and names those it did not read in unread: forge_grep, an agent's tool, reads one of any size a page at a time.", example = crate::examples::links_inside)]
    LinksInside(::store::found::LinksInside),
    #[ask(Reply::LivesAt(Option<String>))]
    #[tool_query(description = "The link of the repository that this one copies, such as a mirror's on the linked network; null where it lives here. No change is opened in a copy.", example = crate::examples::lives_at_asked)]
    LivesAt { repo: String },
    #[ask(Reply::ClosedAt(Option<u64>))]
    #[tool_query(description = "The height at which change n was closed without a merge, which with identity's DoneBy says whether the person it names as closing it sent that op themselves. Null for a change that isn't closed, and for one closed before forge kept it.", example = crate::examples::closed_at)]
    ClosedAt { repo: String, n: u64 },
    #[ask(Reply::MergeTimes(PageRows<Open<MergeTimes>>))]
    #[tool_query(description = "How long the merges of each repository took, a page of repositories at a time: waited, from the MergeAsk of each change its merge lines landed until it was in, and tested, from when forge built the squash of a change until the required checks that run on it judged it, which they did once each of them passed or one failed, so how long one test of the line takes, however many it tests side by side. A check that waits for what the change's own head says is no part of it, since the line tests the next change meanwhile. Each is the microseconds of all of them together (us) and how many took how long (spread, [bucket, count], by the buckets of abi's spread, whose counts add up to how many there were). Both only grow, so what came of a day is the difference of two reads; a network that keeps figures over time reads them by itself. waited has only what a merge line landed: no change that left it, and none merged without one. tested has every squash that was judged, more than one of a change that was tested again, and none that was built anew before or whose checks broke, were superseded or never came.", example = crate::examples::merge_times)]
    MergeTimes { page: PageRequest },
}

impl Query {
    /// The listing a page's cursor is bound to: this query with its page
    /// taken out.
    pub fn scope(&self) -> Vec<u8> {
        let mut scope = self.clone();
        if let Some(page) = scope.page_mut() {
            *page = PageRequest::default();
        }
        PageRequest::scope_of(&scope)
    }

    /// The page a listing asks for; an unpaged query has none.
    pub fn page(&self) -> Option<&PageRequest> {
        match self {
            Query::StatusRequired { page, .. }
            | Query::RepoCards { page }
            | Query::Repos { page }
            | Query::Refs { page, .. }
            | Query::Log { page, .. }
            | Query::Tree { page, .. }
            | Query::Diff { page, .. }
            | Query::Changes { page, .. }
            | Query::Change { page, .. }
            | Query::ReviewRequests { page, .. }
            | Query::Protected { page, .. }
            | Query::RefNames { page, .. }
            | Query::DiffStat { page, .. }
            | Query::Statuses { page, .. }
            | Query::ArchivedRepos { page }
            | Query::MergeLine { page, .. }
            | Query::MergeTested { page, .. }
            | Query::Folder { page, .. }
            | Query::ChangesListed { page, .. }
            | Query::RefsUnder { page, .. }
            | Query::RefsBack { page, .. }
            | Query::Lines { page, .. }
            | Query::OwnedRepos { page, .. }
            | Query::MergeTimes { page } => Some(page),
            Query::LinkPreviews(ask) => Some(&ask.page),
            Query::LinkStandings(ask) => Some(&ask.page),
            Query::LinkEnds(ask) => Some(&ask.page),
            Query::LinkThings(ask) => Some(&ask.page),
            Query::LinksFound(ask) => Some(&ask.page),
            Query::LinksInside(_)
            | Query::LivesAt { .. }
            | Query::RefsAfter { .. }
            | Query::Link { .. }
            | Query::Advertise { .. }
            | Query::Boundaries { .. }
            | Query::Upload { .. }
            | Query::Repo { .. }
            | Query::Blob { .. }
            | Query::Compare { .. }
            | Query::Closure { .. }
            | Query::Tool(_)
            | Query::Review { .. }
            | Query::Archived { .. }
            | Query::History { .. }
            | Query::Shallow { .. }
            | Query::Compares { .. }
            | Query::Bounds
            | Query::ReviewRequired { .. }
            | Query::Entries { .. }
            | Query::LinkPreview { .. }
            | Query::Discussable { .. }
            | Query::Label { .. }
            | Query::Conversation { .. }
            | Query::Admits { .. }
            | Query::Reaches { .. }
            | Query::Unreached
            | Query::MergeLeft { .. }
            | Query::MergeAskedAt { .. }
            | Query::ClosedAt { .. }
            | Query::RepoCount
            | Query::FileLimit
            | Query::Words { .. }
            | Query::RepoCard { .. }
            | Query::RefsNamed { .. }
            | Query::MergeStanding { .. }
            | Query::Access { .. }
            | Query::Commits { .. } => None,
        }
    }

    /// [`Query::page`], to continue a listing with its `next` cursor.
    pub fn page_mut(&mut self) -> Option<&mut PageRequest> {
        match self {
            Query::StatusRequired { page, .. }
            | Query::RepoCards { page }
            | Query::Repos { page }
            | Query::Refs { page, .. }
            | Query::Log { page, .. }
            | Query::Tree { page, .. }
            | Query::Diff { page, .. }
            | Query::Changes { page, .. }
            | Query::Change { page, .. }
            | Query::ReviewRequests { page, .. }
            | Query::Protected { page, .. }
            | Query::RefNames { page, .. }
            | Query::DiffStat { page, .. }
            | Query::Statuses { page, .. }
            | Query::ArchivedRepos { page }
            | Query::MergeLine { page, .. }
            | Query::MergeTested { page, .. }
            | Query::Folder { page, .. }
            | Query::ChangesListed { page, .. }
            | Query::RefsUnder { page, .. }
            | Query::RefsBack { page, .. }
            | Query::Lines { page, .. }
            | Query::OwnedRepos { page, .. }
            | Query::MergeTimes { page } => Some(page),
            Query::LinkPreviews(ask) => Some(&mut ask.page),
            Query::LinkStandings(ask) => Some(&mut ask.page),
            Query::LinkEnds(ask) => Some(&mut ask.page),
            Query::LinkThings(ask) => Some(&mut ask.page),
            Query::LinksFound(ask) => Some(&mut ask.page),
            Query::LinksInside(_)
            | Query::LivesAt { .. }
            | Query::RefsAfter { .. }
            | Query::Link { .. }
            | Query::Advertise { .. }
            | Query::Boundaries { .. }
            | Query::Upload { .. }
            | Query::Repo { .. }
            | Query::Blob { .. }
            | Query::Compare { .. }
            | Query::Closure { .. }
            | Query::Tool(_)
            | Query::Review { .. }
            | Query::Archived { .. }
            | Query::History { .. }
            | Query::Shallow { .. }
            | Query::Compares { .. }
            | Query::Bounds
            | Query::ReviewRequired { .. }
            | Query::Entries { .. }
            | Query::LinkPreview { .. }
            | Query::Discussable { .. }
            | Query::Label { .. }
            | Query::Conversation { .. }
            | Query::Admits { .. }
            | Query::Reaches { .. }
            | Query::Unreached
            | Query::MergeLeft { .. }
            | Query::MergeAskedAt { .. }
            | Query::ClosedAt { .. }
            | Query::RepoCount
            | Query::FileLimit
            | Query::Words { .. }
            | Query::RepoCard { .. }
            | Query::RefsNamed { .. }
            | Query::MergeStanding { .. }
            | Query::Access { .. }
            | Query::Commits { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RepoInfo {
    pub name: String,
    pub repo: Repo,
}
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefInfo {
    pub name: Vec<u8>,
    pub target: String,
}
// A ref as `RefNames` answers it: its name as text (a byte that is not UTF-8 reads as U+FFFD;
// `Refs` keeps the exact bytes).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefName {
    pub name: String,
    pub target: String,
}
// One file of a `DiffStat`: its path as text (the new path, or the old one for a delete), and
// what `FileDiff` says of it besides its hunks.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FileStat {
    pub path: String,
    pub status: FileStatus,
    pub old_kind: Option<EntryKind>,
    pub new_kind: Option<EntryKind>,
    pub old_size: u64,
    pub new_size: u64,
    pub content: Content,
    pub additions: u64,
    pub deletions: u64,
}

/// One read's answer. A reply is decoded once and read in place, so its
/// widest variant (a whole change record) is not boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Repos {
        height: u64,
        page: PageResponse<RepoInfo>,
    },
    Repo {
        height: u64,
        repo: RepoInfo,
        bounds: Bounds,
    },
    Refs {
        height: u64,
        page: PageResponse<RefInfo>,
    },
    Log {
        height: u64,
        tip: String,
        page: PageResponse<CommitInfo>,
    },
    Tree {
        height: u64,
        tree: String,
        page: PageResponse<TreeInfo>,
    },
    Blob {
        height: u64,
        blob: BlobView,
    },
    Diff {
        height: u64,
        base: Option<String>,
        head: String,
        total_files: u64,
        page: PageResponse<FileDiff>,
    },
    Compare {
        height: u64,
        comparison: Comparison,
    },
    Changes {
        height: u64,
        page: PageResponse<ChangeSummary>,
    } = 9,
    Change {
        height: u64,
        change: Change,
        source_head: Option<String>,
        target_head: Option<String>,
        reviews: PageResponse<Review>,
    },
    Closure {
        height: u64,
        listed: Vec<Listed>,
        next: Walk,
    } = 12,
    Protected {
        height: u64,
        page: PageResponse<Vec<u8>>,
    },
    RefNames {
        height: u64,
        page: PageResponse<RefName>,
    },
    DiffStat {
        height: u64,
        base: Option<String>,
        head: String,
        total_files: u64,
        page: PageResponse<FileStat>,
    },
    Statuses {
        height: u64,
        page: PageResponse<CommitStatus>,
    } = 17,
    Archived {
        height: u64,
        archived: bool,
    } = 20,
    ArchivedRepos {
        height: u64,
        page: PageResponse<RepoInfo>,
    },
    // A `Shallow` page: `listed` and `next` as `Closure`'s; once the depths are walked, `shallow`
    // names the new boundary and `unshallow` the client's boundaries the walk went past.
    Shallow {
        height: u64,
        listed: Vec<Listed>,
        next: DeepWalk,
        shallow: Vec<String>,
        unshallow: Vec<String>,
    },
    // A `Compares`: `into` resolved, and the branches asked, in order, as far as one question reads.
    Compares {
        height: u64,
        into: String,
        compared: Vec<Compared>,
    },
    ReviewRequests {
        height: u64,
        page: PageResponse<ChangeSummary>,
    },
    Bounds {
        height: u64,
        bounds: Bounds,
    } = 26,
    ReviewRequired {
        height: u64,
        required: bool,
    },
    LinkPreviews(::store::labels::Labels),
    Entries {
        height: u64,
        entries: Vec<ObjectEntry>,
    },
    Lines {
        height: u64,
        page: PageResponse<(LineRead, Option<FileLines>)>,
    } = 31,
    StatusRequired {
        height: u64,
        page: PageResponse<(String, Principal)>,
    },
    RepoCards {
        height: u64,
        page: PageResponse<RepoCard>,
    },
    LinkPreview(Option<::program::preview::Preview>),
    Tool {
        height: u64,
        json: String,
    },
    Review {
        height: u64,
        review: Review,
    },
    Boundaries {
        height: u64,
        boundaries: Vec<String>,
    },
    MergeLine {
        height: u64,
        staged: Option<StagedMerge>,
        page: PageResponse<MergeWaiting>,
    },
    Discussable(Option<resource_trait::before::Access>) = 45,
    Label(Option<resource_trait::Label>),
    Conversation(Option<resource_trait::Resource>),
    Reaches {
        height: u64,
        children: Vec<Vec<Vec<u8>>>,
    } = 49,
    Unreached {
        height: u64,
        unreached: Unreached,
        newest_named: Option<u64>,
    },
    Commits {
        height: u64,
        commits: Vec<HeldCommit>,
        next: Option<Vec<u8>>,
    },
    RefsAfter {
        height: u64,
        refs: Vec<RefName>,
        more: bool,
    },
    LinkStandings(::store::standings::Standings),
    Link(Option<resource_trait::before::Linked>),
    MergeLeft {
        height: u64,
        left: Option<MergeLeft>,
    },
    RepoCount {
        height: u64,
        repos: u64,
    },
    OwnedRepos {
        height: u64,
        page: PageResponse<RepoCard>,
    },
    FileLimit {
        height: u64,
        bytes: Option<u64>,
    },
    Words(Option<Box<notifier_trait::Words>>),
    Admits {
        height: u64,
        admitted: bool,
    },
    Folder {
        height: u64,
        page: PageResponse<Open<FolderFile>>,
    },
    ChangesListed(PageRows<ChangeSummary>),
    RepoCard(RepoCard),
    RefsUnder(PageRows<RefInfo>),
    RefsNamed(Vec<RefInfo>),
    MergeTested {
        height: u64,
        depth: u64,
        page: PageResponse<Open<MergeTested>>,
    },
    MergeStanding(Open<MergeStanding>),
    Access {
        height: u64,
        push: Guarded,
        settings: Guarded,
    },
    LinkEnds(::store::ends::Endings),
    MergeAskedAt(Option<u64>),
    LinkThings(::store::things::Things),
    LinksFound(::store::found::Found),
    LinksInside(::store::found::Inside),
    LivesAt(Option<String>),
    ClosedAt(Option<u64>),
    MergeTimes(PageRows<Open<MergeTimes>>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unreached {
    pub gone: u64,
    pub done: u64,
    pub open: Option<Collecting>,
    pub released: u64,
    pub released_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Collecting {
    pub at: u64,
    pub gone: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeldCommit {
    pub oid: String,
    pub parents: Vec<String>,
    pub author: String,
    pub time: i64,
    pub summary: String,
}

/// One object a fetch asked for, as Forge stores it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ObjectEntry {
    pub oid: String,
    pub stored: StoredEntry,
}

/// How Forge stores one object.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum StoredEntry {
    /// The blob whose id is its oid, which the node serves.
    Loose,
    /// Bytes `from..from + bytes.len()` of its pack entry of `entry_len` bytes; a delta resolves against `base`.
    Packed {
        kind: ObjectKind,
        len: u64,
        base: Option<String>,
        entry_len: u64,
        from: u64,
        bytes: Vec<u8>,
    },
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct Walk {
    pub haves: Vec<String>,
    pub commits: Vec<QueuedCommit>,
    pub objects: Vec<String>,
    pub trees: Vec<PendingTree>,
}

#[derive(
    Clone, Debug, PartialEq, PartialOrd, Ord, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct QueuedCommit {
    pub oid: String,
    pub time: i64,
    pub uninteresting: bool,
}

#[derive(
    Clone, Debug, PartialEq, PartialOrd, Ord, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct PendingTree {
    pub tree: String,
    pub against: Vec<String>,
    pub from: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub oid: String,
    pub kind: ObjectKind,
}

impl Walk {
    pub fn of(walk: gitcore::walk::Walk) -> Walk {
        Walk {
            haves: hexes(&walk.haves),
            commits: walk
                .commits
                .into_iter()
                .map(|queued| QueuedCommit {
                    oid: queued.id.to_hex(),
                    time: queued.time,
                    uninteresting: queued.uninteresting,
                })
                .collect(),
            objects: hexes(&walk.objects),
            trees: walk
                .trees
                .into_iter()
                .map(|pending| PendingTree {
                    tree: pending.tree.to_hex(),
                    against: hexes(&pending.against),
                    from: pending.from as u64,
                })
                .collect(),
        }
    }

    pub fn parse(&self, hash: HashKind) -> Option<gitcore::walk::Walk> {
        let hash = crate::objects::hash_of(hash);
        let mut trees = Vec::with_capacity(self.trees.len());
        for pending in &self.trees {
            trees.push(gitcore::walk::Pending {
                tree: gitcore::Oid::from_hex(hash, &pending.tree).ok()?,
                against: oids(hash, &pending.against)?,
                from: usize::try_from(pending.from).ok()?,
            });
        }
        let mut commits = Vec::with_capacity(self.commits.len());
        for queued in &self.commits {
            commits.push(gitcore::walk::Queued {
                id: gitcore::Oid::from_hex(hash, &queued.oid).ok()?,
                time: queued.time,
                uninteresting: queued.uninteresting,
            });
        }
        Some(gitcore::walk::Walk {
            haves: oids(hash, &self.haves)?,
            commits,
            objects: oids(hash, &self.objects)?,
            trees,
        })
    }
}

// A shallow fetch's walk (`gitcore::walk::Deep`): `walk` as `History` takes it, the depth it is cut
// at (None: only at the client's own boundaries, `client_shallows`), and the depths walked so far,
// which the client sends back as `next` gave them.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct DeepWalk {
    pub walk: Walk,
    pub deepen: Option<u32>,
    pub client_shallows: Vec<String>,
    pub depths: Vec<(String, u32)>,
    pub frontier: Vec<(String, u32)>,
}

impl DeepWalk {
    pub fn of(deep: gitcore::walk::Deep) -> DeepWalk {
        DeepWalk {
            walk: Walk::of(deep.walk),
            deepen: deep.deepen,
            client_shallows: hexes(&deep.client_shallows),
            depths: hexes_at(&deep.depths),
            frontier: hexes_at(&deep.frontier),
        }
    }

    pub fn parse(&self, hash: HashKind) -> Option<gitcore::walk::Deep> {
        let oid_hash = crate::objects::hash_of(hash);
        Some(gitcore::walk::Deep {
            walk: self.walk.parse(hash)?,
            deepen: self.deepen,
            client_shallows: oids(oid_hash, &self.client_shallows)?,
            depths: oids_at(oid_hash, &self.depths)?,
            frontier: oids_at(oid_hash, &self.frontier)?,
        })
    }
}

impl From<gitcore::Kind> for ObjectKind {
    fn from(kind: gitcore::Kind) -> ObjectKind {
        match kind {
            gitcore::Kind::Commit => ObjectKind::Commit,
            gitcore::Kind::Tree => ObjectKind::Tree,
            gitcore::Kind::Blob => ObjectKind::Blob,
            gitcore::Kind::Tag => ObjectKind::Tag,
        }
    }
}

impl From<ObjectKind> for gitcore::Kind {
    fn from(kind: ObjectKind) -> gitcore::Kind {
        match kind {
            ObjectKind::Commit => gitcore::Kind::Commit,
            ObjectKind::Tree => gitcore::Kind::Tree,
            ObjectKind::Blob => gitcore::Kind::Blob,
            ObjectKind::Tag => gitcore::Kind::Tag,
        }
    }
}

impl Listed {
    pub fn of(listed: gitcore::walk::Listed) -> Listed {
        Listed {
            oid: listed.id.to_hex(),
            kind: ObjectKind::from(listed.kind),
        }
    }

    pub fn parse(&self, hash: HashKind) -> Option<gitcore::walk::Listed> {
        let kind = gitcore::Kind::from(self.kind);
        let id = gitcore::Oid::from_hex(crate::objects::hash_of(hash), &self.oid).ok()?;
        Some(gitcore::walk::Listed { id, kind })
    }
}

fn hexes(ids: &[gitcore::Oid]) -> Vec<String> {
    ids.iter().map(gitcore::Oid::to_hex).collect()
}

fn oids(hash: gitcore::Hash, hexes: &[String]) -> Option<Vec<gitcore::Oid>> {
    hexes
        .iter()
        .map(|hex| gitcore::Oid::from_hex(hash, hex).ok())
        .collect()
}

fn hexes_at(ids: &[(gitcore::Oid, u32)]) -> Vec<(String, u32)> {
    ids.iter()
        .map(|(id, depth)| (id.to_hex(), *depth))
        .collect()
}

fn oids_at(hash: gitcore::Hash, hexes: &[(String, u32)]) -> Option<Vec<(gitcore::Oid, u32)>> {
    hexes
        .iter()
        .map(|(hex, depth)| Some((gitcore::Oid::from_hex(hash, hex).ok()?, *depth)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ObjectKind {
    Commit,
    Tree,
    Blob,
    Tag,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum OpReply {
    Change {
        height: u64,
        n: u64,
    },
    Review {
        height: u64,
        n: u64,
        id: u64,
    },
    Merged {
        height: u64,
        oid: String,
        change: Option<u64>,
    },
    Rebased {
        height: u64,
        n: u64,
        oid: String,
    },
    Previewed {
        height: u64,
        n: u64,
        oid: String,
    } = 5,
    /// Change n went out of its merge line without landing, and why.
    Left {
        height: u64,
        n: u64,
        reason: String,
    },
    /// Whether a status is required of a merge by now, and what goes on running although nothing
    /// waits for it any more, with the op that stops it.
    Required {
        height: u64,
        context: String,
        required: bool,
        still_runs: Option<String>,
    },
}

/// A change waiting in a merge line: its number, the source head it was asked at, who asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MergeWaiting {
    pub n: u64,
    pub source: String,
    pub by: Principal,
}

/// How a change last left a merge line without landing: the target, why and at what height.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MergeLeft {
    pub into: Vec<u8>,
    pub reason: String,
    pub height: u64,
}

/// How a change merges where it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MergeStanding {
    pub way: MergeWay,
    /// Only what a named reviewer other than its author approved merges here (`RequireReview`).
    pub review_required: bool,
    pub left: Option<MergeLeft>,
}

/// The op that merges a change now, by its name and with the heads it expects, or why none does:
/// the change waits in its merge line and merges there, or something stands in its way.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum MergeWay {
    Merge {
        expected_into: String,
        expected_from: String,
        result: String,
    },
    SquashMerge {
        expected_into: String,
        expected_from: String,
    },
    MergeAsk {
        expected_from: String,
    },
    Waiting,
    Blocked {
        why: String,
    },
}

/// The squash forge built for a change in a merge line: its source, the commit in front it sits on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StagedMerge {
    pub n: u64,
    pub source: String,
    pub base: String,
    pub commit: String,
}

/// Since when a change waits in its merge line, and when the last squash was built for it, until that is judged: both in ms.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MergeClock {
    pub asked: u64,
    pub built: Option<u64>,
}

/// How long something took, all told. `spread` says how many were how large, by the buckets of `abi::spread`.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Took {
    pub us: u64,
    pub spread: BTreeMap<u16, u64>,
}

/// `waited` counts each change a merge line landed, `tested` each squash where a required check failed or all that
/// run there passed.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MergesTook {
    pub waited: Took,
    pub tested: Took,
}

/// How long the merges of one repository took.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MergeTimes {
    pub repo: String,
    pub took: MergesTook,
}

/// Why a change in a merge line has no squash on `base`, the commit in front of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefusedMerge {
    pub n: u64,
    pub base: String,
    pub reason: String,
}

/// What a change in a merge line is tested as.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum MergeTested {
    Staged(StagedMerge),
    Refused(RefusedMerge),
}

impl MergeTested {
    pub fn base(&self) -> &str {
        match self {
            MergeTested::Staged(staged) => &staged.base,
            MergeTested::Refused(refused) => &refused.base,
        }
    }

    pub fn staged(&self) -> Option<&StagedMerge> {
        match self {
            MergeTested::Staged(staged) => Some(staged),
            MergeTested::Refused(_) => None,
        }
    }
}

pub const PACK_KIND: &str = forge_trait::PACK;

pub const REPO_NAME_RULE: &str = "A repository name is letters, digits, dots, underscores or hyphens, not starting with a dot or ending in .git, alone or after the space ~<account>/ of an account the identity role holds.";

/// The first thing that keeps a name from being a repository's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameFault {
    /// what stands before the slash is no account's space
    Space,
    Empty,
    Character(char),
    LeadingDot,
    EndsInGit,
}

pub fn repo_name_fault(name: &str) -> Option<NameFault> {
    let (space, name) = match name.split_once('/') {
        Some((space, name)) => (Some(space), name),
        None => (None, name),
    };
    let is_no_space = space.is_some_and(|space| space_named(space).is_none());
    let stray = name
        .chars()
        .find(|c| !c.is_ascii_alphanumeric() & !matches!(c, '-' | '_' | '.'));
    let faults = [
        is_no_space.then_some(NameFault::Space),
        name.is_empty().then_some(NameFault::Empty),
        stray.map(NameFault::Character),
        name.starts_with('.').then_some(NameFault::LeadingDot),
        name.ends_with(".git").then_some(NameFault::EndsInGit),
    ];
    faults.into_iter().flatten().next()
}

pub fn valid_repo_name(name: &str) -> bool {
    repo_name_fault(name).is_none()
}

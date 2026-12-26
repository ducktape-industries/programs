//! Borsh is the program contract; the view links these types as they are.
use ::program::{BlobId, HashKind};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use crate::read_contract::*;
pub use crate::review_contract::*;
pub use ::program::Principal;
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
    "Where code lives and is reviewed and merged: the network's git host. Use it whenever code is written, reviewed or shipped: push a branch, mark a version with a tag, open a change, review, merge, ask for a workflow by its event; a CI program runs the checks, reports each as a commit's status, and builds from it. A project people name in passing, when they speak of its code, its tests or what waits to go into it, is most often a repository here: look for the name with forge_repos before asking what it is. Everyone on the network reads every repository, so code that only some may see does not belong here. Git repositories on the network: refs, commits, trees and blobs to read, pushes, changes (pull requests) with reviews, squash merges, rebases, required checks and merge queues. Refs, paths and git names are bytes: write them as hex or {\"utf8\": text}; oids are full hex, never a short prefix. A field whose schema says Revision takes {\"ref\": bytes} or {\"oid\": hex}, so a branch there is {\"ref\": {\"utf8\": \"refs/heads/dev\"}}. Check the field's schema: into is bytes in Merge, SquashMerge and ChangeOpen, but a Revision in Compare and Compares. Clone and push with git over duck:// as well: git on a computer knows such a link only once that computer is set up, so whoever tells a person how to clone gives them those steps too, from this guide's \"A repository on a person's computer\"."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Create a repository you own, with sha1 or sha256 objects. You alone put code in it until you let someone in, and everyone on the network reads it, as they read every repository: what only some may see goes into a sealed folder of files instead. Its name is unique and every op names it: a plain name, or ~<account>/<name> in the space of an account the identity role holds, where that account alone creates (and, where a program fills the access role, whom it lists there on the space's key ~<account>).", example = crate::examples::create)]
    Create { repo: String, hash: HashKind },
    #[tool_op(ends = at_once, description = "Set every one of a repository's settings at once, whatever stood: its head branch and whether pushes may force or delete refs. SettingsEdit changes the ones it names and leaves the rest. Whoever its policy admits (its owner by default).", example = crate::examples::configure)]
    Configure { repo: String, settings: Settings },
    #[tool_op(ends = later, description = "What git itself sends when it pushes. To put a tag or a branch at a commit forge holds, or to move one, send Receive instead, which takes plain fields. A git receive-pack: request is its pkt-lines (`<old> <new> <ref>\\0report-status`, then 0000) and pack a blob of the pack. Objects land once the pack unpacks; each ref moves where the repository's policy admits you, its settings allow it, it fast-forwards unless force is allowed and it is not a protected branch of a repository that requires statuses, which only its merge line moves. Refused whole when it brings a new file larger than the network's limit (FileLimit), naming the file, or makes a ref under or over the name of another (refs/heads/a/b beside refs/heads/a), since git can clone no repository that has both. It runs whole: a network that limits a run's fuel has room for a few thousand objects or some tens of refs in one, and Receive goes on where a run ended. Returns git's report. Ends when the last check it started has, where CI runs some for it.", example = crate::examples::push)]
    Push {
        repo: String,
        request: Vec<u8>,
        pack: Option<BlobId>,
    } = 4,
    /// The client publishes immutable objects first. Consensus only checks both heads.
    #[tool_op(ends = later, description = "Move into (a full ref name, like refs/heads/main) to a result commit you built and published, with both heads checked against expected_into and expected_from, and mark change merged when one is named, deleting its source branch unless that branch is protected or another open change has it as its source or target. from is a revision, a ref or an oid; expected_into, expected_from and result are full oids. A result that does not hold expected_into is refused, since what landed there would be dropped. Whoever the repository's policy admits; a repository requiring review refuses without an open change and an Approve from a named reviewer other than its author that covers expected_from: of expected_from itself, or of a commit expected_from reached only by merging the target in cleanly. A change merged already from expected_from answers that merge. A repository that requires statuses refuses it: its changes merge through MergeAsk. Returns Merged. Ends when the last check it started has, where CI runs some for it.", returns = OpReply, example = crate::examples::merge)]
    Merge {
        repo: String,
        into: Vec<u8>,
        from: Revision,
        expected_into: String,
        expected_from: String,
        result: String,
        change: Option<u64>,
    },
    #[tool_op(ends = later, description = "Open a change (a pull request) from a branch or commit into a branch, with reviewers. Anyone may; the program in the role ci and whoever subscribes hear Opened. Returns the change's number. Ends when the last check of the change's head has, or says that none run.", returns = OpReply, example = crate::examples::open)]
    ChangeOpen {
        repo: String,
        from: Revision,
        into: Vec<u8>,
        title: String,
        body: String,
        reviewers: Vec<Principal>,
    },
    #[tool_op(ends = at_once, description = "Put a change's title, body or reviewers whole, whatever stands there by now; a field left null stays. To change what you read, send ChangeAmend, which loses nothing someone else did since. Its author, or whom the change's policy admits.", returns = OpReply, example = crate::examples::edit)]
    ChangeEdit {
        repo: String,
        n: u64,
        title: Option<String>,
        body: Option<String>,
        reviewers: Option<Vec<Principal>>,
    },
    #[tool_op(ends = at_once, description = "Close a change without merging; closing is final. One closed already stays as it is and tells nobody again; one merged is refused, naming who merged it. Its author, or whom the repository's policy admits.", returns = OpReply, example = crate::examples::close)]
    ChangeClose { repo: String, n: u64 },
    #[tool_op(ends = at_once, description = "Review a change at commit_oid: Approve, RequestChanges or Comment, a body, and line comments (path, side Old or New, line). Anyone may; every field is given. The Approve or RequestChanges that is your newest review there, sent again word for word, adds nothing and answers its id. Returns the review's id.", returns = OpReply, example = crate::examples::review)]
    ReviewSubmit {
        repo: String,
        n: u64,
        review: ReviewDraft,
    },
    #[tool_op(ends = at_once, description = "Store a whole pack's objects in one run without moving a ref: a part of a push sent in several, or a Merge result. A network that limits a run's fuel has room for a few thousand objects in one; Receive goes on where a run ended. forge keeps each object until a ref reaches it, however long that takes, or until you drop it with Unstage. Whoever the repository's policy admits.", example = crate::examples::stage)]
    Stage { repo: String, pack: BlobId },
    // forge builds the merge itself: one squash commit on `into`'s head, under `Merge`'s CAS.
    #[tool_op(ends = later, description = "forge builds one squash commit of from onto into's head and moves into to it, both heads checked, and marks change merged, deleting its source branch unless that branch is protected or another open change has it as its source or target. into is a full ref name, from a revision (a ref or an oid), and expected_into and expected_from full oids; message null takes the change's title. A change may stand on another one's branch, on any commit of it: once that one landed, this brings its own edits alone, also when the landed branch is long deleted, and what into deleted or reverted of the landed one since stays so. Whoever the repository's policy admits. A repository requiring review needs an open change whose source a named independent reviewer approved. A text conflict is refused naming each path. A change merged already from expected_from answers that merge when message is null, and is otherwise refused, naming who merged it. A repository that requires statuses refuses it: its changes merge through MergeAsk. Returns Merged. Ends when the last check it started has, where CI runs some for it.", returns = OpReply, example = crate::examples::squash)]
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
    #[tool_op(ends = later, description = "Rebuild change n as one commit on onto (a revision, a ref or an oid) and move the change's own branch there, while its head is still expected_head, a full oid. A conflict is refused naming the paths. Whoever both the change's and the repository's policies admit. Returns Rebased. Ends when the last check it started has, where CI runs some for it.", returns = OpReply, example = crate::examples::rebase)]
    Rebase {
        repo: String,
        n: u64,
        onto: Revision,
        expected_head: String,
    },
    // Change `n` takes `from` as its source; its number, reviews and channel stay.
    #[tool_op(ends = later, description = "Give change n another source (from): the branch it brings in, or a commit, which nothing pushed later moves. Where it goes in stays; to send it into another branch, send ChangeRetarget. It is brought up to date with where it goes in by Rebase, not by this. Its number, reviews and channel stay. Its author, or whom the change's policy admits. Ends when the last check it started has, where CI runs some for it.", returns = OpReply, example = crate::examples::repoint)]
    ChangeRepoint {
        repo: String,
        n: u64,
        from: Revision,
    },
    // A branch still at `expected`, that no protection covers and no open change names, goes.
    #[tool_op(ends = at_once, description = "Delete a branch (its full ref name, like refs/heads/old) still at expected (a full oid), that no protection covers and no open change names. This is how a branch goes when the repository's settings refuse a delete by push. One deleted already changes nothing. Whoever the repository's policy admits.", example = crate::examples::delete_branch)]
    DeleteBranch {
        repo: String,
        branch: Vec<u8>,
        expected: String,
    },
    #[tool_op(ends = at_once, description = "Protect a branch from deletion and rebases, and where the repository requires statuses from every push, so that only its merge line moves it; or stop. In any other repository whoever may push still moves it: to let nobody change a repository any more, Archive it. A repository's head is always protected. Whoever its policy admits.", example = crate::examples::protect)]
    Protect {
        repo: String,
        branch: Vec<u8>,
        protected: bool,
    },
    #[tool_op(ends = at_once, description = "From a program built before DropWatch: drop the watch it kept from before, which is told until then: subscribe at the subscriptions role to a repository's, a change's, a ref's or a commit's duck:// path, then send DropWatch. A non-empty deliver is refused.", example = crate::examples::watch)]
    Watch { deliver: Vec<u8> },
    /// The sender's status of a commit in one context (e.g. `ci/test`).
    #[tool_op(ends = at_once, description = "Report your status of a commit in one context (such as ci/test): Pending, Passed, Failed, Errored or Superseded (by the commit whose run took its place), with an optional url. Recorded as yours; anyone may report.", example = crate::examples::status)]
    Status {
        repo: String,
        commit: String,
        context: String,
        state: CheckState,
        url: Option<String>,
    } = 19,
    #[tool_op(ends = at_once, description = "One-time backfill of owners for forge's rows with no owner record, or left on their owner's built-in Open, linked as the access program enforces them now. It walks on by itself, one page a block from after; returns the key the next page starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::adopt)]
    AdoptOwners {
        kind: String,
        after: Option<Vec<u8>>,
        limit: u64,
    } = 23,
    // An archived repository leaves `Repos`, refuses every op but this one and still answers
    // every read and clone; `archived: false` restores it.
    #[tool_op(ends = at_once, description = "Make a repository read only, as for a project that is over: nobody changes it any more, it leaves Repos and refuses every op but this one, while every read and clone still answers. archived false restores it; one that stands so already changes nothing. Whoever its policy admits.", example = crate::examples::archive)]
    Archive { repo: String, archived: bool },
    #[tool_op(ends = later, description = "Say that event_type was dispatched at at, with payload as given, to the program in the role ci and to whoever subscribes to the repository: a branch ref resolves to its head, an oid must be a full commit id forge holds, anything else is refused. The program in the role ci starts the workflow files whose dispatch names event_type, once it is turned on for the repository. Whoever may push to the repository, by the very gate a Push answers to. Ends when the last check it started has, or says why none runs.", example = crate::examples::dispatch)]
    Dispatch {
        repo: String,
        event_type: String,
        payload: Vec<u8>,
        at: Revision,
    },
    #[tool_op(ends = at_once, description = "Refused: forge follows each program rename as the programs role lands it, so there is nothing to migrate.", example = crate::examples::migrate)]
    Migrate {
        height: u64,
        first: Option<::program::ProgramId>,
        last: Option<::program::ProgramId>,
    } = 27,
    #[tool_op(ends = at_once, description = "Retired merge-train wire tag. Always refuses without writing: MergeAsk puts a change in its target's merge line, and SquashMerge merges at once where the repository requires no status.", example = crate::examples::set_train)]
    SetTrain {
        repo: String,
        branch: Vec<u8>,
        train: Option<Train>,
    },
    #[tool_op(ends = at_once, description = "Require, for a change to merge in this repository, that one of its named reviewers other than its author approve it: an Approve of theirs covers the source head, with no RequestChanges after it. A newer Approve of another head takes nothing from it. The target may have moved since. It holds merges alone (Merge, SquashMerge, MergeAsk): whoever may push still moves a branch by a push, with nobody's approval, except its head and the protected ones once the repository requires a status too (RequireStatus). Or stop requiring it. Whoever the repository settings policy admits.", example = crate::examples::require_review)]
    RequireReview { repo: String, required: bool },
    #[tool_op(ends = at_once, description = "Require that the commit a merge line lands in this repository (MergeAsk) carry a Passed status in context reported by reporter (a status is its reporter's, so the requirement names whose; forge's own account stands for whatever program fills the role ci, and forge-ci names a context by the workflow file and its job, like tests.toml#unit), or stop requiring it with required false: changes then merge without it, and the checks themselves go on running until forge-ci's Withdraw turns them off, which the answer's still_runs then says. While one is required, SquashMerge and Merge refuse, and MergeAsk refuses a change whose own head carries it Failed. Refused for a status forge-ci would report while forge-ci is not turned on for the repository. Whoever the repository settings policy admits.", returns = OpReply, example = crate::examples::require_status)]
    RequireStatus {
        repo: String,
        context: String,
        reporter: Principal,
        required: bool,
    } = 31,
    #[tool_op(ends = later, description = "What a forge_* tool sends: its arguments as the tool takes them (a branch, a full ref or a commit id as text), run as the op they make (ChangeOpen; ReviewSubmit with the verdict Comment, pinned to the change's current head; ChangeClose), or for a commit built by forge and pushed as the sender, answered as the JSON text the tool shows (json) and the number of the change it acted on (number). Ends when the last check it started has, where CI runs some for it.", returns = crate::tool::ToolSaid, example = crate::examples::tool_op)]
    Tool(crate::tool::ToolOp) = 33,
    #[tool_op(ends = later, description = "Put change n in its target's merge line at its reviewed source head expected_from, a full oid. forge builds the squash of each of the line's first changes, as many as the repository's depth (SetMergeDepth; the front one alone where it was never set): the front one's on the target's head, each next one's on the squash in front of it. It tells the program in the role ci and whoever subscribes Staged of each; once every status the repository requires is Passed on the front one's, forge moves the target to it and marks the change merged, deleting its source branch unless that branch is protected or another open change has it as its source or target. A required status Failed, Errored or Superseded on the front one's, a moved source, a close or MergeLeave takes the change out (Left), and has the squashes behind it built again; a moved target has them all built again. Whoever the repository's policy admits; a repository requiring review needs an Approve from a named reviewer other than its author that covers expected_from: of expected_from itself, or of a commit expected_from reached only by merging the target in cleanly. Refused while a status the repository requires is Failed on expected_from itself, naming it: push a fix, or run that check again. One that is pending, missing, Errored or Superseded there holds nothing back, and one that turns Failed while the change waits takes it out before its squash is built. One that conflicts with into as it is leaves at once, unless it stands on what a change in front of it brings. Returns what became of the ask once the line's next squash was built: Change while change n is in its line, Merged when it landed at once, Left with the reason when it is out of the line already. Asked again at the same head, it keeps its place and tells nobody: Change while it waits, Merged once it landed. Ends when change n merged or left its line, and says why it left.", returns = OpReply, example = crate::examples::merge_ask)]
    MergeAsk {
        repo: String,
        n: u64,
        expected_from: String,
    } = 35,
    #[tool_op(ends = at_once, description = "Take change n out of its target's merge line. One that is in none changes nothing; one merged is refused, naming who merged it. Its author, or whom the repository's policy admits. Returns Change.", returns = OpReply, example = crate::examples::merge_leave)]
    MergeLeave { repo: String, n: u64 },
    #[tool_op(ends = at_once, description = "forge's own step of a merge line: build the squash of the first change within the repository's depth that has none on the commit in front of it (into's head for the front one) and tell the program in the role ci and whoever subscribes Staged, land the front change or take it out saying why, and book itself for the next block while more is left to do, so each step is a run of its own. Only forge sends it.", example = crate::examples::merge_stage)]
    MergeStage { repo: String, into: Vec<u8> },
    #[tool_op(ends = at_once, description = "Register forge's changes with conversations, each change's conversation at kind change and id <repo>:<n>, as forge's init does on a new network. Anyone may; sending it again changes nothing.", example = crate::examples::discuss)]
    Discuss = 46,
    #[tool_op(ends = at_once, description = "Stop telling program forge's events once the programs role says it no longer runs: its watcher row goes. Refused while it runs. Anyone may.", example = crate::examples::unwatch)]
    Unwatch { program: ::program::ProgramId },
    #[tool_op(ends = at_once, description = "Send every open change of repo that goes into the branch from (a full ref name, like refs/heads/dev) into the branch into instead, which must exist: one op for them all, whoever opened them; ChangeRetarget moves one by its number. It moves limit changes a block, sending itself the next page; after changes nothing, since a change it moved is no longer listed under from. Refused while from's merge line holds a change. Numbers, reviews and conversations stay. Whoever the repository's policy admits. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::retarget)]
    Retarget {
        repo: String,
        from: Vec<u8>,
        into: Vec<u8>,
        after: Option<Vec<u8>>,
        limit: u64,
    },
    #[tool_op(ends = at_once, description = "Delete every ref of repo whose name starts with prefix (refs/heads/ for branches, refs/tags/ for tags) and whose work landed: the repository's head reaches the commit it names (a tag peeled to its commit), walking at most log_walk commits, or a merged change from that branch recorded that exact commit as its source head. The head, a protected branch and a branch an open change has as its source or target stay. A page reads at most push_walk objects deciding landings: a ref the rest of a page's reads cannot decide starts the next page, and one a whole page's reads cannot decide stays. limit refs a block from after (the cursor this op answers), sending itself the next page. Whoever the repository's policy admits. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::prune)]
    Prune {
        repo: String,
        prefix: Vec<u8>,
        after: Option<Vec<u8>>,
        limit: u64,
    },
    #[tool_op(ends = at_once, description = "A step of a collection of the objects no forge root reaches, which a node forge is placed on works out off chain; only a node the validators' vote placed forge on sends one (halo's placement of forge on the signer's node was made by the vote). Open starts a collection once a ref was deleted since the last one closed. Let lets go of forge's hold on each object of oids forge holds and drops the stages of each object of unstaged, which a ref reaches, at most push_walk of them a page. Close clears the objects named while the collection was open, push_walk a step, and closes it once none is left. Let and Close name the collection by base, the height it opened at, and are refused when an object was named after read, the height the node read the names at. Returns the collection's state.", returns = Unreached, example = crate::examples::unreached)]
    Unreached { step: UnreachedStep },
    #[tool_op(ends = at_once, description = "Tell the program seated at the notifications role, for every open change with reviewers, the accounts it still asks to review it, where they differ from what that program holds: what forge's events tell from then on, for the changes opened before. limit changes a block from after (the cursor this op answers), sending itself the next page. Anyone may; sending it again tells nothing new. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::tell_reviews)]
    TellReviews { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(ends = at_once, description = "Index the repositories made before forge kept what its listings read of each (its owner by the ownership role's record, its branches, tags and open changes, and how many are not archived), limit of them after the last this walk reached, and have the ownership role tell forge of each repository handed over from then on. RepoCount and OwnedRepos are refused until the walk is done; a new network's is done from forge's init. Where that role begins telling forge only now, the walk starts over from the first repository and reads each one's owner again, whatever an earlier walk reached, so a hand-over forge was not told of is caught: a network that binds that role later sends this again until it is done. Anyone may; sent after the end, it changes nothing. Returns whether the walk is done.", returns = bool, example = crate::examples::index_repos)]
    IndexRepos { limit: u64 },
    #[tool_op(ends = at_once, description = "What the ownership role tells forge when an item of forge's is handed over: forge reads the repository's owner again from ownership's record and lists the repository under them. An event about any other item changes nothing. Anyone may, since only the record says whose it is.", example = crate::examples::transferred)]
    Transferred { event: ownership_contract::KeyEvent },
    #[tool_op(ends = at_once, description = "Set the most bytes a new file in git holds on this network, in every repository, or lift the limit with null; a founding sets none. From then on whatever would store a larger file (a push, a stage, a squash, a rebase) is refused whole, naming the file's path, its size and the limit. A file forge stores already stays: it reads, it clones and a push may bring it again. The validators' vote or an account holding forge's name (programs Owner). FileLimit answers it.", example = crate::examples::set_file_limit)]
    SetFileLimit { bytes: Option<u64> },
    #[tool_op(ends = at_once, description = "Give up what you staged in repo: drop your own stage of each object no ref has reached yet, at most push_walk of them. forge lets go of an object at its next collection once no ref reaches it and nobody else staged it. It drops every upload of yours to repo still under way. Returns whether more of yours are left there: send it again while it answers true.", returns = bool, example = crate::examples::unstage)]
    Unstage { repo: String },
    #[tool_op(ends = at_once, description = "What a program in the role ci sends once, as it arrives. forge tells it each staged squash whose merge line waits for its word and has none, and lets go of what forge kept while it ran checks itself: every status forge reported that still says pending becomes superseded, so whoever waits on one is told, and each run's rows go, and with them its hold on the files it kept. limit rows a block from after (the cursor this op answers), sending itself the next page. Anyone may; once nothing is left it changes nothing. Returns where the next page starts, or null when that was the last.", returns = Option<Vec<u8>>, example = crate::examples::let_checks_go)]
    LetChecksGo { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(
        ends = at_once,
        description = "The next page of what forge's rows from earlier builds need. An upgrade starts it and forge books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn,
    #[tool_op(ends = later, description = "Take what one run holds of a git push, of any size: the entries of a held pack from the byte pack.from on (0 the first time), then refs in order. A pack's entries come each after every object it names and after the base of its delta, which it names by its id, never by its place in the pack; git's own order puts commits first, and git over duck:// makes this one. shallow names the commits pushed without their parents. Each ref moves from old to new (a full oid; null for no ref) where Push would move it, and one that may not says why in refused, moving nothing (stale info: it is not at old). A new ref under or over the name of another (refs/heads/a/b beside refs/heads/a) is refused, since git can clone no repository that has both. A tag is a ref too: refs/tags/v1.0 from null to a commit forge holds, with pack null. Returns Received: next is the byte to send the same op from again, or null once the whole pack is in; no ref moves before that. refs answers the first of those asked, as many as the run came to: send the rest again, without the pack. With no refs it stores a part of a push sent in several, or a Merge result. forge keeps what it stored until a ref reaches it, however long that takes, or until you drop it with Unstage. Refused whole when it brings a new file larger than the network's limit (FileLimit), naming the file. Whoever the repository's policy admits. Ends when the last check it started has, where CI runs some for it.", returns = Received, example = crate::examples::receive)]
    Receive {
        repo: String,
        pack: Option<PackFrom>,
        shallow: Vec<String>,
        refs: Vec<RefMove>,
    },
    #[tool_op(ends = at_once, description = "Set how many changes of each merge line of repo are tested at once: its depth, 1 or more. At 1, as in a repository that never set it, only the front change is tested. At 3 the first three are, each on the squash of the one in front of it: the second as if the first had landed, the third as if both had. So each still lands on exactly what was tested and in the order asked, and one that leaves has those behind it tested again without it. From the next step of each line on: a lower depth throws no test away. Whoever the repository settings policy admits. MergeTested answers it.", example = crate::examples::set_merge_depth)]
    SetMergeDepth { repo: String, depth: u64 },
    #[tool_op(ends = at_once, description = "Why a MergeStage forge booked for the merge line of repo into into was refused whole: the change that step was working on takes the refusal. The front one leaves the line with it; one behind it waits without a squash. Only the scheduler sends it.", example = crate::examples::merge_stage_refused)]
    MergeStageRefused {
        repo: String,
        into: Vec<u8>,
        refused: scheduler_contract::RunRefused,
    },
    #[tool_op(ends = at_once, description = "Change what you changed of a change and leave the rest as it stands by now. title sets it. body names in over the whole body you wrote yours from, and what you changed of it goes into the body that stands by now: nothing someone else wrote since is lost, and where you both changed the same words both are there, theirs first. remove takes reviewers off, then add asks more; whoever else is asked stays. What already stands is left as it is, and an op that changes nothing by then writes and tells nothing; one that asks for no change at all is refused. Its author, or whom the change's policy admits.", returns = OpReply, example = crate::examples::amend)]
    ChangeAmend {
        repo: String,
        n: u64,
        title: Option<String>,
        body: Option<Rewrite>,
        add: Vec<Principal>,
        remove: Vec<Principal>,
    },
    #[tool_op(ends = at_once, description = "Change a repository's settings: its head branch, whether pushes may force, whether they may delete refs. A field left null stays, so two people who change different ones both keep theirs. head names a ref the repository has, or any while it has none. Whoever the repository settings policy admits.", example = crate::examples::settings_edit)]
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
    DropWatch,
    #[tool_op(ends = at_once, description = "Send change n into another branch, into (a full ref name, like refs/heads/main), which must exist: where it goes in moves, and what it brings, its number, reviews and conversation stay. Retarget moves every open change of one branch at once; ChangeRepoint gives a change another source. Refused while it waits in its merge line (MergeLeave takes it out). Its author, or whom the change's policy admits. Returns Change.", returns = OpReply, example = crate::examples::change_retarget)]
    ChangeRetarget { repo: String, n: u64, into: Vec<u8> },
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
            | Op::SetTrain { repo, .. }
            | Op::Archive { repo, .. }
            | Op::Dispatch { repo, .. }
            | Op::MergeAsk { repo, .. }
            | Op::MergeLeave { repo, .. }
            | Op::MergeStage { repo, .. }
            | Op::MergeStageRefused { repo, .. }
            | Op::Retarget { repo, .. }
            | Op::Prune { repo, .. } => Some(repo),
            Op::Tool(tool) => Some(tool.repo()),
            Op::Watch { .. }
            | Op::DropWatch
            | Op::AdoptOwners { .. }
            | Op::Discuss
            | Op::Unwatch { .. }
            | Op::Migrate { .. }
            | Op::Unreached { .. }
            | Op::SetFileLimit { .. }
            | Op::TellReviews { .. }
            | Op::IndexRepos { .. }
            | Op::Transferred { .. }
            | Op::Unstage { .. }
            | Op::LetChecksGo { .. }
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

pub const OWNED: [&str; 4] = [
    <crate::Review as store::Kind>::KIND,
    <crate::tables::Authorship as store::Kind>::KIND,
    <crate::tables::Custody as store::Kind>::KIND,
    <crate::tables::SettingsCustody as store::Kind>::KIND,
];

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
    let [first, rest @ ..] = tail else {
        return None;
    };
    if valid_repo_name(first) {
        return Some((first.clone(), rest));
    }
    let [name, rest @ ..] = rest else {
        return None;
    };
    let spaced = format!("{first}/{name}");
    valid_repo_name(&spaced).then_some((spaced, rest))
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
    #[tool_query(description = "One repository's record and the founded bounds (page size, walk and byte limits).", example = crate::examples::one_repo)]
    Repo { repo: String },
    #[ask(Reply::Refs { height: u64, page: PageResponse<RefInfo> })]
    #[tool_query(description = "A repository's refs in byte-name order, each name as bytes with its target oid.", example = crate::examples::refs)]
    Refs { repo: String, page: PageRequest },
    #[ask(bytes)]
    #[tool_query(description = "Git's own wire: the ref advertisement of a service, as git's raw bytes, not a Reply. For a git client; read refs with Refs or RefNames.", example = crate::examples::advertise)]
    Advertise { repo: String, service: Service },
    #[ask(bytes)]
    #[tool_query(description = "Git's own wire: an upload-pack (protocol v2) request answered with git's raw bytes, not a Reply. For a git client; read history with Log and objects with Tree and Blob.", example = crate::examples::upload)]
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
    #[tool_query(description = "The entries of a directory at a commit or tree oid; path [] is the root.", example = crate::examples::tree)]
    Tree {
        repo: String,
        at: String,
        path: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::Blob { height: u64, blob: BlobView })]
    #[tool_query(description = "A file's bytes by blob oid, whole or a byte range, with its size and whether it is text.", example = crate::examples::blob)]
    Blob {
        repo: String,
        oid: String,
        range: Option<ByteRange>,
    },
    /// None base means the empty tree, for a root commit's diff.
    #[ask(Reply::Diff { height: u64, base: Option<String>, head: String, total_files: u64, page: PageResponse<FileDiff> })]
    #[tool_query(description = "What changed from base (null: the empty tree) to head, per file with hunks, or one file when path is given. A page holds limit files (with a path, limit lines of that file) at most Bounds.blob_bytes of line bytes and no more than one question reads; a file cut short goes on in the next page, its header repeated.", example = crate::examples::diff)]
    Diff {
        repo: String,
        base: Option<String>,
        head: String,
        path: Option<Vec<u8>>,
        page: PageRequest,
    },
    #[ask(Reply::Compare { height: u64, comparison: Comparison })]
    #[tool_query(description = "Two revisions' resolved heads, merge base, ahead and behind, and whether from merges into into cleanly.", example = crate::examples::compare)]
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
    #[tool_query(description = "One change: its record and body, its source and target heads (fixed after closing or merging), and a page of its reviews.", example = crate::examples::change)]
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
    #[tool_query(description = "What Diff answers less the hunks, each changed file once and limit files a page, or as many as one question reads: each file's path as text, status, kinds, sizes and line counts.", example = crate::examples::diff_stat)]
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
    #[tool_query(description = "Many branches against one head in one read: each one's ahead, behind, base and mergeability as Compare answers it, or why it could not be counted. The answer may come to the first of from alone, one at least, where the rest are past what one question reads: ask for those again.", example = crate::examples::compares)]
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
    #[tool_query(description = "Whether the repository requires independent approval of the source before merging.", example = crate::examples::review_required)]
    ReviewRequired { repo: String },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Plain-text title and state labels for [repo, change number] or [repo, change, change number] link paths, sorted and deduplicated, a page at a time. Missing or unsupported targets have a null label. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Entries { height: u64, entries: Vec<ObjectEntry> })]
    #[tool_query(description = "For a fetch: how Forge stores each named object, loose (read it as the blob whose id is its oid) or packed (its kind, size, delta base and a slice of its pack entry's bytes). Packed bytes stop at the founded diff bytes, and the answer where one question's reads do, at one object at least: ask for the rest again; first_entry_from resumes the first object's entry at that byte.", example = crate::examples::entries)]
    Entries {
        repo: String,
        oids: Vec<String>,
        first_entry_from: u64,
    },
    #[ask(Reply::Collection { height: u64, collection: Option<Collection>, page: Option<ListPage> })]
    #[tool_query(description = "Retired with the collection forge ran in its own blocks: collection and page are always null, and list, from and limit are not read. Unreached answers the collection a node forge is placed on runs.", example = crate::examples::collection)]
    Collection {
        list: Option<BlobId>,
        from: u64,
        limit: u64,
    },
    #[ask(Reply::Lines { height: u64, page: PageResponse<(LineRead, Option<FileLines>)> })]
    #[tool_query(description = "Lines of files at commits, a batch of reads sorted and deduplicated, a page at a time. Each read names a repository, a commit or tree at, a file path and lines first..=last counted from 1, and answers the file's blob oid, whether it is text, its line count and those lines cut at its end, or null where the repository, commit or file is not there or the range does not count from 1 in order. A file over the founded blob_bytes answers Oversize and a binary one Binary, both with no lines. A page holds limit reads and at most blob_bytes of line bytes; resume the same reads with next.", example = crate::examples::lines)]
    Lines {
        reads: Vec<LineRead>,
        page: PageRequest,
    },
    #[ask(Reply::StatusRequired { height: u64, page: PageResponse<(String, Principal)> })]
    #[tool_query(description = "The statuses this repository's merge lines require on the commit they land: each context and whose status it must be, a page at a time.", example = crate::examples::status_required)]
    StatusRequired { repo: String, page: PageRequest },
    #[ask(Reply::RepoCards { height: u64, page: PageResponse<RepoCard> })]
    #[tool_query(description = "Every repository but the archived ones, by latest activity, as a listing shows it: its record, how many branches and tags it has, its open changes from a branch, and the commit its head branch points at (oid, summary, author, the statuses the repository requires counted on it, a required one not reported yet as pending, and the first paragraph of the README there, each one line of at most 350 characters), or no commit for an unborn head or one this node cannot read. Limits run 1 to the founded page size.", example = crate::examples::repo_cards)]
    RepoCards { page: PageRequest },
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[tool_query(description = "A preview of the link to path (its decoded components): a code link's lines from its first, at most lines of them and none past its last; a change's title and state; null where the link names nothing forge holds.", example = crate::examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::Tool { height: u64, json: String })]
    #[tool_query(description = "What a forge_* tool answers: its arguments as the tool takes them (a branch, a tag, a full ref or a commit id as text, the head branch where it is omitted; paths as text), and its answer as the JSON text the tool shows.", example = crate::examples::tool)]
    Tool(crate::tool::ToolQuery),
    #[ask(Reply::Review { height: u64, review: Review })]
    #[tool_query(description = "One review of a change, by its id.", example = crate::examples::review_query)]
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
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: a change's access, anyone reading and posting; null where kind and id name no change.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 48,
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: a change's title, <repo> #<n>: <title>, and its link path, [<repo>, change, <n>]; null where kind and id name no change.", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Conversation(Option<conversations_contract::Resource>))]
    #[tool_query(description = "Where change n's conversation is: its resource in conversations, kind change and id <repo>:<n>; null where there is no such change.", example = crate::examples::conversation)]
    Conversation { repo: String, n: u64 },
    #[ask(Reply::Reaches { height: u64, children: Vec<Vec<Vec<u8>>> })]
    #[tool_query(description = "The objects each of oids names, in order: a commit's tree and parents and, where Rebase made it, the head it was rebased from, a tree's entries, a tag's object, and a packed object's delta base; none for a blob or an object forge does not hold. At most push_walk oids, and the answer may come to the first of them alone, one at least, where the rest are past what one question reads: ask for those again. An object forge holds that this node cannot read, or that does not parse, is refused naming it.", example = crate::examples::reaches)]
    Reaches { oids: Vec<Vec<u8>> } = 52,
    #[ask(Reply::Unreached { height: u64, unreached: Unreached, newest_named: Option<u64> })]
    #[tool_query(description = "The collection of the objects no forge root reaches: refs deleted so far (gone), how many of those the last closed collection covered (done), the open one's start and its gone count, the objects let go of and their bytes, and the newest height an object was named at while one was open.", example = crate::examples::unreached_state)]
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
    #[ask(Reply::Link(Option<conversations_contract::Linked>))]
    #[tool_query(description = "For conversations: the change a change link's tail, [repo, number] or [repo, change, number], names.", example = crate::examples::link)]
    Link { tail: Vec<String> },
    #[ask(Reply::MergeLeft { height: u64, left: Option<MergeLeft> })]
    #[tool_query(description = "Why change n last left a merge line without landing, the target it was asked into and the height it left at, kept until it is asked again or its source moves; null otherwise.", example = crate::examples::merge_left)]
    MergeLeft { repo: String, n: u64 },
    #[ask(Reply::RepoCount { height: u64, repos: u64 })]
    #[tool_query(description = "How many repositories are not archived: how many Repos and RepoCards list over all their pages. Refused where the repositories made before forge counted them are not all indexed yet (IndexRepos).", example = crate::examples::repo_count)]
    RepoCount,
    #[ask(Reply::OwnedRepos { height: u64, page: PageResponse<RepoCard> })]
    #[tool_query(description = "One owner's repositories but the archived ones, by latest activity, each as RepoCards shows it. The owner is whom the ownership role records now: an account, a program (read as the account it acts as), a group or the validators' vote; a repository handed over is listed under its new owner, though its record's owner stays the account that created it. Refused where the repositories made before forge kept this list are not all indexed yet (IndexRepos). Limits run 1 to the founded page size.", example = crate::examples::owned_repos)]
    OwnedRepos {
        owner: ownership_contract::Party,
        page: PageRequest,
    },
    #[ask(Reply::FileLimit { height: u64, bytes: Option<u64> })]
    #[tool_query(description = "The most bytes a new file in git holds on this network, which SetFileLimit sets; null while none is set.", example = crate::examples::file_limit)]
    FileLimit,
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a review asked for: who asks, the change and its link); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    },
    #[ask(Reply::Admits { height: u64, admitted: bool })]
    #[tool_query(description = "Whether repo admits account to push, or to change its settings, as forge itself decides it for an op the account sends. A program that acts on a repository for an account asks here first.", example = crate::examples::admits)]
    Admits {
        repo: String,
        account: u64,
        right: Right,
    },
    #[ask(Reply::Folder { height: u64, page: PageResponse<Open<FolderFile>> })]
    #[tool_query(description = "A page of the files directly in the folder path of repo at the commit at, in name order, each with its text; with into, a commit too, the files merging at into it would leave there, merged three ways from their merge base, one that does not merge saying so. Folders and symbolic links in it are left out, and a folder that is not there has no files.", example = crate::examples::folder)]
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
    #[tool_query(description = "What a target branch's merge line is testing: how many of its changes are tested at once (depth, which SetMergeDepth sets), and for each of them, front first, a page at a time, its squash and the commit it stands on (Staged), or why it has none on that commit (Refused): one behind the front waits so until those in front of it land, when it leaves, or one of them leaves, when it is built again.", example = crate::examples::merge_tested)]
    MergeTested {
        repo: String,
        into: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::MergeStanding(Open<MergeStanding>))]
    #[tool_query(description = "How change n of repo merges where it stands. way names the op that merges it now with the heads it expects: Merge (the target fast-forwards, its result the source's commit), SquashMerge, or MergeAsk where the repository requires statuses; or it is Waiting in its merge line, or Blocked, with why. Beside it, whether the repository merges only what a named reviewer approved, and why the change, still open, last left its merge line. It judges the change, not you: whether you may merge is Admits', and whether a squash conflicts is found by the op that builds it.", example = crate::examples::merge_standing)]
    MergeStanding { repo: String, n: u64 },
    #[ask(Reply::Access { height: u64, push: Guarded, settings: Guarded })]
    #[tool_query(description = "Who owns repo and whom it lets in: the key of the ownership program that a push answers to and the one a change of its settings does, each with its owner and the policy it is linked to, null where nothing guards it and anyone may. A repository from before settings had a key of their own answers the push key twice: whoever is let in there may change its settings too, and it is handed over once. Its owner lets someone in there, or stops letting them, with ownership's AmendItem of that key, program being this one, and hands it over with Transfer: the repository goes whole only with every key it has. Whether one account may is Admits'.", example = crate::examples::access)]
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
            | Query::OwnedRepos { page, .. } => Some(page),
            Query::LinkPreviews(ask) => Some(&ask.page),
            Query::LinkStandings(ask) => Some(&ask.page),
            Query::LinkEnds(ask) => Some(&ask.page),
            Query::RefsAfter { .. }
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
            | Query::Collection { .. }
            | Query::Reaches { .. }
            | Query::Unreached
            | Query::MergeLeft { .. }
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
            | Query::OwnedRepos { page, .. } => Some(page),
            Query::LinkPreviews(ask) => Some(&mut ask.page),
            Query::LinkStandings(ask) => Some(&mut ask.page),
            Query::LinkEnds(ask) => Some(&mut ask.page),
            Query::RefsAfter { .. }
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
            | Query::Collection { .. }
            | Query::Reaches { .. }
            | Query::Unreached
            | Query::MergeLeft { .. }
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
    Collection {
        height: u64,
        collection: Option<Collection>,
        page: Option<ListPage>,
    },
    Lines {
        height: u64,
        page: PageResponse<(LineRead, Option<FileLines>)>,
    },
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
    Discussable(Option<conversations_contract::Access>) = 45,
    Label(Option<conversations_contract::Label>),
    Conversation(Option<conversations_contract::Resource>),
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
    Link(Option<conversations_contract::Linked>),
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
    Words(Option<Box<notifications_contract::Words>>),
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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ListPage {
    pub listed: u64,
    pub unkept: u64,
    pub unkept_bytes: u64,
    pub next: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum UnreachedStep {
    Open,
    Let {
        base: u64,
        read: u64,
        oids: Vec<Vec<u8>>,
        unstaged: Vec<Vec<u8>>,
    },
    Close {
        base: u64,
        read: u64,
    },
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Collection {
    pub generation: u64,
    pub phase: CollectPhase,
    pub kept: u64,
    pub released: u64,
    pub released_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CollectPhase {
    Roots {
        table: RootTable,
        after: Option<Vec<u8>>,
    },
    Walking,
    WalkingStaged,
    Marked,
    Clearing,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum RootTable {
    Refs,
    Changes,
    Reviews,
    Statuses,
    Staged,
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[repr(u8)]
#[borsh(use_discriminant = true)]
pub enum Watched {
    Moved {
        repo: String,
        reference: Vec<u8>,
        old: Option<String>,
        new: Option<String>,
        by: Option<Principal>,
    },
    Opened {
        repo: String,
        n: u64,
        from: Revision,
        into: Vec<u8>,
        head: String,
        by: Principal,
    },
    Closed {
        repo: String,
        n: u64,
        by: Principal,
    } = 3,
    Merged {
        repo: String,
        n: u64,
        oid: String,
        by: Principal,
    },
    Reviewed {
        repo: String,
        n: u64,
        id: u64,
        verdict: Verdict,
        by: Principal,
    },
    Dispatched {
        repo: String,
        event_type: String,
        payload: Vec<u8>,
        commit: String,
        by: Principal,
    } = 7,
    Status {
        repo: String,
        commit: String,
        status: CommitStatus,
    },
    Edited {
        repo: String,
        n: u64,
        asked: Vec<Principal>,
        by: Option<Principal>,
    },
    Head {
        repo: String,
        n: u64,
        head: String,
        by: Option<Principal>,
    },
    /// The squash of change n, front of into's merge line, built on into's head as commit.
    Staged {
        repo: String,
        n: u64,
        into: Vec<u8>,
        commit: String,
    },
    /// Change n left into's merge line without landing, and why.
    Left {
        repo: String,
        n: u64,
        into: Vec<u8>,
        reason: String,
    },
}

// A commit's status in one context, as its reporter sees it; Errored means the checker or what
// it runs on broke, Superseded that a newer run took its place before it ended.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CheckState {
    Pending,
    Passed,
    Failed,
    Errored,
    /// A newer run took its place: `by` is the commit that run checks, none when nothing did.
    Superseded {
        by: Option<String>,
    },
}

impl CheckState {
    pub fn word(&self) -> &'static str {
        match self {
            CheckState::Pending => "pending",
            CheckState::Passed => "passed",
            CheckState::Failed => "failed",
            CheckState::Errored => "errored",
            CheckState::Superseded { .. } => "superseded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CommitStatus {
    pub reporter: Principal,
    pub context: String,
    pub state: CheckState,
    pub url: Option<String>,
    pub height: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Train {
    pub length: u64,
    pub tip: Vec<String>,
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

pub const PACK_KIND: &str = "pack";

pub const REPO_NAME_RULE: &str = "A repository name is letters, digits, dots, underscores or hyphens, not starting with a dot or ending in .git, alone or after the space ~<account>/ of an account the identity role holds.";

pub fn valid_repo_name(name: &str) -> bool {
    match name.split_once('/') {
        None => plain_repo_name(name),
        Some((space, name)) => {
            let in_a_space = space_named(space).is_some();
            in_a_space && plain_repo_name(name)
        }
    }
}

fn plain_repo_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !name.starts_with('.')
        && !name.ends_with(".git")
}

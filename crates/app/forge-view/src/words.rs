//! Every sentence, status word and problem text both designs say, once:
//! the desktop's screens (`ui`) and the phone's (`ui::phone`, the Expo
//! app's forge, whose screens say the same words) read them from here, so
//! the two never word one thing two ways. A word only one design says
//! stays in that design's file; a one-word label (a tab, a field, a verb on
//! a button) stays where it is drawn. A form's problem (a bad repository
//! name, a change with no title) is the model's: it lives in `actions.rs`,
//! where the form is checked, and both designs show it as it is.
use forge_contract::{
    ChangeState, ChangeSummary, CheckState, CommitStatus, Comparison, Content, DiffHunk, FileDiff,
    FileStatus, LineKind, MergeLeft, Mergeability, NameFault, Verdict,
};
use view::design::placeholder::{PAGE, ROWS};
use view::design::{self, Lead};

use crate::line::Turn;
use crate::select::{path_of, revision_name};
use crate::state::{Filter, ReviewRefusal};
use crate::ui::to_come::Reading;

pub(crate) fn path_text(path: &[u8]) -> String {
    String::from_utf8_lossy(path).into_owned()
}

pub(crate) fn ref_label(name: &[u8]) -> String {
    let text = path_text(name);
    text.strip_prefix("refs/heads/")
        .or_else(|| text.strip_prefix("refs/tags/"))
        .unwrap_or(&text)
        .to_owned()
}

pub(crate) fn branch_stands(from: &str, into: &str, state: ChangeState) -> String {
    match state {
        ChangeState::Open => format!("{from} goes into {into}"),
        ChangeState::Merged => format!("{from} went into {into}"),
        ChangeState::Closed => format!("{from} closed beside {into}"),
    }
}

pub(crate) fn block(height: u64) -> String {
    format!("block {}", design::grouped(height))
}

pub(crate) fn bytes(size: u64) -> String {
    format!("{size} bytes")
}

pub(crate) fn push_to(address: &str) -> String {
    format!("git push {address} main")
}

pub(crate) const PUSH_TO_BROWSE: &str = "Push code to this ref to browse it here:";

pub(crate) fn endpoints(from: &[u8], into: &[u8]) -> String {
    format!("{} → {}", ref_label(from), ref_label(into))
}

pub(crate) fn wanted(summary: &ChangeSummary, author: &str) -> String {
    let ends = endpoints(&revision_name(&summary.from), &summary.into);
    match author {
        "" => ends,
        author => format!("{ends} · {author}"),
    }
}

/// Who asks for a change, in the line that says which branch goes into which.
pub(crate) fn wants(author: &str, state: ChangeState) -> String {
    match state {
        ChangeState::Open => format!("{author} wants"),
        ChangeState::Merged | ChangeState::Closed => format!("{author} wanted"),
    }
}

pub(crate) fn hash_kind(hash: abi::HashKind) -> &'static str {
    match hash {
        abi::HashKind::Sha1 => "sha1",
        abi::HashKind::Sha256 => "sha256",
    }
}

pub(crate) const ACTIONS: &str = "Actions";

pub(crate) const ARCHIVED: &str = "Archived";

pub(crate) const READING_REPOSITORIES: Reading = Reading::of("Reading the repositories", |page| {
    page.rows(Lead::Icon, PAGE)
});
pub(crate) const READING_REPOSITORY: Reading =
    Reading::of("Reading this repository", |page| page.facts(6));
pub(crate) const ALL_REPOSITORIES: &str = "All repositories";
pub(crate) const NAMED_ELSEWHERE: &str =
    "This network’s Forge has none by that name. Check the link, or find it in the list.";

pub(crate) fn no_repository(name: &str) -> String {
    format!("No repository named {name}")
}

pub(crate) const READING_TREE: Reading =
    Reading::of("Reading the tree", |page| page.names(Lead::Icon, PAGE));
pub(crate) const READING_README: Reading =
    Reading::of("Reading the README", |page| page.said(PAGE));
pub(crate) const READING_FILE: Reading = Reading::of("Reading the file", |page| page.said(PAGE));
pub(crate) const READING_HISTORY: Reading =
    Reading::of("Reading the history", |page| page.rows(Lead::Face, PAGE));
pub(crate) const READING_REFS: Reading =
    Reading::of("Reading refs", |page| page.names(Lead::Icon, PAGE));
pub(crate) const READING_CHANGES: Reading =
    Reading::of("Reading the changes", |page| page.rows(Lead::Icon, PAGE));
pub(crate) const READING_CHANGE: Reading = Reading::of("Reading this change", |page| {
    page.head(Lead::Nothing).facts(ROWS).said(4)
});
pub(crate) const READING_CONVERSATION: Reading = Reading::of("Reading the conversation", |page| {
    page.rows(Lead::Face, ROWS)
});
pub(crate) const READING_REPLIES: Reading =
    Reading::of("Reading the replies", |page| page.rows(Lead::Face, ROWS));
pub(crate) const READING_A_CARDS_CHANGE: Reading =
    Reading::of("Reading this change", |card| card.inset().said(ROWS));
pub(crate) const READING_A_CARDS_CONVERSATION: Reading =
    Reading::of("Reading the conversation", |card| {
        card.inset().rows(Lead::Face, ROWS)
    });
pub(crate) const READING_DIFF: Reading = Reading::of("Reading the diff", |page| page.said(PAGE));
pub(crate) const READING_THE_REST: &str = "Reading the rest of the diff";
pub(crate) const READING_PEOPLE: Reading =
    Reading::of("Reading the people", |page| page.names(Lead::Face, ROWS));
pub(crate) const COMPARING_ENDPOINTS: Reading =
    Reading::of("Comparing the endpoints", |page| page.said(PAGE));
pub(crate) const COMPARING: &str = "comparing";
pub(crate) const NOT_COMPARED: &str = "not compared";
pub(crate) const NOTHING_TO_COMPARE: &str = "Without it there is nothing to compare.";

pub(crate) fn branch_is_gone(name: &str) -> String {
    format!("Branch {name} is gone")
}

pub(crate) const SUBMITTING: &str = "Submitting";
pub(crate) const REPLYING: &str = "Replying";
pub(crate) const REVIEWING: &str = "Submitting this review";
pub(crate) const UNANSWERED: &str =
    "Not answered yet: check whether it landed before you send it again";

pub(crate) const NO_REPOSITORIES_YET: &str = "No repositories yet";
pub(crate) const CREATE_ONE: &str = "Create one with New repository, then push to it.";
pub(crate) const NOTHING_MATCHES: &str = "Nothing matches";
pub(crate) const MESSAGE: &str = "Commit message";

pub(crate) const HEAD_IS_A_BRANCH: &str = "The default head is always a branch.";

pub(crate) fn none_listed(are_tags: bool, is_searched: bool) -> String {
    let what = match are_tags {
        true => "tags",
        false => "branches",
    };
    match is_searched {
        true => format!("No {what} match"),
        false => format!("No {what}"),
    }
}

pub(crate) const NO_REPOSITORY_MATCHES: &str = "No repository here has this in its name.";
pub(crate) const FILTER_BY_NAME: &str = "Filter by name";
pub(crate) const NEW_REPOSITORY: &str = "New repository";

pub(crate) fn repo_facts(owner: &str, refs: u64, active: u64) -> String {
    format!(
        "owner {owner} · {} · active block {active}",
        design::plural(refs, "ref", "refs")
    )
}

pub(crate) fn card_facts(head: &str, branches: u64, open: u64, owner: &str) -> String {
    format!(
        "{head} · {} · {} · {owner}",
        design::plural(branches, "branch", "branches"),
        open_changes(open)
    )
}

pub(crate) fn open_changes(open: u64) -> String {
    format!("{open} open")
}

pub(crate) fn commit_line(summary: &str, author: &str) -> String {
    format!("{summary} · {author}")
}

pub(crate) fn checks(checks: forge_contract::Checks) -> Option<(String, design::Tone)> {
    if checks.failed > 0 {
        return Some((format!("{} failing", checks.failed), design::Tone::Danger));
    }
    if checks.pending > 0 {
        return Some((format!("{} pending", checks.pending), design::Tone::Quiet));
    }
    (checks.passed > 0).then(|| ("Passing".to_owned(), design::Tone::Good))
}

pub(crate) fn passing(passing: usize, checked: usize) -> String {
    format!("{passing} of {checked} passing")
}

pub(crate) fn failing(names: &[&str]) -> String {
    format!("{} failing", names.join(", "))
}
pub(crate) const REPOSITORY_NAME: &str = "Repository name";
pub(crate) const NAME_RULE: &str = "letters, digits, dot, dash, underscore";
const NAME_TAKES: &str = "Use letters, digits, dot, dash, underscore.";

pub(crate) fn name_fault(fault: NameFault) -> String {
    match fault {
        NameFault::Empty => "Give the repository a name.".to_owned(),
        NameFault::Space => "Before the / goes an account, as in ~21/app.".to_owned(),
        NameFault::Character(' ') => format!("No spaces. {NAME_TAKES}"),
        NameFault::Character(stray) => format!("No “{stray}”. {NAME_TAKES}"),
        NameFault::LeadingDot => "A name does not start with a dot.".to_owned(),
        NameFault::EndsInGit => "A name does not end in .git.".to_owned(),
    }
}

pub(crate) const OBJECT_FORMAT: &str = "Object format";
pub(crate) const FORMAT_RULE: &str =
    "Pick SHA-1 to push an existing Git project. The format is fixed once created.";

pub(crate) const PICK_A_REF: &str = "Pick a ref";
pub(crate) const REPOSITORIES: &str = "Repositories";
pub(crate) const FOLDER: &str = "Folder";
pub(crate) const FILTER_CHANGES: &str = "Which changes";
pub(crate) const NO_REFS_YET: &str = "no refs";
pub(crate) const BRANCHES_OR_TAGS: &str = "Branches or tags";
pub(crate) const DEFAULT_HEAD: &str = "Default head";
pub(crate) const DEFAULT_HEAD_RULE: &str =
    "What a clone checks out and where changes point by default.";
pub(crate) const LARGEST_FILE_SHOWN: &str = "Largest file shown";
pub(crate) const ONLY_THE_OWNER: &str = "Only the owner writes here.";
pub(crate) const NO_COMMITS_YET: &str = "No commits yet";
pub(crate) const NO_README: &str = "No README";
pub(crate) const README_NOT_TEXT: &str = "This README is not text.";

pub(crate) const FILTER_FILES: &str = "Filter files";
pub(crate) const NOTHING_HERE: &str = "Nothing here";
pub(crate) const NOTHING_WRITTEN: &str = "Nothing is written here yet";
pub(crate) const NO_FILE_KEPT: &str = "This tree holds no file the filter keeps.";
pub(crate) fn committing(path: &[u8], repo: &str) -> String {
    format!("Committing {} in {repo}", path_text(path))
}

pub(crate) const BINARY_FILE: &str = "Binary file";
pub(crate) const TOO_LARGE_TO_SHOW: &str = "Too large to show";
pub(crate) const SUBMODULE_POINTS_AWAY: &str = "This entry points at another repository.";

pub(crate) fn no_path(path: &[u8]) -> String {
    format!("No {} on this ref.", path_text(path))
}
pub(crate) const NOT_ON_THIS_REF: &str = "The Code tab has this ref's files.";

pub(crate) fn ref_gone(name: &str) -> String {
    format!("Branch {name} doesn’t exist; it may have merged.")
}
pub(crate) const GONE_DETAIL: &str = "The same path may be on the default branch.";

pub(crate) fn open_on(name: &str) -> String {
    format!("Open on {name}")
}

pub(crate) fn not_text(size: u64) -> String {
    format!("{size} bytes. Nothing here reads as text.")
}

pub(crate) fn too_large(size: u64) -> String {
    format!(
        "{size} bytes, above this network's inline blob bound. Fetch the repository to read it."
    )
}

pub(crate) const NO_COMMITS: &str = "No commits";
pub(crate) const NO_HISTORY: &str = "This ref carries no history yet.";
pub(crate) const ROOT_COMMIT: &str = "root commit";

pub(crate) const NO_TAGS: &str = "No tags";
pub(crate) const PUSH_A_TAG: &str = "A tag names a commit that stays put, like a release.";
pub(crate) const NO_REFS: &str = "No refs";
pub(crate) const UNBORN: &str = "Nothing has been pushed to this repository yet.";
pub(crate) const BROWSING: &str = "browsing";

pub(crate) fn forbids(allow_force: bool, allow_delete: bool) -> Option<String> {
    let what = match (allow_force, allow_delete) {
        (false, false) => "force pushes and ref deletions",
        (false, true) => "force pushes",
        (true, false) => "ref deletions",
        (true, true) => return None,
    };
    Some(format!("This repository forbids {what}."))
}

pub(crate) fn compared(comparison: &Comparison) -> String {
    match comparison.mergeability {
        Mergeability::UpToDate => format!("{} behind · merged", comparison.behind),
        Mergeability::FastForward => format!("{} ahead · fast-forward", comparison.ahead),
        Mergeability::Diverged => distance(comparison),
        Mergeability::Unrelated => "unrelated".to_owned(),
    }
}

pub(crate) fn distance(comparison: &Comparison) -> String {
    format!("{} ahead · {} behind", comparison.ahead, comparison.behind)
}

pub(crate) const ALLOW_FORCE_PUSHES: &str = "Allow force pushes";
pub(crate) const ALLOW_FORCE_PUSHES_RULE: &str = "Let writers rewrite a branch's history.";
pub(crate) const ALLOW_REF_DELETION: &str = "Allow ref deletion";
pub(crate) const ALLOW_REF_DELETION_RULE: &str = "Let writers delete branches and tags.";
pub(crate) const CAN_WRITE: &str = "Can write";
pub(crate) const EVERYONE: &str = "Everyone";
pub(crate) const READING_WRITERS: Reading =
    Reading::of("Reading who may write", |page| page.names(Lead::Face, ROWS));
pub(crate) const WRITES_ALREADY: &str = "They can write here already";
pub(crate) const GRANT_WRITE_ACCESS: &str = "Grant write access";
pub(crate) const PICK_A_WRITER: &str = "Pick a member. They can push and merge here.";
pub(crate) const SEARCH_MEMBERS: &str = "Search members";

pub(crate) const SEARCH_TITLES: &str = "Search titles";
pub(crate) const NO_ACCOUNT: &str = "No account";
pub(crate) const CREATE_AN_ACCOUNT: &str = "Create an account to see the changes that involve you.";
const WHO_READS_UNKNOWN: &str = "Your account isn’t known yet";
const SHOWN_ONCE_KNOWN: &str = "The changes that involve you show here once it is.";

pub(crate) fn unreadable_session(why: &str) -> String {
    format!("Couldn’t read the session: {why}")
}

/// Why nobody's own changes are listed.
pub(crate) fn nobodys_changes(is_session_unread: bool) -> [&'static str; 2] {
    match is_session_unread {
        true => [WHO_READS_UNKNOWN, SHOWN_ONCE_KNOWN],
        false => [NO_ACCOUNT, CREATE_AN_ACCOUNT],
    }
}
pub(crate) const NOTHING_WAITS: &str = "Nothing waits on you";
pub(crate) const NOTHING_ASKED: &str = "No change asks for your review.";
pub(crate) const NO_CHANGES_HERE: &str = "No changes here";
pub(crate) const COMPARE_TO_OPEN: &str = "Compare a branch from the Refs tab to open one.";

pub(crate) fn no_changes(filter: Filter, is_searched: bool) -> (&'static str, String) {
    if is_searched {
        let under = filter.label();
        let said = format!("No title under {under} matches. Only titles are searched.");
        return ("No change found", said);
    }
    match filter {
        Filter::Judgment => (NOTHING_WAITS, NOTHING_ASKED.to_owned()),
        _ => (NO_CHANGES_HERE, COMPARE_TO_OPEN.to_owned()),
    }
}
pub(crate) const REVIEW_REQUESTED: &str = "review requested";

pub(crate) fn comments(count: u64) -> String {
    design::plural(count, "comment", "comments")
}

pub(crate) fn change_state(state: ChangeState) -> &'static str {
    match state {
        ChangeState::Open => "open",
        ChangeState::Merged => "merged",
        ChangeState::Closed => "closed",
    }
}

pub(crate) const NEW_CHANGE: &str = "New change";

pub(crate) fn review_refusal(refusal: ReviewRefusal) -> &'static str {
    match refusal {
        ReviewRefusal::EmptyComment => "A comment review needs a body or a line comment",
    }
}
pub(crate) const TITLE_PROMPT: &str = "What this change does";
pub(crate) const BODY_PROMPT: &str = "Why it changes";

pub(crate) fn edit_change(n: u64) -> String {
    format!("Edit change #{n}")
}

pub(crate) const CLOSE_THIS_CHANGE: &str = "Close this change";
pub(crate) const CLOSE_FOR_GOOD: &str = "Close for good";
pub(crate) const SLIDE_TO_CLOSE: &str = "Slide to close";
pub(crate) const CLOSING: &str = "Closing";
pub(crate) const MERGED_BY_WRITERS: &str =
    "Only people who can write to this repository merge its changes.";
pub(crate) const CLOSING_IS_FINAL: &str = "Closing is final: a closed change cannot be reopened.";
pub(crate) const REPLY_IN_CHANGE: &str = "Reply in this change";
pub(crate) const OPENED_IT: &str = "opened this change";
pub(crate) const REPLIED: &str = "replied";
pub(crate) const MESSAGE_DELETED: &str = "Message deleted";
pub(crate) const LINKED_MESSAGE: &str = "Linked message";
pub(crate) const NO_SUCH_MESSAGE: &str = "The message this link names is not in this change.";
pub(crate) const CLOSED_IT: &str = "closed this change";

pub(crate) fn unfollowed(refusal: &view::host::Error) -> String {
    format!("Couldn’t follow the link: {}", design::sentence(refusal))
}

pub(crate) fn replies(count: u64) -> String {
    design::plural(count, "reply", "replies")
}

pub(crate) fn merged_into(target: &[u8], oid: &str) -> String {
    format!(
        "merged into {} as {}",
        ref_label(target),
        design::short_hex(oid)
    )
}

pub(crate) const BRANCH_OR_TAG: &str = "Branch or tag";
pub(crate) const ADD_A_REVIEWER: &str = "Add a reviewer";
pub(crate) const FILES: &str = "Files";
pub(crate) const MEMBERS: &str = "Members";
pub(crate) const NO_MEMBER: &str = "No member has this name or number.";
pub(crate) const REVIEWERS: &str = "Reviewers";

pub(crate) const TRY_AGAIN: &str = "Try again";

pub(crate) fn try_again(name: &str) -> String {
    format!("Try to read {name} again")
}

pub(crate) const DISMISS: &str = "Dismiss";

pub(crate) fn dismiss(label: &str) -> String {
    format!("Dismiss {label}")
}

pub(crate) fn ref_said(label: &str, is_default: bool) -> String {
    match is_default {
        true => format!("{label}, default"),
        false => label.to_owned(),
    }
}

pub(crate) fn check_said(status: &CommitStatus, reporter: &str, opens: bool) -> String {
    design::heard([
        reported(reporter, &status.context),
        status.state.word().to_owned(),
        check_caption(status, opens).unwrap_or_default(),
    ])
}

pub(crate) fn open_commit(short: &str) -> String {
    format!("Open commit {short}")
}

pub(crate) const ADDRESS: &str = "address";

pub(crate) const OPEN_LOG: &str = "Open log";

pub(crate) fn open_log_of(context: &str) -> String {
    format!("Open log of {context}")
}

pub(crate) fn revoke(name: &str) -> String {
    format!("Revoke {name}’s write access")
}

pub(crate) fn verdicts(approved: u64, asked_for_changes: u64) -> String {
    format!("{approved} approved · {asked_for_changes} asked for changes")
}

pub(crate) fn code_line(line: u64, text: &str) -> String {
    match text.trim() {
        "" => format!("blank, line {line}"),
        text => format!("{text}, line {line}"),
    }
}

pub(crate) const NO_RESULTS: &str = "No results";

pub(crate) fn found_at(at: usize, count: usize) -> String {
    format!("{} of {count}", at % count + 1)
}

pub(crate) fn done(doing: &str) -> String {
    format!("{doing}: done")
}

pub(crate) fn turn(turn: Turn, into: &str) -> String {
    match turn {
        Turn::Behind(0) => "Next to merge".to_owned(),
        Turn::Behind(ahead) => format!("{ahead} ahead of this change"),
        Turn::Merged => format!("Merged into {into}"),
    }
}

pub(crate) fn so_far(checks: &[&CommitStatus]) -> (String, design::Tone) {
    let of = |state: &[CheckState]| {
        let counted = |check: &&&CommitStatus| state.contains(&check.state);
        checks.iter().filter(counted).count()
    };
    let passed = of(&[CheckState::Passed]);
    let failed = of(&[CheckState::Failed, CheckState::Errored]);
    let all = checks.len();
    match failed {
        0 if passed == all => ("All checks passed".to_owned(), design::Tone::Good),
        0 => (format!("{passed} of {all} passed"), design::Tone::Quiet),
        failed => (
            format!("{passed} of {all} passed · {failed} failed"),
            design::Tone::Danger,
        ),
    }
}

pub(crate) const MERGE_STATUS: &str = "Merge status";
pub(crate) const SOURCE_HEAD: &str = "Source head";
pub(crate) const MERGED_AS: &str = "Merged as";
pub(crate) const TARGET_HEAD: &str = "Target head";
pub(crate) const GONE: &str = "gone";
pub(crate) const LINE_COMMENTS: &str = "Line comments";
pub(crate) const NOBODY_REVIEWED: &str = "Nobody has reviewed this change yet.";
pub(crate) const NOBODY_ON_A_LINE: &str = "Nobody has written on a line of this change yet.";
pub(crate) const ADVISORY: &str = "advisory";
pub(crate) const REQUIRED: &str = "required";
pub(crate) const MERGES_ANOTHER_WAY: &str = "This repository merges in a way this version of the app does not know: update it to merge here";
pub(crate) const ASKED: &str = "Asked";
pub(crate) const OUTDATED: &str = "Outdated";

pub(crate) fn left_its_line(left: &MergeLeft) -> String {
    format!("It left its merge line: {}", left.reason)
}

pub(crate) fn mergeability(found: Option<&Comparison>, is_comparing: bool) -> Option<&'static str> {
    match found {
        Some(comparison) => Some(merge_status(comparison.mergeability)),
        None if is_comparing => None,
        None => Some(NOT_COMPARED),
    }
}

fn merge_status(mergeability: Mergeability) -> &'static str {
    match mergeability {
        Mergeability::UpToDate => "already contained",
        Mergeability::FastForward => "fast-forward",
        Mergeability::Diverged => "diverged",
        Mergeability::Unrelated => "unrelated histories",
    }
}

pub(crate) fn standing(verdict: Verdict, outdated: bool) -> &'static str {
    match (verdict, outdated) {
        (Verdict::Approve, false) => "approved",
        (Verdict::Approve, true) => "approved, outdated",
        (Verdict::RequestChanges, false) => "changes",
        (Verdict::RequestChanges, true) => "changes, outdated",
        (Verdict::Comment, false) => "commented",
        (Verdict::Comment, true) => "commented, outdated",
    }
}

pub(crate) fn pending_at(path: &[u8], line: u64) -> String {
    format!("{}:{line} · pending", path_text(path))
}

pub(crate) fn line_comment(path: &[u8], line: u64, body: &str) -> String {
    format!("{}:{line} — {body}", path_text(path))
}

pub(crate) const ALL_FILES: &str = "All files";
pub(crate) const VIEWED: &str = "viewed";
pub(crate) const TICK_A_FILE: &str = "Tick a file once you have read it.";
pub(crate) const NO_CHANGES: &str = "No changes";
pub(crate) const SAME_TREE: &str = "These endpoints hold the same tree.";

pub(crate) fn file_path(file: &FileDiff) -> String {
    match (&file.old_path, &file.new_path) {
        (Some(old), Some(new)) if old != new => format!("{} → {}", path_text(old), path_text(new)),
        _ => path_text(&path_of(file).unwrap_or_default()),
    }
}

pub(crate) fn hunk(hunk: &DiffHunk) -> String {
    format!(
        "@@ -{},{} +{},{} @@",
        hunk.old.start, hunk.old.count, hunk.new.start, hunk.new.count
    )
}

pub(crate) fn file_status(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Added => "added",
        FileStatus::Deleted => "deleted",
        FileStatus::Modified => "modified",
        FileStatus::ModeChanged => "mode changed",
        FileStatus::TypeChanged => "type changed",
    }
}

pub(crate) fn line_kind(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Added => "Added",
        LineKind::Deleted => "Removed",
        LineKind::Context => "Unchanged",
    }
}

pub(crate) fn line_said(kind: LineKind, new_side: bool, number: u64, text: &str) -> String {
    let kind = line_kind(kind);
    let line = side_line(new_side, number);
    let text = match text.trim() {
        "" => "blank",
        text => text,
    };
    format!("{kind}, {line}: {text}")
}

fn side_line(new_side: bool, line: u64) -> String {
    match new_side {
        true => format!("line {line}"),
        false => format!("old line {line}"),
    }
}

pub(crate) fn comment_on(new_side: bool, line: u64) -> String {
    format!("Comment on {}", side_line(new_side, line))
}

pub(crate) fn comment_by(who: &str, new_side: bool, line: u64) -> String {
    format!("{who}, {}", side_line(new_side, line))
}

pub(crate) fn edit_the_comment(new_side: bool, line: u64) -> String {
    format!("Edit your pending comment on {}", side_line(new_side, line))
}

pub(crate) const COMMENT_ON_IT: &str = "Comment on this line";

pub(crate) fn lines_said(file: &FileDiff) -> Option<String> {
    let counted = || format!("{} added, {} removed", file.additions, file.deletions);
    (file.content == Content::Text).then(counted)
}

pub(crate) fn file_said(file: &FileDiff) -> String {
    let status = file_status(file.status).to_owned();
    let lines = lines_said(file).into_iter();
    design::heard([file_path(file), status].into_iter().chain(lines))
}

pub(crate) fn why_no_lines(file: &FileDiff) -> &'static str {
    match file.content {
        Content::Binary => "Binary file — no lines to show",
        Content::Oversize => "Too large to diff inline",
        Content::Gitlink => "Submodule pointer",
        Content::Text => "No line changes",
    }
}

pub(crate) const START_REVIEW: &str = "Start review";
pub(crate) const FINISH_YOUR_REVIEW: &str = "Finish your review";
pub(crate) const SUBMIT_REVIEW: &str = "Submit review";
pub(crate) const REVIEW_BODY: &str = "Review body";
pub(crate) const REVIEW_PROMPT: &str = "What this review says overall";
pub(crate) const COMMENT_PROMPT: &str = "What should change here?";
pub(crate) const YOUR_PENDING_COMMENT: &str = "Your pending comment";

pub(crate) const VERDICTS: [(Verdict, &str, &str); 3] = [
    (Verdict::Comment, "comment", "Feedback without a verdict."),
    (Verdict::Approve, "approve", "Ready to merge as it is."),
    (
        Verdict::RequestChanges,
        "request-changes",
        "Needs work before it merges.",
    ),
];

pub(crate) const CHECKS: &str = "Checks";
pub(crate) const READING_CHECKS: Reading =
    Reading::of("Reading the checks", |page| page.names(Lead::Icon, ROWS));
pub(crate) const NO_CHECKS: &str = "Nothing has reported on this commit yet.";
pub(crate) const CI_OFF: &str = "Workflow files are here, but CI is off.";
pub(crate) const TURN_ON: &str = "Turn on";
pub(crate) const TURNING_ON_CI: &str = "Turning on CI";
pub(crate) const CI_WAITS_FOR_A_PUSH: &str = "CI is on. It begins with the next push.";
pub(crate) const CHECKS_NOT_RUN: &str = "The checks of this change have not run.";
pub(crate) const WHO_MAY_START_CHECKS: &str =
    "The checks of this change have not run. Anyone who can push here can start them.";
pub(crate) const START_CHECKS: &str = "Start checks";
pub(crate) const STARTING_CHECKS: &str = "Starting the checks";
pub(crate) const ITS_OWNER: &str = "its owner";

pub(crate) fn only(who: &str) -> String {
    format!("Only {who}")
}

pub(crate) fn ci_off_for(who: &str) -> String {
    format!("{CI_OFF} {who} can turn it on.")
}

pub(crate) fn checked_on(commit: &str) -> String {
    format!("On the head {}", design::short_hex(commit))
}

pub(crate) fn reported(reporter: &str, context: &str) -> String {
    format!("{reporter} / {context}")
}

pub(crate) fn check_caption(status: &CommitStatus, opens: bool) -> Option<String> {
    match &status.state {
        CheckState::Superseded {
            by: Some(superseding_commit),
        } => Some(format!(
            "Superseded by {}",
            design::short_hex(superseding_commit)
        )),
        _ => status.url.clone().filter(|_| !opens),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: CheckState, url: Option<&str>) -> CommitStatus {
        CommitStatus {
            reporter: forge::Principal::Root,
            context: "tests.toml#crates".into(),
            state,
            url: url.map(str::to_owned),
            height: 1,
        }
    }

    #[test]
    fn a_superseded_check_is_captioned_with_the_commit_that_took_its_place() {
        let superseding_commit = "9fc7406a".repeat(5);
        let superseded = CheckState::Superseded {
            by: Some(superseding_commit.clone()),
        };
        let caption = format!("Superseded by {}", design::short_hex(&superseding_commit));
        assert_eq!(
            check_caption(&status(superseded, None), false),
            Some(caption)
        );
    }

    #[test]
    fn a_checks_log_is_written_out_only_where_nothing_opens_it() {
        let log = "/home/forge/checks/programs/c/tests/crates-1/log";
        let passed = status(CheckState::Passed, Some(log));
        assert_eq!(check_caption(&passed, false), Some(log.to_owned()));
        assert_eq!(check_caption(&passed, true), None);
        let unnamed = status(CheckState::Superseded { by: None }, None);
        assert_eq!(check_caption(&unnamed, false), None);
    }
}

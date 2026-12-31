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
    FileStatus, LineKind, MergeLeft, Mergeability, NameFault, RefKind, Verdict,
};
use view::Words;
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
        ChangeState::Open => say!(from_goes_into, from, into = into),
        ChangeState::Merged => say!(from_went_into, from, into = into),
        ChangeState::Closed => say!(from_closed_beside_into, from, into = into),
    }
}

/// When something was said, as a commit's time reads.
pub(crate) fn said_at(time: u64) -> String {
    format!("{}, {}", design::day(time), design::clock(time))
}

pub(crate) fn bytes(size: u64) -> String {
    say!(size_bytes, size)
}

pub(crate) fn push_to(address: &str) -> String {
    as_is!("git push {address} main", address = address)
}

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
        ChangeState::Open => say!(author_wants, author),
        ChangeState::Merged | ChangeState::Closed => say!(author_wanted, author),
    }
}

pub(crate) fn hash_kind(hash: abi::HashKind) -> &'static str {
    match hash {
        abi::HashKind::Sha1 => "sha1",
        abi::HashKind::Sha256 => "sha256",
    }
}

pub(crate) const READING_REPOSITORIES: Reading =
    Reading::of(crate::sentences::reading_repositories, |page| {
        page.rows(Lead::Icon, PAGE)
    });
pub(crate) const READING_REPOSITORY: Reading =
    Reading::of(crate::sentences::reading_this_repository, |page| {
        page.facts(6)
    });

pub(crate) fn no_repository(name: &str) -> String {
    say!(no_repository_named_name, name)
}

pub(crate) const READING_TREE: Reading = Reading::of(crate::sentences::reading_tree, |page| {
    page.names(Lead::Icon, PAGE)
});
pub(crate) const READING_README: Reading =
    Reading::of(crate::sentences::reading_readme, |page| page.said(PAGE));
pub(crate) const READING_FILE: Reading =
    Reading::of(crate::sentences::reading_file, |page| page.said(PAGE));
pub(crate) const READING_HISTORY: Reading =
    Reading::of(crate::sentences::reading_history, |page| {
        page.rows(Lead::Face, PAGE)
    });
pub(crate) const READING_REFS: Reading = Reading::of(crate::sentences::reading_refs, |page| {
    page.names(Lead::Icon, PAGE)
});
pub(crate) const READING_CHANGES: Reading =
    Reading::of(crate::sentences::reading_changes, |page| {
        page.rows(Lead::Icon, PAGE)
    });
pub(crate) const READING_CHANGE: Reading =
    Reading::of(crate::sentences::reading_this_change, |page| {
        page.head(Lead::Nothing).facts(ROWS).said(4)
    });
pub(crate) const READING_CONVERSATION: Reading =
    Reading::of(crate::sentences::reading_conversation, |page| {
        page.rows(Lead::Face, ROWS)
    });
pub(crate) const READING_REPLIES: Reading =
    Reading::of(crate::sentences::reading_replies, |page| {
        page.rows(Lead::Face, ROWS)
    });
pub(crate) const READING_A_CARDS_CHANGE: Reading =
    Reading::of(crate::sentences::reading_this_change, |card| {
        card.inset().said(ROWS)
    });
pub(crate) const READING_A_CARDS_CONVERSATION: Reading =
    Reading::of(crate::sentences::reading_conversation, |card| {
        card.inset().rows(Lead::Face, ROWS)
    });
pub(crate) const READING_DIFF: Reading =
    Reading::of(crate::sentences::reading_diff, |page| page.said(PAGE));
pub(crate) const READING_PEOPLE: Reading = Reading::of(crate::sentences::reading_people, |page| {
    page.names(Lead::Face, ROWS)
});
pub(crate) const COMPARING_ENDPOINTS: Reading =
    Reading::of(crate::sentences::comparing_endpoints, |page| {
        page.said(PAGE)
    });
pub(crate) const COMPARING: Words = crate::sentences::comparing;

pub(crate) fn branch_is_gone(name: &str) -> String {
    say!(branch_name_is_gone, name)
}

pub(crate) fn none_listed(are_tags: bool, is_searched: bool) -> String {
    let said = match (are_tags, is_searched) {
        (true, true) => say!(no_tags_match),
        (true, false) => say!(no_tags),
        (false, true) => say!(no_branches_match),
        (false, false) => say!(no_branches),
    };
    said.to_owned()
}

pub(crate) fn repo_facts(owner: &str, refs: u64, active: Option<String>) -> String {
    match active {
        Some(active) => say!(owner_owner_refs_active_block, owner, refs, active),
        None => say!(owner_owner_refs, owner, refs),
    }
}

pub(crate) fn card_facts(head: &str, branches: u64, open: u64, owner: &str) -> String {
    format!(
        "{head} · {} · {} · {owner}",
        say!(branches_count, branches),
        open_changes(open)
    )
}

pub(crate) fn open_changes(open: u64) -> String {
    say!(open_open, open)
}

pub(crate) fn commit_line(summary: &str, author: &str) -> String {
    format!("{summary} · {author}")
}

pub(crate) fn checks(checks: forge_contract::Checks) -> Option<(String, design::Tone)> {
    if checks.failed > 0 {
        return Some((
            say!(failed_failing, failed = checks.failed),
            design::Tone::Danger,
        ));
    }
    if checks.pending > 0 {
        return Some((
            say!(pending_pending, pending = checks.pending),
            design::Tone::Quiet,
        ));
    }
    (checks.passed > 0).then(|| (say!(passing).to_owned(), design::Tone::Good))
}

pub(crate) fn passing(passing: usize, checked: usize) -> String {
    say!(passing_of_checked_passing, passing, checked)
}

pub(crate) fn failing(names: &[&str]) -> String {
    say!(names_failing, names = names.join(", "))
}

pub(crate) fn name_fault(fault: NameFault) -> String {
    match fault {
        NameFault::Empty => say!(give_repository_name).to_owned(),
        NameFault::Space => say!(before_goes_account_as_in).to_owned(),
        NameFault::Character(' ') => say!(no_spaces_use_letters_digits).to_owned(),
        NameFault::Character(stray) => say!(no_stray_use_letters_digits, stray),
        NameFault::LeadingDot => say!(name_does_not_start_with).to_owned(),
        NameFault::EndsInGit => say!(name_does_not_end_in).to_owned(),
    }
}

pub(crate) fn committing(path: &[u8], repo: &str) -> String {
    say!(committing_path_in_repo, path = path_text(path), repo)
}

pub(crate) fn no_path(path: &[u8]) -> String {
    say!(no_path_on_this_ref, path = path_text(path))
}

/// `name` as the link has it: a ref's full name, or, before a path, what it calls the branch by.
pub(crate) fn ref_gone(name: &str) -> String {
    match RefKind::of(name) {
        Some((RefKind::Tag, name)) => say!(tag_name_doesnt_exist_it, name),
        Some((RefKind::Branch, name)) => say!(branch_name_doesnt_exist_it, name),
        None if name.starts_with("refs/") => say!(ref_name_doesnt_exist, name),
        None => say!(branch_name_doesnt_exist_it, name),
    }
}

pub(crate) fn open_on(name: &str) -> String {
    say!(open_on_name, name)
}

pub(crate) fn not_text(size: u64) -> String {
    say!(size_bytes_nothing_here_reads, size)
}

pub(crate) fn too_large(size: u64) -> String {
    say!(size_bytes_above_this_networks, size)
}

pub(crate) fn forbids(allow_force: bool, allow_delete: bool) -> Option<String> {
    let said = match (allow_force, allow_delete) {
        (false, false) => say!(forbids_force_pushes_and_ref_deletions),
        (false, true) => say!(forbids_force_pushes),
        (true, false) => say!(forbids_ref_deletions),
        (true, true) => return None,
    };
    Some(said.to_owned())
}

pub(crate) fn compared(comparison: &Comparison) -> String {
    match comparison.mergeability {
        Mergeability::UpToDate => say!(behind_behind_merged, behind = comparison.behind),
        Mergeability::FastForward => say!(ahead_ahead_fast_forward, ahead = comparison.ahead),
        Mergeability::Diverged => distance(comparison),
        Mergeability::Unrelated => say!(unrelated).to_owned(),
    }
}

pub(crate) fn distance(comparison: &Comparison) -> String {
    say!(
        ahead_ahead_behind_behind,
        ahead = comparison.ahead,
        behind = comparison.behind
    )
}

pub(crate) const READING_WRITERS: Reading =
    Reading::of(crate::sentences::reading_who_may_write, |page| {
        page.names(Lead::Face, ROWS)
    });

pub(crate) fn unreadable_session(why: &str) -> String {
    say!(couldnt_read_session_why, why)
}

/// Why nobody's own changes are listed.
pub(crate) fn nobodys_changes(is_session_unread: bool) -> [&'static str; 2] {
    match is_session_unread {
        true => [
            say!(your_account_isnt_known_yet),
            say!(changes_that_involve_you_show),
        ],
        false => [say!(no_account), say!(with_account_changes_that_involve)],
    }
}

/// What stands where the network has no repository yet: how to make one, for whoever may.
pub(crate) fn no_repositories(only_reads: bool) -> &'static str {
    match only_reads {
        true => say!(repositories_made_here_show),
        false => say!(create_one_with_new_repository),
    }
}

pub(crate) fn no_changes(filter: Filter, is_searched: bool) -> (&'static str, String) {
    if is_searched {
        let under = filter.label();
        let said = say!(no_title_under_under_matches, under);
        return (say!(no_change_found), said);
    }
    match filter {
        Filter::Judgment => (
            say!(nothing_waits_on_you),
            say!(no_change_asks_for_your).to_owned(),
        ),
        _ => (say!(no_changes_here), say!(new_change_opens_one).to_owned()),
    }
}

pub(crate) fn comments(count: u64) -> String {
    say!(comments, count)
}

/// How many files a diff changes, or that they are more than the `read` ones where forge has not counted them.
pub(crate) fn files(counted: Option<u64>, read: usize) -> String {
    match counted {
        Some(total_files) => say!(files_count, total_files),
        None => say!(files_and_more, read),
    }
}

pub(crate) fn change_state(state: ChangeState) -> &'static str {
    match state {
        ChangeState::Open => say!(open_in_text),
        ChangeState::Merged => say!(merged_in_text),
        ChangeState::Closed => say!(closed_in_text),
    }
}

pub(crate) fn review_refusal(refusal: ReviewRefusal) -> &'static str {
    match refusal {
        ReviewRefusal::EmptyComment => say!(comment_review_needs_body_or),
    }
}

pub(crate) fn edit_change(n: u64) -> String {
    say!(edit_change_n, n)
}

pub(crate) const MERGED_BY_WRITERS: Words = crate::sentences::only_writers_merge_its_changes;
pub(crate) const NO_SUCH_MESSAGE: Words = crate::sentences::message_link_names_is_not;

pub(crate) fn unfollowed(refusal: &view::host::Error) -> String {
    say!(
        couldnt_follow_link_refusal,
        refusal = design::sentence(refusal)
    )
}

pub(crate) fn replies(count: u64) -> String {
    say!(count_replies, count)
}

pub(crate) fn merged_into(target: &[u8], oid: &str) -> String {
    say!(
        merged_into_target_as_oid,
        target = ref_label(target),
        oid = design::short_hex(oid)
    )
}

pub(crate) fn try_again(name: &str) -> String {
    say!(try_to_read_name_again, name)
}

pub(crate) fn dismiss(label: &str) -> String {
    say!(dismiss_label, label)
}

pub(crate) fn ref_said(label: &str, is_default: bool) -> String {
    match is_default {
        true => say!(label_default, label),
        false => label.to_owned(),
    }
}

pub(crate) fn check_state(state: &CheckState) -> &'static str {
    match state {
        CheckState::Pending => say!(check_pending),
        CheckState::Passed => say!(check_passed),
        CheckState::Failed => say!(check_failed),
        CheckState::Errored => say!(check_errored),
        CheckState::Superseded { .. } => say!(check_superseded),
    }
}

pub(crate) fn check_said(status: &CommitStatus, reporter: &str, opens: bool) -> String {
    design::heard([
        reported(reporter, &status.context),
        check_state(&status.state).to_owned(),
        check_caption(status, opens).unwrap_or_default(),
    ])
}

pub(crate) fn open_commit(short: &str) -> String {
    say!(open_commit_short, short)
}

pub(crate) fn open_log_of(context: &str) -> String {
    say!(open_log_of_context, context)
}

pub(crate) fn revoke(name: &str) -> String {
    say!(revoke_name_s_write_access, name)
}

pub(crate) fn verdicts(approved: u64, asked_for_changes: u64) -> String {
    say!(
        approved_approved_asked_for_changes_asked_for,
        approved,
        asked_for_changes
    )
}

pub(crate) fn code_line(line: u64, text: &str) -> String {
    match text.trim() {
        "" => say!(blank_line_line, line),
        text => say!(text_line_line, text, line),
    }
}

pub(crate) fn found_at(at: usize, count: usize) -> String {
    say!(place_of_all, place = at % count + 1, all = count)
}

pub(crate) fn done(doing: &str) -> String {
    say!(doing_done, doing)
}

pub(crate) fn turn(turn: Turn, into: &str) -> String {
    match turn {
        Turn::Behind(0) => say!(next_to_merge).to_owned(),
        Turn::Behind(ahead) => say!(ahead_ahead_of_this_change, ahead),
        Turn::Merged => say!(merged_into, into = into),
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
        0 if passed == all => (say!(all_checks_passed).to_owned(), design::Tone::Good),
        0 => (say!(passed_of_all_passed, passed, all), design::Tone::Quiet),
        failed => (
            say!(passed_of_all_passed_failed, passed, all, failed),
            design::Tone::Danger,
        ),
    }
}

pub(crate) fn left_its_line(left: &MergeLeft) -> String {
    say!(it_left_its_merge_line, reason = left.reason)
}

pub(crate) fn mergeability(found: Option<&Comparison>, is_comparing: bool) -> Option<&'static str> {
    match found {
        Some(comparison) => Some(merge_status(comparison.mergeability)),
        None if is_comparing => None,
        None => Some(say!(not_compared)),
    }
}

fn merge_status(mergeability: Mergeability) -> &'static str {
    match mergeability {
        Mergeability::UpToDate => say!(already_contained),
        Mergeability::FastForward => say!(fast_forward),
        Mergeability::Diverged => say!(diverged),
        Mergeability::Unrelated => say!(unrelated_histories),
    }
}

pub(crate) fn standing(verdict: Verdict, outdated: bool) -> &'static str {
    match (verdict, outdated) {
        (Verdict::Approve, false) => say!(approved),
        (Verdict::Approve, true) => say!(approved_outdated),
        (Verdict::RequestChanges, false) => say!(changes_asked),
        (Verdict::RequestChanges, true) => say!(changes_outdated),
        (Verdict::Comment, false) => say!(commented),
        (Verdict::Comment, true) => say!(commented_outdated),
    }
}

pub(crate) fn pending_at(path: &[u8], line: u64) -> String {
    say!(path_line_pending, path = path_text(path), line)
}

pub(crate) fn line_comment(path: &[u8], line: u64, body: &str) -> String {
    format!("{}:{line} — {body}", path_text(path))
}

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
        FileStatus::Added => say!(added_in_text),
        FileStatus::Deleted => say!(deleted),
        FileStatus::Modified => say!(modified),
        FileStatus::ModeChanged => say!(mode_changed),
        FileStatus::TypeChanged => say!(type_changed),
    }
}

pub(crate) fn line_kind(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Added => say!(added),
        LineKind::Deleted => say!(removed),
        LineKind::Context => say!(unchanged),
    }
}

pub(crate) fn line_said(kind: LineKind, new_side: bool, number: u64, text: &str) -> String {
    let kind = line_kind(kind);
    let line = side_line(new_side, number);
    let text = match text.trim() {
        "" => say!(blank),
        text => text,
    };
    format!("{kind}, {line}: {text}")
}

fn side_line(new_side: bool, line: u64) -> String {
    match new_side {
        true => say!(line_line, line),
        false => say!(old_line_line, line),
    }
}

pub(crate) fn comment_on(new_side: bool, line: u64) -> String {
    say!(comment_on_line, line = side_line(new_side, line))
}

pub(crate) fn comment_by(who: &str, new_side: bool, line: u64) -> String {
    format!("{who}, {}", side_line(new_side, line))
}

pub(crate) fn edit_the_comment(new_side: bool, line: u64) -> String {
    say!(
        edit_your_pending_comment_on,
        line = side_line(new_side, line)
    )
}

pub(crate) fn lines_said(file: &FileDiff) -> Option<String> {
    let counted = || {
        say!(
            additions_added_deletions_removed,
            additions = file.additions,
            deletions = file.deletions
        )
    };
    (file.content == Content::Text).then(counted)
}

pub(crate) fn file_said(file: &FileDiff) -> String {
    let status = file_status(file.status).to_owned();
    let lines = lines_said(file).into_iter();
    design::heard([file_path(file), status].into_iter().chain(lines))
}

pub(crate) fn why_no_lines(file: &FileDiff) -> &'static str {
    match file.content {
        Content::Binary => say!(binary_file_no_lines_to),
        Content::Oversize => say!(too_large_to_diff_inline),
        Content::Gitlink => say!(submodule_pointer),
        Content::Text => say!(no_line_changes),
    }
}

pub(crate) const VERDICTS: [(Verdict, &str, Words); 3] = [
    (
        Verdict::Comment,
        "comment",
        crate::sentences::feedback_without_verdict,
    ),
    (
        Verdict::Approve,
        "approve",
        crate::sentences::ready_to_merge_as_it,
    ),
    (
        Verdict::RequestChanges,
        "request-changes",
        crate::sentences::needs_work_before_it_merges,
    ),
];

pub(crate) const READING_CHECKS: Reading = Reading::of(crate::sentences::reading_checks, |page| {
    page.names(Lead::Icon, ROWS)
});

pub(crate) fn only(who: &str) -> String {
    say!(only_who, who)
}

pub(crate) fn ci_off_for(who: &str) -> String {
    say!(workflow_files_are_here_but_ci, who)
}

pub(crate) fn checked_on(commit: &str) -> String {
    say!(on_head_commit, commit = design::short_hex(commit))
}

pub(crate) fn reported(reporter: &str, context: &str) -> String {
    format!("{reporter} / {context}")
}

pub(crate) fn check_caption(status: &CommitStatus, opens: bool) -> Option<String> {
    match &status.state {
        CheckState::Superseded {
            by: Some(superseding_commit),
        } => Some(say!(
            superseded_by_superseding_commit,
            superseding_commit = design::short_hex(superseding_commit)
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

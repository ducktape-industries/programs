//! Structured hunks are built from git::diff's edit ranges, never parsed
//! from patch text, and paged a slice of lines at a time.
use crate::ops::cap;
use crate::reads::{Reading, entry_kind};
use crate::*;
use ::program::Error;
use ::program::invalid;
use gitcore::{Mode, Oid, diff};
use store::Listing;

const PAST_THE_END: &str = "cursor past the end of this listing";
const MALFORMED_CURSOR: &str = "a diff cursor is a file offset, then a line within it";

pub fn query(
    r: &Reading<'_>,
    height: u64,
    base: &Option<String>,
    head: &str,
    path: Option<&[u8]>,
    paging: &Listing,
) -> Result<Reply, Error> {
    let changes = changes(r, base, head, path)?;
    let lines_are_the_unit = path.is_some();
    let page = page(r, &changes, lines_are_the_unit, paging)?;
    let (base, head) = endpoints(r, base, head)?;
    Ok(Reply::Diff {
        height,
        base,
        head,
        total_files: changes.len() as u64,
        page,
    })
}

pub fn stat(
    r: &Reading<'_>,
    height: u64,
    base: &Option<String>,
    head: &str,
    paging: &Listing,
) -> Result<Reply, Error> {
    let changes = changes(r, base, head, None)?;
    let page = stats(r, &changes, paging)?;
    let (base, head) = endpoints(r, base, head)?;
    Ok(Reply::DiffStat {
        height,
        base,
        head,
        total_files: changes.len() as u64,
        page,
    })
}

// The page ends at its limit, or before the first file the question's budget does not cover.
fn stats(
    r: &Reading<'_>,
    changes: &[diff::Change],
    paging: &Listing,
) -> Result<PageResponse<FileStat>, Error> {
    let start = paging.offset()?;
    if start > changes.len() {
        return Err(invalid(PAST_THE_END));
    }
    let mut stats = Vec::new();
    for change in changes.iter().skip(start).take(cap(paging.limit())) {
        let page_has_files = !stats.is_empty();
        let counted = file_of_a_page(r, change, page_has_files);
        let page_spent = page_has_files && r.store.is_spent();
        if page_spent {
            break;
        }
        stats.push(file_stat(counted?));
    }
    let end = start + stats.len();
    let next = (end < changes.len()).then(|| resume_at(end, 0));
    Ok(paging.page(stats, next))
}

fn changes(
    r: &Reading<'_>,
    base: &Option<String>,
    head: &str,
    path: Option<&[u8]>,
) -> Result<Vec<diff::Change>, Error> {
    if let Some(path) = path {
        crate::changes::check_path(path, false)?;
    }
    let old = base.as_ref().map(|s| r.tree_id(s)).transpose()?;
    let new = r.tree_id(head)?;
    let Some(path) = path else {
        let trees = r.store.listing_changes();
        return r.result(diff::tree_diff(&trees, old.as_ref(), Some(&new)));
    };
    let change = r.result(diff::file_diff(&r.store, old.as_ref(), Some(&new), path))?;
    Ok(change.into_iter().collect())
}

fn endpoints(
    r: &Reading<'_>,
    base: &Option<String>,
    head: &str,
) -> Result<(Option<String>, String), Error> {
    let base = base
        .as_ref()
        .map(|s| r.oid(s).map(|o| o.to_hex()))
        .transpose()?;
    Ok((base, r.oid(head)?.to_hex()))
}

fn file_stat(file: FileDiff) -> FileStat {
    let path = file.new_path.as_ref().or(file.old_path.as_ref());
    FileStat {
        path: path.map_or_else(String::new, |path| {
            String::from_utf8_lossy(path).into_owned()
        }),
        status: file.status,
        old_kind: file.old_kind,
        new_kind: file.new_kind,
        old_size: file.old_size,
        new_size: file.new_size,
        content: file.content,
        additions: file.additions,
        deletions: file.deletions,
    }
}

fn position(paging: &Listing) -> Result<(usize, usize), Error> {
    let Some(after) = paging.after() else {
        return Ok((0, 0));
    };
    let offset = |bytes: &[u8]| {
        <[u8; 8]>::try_from(bytes)
            .map(|bytes| u64::from_be_bytes(bytes) as usize)
            .map_err(|_| invalid(MALFORMED_CURSOR))
    };
    match after.len() {
        8 => Ok((offset(after)?, 0)),
        16 => Ok((offset(&after[..8])?, offset(&after[8..])?)),
        _ => Err(invalid(MALFORMED_CURSOR)),
    }
}

fn resume_at(file: usize, line: usize) -> Vec<u8> {
    let mut at = (file as u64).to_be_bytes().to_vec();
    if line > 0 {
        at.extend((line as u64).to_be_bytes());
    }
    at
}

fn page(
    r: &Reading<'_>,
    changes: &[diff::Change],
    lines_are_the_unit: bool,
    paging: &Listing,
) -> Result<PageResponse<FileDiff>, Error> {
    let (first_file, first_line) = position(paging)?;
    if first_file > changes.len() {
        return Err(invalid(PAST_THE_END));
    }
    let unit_limit = paging.limit();
    let byte_budget = r.bounds.blob_bytes;
    let mut units = 0u64;
    let mut bytes = 0u64;
    let mut items: Vec<FileDiff> = Vec::new();
    let mut from = first_line;
    for (index, change) in changes.iter().enumerate().skip(first_file) {
        let page_has_files = !items.is_empty();
        let page_is_full = units >= unit_limit || bytes >= byte_budget;
        let stop_before_this_file = page_has_files && page_is_full;
        if stop_before_this_file {
            return Ok(paging.page(items, Some(resume_at(index, 0))));
        }
        let diffed = file_of_a_page(r, change, page_has_files);
        let page_spent = page_has_files && r.store.is_spent();
        if page_spent {
            return Ok(paging.page(items, Some(resume_at(index, 0))));
        }
        let mut diffed = diffed?;
        let hunks = std::mem::take(&mut diffed.hunks);
        let line_count: usize = hunks.iter().map(|h| h.lines.len()).sum();
        let cursor_inside_file = from == 0 || from < line_count;
        if !cursor_inside_file {
            return Err(invalid(MALFORMED_CURSOR));
        }
        let line_room = if lines_are_the_unit {
            unit_limit.saturating_sub(units)
        } else {
            u64::MAX
        };
        let window = window(
            &hunks,
            from,
            line_room,
            byte_budget.saturating_sub(bytes),
            !page_has_files,
        );
        let lines_left_over = window.end < line_count;
        let no_line_fits = window.end == from && lines_left_over;
        if no_line_fits {
            return Ok(paging.page(items, Some(resume_at(index, from))));
        }
        diffed.hunks = window.hunks;
        units += if lines_are_the_unit {
            ((window.end - from) as u64).max(1)
        } else {
            1
        };
        bytes += window.bytes;
        items.push(diffed);
        if lines_left_over {
            return Ok(paging.page(items, Some(resume_at(index, window.end))));
        }
        from = 0;
    }
    Ok(paging.page(items, None))
}

struct Window {
    hunks: Vec<DiffHunk>,
    end: usize,
    bytes: u64,
}

fn window(
    hunks: &[DiffHunk],
    from: usize,
    line_room: u64,
    byte_room: u64,
    must_take_a_line: bool,
) -> Window {
    let mut window = Window {
        hunks: Vec::new(),
        end: from,
        bytes: 0,
    };
    let mut hunk_start = 0;
    for hunk in hunks {
        let hunk_end = hunk_start + hunk.lines.len();
        if hunk_end <= window.end {
            hunk_start = hunk_end;
            continue;
        }
        let skip = window.end - hunk_start;
        let mut taken = 0;
        for line in &hunk.lines[skip..] {
            let size = line.text.bytes().len() as u64;
            let lines_taken = (window.end - from) as u64;
            let has_line_room = lines_taken < line_room;
            let fits = window.bytes + size <= byte_room;
            let first_line_of_page = must_take_a_line && lines_taken == 0;
            let takes = has_line_room && (fits || first_line_of_page);
            if !takes {
                break;
            }
            taken += 1;
            window.end += 1;
            window.bytes += size;
        }
        if taken > 0 {
            window.hunks.push(piece(hunk, skip, taken));
        }
        if skip + taken < hunk.lines.len() {
            break;
        }
        hunk_start = hunk_end;
    }
    window
}

fn piece(hunk: &DiffHunk, skip: usize, taken: usize) -> DiffHunk {
    let before = &hunk.lines[..skip];
    let lines = &hunk.lines[skip..skip + taken];
    DiffHunk {
        old: hunk.old.piece(old_lines(before), old_lines(lines)),
        new: hunk.new.piece(new_lines(before), new_lines(lines)),
        lines: lines.to_vec(),
    }
}

fn old_lines(lines: &[DiffLine]) -> u64 {
    lines.iter().filter(|l| l.old_line.is_some()).count() as u64
}

fn new_lines(lines: &[DiffLine]) -> u64 {
    lines.iter().filter(|l| l.new_line.is_some()).count() as u64
}

type Side = Option<(Mode, Oid)>;

// A page's first file, like the list of files before it, cannot wait for a later page.
fn file_of_a_page(
    r: &Reading<'_>,
    change: &diff::Change,
    page_has_files: bool,
) -> Result<FileDiff, Error> {
    if page_has_files {
        return file(r, change);
    }
    let first = file(&r.without_a_page(), change);
    r.store.a_page_follows();
    first
}

fn file(r: &Reading<'_>, c: &diff::Change) -> Result<FileDiff, Error> {
    let (old, new, status) = sides(&c.kind);
    let old_size = size(r, old)?;
    let new_size = size(r, new)?;
    let mut result = FileDiff {
        old_path: old.map(|_| c.path.clone()),
        new_path: new.map(|_| c.path.clone()),
        status,
        old_oid: old.map(|(_, id)| id.to_hex()),
        new_oid: new.map(|(_, id)| id.to_hex()),
        old_kind: old.map(|(mode, _)| entry_kind(mode)),
        new_kind: new.map(|(mode, _)| entry_kind(mode)),
        old_size,
        new_size,
        content: Content::Text,
        additions: 0,
        deletions: 0,
        hunks: Vec::new(),
    };
    let gitlink = [old, new]
        .into_iter()
        .flatten()
        .any(|(m, _)| m == Mode::Gitlink);
    if gitlink {
        result.content = Content::Gitlink;
        return Ok(result);
    }
    if old_size > r.bounds.blob_bytes || new_size > r.bounds.blob_bytes {
        result.content = Content::Oversize;
        return Ok(result);
    }
    let read = |side: Side| side.map(|(_, id)| r.blob(&id, None)).transpose();
    let (old_blob, new_blob) = (read(old)?, read(new)?);
    let binary = [&old_blob, &new_blob]
        .into_iter()
        .flatten()
        .any(|b| b.content == Content::Binary);
    if binary {
        result.content = Content::Binary;
        return Ok(result);
    }
    let old = old_blob.as_ref().map_or(&[][..], |b| &b.bytes);
    let new = new_blob.as_ref().map_or(&[][..], |b| &b.bytes);
    let edits = match diff::lines(old, new, cap(r.bounds.merge_cost)) {
        Err(gitcore::Error::CapReached) => {
            r.store.worked(most_searched(r.bounds.merge_cost));
            result.content = Content::Oversize;
            return Ok(result);
        }
        edits => r.result(edits)?,
    };
    result.hunks = hunks(old, new, &edits);
    let most = most_searched(r.bounds.merge_cost);
    r.store.worked(work(&edits, &result.hunks, most));
    for line in result.hunks.iter().flat_map(|h| &h.lines) {
        result.additions += u64::from(line.kind == LineKind::Added);
        result.deletions += u64::from(line.kind == LineKind::Deleted);
    }
    Ok(result)
}

fn sides(kind: &diff::ChangeKind) -> (Side, Side, FileStatus) {
    use diff::ChangeKind as K;
    match *kind {
        K::Added { mode, id } => (None, Some((mode, id)), FileStatus::Added),
        K::Deleted { mode, id } => (Some((mode, id)), None, FileStatus::Deleted),
        K::Modified {
            old_mode,
            new_mode,
            old,
            new,
        } => {
            let retyped = old_mode.is_file() != new_mode.is_file()
                || (old_mode != new_mode && !old_mode.is_file());
            let status = if retyped {
                FileStatus::TypeChanged
            } else {
                FileStatus::Modified
            };
            (Some((old_mode, old)), Some((new_mode, new)), status)
        }
        K::ModeChanged {
            old_mode,
            new_mode,
            id,
        } => (
            Some((old_mode, id)),
            Some((new_mode, id)),
            FileStatus::ModeChanged,
        ),
    }
}

fn size(r: &Reading<'_>, side: Side) -> Result<u64, Error> {
    match side {
        Some((Mode::Gitlink, _)) | None => Ok(0),
        Some((_, id)) => {
            let header = r.result(r.store.header(&id))?;
            if header.kind != "blob" {
                return Err(invalid("tree leaf must name a blob"));
            }
            Ok(header.len)
        }
    }
}

type Row = (usize, usize, DiffLine);

const CONTEXT: usize = 3;

// What a file costs beyond its bytes, in fuel, as forge's wasm was measured: a line split and
// compared, a line shown, and the search for the shortest edit, which grows with the square of the
// lines it finds added and deleted.
const LINE: u64 = 300;
const SHOWN: u64 = 1_000;
const SEARCH: u64 = 130;

fn searched(edits: u64) -> u64 {
    edits.saturating_mul(edits).saturating_mul(SEARCH)
}

fn most_searched(bound: u64) -> u64 {
    searched(bound).saturating_mul(2)
}

fn work(edits: &[diff::Hunk], shown: &[DiffHunk], most: u64) -> u64 {
    let lines: usize = edits.iter().map(|e| e.old.len() + e.new.len()).sum();
    let shown: usize = shown.iter().map(|hunk| hunk.lines.len()).sum();
    let changed = || edits.iter().filter(|edit| edit.op != diff::Op::Equal);
    // Lines added or deleted in one place are found without a search.
    let search = match changed().count() {
        0 | 1 => 0,
        _ => searched(changed().map(|e| (e.old.len() + e.new.len()) as u64).sum()),
    };
    (lines as u64 * LINE + shown as u64 * SHOWN).saturating_add(search.min(most))
}

// Each run of changes with `CONTEXT` equal lines around it; two runs join where no line between them
// is left out.
fn hunks(old: &[u8], new: &[u8], edits: &[diff::Hunk]) -> Vec<DiffHunk> {
    let a = diff::split_lines(old);
    let b = diff::split_lines(new);
    let line = |kind, old: Option<usize>, new: Option<usize>, bytes: &[u8]| DiffLine {
        kind,
        old_line: old.map(|i| i as u64 + 1),
        new_line: new.map(|j| j as u64 + 1),
        text: LineText::of(bytes),
    };
    let equal = |(i, j): (usize, usize)| (i, j, line(LineKind::Context, Some(i), Some(j), a[i]));
    let mut hunks = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    for (index, edit) in edits.iter().enumerate() {
        match edit.op {
            diff::Op::Equal => {
                let len = edit.old.len();
                let below = if index == 0 { 0 } else { CONTEXT };
                let above = if index + 1 == edits.len() { 0 } else { CONTEXT };
                let lines = edit.old.clone().zip(edit.new.clone());
                if len <= below + above {
                    rows.extend(lines.map(equal));
                    continue;
                }
                rows.extend(lines.clone().take(below).map(equal));
                hunks.extend(hunk(std::mem::take(&mut rows)));
                rows.extend(lines.skip(len - above).map(equal));
            }
            diff::Op::Delete => rows.extend(edit.old.clone().map(|i| {
                let at = edit.new.start;
                (i, at, line(LineKind::Deleted, Some(i), None, a[i]))
            })),
            diff::Op::Insert => rows.extend(edit.new.clone().map(|j| {
                let at = edit.old.start;
                (at, j, line(LineKind::Added, None, Some(j), b[j]))
            })),
        }
    }
    hunks.extend(hunk(rows));
    hunks
}

fn hunk(rows: Vec<Row>) -> Option<DiffHunk> {
    let (old_start, new_start, _) = *rows.first()?;
    let lines: Vec<DiffLine> = rows.into_iter().map(|(_, _, line)| line).collect();
    let old_count = old_lines(&lines);
    let new_count = new_lines(&lines);
    Some(DiffHunk {
        old: LineRange {
            start: old_start as u64 + u64::from(old_count != 0),
            count: old_count,
        },
        new: LineRange {
            start: new_start as u64 + u64::from(new_count != 0),
            count: new_count,
        },
        lines,
    })
}

#[cfg(test)]
mod tests;

//! What a diff shows of a file: each change with the equal lines around it, two changes in one hunk
//! while no line between them is left out, and what the file cost counted by what was done.

use super::*;

const CHANGED: &[usize] = &[10];

fn text(lines: usize, changed: &[usize]) -> String {
    (0..lines)
        .map(|n| match changed.contains(&n) {
            true => format!("changed {n}\n"),
            false => format!("line {n}\n"),
        })
        .collect()
}

fn edits(old: &str, new: &str) -> Vec<diff::Hunk> {
    diff::lines(old.as_bytes(), new.as_bytes(), 64).unwrap()
}

fn shown(old: &str, new: &str) -> Vec<DiffHunk> {
    hunks(old.as_bytes(), new.as_bytes(), &edits(old, new))
}

#[test]
fn two_changes_share_a_hunk_while_no_line_between_them_is_left_out() {
    let old = text(40, &[]);
    for apart in 1..=9 {
        let second = 10 + apart + 1;
        let hunks = shown(&old, &text(40, &[10, second]));
        let kinds: Vec<usize> = hunks.iter().map(|hunk| hunk.lines.len()).collect();
        let joined = 2 * CONTEXT + 4 + apart;
        let alone = 2 * CONTEXT + 2;
        match apart <= 2 * CONTEXT {
            true => assert_eq!(kinds, [joined]),
            false => assert_eq!(kinds, [alone, alone]),
        }
        let last = hunks.last().unwrap();
        assert_eq!(last.lines.last().unwrap().old_line, Some(second as u64 + 4));
    }
}

#[test]
fn a_hunk_starts_where_its_first_line_stands_on_each_side() {
    let old = text(40, &[]);
    let hunks = shown(&old, &text(40, CHANGED));
    let eight = LineRange { start: 8, count: 7 };
    assert_eq!((hunks[0].old, hunks[0].new), (eight, eight));
    let hunks = shown("", &old);
    assert_eq!((hunks[0].old.start, hunks[0].old.count), (0, 0));
    assert_eq!((hunks[0].new.start, hunks[0].new.count), (1, 40));
    assert!(shown(&old, &old).is_empty());
}

#[test]
fn a_search_is_counted_where_one_was_made() {
    let old = text(40, &[]);
    let within = |new: &str, most| work(&edits(&old, new), &shown(&old, new), most);
    let counted = |new: &str| within(new, u64::MAX);
    let grown = format!("{old}one\nmore\n");
    assert_eq!(counted(&grown), 82 * LINE + 5 * SHOWN);
    assert_eq!(
        counted(&text(40, CHANGED)),
        80 * LINE + 8 * SHOWN + searched(2)
    );
    let searched_in_parts = within(&text(40, CHANGED), 1);
    assert_eq!(searched_in_parts, 80 * LINE + 8 * SHOWN + 1);
}

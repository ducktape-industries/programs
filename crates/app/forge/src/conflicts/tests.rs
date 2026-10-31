//! The refusal format is one JSON line followed by escaped human lines.
use super::*;
use gitcore::merge::{Hunk, HunkKind};

fn whole(range: LineRange, text: &str) -> Value {
    json!({ "start": range.start, "count": range.count, "text": text })
}

fn diagnostic(message: &str) -> Value {
    serde_json::from_str(message.lines().nth(1).unwrap()).unwrap()
}

#[test]
fn nontext_reasons_are_closed_and_never_have_ranges() {
    let cases = [
        (Clash::Binary, "binary"),
        (Clash::Mode, "mode"),
        (Clash::Kind, "entry-kind"),
        (Clash::Deleted, "deleted"),
        (Clash::Searched, "too-large"),
    ];
    let conflicts: Vec<_> = cases
        .iter()
        .map(|(clash, _)| Conflict {
            path: b"quoted\"\npath".to_vec(),
            clash: *clash,
            hunks: Vec::new(),
        })
        .collect();
    let message = merge_conflict_message("nothing was written", &conflicts, usize::MAX);
    let mut lines = message.lines();
    assert_eq!(lines.next(), Some("nothing was written"));
    let diagnostic: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let expected: Vec<_> = cases
        .iter()
        .map(|(_, reason)| {
            json!({
                "path": "quoted\"\npath", "reason": reason,
            })
        })
        .collect();
    assert_eq!(diagnostic, json!({ "conflicts": expected }));
    let human: Vec<_> = lines.collect();
    let expected: Vec<_> = cases
        .iter()
        .map(|(_, reason)| format!("\"quoted\\\"\\npath\" {reason}"))
        .collect();
    assert_eq!(human, expected);
}

#[test]
fn every_hunk_names_its_path_kind_and_each_side_s_ranges_and_lines() {
    let zero = LineRange { start: 0, count: 0 };
    let one = LineRange { start: 1, count: 1 };
    let conflicts = [Conflict {
        path: b"a".to_vec(),
        clash: Clash::Lines,
        hunks: vec![
            Hunk {
                kind: HunkKind::AddAdd,
                base: zero,
                target: one,
                change: one,
                base_text: Vec::new(),
                target_text: b"x\n".to_vec(),
                change_text: b"y\n".to_vec(),
            },
            Hunk {
                kind: HunkKind::BothChanged,
                base: one,
                target: zero,
                change: one,
                base_text: b"b\n".to_vec(),
                target_text: Vec::new(),
                change_text: b"c\n".to_vec(),
            },
        ],
    }];
    let message = merge_conflict_message("nothing was written", &conflicts, usize::MAX);
    assert_eq!(
        diagnostic(&message),
        json!({ "conflicts": [
        { "path": "a", "kind": "add-add", "base": whole(zero, ""), "target": whole(one, "x\n"), "change": whole(one, "y\n") },
        { "path": "a", "kind": "both-changed", "base": whole(one, "b\n"), "target": whole(zero, ""), "change": whole(one, "c\n") },
    ] })
    );
    assert_eq!(
        message.lines().skip(2).collect::<Vec<_>>(),
        vec![
            "\"a\" add-add base 0,0 target 1,1 change 1,1",
            "\"a\" both-changed base 1,1 target 0,0 change 1,1",
        ]
    );
}

#[test]
fn text_past_the_budget_is_cut_at_a_line_and_marked_while_its_range_stays_whole() {
    let two = LineRange { start: 1, count: 2 };
    let one = LineRange { start: 1, count: 1 };
    let conflicts = [Conflict {
        path: b"a".to_vec(),
        clash: Clash::Lines,
        hunks: vec![Hunk {
            kind: HunkKind::BothChanged,
            base: two,
            target: one,
            change: one,
            base_text: b"aa\nbb\n".to_vec(),
            target_text: b"cc\n".to_vec(),
            change_text: Vec::new(),
        }],
    }];
    let message = merge_conflict_message("nothing was written", &conflicts, 4);
    assert_eq!(
        diagnostic(&message),
        json!({ "conflicts": [{
            "path": "a", "kind": "both-changed",
            "base": { "start": 1, "count": 2, "text": "aa\n", "truncated": true },
            "target": { "start": 1, "count": 1, "text": "", "truncated": true },
            "change": whole(one, ""),
        }] })
    );
    assert_eq!(
        message.lines().nth(2),
        Some("\"a\" both-changed base 1,2 target 1,1 change 1,1")
    );
}

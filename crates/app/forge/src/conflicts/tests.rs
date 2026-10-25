//! The refusal format is one JSON line followed by escaped human lines.
use super::*;
use gitcore::merge::{Hunk, HunkKind};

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
    let message = merge_conflict_message("nothing was written", &conflicts);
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
fn every_hunk_is_a_string_path_and_kind_without_any_source_text() {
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
            },
            Hunk {
                kind: HunkKind::BothChanged,
                base: one,
                target: zero,
                change: one,
            },
        ],
    }];
    let message = merge_conflict_message("nothing was written", &conflicts);
    let mut lines = message.lines();
    lines.next();
    let diagnostic: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(
        diagnostic,
        json!({ "conflicts": [
        { "path": "a", "kind": "add-add", "base": range(zero), "target": range(one), "change": range(one) },
        { "path": "a", "kind": "both-changed", "base": range(one), "target": range(zero), "change": range(one) },
    ] })
    );
    assert_eq!(
        lines.collect::<Vec<_>>(),
        vec![
            "\"a\" add-add base 0,0 target 1,1 change 1,1",
            "\"a\" both-changed base 1,1 target 0,0 change 1,1",
        ]
    );
}

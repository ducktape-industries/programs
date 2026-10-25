//! Merge refusals retain source coordinates as one JSON line followed by escaped human lines.

use gitcore::merge::{Clash, Conflict, HunkKind, LineRange};
use serde_json::{Value, json};

fn range(range: LineRange) -> Value {
    json!({ "start": range.start, "count": range.count })
}

pub fn merge_conflict_message<'a>(
    sentence: &str,
    conflicts: impl IntoIterator<Item = &'a Conflict>,
) -> String {
    let mut entries = Vec::new();
    let mut lines = Vec::new();
    for conflict in conflicts {
        let path = String::from_utf8_lossy(&conflict.path);
        let quoted_path = json!(path).to_string();
        let reason = match conflict.clash {
            Clash::Lines => {
                for hunk in &conflict.hunks {
                    let kind = match hunk.kind {
                        HunkKind::BothChanged => "both-changed",
                        HunkKind::AddAdd => "add-add",
                    };
                    entries.push(json!({
                        "path": path,
                        "kind": kind,
                        "base": range(hunk.base),
                        "target": range(hunk.target),
                        "change": range(hunk.change),
                    }));
                    lines.push(format!(
                        "{quoted_path} {kind} base {},{} target {},{} change {},{}",
                        hunk.base.start,
                        hunk.base.count,
                        hunk.target.start,
                        hunk.target.count,
                        hunk.change.start,
                        hunk.change.count,
                    ));
                }
                continue;
            }
            Clash::Searched => "too-large",
            Clash::Binary => "binary",
            Clash::Mode => "mode",
            Clash::Deleted => "deleted",
            Clash::Kind => "entry-kind",
        };
        entries.push(json!({ "path": path, "reason": reason }));
        lines.push(format!("{quoted_path} {reason}"));
    }
    format!(
        "{sentence}\n{}\n{}",
        json!({ "conflicts": entries }),
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests;

//! Merge refusals retain source coordinates as one JSON line followed by escaped human lines.

use gitcore::merge::{Clash, Conflict, HunkKind, LineRange};
use serde_json::{Value, json};

fn within(text: &[u8], left: usize) -> &[u8] {
    if text.len() <= left {
        return text;
    }
    let cut = text[..left]
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    &text[..cut]
}

fn range(range: LineRange, text: &[u8], left: &mut usize) -> Value {
    let kept = within(text, *left);
    *left -= kept.len();
    let mut side = json!({
        "start": range.start,
        "count": range.count,
        "text": String::from_utf8_lossy(kept),
    });
    if kept.len() < text.len() {
        side["truncated"] = json!(true);
    }
    side
}

pub fn merge_conflict_message<'a>(
    sentence: &str,
    conflicts: impl IntoIterator<Item = &'a Conflict>,
    text_bytes: usize,
) -> String {
    let mut left = text_bytes;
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
                        "base": range(hunk.base, &hunk.base_text, &mut left),
                        "target": range(hunk.target, &hunk.target_text, &mut left),
                        "change": range(hunk.change, &hunk.change_text, &mut left),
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

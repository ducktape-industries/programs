//! A block's text edits in UTF-8 bytes, an edit read at an older text carried over the edits that
//! landed since, and the marks and tokens over the text carried with every edit.
pub use pages_contract::text::*;

pub fn carry<'a>(stale: &[Splice], landed: impl IntoIterator<Item = &'a [Splice]>) -> Vec<Splice> {
    let mut carried = stale.to_vec();
    for edits in landed {
        carried = transform(&carried, edits).0;
    }
    carried
}

pub fn apply_keeping_tokens_whole(
    text: &mut String,
    marks: &mut Vec<Marked>,
    edits: &[Splice],
) -> Result<Vec<Splice>, Misfit> {
    let mut applied = Vec::new();
    let mut rest = edits.to_vec();
    while !rest.is_empty() {
        let asked = rest.remove(0);
        fits(text, asked.at)?;
        fits(text, end_of(asked.at, asked.delete))?;
        let kept = outside_tokens(marks, &asked);
        let moved = moved_by(text, &asked, &kept);
        apply(text, std::slice::from_ref(&kept))?;
        carry_marks(marks, std::slice::from_ref(&kept));
        rest = transform(&rest, &moved).0;
        applied.push(kept);
    }
    Ok(applied)
}

fn moved_by(before: &str, asked: &Splice, kept: &Splice) -> Vec<Splice> {
    let inserted = asked.insert.len() as u32;
    let moved_an_insert = (asked.delete == 0) & (kept.at > asked.at);
    if moved_an_insert {
        let passed = before[asked.at as usize..kept.at as usize].to_owned();
        return vec![
            Splice {
                at: asked.at + inserted,
                delete: kept.at - asked.at,
                insert: String::new(),
            },
            Splice {
                at: asked.at,
                delete: 0,
                insert: passed,
            },
        ];
    }
    vec![
        Splice {
            at: kept.at,
            delete: asked.at - kept.at,
            insert: String::new(),
        },
        Splice {
            at: kept.at + inserted,
            delete: (kept.at + kept.delete) - (asked.at + asked.delete),
            insert: String::new(),
        },
    ]
}

fn outside_tokens(marks: &[Marked], splice: &Splice) -> Splice {
    let inserts_only = splice.delete == 0;
    let (mut from, mut to) = (splice.at, splice.at + splice.delete);
    for token in marks.iter().filter(|mark| mark.style.is_whole()) {
        let inside = (token.start < from) & (from < token.end);
        let overlaps = (token.start < to) & (token.end > from);
        match (inserts_only, inside, overlaps) {
            (true, true, _) => (from, to) = (token.end, token.end),
            (false, _, true) => (from, to) = (from.min(token.start), to.max(token.end)),
            _ => {}
        }
    }
    Splice {
        at: from,
        delete: to - from,
        insert: splice.insert.clone(),
    }
}

pub fn marks_fit(text: &str, marks: &[Marked]) -> Result<(), Misfit> {
    for mark in marks {
        let (start, end) = (mark.start, mark.end);
        fits(text, start)?;
        fits(text, end)?;
        if start >= end {
            return Err(Misfit::Empty { start, end });
        }
    }
    Ok(())
}

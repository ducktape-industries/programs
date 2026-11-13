//! A block's text edits in UTF-8 bytes, an edit read at an older text carried over the edits that
//! landed since, and the marks and tokens over the text carried with every edit.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// Bytes `at..at + delete` of the text replaced by `insert`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Splice {
    pub at: u32,
    pub delete: u32,
    pub insert: String,
}

/// An inline style drawn over a span of a block's text.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Style {
    /// Bold.
    Strong,
    /// Italic.
    Emphasis,
    /// Inline code.
    Code,
    /// Struck through.
    Strikethrough,
    /// A link to its target.
    Link(String),
    /// A mention, held whole: `id` is what it names.
    Mention(String),
}

impl Style {
    fn grows_at_end(&self) -> bool {
        matches!(self, Style::Strong | Style::Emphasis | Style::Strikethrough)
    }

    fn is_whole(&self) -> bool {
        matches!(self, Style::Mention(_))
    }
}

/// A style over bytes `start..end` of a block's text.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Marked {
    pub start: u32,
    pub end: u32,
    pub style: Style,
}

/// Why edits do not fit the text they are applied to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// An offset past the text's end.
    PastTheEnd { at: u32, len: u32 },
    /// An offset inside a character's bytes.
    InsideACharacter { at: u32 },
    /// A mark over no bytes, or ending before it starts.
    Empty { start: u32, end: u32 },
}

impl std::fmt::Display for Misfit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Misfit::PastTheEnd { at, len } => {
                write!(f, "byte {at} is past the end of a {len}-byte text")
            }
            Misfit::InsideACharacter { at } => write!(f, "byte {at} falls inside a character"),
            Misfit::Empty { start, end } => write!(f, "bytes {start}..{end} span nothing"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Delete { at: u32, len: u32 },
    Insert { at: u32, text: String },
}

fn steps(splices: &[Splice]) -> Vec<Step> {
    let mut steps = Vec::new();
    for splice in splices {
        if splice.delete > 0 {
            steps.push(Step::Delete {
                at: splice.at,
                len: splice.delete,
            });
        }
        if !splice.insert.is_empty() {
            steps.push(Step::Insert {
                at: splice.at,
                text: splice.insert.clone(),
            });
        }
    }
    steps
}

fn splices(steps: Vec<Step>) -> Vec<Splice> {
    steps
        .into_iter()
        .map(|step| match step {
            Step::Delete { at, len } => Splice {
                at,
                delete: len,
                insert: String::new(),
            },
            Step::Insert { at, text } => Splice {
                at,
                delete: 0,
                insert: text,
            },
        })
        .collect()
}

fn delete(at: u32, len: u32) -> Vec<Step> {
    match len {
        0 => Vec::new(),
        len => vec![Step::Delete { at, len }],
    }
}

fn through_delete(offset: u32, at: u32, len: u32) -> u32 {
    if offset <= at {
        offset
    } else if offset >= at + len {
        offset - len
    } else {
        at
    }
}

fn over(stale: Step, landed: Step) -> (Vec<Step>, Vec<Step>) {
    match (stale, landed) {
        (Step::Insert { at: a, text: x }, Step::Insert { at: b, text: y }) => {
            let (x_len, y_len) = (x.len() as u32, y.len() as u32);
            match a < b {
                true => (
                    vec![Step::Insert { at: a, text: x }],
                    vec![Step::Insert {
                        at: b + x_len,
                        text: y,
                    }],
                ),
                false => (
                    vec![Step::Insert {
                        at: a + y_len,
                        text: x,
                    }],
                    vec![Step::Insert { at: b, text: y }],
                ),
            }
        }
        (Step::Insert { at: a, text: x }, Step::Delete { at: b, len: n }) => {
            let x_len = x.len() as u32;
            if a <= b {
                (vec![Step::Insert { at: a, text: x }], delete(b + x_len, n))
            } else if a >= b + n {
                (vec![Step::Insert { at: a - n, text: x }], delete(b, n))
            } else {
                let mut kept = delete(b, a - b);
                kept.extend(delete(b + x_len, b + n - a));
                (vec![Step::Insert { at: b, text: x }], kept)
            }
        }
        (Step::Delete { at: a, len: m }, Step::Insert { at: b, text: y }) => {
            let y_len = y.len() as u32;
            if b <= a {
                (delete(a + y_len, m), vec![Step::Insert { at: b, text: y }])
            } else if b >= a + m {
                (delete(a, m), vec![Step::Insert { at: b - m, text: y }])
            } else {
                let mut kept = delete(a, b - a);
                kept.extend(delete(a + y_len, a + m - b));
                (kept, vec![Step::Insert { at: a, text: y }])
            }
        }
        (Step::Delete { at: a, len: m }, Step::Delete { at: b, len: n }) => {
            let overlap = (a + m).min(b + n).saturating_sub(a.max(b));
            (
                delete(through_delete(a, b, n), m - overlap),
                delete(through_delete(b, a, m), n - overlap),
            )
        }
    }
}

fn transform_steps(mut stale: Vec<Step>, mut landed: Vec<Step>) -> (Vec<Step>, Vec<Step>) {
    match (stale.len(), landed.len()) {
        (0, _) | (_, 0) => (stale, landed),
        (1, 1) => over(stale.remove(0), landed.remove(0)),
        (1, _) => {
            let later = landed.split_off(1);
            let (stale, mut carried) = transform_steps(stale, landed);
            let (stale, later) = transform_steps(stale, later);
            carried.extend(later);
            (stale, carried)
        }
        _ => {
            let rest = stale.split_off(1);
            let (mut carried, landed) = transform_steps(stale, landed);
            let (rest, landed) = transform_steps(rest, landed);
            carried.extend(rest);
            (carried, landed)
        }
    }
}

pub fn transform(stale: &[Splice], landed: &[Splice]) -> (Vec<Splice>, Vec<Splice>) {
    let (stale, landed) = transform_steps(steps(stale), steps(landed));
    (splices(stale), splices(landed))
}

pub fn carry<'a>(stale: &[Splice], landed: impl IntoIterator<Item = &'a [Splice]>) -> Vec<Splice> {
    let mut carried = stale.to_vec();
    for edits in landed {
        carried = transform(&carried, edits).0;
    }
    carried
}

fn fits(text: &str, at: u32) -> Result<(), Misfit> {
    let len = text.len() as u32;
    if at > len {
        return Err(Misfit::PastTheEnd { at, len });
    }
    match text.is_char_boundary(at as usize) {
        true => Ok(()),
        false => Err(Misfit::InsideACharacter { at }),
    }
}

pub fn apply(text: &mut String, edits: &[Splice]) -> Result<(), Misfit> {
    for edit in edits {
        fits(text, edit.at)?;
        fits(text, edit.at + edit.delete)?;
        let range = edit.at as usize..(edit.at + edit.delete) as usize;
        text.replace_range(range, &edit.insert);
    }
    Ok(())
}

fn carry_range_once(start: u32, end: u32, step: &Step, grows: bool) -> (u32, u32) {
    match step {
        Step::Insert { at, text } => {
            let len = text.len() as u32;
            let start = match start < *at {
                true => start,
                false => start + len,
            };
            let end_moves = match grows {
                true => end >= *at,
                false => end > *at,
            };
            let end = match end_moves {
                true => end + len,
                false => end,
            };
            (start, end)
        }
        Step::Delete { at, len } => (
            through_delete(start, *at, *len),
            through_delete(end, *at, *len),
        ),
    }
}

pub fn carry_range(start: u32, end: u32, edits: &[Splice]) -> (u32, u32) {
    steps(edits)
        .iter()
        .fold((start, end), |(start, end), step| {
            carry_range_once(start, end, step, false)
        })
}

fn cuts_into(mark: &Marked, step: &Step) -> bool {
    match step {
        Step::Insert { at, .. } => (mark.start < *at) & (*at < mark.end),
        Step::Delete { at, len } => (*at < mark.end) & (at + len > mark.start),
    }
}

pub fn carry_marks(marks: &mut Vec<Marked>, edits: &[Splice]) {
    for step in steps(edits) {
        marks.retain_mut(|mark| {
            let broken = mark.style.is_whole() & cuts_into(mark, &step);
            if broken {
                return false;
            }
            let grows = mark.style.grows_at_end();
            let (start, end) = carry_range_once(mark.start, mark.end, &step, grows);
            mark.start = start;
            mark.end = end;
            start < end
        });
    }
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
        fits(text, asked.at + asked.delete)?;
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

pub fn set_style(marks: &mut Vec<Marked>, start: u32, end: u32, style: &Style, on: bool) {
    let mut kept = Vec::new();
    let (mut from, mut to) = (start, end);
    for mark in marks.drain(..) {
        let same = mark.style == *style;
        if !same {
            kept.push(mark);
            continue;
        }
        let meets = (mark.start <= to) & (mark.end >= from);
        match (on, meets) {
            (true, true) => {
                from = from.min(mark.start);
                to = to.max(mark.end);
            }
            (false, true) => {
                if mark.start < start {
                    kept.push(Marked {
                        end: start,
                        ..mark.clone()
                    });
                }
                if mark.end > end {
                    kept.push(Marked { start: end, ..mark });
                }
            }
            (_, false) => kept.push(mark),
        }
    }
    if on & (from < to) {
        kept.push(Marked {
            start: from,
            end: to,
            style: style.clone(),
        });
    }
    kept.sort_by_key(|mark| (mark.start, mark.end));
    *marks = kept;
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

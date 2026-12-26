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

    pub fn is_whole(&self) -> bool {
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

impl Marked {
    pub fn covers(&self, other: &Marked) -> bool {
        (self.style == other.style) & (self.start <= other.start) & (other.end <= self.end)
    }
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

/// Where `len` bytes from `at` end. An edit names any bytes, and one that ends past every text there
/// is stays so wherever it is carried, for [`fits`] to refuse.
pub fn end_of(at: u32, len: u32) -> u32 {
    at.saturating_add(len)
}

fn through_delete(offset: u32, at: u32, len: u32) -> u32 {
    if offset <= at {
        offset
    } else if offset >= end_of(at, len) {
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
                        at: end_of(b, x_len),
                        text: y,
                    }],
                ),
                false => (
                    vec![Step::Insert {
                        at: end_of(a, y_len),
                        text: x,
                    }],
                    vec![Step::Insert { at: b, text: y }],
                ),
            }
        }
        (Step::Insert { at: a, text: x }, Step::Delete { at: b, len: n }) => {
            let x_len = x.len() as u32;
            if a <= b {
                (
                    vec![Step::Insert { at: a, text: x }],
                    delete(end_of(b, x_len), n),
                )
            } else if a >= end_of(b, n) {
                (vec![Step::Insert { at: a - n, text: x }], delete(b, n))
            } else {
                let mut kept = delete(b, a - b);
                kept.extend(delete(end_of(b, x_len), end_of(b, n) - a));
                (vec![Step::Insert { at: b, text: x }], kept)
            }
        }
        (Step::Delete { at: a, len: m }, Step::Insert { at: b, text: y }) => {
            let y_len = y.len() as u32;
            if b <= a {
                (
                    delete(end_of(a, y_len), m),
                    vec![Step::Insert { at: b, text: y }],
                )
            } else if b >= end_of(a, m) {
                (delete(a, m), vec![Step::Insert { at: b - m, text: y }])
            } else {
                let mut kept = delete(a, b - a);
                kept.extend(delete(end_of(a, y_len), end_of(a, m) - b));
                (kept, vec![Step::Insert { at: a, text: y }])
            }
        }
        (Step::Delete { at: a, len: m }, Step::Delete { at: b, len: n }) => {
            let ends_first = end_of(a, m).min(end_of(b, n));
            let overlap = ends_first.saturating_sub(a.max(b));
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

pub fn fits(text: &str, at: u32) -> Result<(), Misfit> {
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
        let end = end_of(edit.at, edit.delete);
        fits(text, end)?;
        let range = edit.at as usize..end as usize;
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
                false => end_of(start, len),
            };
            let end_moves = match grows {
                true => end >= *at,
                false => end > *at,
            };
            let end = match end_moves {
                true => end_of(end, len),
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
        Step::Delete { at, len } => (*at < mark.end) & (end_of(*at, *len) > mark.start),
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

pub fn past_the_token(marks: &[Marked], at: u32) -> u32 {
    marks
        .iter()
        .find(|mark| mark.style.is_whole() & (mark.start < at) & (at < mark.end))
        .map_or(at, |token| token.end)
}

pub fn cut(text: &mut String, marks: &mut Vec<Marked>, at: u32) -> (String, Vec<Marked>) {
    let words = text.split_off(at as usize);
    let mut kept = Vec::new();
    let mut moved = Vec::new();
    for mark in marks.drain(..) {
        if mark.start < at {
            kept.push(Marked {
                end: mark.end.min(at),
                ..mark.clone()
            });
        }
        if mark.end > at {
            moved.push(Marked {
                start: mark.start.max(at) - at,
                end: mark.end - at,
                ..mark
            });
        }
    }
    *marks = kept;
    (words, moved)
}

pub fn join(text: &mut String, marks: &mut Vec<Marked>, words: &str, moved: &[Marked]) {
    let from = text.len() as u32;
    text.push_str(words);
    for mark in moved {
        let (start, end) = (from + mark.start, from + mark.end);
        set_style(marks, start, end, &mark.style, true);
    }
}

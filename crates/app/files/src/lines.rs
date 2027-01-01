//! The lines a path's objects are held on. A node keeps those it was first put on wherever it is moved,
//! and all it holds with it, so a move holds nothing again: `on-lines/` says which a path's node is
//! on where they aren't the first made for that path, and `kept-lines/` what keeps them in use.
use ::program::{BlobId, Error, ExecCtx, QueryCtx};

use crate::Node;
use crate::places::spelled;
use crate::state::{
    KEPT, KeptFor, LEAVING, LINED_AGAIN, MOVED_TO, ON_LINES, SWEEPING, Sweeping, Went,
};
use abi::open::Later;

pub(crate) const ROOT: &[u8] = b"n";
const ITS_OWN: &[u8] = &[0];
const ITS_CHUNKS: &[u8] = &[0; 4];
const ITS_PAGES: &[u8] = &[0; 4];
const AGAIN: u8 = 0xff;
const GIVEN: u8 = 0xfe;

pub(crate) fn first_named(folder: &[u8], name: &str) -> Vec<u8> {
    let length = (name.len() as u32).to_be_bytes();
    [folder, &length, name.as_bytes()].concat()
}

pub(crate) fn own(lines: &[u8]) -> Vec<u8> {
    [lines, ITS_OWN].concat()
}

pub(crate) fn chunks(lines: &[u8]) -> Vec<u8> {
    [lines, ITS_CHUNKS].concat()
}

pub(crate) fn page(lines: &[u8], height: u8, first: &str) -> Vec<u8> {
    first_named(&[lines, ITS_PAGES, &[height]].concat(), first)
}

pub(crate) fn chunk(lines: &[u8], id: &BlobId) -> Vec<u8> {
    [chunks(lines), abi::encode(id)].concat()
}

/// One folder's or file's part of its lines: the name it was first put under, and the number that sets
/// it apart from what was there before it.
pub(crate) struct Step<'l> {
    pub(crate) name: &'l [u8],
    pub(crate) given: Option<u64>,
    pub(crate) ends: usize,
}

pub(crate) fn steps(lines: &[u8]) -> Vec<Step<'_>> {
    let mut steps = Vec::new();
    let mut ends = ROOT.len();
    while let Some(step) = step_from(lines, ends) {
        ends = step.ends;
        steps.push(step);
    }
    steps
}

fn step_from(lines: &[u8], at: usize) -> Option<Step<'_>> {
    let (length, rest) = lines.get(at..)?.split_first_chunk::<4>()?;
    let (name, rest) = rest.split_at_checked(u32::from_be_bytes(*length) as usize)?;
    let marks = rest.iter().take_while(|mark| **mark == AGAIN).count();
    let given = (rest.strip_prefix(&[GIVEN]))
        .and_then(|rest| rest.first_chunk::<8>())
        .map(|number| u64::from_be_bytes(*number));
    let length_of_given = given.map_or(0, |_| 1 + size_of::<u64>());
    Some(Step {
        name,
        given,
        ends: at + size_of::<u32>() + name.len() + marks + length_of_given,
    })
}

pub(crate) fn child(ctx: &QueryCtx, folder: &[u8], name: &str) -> Result<Vec<u8>, Error> {
    let mut first = first_named(folder, name);
    if let Some(on) = ON_LINES.get(ctx, &first)? {
        return Ok(on);
    }
    if let Some(times) = LINED_AGAIN.get(ctx, &first)? {
        first.resize(first.len() + times as usize, AGAIN);
    }
    Ok(first)
}

pub(crate) fn of(ctx: &QueryCtx, path: &[String]) -> Result<Vec<u8>, Error> {
    let root = ROOT.to_vec();
    path.iter()
        .try_fold(root, |folder, name| child(ctx, &folder, name))
}

fn assignments(ctx: &ExecCtx) -> Result<Sweeping, Error> {
    Ok(SWEEPING.get(ctx)?.unwrap_or(Sweeping {
        at: 0,
        seen: 0,
        given: Later(0),
    }))
}

pub(crate) fn start(ctx: &ExecCtx, folder: &[u8], name: &str) -> Result<Vec<u8>, Error> {
    let first = first_named(folder, name);
    let busy = LEAVING.has(ctx, &first) || KEPT.has(ctx, &first);
    let are_in_use = busy || MOVED_TO.has(ctx, &spelled(&first));
    if !are_in_use {
        return Ok(first);
    }
    let mut state = assignments(ctx)?;
    state.given.0 += 1;
    SWEEPING.put(ctx, &state);
    let given = state.given.0;
    let lines = [first.as_slice(), &[GIVEN], &given.to_be_bytes()].concat();
    ON_LINES.put(ctx, &first, &lines);
    Ok(lines)
}

/// A node that leaves a path, and the lines it is on.
pub(crate) struct Left {
    pub(crate) lines: Vec<u8>,
    pub(crate) node: Node,
}

pub(crate) fn land(ctx: &ExecCtx, lines: &Vec<u8>, folder: &[u8], name: &str) -> Result<(), Error> {
    let first = first_named(folder, name);
    if *lines != first {
        let state = assignments(ctx)?;
        SWEEPING.put(ctx, &state);
        ON_LINES.put(ctx, &first, lines);
    }
    let were_made_for_it = lines.starts_with(&first) && steps(lines).len() == steps(&first).len();
    if were_made_for_it {
        left_for_good(ctx, lines)?;
    } else {
        let to = Went::To {
            folder: spelled(folder),
            name: name.to_owned(),
        };
        went(ctx, lines, &to);
    }
    Ok(())
}

fn went(ctx: &ExecCtx, lines: &Vec<u8>, to: &Went) {
    KEPT.put(ctx, lines, &KeptFor::TheNode);
    MOVED_TO.put(ctx, &spelled(lines), to);
}

pub(crate) fn went_out(ctx: &ExecCtx, lines: &Vec<u8>) {
    went(ctx, lines, &Went::Out);
}

pub(crate) fn left_for_good(ctx: &ExecCtx, lines: &Vec<u8>) -> Result<(), Error> {
    if KEPT.get(ctx, lines)? == Some(KeptFor::TheNode) {
        MOVED_TO.remove(ctx, &spelled(lines));
        KEPT.remove(ctx, lines);
    }
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, folder: &[u8], name: &str) -> Result<Vec<u8>, Error> {
    let first = first_named(folder, name);
    if let Some(lines) = ON_LINES.get(ctx, &first)? {
        ON_LINES.remove(ctx, &first);
        return Ok(lines);
    }
    let lines = child(ctx, folder, name)?;
    if lines != first {
        LINED_AGAIN.remove(ctx, &first);
    }
    Ok(lines)
}

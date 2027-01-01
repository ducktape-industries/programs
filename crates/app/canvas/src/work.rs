//! A canvas's file worked out anew: what a draw or a take_back makes of the file as it stands, with
//! what is said of that and what takes it back. No block runs this.
use std::fmt::Display;

use canvas_document::document::{Back, Document, Restored};
use grida::cg::color::CGColor;
use program::{Error, invalid, not_found, wrong_state};

use crate::board::Board;
use crate::seen::Seen;
use crate::steps::Reads;
use crate::{Drawing, Step, steps, told};

/// What lies under the screens of a new canvas.
const GROUND: CGColor = CGColor::from_u32(0x8A8A8AFF);

pub struct Worked {
    /// None where the canvas says what stands already.
    pub file: Option<Vec<u8>>,
    pub nodes: Vec<String>,
    pub frame: Option<String>,
    pub stands: String,
    pub faults: Vec<String>,
    pub back: Vec<u8>,
}

pub fn read(canvas: &str, file: &[u8]) -> Result<Document, Error> {
    Document::read(file, &Document::default()).map_err(|error| unread(canvas, error))
}

fn unread(canvas: &str, error: impl Display) -> Error {
    invalid(format!(
        "{canvas} is no canvas this program reads ({error}): it was left as it is"
    ))
}

pub fn cover(canvas: &str, file: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let cover = Document::cover_in(file).map_err(|error| unread(canvas, error))?;
    let written = cover.map(|cover| cover.write()).transpose();
    written.map_err(|error| unread(canvas, error))
}

pub fn look(seen: &Seen, node: Option<&str>, deep: Option<u32>) -> Result<Vec<String>, Error> {
    let node = node.map(|node| seen.find(node, &[])).transpose()?;
    Ok(told::look(seen, node.as_ref(), deep))
}

/// What `drawing` makes of a canvas, or of none where its path has no file yet. The ids of what it
/// puts down begin with `stem`, and `reads` has the other files its steps name.
pub fn draw(
    file: Option<&[u8]>,
    drawing: &Drawing,
    stem: &str,
    reads: Reads<'_>,
) -> Result<Worked, Error> {
    let begins = matches!(drawing.steps.first(), Some(Step::Frame { .. }));
    let was = match file {
        Some(file) => read(&drawing.canvas, file)?,
        None if begins => Document::begun(&format!("{stem}-canvas"), GROUND),
        None => {
            return Err(not_found(format!(
                "there is no canvas at {}: to begin one, let the first step be a frame, its first screen",
                drawing.canvas
            )));
        }
    };
    let was = Seen::of(was);
    let frames = drawing.frames.iter().flatten().map(String::as_str);
    let mut named = frames.chain(drawing.steps.iter().filter_map(Step::node));
    let scene = named.find_map(|said| was.scene(&was.find(said, &[]).ok()?).cloned());
    let scene = scene.or_else(|| was.document.scene_ids().first().cloned());
    let scene =
        scene.ok_or_else(|| invalid(format!("{} has no scene to draw on", drawing.canvas)))?;
    let mut board = Board::open(was.clone(), &scene, stem)?;
    let named = steps::draw(&mut board, drawing, reads)?;
    worked(&was, &board.seen, named)
}

/// What a canvas is once an edit is taken back, by what the edit left for that.
pub fn take_back(canvas: &str, file: &[u8], back: &[u8]) -> Result<Worked, Error> {
    let back = Back::read(back).map_err(|error| wrong_state(error.to_string()))?;
    let was = Seen::of(read(canvas, file)?);
    let restored = back.over(&was.document).map_err(wrong_state)?;
    let is = keep_positions(&was, restored)?;
    worked(&was, &is, Vec::new())
}

fn keep_positions(was: &Seen, restored: Restored) -> Result<Seen, Error> {
    let Restored {
        document,
        mut lifted,
    } = restored;
    let mut after = Seen::of(document);
    if lifted.is_empty() {
        return Ok(after);
    }
    let origin = |seen: &Seen, id: &str| {
        seen.layout(id)
            .and_then(|laid| laid.origin(id))
            .ok_or_else(|| {
                wrong_state(format!(
                    "move {id} out of the box first: its position cannot be kept on removal"
                ))
            })
    };
    lifted.sort_by_cached_key(|id| after.ancestors(id).count());
    let mut by_scene = std::collections::BTreeMap::<String, Vec<_>>::new();
    for id in lifted {
        let scene = after
            .scene(&id)
            .ok_or_else(|| wrong_state(format!("{id} has no scene")))?;
        let at = origin(was, &id)?;
        by_scene.entry(scene.clone()).or_default().push((id, at));
    }
    for (scene, children) in by_scene {
        let mut board = Board::open(after, &scene, "lift")?;
        for (id, at) in &children {
            board.lift(id, *at)?;
        }
        for (id, [x, y]) in children {
            let [left, top] = origin(&board.seen, &id)?;
            let apart = (left - x).abs().max((top - y).abs());
            if apart > crate::edges::HAIR {
                return Err(wrong_state(format!(
                    "move {id} out of the box first: the new layout moves it"
                )));
            }
        }
        after = board.seen;
    }
    Ok(after)
}

fn worked(was: &Seen, is: &Seen, named: Vec<String>) -> Result<Worked, Error> {
    let unwritten =
        |error: std::io::Error| wrong_state(format!("the canvas stays as it is: {error}"));
    let (before, after) = (&was.document, &is.document);
    let edit = before.edit_to(after);
    let told = told::changed(was, is, &edit, &named);
    let back = Back::of(before, edit).write().map_err(unwritten)?;
    let file = (before != after).then(|| after.write().map_err(unwritten));
    let file = file.transpose()?;
    let nodes = named.into_iter().filter(|id| after.nodes.contains_key(id));
    Ok(Worked {
        file,
        nodes: nodes.collect(),
        frame: told.frame,
        stands: told.stands,
        faults: told.faults,
        back,
    })
}

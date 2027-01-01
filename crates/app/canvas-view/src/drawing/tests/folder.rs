//! Every frame of a folder of canvases as the host receives it, written out so that two builds can be
//! set side by side (crates/vendor/grida/README.ducktape.md, Taking a newer Grida):
//!   CANVASES=<folder> DRAWN=<folder> cargo test --release -p canvas-view -- --ignored of_a_folder
//! writes <DRAWN>/frames, one line a frame: its canvas, id and name, where it stands, which of its
//! nodes are pictures, what it is shown without, and a number that is the same only while every part
//! drawn is the same.
//! FRAMES="<id> <id>" writes those frames' parts out whole as well, a file each.
use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use canvas_document::testing::{Stands, canvas, container, rectangle, solid};
use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;

use crate::document::Document;
use crate::drawing::{Beneath, Drawing, Pictures};

fn canvases(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            canvases(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "grida") {
            found.push(path);
        }
    }
}

/// What the host is told to draw for a frame, but for the numbers a read gives its nodes: they differ
/// from one read to the next and show nowhere.
fn parts(drawing: &Drawing) -> String {
    let (tree, styles, _) =
        view::testing::lower::<(), _>(|_| drawing.paint(1.0, None, None, &Beneath::default()));
    let mut parts = format!("{tree:?}\n{styles:?}\n");
    for key in ["\"within\", ", "\"turned\", ", "\"rest\", "] {
        let mut pieces = parts.split(key);
        let mut unnumbered = pieces.next().unwrap_or_default().to_owned();
        for piece in pieces {
            unnumbered.push_str(key);
            unnumbered.push_str(piece.trim_start_matches(|one: char| one.is_ascii_digit()));
        }
        parts = unnumbered;
    }
    parts
}

/// How many of a frame's nodes are pictures, which ones, and how many bytes those are.
fn printed(drawing: &Drawing) -> String {
    let laid = &drawing.laid;
    let prints = laid.prints.borrow();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for (id, part) in laid.pictured.iter() {
        let node = laid.scene.graph.get_node(id).unwrap();
        let name = format!("{node:?}");
        let name = name.split(['(', ' ']).next().unwrap_or_default();
        *kinds.entry(format!("{part:?} {name}")).or_default() += 1;
    }
    let prints = || { prints.values() }.flat_map(|kept| &kept.written).flatten();
    let bytes = prints().map(|written| written.file(written.reach, 1.).len());
    let bytes: usize = bytes.sum();
    let areas = prints().map(|written| written.reach.area());
    let by_size = |one: &Rectangle, other: &Rectangle| {
        (one.width * one.height).total_cmp(&(other.width * other.height))
    };
    let [wide, high] = { areas.max_by(by_size) }.map_or([0.; 2], |area| [area.width, area.height]);
    let count = prints().count();
    format!("{count} pictures of {bytes} bytes, the largest {wide:.0}x{high:.0}, {kinds:?}")
}

/// The lines of the canvas `name`, one a frame.
fn frames(document: &Document, name: &str, whole: &[&str], into: &Path) -> String {
    let pictures = Rc::new(Pictures::of(&document.pictures, true));
    let line = |frame: crate::document::Frame| {
        let drawn = Drawing::of(document, &frame.id, Rc::clone(&pictures));
        let Some(drawing) = drawn else {
            return format!("{name}\t{}\t{}\tnot drawn\n", frame.id, frame.name);
        };
        let parts = parts(&drawing);
        if whole.contains(&frame.id.as_str()) {
            let file = format!("{name}.{}", frame.id).replace('/', "~");
            fs::write(into.join(file), parts.replace("}, ", "},\n")).unwrap();
        }
        let mut number = DefaultHasher::new();
        parts.hash(&mut number);
        format!(
            "{name}\t{}\t{}\t{:?}\t{}\twithout {:?}\t{:016x}\n",
            frame.id,
            frame.name,
            drawing.area(),
            printed(&drawing),
            drawing.left_out(&Beneath::default()),
            number.finish()
        )
    };
    document.frames().into_iter().map(line).collect()
}

#[test]
#[ignore = "draws the folder of canvases CANVASES names"]
fn the_canvases_of_a_folder_are_written_out_as_drawn() {
    let from = PathBuf::from(std::env::var_os("CANVASES").expect("CANVASES: a folder of canvases"));
    let into = PathBuf::from(std::env::var_os("DRAWN").expect("DRAWN: a folder to write to"));
    let whole = std::env::var("FRAMES").unwrap_or_default();
    let whole: Vec<&str> = whole.split_whitespace().collect();
    let mut found = Vec::new();
    canvases(&from, &mut found);
    assert!(!found.is_empty(), "no .grida file in {}", from.display());
    found.sort();
    fs::create_dir_all(&into).unwrap();
    let mut lines = String::new();
    for path in found {
        let name = path.strip_prefix(&from).unwrap().display().to_string();
        lines += &match Document::read(&fs::read(&path).unwrap(), &Document::default()) {
            Ok(document) => frames(&document, &name, &whole, &into),
            Err(error) => format!("{name}\tunread: {error}\n"),
        };
    }
    fs::write(into.join("frames"), lines).unwrap();
}

#[test]
fn a_canvas_read_again_is_written_out_the_same() {
    // Nodes enough for the frame's parts to be kept apart, and one of them turned: both are keyed by
    // a number the read gave.
    let boxes = (0..30).map(|n| {
        let area = [n as f32 * 20., 0., 10. + n as f32, 10.];
        rectangle(&format!("n{n}"), area, |shape| {
            shape.fills = solid(0x808080ff);
            if n == 0 {
                shape.transform = AffineTransform::from_box_center(0., 0., 10., 10., 30.);
            }
        })
    });
    let frame = container("f", [0., 0., 600., 40.], |_| {});
    let boxes: Vec<Stands> = boxes.collect();
    let file = canvas([("s", vec![frame.with(boxes)])]).write().unwrap();
    let read = || {
        let document = Document::read(&file, &Document::default()).unwrap();
        let pictures = Rc::new(Pictures::of(&document.pictures, true));
        parts(&Drawing::of(&document, "f", pictures).unwrap())
    };
    let first = read();
    assert!(first.contains("\"within\", ") && first.contains("\"turned\", "));
    assert_eq!(first, read());
}

//! Every frame of a folder of canvases as the host receives it, written out so that two builds can be
//! set side by side (crates/vendor/grida/README.ducktape.md, Taking a newer Grida):
//!   CANVASES=<folder> DRAWN=<folder> cargo test --release -p canvas-view -- --ignored of_a_folder
//! writes <DRAWN>/frames, one line a frame: its canvas, id and name, where it stands, what it is shown
//! without, and a number that is the same only while every part drawn is the same.
//! FRAMES="<id> <id>" writes those frames' parts out whole as well, a file each.
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::document::Document;
use crate::drawing::{Drawing, Pictures};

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
    let (tree, styles, _) = view::testing::lower::<(), _>(|_| drawing.paint(1.0, None));
    let mut parts = format!("{tree:?}\n{styles:?}\n");
    for key in ["\"within\", ", "\"turned\", "] {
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

/// The lines of the canvas `name`, one a frame.
fn frames(document: &Document, name: &str, whole: &[&str], into: &Path) -> String {
    let links = document.links();
    let pictures = Rc::new(Pictures::of(document));
    let line = |frame: crate::document::Frame| {
        let mut lost = Vec::new();
        let pictures = Rc::clone(&pictures);
        let drawn = Drawing::of(document, &links, &frame.id, pictures, &mut lost);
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
            "{name}\t{}\t{}\t{:?}\tunread {}\twithout {:?}\t{:016x}\n",
            frame.id,
            frame.name,
            drawing.area(),
            lost.len(),
            drawing.left_out(),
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
    let names: Vec<String> = (0..30).map(|n| format!("n{n}")).collect();
    let mut nodes = Map::new();
    let frame = json!({"type":"container","layout_target_width":600,"layout_target_height":40});
    nodes.insert("f".to_owned(), frame);
    for (n, name) in names.iter().enumerate() {
        let mut node = json!({"type":"rectangle","layout_inset_left":n * 20,
            "layout_target_width":10 + n,"layout_target_height":10,
            "fill_paints":[{"type":"solid","active":true,"color":{"r":0.5,"g":0.5,"b":0.5,"a":1.0}}]});
        if n == 0 {
            node["rotation"] = Value::from(30);
        }
        nodes.insert(name.clone(), node);
    }
    let links = json!({"s":["f"],"f":names});
    nodes.insert("__doc_meta__".to_owned(), json!({ "links": links }));
    let file = json!({"clock":1,"scenes":["s"],"nodes":nodes}).to_string();
    let read = || {
        let document = Document::read(file.as_bytes(), &Document::default()).unwrap();
        let pictures = Rc::new(Pictures::of(&document));
        let mut lost = Vec::new();
        let drawing = Drawing::of(&document, &document.links(), "f", pictures, &mut lost);
        assert!(lost.is_empty());
        parts(&drawing.unwrap())
    };
    let first = read();
    assert!(first.contains("\"within\", ") && first.contains("\"turned\", "));
    assert_eq!(first, read());
}

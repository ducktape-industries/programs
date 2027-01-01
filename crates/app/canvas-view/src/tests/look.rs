//! What a person sees of a canvas, frame by frame, for whoever looks at one without the app
//! (/shared/tools/README.md, Looking at a canvas). Not the wasm view: this one, built for the machine
//! it runs on, so nothing is compiled or asked of a network before the first frame is drawn. The app's
//! `render::tests::look` (its dev/screens/README.md) makes the pictures of what this writes.
//!
//! It reads from standard input
//!   {"file": "<a canvas on this machine>", "frames": ["<id>", ..], "size": [390, 844],
//!    "touch": true, "told": "<file>", "to": "<file or pipe>"}
//! where no frames are every one the canvas shows. It writes into `to` the paper with each frame on
//! it, as the view's host would have it: four bytes that say how long it is, the least first,
//! then the wire's own. Last it writes into `told` which frames those were, in their order, each with
//! its size and the percent of it that it is shown at, and the id and the name of every frame of the
//! canvas. Where a frame asked for is none of those, it draws none.
//!
//! The paper is lowered by itself, not opened in a test's window, which holds all it shows to how our
//! own screens have to look. What is drawn on a canvas may look any way.
use std::io::Write;
use std::path::PathBuf;

use super::*;
use crate::saving::Held;
use crate::store::Found;

#[derive(Deserialize)]
struct Look {
    file: PathBuf,
    frames: Vec<String>,
    size: [f32; 2],
    touch: bool,
    told: PathBuf,
    to: PathBuf,
}

/// `document` on the screen, on a paper of `size`.
fn canvas(document: Document, size: [f32; 2]) -> Canvas {
    let mut held = Held::default();
    let found = Found {
        object: Some(OBJECT),
        document,
    };
    held.store.step(Input::Read(Ok(found)));
    let mut canvas = Canvas {
        path: MAIN.to_owned(),
        files: BTreeMap::from([(MAIN.to_owned(), held)]),
        // What draws this is of today, and no frame of it is drawn to ask.
        sets_letters: true,
        ..Canvas::default()
    };
    let [width, height] = size.map(px);
    canvas.stage.placed(&Bounds {
        origin: Default::default(),
        size: view::Size { width, height },
    });
    canvas
}

/// The paper with `frame` looked at on it, if the canvas has that frame to show. Under a finger a
/// frame is alone on its paper, which has no ground.
fn paper(canvas: &mut Canvas, frame: &str, touch: bool) -> Option<wire::Frame> {
    canvas.frame = Some(frame.to_owned());
    let (mut paper, held, _) = view::testing::lower(|cx| {
        if canvas.drawn.is_none() {
            canvas.lay_out(cx);
        }
        canvas.goes_to_the_frame(cx);
        if touch {
            canvas.areas.retain(|(id, _)| id == frame);
        }
        canvas.paper(cx)
    });
    let key = format!("canvas/frame:{frame}");
    let mut has_the_frame = false;
    let mut styles = wire::Interner::default();
    paper.for_each_mut(&mut |node| {
        has_the_frame |= node.key() == Some(&key);
        node.styles_mut(&mut |id| *id = styles.intern(&held[*id]));
    });
    has_the_frame.then(|| wire::Frame {
        styles: styles.unsent(),
        root: Some(paper),
        ..wire::Frame::default()
    })
}

#[test]
fn a_frame_is_alone_on_the_paper_a_finger_looks_at_it_on() {
    let mut canvas = canvas(frames(), [390., 844.]);
    let mut on_the_paper = |frame: &str| {
        let shown = paper(&mut canvas, frame, true)?.root?;
        assert_eq!(shown.key(), Some(PAPER));
        let shown = format!("{shown:?}");
        Some(["f1", "f3"].map(|frame| shown.contains(&format!("canvas/frame:{frame}"))))
    };
    assert_eq!(on_the_paper("f1"), Some([true, false]));
    assert_eq!(on_the_paper("f3"), Some([false, true]));
    assert_eq!(on_the_paper("nowhere"), None);
}

#[test]
#[ignore = "draws the canvas standard input names"]
fn look() {
    let asked: Look = serde_json::from_reader(std::io::stdin().lock()).expect("what to look at");
    let file = std::fs::read(&asked.file).unwrap();
    let mut document = Document::read(&file, &Document::default()).expect("a canvas");
    if asked.touch {
        for scene in document.scenes.values_mut() {
            scene.ground = None;
        }
    }
    let every: Vec<_> = (document.frames().into_iter())
        .map(|frame| (frame.id, frame.name))
        .collect();
    let ids = || every.iter().map(|(id, _)| id);
    let mut wanted = asked.frames;
    if wanted.is_empty() {
        wanted = ids().cloned().collect();
    }
    if !wanted.iter().all(|frame| ids().any(|id| id == frame)) {
        wanted.clear();
    }
    let mut canvas = canvas(document, asked.size);
    let mut to = std::fs::File::create(&asked.to).unwrap();
    let mut shown = Vec::new();
    for frame in wanted {
        let Some(paper) = paper(&mut canvas, &frame, asked.touch) else {
            continue;
        };
        let paper = wire::encode(&paper);
        to.write_all(&(paper.len() as u32).to_le_bytes()).unwrap();
        to.write_all(&paper).unwrap();
        let area = canvas.areas.iter().find(|(id, _)| *id == frame);
        let size = area.map(|(_, area)| area.size);
        let percent = canvas.stage.percent();
        shown.push(serde_json::json!({"id": frame, "size": size, "percent": percent}));
    }
    let told = serde_json::json!({"shown": shown, "every": every});
    std::fs::write(&asked.told, told.to_string()).unwrap();
}

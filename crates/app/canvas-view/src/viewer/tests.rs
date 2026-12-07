//! What an export draws and keeps: only the frames whose stamp the kept index lacks, an index
//! holding every frame's picture, and the pictures it no longer holds.
use base64::Engine as _;

use super::*;

fn frame(id: &str, stamp: &str) -> Frame {
    Frame {
        id: id.into(),
        name: id.into(),
        scene: "s".into(),
        stamp: stamp.into(),
    }
}

fn kept(id: &str, stamp: &str) -> Preview {
    Preview {
        id: id.into(),
        name: id.into(),
        scene: "s".into(),
        picture: Some(picture_of("plan", id)),
        stamp: stamp.into(),
    }
}

#[test]
fn a_save_draws_only_the_frames_it_changed_and_keeps_the_rest() {
    let mut exporting = Exporting {
        asked: Asked::Saved,
        clock: 5,
        frames: vec![frame("f", "1"), frame("g", "2")],
        kept: Some(Previews {
            clock: 4,
            frames: vec![kept("f", "1"), kept("g", "0"), kept("h", "3")],
        }),
        ..Exporting::default()
    };
    assert_eq!(exporting.owed(), ["g"]);
    exporting.pictures.push(("g".into(), vec![1]));
    let index = exporting.previews("plan");
    assert_eq!(index.clock, 5);
    let stamps: Vec<(&str, &str)> = (index.frames.iter())
        .map(|frame| (frame.id.as_str(), frame.stamp.as_str()))
        .collect();
    assert_eq!(stamps, [("f", "1"), ("g", "2")]);
    assert!(index.frames.iter().all(|frame| frame.picture.is_some()));
    assert_eq!(exporting.gone("plan"), [picture_of("plan", "h")]);
    assert!(exporting.changes("plan"));
}

#[test]
fn a_show_repairs_its_own_clocks_index_and_a_save_any_index_no_newer() {
    let index = Previews {
        clock: 5,
        frames: Vec::new(),
    };
    let at = |asked, clock| Exporting {
        asked,
        clock,
        ..Exporting::default()
    };
    assert!(at(Asked::Shown, 0).wanted(None));
    assert!(at(Asked::Shown, 5).wanted(Some(&index)));
    assert!(
        !at(Asked::Shown, 6).wanted(Some(&index)),
        "a newer document is its saver's to draw"
    );
    assert!(!at(Asked::Shown, 4).wanted(Some(&index)));
    assert!(at(Asked::Saved, 6).wanted(Some(&index)));
    assert!(at(Asked::Saved, 5).wanted(Some(&index)));
    assert!(!at(Asked::Saved, 4).wanted(Some(&index)));
}

#[test]
fn an_empty_index_at_the_documents_clock_owes_every_frame() {
    let mut exporting = Exporting {
        asked: Asked::Shown,
        clock: 0,
        frames: vec![frame("f", "1"), frame("g", "2")],
        ..Exporting::default()
    };
    let empty = Previews {
        clock: 0,
        frames: Vec::new(),
    };
    assert!(exporting.wanted(Some(&empty)));
    exporting.kept = Some(empty);
    assert_eq!(exporting.owed(), ["f", "g"]);
}

#[test]
fn a_complete_index_owes_nothing_and_writes_nothing() {
    let mut exporting = Exporting {
        asked: Asked::Shown,
        clock: 3,
        frames: vec![frame("f", "1")],
        ..Exporting::default()
    };
    let index = exporting.previews("plan");
    exporting.kept = Some(Previews {
        clock: 3,
        frames: vec![kept("f", "1")],
    });
    assert!(index.frames.iter().all(|frame| frame.picture.is_none()));
    assert!(exporting.wanted(exporting.kept.as_ref()));
    assert!(exporting.owed().is_empty());
    assert!(!exporting.changes("plan"));
}

#[test]
fn the_viewer_page_joins_its_rooms_socket() {
    let page = page("plan");
    let html = page.strip_prefix("data:text/html;base64,").unwrap();
    let html = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(html)
            .unwrap(),
    )
    .unwrap();
    assert!(html.contains(&format!("\"{VIEWS}plan\"")));
}

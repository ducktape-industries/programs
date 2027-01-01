//! A frame laid out and asked what stands where.
use canvas_document::file::picture_called;
use canvas_document::testing::{Stands, canvas, container, pictured, rectangle, text};
use grida::cg::types::{Axis, LayoutMode};
use grida::math2::rect::Rectangle;

use super::*;
use crate::document;

mod folder;

fn drawn(frame: Stands) -> Drawing {
    let id = frame.id.clone();
    let document = canvas([("s", vec![frame])]);
    let pictures = Rc::new(Pictures::of(&document.pictures, true));
    Drawing::of(&document, &id, pictures).unwrap()
}

/// A frame at 1000, 0 with a card that cuts what hangs over its edge, and a box over the card.
fn cards(cuts: bool) -> Drawing {
    let hangs = rectangle("hangs", [50., 50., 200., 20.], |_| {});
    let card = container("card", [10., 10., 100., 100.], |card| card.clip = cuts);
    let over = rectangle("over", [0., 0., 30., 30.], |_| {});
    let frame = container("f", [1000., 0., 400., 300.], |_| {});
    drawn(frame.with([card.with([hangs]), over]))
}

#[test]
fn what_stands_under_a_point_is_told_the_topmost_first_and_nothing_a_card_cuts_off() {
    let cut = cards(true);
    assert_eq!(cut.hits([1015., 15.]), ["over", "card", "f"]);
    assert_eq!(cut.hits([1065., 65.]), ["hangs", "card", "f"]);
    assert_eq!(cut.hits([1200., 65.]), ["f"]);
    assert_eq!(cards(false).hits([1200., 65.]), ["hangs", "f"]);
    assert_eq!(cut.hits([15., 15.]), Vec::<String>::new());
}

#[test]
fn a_few_nodes_that_stand_together_are_a_part_of_their_own() {
    let parts = |rows: usize| {
        let cards = (0..4).map(|card| {
            let rows = (0..rows).map(|row| {
                let area = [10., 10. + row as f32 * 30., 180., 20.];
                rectangle(&format!("row-{card}-{row}"), area, |_| {})
            });
            let area = [card as f32 * 220., 0., 200., 300.];
            container(&format!("card-{card}"), area, |_| {}).with(rows.collect::<Vec<_>>())
        });
        let frame = container("f", [0., 0., 900., 300.], |_| {});
        drawn(frame.with(cards.collect::<Vec<_>>()))
            .laid
            .parts
            .len()
    };
    // The frame alone, and then each of its four cards too.
    assert_eq!([parts(1), parts(3)], [1, 5]);
}

#[test]
fn a_frame_moved_whole_says_where_its_nodes_are_now() {
    let still = cards(true);
    let moved = still.moved([-1000., 5.]);
    assert_eq!(moved.key(), still.key(), "it is not read again");
    assert_eq!(moved.area().unwrap().at, [0., 5.]);
    assert_eq!(moved.origin("card"), Some([10., 15.]));
    assert_eq!(moved.hits([65., 70.]), ["hangs", "card", "f"]);
    let all = Rectangle {
        x: 0.,
        y: 0.,
        width: 5.,
        height: 5.,
    };
    assert_eq!(moved.within(all), ["f"]);
}

/// Three frames, each with a box in it that stands at `across`.
fn three(across: [f32; 3]) -> Rc<Document> {
    let frames = ["one", "two", "three"].into_iter().zip(across);
    let frames = frames.map(|(id, across)| {
        let stands = rectangle(&format!("box of {id}"), [across, 0., 9., 9.], |_| {});
        container(id, [0., 0., 400., 300.], |_| {}).with([stands])
    });
    Rc::new(canvas([("s", frames.collect())]))
}

#[test]
fn a_document_that_goes_on_is_drawn_anew_only_where_it_is_another() {
    let mut drawn = Drawn::of(three([0., 0., 0.]), true);
    let keys =
        |drawn: &mut Drawn| ["one", "two", "three"].map(|id| drawn.frame(id).map(Drawing::key));
    let was = keys(&mut drawn);
    let mut drawn = drawn.goes_on(three([0., 5., 0.]), true);
    let is = keys(&mut drawn);
    assert_eq!([is[0], is[2]], [was[0], was[2]]);
    assert_ne!(is[1], was[1]);
    let moved = drawn.frame("two").unwrap().bounds("box of two").unwrap();
    assert_eq!(moved.x, 5.);

    // One taken out of its frame, and one put in another.
    let mut taken = Document::clone(&drawn.document);
    taken.nodes.remove("box of one");
    taken.relink([("one".to_owned(), None)]);
    canvas_document::testing::put(
        &mut taken,
        "two",
        [rectangle("new", [0., 0., 9., 9.], |_| {})],
    );
    let mut drawn = drawn.goes_on(Rc::new(taken), true);
    let last = keys(&mut drawn);
    assert!(last[0] != is[0] && last[1] != is[1] && last[2] == is[2]);
    assert!(!drawn.frame("one").unwrap().holds("box of one"));
    assert!(drawn.frame("two").unwrap().holds("new"));
}

#[test]
fn a_frame_put_in_another_is_not_found_where_it_stood() {
    let mut drawn = Drawn::of(three([0., 0., 0.]), true);
    for id in ["one", "two", "three"] {
        drawn.frame(id);
    }
    let mut moved = Document::clone(&drawn.document);
    let ids = |ids: &[&str]| Some(ids.iter().map(|id| (*id).to_owned()).collect());
    moved.relink([
        ("s".to_owned(), ids(&["one", "three"])),
        ("one".to_owned(), ids(&["box of one", "two"])),
    ]);
    let mut drawn = drawn.goes_on(Rc::new(moved), true);
    assert!(drawn.frame("one").unwrap().holds("two"));
    let holds_it = |drawing: &&Drawing| drawing.holds("box of two");
    assert_eq!(drawn.drawings().filter(holds_it).count(), 1);
}

#[test]
fn another_picture_under_the_same_name_is_drawn_and_one_more_changes_nothing() {
    let painted = |pictures: &[(&str, &[u8])]| {
        let sky = pictured("sun", [0., 0., 9., 9.], picture_called("sky"));
        let frame = container("one", [0., 0., 400., 300.], |_| {});
        let mut document = canvas([("s", vec![frame.with([sky])])]);
        let pictures = pictures.iter().map(|(name, bytes)| {
            let picture = document::Picture {
                ext: "png".to_owned(),
                bytes: Arc::from(*bytes),
            };
            ((*name).to_owned(), picture)
        });
        document.pictures = pictures.collect();
        Rc::new(document)
    };
    let shown = |drawn: &mut Drawn| {
        let drawing = drawn.frame("one").unwrap();
        drawing.paint(1., None, None, &Beneath::default());
        drawing.key()
    };
    let mut drawn = Drawn::of(painted(&[("sky", b"day")]), true);
    let day = shown(&mut drawn);
    let mut drawn = drawn.goes_on(painted(&[("sky", b"day"), ("sea", b"calm")]), true);
    assert_eq!(shown(&mut drawn), day);
    let mut drawn = drawn.goes_on(painted(&[("sky", b"night")]), true);
    let night = shown(&mut drawn);
    assert_ne!(night, day);
    let mut drawn = drawn.goes_on(painted(&[]), true);
    let gone = shown(&mut drawn);
    assert_ne!(gone, night);
    let mut drawn = drawn.goes_on(painted(&[("sky", b"day")]), true);
    assert_ne!(shown(&mut drawn), gone);
}

#[test]
fn a_text_is_as_long_as_its_words_and_a_column_as_tall_as_what_stands_in_it() {
    let column = |words: &str| {
        let column = container("f", [0., 0., 100., 0.], |column| {
            column.layout_dimensions.layout_target_height = None;
            column.layout_container.layout_mode = LayoutMode::Flex;
            column.layout_container.layout_direction = Axis::Vertical;
        });
        let words = text("t", [0., 0.], words, |words| {
            words.text_style.font_size = 10.;
            words.width = Some(100.);
        });
        drawn(column.with([words, rectangle("r", [0., 0., 20., 30.], |_| {})]))
    };
    let tall = |drawing: &Drawing| drawing.area().unwrap().size[1];
    let one = tall(&column("Short"));
    let more = tall(&column(
        "Words enough that they fill a second line, and a third",
    ));
    assert!(one > 30. && more > one, "{one} {more}");
}

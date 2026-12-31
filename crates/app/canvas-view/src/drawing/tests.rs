//! A frame laid out and asked what stands where.
use canvas_document::testing::{Stands, canvas, container, rectangle, text};
use grida::cg::types::{Axis, LayoutMode};
use grida::math2::rect::Rectangle;

use super::*;

mod folder;

fn drawn(frame: Stands) -> Drawing {
    let id = frame.id.clone();
    let document = canvas([("s", vec![frame])]);
    let pictures = Rc::new(Pictures::of(&document));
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

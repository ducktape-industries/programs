//! What two drew on one canvas at once, whichever of them is saved first: both stand in one tree,
//! and nothing drawn is on no page.
use super::*;

/// A canvas of these scenes, whose shapes stand in one another as `links` says.
fn drawn(scenes: &[&'static str], links: &[(&str, &[&str])]) -> Document {
    fn under(links: &[(&str, &[&str])], id: &str) -> Vec<Stands> {
        let children = links.iter().filter(|(parent, _)| *parent == id);
        let children = children.flat_map(|(_, children)| children.iter());
        children
            .map(|child| frame(child).with(under(links, child)))
            .collect()
    }
    canvas(scenes.iter().map(|id| (*id, under(links, id))))
}

fn laid_over(now: &Document, page: &Document, drawn_on: &Document) -> Document {
    let edit = drawn_on.edit_to(page);
    let saved = now.laid(&edit);
    assert!(saved.holds(&edit), "sent twice, it changes nothing more");
    saved
}

#[test]
fn shapes_two_drew_at_once_are_both_on_the_canvas() {
    let before = drawn(&["s"], &[("s", &["f"]), ("f", &["a"])]);
    let hers = drawn(&["s"], &[("s", &["f"]), ("f", &["a", "h"])]);
    let his = drawn(&["s"], &[("s", &["f"]), ("f", &["a", "i"])]);
    let saved = laid_over(&hers, &his, &before);
    assert_eq!(saved.children("f"), ["a", "h", "i"]);
    assert!(saved.nodes.contains_key("h") & saved.nodes.contains_key("i"));
    assert_eq!(
        laid_over(&his, &hers, &before).children("f"),
        ["a", "i", "h"]
    );
}

#[test]
fn a_shape_moved_while_another_was_drawn_stays_where_it_was_moved() {
    let before = drawn(&["s"], &[("s", &["f", "g"]), ("f", &["a"])]);
    let moved = drawn(&["s"], &[("s", &["f", "g"]), ("g", &["a"])]);
    let drew = drawn(&["s"], &[("s", &["f", "g"]), ("f", &["a", "b"])]);
    let both = drawn(&["s"], &[("s", &["f", "g"]), ("f", &["b"]), ("g", &["a"])]);
    assert_eq!(laid_over(&moved, &drew, &before), both);
    assert_eq!(laid_over(&drew, &moved, &before), both);
}

#[test]
fn shapes_put_in_another_order_hold_the_one_drawn_meanwhile() {
    let before = drawn(&["s"], &[("s", &["a", "b"])]);
    let turned = drawn(&["s"], &[("s", &["b", "a"])]);
    let drew = drawn(&["s"], &[("s", &["a", "b", "c"])]);
    assert_eq!(
        laid_over(&drew, &turned, &before).children("s"),
        ["b", "c", "a"]
    );
    assert_eq!(
        laid_over(&turned, &drew, &before).children("s"),
        ["a", "b", "c"]
    );
}

#[test]
fn pages_and_pictures_two_added_at_once_are_all_kept() {
    let before = drawn(&["s"], &[]);
    let with = |page: &'static str| {
        let mut with = drawn(&["s", page], &[]);
        let picture = keep_picture(&mut with.pictures, "png", page.as_bytes());
        (with, picture)
    };
    let ((hers, her_picture), (his, his_picture)) = (with("h"), with("i"));
    let saved = laid_over(&hers, &his, &before);
    assert_eq!(saved.scene_ids(), ["s", "h", "i"]);
    for (picture, page) in [(her_picture, "h"), (his_picture, "i")] {
        assert_eq!(&*saved.picture(&picture).unwrap().bytes, page.as_bytes());
    }
}

#[test]
fn a_shape_drawn_in_a_frame_removed_meanwhile_stays_on_the_canvas() {
    let before = drawn(&["s"], &[("s", &["f"]), ("f", &["a"])]);
    let removed = drawn(&["s"], &[]);
    let drew = drawn(&["s"], &[("s", &["f"]), ("f", &["a", "b"])]);
    let kept = drawn(&["s"], &[("s", &["b"])]);
    assert_eq!(laid_over(&removed, &drew, &before), kept);
    assert_eq!(laid_over(&drew, &removed, &before), kept);
}

#[test]
fn a_shape_changed_after_another_removed_it_does_not_come_back() {
    let before = drawn(&["s"], &[("s", &["a", "b"])]);
    let removed = drawn(&["s"], &[("s", &["b"])]);
    let mut changed = before.clone();
    changed.nodes.insert("a".to_owned(), shape("a", 9.).node);
    assert_eq!(laid_over(&removed, &changed, &before), removed);
}

#[test]
fn what_two_changed_of_one_shape_is_both_on_it() {
    let before = canvas([("s", vec![shape("a", 1.)])]);
    let moved = canvas([("s", vec![shape("a", 9.)])]);
    let faded = |x: f32| {
        let faded = rectangle("a", [x, 0., 10., 10.], |shape| shape.opacity = 0.5);
        canvas([("s", vec![faded.called("Hers").locked()])])
    };
    assert_eq!(laid_over(&moved, &faded(1.), &before), faded(9.));
    assert_eq!(laid_over(&faded(1.), &moved, &before), faded(9.));
}

#[test]
fn two_shapes_put_into_each_other_are_one_tree() {
    let before = drawn(&["s"], &[("s", &["x", "y"])]);
    let y_into_x = drawn(&["s"], &[("s", &["x"]), ("x", &["y"])]);
    let x_into_y = drawn(&["s"], &[("s", &["y"]), ("y", &["x"])]);
    assert_eq!(laid_over(&x_into_y, &y_into_x, &before), y_into_x);
    assert_eq!(laid_over(&y_into_x, &x_into_y, &before), x_into_y);
}

#[test]
fn a_page_takes_out_what_it_was_shown_of_the_others() {
    let before = drawn(&["s"], &[("s", &["a"])]);
    let hers = drawn(&["s"], &[("s", &["a", "h"])]);
    assert_eq!(laid_over(&hers, &before, &hers), before);
}

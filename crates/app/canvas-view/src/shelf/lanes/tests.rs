use files_trait::BlobId;

use super::*;

fn canvases(names: &[&str]) -> Vec<Line> {
    let lines = names.iter().map(|name| {
        let canvas = Listed {
            path: format!("/shared/{name}.grida"),
            file: BlobId::Sha256([0; 32]),
            changed: None,
        };
        Line::of(&Rc::new(canvas), "")
    });
    lines.collect()
}

fn path(name: &str) -> String {
    format!("/shared/{name}.grida")
}

fn gallery(names: &[&str], columns: usize) -> Lanes {
    let mut lanes = Lanes::default();
    lanes.lay(vec![(Part::Whole, canvases(names))], columns);
    lanes
}

const SEVEN: [&str; 7] = ["a", "b", "c", "d", "e", "f", "g"];

#[test]
fn lines_stand_beside_each_other_under_the_heads_of_their_parts() {
    let mut lanes = Lanes::default();
    let parts = vec![
        (Part::Whole, canvases(&["all"])),
        (Part::Recent, canvases(&["a", "b", "c"])),
        (Part::Folders, Vec::new()),
    ];
    lanes.lay(parts, 2);
    let laid = [
        Lane::Lines(0..1),
        Lane::Head(Part::Recent),
        Lane::Lines(1..3),
        Lane::Lines(3..4),
    ];
    assert_eq!(lanes.lanes, laid, "a part with nothing in it has no head");
}

#[test]
fn whoever_looks_at_a_card_sees_it_still_once_others_stand_beside_each_other() {
    let mut lanes = gallery(&SEVEN, 2);
    lanes.drawn.scroll_to(ListOffset {
        item_ix: 2,
        offset_in_item: px(10.),
    });
    lanes.lay(vec![(Part::Whole, canvases(&SEVEN))], 3);
    assert_eq!(lanes.drawn.logical_scroll_top().item_ix, 1, "e is in def");
}

#[test]
fn a_card_that_comes_leaves_the_gallery_where_it_was_scrolled_to() {
    let mut lanes = gallery(&SEVEN, 2);
    let at = ListOffset {
        item_ix: 2,
        offset_in_item: px(10.),
    };
    lanes.drawn.scroll_to(at);
    let more = canvases(&["new", "a", "b", "c", "d", "e", "f", "g"]);
    lanes.lay(vec![(Part::Whole, more)], 2);
    let top = lanes.drawn.logical_scroll_top();
    assert_eq!((top.item_ix, top.offset_in_item), (2, px(10.)));
}

#[test]
fn the_keys_stay_on_the_line_they_are_on_and_go_to_its_place_once_it_is_gone() {
    let mut lanes = gallery(&["a", "b", "c"], 1);
    lanes.walk_to(1);
    lanes.lay(vec![(Part::Whole, canvases(&["new", "a", "b", "c"]))], 1);
    assert_eq!(lanes.stands_at(), 2);
    assert!(lanes.is_lit(2));
    lanes.lay(vec![(Part::Whole, canvases(&["new", "a"]))], 1);
    assert_eq!(lanes.stands_at(), 1, "the last there is");
    assert!(!lanes.has_its_stand());
}

#[test]
fn another_list_begins_at_its_top_unless_the_keys_were_sent_to_a_line() {
    let mut lanes = gallery(&SEVEN, 1);
    lanes.walk_to(5);
    lanes.start_over();
    lanes.lay(vec![(Part::Whole, canvases(&SEVEN))], 1);
    assert_eq!(lanes.stands_at(), 0);
    lanes.stand_on(path("d"));
    lanes.start_over();
    lanes.lay(vec![(Part::Whole, canvases(&SEVEN))], 1);
    assert_eq!(lanes.stands_at(), 3);
}

#[test]
fn only_the_canvases_in_sight_are_told() {
    let mut lanes = gallery(&SEVEN, 2);
    assert!(lanes.in_sight().is_empty(), "nobody said what is in sight");
    assert!(lanes.sees(1..3));
    assert!(!lanes.sees(1..3));
    let told: Vec<String> = lanes
        .in_sight()
        .iter()
        .map(|one| one.path.clone())
        .collect();
    assert_eq!(told, ["c", "d", "e", "f"].map(path));
    lanes.start_over();
    lanes.lay(vec![(Part::Whole, canvases(&["a", "b", "c"]))], 2);
    assert_eq!(lanes.in_sight().len(), 3, "as many lanes, from the top");
}

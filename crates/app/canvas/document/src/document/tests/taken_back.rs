//! What one edit did, taken back from a canvas that others went on with.
use super::*;
use crate::testing::solid;

const RED: u32 = 0xff0000ff;
const GREEN: u32 = 0x00ff00ff;
const BLUE: u32 = 0x0000ffff;

/// A box `y` from the top, in this colour.
fn at(id: &str, y: f32, color: u32) -> Stands {
    rectangle(id, [0., y, 10., 10.], |shape| shape.fills = solid(color))
}

fn high(height: f32) -> Stands {
    container("f", [0., 0., 100., height], |_| {})
}

fn before() -> Document {
    let boxes = [at("a", 10., RED), at("b", 50., RED)];
    canvas([("s", vec![high(100.).with(boxes)])])
}

/// `document` with these nodes as they are here and `under` standing in `f`, the others gone.
fn with(document: &Document, sets: impl IntoIterator<Item = Stands>, under: &[&str]) -> Document {
    let mut with = document.clone();
    for Stands { id, node, .. } in sets {
        with.nodes.insert(id, node);
    }
    let children = under.iter().map(|id| (*id).to_owned()).collect();
    with.relink([("f".to_owned(), Some(children))]);
    with.nodes
        .retain(|id, _| id == "f" || under.contains(&id.as_str()));
    with
}

fn taken_back([before, after]: [&Document; 2], now: &Document) -> Document {
    let kept = Back::of(before, before.edit_to(after)).write().unwrap();
    let restored = Back::read(&kept).unwrap().over(now).unwrap();
    assert!(restored.lifted.is_empty());
    restored.document
}

#[test]
fn an_edit_nobody_went_on_with_leaves_nothing_behind() {
    let before = before();
    let sets = [at("c", 30., RED), at("b", 90., RED)];
    let after = with(&before, sets, &["a", "c", "b"]);
    assert_eq!(taken_back([&before, &after], &after), before);
    let gone = with(&before, [high(60.)], &["b"]);
    assert_eq!(taken_back([&before, &gone], &gone), before);
}

#[test]
fn a_picture_the_canvas_let_go_of_since_comes_back_with_what_it_filled() {
    let mut before = canvas([("s", vec![high(100.)])]);
    let picture = keep_picture(&mut before.pictures, "png", b"a picture");
    let shown = crate::testing::pictured("a", [0., 0., 10., 10.], picture.clone());
    let before = with(&before, [shown], &["a"]);
    let after = with(&before, [], &[]);
    let now = Document::read(&after.write().unwrap(), &Document::default()).unwrap();
    assert!(now.pictures.is_empty());
    let back = taken_back([&before, &after], &now);
    assert_eq!(back, before);
    assert_eq!(&*back.picture(&picture).unwrap().bytes, b"a picture");
}

#[test]
fn what_others_set_since_stays_and_the_rest_goes_back() {
    let before = before();
    let mine = with(&before, [at("a", 40., BLUE)], &["a", "b"]);
    let theirs = with(&mine, [at("a", 40., GREEN)], &["a", "b"]);
    let is = with(&before, [at("a", 10., GREEN)], &["a", "b"]);
    assert_eq!(taken_back([&before, &mine], &theirs), is);
}

#[test]
fn what_others_added_since_stays_where_it_is() {
    let before = before();
    let mine = with(&before, [words("c", "c")], &["a", "c", "b"]);
    let theirs = with(&mine, [words("d", "d")], &["a", "c", "d", "b"]);
    let is = with(&before, [words("d", "d")], &["a", "d", "b"]);
    assert_eq!(taken_back([&before, &mine], &theirs), is);
    let mine = with(&before, [], &["b"]);
    let theirs = with(&mine, [words("d", "d")], &["b", "d"]);
    let is = with(&before, [words("d", "d")], &["a", "b", "d"]);
    assert_eq!(taken_back([&before, &mine], &theirs), is);
}

#[test]
fn what_others_took_out_since_does_not_come_back() {
    let before = before();
    let mine = with(&before, [at("b", 90., RED)], &["a", "b"]);
    let theirs = with(&mine, [], &["a"]);
    assert_eq!(taken_back([&before, &mine], &theirs), theirs);
}

#[test]
fn an_earlier_edit_is_taken_back_from_under_a_later_one() {
    let before = before();
    let first = with(&before, [at("b", 90., RED)], &["a", "b"]);
    let second = with(&first, [words("c", "c")], &["a", "b", "c"]);
    let after = taken_back([&before, &first], &second);
    assert_eq!(after, with(&before, [words("c", "c")], &["a", "b", "c"]));
    assert_eq!(taken_back([&first, &second], &after), before);
}

#[test]
fn a_later_reorder_survives_removing_a_button_or_putting_one_back() {
    let before = before();
    let added = with(&before, [words("c", "c")], &["a", "c", "b"]);
    let theirs = with(&added, [], &["c", "b", "a"]);
    let kept = with(&before, [], &["b", "a"]);
    assert_eq!(taken_back([&before, &added], &theirs), kept);
    let restored = taken_back([&added, &before], &kept);
    assert_eq!(restored.children("f"), ["b", "a", "c"]);
}

#[test]
fn only_what_the_edit_reordered_goes_back() {
    let sets = [words("c", "c"), words("d", "d")];
    let first = with(&before(), sets, &["a", "b", "c", "d"]);
    let mine = with(&first, [], &["b", "a", "c", "d"]);
    let theirs = with(&mine, [], &["b", "a", "d", "c"]);
    assert_eq!(
        taken_back([&first, &mine], &theirs).children("f"),
        ["a", "b", "d", "c"]
    );
    let mine = with(&first, [], &["c", "a", "b", "d"]);
    let theirs = with(&mine, [], &["c", "b", "a", "d"]);
    assert_eq!(taken_back([&first, &mine], &theirs), theirs);
}

fn under(parent: &str, x: f32, y: f32) -> Document {
    let item = rectangle("item", [x, y, 10., 10.], |_| {});
    let frames = ["a", "b", "c"].map(|id| {
        let item = (id == parent).then(|| item.clone());
        frame(id).with(item)
    });
    canvas([("s", frames.to_vec())])
}

#[test]
fn a_parent_and_the_position_in_it_go_back_together_or_not_at_all() {
    let first = under("a", 4., 8.);
    let mine = under("b", 20., 30.);
    assert_eq!(taken_back([&first, &mine], &mine), first);
    for theirs in [
        under("c", 20., 30.),
        under("c", 20., 40.),
        under("b", 10., 30.),
    ] {
        assert_eq!(taken_back([&first, &mine], &theirs), theirs);
    }
    let mine = under("b", 4., 8.);
    let theirs = under("c", 4., 8.);
    assert_eq!(taken_back([&first, &mine], &theirs), theirs);
    let mine = under("a", 4., 20.);
    let theirs = under("c", 4., 20.);
    assert_eq!(taken_back([&first, &mine], &theirs), theirs);
}

#[test]
fn an_old_parent_that_is_now_inside_the_child_does_not_make_a_loop() {
    let first = under("a", 4., 8.);
    let mine = under("b", 4., 8.);
    let mut theirs = mine.clone();
    theirs.relink([
        ("s".into(), Some(vec!["b".into(), "c".into()])),
        ("item".into(), Some(vec!["a".into()])),
    ]);
    assert!(
        Back::of(&first, first.edit_to(&mine))
            .over(&theirs)
            .is_err()
    );
}

#[test]
fn a_node_may_be_named_like_the_scene_that_holds_it_for_undo_or_copy() {
    let ids = ["taken out", "taken back", "taken back_"];
    let before = canvas([("s", ids.map(|id| at(id, 10., RED)).to_vec())]);
    let after = canvas([("s", Vec::new())]);
    assert_eq!(taken_back([&before, &after], &after), before);
    let copied = before.taken_out(&[("taken out", [0., 0.])]);
    let read = Document::read(&copied.write().unwrap(), &Document::default()).unwrap();
    assert_eq!(read, copied);
}

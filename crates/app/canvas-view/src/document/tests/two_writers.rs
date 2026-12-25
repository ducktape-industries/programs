//! What two drew on one canvas at once, whichever of them is saved first: both stand in one tree,
//! and nothing drawn is on no page.
use super::*;

fn canvas(links: Value, pages: &[&str]) -> Document {
    let mut nodes = json!({"__doc_meta__": {"type": "__doc_meta__", "links": links}});
    let children = links.as_object().unwrap().values();
    let children = children.flat_map(|ids| ids.as_array().unwrap());
    let shapes = children.map(|id| id.as_str().unwrap());
    for id in shapes.chain(pages.iter().copied()) {
        nodes[id] = json!({"type": "rect"});
    }
    document(nodes, pages)
}

fn laid_over(now: &Document, page: &Document, drawn_on: &Document) -> Document {
    let pushed = drawn_on.diff_to(page);
    let seen = [drawn_on.drawn()];
    let saved = now.applied(&now.laid(&pushed, &seen));
    let again = saved.laid(&pushed, &seen);
    assert!(saved.holds(&again), "sent twice, it changes nothing more");
    saved
}

fn meta(document: &Document) -> Value {
    serde_json::from_str(document.nodes[META].text()).unwrap()
}

#[test]
fn shapes_two_drew_at_once_are_both_on_the_canvas() {
    let before = canvas(json!({"s": ["f"], "f": ["a"]}), &["s"]);
    let hers = canvas(json!({"s": ["f"], "f": ["a", "h"]}), &["s"]);
    let his = canvas(json!({"s": ["f"], "f": ["a", "i"]}), &["s"]);
    let saved = laid_over(&hers, &his, &before);
    assert_eq!(
        meta(&saved)["links"],
        json!({"s": ["f"], "f": ["a", "h", "i"]})
    );
    assert!(saved.nodes.contains_key("h") & saved.nodes.contains_key("i"));
    let saved = laid_over(&his, &hers, &before);
    assert_eq!(
        meta(&saved)["links"],
        json!({"s": ["f"], "f": ["a", "i", "h"]})
    );
}

#[test]
fn a_shape_moved_while_another_was_drawn_stays_where_it_was_moved() {
    let before = canvas(json!({"s": ["f", "g"], "f": ["a"], "g": []}), &["s"]);
    let moved = canvas(json!({"s": ["f", "g"], "f": [], "g": ["a"]}), &["s"]);
    let drew = canvas(json!({"s": ["f", "g"], "f": ["a", "b"], "g": []}), &["s"]);
    let both = json!({"s": ["f", "g"], "f": ["b"], "g": ["a"]});
    assert_eq!(meta(&laid_over(&moved, &drew, &before))["links"], both);
    assert_eq!(meta(&laid_over(&drew, &moved, &before))["links"], both);
}

#[test]
fn shapes_put_in_another_order_hold_the_one_drawn_meanwhile() {
    let before = canvas(json!({"s": ["a", "b"]}), &["s"]);
    let turned = canvas(json!({"s": ["b", "a"]}), &["s"]);
    let drew = canvas(json!({"s": ["a", "b", "c"]}), &["s"]);
    let links = |document: &Document| meta(document)["links"].clone();
    let both = json!({"s": ["b", "c", "a"]});
    assert_eq!(links(&laid_over(&drew, &turned, &before)), both);
    let both = json!({"s": ["a", "b", "c"]});
    assert_eq!(links(&laid_over(&turned, &drew, &before)), both);
}

#[test]
fn pages_and_images_two_added_at_once_are_all_kept() {
    let with = |page: Option<&str>, image: Option<&str>| {
        let mut nodes = json!({"s": {"type": "scene"}});
        let mut links = json!({"s": []});
        let mut images = json!({});
        if let Some(page) = page {
            nodes[page] = json!({"type": "scene"});
            links[page] = json!([]);
        }
        if let Some(image) = image {
            images[image] = json!({"url": image});
        }
        nodes[META] = json!({"type": META, "links": links, "images": images});
        document(nodes, &["s"].into_iter().chain(page).collect::<Vec<_>>())
    };
    let before = with(None, None);
    let hers = with(Some("h"), Some("her.png"));
    let his = with(Some("i"), Some("his.png"));
    let saved = laid_over(&hers, &his, &before);
    assert_eq!(saved.scenes, ["s", "h", "i"]);
    assert_eq!(
        meta(&saved)["images"],
        json!({"her.png": {"url": "her.png"}, "his.png": {"url": "his.png"}})
    );
    assert_eq!(meta(&saved)["links"], json!({"s": [], "h": [], "i": []}));
}

#[test]
fn a_shape_drawn_in_a_frame_removed_meanwhile_stays_on_the_canvas() {
    let before = canvas(json!({"s": ["f"], "f": ["a"]}), &["s"]);
    let removed = canvas(json!({"s": []}), &["s"]);
    let drew = canvas(json!({"s": ["f"], "f": ["a", "b"]}), &["s"]);
    for saved in [
        laid_over(&removed, &drew, &before),
        laid_over(&drew, &removed, &before),
    ] {
        assert_eq!(meta(&saved)["links"], json!({"s": ["b"]}));
        assert!(!saved.nodes.contains_key("f") & saved.nodes.contains_key("b"));
    }
}

#[test]
fn a_shape_changed_after_another_removed_it_does_not_come_back() {
    let before = canvas(json!({"s": ["a", "b"]}), &["s"]);
    let removed = canvas(json!({"s": ["b"]}), &["s"]);
    let mut changed = before.clone();
    let wide = Node::of(&json!({"type": "rect", "width": 9})).unwrap();
    changed.nodes.insert("a".to_owned(), wide);
    assert_eq!(laid_over(&removed, &changed, &before), removed);
}

#[test]
fn two_shapes_put_into_each_other_are_one_tree() {
    let before = canvas(json!({"s": ["x", "y"], "x": [], "y": []}), &["s"]);
    let y_into_x = canvas(json!({"s": ["x"], "x": ["y"], "y": []}), &["s"]);
    let x_into_y = canvas(json!({"s": ["y"], "y": ["x"], "x": []}), &["s"]);
    assert_eq!(laid_over(&x_into_y, &y_into_x, &before), y_into_x);
    assert_eq!(laid_over(&y_into_x, &x_into_y, &before), x_into_y);
}

#[test]
fn a_page_takes_out_what_it_was_shown_of_the_others() {
    let before = canvas(json!({"s": ["a"]}), &["s"]);
    let hers = canvas(json!({"s": ["a", "h"]}), &["s"]);
    let pushed = hers.diff_to(&before);
    let laid = hers.laid(&pushed, &[before.drawn(), hers.drawn()]);
    assert_eq!(laid, pushed);
    assert_eq!(hers.applied(&laid), before);
}

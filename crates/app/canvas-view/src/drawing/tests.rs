//! A frame read, laid out and asked what stands where; and each kind of node a canvas has, written
//! as a file keeps it and read again.
use grida::math2::rect::Rectangle;
use serde_json::{Value, json};

use super::*;
use crate::document::{self, Document};

mod folder;

/// Nodes as real canvases have them: every kind, and every field with each kind of value it takes.
const NODES: &str = include_str!("tests/nodes.json");

fn sampled() -> Vec<(String, document::Node)> {
    let nodes: Vec<Value> = serde_json::from_str(NODES).unwrap();
    let named = |node: &Value| (node["name"].as_str().unwrap().to_owned(), node.clone());
    let nodes = nodes.iter().map(named);
    nodes
        .map(|(name, node)| (name, document::Node::of(&node).unwrap()))
        .collect()
}

#[test]
fn a_node_nobody_edited_is_written_as_its_file_has_it() {
    for (name, kept) in sampled() {
        let read = read::record(&kept).unwrap_or_else(|| panic!("unread: {}", kept.text()));
        let written = write::over(Some(&kept), "n", &name, &read).unwrap();
        assert_eq!(written.text(), kept.text());
    }
}

#[test]
fn styles_are_a_field_of_the_text_not_a_word_in_the_node() {
    let file = br#"{"clock":0,"scenes":[],"nodes":{
        "box":{"type":"rectangle","name":"styled_runs"},
        "label":{"type":"tspan","text":"ab","styled_\u0072uns":[
            {"start":0,"end":1,"style":{"font_size":12}},
            {"start":1,"end":2,"style":{"font_size":24}}
        ]}
    }}"#;
    let document = Document::read(file, &Document::default()).unwrap();
    assert!(read::record(&document.nodes["box"]).is_some());
    let Some(Node::AttributedText(label)) = read::record(&document.nodes["label"]) else {
        panic!("the label lost its two styles");
    };
    assert_eq!(label.attributed_string.runs.len(), 2);
}

/// `kept` with its places to a thousandth, which is as near as they are written.
fn placed_to_a_thousandth(kept: &document::Node) -> document::Node {
    let mut fields = kept.fields();
    for (key, value) in &mut fields {
        let is_a_place = key.starts_with("layout_") || key == "rotation";
        if let Some(place) = value.as_f64().filter(|_| is_a_place) {
            *value = json!((place * 1000.).round() / 1000.);
        }
    }
    document::Node::of(&Value::Object(fields)).unwrap()
}

#[test]
fn a_node_written_anew_reads_as_the_same() {
    let mut others = Vec::new();
    for (name, kept) in sampled() {
        let kept = placed_to_a_thousandth(&kept);
        let read = read::record(&kept).unwrap();
        let written = write::over(None, "n", &name, &read).unwrap();
        let again = read::record(&written);
        // JSON has one nought, and half a turn is the same either way.
        let said = |read: &Node| {
            let said = format!("{read:?}").replace("8.742278e-8", "0.0");
            [",", ")", "]"].into_iter().fold(said, |said, end| {
                said.replace(&format!("-0.0{end}"), &format!("0.0{end}"))
            })
        };
        let (again, read) = (again.as_ref().map(said), said(&read));
        if again.as_ref() != Some(&read) {
            let texts = [kept.text(), written.text()].map(str::to_owned);
            others.push((texts, read, again));
        }
    }
    assert!(others.is_empty(), "{others:#?}");
}

#[test]
fn a_weight_is_the_same_however_its_number_is_spelt() {
    let text = |weight: Value| {
        let text = json!({"type": "tspan", "text": "Price", "font_weight": weight});
        let text = crate::document::Node::of(&text).unwrap();
        format!("{:?}", read::record(&text).expect("a text"))
    };
    assert_eq!(text(json!(500.0)), text(json!(500)));
    assert_ne!(text(json!(500)), text(json!(400)));
}

fn frame(nodes: Value) -> Drawing {
    let file = json!({"clock": 1, "nodes": nodes, "scenes": ["s"]}).to_string();
    let document = Document::read(file.as_bytes(), &Document::default()).unwrap();
    let pictures = Rc::new(Pictures::of(&document));
    let mut lost = Vec::new();
    let drawing = Drawing::of(&document, &document.links(), "f", pictures, &mut lost);
    let lost: Vec<String> = lost.iter().map(|lost| lost.why.to_string()).collect();
    assert_eq!(lost, Vec::<String>::new());
    drawing.unwrap()
}

fn box_at(kind: &str, [left, top, width, height]: [i32; 4]) -> Value {
    json!({
        "type": kind, "name": kind, "layout_positioning": "absolute",
        "layout_inset_left": left, "layout_inset_top": top,
        "layout_target_width": width, "layout_target_height": height
    })
}

/// A frame at 1000, 0 with a card that cuts what hangs over its edge, and a box over the card.
fn cards(cuts: bool) -> Drawing {
    let mut card = box_at("container", [10, 10, 100, 100]);
    card["clips_content"] = json!(cuts);
    frame(json!({
        "__doc_meta__": {"links": {"s": ["f"], "f": ["card", "over"], "card": ["hangs"]}},
        "f": box_at("container", [1000, 0, 400, 300]),
        "card": card,
        "hangs": box_at("rectangle", [50, 50, 200, 20]),
        "over": box_at("rectangle", [0, 0, 30, 30])
    }))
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
fn a_frame_whose_links_go_in_a_ring_is_read_once_round() {
    let ring = frame(json!({
        "__doc_meta__": {"links": {"s": ["f"], "f": ["a"], "a": ["f"]}},
        "f": box_at("container", [0, 0, 40, 40]),
        "a": box_at("container", [0, 0, 20, 20])
    }));
    assert!(ring.holds("a"));
    assert_eq!(ring.hits([10., 10.]), ["a", "f"]);
}

#[test]
fn a_text_is_as_long_as_its_words_and_a_column_as_tall_as_what_stands_in_it() {
    let words = |text: &str| json!({"type": "tspan", "name": "t", "text": text, "font_size": 10});
    let column = |text: &str| {
        let mut nodes = json!({
            "__doc_meta__": {"links": {"s": ["f"], "f": ["t", "r"]}},
            "f": box_at("container", [0, 0, 100, 0]),
            "t": words(text),
            "r": box_at("rectangle", [0, 0, 20, 30])
        });
        nodes["f"]["layout_target_height"] = json!("auto");
        nodes["f"]["layout_mode"] = json!("flex");
        nodes["f"]["layout_direction"] = json!("vertical");
        nodes["r"]["layout_positioning"] = json!("relative");
        nodes["t"]["layout_target_width"] = json!(100);
        frame(nodes)
    };
    let tall = |drawing: &Drawing| drawing.area().unwrap().size[1];
    let one = tall(&column("Short"));
    let more = tall(&column(
        "Words enough that they fill a second line, and a third",
    ));
    assert!(one > 30. && more > one, "{one} {more}");
}

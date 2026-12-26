//! A screen stands in rows that are pressed themselves, such as a message's, so whatever it draws to
//! be pressed keeps its press.
use super::heard::Shown;
use view::wire::Node;

const CONTROLS: &str = r#"{"root":"all","elements":{
    "all":{"type":"Stack","props":{},"children":["more","word","pick","rate","hours","tick","turn"]},
    "more":{"type":"Collapsible","props":{"title":"The whole log"}},
    "word":{"type":"Tooltip","props":{"text":"epoch","content":"a hundred blocks"}},
    "pick":{"type":"Radio","props":{"label":"When","name":"when","options":["Now","Later"]}},
    "rate":{"type":"Rating","props":{"label":"Taste","value":3}},
    "hours":{"type":"Table","props":{"columns":["Who","Hours"],"rows":[["Ada","61h"]],"bars":{"Hours":[61]}}},
    "tick":{"type":"Checkbox","props":{"label":"Also me","name":"also"}},
    "turn":{"type":"Switch","props":{"label":"Dark","name":"dark"}}
}}"#;

fn pressed_in<'a>(node: &'a Node, found: &mut Vec<(&'a str, bool)>) {
    let pressed = node.interactivity().filter(|it| it.on_click.is_some());
    found.extend(pressed.map(|it| (node.key().unwrap_or_default(), it.consumes_click)));
    for child in node.children() {
        pressed_in(child, found);
    }
}

#[test]
fn what_a_screen_draws_to_be_pressed_keeps_its_press_from_the_row_it_stands_in() {
    let shown = Shown::new(CONTROLS);
    let mut pressed = Vec::new();
    pressed_in(shown.cx.root(), &mut pressed);
    for name in ["more", "word", "pick", "rate", "hours", "tick", "turn"] {
        let of_it = |(key, _): &(&str, bool)| key.starts_with(&format!("doc-{name}"));
        assert!(pressed.iter().any(of_it), "{name}: {pressed:?}");
    }
    let let_through: Vec<_> = pressed.iter().filter(|(_, keeps)| !keeps).collect();
    assert!(let_through.is_empty(), "{let_through:?}");
}

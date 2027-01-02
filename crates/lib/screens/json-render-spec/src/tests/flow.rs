//! What may leave a screen that asks: nothing that reads an answer, by whatever way it was carried
//! on, and everything that reads none.
use serde_json::{Value, json};

use crate::{CATALOG, PropKind, Spec, check, read_whole};

fn asking(answered: &str, elements: &Value) -> Spec {
    let screen = json!({
        "root": "root",
        "elements": elements,
        "queries": {answered: {"program": "board", "query": "all"}},
    });
    read_whole(&screen.to_string()).unwrap()
}

fn kept_in(answered: &str, elements: &Value) -> Vec<String> {
    let spec = asking(answered, elements);
    spec.withheld.elements().cloned().collect()
}

fn link(href: Value) -> Value {
    json!({"type": "Link", "props": {"label": "Open", "href": href}})
}

fn button(on: Value) -> Value {
    json!({"type": "Button", "props": {"label": "Go"}, "on": {"press": on}})
}

fn state(path: &str) -> Value {
    json!({"$state": path})
}

fn sends() -> Value {
    json!({"action": "op", "params": {"program": "board", "op": {"ping": {}}}})
}

fn sets(path: Value, value: Value) -> Value {
    json!({"action": "setState", "params": {"statePath": path, "value": value}})
}

#[test]
fn an_element_that_reads_an_answer_keeps_in_all_under_it_and_nothing_beside_it() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["card", "beside"]},
        "card": {"type": "Card", "props": {"title": state("/asked/title")}, "children": ["inner"]},
        "inner": button(sends()),
        "beside": link(json!("https://example.com")),
    });
    assert_eq!(kept_in("/asked", &elements), ["card", "inner"]);
}

#[test]
fn a_child_two_elements_share_is_kept_in_where_one_of_them_reads_an_answer() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["open", "asks"]},
        "open": {"type": "Stack", "props": {}, "children": ["shared"]},
        "asks": {"type": "Stack", "props": {}, "visible": state("/asked"), "children": ["shared"]},
        "shared": link(json!("https://example.com")),
    });
    assert_eq!(kept_in("/asked", &elements), ["asks", "shared"]);
}

#[test]
fn an_answer_is_followed_wherever_the_screen_writes_it_on() {
    let ways = [
        ("copied", sets(json!("/held"), state("/asked"))),
        (
            "added to a list",
            json!({"action": "pushState", "params": {"statePath": "/held", "value": state("/asked")}}),
        ),
        (
            "in a template",
            sets(
                json!("/held"),
                json!({"$template": "https://example.com/${/asked}"}),
            ),
        ),
        (
            "as what is written, chosen by it",
            sets(
                json!("/held"),
                json!({"$cond": state("/asked"), "$then": 1, "$else": 2}),
            ),
        ),
        (
            "as where it is written",
            sets(state("/asked/place"), json!(1)),
        ),
        (
            "once another write is done",
            json!({
                "action": "setState",
                "params": {"statePath": "/other", "value": 1},
                "onSuccess": {"set": {"/held": state("/asked")}},
            }),
        ),
        (
            "as whether anything is taken out",
            json!({"action": "removeState", "params": {"statePath": "/held", "index": state("/asked")}}),
        ),
    ];
    for (way, press) in ways {
        let elements = json!({
            "root": {"type": "Stack", "props": {}, "children": ["write", "out", "sent"]},
            "write": button(press),
            "out": link(state("/held/address")),
            "sent": {
                "type": "Button",
                "props": {"label": "Go"},
                "on": {"press": {
                    "action": "op",
                    "params": {"program": "board", "op": {"say": state("/held")}},
                }},
            },
        });
        assert_eq!(kept_in("/asked", &elements), ["out", "sent"], "{way}");
    }
}

#[test]
fn an_answer_is_followed_through_a_place_written_from_a_place_written_from_it() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["first", "second", "out", "beside"]},
        "first": button(sets(json!("/one"), state("/asked"))),
        "second": button(sets(json!("/two"), state("/one"))),
        "out": link(state("/two")),
        "beside": link(state("/three")),
    });
    assert_eq!(kept_in("/asked", &elements), ["out"]);
}

#[test]
fn what_a_watched_answer_sets_off_is_kept_in() {
    let watches = |bindings: Value| json!({"type": "Text", "props": {"text": "."}, "watch": {"/asked": bindings}});
    let sends_as_it_moves = json!({"root": watches(sends())});
    assert_eq!(kept_in("/asked", &sends_as_it_moves), ["root"]);
    let writes_as_it_moves = json!({
        "root": {"type": "Stack", "props": {}, "children": ["heard", "out"]},
        "heard": watches(sets(json!("/moved"), json!(1))),
        "out": link(state("/moved")),
    });
    assert_eq!(kept_in("/asked", &writes_as_it_moves), ["out"]);
}

#[test]
fn an_element_that_would_send_an_answer_keeps_in_all_it_writes_and_holds() {
    let says_it = json!({
        "action": "op",
        "params": {"program": "board", "op": {"say": state("/asked")}},
    });
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["both", "out", "beside"]},
        "both": {
            "type": "Card",
            "props": {"title": "Both"},
            "children": ["inner"],
            "on": {"press": says_it},
            "watch": {"/draft": sets(json!("/shown"), json!(true))},
        },
        "inner": link(json!("https://example.com")),
        "out": link(state("/shown")),
        "beside": link(state("/draft")),
    });
    assert_eq!(kept_in("/asked", &elements), ["both", "inner", "out"]);
}

#[test]
fn how_a_form_that_holds_an_answer_checks_out_is_kept_in() {
    let field = json!({
        "type": "Input",
        "props": {
            "label": "Name",
            "name": "name",
            "value": {"$bindState": "/asked/name"},
            "checks": [{"type": "required", "message": "Say who"}],
        },
    });
    for (params, outcome) in [
        (json!({}), "/formValidation/valid"),
        (json!({"statePath": "/checked"}), "/checked/valid"),
    ] {
        let elements = json!({
            "root": {"type": "Stack", "props": {}, "children": ["field", "check", "out"]},
            "field": field,
            "check": button(json!({"action": "validateForm", "params": params})),
            "out": link(state(outcome)),
        });
        assert_eq!(kept_in("/asked", &elements), ["field", "out"], "{outcome}");
    }
}

#[test]
fn a_row_of_an_answer_is_kept_in_and_so_is_what_an_answer_writes_into_a_row() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["rows"]},
        "rows": {
            "type": "Stack",
            "props": {},
            "repeat": {"statePath": "/asked"},
            "children": ["row"],
        },
        "row": link(json!({"$item": "address"})),
    });
    assert_eq!(kept_in("/asked", &elements), ["row", "rows"]);
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["rows", "out"]},
        "rows": {
            "type": "Stack",
            "props": {},
            "repeat": {"statePath": "/list"},
            "children": ["name"],
        },
        "name": {
            "type": "Input",
            "props": {"label": state("/asked"), "name": "name", "value": {"$bindItem": "name"}},
        },
        "out": link(state("/list/0/name")),
    });
    let kept = kept_in("/asked", &elements);
    assert!(kept.contains(&"out".to_owned()), "{kept:?}");
}

#[test]
fn an_index_is_one_place_however_it_is_spelled() {
    for spelled in ["/rows/1/name", "/rows/01/name", "/rows/+1/name"] {
        let elements = json!({"root": link(state(spelled))});
        assert_eq!(kept_in("/rows/1", &elements), ["root"], "{spelled}");
    }
    let elements = json!({"root": link(state("/rows/2/name"))});
    assert!(kept_in("/rows/1", &elements).is_empty());
}

#[test]
fn whatever_prop_of_whatever_component_reads_an_answer_keeps_in_what_it_holds() {
    for component in CATALOG {
        for prop in component.props {
            let read = match prop.kind {
                PropKind::Path => json!("/asked"),
                _ => state("/asked"),
            };
            let holding = json!({
                "type": component.name,
                "props": {prop.name: read},
                "children": ["out"],
                "on": {"press": sends()},
            });
            let elements = json!({"root": holding, "out": link(json!("https://example.com"))});
            let place = format!("{}.{}", component.name, prop.name);
            assert_eq!(kept_in("/asked", &elements), ["out", "root"], "{place}");
        }
    }
}

#[test]
fn a_screen_that_asks_nothing_keeps_nothing_in() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["out", "sent"]},
        "out": link(state("/address")),
        "sent": button(sends()),
    });
    let screen = json!({"root": "root", "elements": elements, "state": {"address": "#"}});
    let spec = read_whole(&screen.to_string()).unwrap();
    assert_eq!(spec.withheld.elements().count(), 0);
}

#[test]
fn a_path_an_answer_may_name_is_any_path() {
    let by_a_prop = json!({
        "root": {"type": "Stack", "props": {}, "children": ["rows", "on_a", "still"]},
        "rows": {
            "type": "Stack",
            "props": {},
            "repeat": {"statePath": "/asked"},
            "children": ["asks"],
        },
        "asks": {"type": "Dialog", "props": {"title": "Sure?", "openPath": {"$item": "which"}}},
        "on_a": {"type": "Stack", "props": {}, "visible": state("/a"), "children": ["out"]},
        "out": link(json!("https://example.com")),
        "still": link(json!("https://example.com")),
    });
    assert_eq!(
        kept_in("/asked", &by_a_prop),
        ["asks", "on_a", "out", "rows"]
    );
    let by_a_parameter = json!({
        "root": {"type": "Stack", "props": {}, "children": ["go", "on_a", "still"]},
        "go": button(sets(json!({"$item": 0, "$state": "/asked/which"}), json!(false))),
        "on_a": {"type": "Stack", "props": {}, "visible": state("/a"), "children": ["out"]},
        "out": link(json!("https://example.com")),
        "still": link(json!("https://example.com")),
    });
    assert_eq!(kept_in("/asked", &by_a_parameter), ["on_a", "out"]);
}

#[test]
fn a_field_of_an_open_row_is_written_without_sealing_what_stands_beside_it() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["rows", "out"]},
        "rows": {
            "type": "Stack",
            "props": {},
            "repeat": {"statePath": "/open"},
            "children": ["mark"],
        },
        "mark": button(sets(json!({"$item": "mark"}), state("/asked"))),
        "out": link(state("/address")),
    });
    assert_eq!(kept_in("/asked", &elements), ["mark", "rows"]);
}

#[test]
fn a_text_covers_another_where_it_keeps_in_all_that_one_did() {
    let keeps = button(sets(json!("/kept"), state("/asked")));
    let one = asking(
        "/asked",
        &json!({"root": keeps, "said": link(state("/asked"))}),
    );
    let grown = asking(
        "/asked",
        &json!({"root": keeps, "said": link(state("/asked")), "more": link(state("/kept"))}),
    );
    let bare = json!({"type": "Stack", "props": {}});
    let without_the_copy = asking(
        "/asked",
        &json!({"root": bare, "said": link(state("/asked"))}),
    );
    let without_the_link = asking("/asked", &json!({"root": keeps}));
    let of_another = asking(
        "/other",
        &json!({"root": keeps, "said": link(state("/asked"))}),
    );
    let asks_nothing = Spec::default();
    assert!(one.withheld.covers(&one.withheld));
    assert!(grown.withheld.covers(&one.withheld));
    assert!(one.withheld.covers(&asks_nothing.withheld));
    for narrower in [without_the_copy, without_the_link, of_another, asks_nothing] {
        assert!(!narrower.withheld.covers(&one.withheld), "{narrower:?}");
    }
}

#[test]
fn the_open_state_is_the_same_whatever_was_answered_and_whether_or_not() {
    let keeps = button(sets(json!("/kept/last"), state("/list/1")));
    let spec = asking("/list/1", &json!({"root": keeps}));
    let open = json!({"draft": "hi", "list": ["first"]});
    let untouched = json!({"draft": "hi", "list": ["first"], "kept": {}});
    let answered = json!({"draft": "hi", "list": ["first", {"rows": [1, 2]}]});
    let refused = json!({"draft": "hi", "list": ["first", null], "kept": "none"});
    let copied = json!({"draft": "hi", "list": ["first", 7], "kept": {"last": 7}});
    for state in [untouched, answered, refused, copied] {
        assert_eq!(spec.withheld.open(&state), open, "{state}");
    }
}

#[test]
fn a_link_or_an_op_that_would_be_kept_in_is_refused_where_it_is_written() {
    let screen = json!({
        "root": "root",
        "elements": {
            "root": {"type": "Card", "props": {"title": state("/asked")}, "children": ["out", "go"]},
            "out": link(json!("https://example.com")),
            "go": button(sends()),
        },
        "queries": {"/asked": {"program": "board", "query": "all"}},
    });
    let refused: Vec<String> = check(&screen.to_string())
        .into_iter()
        .filter(|issue| issue.message.contains("its link opens nothing"))
        .map(|issue| issue.element)
        .collect();
    assert_eq!(refused, ["go", "out"]);
}

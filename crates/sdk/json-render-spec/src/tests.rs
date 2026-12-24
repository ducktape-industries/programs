mod flow;
mod queries;

use std::rc::Rc;

use serde_json::json;

use crate::{FENCE, Hydrator, Spec, check, is_fence, partial, pointer, read_whole};

fn spec_of(source: &str) -> Rc<Spec> {
    Hydrator::default().feed(source)
}

fn messages(source: &str) -> Vec<String> {
    check(source)
        .into_iter()
        .map(|issue| issue.message)
        .collect()
}

#[test]
fn a_cut_off_spec_reads_up_to_the_word_it_stopped_in() {
    let cut = r#"{"root":"a","elements":{"a":{"type":"Text","props":{"text":"Hel"#;
    let value = partial::complete(cut).expect("a value");
    assert_eq!(value["elements"]["a"]["props"]["text"], json!("Hel"));
    let spec = spec_of(cut);
    assert_eq!(spec.root.as_deref(), Some("a"));
    assert!(!spec.complete);
}

#[test]
fn a_cut_off_key_or_literal_falls_back_to_the_last_whole_value() {
    let value = partial::complete(r#"{"a":"x","b":tru"#).expect("a value");
    assert_eq!(value, json!({"a": "x"}));
    let value = partial::complete(r#"{"a":[1,2,"#).expect("a value");
    assert_eq!(value, json!({"a": [1, 2]}));
    let value = partial::complete(r#"{"a":{"b":1},"ke"#).expect("a value");
    assert_eq!(value, json!({"a": {"b": 1}}));
}

#[test]
fn spec_stream_lines_apply_once_each_as_the_source_grows() {
    let mut hydrator = Hydrator::default();
    let first = concat!(
        "{\"op\":\"add\",\"path\":\"/root\",\"value\":\"card\"}\n",
        "{\"op\":\"add\",\"path\":\"/elements/card\",\"value\":{\"type\":\"Card\",\"props\":{\"title\":\"Hi\"},\"children\":[\"t\"]}}\n",
        "{\"op\":\"add\",\"path\":\"/elements/t\",\"value\":{\"type\":\"Te",
    );
    let spec = hydrator.feed(first);
    assert_eq!(spec.root.as_deref(), Some("card"));
    assert_eq!(spec.elements.len(), 1);
    let whole = format!(
        "{}{}",
        first,
        "xt\",\"props\":{\"text\":\"there\"}}}\n{\"op\":\"replace\",\"path\":\"/elements/card/props/title\",\"value\":\"Hello\"}\n"
    );
    let spec = hydrator.feed(&whole);
    assert_eq!(spec.elements.len(), 2);
    assert_eq!(spec.elements["card"].props["title"], json!("Hello"));
    assert_eq!(spec.elements["t"].props["text"], json!("there"));
}

#[test]
fn a_nested_tree_reads_as_a_flat_spec() {
    let spec = spec_of(
        r#"{"type":"Stack","props":{},"children":[{"type":"Text","props":{"text":"a"}},{"type":"Text","props":{"text":"b"}}]}"#,
    );
    let root = spec.root.clone().expect("a root");
    assert_eq!(spec.elements[&root].children.len(), 2);
    assert_eq!(spec.elements.len(), 3);
}

#[test]
fn fields_written_into_props_move_out_to_the_element() {
    let spec = spec_of(
        r#"{"root":"b","elements":{"b":{"type":"Button","props":{"label":"Go","on":{"press":{"action":"setState","params":{"statePath":"/x","value":1}}}}}}}"#,
    );
    let button = &spec.elements["b"];
    assert!(!button.props.contains_key("on"));
    assert_eq!(button.on["press"].len(), 1);
}

#[test]
fn pointers_insert_append_and_build_what_is_missing() {
    let mut state = json!({"list": [1, 3]});
    pointer::write(&mut state, "/list/1", json!(2), pointer::Write::Add);
    pointer::write(&mut state, "/list/-", json!(4), pointer::Write::Add);
    pointer::write(&mut state, "/form/name", json!("Ada"), pointer::Write::Set);
    pointer::write(&mut state, "/rows/0/done", json!(true), pointer::Write::Set);
    assert_eq!(state["list"], json!([1, 2, 3, 4]));
    assert_eq!(state["form"]["name"], json!("Ada"));
    assert_eq!(state["rows"], json!([{"done": true}]));
    assert_eq!(pointer::remove(&mut state, "/list/0"), Some(json!(1)));
}

#[test]
fn the_catalog_refuses_what_it_does_not_hold() {
    let spec = spec_of(
        r#"{"root":"a","elements":{
            "a":{"type":"Stack","props":{"gap":"huge"},"children":["b","c","missing"]},
            "b":{"type":"Marquee","props":{}},
            "c":{"type":"Button","props":{"variant":"primary"},"on":{"press":{"action":"launch"}}},
            "d":{"type":"Text","props":{"text":{"$state":"/t"}}}
        }}"#,
    );
    let said: Vec<String> = crate::validate(&spec)
        .into_iter()
        .map(|issue| format!("{}: {}", issue.element, issue.message))
        .collect();
    assert_eq!(
        said,
        vec![
            "a: Stack's gap must be one of none, sm, md, lg, xl",
            "a: child missing is not an element",
            "b: Marquee is not a component of the catalog",
            "c: Button needs label",
            "c: action \"launch\" is not in the catalog",
        ]
    );
    assert_eq!(crate::CATALOG.len(), 43);
}

#[test]
fn a_spec_draws_no_more_than_its_text_and_state_have_room_for() {
    let level = |n: usize| {
        let next = n + 1;
        format!(r#""l{n}":{{"type":"Stack","props":{{}},"children":["l{next}","l{next}"]}}"#)
    };
    let levels: Vec<String> = (0..30).map(level).collect();
    let fanned = format!(
        r#"{{"root":"l0","elements":{{{},"l30":{{"type":"Text","props":{{"text":"hi"}}}}}}}}"#,
        levels.join(",")
    );
    let refused = "the JSON draws more elements than its text and state have room for";
    assert_eq!(messages(&fanned), vec![refused]);

    let row = vec!["0"; 60].join(",");
    let repeats = format!(
        r#"{{"root":"a","state":{{"rows":[{row}]}},"elements":{{
        "a":{{"type":"Stack","props":{{}},"repeat":{{"statePath":"/rows"}},"children":["b"]}},
        "b":{{"type":"Stack","props":{{}},"repeat":{{"statePath":"/rows"}},"children":["c"]}},
        "c":{{"type":"Text","props":{{"text":"hi"}}}}}}}}"#
    );
    assert_eq!(messages(&repeats), vec![refused]);

    let once = repeats.replace(
        r#""repeat":{"statePath":"/rows"},"children":["c"]"#,
        r#""children":["c"]"#,
    );
    assert_eq!(messages(&once), Vec::<String>::new());
}

#[test]
fn a_child_two_elements_share_is_drawn_for_each() {
    let source = r#"{"root":"a","elements":{
        "a":{"type":"Stack","props":{},"children":["line","t","line"]},
        "line":{"type":"Separator","props":{}},
        "t":{"type":"Text","props":{"text":"hi"}}
    }}"#;
    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn a_streams_patches_build_no_more_than_the_stream_has_room_for() {
    let mut source = String::from("{\"op\":\"add\",\"path\":\"/state\",\"value\":{\"a\":[1]}}\n");
    for _ in 0..40 {
        source.push_str("{\"op\":\"copy\",\"from\":\"/state\",\"path\":\"/state/a/0\"}\n");
    }
    let refused = messages(&source);
    assert!(
        refused[0].contains("more values than the text has room for"),
        "{refused:?}"
    );
}

#[test]
fn a_whole_spec_reads_as_the_view_hydrates_it() {
    let source = r#"{"root":"c","elements":{
        "c":{"type":"Card","props":{"title":"This week"},"children":["sales","days"]},
        "sales":{"type":"Metric","props":{"label":"Sales","value":"1,240","change":"+12%","changeType":"positive"}},
        "days":{"type":"BarGraph","props":{"data":[{"label":"Mon","value":3},{"label":"Tue","value":5}]}}
    }}"#;
    assert_eq!(read_whole(source), Ok(spec_of(source).as_ref().clone()));
    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn spec_stream_patches_read_whole_only_when_every_line_applies() {
    let source = concat!(
        "{\"op\":\"add\",\"path\":\"/root\",\"value\":\"t\"}\n",
        "{\"op\":\"add\",\"path\":\"/elements/t\",\"value\":{\"type\":\"Text\",\"props\":{\"text\":\"hi\"}}}\n",
    );
    assert_eq!(read_whole(source), Ok(spec_of(source).as_ref().clone()));
    assert_eq!(messages(source), Vec::<String>::new());
    let stray = format!("{source}not a patch\n");
    assert_eq!(messages(&stray), vec!["line 3 is not a JSON patch"]);
}

#[test]
fn a_fence_is_named_json_render_and_one_under_its_earlier_name_still_reads() {
    assert_eq!(FENCE, "json-render");
    for lang in [FENCE, " json-render ", "spec"] {
        assert!(is_fence(lang), "{lang}");
    }
    for lang in ["json", "specs", ""] {
        assert!(!is_fence(lang), "{lang}");
    }
}

#[test]
fn a_spec_that_does_not_read_whole_is_refused_saying_why() {
    let cut = r#"{"root":"a","elements":{"a":{"type":"Text","props":{"text":"Hel"#;
    let said = messages(cut);
    assert_eq!(said.len(), 1);
    assert!(said[0].starts_with("the JSON is not whole: "), "{said:?}");
    let unknown = r#"{"root":"a","elements":{"a":{"type":"Marquee","props":{}}}}"#;
    assert_eq!(
        messages(unknown),
        vec!["Marquee is not a component of the catalog"]
    );
}

#[test]
fn a_chart_reads_the_data_its_kind_draws() {
    let drawn = r#"{"root":"a","elements":{
        "a":{"type":"Stack","children":["people","split","days","hours","table"]},
        "people":{"type":"BarGraph","props":{"direction":"horizontal","data":[{"label":"tech","value":18,"account":21}]}},
        "split":{"type":"DonutGraph","props":{"total":"61h","caption":"this week","data":[{"label":"Building","value":38}]}},
        "days":{"type":"LineGraph","props":{"series":["tech","grace"],"data":[{"label":"Mon","tech":4,"grace":5}]}},
        "hours":{"type":"HeatMap","props":{"rows":["Mon"],"columns":["00","01"],"values":[[0,3]],"peak":"Monday, 01:00"}},
        "table":{"type":"Table","props":{"columns":["Agent","Tasks"],"rows":[["tech","18"]],"bars":{"Tasks":[18]},"accounts":[21]}}
    }}"#;
    assert_eq!(messages(drawn), Vec::<String>::new());
    let wrong = r#"{"root":"a","elements":{
        "a":{"type":"Stack","children":["people","hours","table"]},
        "people":{"type":"BarGraph","props":{"direction":"sideways","data":[]}},
        "hours":{"type":"HeatMap","props":{"rows":["Mon"],"columns":["00"]}},
        "table":{"type":"Table","props":{"columns":["Tasks"],"rows":[["18"]],"bars":{"Tasks":["18"]},"accounts":["tech"]}}
    }}"#;
    assert_eq!(
        messages(wrong),
        vec![
            "HeatMap needs values",
            "BarGraph's direction must be one of vertical, horizontal",
            "Table's bars must be an object with a list of numbers under each name",
            "Table's accounts must be a list of numbers",
        ]
    );
}

#[test]
fn a_component_json_render_does_not_know_is_told_with_its_props() {
    let told = crate::EXTENDED.map(|name| crate::component(name).unwrap().signature());
    let bars = "BarGraph (title?: a string; data: a list of objects with label, value; \
                direction?: one of vertical, horizontal). ";
    assert!(told[1].starts_with(bars), "{}", told[1]);
}

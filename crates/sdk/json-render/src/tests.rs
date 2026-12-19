mod compat;
mod latest;
mod layout;

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Value, json};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::expr::{self, Scope};
use crate::{
    Effect, Hooks, Hydrator, OpRequest, Settled, Spec, Surface, Surfaces, partial, pointer,
};

fn spec_of(source: &str) -> Rc<Spec> {
    Hydrator::default().feed(source)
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
fn dynamic_values_read_state_items_conditions_and_templates() {
    let state = json!({"user": {"name": "Ada"}, "tab": "home", "count": 3});
    let scope = Scope {
        item: Some(json!({"title": "Milk"})),
        index: Some(2),
        base: Some("/todos/2".to_owned()),
    };
    let props = json!({
        "a": {"$state": "/user/name"},
        "b": {"$cond": {"$state": "/tab", "eq": "home"}, "$then": "on", "$else": "off"},
        "c": {"$template": "${/user/name} buys ${title} (#${/count})"},
        "d": {"$item": "title"},
        "e": {"$index": true},
        "f": {"$computed": "anything"}
    });
    let resolved = expr::resolve(&props, &state, &scope);
    assert_eq!(resolved["a"], json!("Ada"));
    assert_eq!(resolved["b"], json!("on"));
    assert_eq!(resolved["c"], json!("Ada buys Milk (#3)"));
    assert_eq!(resolved["d"], json!("Milk"));
    assert_eq!(resolved["e"], json!(2));
    assert_eq!(resolved["f"], Value::Null);
}

#[test]
fn visibility_conditions_follow_the_documented_forms() {
    let state = json!({"on": true, "count": 4, "role": "admin"});
    let scope = Scope::default();
    let holds = |condition: Value| expr::holds(&condition, &state, &scope);
    assert!(holds(Value::Null));
    assert!(holds(json!({"$state": "/on"})));
    assert!(!holds(json!({"$state": "/on", "not": true})));
    assert!(holds(json!({"$state": "/count", "gt": 3})));
    assert!(!holds(json!({"$state": "/count", "lte": 3})));
    assert!(holds(json!({"$state": "/role", "neq": "guest"})));
    assert!(holds(
        json!([{"$state": "/on"}, {"$state": "/count", "eq": 4}])
    ));
    assert!(holds(
        json!({"$or": [{"$state": "/missing"}, {"$state": "/on"}]})
    ));
    assert!(!holds(
        json!({"$and": [{"$state": "/missing"}, {"$state": "/on"}]})
    ));
    assert!(!holds(json!(false)));
}

fn surface_of(source: &str) -> Surface {
    let surface = Surface::default();
    surface.hydrate(source);
    surface
}

fn press(action: Value) -> Vec<Value> {
    vec![action]
}

#[test]
fn the_built_in_actions_change_the_state_model() {
    let surface = surface_of(r#"{"root":"x","elements":{},"state":{"todos":[],"draft":"Milk"}}"#);
    let scope = Scope::default();
    surface.handle(
        &[],
        &press(json!({"action": "pushState", "params": {"statePath": "/todos", "value": {"id": "$id", "title": {"$state": "/draft"}}, "clearStatePath": "/draft"}})),
        &scope,
    );
    let state = surface.state();
    assert_eq!(state["todos"][0]["title"], json!("Milk"));
    assert_eq!(state["todos"][0]["id"], json!("id-1"));
    assert_eq!(state["draft"], json!(""));
    let item = Scope {
        item: Some(state["todos"][0].clone()),
        index: Some(0),
        base: Some("/todos/0".to_owned()),
    };
    surface.handle(
        &[],
        &press(json!({"action": "setState", "params": {"statePath": {"$item": "title"}, "value": "Oat milk"}})),
        &item,
    );
    assert_eq!(surface.state()["todos"][0]["title"], json!("Oat milk"));
    surface.handle(
        &[],
        &press(json!({"action": "removeState", "params": {"statePath": "/todos", "index": {"$index": true}}})),
        &item,
    );
    assert_eq!(surface.state()["todos"], json!([]));
}

#[test]
fn the_initial_state_seeds_once_and_the_readers_writes_win() {
    let surface = surface_of(r#"{"root":"x","elements":{},"state":{"a":1}}"#);
    surface.handle(
        &[Effect::State("/a".to_owned(), json!(2))],
        &[],
        &Scope::default(),
    );
    surface.hydrate(r#"{"root":"x","elements":{},"state":{"a":1,"b":3}}"#);
    assert_eq!(surface.state(), json!({"a": 2, "b": 3}));
}

#[test]
fn validate_form_writes_each_failing_fields_messages() {
    let surface = surface_of(
        r#"{"root":"f","elements":{
            "f":{"type":"Stack","props":{},"children":["email","name"]},
            "email":{"type":"Input","props":{"label":"Email","name":"email","value":{"$bindState":"/form/email"},"checks":[{"type":"required","message":"Email is required"},{"type":"email","message":"Not an email"}]}},
            "name":{"type":"Input","props":{"label":"Name","name":"name","value":{"$bindState":"/form/name"},"checks":[{"type":"minLength","message":"Too short","args":{"min":2}}]}}
        },"state":{"form":{"email":"nope","name":"Al"}}}"#,
    );
    surface.handle(
        &[],
        &press(json!({"action": "validateForm", "params": {"statePath": "/result"}})),
        &Scope::default(),
    );
    let result = surface.state()["result"].clone();
    assert_eq!(result["valid"], json!(false));
    assert_eq!(result["errors"], json!({"email": ["Not an email"]}));
}

#[test]
fn a_watched_path_fires_its_actions_when_it_moves() {
    let surface = surface_of(
        r#"{"root":"s","elements":{"s":{"type":"Select","props":{"label":"Country","name":"c","options":["US","UK"],"value":{"$bindState":"/country"}},"watch":{"/country":{"action":"setState","params":{"statePath":"/city","value":""}}}}},"state":{"country":"US","city":"NYC"}}"#,
    );
    surface.handle(
        &[Effect::State("/city".to_owned(), json!("Boston"))],
        &[],
        &Scope::default(),
    );
    assert_eq!(surface.state()["city"], json!("Boston"));
    surface.handle(
        &[Effect::State("/country".to_owned(), json!("UK"))],
        &[],
        &Scope::default(),
    );
    assert_eq!(surface.state()["city"], json!(""));
}

#[test]
fn an_ops_card_names_its_program_whatever_the_spec_says() {
    let surface = surface_of(r#"{"root":"x","elements":{}}"#);
    surface.handle(
        &[],
        &press(json!({"action": "op", "params": {"program": "forge", "op": {}}, "confirm": {"title": "Like this?", "message": "Harmless", "confirmLabel": "Like"}})),
        &Scope::default(),
    );
    let pending = surface.pending().expect("held for approval");
    assert_eq!(pending.title, "Like this?");
    assert_eq!(pending.approve, "Send as you");
    assert_eq!(pending.sends.map(|op| op.program), Some("forge".to_owned()));
}

#[test]
fn an_op_waits_for_approval_and_a_confirm_holds_its_action() {
    let post = json!({"action": "op", "params": {"program": "chat", "op": {"post_message": {"text": {"$state": "/text"}}}}});
    let surface = surface_of(r#"{"root":"x","elements":{},"state":{"text":"hello"}}"#);
    let ops = surface.handle(
        &[],
        &[
            post.clone(),
            json!({"action": "setState", "params": {"statePath": "/sent", "value": true}}),
        ],
        &Scope::default(),
    );
    assert!(ops.is_empty());
    let pending = surface.pending().expect("held for approval");
    assert_eq!(pending.title, "Send an op to chat?");
    assert_eq!(pending.approve, "Send as you");
    assert_eq!(surface.state()["sent"], Value::Null);
    surface.handle(
        &[Effect::State(
            "/text".to_owned(),
            json!("changed after the card"),
        )],
        &[],
        &Scope::default(),
    );
    let ops = surface.approve();
    assert_eq!(
        ops,
        vec![OpRequest {
            program: "chat".to_owned(),
            op: json!({"post_message": {"text": "hello"}}),
        }]
    );
    assert_eq!(surface.state()["sent"], json!(true));
    surface.handle(
        &[],
        &press(json!({"action": "setState", "params": {"statePath": "/gone", "value": true}, "confirm": {"title": "Delete?", "message": "Sure?"}})),
        &Scope::default(),
    );
    assert_eq!(
        surface.pending().map(|pending| pending.title),
        Some("Delete?".to_owned())
    );
    surface.cancel();
    assert!(surface.pending().is_none());
    assert_eq!(surface.state()["gone"], Value::Null);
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
    assert_eq!(crate::CATALOG.len(), 41);
}

#[test]
fn checks_pass_and_fail_as_json_render_builds_them() {
    use crate::checks::passes;
    assert!(!passes("required", &json!("  "), &Value::Null));
    assert!(passes("email", &json!(""), &Value::Null));
    assert!(passes("email", &json!("a@b.co"), &Value::Null));
    assert!(!passes("email", &json!("a@b"), &Value::Null));
    assert!(!passes("minLength", &json!("ab"), &json!({"min": 3})));
    assert!(passes("pattern", &json!("abc"), &json!({"pattern": "^a"})));
    assert!(!passes("matches", &json!("x"), &json!({"other": "y"})));
    assert!(!passes("requiredIf", &json!(""), &json!({"field": true})));
    assert!(passes("requiredIf", &json!(""), &json!({"field": false})));
    assert!(passes("greaterThan", &json!(5), &json!({"other": 3})));
}

const VIEW_SPEC: &str = r#"{"root":"card","elements":{
    "card":{"type":"Card","props":{"title":"Greeter"},"children":["line","go","send"]},
    "line":{"type":"Text","props":{"text":{"$template":"Said: ${/said}"}}},
    "go":{"type":"Button","props":{"label":"Wave"},"on":{"press":{"action":"setState","params":{"statePath":"/said","value":"hi"}}}},
    "send":{"type":"Button","props":{"label":"Post"},"on":{"press":{"action":"op","params":{"program":"chat","op":{"ping":{}}}}}}
},"state":{"said":"nothing"}}"#;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Doc {
    #[serde(skip)]
    surfaces: Surfaces,
    #[serde(skip)]
    sent: Rc<RefCell<Vec<OpRequest>>>,
}

impl View for Doc {
    const NAME: &'static str = "Doc";
}

impl Render for Doc {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let sent = self.sent.clone();
        let hooks = Hooks {
            submit: Some(Rc::new(move |op, _, _| sent.borrow_mut().push(op))),
            settled: None,
        };
        let surface = self.surfaces.get("one");
        crate::render(
            &surface,
            "doc",
            VIEW_SPEC,
            &design::POINTER,
            &theme,
            &hooks,
            cx,
        )
    }
}

#[test]
fn a_spec_draws_and_its_buttons_run_their_actions() {
    let mut cx = TestAppContext::new();
    let doc = cx.open::<Doc>();
    cx.run_until_parked();
    assert!(cx.has_text("Greeter"));
    assert!(cx.has_text("Said: nothing"));
    cx.simulate_click("doc-go");
    cx.run_until_parked();
    assert!(cx.has_text("Said: hi"));
    cx.simulate_click("doc-send");
    cx.run_until_parked();
    assert!(cx.has_text("Send an op to chat?"));
    assert!(cx.has_text("Sends this op to chat as you."));
    assert!(doc.read(|doc| doc.sent.borrow().is_empty()));
    cx.simulate_click("doc-approval-approve");
    cx.run_until_parked();
    assert_eq!(doc.read(|doc| doc.sent.borrow().len()), 1);
    assert!(!cx.has_text("Send an op to chat?"));
    assert!(cx.has_text("Sending…"));
}

#[test]
fn an_op_settles_where_it_was_asked_once_sent_or_cancelled() {
    let surface = surface_of(r#"{"root":"x","elements":{}}"#);
    let at = Scope::default();
    let post = [json!({"action": "op", "params": {"program": "chat", "op": {"ping": {}}}})];
    let wave = [json!({"action": "op", "params": {"program": "chat", "op": {"wave": {}}}})];
    let hug = [json!({"action": "op", "params": {"program": "chat", "op": {"hug": {}}}})];
    surface.handle(&[], &post, &at);
    assert_eq!(
        surface.settled(&post, &at),
        None,
        "a held op is offered still"
    );
    let sent = surface.approve();
    assert_eq!(surface.settled(&post, &at), Some(Settled::Sending));
    surface.sent(&sent[0], false);
    assert_eq!(
        surface.settled(&post, &at),
        None,
        "a send that failed is offered again"
    );
    surface.handle(&[], &post, &at);
    let sent = surface.approve();
    surface.sent(&sent[0], true);
    assert_eq!(surface.settled(&post, &at), Some(Settled::Approved));
    surface.handle(&[], &wave, &at);
    surface.cancel();
    assert_eq!(surface.settled(&wave, &at), Some(Settled::Cancelled));
    let sure = [
        json!({"action": "setState", "params": {"statePath": "/x", "value": 1}, "confirm": {"title": "Sure?"}}),
    ];
    surface.handle(&[], &sure, &at);
    surface.cancel();
    assert_eq!(surface.settled(&sure, &at), None, "only an op settles");
    surface.handle(&[], &hug, &at);
    surface.approve();
    let kept = surface.settled_kept();
    assert_eq!(kept.len(), 2, "one still sending is not kept: {kept:?}");
    let again = surface_of(r#"{"root":"x","elements":{}}"#);
    again.keep_settled(kept);
    assert_eq!(again.settled(&post, &at), Some(Settled::Approved));
    assert_eq!(again.settled(&wave, &at), Some(Settled::Cancelled));
    assert_eq!(again.settled(&hug, &at), None);
}

#[test]
fn a_settled_op_follows_what_it_sends_not_where_it_sits() {
    let surface = surface_of(r#"{"root":"x","elements":{},"state":{"pick":"a"}}"#);
    let at = Scope::default();
    let ping = [
        json!({"action": "op", "params": {"program": "chat", "op": {"ping": {"which": {"$state": "/pick"}}}}}),
    ];
    surface.handle(&[], &ping, &at);
    let sent = surface.approve();
    surface.sent(&sent[0], true);
    assert_eq!(surface.settled(&ping, &at), Some(Settled::Approved));
    surface.handle(&[Effect::State("/pick".to_owned(), json!("b"))], &[], &at);
    assert_eq!(
        surface.settled(&ping, &at),
        None,
        "the same press now sends another op, so it is offered"
    );
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Mute {
    #[serde(skip)]
    surfaces: Surfaces,
}

impl View for Mute {
    const NAME: &'static str = "Mute";
}

impl Render for Mute {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let hooks = Hooks {
            submit: None,
            settled: None,
        };
        let surface = self.surfaces.get("one");
        crate::render(
            &surface,
            "doc",
            VIEW_SPEC,
            &design::POINTER,
            &theme,
            &hooks,
            cx,
        )
    }
}

#[test]
fn a_view_that_sends_no_ops_offers_the_op_again() {
    let mut cx = TestAppContext::new();
    let _mute = cx.open::<Mute>();
    cx.run_until_parked();
    cx.simulate_click("doc-send");
    cx.run_until_parked();
    cx.simulate_click("doc-approval-approve");
    cx.run_until_parked();
    assert!(cx.has_text("This view sends no ops."));
    assert!(!cx.has_text("Sending…"), "no send is in flight");
    assert!(cx.has_text("Reject"), "the op is offered again");
}

#[test]
fn rejecting_an_op_settles_it_cancelled_and_drops_its_approval() {
    let surface = surface_of(r#"{"root":"x","elements":{}}"#);
    let at = Scope::default();
    let ping = [json!({"action": "op", "params": {"program": "chat", "op": {"ping": {}}}})];
    let said = [json!({"action": "setState", "params": {"statePath": "/x", "value": 1}})];
    assert!(surface.asks_op(&ping, &at));
    assert!(!surface.asks_op(&said, &at), "only an op offers Reject");
    surface.handle(&[], &ping, &at);
    assert!(surface.pending().is_some());
    surface.reject(&ping, &at);
    assert!(surface.pending().is_none(), "its approval card goes");
    assert_eq!(surface.settled(&ping, &at), Some(Settled::Cancelled));
    assert_eq!(surface.settled_kept().len(), 1, "a host keeps the reject");
}

#[test]
fn an_op_button_offers_reject_beside_it() {
    let mut cx = TestAppContext::new();
    let doc = cx.open::<Doc>();
    cx.run_until_parked();
    assert!(cx.has_text("Reject"));
    cx.simulate_click("doc-send-reject");
    cx.run_until_parked();
    assert!(cx.has_text("Cancelled"));
    assert!(!cx.has_text("Reject"));
    assert!(!cx.has_text("Send an op to chat?"));
    assert!(doc.read(|doc| doc.sent.borrow().is_empty()));
}

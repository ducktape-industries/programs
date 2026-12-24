use super::*;

#[test]
fn directives_resolve_inside_out() {
    let state = json!({
        "price": 12.5, "qty": 3, "tags": ["a", "b"], "count": 1, "zero": 0,
        "user": {"first": "Ada", "last": "Lovelace"}, "body": "héllo wörld",
        "when": "2026-12-18T10:00:00Z", "epoch": 0
    });
    let props = json!({
        "total": {"$format": "currency", "value": {"$math": "multiply", "a": {"$state": "/price"}, "b": {"$state": "/qty"}}, "currency": "USD"},
        "big": {"$format": "number", "value": 1234567.891},
        "compact": {"$format": "number", "value": 1234567, "notation": "compact"},
        "share": {"$format": "percent", "value": 0.75},
        "day": {"$format": "date", "value": {"$state": "/when"}},
        "first_day": {"$format": "date", "value": {"$state": "/epoch"}},
        "by_zero": {"$math": "divide", "a": 1, "b": 0},
        "rounded": {"$math": "round", "a": 3.7},
        "name": {"$concat": [{"$state": "/user/first"}, " ", {"$state": "/user/last"}]},
        "many": {"$count": {"$state": "/tags"}},
        "short": {"$truncate": {"$state": "/body"}, "length": 5},
        "one": {"$pluralize": {"$state": "/count"}, "one": "item", "other": "items"},
        "none": {"$pluralize": {"$state": "/zero"}, "one": "item", "other": "items", "zero": "no items"},
        "three": {"$pluralize": {"$state": "/qty"}, "one": "item", "other": "items"},
        "joined": {"$join": {"$state": "/tags"}},
        "greeting": {"$t": "Hello, {{name}}!", "params": {"name": {"$state": "/user/first"}}}
    });
    let resolved = expr::resolve(&props, &state, &Scope::default());
    assert_eq!(resolved["total"], json!("$37.50"));
    assert_eq!(resolved["big"], json!("1,234,567.891"));
    assert_eq!(resolved["compact"], json!("1.2M"));
    assert_eq!(resolved["share"], json!("75%"));
    assert_eq!(resolved["day"], json!("12/18/2026"));
    assert_eq!(resolved["first_day"], json!("1/1/1970"));
    assert_eq!(resolved["by_zero"], json!(0));
    assert_eq!(resolved["rounded"], json!(4));
    assert_eq!(resolved["name"], json!("Ada Lovelace"));
    assert_eq!(resolved["many"], json!(2));
    assert_eq!(resolved["short"], json!("hé..."));
    assert_eq!(resolved["one"], json!("1 item"));
    assert_eq!(resolved["none"], json!("no items"));
    assert_eq!(resolved["three"], json!("3 items"));
    assert_eq!(resolved["joined"], json!("a, b"));
    assert_eq!(resolved["greeting"], json!("Hello, Ada!"));
}

#[test]
fn a_condition_reads_value_and_its_operands_may_be_directives() {
    let state = json!({"items": [1, 2, 3], "limit": 2});
    let holds = |condition: Value| expr::holds(&condition, &state, &Scope::default());
    assert!(holds(
        json!({"$value": {"$count": {"$state": "/items"}}, "gt": {"$state": "/limit"}})
    ));
    assert!(!holds(
        json!({"$value": {"$count": {"$state": "/items"}}, "lte": {"$math": "add", "a": 1, "b": 1}})
    ));
}

#[test]
fn an_ops_follow_ups_run_once_its_send_settles() {
    let mut surface = surface_of(r#"{"root":"x","elements":{}}"#);
    let at = Scope::default();
    let ping = press(json!({
        "action": "op", "params": {"program": "chat", "op": {"ping": {}}},
        "onSuccess": [{"set": {"/said": "sent"}}, {"action": "setState", "params": {"statePath": "/count", "value": 1}}],
        "onError": {"set": {"/said": "failed"}}
    }));
    surface.handle(&[], &ping, &at);
    let asked = surface.approve(OPEN);
    assert_eq!(
        surface.state()["said"],
        Value::Null,
        "nothing follows before the send settles"
    );
    surface.ended(&asked[0], &Ended::Lost);
    assert_eq!(surface.state()["said"], json!("failed"));
    surface.handle(&[], &ping, &at);
    let asked = surface.approve(OPEN);
    surface.ended(&asked[0], &Ended::Applied(Vec::new()));
    assert_eq!(surface.state()["said"], json!("sent"));
    assert_eq!(surface.state()["count"], json!(1));
}

#[test]
fn a_built_in_actions_follow_ups_run_in_order() {
    let mut surface = surface_of(r#"{"root":"x","elements":{}}"#);
    surface.handle(
        &[],
        &press(json!({
            "action": "setState", "params": {"statePath": "/x", "value": 1},
            "onSuccess": [{"set": {"/a": 2}}, {"action": "setState", "params": {"statePath": "/b", "value": {"$state": "/a"}}}]
        })),
        &Scope::default(),
    );
    assert_eq!(surface.state()["b"], json!(2));
}

#[test]
fn the_catalog_checks_the_actions_a_follow_up_runs() {
    let spec = spec_of(
        r#"{"root":"b","elements":{"b":{"type":"Button","props":{"label":"Go"},"on":{"press":{"action":"setState","params":{"statePath":"/x","value":1},"onSuccess":[{"action":"launch"}]}}}}}"#,
    );
    let issues = crate::validate(&spec);
    assert!(
        issues.iter().any(|issue| issue.message.contains("launch")),
        "{issues:?}"
    );
}

#[test]
fn email_and_url_checks_ignore_surrounding_whitespace() {
    assert!(crate::checks::passes(
        "email",
        &json!(" ada@example.com "),
        &Value::Null
    ));
    assert!(crate::checks::passes(
        "url",
        &json!(" https://example.com "),
        &Value::Null
    ));
}

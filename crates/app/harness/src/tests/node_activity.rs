use super::*;

const NODED: &str = "node";

fn noded(chain: &MockChain) {
    answered_by_the_node(chain, NODED);
}

fn sent(chain: &MockChain, row: &RequestRow) -> Vec<u8> {
    let host = chain.host(egress::PROGRAM).borrow();
    let mut bytes = Vec::new();
    for part in row.parts() {
        bytes.extend(&host.blobs[&part].body);
    }
    bytes
}

fn node_says(chain: &MockChain, row: &RequestRow, status: u16, body: Vec<u8>) {
    let response = http::Response {
        status,
        headers: Vec::new(),
        body,
    };
    answer(chain, &row, Answer::Output(abi::encode(&response)));
}

const SIGNS_NONE: u64 = 40;

struct Kept;

impl ::program::Program for Kept {
    const NAME: &'static str = activity::PROGRAM;
    type Op = activity::Op;
    type Query = activity::Query;
    type Reply = activity::Reply;

    fn query(_: &::program::QueryCtx, asked: activity::Query) -> Result<activity::Reply, Error> {
        let activity::Query::Sent { account, page } = asked else {
            panic!("what an account sent: {asked:?}");
        };
        let sent = activity::Sent {
            height: page.limit.expect("a page says how much of it"),
            position: page.after.map_or(0, |after| after[0].into()),
            time: account,
            program: "chat".into(),
            applied: false,
        };
        let signs_none = account == SIGNS_NONE;
        let (items, next) = match signs_none {
            true => (Vec::new(), None),
            false => (vec![abi::open::Open::of(&sent)], Some(vec![1, 2])),
        };
        Ok(activity::Reply::Sent(store::PageResponse {
            height: 9,
            items,
            next,
        }))
    }
}

fn refused(why: Option<Error>) -> Vec<u8> {
    [vec![3], abi::encode(&why)].concat()
}

fn asked(world: &World, calls: &[(&str, Value)]) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "what did 21 do", Some(WINDOW));
    chain.at(3, 0);
    let uses: Vec<Value> = calls
        .iter()
        .map(|(id, input)| tool_use(id, "network_activity", input.clone()))
        .collect();
    model_says(chain, Value::Array(uses), "tool_use");
    chain.at(4, 0);
    for (id, _) in calls {
        let_call_run(chain, id);
    }
    chain.at(5, 0);
    thread
}

#[test]
fn network_activity_lists_what_an_account_did_with_no_node_to_ask() {
    let mut world = world();
    world.chain.seat::<Kept>(activity::PROGRAM);
    let calls = [
        ("default", json!({ "account": 39 })),
        (
            "chosen",
            json!({ "account": 39, "limit": 1, "cursor": "0102" }),
        ),
        ("continued", json!({ "account": 39, "cursor": "0304" })),
        ("why", json!({ "account": 39, "height": 9, "position": 1 })),
        ("own", json!({ "account": world.agent })),
        ("none", json!({ "account": SIGNS_NONE })),
    ];
    let thread = asked(&world, &calls);
    let page = |id: &str| {
        let (text, failed) = result_of(&world.chain, thread, id);
        assert!(!failed, "{id}: {text}");
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let listed = |height: u64, position: u32| {
        json!({
            "account": "account 39",
            "frames": [{ "height": height, "position": position, "time": "1970-01-01T00:00:00Z", "program": "chat", "applied": false }],
            "next": "0102",
        })
    };
    assert_eq!(page("default"), listed(store::LISTED, 0));
    assert_eq!(page("chosen"), listed(1, 1));
    assert_eq!(page("continued"), listed(store::LISTED, 3));
    let own = page("own");
    let said = |key: &str| own[key].as_str().unwrap().to_owned();
    assert!(said("account").starts_with("you, "), "{own}");
    assert!(said("note").contains("nobody else's"), "{own}");
    let none = page("none");
    assert_eq!(none["frames"], json!([]));
    let note = none["note"].as_str().unwrap();
    assert!(note.contains("an agent signs none"), "{none}");
    let (why, failed) = result_of(&world.chain, thread, "why");
    assert!(
        failed && why.contains("egress's service node") && why.contains("ask them"),
        "{why}"
    );
}

#[test]
fn network_activity_asks_a_node_why_an_op_did_not_apply() {
    let world = world();
    let chain = &world.chain;
    noded(chain);
    let calls = [
        (
            "a_why",
            json!({ "account": 21, "height": 9, "position": 1 }),
        ),
        (
            "a_ran",
            json!({ "account": 21, "height": 8, "position": 0 }),
        ),
        (
            "a_old",
            json!({ "account": 21, "height": 2, "position": 0 }),
        ),
        ("a_half", json!({ "account": 21, "height": 9 })),
    ];
    let thread = asked(&world, &calls);
    let rows = assigned(chain, NODED);
    assert_eq!(rows.len(), 3, "a half-named op asks nothing: {rows:?}");
    for row in &rows {
        let Request::Http { head, .. } = &row.request else {
            panic!("an HTTP request to the node");
        };
        assert!(matches!(head.method, http::Method::Post));
        assert_eq!(head.target, "/activity");
        assert!(row.delivery.whole());
        let asked = sent(chain, row);
        let Some((5, at)) = asked.split_first() else {
            panic!("not why an op was refused: {asked:?}");
        };
        match abi::decode::<(u64, u32)>(at).unwrap() {
            (9, 1) => {
                let why = Error::new("unauthorized", "not yours");
                node_says(chain, row, 200, refused(Some(why)));
            }
            (8, 0) => node_says(chain, row, 200, refused(None)),
            _ => {
                let behind = abi::Refusal::new("not_yet", "the activity index is still opening");
                node_says(chain, row, 400, abi::encode(&behind));
            }
        }
    }
    let json_of = |id: &str| {
        let (text, failed) = result_of(chain, thread, id);
        assert!(!failed, "{id}: {text}");
        serde_json::from_str::<Value>(&text).unwrap()
    };
    assert_eq!(
        json_of("a_why"),
        json!({ "refusal": { "code": "unauthorized", "message": "not yours" } })
    );
    assert_eq!(json_of("a_ran"), json!({ "refusal": null }));
    let (old, failed) = result_of(chain, thread, "a_old");
    assert!(failed && old.starts_with("not_yet"), "{old}");
    let (half, failed) = result_of(chain, thread, "a_half");
    assert!(
        failed && half.contains("height and its position together"),
        "{half}"
    );
}

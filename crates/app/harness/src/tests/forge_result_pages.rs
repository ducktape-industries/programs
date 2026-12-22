use super::forge_tools::{answered, seeded, turn, world};
use super::*;

#[test]
fn change_review_pages_bound_encoded_replies_and_reconstruct_every_body() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "read a change", Some(WINDOW));
    seeded(&world, thread);
    turn(
        chain,
        7,
        &[(
            "open",
            "forge_change_open",
            json!({
                "repo":"notes", "from":"dev", "into":"main", "title":"reviews", "body":"description"
            }),
        )],
    );
    let bodies = [
        "first".to_owned(),
        "🦆\\\"\n".repeat(crate::tools::WHOLE_UP_TO as usize),
        "last".to_owned(),
    ];
    let mut height = 9;
    for (index, body) in bodies.iter().enumerate() {
        turn(
            chain,
            height,
            &[(
                &format!("comment-{index}"),
                "forge_change_comment",
                json!({"repo":"notes", "number":1, "body":body}),
            )],
        );
        world.mention(&format!("go-{index}"), "go on");
        height += 2;
    }
    for limit in [Value::Null, json!(1)] {
        let mut cursor = Value::Null;
        let mut found = Vec::<String>::new();
        loop {
            let call = format!("read-{height}");
            turn(
                chain,
                height,
                &[(
                    &call,
                    "forge_change",
                    json!({
                        "repo":"notes", "number":1, "cursor":cursor, "limit":limit
                    }),
                )],
            );
            height += 2;
            let value = answered(chain, thread, &call);
            assert!(value["reviews"].to_string().len() <= crate::tools::WHOLE_UP_TO as usize);
            assert_eq!(value["body"], "description");
            for review in value["reviews"].as_array().unwrap() {
                let offset = review["body_offset"].as_u64().unwrap_or(0) as usize;
                if offset == 0 {
                    found.push(String::new());
                }
                assert_eq!(review["id"], found.len());
                let body = found.last_mut().unwrap();
                assert_eq!(body.len(), offset);
                body.push_str(review["body"].as_str().unwrap());
            }
            cursor = value["next"].clone();
            if cursor.is_null() {
                break;
            }
        }
        assert_eq!(found, bodies);
    }
    turn(
        chain,
        height,
        &[(
            "whole",
            "forge_change",
            json!({"repo":"notes", "number":1, "whole":true}),
        )],
    );
    let value = answered(chain, thread, "whole");
    assert_eq!(value["reviews"][1]["body"], bodies[1]);
    assert!(value["next"].is_null());
    assert!(value.to_string().len() > crate::tools::WHOLE_UP_TO as usize);
}

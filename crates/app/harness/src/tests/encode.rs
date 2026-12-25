//! `network_encode`: an agent's JSON op comes back as the bytes its program decodes, the bytes
//! network_call would send for it, those bytes come back as the op, and a program's op that does
//! not read is refused.
use super::blob_put::{json_of, pods, ran};
use super::*;

#[test]
fn an_op_is_answered_as_the_bytes_its_program_decodes() {
    let world = pods();
    let chain = &world.chain;
    let thread = world.opened("m1", "encode a register", Some(WINDOW));
    let op = json!({ "register": { "service": "quiet" } });
    let input = json!({ "program": egress::PROGRAM, "op": op });
    ran(chain, 3, &[("e1", "network_encode", input)]);
    let bytes = abi::encode(&egress::Op::Register {
        service: "quiet".into(),
    });
    let answered = json_of(chain, thread, "e1");
    assert_eq!(
        answered,
        json!({ "hex": abi::hex(&bytes), "len": bytes.len() })
    );
}

#[test]
fn an_ops_bytes_are_answered_as_the_op_they_are() {
    let world = pods();
    let chain = &world.chain;
    let thread = world.opened("m1", "what am I asked to sign?", Some(WINDOW));
    let bytes = abi::encode(&egress::Op::Register {
        service: "quiet".into(),
    });
    let read = json!({ "program": egress::PROGRAM, "payload": abi::hex(&bytes) });
    let unread = json!({ "program": egress::PROGRAM, "payload": "ff" });
    let neither = json!({ "program": egress::PROGRAM });
    let calls = [
        ("e1", "network_encode", read),
        ("e2", "network_encode", unread),
        ("e3", "network_encode", neither),
    ];
    ran(chain, 3, &calls);
    let answered = json_of(chain, thread, "e1");
    let op = json!({ "register": { "service": "quiet" } });
    assert_eq!(answered, json!({ "op": op }));
    for refused in ["e2", "e3"] {
        let (_, failed) = result_of(chain, thread, refused);
        assert!(failed, "{refused}");
    }
}

#[test]
fn an_op_its_program_has_no_shape_for_is_refused() {
    let world = pods();
    let chain = &world.chain;
    let thread = world.opened("m1", "encode nonsense", Some(WINDOW));
    let input = json!({ "program": egress::PROGRAM, "op": { "no_such_op": {} } });
    ran(chain, 3, &[("e1", "network_encode", input)]);
    let (_, failed) = result_of(chain, thread, "e1");
    assert!(failed);
}

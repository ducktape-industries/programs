//! `network_encode`: an agent's JSON op comes back as the bytes its program decodes, the bytes
//! network_call would send for it, and a program's op that does not read is refused.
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
fn an_op_its_program_has_no_shape_for_is_refused() {
    let world = pods();
    let chain = &world.chain;
    let thread = world.opened("m1", "encode nonsense", Some(WINDOW));
    let input = json!({ "program": egress::PROGRAM, "op": { "no_such_op": {} } });
    ran(chain, 3, &[("e1", "network_encode", input)]);
    let (_, failed) = result_of(chain, thread, "e1");
    assert!(failed);
}

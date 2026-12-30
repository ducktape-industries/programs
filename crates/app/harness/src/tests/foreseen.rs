//! An op that would leave an agent answering nobody is refused to the agent that writes it, sent by
//! itself or put before someone to sign.
use programs::Programs;

use super::schedule::{refused, turn};
use super::*;
use crate::schema::tests::{listed, packed, tooled};

const SETTINGS: &str = "/shared/pip.md";
const SILENT: &str = "/shared/silent.md";

#[test]
fn a_script_on_settings_that_do_not_read_is_refused_before_it_is_sent_or_asked_for() {
    let roles = ::program::MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM);
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    world.chain.seat::<Programs>(programs::PROGRAM);
    let codes = [
        (approvals::PROGRAM, packed::<approvals::Approvals>()),
        (files::PROGRAM, tooled::<files::Files>()),
        (identity::PROGRAM, packed::<identity::Identity>()),
        (PROGRAM, packed::<Harness>()),
    ];
    listed(&world.chain, &codes);
    let chain = &world.chain;
    let thread = world.opened("m1", "make me a helper", Some(WINDOW));
    let write = |path: &str, content: &str| json!({ "path": path, "content": content });
    let nobodys = "+++\nmodel = \"claude-a\"\nmax_tokens = 4096\n+++\nYou are Pip.\n";
    let writes = [
        (
            "write",
            "files_write",
            write(SETTINGS, "You answer questions about refunds.\n"),
        ),
        ("silent", "files_write", write(SILENT, nobodys)),
    ];
    turn(&world, 3, &writes);
    let script = json!({ "calls": PROGRAM, "config": SETTINGS });
    let changes = json!([{ "script": script }]);
    let set = json!({ "set_account": { "account": world.agent, "changes": changes } });
    let ask = json!({ "ask_from": {
        "target": { "op": { "program": identity::PROGRAM, "payload": set } },
        "why": "Pip starts to answer you.",
        "signers": [world.ada],
        "from": "",
    } });
    let sent = |program: &str, op: Value| json!({ "program": program, "op": op });
    let script = json!({ "calls": PROGRAM, "config": SILENT });
    let changes = json!([{ "script": script }]);
    let silent = json!({ "set_account": { "account": world.agent, "changes": changes } });
    let calls = [
        (
            "unanswered",
            "network_call",
            sent(identity::PROGRAM, silent),
        ),
        ("sent", "network_call", sent(identity::PROGRAM, set)),
        ("asked", "network_call", sent(approvals::PROGRAM, ask)),
    ];
    turn(&world, 6, &calls);
    for call in ["sent", "asked"] {
        let refusal = refused(chain, thread, call);
        let said = format!("{SETTINGS} does not read as an agent's settings");
        assert!(refusal.contains(&said), "{refusal}");
        assert!(
            refusal.contains("does not open with a +++ line"),
            "{refusal}"
        );
    }
    let refusal = refused(chain, thread, "unanswered");
    let said = format!("{SILENT} names no provider, and an agent run from it answers nobody");
    assert!(refusal.contains(&said), "{refusal}");
}

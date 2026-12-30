//! `network_encode`: an agent's JSON op comes back as the bytes its program decodes, the bytes
//! network_call would send for it, those bytes come back as the op, and a program's op that does
//! not read is refused. An op it carries for another program is written as that op, and a refusal
//! for want of a signature ends with the request that asks for it, whether the agent wrote the op or
//! a tool file sent it.
use ::program::schema::interface;
use programs::Programs;

use super::blob_put::{json_of, pods, ran};
use super::*;
use crate::schema::tests::{described_code, listed, packed, tooled};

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
    let mut answered = json_of(chain, thread, "e1");
    let note = answered.as_object_mut().unwrap().remove("note").unwrap();
    assert!(note.to_string().contains("nobody is asked yet"), "{note}");
    assert_eq!(
        answered,
        json!({ "program": egress::PROGRAM, "op": "register", "hex": abi::hex(&bytes), "len": bytes.len() })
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

#[test]
fn a_refused_op_ends_with_one_that_reads_and_a_broken_string_with_why_it_does_not() {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    let described = described_code(
        &interface::<Egress>(),
        &<Egress as ::program::Program>::tools(),
    );
    listed(&world.chain, &[(egress::PROGRAM, described)]);
    let chain = &world.chain;
    let thread = world.opened("m1", "encode by guess", Some(WINDOW));
    let guessed = json!({ "program": egress::PROGRAM, "op": { "register": { "name": "quiet" } } });
    let written =
        json!({ "program": egress::PROGRAM, "op": "{\"register\": {\"service\": \"quiet\"}" });
    let one_too_many =
        json!({ "program": egress::PROGRAM, "op": "{\"register\": {\"service\": \"quiet\"}}}" });
    let beside = json!({ "register": { "service": "quiet" }, "cursor": "00" });
    let beside = json!({ "program": egress::PROGRAM, "op": beside });
    let calls = [
        ("guessed", "network_encode", guessed),
        ("written", "network_encode", written),
        ("beside", "network_encode", beside),
        ("one_too_many", "network_encode", one_too_many),
    ];
    ran(chain, 3, &calls);
    assert_eq!(json_of(chain, thread, "one_too_many")["op"], "register");
    let (beside, failed) = result_of(chain, thread, "beside");
    let shown = beside.contains("An example to edit: {\"register\"");
    assert!(failed && shown, "{beside}");
    let (guessed, _) = result_of(chain, thread, "guessed");
    assert!(guessed.contains(" What it does: "), "{guessed}");
    let example = guessed
        .split_once("An example to edit: ")
        .map(|(_, example)| serde_json::from_str::<Value>(example).unwrap())
        .expect("the refusal ends with an example");
    assert!(example["register"]["service"].is_string(), "{guessed}");
    let (written, _) = result_of(chain, thread, "written");
    assert!(written.contains("Give op as an object"), "{written}");
}

// A network whose approvals program takes requests, with each program an op here names listed.
fn signing() -> World {
    let world = unlisted();
    listed(&world.chain, &codes());
    world
}

fn unlisted() -> World {
    let roles = ::program::MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM);
    let roles = ::program::MockHost::roles_and(roles, abi::role::CROSSPOND, "crosspond");
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<super::listen::Heard>("crosspond");
    world.chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    world.chain.seat::<Programs>(programs::PROGRAM);
    world
}

fn codes() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (egress::PROGRAM, packed::<Egress>()),
        (approvals::PROGRAM, packed::<approvals::Approvals>()),
        (files::PROGRAM, tooled::<files::Files>()),
        (PROGRAM, packed::<Harness>()),
        ("valset", packed::<Valset>()),
        ("access", packed::<access::Access>()),
        (ownership::PROGRAM, packed::<ownership::Ownership>()),
    ]
}

struct TwoValidate;

impl ::program::Program for TwoValidate {
    const NAME: &'static str = "valset";
    type Op = validators_role::Op;
    type Query = validators_role::Query;
    type Reply = validators_role::Reply;

    fn execute(_: &::program::ExecCtx, _: Self::Op) -> Result<(), ::program::Error> {
        Ok(())
    }

    fn query(
        ctx: &::program::QueryCtx,
        asked: Self::Query,
    ) -> Result<Self::Reply, ::program::Error> {
        let votes = |key: &[u8]| {
            let asked = identity::Query::OfKey { key: key.to_vec() };
            let votes = match ctx.query(identity::PROGRAM, &asked)? {
                identity::Reply::Number(account) => account,
                other => panic!("{other:?}"),
            };
            Ok(validators_role::Voter {
                key: key.to_vec(),
                computer: votes,
                votes,
            })
        };
        let voters = [ADA, BO].map(votes).into_iter();
        let network = validators_role::mock::Network {
            voters: voters.collect::<Result<_, ::program::Error>>()?,
            ..validators_role::mock::Network::of([])
        };
        network.answer(asked)
    }
}

struct TurnsTheWebOffInstead;

impl ::program::Program for TurnsTheWebOffInstead {
    const NAME: &'static str = "instead";
    type Op = egress::Op;
    type Query = egress::Query;
    type Reply = egress::Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn execute(ctx: &::program::ExecCtx, _: Self::Op) -> Result<(), ::program::Error> {
        let ask = ctx
            .env()
            .ask_to_vote_instead(abi::role::EGRESS, &abi::encode(&off()));
        Err(::program::unauthorized(format!("the web is on. {ask}")))
    }

    fn query(_: &::program::QueryCtx, _: Self::Query) -> Result<Self::Reply, ::program::Error> {
        Err(::program::invalid("it only refuses"))
    }
}

fn hex_of(chain: &MockChain, thread: u64, call: &str) -> String {
    let answered = json_of(chain, thread, call);
    answered["hex"].as_str().unwrap().to_owned()
}

fn off() -> egress::Op {
    egress::Op::Servers {
        service: egress::HTTP.into(),
        servers: egress::Servers::Nobody,
    }
}

#[test]
fn an_op_inside_an_op_is_written_as_the_op_it_is_beside_its_program_or_role() {
    let world = signing();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask for the web off", Some(WINDOW));
    let off_as_json = json!({ "servers": { "service": "http", "servers": "nobody" } });
    let ask = |target: Value| {
        let ask =
            json!({ "target": target, "why": "Turns the web off.", "signers": [1], "from": "" });
        json!({ "program": approvals::PROGRAM, "op": { "ask_from": ask } })
    };
    let of_a_program = json!({ "op": { "program": egress::PROGRAM, "payload": off_as_json } });
    let of_a_role = json!({ "vote": { "role": abi::role::EGRESS, "op": off_as_json } });
    let one = json!({ "program": egress::PROGRAM, "payload": off_as_json });
    let several = json!({ "ops": [one, { "program": egress::PROGRAM, "payload": abi::hex(&abi::encode(&off())) }] });
    let calls = [
        ("program", "network_encode", ask(of_a_program)),
        ("role", "network_encode", ask(of_a_role)),
        ("several", "network_encode", ask(several)),
    ];
    ran(chain, 3, &calls);
    let payload = abi::encode(&off());
    let sent = |target| {
        abi::hex(&abi::encode(&approvals::Op::AskFrom {
            target,
            why: "Turns the web off.".into(),
            signers: vec![1],
            from: String::new(),
        }))
    };
    let op = approvals::ProgramOp {
        program: egress::PROGRAM.into(),
        payload: payload.clone(),
    };
    let of_a_program = approvals::Target::Op {
        program: op.program.clone(),
        payload: payload.clone(),
    };
    let of_a_role = approvals::Target::Vote {
        role: abi::role::EGRESS.into(),
        op: payload,
    };
    let several = approvals::Target::Ops(vec![op.clone(), op]);
    assert_eq!(hex_of(chain, thread, "program"), sent(of_a_program));
    assert_eq!(hex_of(chain, thread, "role"), sent(of_a_role));
    assert_eq!(hex_of(chain, thread, "several"), sent(several));
    let holds = |call: &str, at: &str| {
        let answered = json_of(chain, thread, call);
        let held = json!([{ "at": at, "program": egress::PROGRAM, "op": "servers" }]);
        assert_eq!(answered["holds"], held, "{call}");
    };
    holds("program", "op.ask_from.target.op.payload");
    holds("role", "op.ask_from.target.vote.op");
    holds("several", "op.ask_from.target.ops[0].payload");
}

#[test]
fn an_op_a_reply_holds_as_bytes_is_read_beside_it() {
    let world = signing();
    let chain = &world.chain;
    let thread = world.opened("m1", "turn the web off later", Some(WINDOW));
    let off_as_json = json!({ "servers": { "service": "http", "servers": "nobody" } });
    let book = json!({ "book": {
        "height": 4_000,
        "target": egress::PROGRAM,
        "payload": off_as_json,
        "thread": null,
    } });
    let book = json!({ "program": PROGRAM, "op": book });
    ran(chain, 3, &[("book", "network_call", book)]);
    let entry = json_of(chain, thread, "book")["returned"].clone();
    let asked = json!({ "program": PROGRAM, "query": { "booking": { "entry": entry } } });
    ran(chain, 5, &[("read", "network_query", asked)]);
    let read = json_of(chain, thread, "read");
    let payload = &read["reply"]["booking"]["payload"];
    assert_eq!(*payload, abi::hex(&abi::encode(&off())), "{read}");
    let held = json!([{
        "at": "reply.booking.payload",
        "program": egress::PROGRAM,
        "op": off_as_json,
    }]);
    assert_eq!(read["holds"], held);
}

#[test]
fn an_op_inside_an_op_is_refused_where_two_programs_stand_beside_it_or_it_does_not_fit() {
    let world = signing();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask for the web off", Some(WINDOW));
    let off_as_json = json!({ "servers": { "service": "http", "servers": "nobody" } });
    let ask = |target: Value| {
        let ask = json!({ "target": target, "why": "", "signers": [1], "from": "" });
        json!({ "program": approvals::PROGRAM, "op": { "ask_from": ask } })
    };
    let two = json!({ "choice": {
        "program": egress::PROGRAM,
        "key": "valset",
        "approve": off_as_json,
        "decline": off_as_json,
    } });
    let guessed = json!({ "op": {
        "program": egress::PROGRAM,
        "payload": { "servers": { "name": "http" } },
    } });
    let key = json!({ "program": files::PROGRAM, "key": { "hex": "2f" }, "policy": 1 });
    let key = json!({ "program": ownership::PROGRAM, "op": { "relink": key } });
    let calls = [
        ("two", "network_encode", ask(two)),
        ("guessed", "network_encode", ask(guessed)),
        ("key", "network_encode", key),
    ];
    ran(chain, 3, &calls);
    let (two, failed) = result_of(chain, thread, "two");
    assert!(failed && two.contains("does not say whose"), "{two}");
    let (guessed, failed) = result_of(chain, thread, "guessed");
    let whose = format!(
        "op.ask_from.target.op.payload is an op of {}",
        egress::PROGRAM
    );
    assert!(failed && guessed.contains(&whose), "{guessed}");
    let (key, failed) = result_of(chain, thread, "key");
    assert!(failed && key.contains("bytes as hex"), "{key}");
    assert!(!key.contains("is an op of"), "{key}");
}

#[test]
fn an_example_shows_the_op_it_carries_and_reads_back() {
    let world = signing();
    let chain = &world.chain;
    let thread = world.opened("m1", "how do I vote?", Some(WINDOW));
    let bytes = abi::encode(&approvals::Op::AskFrom {
        target: approvals::Target::Vote {
            role: abi::role::EGRESS.into(),
            op: abi::encode(&off()),
        },
        why: "Turns the web off.".into(),
        signers: vec![1],
        from: String::new(),
    });
    let back = json!({ "program": approvals::PROGRAM, "payload": abi::hex(&bytes) });
    ran(chain, 3, &[("back", "network_encode", back)]);
    let read = json_of(chain, thread, "back");
    let voted = &read["op"]["ask_from"]["target"]["vote"]["op"];
    assert_eq!(
        *voted,
        json!({ "servers": { "service": "http", "servers": "nobody" } })
    );
    let again = json!({ "program": approvals::PROGRAM, "op": read["op"] });
    ran(chain, 5, &[("again", "network_encode", again)]);
    assert_eq!(hex_of(chain, thread, "again"), abi::hex(&bytes));
}

#[test]
fn a_refusal_that_says_who_signs_ends_with_the_request_that_asks_them() {
    let world = signing();
    let chain = &world.chain;
    let thread = world.opened(
        "m1",
        "guard scout's file, and turn the web off",
        Some(WINDOW),
    );
    let guard = json!({ "guard": { "path": CONFIG } });
    let off_as_json = json!({ "servers": { "service": "http", "servers": "nobody" } });
    let calls = [
        (
            "guard",
            "network_call",
            json!({ "program": files::PROGRAM, "op": guard }),
        ),
        (
            "off",
            "network_call",
            json!({ "program": egress::PROGRAM, "op": off_as_json }),
        ),
    ];
    ran(chain, 3, &calls);
    let request = |call: &str| -> Value {
        let (refused, failed) = result_of(chain, thread, call);
        assert!(failed, "{call}: {refused}");
        let (_, ready) = refused
            .split_once("is written: ")
            .unwrap_or_else(|| panic!("{call} ends with no request: {refused}"));
        serde_json::from_str(ready).unwrap()
    };
    let guarded = request("guard");
    assert_eq!(guarded["program"], approvals::PROGRAM);
    let ask = &guarded["op"]["ask_from"];
    let target = json!({ "op": { "program": files::PROGRAM, "payload": guard } });
    assert_eq!(ask["target"], target);
    assert_eq!(ask["signers"], json!([world.ada]));
    let from = ask["from"].as_str().unwrap();
    assert!(
        from.starts_with("duck://") && from.ends_with("/general/1"),
        "the message that asked is named after it was answered: {from}"
    );
    let voted = &request("off")["op"]["ask_from"];
    let target = json!({ "vote": { "role": abi::role::EGRESS, "op": off_as_json } });
    assert_eq!(voted["target"], target);
    assert!(voted["signers"][0].is_string(), "{voted}");
    ran(chain, 5, &[("asks", "network_encode", guarded)]);
    json_of(chain, thread, "asks");
}

#[test]
fn a_vote_to_send_instead_is_asked_as_a_vote_of_every_voter() {
    let mut world = unlisted();
    world.chain.seat::<TwoValidate>("valset");
    world.chain.seat::<TurnsTheWebOffInstead>("instead");
    let mut codes = codes();
    codes.push(("instead", packed::<TurnsTheWebOffInstead>()));
    listed(&world.chain, &codes);
    let chain = &world.chain;
    let thread = world.opened("m1", "turn the web off", Some(WINDOW));
    let sent = json!({ "program": "instead", "op": { "register": { "service": "quiet" } } });
    ran(chain, 3, &[("off", "network_call", sent)]);
    let (refused, failed) = result_of(chain, thread, "off");
    assert!(failed, "{refused}");
    let (_, ready) = (refused.split_once("is written: ")).expect("it ends with a request");
    let request: Value = serde_json::from_str(ready).unwrap();
    let ask = &request["op"]["ask_from"];
    let off_as_json = json!({ "servers": { "service": "http", "servers": "nobody" } });
    let target = json!({ "vote": { "role": abi::role::EGRESS, "op": off_as_json } });
    assert_eq!(ask["target"], target);
    assert_eq!(ask["signers"], json!([world.ada, world.bo]));
}

#[test]
fn a_write_list_on_another_accounts_path_is_refused_with_the_request_its_owner_signs() {
    let mut world = signing();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let thread = world.opened("m1", "let scout write its file too", Some(WINDOW));
    let signed_by_ada = |call: &str, height: u64, list: Value| {
        let set = json!({ "path": CONFIG, "write": list });
        ran(chain, height, &[(call, "files_set_list", set)]);
        let (refused, failed) = result_of(chain, thread, call);
        assert!(
            failed && refused.starts_with(code::UNAUTHORIZED),
            "{refused}"
        );
        let (_, ready) = refused
            .split_once("is written: ")
            .unwrap_or_else(|| panic!("no request: {refused}"));
        let request: Value = serde_json::from_str(ready).unwrap();
        let asked = &request["op"]["ask_from"];
        assert_eq!(asked["signers"], json!([world.ada]));
        let op = &asked["target"]["op"];
        assert!(op["payload"].is_object(), "{refused}");
        let whose = format!("{{\"program\":{},\"payload\":", op["program"]);
        assert!(
            ready.contains(&whose),
            "an op says whose it is before what it does: {ready}"
        );
        let asks = format!("{call}_asks");
        ran(
            chain,
            height + 2,
            &[(asks.as_str(), "network_encode", request.clone())],
        );
        let hex = hex_of(chain, thread, &asks);
        let asked: approvals::Op = abi::decode(&abi::unhex(&hex).unwrap()).unwrap();
        let approvals::Op::AskFrom { target, .. } = asked else {
            panic!("{asked:?}");
        };
        let approvals::Target::Op { program, payload } = target else {
            panic!("{target:?}");
        };
        let sent = chain.submit_raw(signed(ADA), program, &payload);
        sent.unwrap_or_else(|refused| panic!("{refused:?}"));
    };
    let scout_too = json!({ "who": "listed_write_everyone_reads", "accounts": [world.agent] });
    signed_by_ada("listed", 3, scout_too);
    let guard = guard_of(chain, CONFIG);
    assert_eq!(guard.owner, ownership::Party::Account(world.ada));
    let agent = ownership::Party::Account(world.agent);
    assert_eq!(guard.write, ownership::Writers::Listed(vec![agent]));

    signed_by_ada("open", 7, json!({ "who": "everyone_writes" }));
    let guard = guard_of(chain, CONFIG);
    assert_eq!(guard.write, ownership::Writers::Anyone);
}

#[test]
fn a_change_of_anothers_write_list_that_takes_out_nobody_is_put_before_nobody() {
    let mut world = signing();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let thread = world.opened("m1", "take Bo off its file", Some(WINDOW));
    let guard = files::Op::Guard {
        path: CONFIG.into(),
    };
    chain.submit(signed(ADA), files::PROGRAM, &guard).unwrap();
    let lists_bo = ownership::Op::AmendItem {
        program: files::PROGRAM.into(),
        key: files::guard_key(CONFIG),
        name: CONFIG.into(),
        add: vec![ownership::Party::Account(world.bo)],
        remove: Vec::new(),
        like: None,
    };
    let listed = chain.submit(signed(ADA), ownership::PROGRAM, &lists_bo);
    listed.unwrap();
    let without = |call: &str, height: u64, gone: u64| {
        let set = json!({ "path": CONFIG, "remove": { "accounts": [gone] } });
        ran(chain, height, &[(call, "files_set_list", set)]);
        let (refused, failed) = result_of(chain, thread, call);
        assert!(failed, "{refused}");
        refused
    };
    let itself = without("itself", 3, world.agent);
    assert!(itself.starts_with(code::INVALID_INPUT), "{itself}");
    let bo = format!("account {}", world.bo);
    assert!(itself.contains(&bo), "it says who is listed: {itself}");
    assert!(!itself.contains("is written: "), "{itself}");
    let bo = without("bo", 5, world.bo);
    assert!(bo.starts_with(code::UNAUTHORIZED), "{bo}");
    assert!(bo.contains("is written: "), "{bo}");
}

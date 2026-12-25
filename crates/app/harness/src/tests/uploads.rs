//! What an agent's ops put in blobs stands while the conversation that sent them is open, a command of
//! it runs or a run it booked is to come, and is then ended as the agent: a part and a pack whatever
//! holds them, any other kind only where a program does.
use ::program::schema::{Table, interface, table_at};
use ::program::{ExecCtx, MockHost, Program, QueryCtx, Range, Ticket, invalid};
use awaits_contract::Resolve as _;
use blob::contract::{Bundle, Custody, Entry, Op as Blobs, Query as Asked, Reply as Told};

use super::schedule::{book, refused, schemed_beside, succeeded, turn};
use super::service_tools::{asked, event, local};
use super::*;
use crate::schema::tests::code_with;
use crate::uploads::UPLOADS;

const BLOBS: &str = "blobs";
const PUT: &[u8] = b"put/";
const ENDED: &[u8] = b"ended/";
const LATE: &str = "late";
const OWED: store::Item<Ticket> = store::Item::new("owed");

struct Shelf;

fn put_key(n: u64) -> Vec<u8> {
    [PUT, &n.to_be_bytes()].concat()
}

impl Program for Shelf {
    const NAME: &'static str = BLOBS;
    type Op = Blobs;
    type Query = Asked;
    type Reply = Told;
    const TABLES: &'static [Table] = &[
        table_at::<Bundle>(PUT),
        table_at::<(u64, Blobs)>(ENDED),
        OWED.table(),
    ];

    fn execute(ctx: &ExecCtx, op: Blobs) -> Result<(), Error> {
        let by = ctx.sender_account()?;
        match op {
            Blobs::Put { blobs } if blobs.is_empty() => Err(invalid("a bundle names a blob")),
            Blobs::Put { blobs } => {
                let n = ctx.scan(Range::prefix(PUT)).len() as u64 + 1;
                if blobs[0].kind == LATE {
                    OWED.put(ctx, &ctx.defer()?);
                }
                let bundle = Bundle {
                    putter: by,
                    height: ctx.env().height,
                    blobs,
                    custody: Custody::Held { since: 1 },
                };
                ctx.put(put_key(n), &bundle);
                ctx.set_return_data(abi::encode(&n));
                Ok(())
            }
            end @ (Blobs::Taken { .. } | Blobs::Release { .. }) => {
                let n = ctx.scan(Range::prefix(ENDED)).len() as u64;
                ctx.put([ENDED, &n.to_be_bytes()].concat(), &(by, end));
                Ok(())
            }
            Blobs::Receipt { bundle } => {
                let ticket = OWED.get(ctx)?.unwrap();
                ctx.resolve(ticket, Ok(abi::encode(&bundle))).map(drop)
            }
            _ => Err(invalid("the shelf takes bundles, receipts and ends")),
        }
    }

    fn query(ctx: &QueryCtx, query: Asked) -> Result<Told, Error> {
        let Asked::Bundle { n } = query else {
            return Ok(Told::Held(None));
        };
        let mut bundles = ctx.scan(Range::prefix(put_key(n)));
        let bundle = bundles
            .pop()
            .map(|entry| abi::decode(&entry.value).unwrap());
        Ok(Told::Bundle(bundle))
    }
}

fn shelved() -> World {
    let mut world = schemed_beside(vec![(BLOBS, code_with(&interface::<Shelf>()))]);
    world.chain.seat::<Shelf>(BLOBS);
    world
}

fn entry(kind: &str, body: &str) -> Entry {
    let framed = blob::frame(kind, body.as_bytes()).unwrap();
    Entry::of(&framed).unwrap()
}

fn put(entries: &[Entry]) -> Value {
    let blobs: Vec<Value> = entries
        .iter()
        .map(|entry| {
            let id = json!({ "sha256": abi::hex(entry.id.digest()) });
            json!({ "id": id, "kind": entry.kind, "len": entry.len })
        })
        .collect();
    json!({ "program": BLOBS, "op": { "put": { "blobs": blobs } } })
}

fn ended(chain: &MockChain) -> Vec<(u64, Blobs)> {
    let shelf = chain.host(BLOBS).exec(MockHost::env(BLOBS));
    let ends = shelf.scan(Range::prefix(ENDED));
    let read = ends.iter().map(|entry| abi::decode(&entry.value));
    read.collect::<Result<_, _>>().unwrap()
}

fn release(n: u64, kind: &str) -> Blobs {
    Blobs::Release {
        from: n,
        to: n + 1,
        kind: kind.to_owned(),
    }
}

fn closed(chain: &MockChain, thread: u64) {
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
}

fn pass(chain: &MockChain, blocks: u64) {
    let env = chain.env(PROGRAM);
    chain.at(env.height + blocks, env.time);
}

fn rests(chain: &MockChain) {
    pass(chain, 1);
    while !called(chain).is_empty() {
        let seen = json!([{ "type": "text", "text": "Seen." }]);
        model_says(chain, seen, "end_turn");
        pass(chain, 1);
    }
}

fn noted(chain: &MockChain) -> usize {
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    UPLOADS.all(&exec).unwrap().len()
}

#[test]
fn what_an_agent_put_is_ended_as_the_agent_once_its_conversation_closed() {
    let world = shelved();
    let chain = &world.chain;
    let thread = world.opened("m1", "push it", Some(WINDOW));
    let chunk = entry(files::CHUNK, "a file");
    let entries = [
        entry(PART, "a run"),
        entry(forge::PACK_KIND, "a push"),
        chunk.clone(),
    ];
    let calls = [
        ("c1", "network_call", put(&entries)),
        ("c2", "network_call", put(&[])),
    ];
    turn(&world, 3, &calls);
    succeeded(chain, thread, "c1");
    refused(chain, thread, "c2");
    assert_eq!(noted(chain), 1, "a refused put left nothing to end");
    rests(chain);
    assert!(ended(chain).is_empty(), "an open conversation may use them");

    closed(chain, thread);
    assert!(ended(chain).is_empty(), "the close's block leaves them");
    pass(chain, 2);
    let taken = Blobs::Taken {
        blobs: vec![chunk.id],
    };
    let ends = [release(1, PART), release(1, forge::PACK_KIND), taken];
    assert_eq!(ended(chain), ends.map(|end| (world.agent, end)));
    assert_eq!(noted(chain), 0);
}

#[test]
fn a_block_ends_a_page_of_uploads_and_passes_over_one_blobs_keeps_no_more() {
    let world = shelved();
    let chain = &world.chain;
    let thread = world.opened("m1", "run them", Some(WINDOW));
    let ids: Vec<String> = (1..=10).map(|n| format!("c{n}")).collect();
    let calls: Vec<(&str, &str, Value)> = ids
        .iter()
        .map(|id| (id.as_str(), "network_call", put(&[entry(PART, id)])))
        .collect();
    turn(&world, 3, &calls);
    rests(chain);
    assert_eq!(noted(chain), 10);
    let shelf = chain.host(BLOBS).exec(MockHost::env(BLOBS));
    shelf.delete(put_key(2));

    closed(chain, thread);
    pass(chain, 2);
    assert_eq!((noted(chain), ended(chain).len()), (2, 7));
    pass(chain, 1);
    assert_eq!((noted(chain), ended(chain).len()), (0, 9));
}

#[test]
fn a_closed_conversations_uploads_stand_while_a_command_of_it_runs() {
    let world = local(shelved());
    let chain = &world.chain;
    let thread = world.opened("m1", "push it", Some(WINDOW));
    let calls = [
        ("c1", "network_call", put(&[entry(PART, "a run")])),
        ("b1", "bash", json!({ "command": "cargo test" })),
    ];
    turn(&world, 3, &calls);
    rests(chain);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();

    closed(chain, thread);
    pass(chain, 2);
    assert_eq!((noted(chain), ended(chain).len()), (1, 0));
    event(chain, &row, 0, "event: ended\ndata: {\"exit_code\": 0}");
    pass(chain, 2);
    assert_eq!(ended(chain), [(world.agent, release(1, PART))]);
    assert_eq!(noted(chain), 0);
}

#[test]
fn a_closed_conversations_uploads_stand_until_the_run_it_booked_ran() {
    let world = shelved();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask it at block 20", Some(WINDOW));
    let calls = [
        ("c1", "network_call", put(&[entry(PART, "a run")])),
        ("b1", "schedule_run", book(20, "general", "later")),
    ];
    turn(&world, 3, &calls);
    succeeded(chain, thread, "b1");
    rests(chain);

    closed(chain, thread);
    chain.at(20, 0);
    assert_eq!((noted(chain), ended(chain).len()), (1, 0));
    pass(chain, 2);
    assert_eq!(ended(chain), [(world.agent, release(1, PART))]);
    assert_eq!(noted(chain), 0);
}

#[test]
fn an_upload_held_only_after_new_code_cut_its_call_off_is_kept_too() {
    let world = shelved();
    let chain = &world.chain;
    let thread = world.opened("m1", "push it", Some(WINDOW));
    let late = put(&[entry(LATE, "a push")]);
    turn(&world, 3, &[("c1", "network_call", late)]);
    chain.at(5, 0);
    chain.cancel_parked(PROGRAM);
    let resume = Op::Resume { thread };
    chain.submit(signed(ADA), PROGRAM, &resume).unwrap();
    chain.at(6, 0);
    assert_eq!(noted(chain), 0, "it is not held yet");
    let receipt = Blobs::Receipt { bundle: 1 };
    chain.submit(signed(ADA), BLOBS, &receipt).unwrap();
    chain.at(7, 0);
    chain.at(8, 0);
    succeeded(chain, thread, "c1");
    assert_eq!(noted(chain), 1);
}

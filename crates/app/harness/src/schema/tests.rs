use std::any::type_name;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Mutex;

use ::program::schema::interface;
use ::program::section::{CUSTOM, MODULE};
use ::program::tools::Tools;
use ::program::{MockChain, Program};
use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use borsh_json::discover;
use programs::{Entry, Genesis, Programs};

use super::*;

fn leb(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        match value {
            0 => {
                out.push(byte);
                return out;
            }
            _ => out.push(byte | 0x80),
        }
    }
}

pub(crate) fn module(customs: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = MODULE.to_vec();
    out.extend([1, 1, 0]);
    for (name, payload) in customs {
        let mut body = leb(name.len());
        body.extend(name.as_bytes());
        body.extend(*payload);
        out.push(CUSTOM);
        out.extend(leb(body.len()));
        out.extend(body);
    }
    out
}

pub(crate) fn code_with(schema: &BorshSchemaContainer) -> Vec<u8> {
    let view = vec![7u8; 300];
    let encoded = borsh::to_vec(schema).unwrap();
    module(&[
        ("ducktape.view", &view),
        (SECTION, &encoded),
        ("ducktape.describe", b"after"),
    ])
}

fn said_once<P>(with_tools: bool, say: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
    static SAID: Mutex<BTreeMap<(&str, bool), Vec<u8>>> = Mutex::new(BTreeMap::new());
    let which = (type_name::<P>(), with_tools);
    let said = SAID.lock().unwrap().get(&which).cloned();
    said.unwrap_or_else(|| {
        let code = say();
        SAID.lock().unwrap().insert(which, code.clone());
        code
    })
}

pub(crate) fn packed<P: Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    said_once::<P>(false, || code_with(&interface::<P>()))
}

fn carried<P: Program>() -> borsh_json::Schema
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let section = borsh::to_vec(&interface::<P>()).unwrap();
    borsh_json::Schema::read(&section).unwrap()
}

// Code as founding packs it: the schema, and the tools section `tools` tells.
pub(crate) fn described_code(schema: &BorshSchemaContainer, tools: &Tools) -> Vec<u8> {
    let encoded = borsh::to_vec(schema).unwrap();
    let interface = Interface::read(&encoded).unwrap();
    let told = borsh_json::tools::section(&interface, tools).unwrap();
    module(&[(SECTION, &encoded), (::program::tools::SECTION, &told)])
}

pub(crate) fn tooled_code(
    schema: &BorshSchemaContainer,
    files: ::program::tools::ToolFiles,
) -> Vec<u8> {
    let encoded = borsh::to_vec(schema).unwrap();
    let files = borsh::to_vec(files).unwrap();
    module(&[
        (SECTION, &encoded),
        (::program::tools::FILES_SECTION, &files),
    ])
}

/// The code of a program that brings agents' tools, as it is packed with them.
pub(crate) fn tooled<P: Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    said_once::<P>(true, || tooled_code(&interface::<P>(), P::TOOL_FILES))
}

pub(crate) fn listed(chain: &MockChain, codes: &[(&str, Vec<u8>)]) {
    let unnamed = crate::tests::always_there()
        .filter(|there| !codes.iter().any(|(program, _)| program == there))
        .map(|there| (there, module(&[])));
    let codes: Vec<(&str, Vec<u8>)> = codes.iter().cloned().chain(unnamed).collect();
    let programs = codes
        .iter()
        .map(|(program, code)| Entry {
            program: (*program).into(),
            code: chain.put_blob(programs::CODE_KIND, code.clone()).unwrap(),
            params: match *program {
                files::PROGRAM => crate::tests::files_params(),
                chat::PROGRAM | ::conversations::PROGRAM => crate::tests::chat_params(),
                _ => Vec::new(),
            },
        })
        .collect();
    let genesis = Genesis {
        programs,
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Programs>(programs::PROGRAM);
    chain.seat::<crate::Harness>(crate::PROGRAM);
    let codes = [
        ("chat", packed::<chat::Chat>()),
        ("plain", module(&[("ducktape.view", b"view")])),
        ("text", b"not a module".to_vec()),
        ("broken", module(&[(SECTION, b"\x05")])),
    ];
    listed(&chain, &codes);
    chain
}

fn asked(chain: &MockChain, program: &str) -> Result<Interface, Error> {
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    schema_of(&ctx, program)
}

#[test]
fn the_schema_section_is_found_among_the_codes_sections_and_names_op_query_and_reply() {
    let chain = chain();
    let found = asked(&chain, "chat").unwrap();
    assert_eq!(found.schema, carried::<chat::Chat>());
    assert_eq!(
        (
            found.op.as_str(),
            found.query.as_str(),
            found.reply.as_str()
        ),
        ("Op", "Query", "Reply")
    );
}

#[test]
fn a_program_without_a_readable_schema_says_why() {
    let chain = chain();
    let code_of = |program: &str| asked(&chain, program).err().map(|error| error.code);
    assert_eq!(code_of("plain"), Some(code::UNSUPPORTED.to_owned()));
    assert_eq!(code_of("text"), Some(code::UNSUPPORTED.to_owned()));
    assert_eq!(code_of("broken"), Some(code::CORRUPT.to_owned()));
    assert_eq!(code_of("absent"), Some(code::UNKNOWN_PROGRAM.to_owned()));
    assert_eq!(
        code_of("Not A Name"),
        Some(code::UNKNOWN_PROGRAM.to_owned())
    );
}

#[test]
fn a_program_asked_under_an_owner_it_lacks_is_told_by_the_id_it_runs_as() {
    let refused = asked(&chain(), "ducktape-industries/chat").err();
    let said = "no program named ducktape-industries/chat runs on this network, but chat does";
    assert_eq!(refused.map(|error| error.message), Some(said.to_owned()));
}

#[test]
fn an_interface_read_in_a_frame_is_kept_so_the_next_read_takes_nothing_from_the_code() {
    let chain = chain();
    let host = chain.host(crate::PROGRAM);
    let ctx = host.exec(chain.env(crate::PROGRAM));
    schema_of(&ctx, "chat").unwrap();
    let read = host.borrow().work.blob_reads;
    let again = schema_of(&ctx, "chat").unwrap();
    assert_eq!(
        host.borrow().work.blob_reads,
        read,
        "the second read went to the code blob"
    );
    assert_eq!(again.schema, carried::<chat::Chat>());
}

#[test]
fn a_kept_interface_is_read_again_from_new_code() {
    let chain = chain();
    let host = chain.host(crate::PROGRAM);
    let ctx = host.exec(chain.env(crate::PROGRAM));
    schema_of(&ctx, "chat").unwrap();
    let newer = packed::<crate::Harness>();
    let newer = chain.put_blob(programs::CODE_KIND, newer).unwrap();
    let read = schema_in(&ctx, "chat", newer).unwrap();
    assert_eq!(read.schema, carried::<crate::Harness>());
}

#[test]
fn the_first_query_and_program_listing_read_no_code_even_on_a_cold_cache() {
    let mut chain = MockChain::default();
    chain.seat::<Programs>(programs::PROGRAM);
    chain.seat::<crate::Harness>(crate::PROGRAM);
    let packed = described_code(
        &interface::<chat::Chat>(),
        &<chat::Chat as Program>::tools(),
    );
    listed(&chain, &[("chat", packed)]);
    let host = chain.host(crate::PROGRAM);
    let ctx = host.query(chain.env(crate::PROGRAM));
    let code = code_of(&ctx, "chat").unwrap();
    let reads = || {
        [crate::PROGRAM, programs::PROGRAM].map(|id| {
            let work = chain.host(id).borrow().work;
            (work.blob_gets, work.blob_stats, work.blob_reads)
        })
    };
    let before = reads();
    assert_eq!(
        schema_of(&ctx, "chat").unwrap().schema,
        carried::<chat::Chat>()
    );
    assert!(SECTIONS.all(&ctx).unwrap().is_empty());
    let ctx = host.exec(chain.env(crate::PROGRAM));
    crate::network_list::read(&ctx, "chat".into(), code).unwrap();
    assert!(!named_in(&ctx, "chat", code).unwrap().ops.is_empty());
    assert_eq!(SECTIONS.all(&ctx).unwrap().len(), Section::ALL.len());
    assert_eq!(reads(), before);
}

#[test]
fn a_frame_walks_a_code_once_for_all_it_reads_of_it() {
    let chain = chain();
    let host = chain.host(crate::PROGRAM);
    let ctx = host.exec(chain.env(crate::PROGRAM));
    let harness = crate::PROGRAM;
    let code = described_code(
        &interface::<crate::Harness>(),
        &<crate::Harness as Program>::tools(),
    );
    let code = chain.put_blob(programs::CODE_KIND, code).unwrap();
    schema_in(&ctx, harness, code).unwrap();
    let read = host.borrow().work.blob_reads;
    assert!(!told_in(&ctx, harness, code).unwrap().ops.is_empty());
    ends_in(&ctx, harness, code).unwrap();
    let brings = kept_section(&ctx, harness, code, Section::ToolFiles).unwrap();
    assert_eq!(brings, None);
    assert_eq!(
        host.borrow().work.blob_reads,
        read,
        "the code was walked again"
    );
}

#[test]
fn a_list_of_programs_reads_the_names_a_whole_reading_gives() {
    let chain = chain();
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    let code = described_code(
        &interface::<crate::Harness>(),
        &<crate::Harness as Program>::tools(),
    );
    let code = chain.put_blob(programs::CODE_KIND, code).unwrap();
    let whole = told_in(&ctx, crate::PROGRAM, code).unwrap();
    let named = named_in(&ctx, crate::PROGRAM, code).unwrap();
    let interface = schema_in(&ctx, crate::PROGRAM, code).unwrap();
    let names = |told: &Described, side: &str| {
        let index = discover::index(crate::PROGRAM, &interface, told);
        let names = index[side].as_object().unwrap().keys().cloned();
        names.collect::<Vec<String>>()
    };
    assert_eq!(named.about, whole.about);
    assert_eq!(names(&named, "ops"), names(&whole, "ops"));
    assert_eq!(names(&named, "queries"), names(&whole, "queries"));
    assert!(whole.ops.values().any(|op| op.deprecated.is_some()));
}

const RENAMED: &str = "o/chat";

thread_local! {
    static ROSTER: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

struct Renamed;

impl ::program::Program for Renamed {
    const NAME: &'static str = programs::PROGRAM;
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(_: &ExecCtx, _: programs::Op) -> Result<(), Error> {
        Err(::program::invalid("the renamed roster takes no op"))
    }

    fn query(_: &QueryCtx, query: programs::Query) -> Result<programs::Reply, Error> {
        match query {
            programs::Query::Program(asked) => {
                let named = match asked.as_str() {
                    "chat" => RENAMED.to_owned(),
                    _ => asked,
                };
                let entries = ROSTER.with(|roster| roster.borrow().clone());
                let entry = entries.into_iter().find(|entry| entry.program == named);
                Ok(programs::Reply::Program { height: 1, entry })
            }
            programs::Query::Carries { .. } => Err(Error::new(code::UNSUPPORTED, "no sections")),
            _ => Err(Error::new(code::UNKNOWN_PROGRAM, programs::PROGRAM)),
        }
    }
}

#[test]
fn a_program_asked_by_the_id_it_had_before_its_rename_is_found_under_its_new_id() {
    let mut chain = MockChain::default();
    chain.seat::<Renamed>(programs::PROGRAM);
    chain.seat::<crate::Harness>(crate::PROGRAM);
    let code = packed::<chat::Chat>();
    let code = chain.put_blob(programs::CODE_KIND, code).unwrap();
    let entry = Entry {
        program: RENAMED.into(),
        code,
        params: Vec::new(),
    };
    ROSTER.with(|roster| *roster.borrow_mut() = vec![entry]);
    let old = asked(&chain, "chat").unwrap();
    let new = asked(&chain, RENAMED).unwrap();
    assert_eq!(old.schema, carried::<chat::Chat>());
    assert_eq!(new.schema, old.schema);
    let absent = asked(&chain, "rooms").err().map(|error| error.code);
    assert_eq!(absent, Some(code::UNKNOWN_PROGRAM.to_owned()));
}

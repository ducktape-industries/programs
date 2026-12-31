use ::program::{Env, ExecCtx, MockHost, Origin, Program, code};
use serde_json::{Value, json};

use super::*;
use crate::tools::{self, Act, Seat};

const DESIGNER: AccountNumber = 30;

struct Lists;

impl Program for Lists {
    const NAME: &'static str = "access";
    type Op = ();
    type Query = access::Query;
    type Reply = access::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: access::Query) -> Result<access::Reply, Error> {
        let access::Query::Readable { reader } = query else {
            panic!("harness asks access only Readable, not {query:?}");
        };
        let designer = reader == access::Reader::Account(DESIGNER);
        let identity = MockHost::role(abi::role::IDENTITY).to_string();
        let unread = match designer {
            true => vec!["compute".to_owned(), ::files::PROGRAM.to_owned(), identity],
            false => Vec::new(),
        };
        Ok(access::Reply::Readable(access::Readable {
            account: None,
            unread,
        }))
    }
}

fn harness() -> Env {
    Env {
        origin: Origin::Root,
        sender: None,
        ..MockHost::env("harness")
    }
}

fn listed() -> MockHost {
    let host = MockHost::default();
    host.sibling::<Lists>(MockHost::role(abi::role::ACCESS), &MockHost::default());
    host
}

#[test]
fn a_read_runs_only_for_an_agent_the_read_lists_admit() {
    let host = listed();
    let ctx = host.query(harness());
    assert_eq!(read(&ctx, 21, "compute", |_| Ok(7)).unwrap(), 7);
    assert_eq!(read(&ctx, DESIGNER, "chat", |_| Ok(7)).unwrap(), 7);
    let kept = read::<u8>(&ctx, DESIGNER, "compute", |_| {
        panic!("a read the lists keep from the agent never runs")
    });
    assert_eq!(kept.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn every_tool_that_reads_files_or_accounts_refuses_an_agent_kept_from_them() {
    let host = listed();
    let asked = [
        ("image_view", json!({ "path": "/shared/a.png" })),
        ("blob_put", json!({ "kind": "part", "source": "/shared/a" })),
        ("network_accounts", json!({})),
        ("network_account", json!({ "number": 1 })),
    ];
    let seat = Seat {
        thread: 1,
        agent: DESIGNER,
        call: "toolu_1",
    };
    for (name, input) in asked {
        let entry = tools::find(name).unwrap_or_else(|| panic!("{name} is a tool"));
        let answered: Result<Value, Error> = match entry.act {
            Act::Look(look) => look(&host.query(harness()), &seat, input),
            Act::Read(read) => read(&host.query(harness()), &seat, input),
            Act::Run(run) | Act::Steps(run, _) => {
                run(&host.exec(harness()), &seat, input).map(|_| Value::Null)
            }
        };
        let refused = answered.err().map(|error| error.code);
        assert_eq!(refused.as_deref(), Some(code::UNAUTHORIZED), "{name}");
    }
}

#[test]
fn a_read_list_keeps_a_program_from_an_agent_under_either_of_its_names() {
    let host = listed();
    host.renamed("compute", "ducktape-industries/compute");
    let ctx = host.query(harness());
    let kept = read::<u8>(&ctx, DESIGNER, "ducktape-industries/compute", |_| {
        panic!("a read the lists keep from the agent never runs")
    });
    assert_eq!(kept.unwrap_err().code, code::UNAUTHORIZED);
}

//! The files_* tools as whoever sends them meets them, beside access and ownership: a file and its
//! write list set in one act, an edit held to what was read for it, what an op leaves told before it
//! runs, and what each reads as the JSON it shows.
use ::program::{MockChain, Origin, code};
use files_contract::tool::*;
use files_trait::{Left, What};
use serde_json::{Value, json};
use text_reads::edits::EditArg;

use super::guards::{ADA, BO, chain, record};
use super::*;

mod diff;
mod reads;
mod writes;

const ADA_S: u64 = 1;
const BO_S: u64 = 2;

fn sent(chain: &MockChain, key: &[u8], tool: ToolOp) -> Result<Value, Error> {
    let answer = chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &Op::Tool(tool))?;
    let ToolSaid { json } = abi::decode(&answer).unwrap();
    Ok(serde_json::from_str(&json).unwrap())
}

fn asked(chain: &MockChain, tool: ToolQuery) -> Result<(Value, bool), Error> {
    let Reply::Tool {
        json,
        found_nothing,
    } = chain.query(PROGRAM, &Query::Tool(tool))?
    else {
        panic!("Tool answers a tool");
    };
    Ok((serde_json::from_str(&json).unwrap(), found_nothing))
}

fn text(path: &str, content: &str) -> WriteArgs {
    WriteArgs {
        path: path.into(),
        content: Some(content.into()),
        link_to: None,
        executable: None,
        write: None,
        base: None,
        message: None,
    }
}

fn commit(chain: &MockChain, changes: Vec<Change>) -> BlobId {
    let Reply::Head(head) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("Head answers a snapshot");
    };
    let op = Op::Commit {
        base: head.map(|row| row.id),
        message: "work".into(),
        changes,
    };
    abi::decode(&(chain.submit(Origin::Signed(ADA.to_vec()), PROGRAM, &op)).unwrap()).unwrap()
}

fn put(chain: &MockChain, path: &str, bytes: &[u8], exec: bool, meta: &[(&str, &str)]) -> BlobId {
    let chunks = bytes
        .chunks(CHUNK_SIZE as usize)
        .map(|chunk| chain.put_blob(CHUNK, chunk.to_vec()).unwrap());
    let put = Change::Put {
        path: path.into(),
        exec,
        meta: (meta.iter())
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        content: Content::Chunks {
            size: bytes.len() as u64,
            chunks: chunks.collect(),
        },
    };
    commit(chain, vec![put])
}

fn read(path: &str) -> ReadArgs {
    ReadArgs {
        path: path.into(),
        snapshot: None,
        offset: None,
        length: None,
        lines: None,
        heading: None,
        whole: None,
    }
}

fn holds(chain: &MockChain, path: &str) -> Option<Value> {
    let (answer, _) = asked(chain, ToolQuery::Read(read(path))).ok()?;
    Some(answer["text"].clone())
}

fn for_accounts(accounts: &[u64]) -> WriteList {
    WriteList {
        who: Who::ListedWriteEveryoneReads,
        accounts: Some(accounts.to_vec()),
        programs: None,
        groups: None,
    }
}

fn set_list(path: &str) -> SetListArgs {
    SetListArgs {
        path: path.into(),
        write: None,
        add: None,
        remove: None,
    }
}

fn accounts(accounts: &[u64]) -> Option<Parties> {
    Some(Parties {
        accounts: Some(accounts.to_vec()),
        ..Parties::default()
    })
}

// who writes `path`, as ownership keeps it
fn governs(chain: &MockChain, path: &str) -> Option<ownership::Writers> {
    let asked = ownership::Query::Effective {
        program: PROGRAM.into(),
        key: guard_key(path),
    };
    let ownership::Reply::Policy(policy) = chain.query(ownership::PROGRAM, &asked).unwrap() else {
        panic!("Effective answers a policy");
    };
    policy.map(|policy| policy.write)
}

// the same, and as the program in the access role keeps it
fn lists(chain: &MockChain, path: &str) -> (Option<ownership::Writers>, Option<Ownership>) {
    let set = access::Query::List {
        program: PROGRAM.into(),
        key: path.into(),
    };
    let access::Reply::List(list) = chain.query("access", &set).unwrap() else {
        panic!("List answers a list");
    };
    (governs(chain, path), list)
}

fn both(accounts: &[u64]) -> (Option<ownership::Writers>, Option<Ownership>) {
    let kept = accounts.iter().copied().map(ownership::Party::Account);
    let beside_ada = std::iter::once(&ADA_S).chain(accounts).copied();
    (
        Some(ownership::Writers::Listed(kept.collect())),
        Some(Ownership::Listed(beside_ada.map(Party::Account).collect())),
    )
}

#[test]
fn a_file_and_its_write_list_are_one_act() {
    let chain = chain();
    let mut plan = text("/shared/plan.md", "the plan");
    plan.write = Some(for_accounts(&[BO_S]));
    let answer = sent(&chain, ADA, ToolOp::Write(plan.clone())).unwrap();
    assert_eq!(answer["write"], "set");
    assert_eq!(holds(&chain, "/shared/plan.md"), Some(json!("the plan")));
    assert_eq!(lists(&chain, "/shared/plan.md"), both(&[BO_S]));

    // the access role's program takes no group, and ownership knows no account 77
    let group = WriteList {
        groups: Some(vec![1]),
        ..for_accounts(&[])
    };
    for (path, list) in [
        ("/shared/group.md", group),
        ("/shared/nobody.md", for_accounts(&[77])),
    ] {
        let mut refused = text(path, "never kept");
        refused.write = Some(list);
        assert!(sent(&chain, ADA, ToolOp::Write(refused)).is_err());
        assert_eq!(holds(&chain, path), None, "{path}");
        assert!(record(&chain, path).is_none(), "{path}");
    }
}

#[test]
fn a_list_beside_a_write_to_anothers_path_is_the_owners_to_sign() {
    let chain = chain();
    sent(&chain, ADA, ToolOp::Write(text("/shared/hers", "hers"))).unwrap();
    let Reply::Head(Some(head)) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a head");
    };
    let mut his = text("/shared/hers", "his");
    his.base = Some(abi::hex(head.id.digest()));
    his.write = Some(for_accounts(&[BO_S]));
    let refused = sent(&chain, BO, ToolOp::Write(his.clone())).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let mut alone = set_list("/shared/hers");
    alone.write = his.write.take();
    let to_sign = abi::hex(&abi::encode(&Op::Tool(ToolOp::SetList(alone))));
    assert!(refused.message.contains(&to_sign), "{}", refused.message);
    assert_eq!(holds(&chain, "/shared/hers"), Some(json!("hers")));

    sent(&chain, BO, ToolOp::Write(his)).unwrap();
    assert_eq!(holds(&chain, "/shared/hers"), Some(json!("his")));
}

#[test]
fn a_list_is_changed_by_who_comes_and_who_goes_and_taken_away() {
    let chain = chain();
    let path = "/shared/ours";
    sent(&chain, ADA, ToolOp::Write(text(path, "ours"))).unwrap();
    let mut lets_bo_in = set_list(path);
    lets_bo_in.add = accounts(&[BO_S]);
    let nothing_to_change = sent(&chain, ADA, ToolOp::SetList(lets_bo_in.clone()));
    assert_eq!(nothing_to_change.unwrap_err().code, code::INVALID_INPUT);

    let mut whole = set_list(path);
    whole.write = Some(for_accounts(&[]));
    sent(&chain, ADA, ToolOp::SetList(whole)).unwrap();
    sent(&chain, ADA, ToolOp::SetList(lets_bo_in.clone())).unwrap();
    assert_eq!(lists(&chain, path), both(&[BO_S]));

    // whom the list lets write still sets no list
    let refused = sent(&chain, BO, ToolOp::SetList(lets_bo_in)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let refused = sent(&chain, BO, ToolOp::SetList(set_list(path))).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);

    let mut takes_bo_out = set_list(path);
    takes_bo_out.remove = accounts(&[BO_S]);
    let answer = sent(&chain, ADA, ToolOp::SetList(takes_bo_out.clone())).unwrap();
    assert_eq!(answer.get("not_listed"), None);
    let owner_alone = (
        Some(ownership::Writers::Owner),
        Some(Ownership::Listed(vec![Party::Account(ADA_S)])),
    );
    assert_eq!(lists(&chain, path), owner_alone);
    let answer = sent(&chain, ADA, ToolOp::SetList(takes_bo_out)).unwrap();
    assert!(answer["not_listed"].is_string(), "{answer}");

    let answer = sent(&chain, ADA, ToolOp::SetList(set_list(path))).unwrap();
    assert_eq!(answer["write"], "cleared");
    assert_eq!(lists(&chain, path), (None, None));
}

#[test]
fn a_list_left_where_nothing_stands_is_nobodys_to_clear() {
    let chain = chain();
    let path = "/shared/gone";
    let left = Some(Ownership::Listed(vec![Party::Account(ADA_S)]));
    let set = access::Op::Set {
        program: PROGRAM.into(),
        key: path.into(),
        list: left.clone(),
    };
    chain
        .submit(Origin::Program(PROGRAM.into()), "access", &set)
        .unwrap();
    let refused = sent(&chain, BO, ToolOp::SetList(set_list(path))).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND, "{}", refused.message);
    assert_eq!(lists(&chain, path), (None, left));
}

#[test]
fn private_is_answered_where_such_a_thing_is_kept_and_writes_nothing() {
    let chain = chain();
    let mut diary = text("/shared/diary", "dear diary");
    diary.write = Some(WriteList {
        who: Who::Private,
        ..for_accounts(&[])
    });
    let refused = sent(&chain, ADA, ToolOp::Write(diary)).unwrap_err();
    assert!(refused.message.contains("Seal folder"), "{refused:?}");
    assert_eq!(holds(&chain, "/shared/diary"), None);
}

fn mended(path: &str, held: &str) -> EditArgs {
    EditArgs {
        path: path.into(),
        edits: vec![EditArg {
            replace: Some("June".into()),
            with: Some("July".into()),
            after: None,
            before: None,
            insert: None,
            append: None,
        }],
        held: held.into(),
        base: None,
        message: None,
    }
}

#[test]
fn an_edit_is_held_to_what_was_read_for_it() {
    let chain = chain();
    sent(&chain, ADA, ToolOp::Write(text("/shared/june", "June"))).unwrap();
    let mut link = text("/shared/latest", "");
    link.content = None;
    link.link_to = Some("/shared/june".into());
    sent(&chain, ADA, ToolOp::Write(link)).unwrap();

    let read_before = mended("/shared/latest", "June, as it once was");
    let refused = sent(&chain, BO, ToolOp::Edit(read_before)).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    assert_eq!(holds(&chain, "/shared/june"), Some(json!("June")));

    let edit = mended("/shared/latest", "June");
    sent(&chain, BO, ToolOp::Edit(edit)).unwrap();
    assert_eq!(holds(&chain, "/shared/june"), Some(json!("July")));
}

#[test]
fn what_another_account_left_goes_only_with_the_base_that_says_it_was_read() {
    let chain = chain();
    sent(&chain, ADA, ToolOp::Write(text("/shared/hers", "hers"))).unwrap();
    let remove = |base| {
        ToolOp::Remove(RemoveArgs {
            path: "/shared/hers".into(),
            base,
            message: None,
        })
    };
    let aside = ToolOp::Move(MoveArgs {
        from: "/shared/hers".into(),
        to: "/shared/old".into(),
        base: None,
        message: None,
    });
    let blind = [
        ToolOp::Write(text("/shared/hers", "his")),
        remove(None),
        aside,
    ];
    let Reply::Head(Some(head)) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a head");
    };
    let base = abi::hex(head.id.digest());
    for tool in blind {
        let refused = sent(&chain, BO, tool).unwrap_err();
        assert_eq!(refused.code, code::STALE);
        assert!(refused.message.contains(&base), "{}", refused.message);
    }
    sent(&chain, BO, remove(Some(base))).unwrap();
    assert_eq!(holds(&chain, "/shared/hers"), None);
}

#[test]
fn what_an_op_leaves_is_told_before_it_runs() {
    let chain = chain();
    sent(&chain, ADA, ToolOp::Write(text("/shared/june", "June"))).unwrap();
    let mut link = text("/shared/latest", "");
    link.content = None;
    link.link_to = Some("/shared/june".into());
    sent(&chain, ADA, ToolOp::Write(link.clone())).unwrap();

    let leaves = |op: Vec<u8>| {
        let files = chain.host(PROGRAM).query(chain.env(PROGRAM));
        <Files as files_trait::Files>::leaves(&files, &op).unwrap()
    };
    let told = |tool: ToolOp| leaves(abi::encode(&Op::Tool(tool)));
    let at = |path: &str, what: What| {
        vec![Left {
            path: path.into(),
            what,
        }]
    };
    let whole = What::Text("whole".into());
    assert_eq!(
        told(ToolOp::Write(text("/shared/a", "whole"))),
        at("/shared/a", whole)
    );
    let past_the_link = at("/shared/june", What::Text("July".into()));
    assert_eq!(
        told(ToolOp::Edit(mended("/shared/latest", "June"))),
        past_the_link
    );
    let would_be_refused = ToolOp::Edit(mended("/shared/latest", "May"));
    assert_eq!(told(would_be_refused), []);
    assert_eq!(told(ToolOp::Write(link)), []);
    assert_eq!(leaves(b"no op of files".to_vec()), []);
}

#[test]
fn a_tool_that_reads_answers_as_it_shows() {
    let chain = chain();
    sent(
        &chain,
        ADA,
        ToolOp::Write(text("/shared/notes.md", "# One\nfirst\n# Two\nsecond\n")),
    )
    .unwrap();
    let list = ListArgs {
        path: "/shared".into(),
        snapshot: None,
        cursor: None,
        limit: None,
    };
    let (listed, _) = asked(&chain, ToolQuery::List(list)).unwrap();
    assert_eq!(listed["entries"][0]["path"], "/shared/notes.md");
    assert_eq!(listed["next"], Value::Null);

    let mut section = read("/shared/notes.md");
    section.heading = Some("# Two".into());
    let (part, _) = asked(&chain, ToolQuery::Read(section)).unwrap();
    assert_eq!(part["text"], "# Two\nsecond\n");

    let grep = |pattern: &str| GrepArgs {
        pattern: Some(pattern.into()),
        patterns: None,
        ignore_case: None,
        prefix: None,
        snapshot: None,
        mode: None,
        limit: None,
        cursor: None,
    };
    let (found, nothing) = asked(&chain, ToolQuery::Grep(grep("second"))).unwrap();
    assert_eq!(found["files"], json!(["/shared/notes.md"]));
    assert!(!nothing);
    let (_, nothing) = asked(&chain, ToolQuery::Grep(grep("third"))).unwrap();
    assert!(nothing);

    let history = HistoryArgs {
        path: None,
        cursor: None,
        limit: None,
    };
    let (history, _) = asked(&chain, ToolQuery::History(history)).unwrap();
    assert_eq!(history["snapshots"][0]["author"], "ada (account 1)");
}

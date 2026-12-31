//! The network's programs as their live code declares them: what each is for and the names of its
//! ops and queries, one list every agent's system prompt carries, built again when what runs moves;
//! with it, which of them find what they keep by a text, for `network_search` to ask. A program's
//! line is read in a run of its own, so neither how many run nor one that is too much to read keeps a
//! question from being asked. What several say word for word, as one code that runs under many names
//! does, stands once, after all their names.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::Interface;
use borsh_json::discover;
use serde_json::{Value, json};
use store::{LISTED, found};

use crate::calls::refusal;
use crate::schema::{named_in, schema_in};
use crate::tools::Tool;
use crate::tools::search::Search;

pub(crate) const LIST: store::Item<Listed> = store::Item::new("network-list");
pub(crate) const FINDERS: store::Item<Vec<Finder>> = store::Item::new("network-finders");
pub(crate) const LINES: store::Map<String, Line> = store::Map::new("network-line/");

/// The list as built for one roster: each program that ran, with its code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub roster: Vec<(String, BlobId)>,
    pub text: String,
}

/// A program that finds what it keeps by a text (`store::found`), and whether it also reads through
/// what it keeps no index of the words of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Finder {
    pub program: String,
    pub reads_through: bool,
}

/// What one program's code declares, as the list says it, and the code of harness's own that read it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Line {
    code: BlobId,
    read_by: Option<BlobId>,
    said: String,
    finder: Option<Finder>,
}

pub(crate) enum Told {
    Whole(String),
    /// Programs whose lines are to be read first (`OwnRun::ListProgram`), a page of them.
    Unread(Vec<(String, BlobId)>),
}

const OPENING: &str = "ducktape network programs: each program that runs here, with what its live \
     code declares it does and the names of its ops and queries (network_schema unfolds any of \
     them). It is read from the code each program runs now, so it changes when a program's code \
     does.";

pub(crate) fn told(
    ctx: &ExecCtx,
    roster: Result<&[(String, BlobId)], &String>,
) -> Result<Told, Error> {
    let roster = match roster {
        Ok(roster) => roster,
        Err(why) => {
            let nothing = format!("{OPENING}\nThe programs that run do not read now: {why}");
            return Ok(Told::Whole(nothing));
        }
    };
    let kept = LIST.get(ctx)?;
    if let Some(kept) = kept.filter(|kept| kept.roster == roster) {
        return Ok(Told::Whole(kept.text));
    }
    let read_by = own_code(ctx)?;
    let mut lines: BTreeMap<String, Line> = LINES.all(ctx)?.into_iter().collect();
    let mut told: Vec<(String, String)> = Vec::new();
    let mut finders = Vec::new();
    let mut unread = Vec::new();
    for (program, code) in roster {
        let line = lines.remove(program);
        match line.filter(|line| line.code == *code && line.read_by == read_by) {
            Some(line) => {
                let (named, says) = line.said.split_once(": ").unwrap_or_default();
                match told.iter_mut().find(|(_, others)| others == says) {
                    Some((names, _)) => names.push_str(&format!(", {program}")),
                    None => told.push((named.to_owned(), says.to_owned())),
                }
                finders.extend(line.finder);
            }
            None => unread.push((program.clone(), *code)),
        }
    }
    if !unread.is_empty() {
        unread.truncate(LISTED as usize);
        return Ok(Told::Unread(unread));
    }
    for program_that_left in lines.keys() {
        LINES.remove(ctx, program_that_left);
    }
    let lines = told
        .iter()
        .map(|(names, says)| format!("\n{names}: {says}"));
    let text = OPENING.to_owned() + &lines.collect::<String>();
    let listed = Listed {
        roster: roster.to_vec(),
        text: text.clone(),
    };
    LIST.put(ctx, &listed);
    FINDERS.put(ctx, &finders);
    Ok(Told::Whole(text))
}

fn own_code(ctx: &QueryCtx) -> Result<Option<BlobId>, Error> {
    ctx.code_of(&ctx.env().program)
}

/// Reads one program's line, unless another conversation had it read already.
pub(crate) fn read(ctx: &ExecCtx, program: String, code: BlobId) -> Result<(), Error> {
    let read_by = own_code(ctx)?;
    let kept = LINES.get(ctx, &program)?;
    if kept.is_some_and(|line| line.code == code && line.read_by == read_by) {
        return Ok(());
    }
    let interface = schema_in(ctx, &program, code);
    let read = interface.and_then(|interface| {
        let told = named_in(ctx, &program, code)?;
        let index = discover::index(&program, &interface, &told);
        Ok((declared(&program, &index), finder(&program, &interface)))
    });
    let (said, finder) =
        read.unwrap_or_else(|error| (undeclared(&program, &refusal(&error)), None));
    let line = Line {
        code,
        read_by,
        said,
        finder,
    };
    LINES.put(ctx, &program, &line);
    Ok(())
}

pub(crate) fn unread(ctx: &ExecCtx, program: String, code: BlobId, why: &str) -> Result<(), Error> {
    let line = Line {
        code,
        read_by: own_code(ctx)?,
        said: undeclared(&program, why),
        finder: None,
    };
    LINES.put(ctx, &program, &line);
    Ok(())
}

fn undeclared(program: &str, why: &str) -> String {
    format!("- {program}: its code's declaration does not read: {why}")
}

pub(crate) fn finders(ctx: &QueryCtx) -> Result<Vec<Finder>, Error> {
    Ok(FINDERS.get(ctx)?.unwrap_or_default())
}

pub(crate) fn is_a_search(query: &str) -> bool {
    query.contains("search") | [found::QUERY, "grep"].contains(&query)
}

/// Says beside the empty `answer` of a search of what `searched` keeps that everything else is
/// searched at once, by a call that is ready to send.
pub(crate) fn say_elsewhere(searched: &str, texts: &[&str], answer: &mut Value) {
    let tool = <Search as Tool>::NAME;
    answer["elsewhere"] = json!({
        "note": format!("only what {searched} keeps was searched. {tool} looks through everything on this network at once: call it with these texts and other words for the same thing before you say there is none, or ask where it is"),
        "tool": tool,
    });
    if !texts.is_empty() {
        answer["elsewhere"]["input"] = json!({ "texts": texts });
    }
}

// a program finds by a text where its code takes the query as this one sends it
fn finder(program: &str, interface: &Interface) -> Option<Finder> {
    let takes = |query: Value| interface.encode_query(&query).is_ok();
    takes(found::query("a", None, 1)).then(|| Finder {
        program: program.to_owned(),
        reads_through: takes(found::inside_query(&["a".to_owned()], 1)),
    })
}

fn declared(program: &str, index: &Value) -> String {
    let about = index["about"]
        .as_str()
        .unwrap_or("Its code declares nothing of what it does.");
    let mut said = format!("- {program}: {about}");
    for (side, word) in [("ops", "Ops"), ("queries", "Queries")] {
        let names: Vec<&str> = index[side]
            .as_object()
            .map(|named| named.keys().map(String::as_str).collect())
            .unwrap_or_default();
        if !names.is_empty() {
            said.push_str(&format!(" {word}: {}.", names.join(", ")));
        }
    }
    said
}

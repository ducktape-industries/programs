//! The network's programs as their live code declares them: what each is for and the names of its
//! ops and queries, one list every agent's system prompt carries, built again when what runs moves;
//! with it, which of them find what they keep by a text, for `network_search` to ask.
use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::Interface;
use borsh_json::discover;
use serde_json::{Value, json};
use store::found;

use crate::calls::refusal;
use crate::schema::{named_in, schema_in};
use crate::tools::Tool;
use crate::tools::search::Search;

pub(crate) const LIST: store::Item<Listed> = store::Item::new("network-list");
pub(crate) const FINDERS: store::Item<Vec<Finder>> = store::Item::new("network-finders");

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

const OPENING: &str = "ducktape network programs: each program that runs here, with what its live \
     code declares it does and the names of its ops and queries (network_schema unfolds any of \
     them). It is read from the code each program runs now, so it changes when a program's code \
     does.";

pub(crate) fn text(ctx: &ExecCtx, roster: Result<&[(String, BlobId)], &String>) -> String {
    let roster = match roster {
        Ok(roster) => roster,
        Err(why) => return format!("{OPENING}\nThe programs that run do not read now: {why}"),
    };
    let kept = LIST.get(ctx).ok().flatten();
    if let Some(kept) = kept.filter(|kept| kept.roster == roster) {
        return kept.text;
    }
    let (lines, finders): (Vec<String>, Vec<Option<Finder>>) = roster
        .iter()
        .map(|(program, code)| line(ctx, program, *code))
        .unzip();
    let text = format!("{OPENING}\n{}", lines.join("\n"));
    let listed = Listed {
        roster: roster.to_vec(),
        text: text.clone(),
    };
    LIST.put(ctx, &listed);
    FINDERS.put(ctx, &finders.into_iter().flatten().collect());
    text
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

fn line(ctx: &ExecCtx, program: &str, code: BlobId) -> (String, Option<Finder>) {
    let read = schema_in(ctx, program, code).and_then(|interface| {
        let told = named_in(ctx, program, code)?;
        let index = discover::index(program, &interface, &told);
        Ok((finder(program, &interface), index))
    });
    match read {
        Ok((finder, index)) => (declared(program, &index), finder),
        Err(error) => {
            let unread = format!(
                "- {program}: its code's declaration does not read: {}",
                refusal(&error)
            );
            (unread, None)
        }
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

//! The network's programs as their live code declares them: what each is for and the names of its
//! ops and queries, one list every agent's system prompt carries, built again when what runs moves;
//! with it, the searches those programs answer, which a search that found nothing names.
use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::Interface;
use borsh_json::discover::{self, Side};
use borsh_json::tools::Described;
use serde_json::{Value, json};

use crate::calls::refusal;
use crate::schema::{schema_in, told_in};

pub(crate) const LIST: store::Item<Listed> = store::Item::new("network-list");
pub(crate) const SEARCHES: store::Item<Vec<Search>> = store::Item::new("network-searches");

/// The list as built for one roster: each program that ran, with its code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub roster: Vec<(String, BlobId)>,
    pub text: String,
}

/// A query by which a program that runs searches what it keeps, as its code shows it sent.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Search {
    pub program: String,
    pub query: String,
}

const OPENING: &str = "ducktape network programs: each program that runs here, with what its live \
     code declares it does and the names of its ops and queries (network_schema unfolds any of \
     them). It is read from the code each program runs now, so it changes when a program's code \
     does.";

pub(crate) fn text(ctx: &ExecCtx, roster: Result<&[(String, BlobId)], &Error>) -> String {
    let roster = match roster {
        Ok(roster) => roster,
        Err(error) => {
            return format!(
                "{OPENING}\nThe programs that run do not read now: {}",
                refusal(error)
            );
        }
    };
    let kept = LIST.get(ctx).ok().flatten();
    if let Some(kept) = kept.filter(|kept| kept.roster == roster) {
        return kept.text;
    }
    let (lines, searches): (Vec<String>, Vec<Vec<Search>>) = roster
        .iter()
        .map(|(program, code)| line(ctx, program, *code))
        .unzip();
    let text = format!("{OPENING}\n{}", lines.join("\n"));
    let listed = Listed {
        roster: roster.to_vec(),
        text: text.clone(),
    };
    LIST.put(ctx, &listed);
    SEARCHES.put(ctx, &searches.concat());
    text
}

pub(crate) fn is_a_search(query: &str) -> bool {
    query.contains("search") | (query == "grep")
}

/// Says beside the empty `answer` of a search of what `searched` keeps where else words are kept:
/// the searches the other programs that run answer, each ready for network_query.
pub(crate) fn say_elsewhere(ctx: &QueryCtx, searched: &str, answer: &mut Value) {
    let kept = SEARCHES.get(ctx).ok().flatten().unwrap_or_default();
    let searches: Vec<Value> = kept
        .iter()
        .filter(|search| search.program != searched)
        .filter_map(|search| {
            let query: Value = serde_json::from_str(&search.query).ok()?;
            Some(json!({ "program": search.program, "query": query }))
        })
        .collect();
    if searches.is_empty() {
        return;
    }
    answer["elsewhere"] = json!({
        "note": format!("only what {searched} keeps was searched; each of these searches what another program keeps: send it with network_query, your own words in place of the example's. What no search reaches, such as a change to code in a repository, is among what the program that keeps it lists: look through the programs for the one that would keep it, and ask it for its list"),
        "searches": searches,
    });
}

fn line(ctx: &ExecCtx, program: &str, code: BlobId) -> (String, Vec<Search>) {
    let read = schema_in(ctx, program, code).and_then(|interface| {
        let told = told_in(ctx, program, code)?;
        let index = discover::index(program, &interface, &told);
        Ok((searches(program, &interface, &told, &index), index))
    });
    match read {
        Ok((searches, index)) => (declared(program, &index), searches),
        Err(error) => {
            let unread = format!(
                "- {program}: its code's declaration does not read: {}",
                refusal(&error)
            );
            (unread, Vec::new())
        }
    }
}

fn searches(program: &str, interface: &Interface, told: &Described, index: &Value) -> Vec<Search> {
    let named = index["queries"].as_object().into_iter().flatten();
    named
        .filter(|(name, _)| is_a_search(name))
        .filter_map(|(name, _)| {
            let query = discover::unfold(program, interface, told, Side::Query, name).ok()?;
            Some(Search {
                program: program.to_owned(),
                query: query["example"].to_string(),
            })
        })
        .collect()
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

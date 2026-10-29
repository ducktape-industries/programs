//! The network's programs as their live code declares them: what each is for and the names of its
//! ops and queries, one list every agent's system prompt carries, built again when what runs moves.
use ::program::{BlobId, ExecCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::discover;
use serde_json::Value;

use crate::calls::refusal;
use crate::schema::{running, schema_in, told_in};

pub(crate) const LIST: store::Item<Listed> = store::Item::new("network-list");

/// The list as built for one roster: each program that ran, with its code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub roster: Vec<(String, BlobId)>,
    pub text: String,
}

const OPENING: &str = "ducktape network programs: each program that runs here, with what its live \
     code declares it does and the names of its ops and queries (network_schema unfolds any of \
     them). It is read from the code each program runs now, so it changes when a program's code \
     does.";

pub(crate) fn text(ctx: &ExecCtx) -> String {
    let roster: Vec<(String, BlobId)> = match running(ctx) {
        Ok(entries) => entries
            .into_iter()
            .map(|entry| (entry.program, entry.code))
            .collect(),
        Err(error) => {
            return format!(
                "{OPENING}\nThe programs that run do not read now: {}",
                refusal(&error)
            );
        }
    };
    let kept = LIST.get(ctx).ok().flatten();
    if let Some(kept) = kept.filter(|kept| kept.roster == roster) {
        return kept.text;
    }
    let lines: Vec<String> = roster
        .iter()
        .map(|(program, code)| line(ctx, program, *code))
        .collect();
    let text = format!("{OPENING}\n{}", lines.join("\n"));
    let listed = Listed {
        roster,
        text: text.clone(),
    };
    LIST.put(ctx, &listed);
    text
}

fn line(ctx: &ExecCtx, program: &str, code: BlobId) -> String {
    let index = schema_in(ctx, program, code).and_then(|interface| {
        let told = told_in(ctx, program, code)?;
        Ok(discover::index(program, &interface, &told))
    });
    match index {
        Ok(index) => declared(program, &index),
        Err(error) => format!(
            "- {program}: its code's declaration does not read: {}",
            refusal(&error)
        ),
    }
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

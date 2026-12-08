//! Prompts are plain files whose write lists decide who writes them: harness reads them, Revise
//! rewrites one as the agent that sends it, and Release hands the guards harness kept as its own,
//! when it owned a root of them, to the owner a folder goes to.
use std::collections::BTreeMap;

use ::program::{
    BlobId, Ctx, Error, HashKind, Principal, QueryCtx, code, invalid, not_found, unauthorized,
    unexpected_reply,
};
use abi::role::halo::http;
use identity_contract::AccountNumber;

use crate::agents::{Agent, harnessed_agent};
use crate::config::PromptConfig;
use crate::network_context::by_the_vote_or_the_names_holder;
use crate::{Body, Configured, Frame, PromptSource, Revised, Role, Said};

const NOTE: &str = "=== note ===";
const RULE: &str = "revise.md";
const COMPACTION: &str = "compaction.md";

fn guarded(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let asked = files::Query::Guarded {
        path: path.to_owned(),
    };
    match ctx.query(files::PROGRAM, &asked)? {
        files::Reply::Guarded(nearest) => Ok(nearest),
        other => Err(unexpected_reply(files::PROGRAM, "Guarded", &other)),
    }
}

fn held(ctx: &QueryCtx, guard: &str) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Record {
        program: files::PROGRAM.into(),
        key: files::guard_key(guard),
    };
    let program = ownership::Party::Program(ctx.env().program.clone());
    let account = match crate::resume::own_account(ctx)? {
        Principal::Account(number) => Some(ownership::Party::Account(number)),
        _ => None,
    };
    let mine = |owner: &ownership::Party| *owner == program || Some(owner) == account.as_ref();
    match ctx.query::<ownership::Query, ownership::Reply>(&role, &asked)? {
        ownership::Reply::Record(record) => Ok(record.is_some_and(|record| mine(&record.owner))),
        other => Err(unexpected_reply(&role, "Record", &other)),
    }
}

fn keeps_its_own_guard(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    Ok(guarded(ctx, path)?.as_deref() == Some(path))
}

fn harness_guards(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    match keeps_its_own_guard(ctx, path)? {
        true => held(ctx, path),
        false => Ok(false),
    }
}

fn sending_agent(ctx: &QueryCtx) -> Result<Agent, Error> {
    let by = match ctx.env().sender {
        Some(Principal::Account(number)) => number,
        Some(Principal::Root) | None => {
            return Err(unauthorized("resolve: an agent harness runs sends Revise"));
        }
    };
    harnessed_agent(ctx, by)?.ok_or_else(|| {
        unauthorized(format!(
            "resolve: Revise writes as the agent that sends it, and account {by} is no agent harness runs: write the file with files"
        ))
    })
}

fn source_message(
    ctx: &QueryCtx,
    by: AccountNumber,
    source: &PromptSource,
) -> Result<conversations::MsgRow, Error> {
    let asked = conversations::Query::MessagesAroundAt {
        at: conversations::Address::of(chat::room(&source.channel)),
        seq: source.seq,
        page: store::PageRequest {
            after: None,
            limit: Some(0),
        },
        viewer: vec![Principal::Account(by)],
    };
    let rows = match ctx.query(conversations::PROGRAM, &asked)? {
        conversations::Reply::Messages(rows) => rows,
        other => {
            return Err(unexpected_reply(
                conversations::PROGRAM,
                "MessagesAround",
                &other,
            ));
        }
    };
    let found = rows
        .into_iter()
        .find(|row| row.seq == source.seq)
        .filter(|row| !row.deleted);
    found.ok_or_else(|| {
        not_found(format!(
            "source: no message {} in {} that {by} reads",
            source.seq, source.channel
        ))
    })
}

fn split(text: &str) -> (&str, &str) {
    match crate::config::front_matter(text) {
        Some(front) => (front, &text[front.len()..]),
        None => ("", text),
    }
}

fn rule_text(ctx: &QueryCtx) -> Result<(String, String), Error> {
    let Some(context) = crate::network_context::root(ctx)? else {
        return Err(not_found(
            "rule: the network names no context, so no revise rule",
        ));
    };
    let path = format!("{context}/{RULE}");
    let (_, bytes) = crate::agents::read(ctx, &path, None)
        .map_err(|error| not_found(format!("rule: {path}: {}", error.message)))?;
    Ok((path, String::from_utf8_lossy(&bytes).into_owned()))
}

fn repassing(
    ctx: &QueryCtx,
    model_of: Option<AccountNumber>,
    by: AccountNumber,
) -> Result<Agent, Error> {
    let number = model_of.unwrap_or(by);
    harnessed_agent(ctx, number)?.ok_or_else(|| {
        invalid(format!(
            "repass: account {number} is no agent harness runs: name model_of, the agent whose model repasses it"
        ))
    })
}

fn brief(
    path: &str,
    body: &str,
    source: &PromptSource,
    message: &conversations::MsgRow,
    reason: &str,
) -> String {
    let author = match &message.author {
        Principal::Account(number) => format!("account {number}"),
        Principal::Root => "the chain".to_owned(),
    };
    format!(
        "Rewrite the prompt file {path} whole, by the rule in your instructions, for the reason below. You see none of the conversation that asked for it: the source message is quoted as it was written. Write it again from the top: fold what is new into the section it belongs to, and take out what it makes stale or repeats. Answer with the file's whole new text and nothing before it, then a line `{NOTE}`, then one paragraph saying what you changed and why.\n\nReason:\n{reason}\n\nSource message ({}/{} by {author}):\n{}\n\nThe file now:\n{body}",
        source.channel,
        source.seq,
        crate::heard_text::heard_text(&message.blocks)
    )
}

fn answer_text(said: &[Said]) -> String {
    said.iter()
        .filter_map(|said| match said {
            Said::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

async fn repass(
    ctx: &Ctx,
    agent: &Agent,
    rule: String,
    asked: String,
    line: &[u8],
) -> Result<(String, String), Error> {
    let (config, provider) = match crate::agents::configured(ctx, &agent.path)? {
        Configured::Provided {
            config, provider, ..
        } => (config, provider),
        unready => {
            let problem = unready.problem(&agent.path).unwrap_or_default();
            return Err(invalid(format!("repass: {problem}")));
        }
    };
    let wire = crate::Wire::Harness;
    {
        let system = [rule];
        let header = crate::wire::header(
            wire,
            &crate::wire::Header {
                name: &config.model,
                max_tokens: config.max_tokens,
                thinking: config.thinking,
                server_tools: &[],
                system: &system,
                file_tools: &[],
                cache_key: "revise",
            },
        );
        let frame = Frame {
            seq: 1,
            height: ctx.env().height,
            time: ctx.env().time,
            body: Body::Post {
                author: Principal::Root,
                text: asked.clone(),
            },
        };
        let looks = Default::default();
        let foreign = Default::default();
        let lanes = Default::default();
        let message = crate::wire::message(
            wire,
            Role::User,
            std::slice::from_ref(&frame),
            (&looks, &foreign),
            &lanes,
            true,
            true,
        );
        let close = crate::wire::close(wire, &model_wire::Target::Unpinned);
        let mut parts = Vec::new();
        for (index, text) in [header, message, close].into_iter().enumerate() {
            let held = [line, &(index as u64).to_be_bytes()].concat();
            parts.push(ctx.blob_put_on(HashKind::Sha256, crate::PART, text.into_bytes(), held)?);
        }
        let request = model::Op::Request {
            provider: provider.clone(),
            prefer: None,
            head: crate::wire::turn_head(wire),
            body: parts,
            delivery: model::Delivery::Whole,
            wait: None,
        };
        let answer = ctx.call_raw(model::PROGRAM, abi::encode(&request)).await;
        ctx.blob_release_lines(line.to_vec());
        let response: http::Response = match answer {
            Ok(bytes) => abi::decode(&bytes).map_err(::program::kernel::error_from)?,
            Err(error) => {
                return Err(::program::wrong_state(format!(
                    "repass: {provider} gave no answer: {}",
                    error.message
                )));
            }
        };
        let unanswered = |text: String| {
            Err(::program::wrong_state(format!(
                "repass: {provider}: {text}"
            )))
        };
        match crate::wire::whole(wire, &response) {
            crate::wire::Answered::Reply(reply) => read_answer(&answer_text(&reply.said)),
            crate::wire::Answered::Failed(text)
            | crate::wire::Answered::Pictures(text)
            | crate::wire::Answered::TooLarge(text) => unanswered(text),
            crate::wire::Answered::Overflow => {
                unanswered("the file and its rule overflow the model's window".to_owned())
            }
        }
    }
}

pub(crate) fn read_answer(text: &str) -> Result<(String, String), Error> {
    let refused = |why: String| invalid(format!("repass: {why}; the model answered:\n{text}"));
    let Some((body, note)) = text.rsplit_once(NOTE) else {
        return Err(refused(format!("the answer has no `{NOTE}` line")));
    };
    let body = body.trim();
    if body.is_empty() {
        return Err(refused("the answer's new text is empty".to_owned()));
    }
    Ok((format!("{body}\n"), note.trim().to_owned()))
}

async fn put_as(
    ctx: &Ctx,
    agent: AccountNumber,
    base: BlobId,
    message: String,
    path: String,
    bytes: Vec<u8>,
    line: &[u8],
) -> Result<BlobId, Error> {
    let held = [line, b"/file"].concat();
    let content = crate::tools::files::chunked(ctx, &held, &bytes)?;
    let commit = files::Op::Commit {
        base: Some(base),
        message,
        changes: vec![files::Change::Put {
            path,
            exec: false,
            meta: BTreeMap::new(),
            content,
        }],
    };
    let answer = ctx
        .call_raw_as(agent, files::PROGRAM, abi::encode(&commit))
        .await;
    ctx.blob_release_lines(line.to_vec());
    abi::decode(&answer?).map_err(::program::kernel::error_from)
}

fn beside(path: &str, name: &str) -> String {
    match path.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{name}"),
        None => name.to_owned(),
    }
}

pub(crate) fn compaction_instruction(
    ctx: &QueryCtx,
    agent: AccountNumber,
) -> Result<Option<String>, Error> {
    let network = match crate::network_context::root(ctx)? {
        Some(context) => instruction_in(ctx, &format!("{context}/{COMPACTION}"))?,
        None => None,
    };
    let own = match harnessed_agent(ctx, agent)? {
        Some(agent) => instruction_in(ctx, &beside(&agent.path, COMPACTION))?,
        None => None,
    };
    let parts: Vec<String> = network.into_iter().chain(own).collect();
    let joined = parts.join("\n\n");
    Ok((!joined.is_empty()).then_some(joined))
}

fn instruction_in(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    match crate::agents::read(ctx, path, None) {
        Ok((_, bytes)) => {
            let text = String::from_utf8_lossy(&bytes).trim().to_owned();
            Ok((!text.is_empty()).then_some(text))
        }
        Err(error) if error.code == code::NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

fn before_revise(ctx: &QueryCtx, path: &str) -> Result<(BlobId, Option<Vec<u8>>), Error> {
    match crate::agents::read(ctx, path, None) {
        Ok((snapshot, bytes)) => Ok((snapshot, Some(bytes))),
        Err(error) if error.code == code::NOT_FOUND => Ok((files_head(ctx)?, None)),
        Err(error) => Err(error),
    }
}

fn files_head(ctx: &QueryCtx) -> Result<BlobId, Error> {
    match ctx.query(files::PROGRAM, &files::Query::Head)? {
        files::Reply::Head(Some(head)) => Ok(head.id),
        files::Reply::Head(None) => Err(not_found("files holds no snapshot to write on")),
        other => Err(unexpected_reply(files::PROGRAM, "Head", &other)),
    }
}

pub(crate) async fn revise(
    ctx: &Ctx,
    path: String,
    source: PromptSource,
    reason: String,
    model_of: Option<AccountNumber>,
) -> Result<(), Error> {
    let by = sending_agent(ctx)?.number;
    let (snapshot, before) = before_revise(ctx, &path)?;
    let message = source_message(ctx, by, &source)?;
    let (_, rule) = rule_text(ctx)?;
    let agent = repassing(ctx, model_of, by)?;
    let text = String::from_utf8(before.unwrap_or_default())
        .map_err(|_| invalid(format!("{path} is not text")))?;
    let (front, body) = split(&text);
    let asked = brief(&path, body, &source, &message, &reason);
    let line = format!("revise/{}/{}", ctx.env().height, by).into_bytes();
    let (new_body, note) = repass(ctx, &agent, rule, asked, &line).await?;
    let written = format!("{front}{new_body}");
    let configures = !front.is_empty();
    if configures {
        PromptConfig::parse(written.as_bytes()).map_err(|malformed| {
            invalid(format!("write: the new text does not parse: {malformed}"))
        })?;
    }
    crate::network_context::manifest_reads(ctx, &path, &written)?;
    let commit_message = format!(
        "revise {path}\n\nsource: chat {}/{} by {:?}\nreason: {reason}\nnote: {note}",
        source.channel, source.seq, message.author
    );
    let at = put_as(
        ctx,
        by,
        snapshot,
        commit_message,
        path,
        written.into_bytes(),
        &line,
    )
    .await?;
    let answer = Revised {
        snapshot: at,
        replaced: snapshot,
        before: body.len() as u64,
        after: new_body.len() as u64,
        note,
    };
    ctx.set_return_data(abi::encode(&answer));
    Ok(())
}

pub(crate) async fn release(
    ctx: &Ctx,
    path: String,
    to: ownership::Party,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    by_the_vote_or_the_names_holder(ctx, "hands on the guards harness kept")?;
    let asked = files::Query::Find {
        prefix: format!("{path}/"),
        at: None,
        page: store::PageRequest {
            after,
            limit: Some(limit.max(1)),
        },
    };
    let listing = match ctx.query(files::PROGRAM, &asked)? {
        files::Reply::Listing { entries, .. } => entries,
        other => return Err(unexpected_reply(files::PROGRAM, "Find", &other)),
    };
    for entry in listing.items {
        if harness_guards(ctx, &entry.path)? {
            let unguard = files::Op::Unguard { path: entry.path };
            ctx.call_raw(files::PROGRAM, abi::encode(&unguard)).await?;
        }
    }
    let every_page_read = listing.next.is_none();
    if every_page_read {
        handed(ctx, &path, to).await?;
    }
    ctx.set_return_data(abi::encode(&listing.next));
    Ok(())
}

async fn handed(ctx: &Ctx, path: &str, to: ownership::Party) -> Result<(), Error> {
    if !keeps_its_own_guard(ctx, path)? {
        let guard = files::Op::Guard {
            path: path.to_owned(),
        };
        ctx.call_raw(files::PROGRAM, abi::encode(&guard)).await?;
    }
    if !held(ctx, path)? {
        return Err(unauthorized(format!(
            "{path} keeps a guard harness does not hold: its owner hands it on"
        )));
    }
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let transfer = ownership::Op::Transfer {
        program: files::PROGRAM.into(),
        key: files::guard_key(path),
        to,
    };
    ctx.call_raw(role, abi::encode(&transfer)).await?;
    Ok(())
}

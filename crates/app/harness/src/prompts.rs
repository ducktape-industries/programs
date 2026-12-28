//! Prompts are plain files whose write lists decide who writes them: harness reads them, and Revise
//! rewrites one as the agent that sends it.
use std::collections::BTreeMap;

use ::program::{
    BlobId, Ctx, Error, HashKind, Principal, QueryCtx, code, invalid, not_found, unauthorized,
    unexpected_reply,
};
use abi::role::halo::http;
use files_contract::client::read_all;
use identity_contract::AccountNumber;

use crate::agents::{Agent, harnessed_agent};
use crate::config::PromptConfig;
use crate::{Body, Configured, Frame, PromptSource, Revised, Role, Said};

const NOTE: &str = "=== note ===";
const RULE: &str = "revise.md";
pub(crate) const RULE_WHERE_NONE_IS_KEPT: &str = include_str!("prompts/revise.md");
const COMPACTION: &str = "compaction.md";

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
) -> Result<conversations_contract::MsgRow, Error> {
    let asked = conversations_contract::Query::MessagesAroundAt {
        at: crate::rooms::address_of(&source.channel)?,
        seq: source.seq,
        page: store::PageRequest {
            after: None,
            limit: Some(0),
        },
        viewer: vec![Principal::Account(by)],
    };
    let rows = match crate::place_names::ask(ctx, &asked)? {
        conversations_contract::Reply::Messages(rows) => rows,
        other => {
            return Err(unexpected_reply(
                conversations_contract::PROGRAM,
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

async fn rule_text(ctx: &Ctx) -> Result<String, Error> {
    let Some(context) = crate::network_context::root(ctx)? else {
        return Ok(RULE_WHERE_NONE_IS_KEPT.to_owned());
    };
    let path = format!("{context}/{RULE}");
    match read_all(ctx, &path, None).await {
        Ok((_, bytes)) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) if error.code == code::NOT_FOUND => Ok(RULE_WHERE_NONE_IS_KEPT.to_owned()),
        Err(error) => Err(Error::new(
            error.code,
            format!("rule: {path}: {}", error.message),
        )),
    }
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
    author: &Principal,
    message: &str,
    reason: &str,
) -> String {
    let author = match author {
        Principal::Account(number) => format!("account {number}"),
        Principal::Root => "the chain".to_owned(),
    };
    format!(
        "Rewrite the prompt file {path} whole, by the rule in your instructions, for the reason below. You see none of the conversation that asked for it: the source message is quoted as it was written. Write it again from the top: fold what is new into the section it belongs to, and take out what it makes stale or repeats. Answer with the file's whole new text and nothing before it, then a line `{NOTE}`, then one paragraph saying what you changed and why.\n\nReason:\n{reason}\n\nSource message ({}/{} by {author}):\n{message}\n\nThe file now:\n{body}",
        source.channel, source.seq,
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
                tools: &crate::tools::offers(&[]),
                cache_key: "revise",
            },
        )
        .concat();
        let frame = Frame {
            seq: 1,
            height: ctx.env().height,
            time: ctx.env().time,
            body: Body::Post {
                author: Principal::Root,
                text: asked.clone(),
            },
        };
        let beside = Default::default();
        let lanes = Default::default();
        let message = crate::wire::message(
            wire,
            Role::User,
            std::slice::from_ref(&frame),
            &beside,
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
        let request = model_contract::Op::Request {
            provider: provider.clone(),
            prefer: None,
            head: crate::wire::turn_head(wire),
            body: parts,
            delivery: model_contract::Delivery::Whole,
            wait: None,
        };
        let answer = match crate::turns::answerable(ctx, &provider) {
            Ok(()) => {
                ctx.call_raw(model_contract::PROGRAM, abi::encode(&request))
                    .await
            }
            Err(error) => Err(error),
        };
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
    let commit = files_contract::Op::Commit {
        base: Some(base),
        message,
        changes: vec![files_contract::Change::Put {
            path,
            exec: false,
            meta: BTreeMap::new(),
            content,
        }],
    };
    let answer = ctx
        .call_raw_as(agent, files_contract::PROGRAM, abi::encode(&commit))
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

// the files an agent's compaction instruction is read from: the network's, then its own
pub(crate) fn compaction_files(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<String>, Error> {
    let agent = harnessed_agent(ctx, agent)?;
    let goes_without = match &agent {
        Some(agent) => crate::network_context::goes_without(ctx, agent)?,
        None => false,
    };
    let network = crate::network_context::root(ctx)?.filter(|_| !goes_without);
    let network = network.map(|context| format!("{context}/{COMPACTION}"));
    let own = agent.map(|agent| beside(&agent.path, COMPACTION));
    Ok(network.into_iter().chain(own).collect())
}

pub(crate) fn compaction_instruction(
    ctx: &QueryCtx,
    agent: AccountNumber,
) -> Result<Option<String>, Error> {
    let mut parts = Vec::new();
    for path in compaction_files(ctx, agent)? {
        parts.extend(instruction_in(ctx, &path)?);
    }
    let joined = parts.join("\n\n");
    Ok((!joined.is_empty()).then_some(joined))
}

fn instruction_in(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    match crate::copies::read(ctx, path, None) {
        Ok((_, bytes)) => {
            let text = String::from_utf8_lossy(&bytes).trim().to_owned();
            Ok((!text.is_empty()).then_some(text))
        }
        Err(error) if error.code == code::NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

async fn before_revise(ctx: &Ctx, path: &str) -> Result<(BlobId, Option<Vec<u8>>), Error> {
    match read_all(ctx, path, None).await {
        Ok((snapshot, bytes)) => Ok((snapshot, Some(bytes))),
        Err(error) if error.code == code::NOT_FOUND => Ok((files_head(ctx)?, None)),
        Err(error) => Err(error),
    }
}

fn files_head(ctx: &QueryCtx) -> Result<BlobId, Error> {
    match ctx.query(files_contract::PROGRAM, &files_contract::Query::Head)? {
        files_contract::Reply::Head(Some(head)) => Ok(head.id),
        files_contract::Reply::Head(None) => Err(not_found("files holds no snapshot to write on")),
        other => Err(unexpected_reply(files_contract::PROGRAM, "Head", &other)),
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
    let (snapshot, before) = before_revise(ctx, &path).await?;
    let message = source_message(ctx, by, &source)?;
    let rule = rule_text(ctx).await?;
    let agent = repassing(ctx, model_of, by)?;
    crate::copies::ready(ctx, [agent.path.clone()]).await?;
    let text = String::from_utf8(before.unwrap_or_default())
        .map_err(|_| invalid(format!("{path} is not text")))?;
    let (front, body) = split(&text);
    let said = crate::voices::text(ctx, by, &message)?;
    let asked = brief(&path, body, &source, &message.author, &said, &reason);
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
        "revise {path}\n\nsource: {}/{} by {:?}\nreason: {reason}\nnote: {note}",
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

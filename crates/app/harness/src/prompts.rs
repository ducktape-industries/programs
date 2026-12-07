//! The prompts harness keeps beneath the files root files' params name it owner of: agents'
//! configurations, their opening files and the network's context are read only from there, and
//! written only by harness itself, as Revise, Adopt, AdoptContext and Restore have it write them.
use std::collections::BTreeMap;

use ::program::{
    BlobId, Ctx, Error, ExecCtx, HashKind, Principal, QueryCtx, code, invalid, not_found,
    unauthorized, unexpected_reply,
};
use abi::role::halo::http;
use identity_contract::{AccountNumber, Kind, Script};
use store::{Item, Map};

use crate::agents::{Agent, harnessed_agent, profile};
use crate::config::{PromptConfig, with_opens};
use crate::network_context::by_the_vote_or_the_names_holder;
use crate::{Body, Configured, Frame, PromptSource, Revised, Role, Said};

const NOTE: &str = "=== note ===";
const RULE: &str = "revise.md";
const CONFIG: &str = "config.md";
const COMPACTION: &str = "compaction.md";
const NETWORK: &str = "network";
const REPLACED: &str = "replaced";

pub(crate) const REVISED: Map<String, u64> = Map::new("prompts-revised/");
pub(crate) const REVISIONS: Item<u64> = Item::new("prompts-revisions");
pub(crate) const SYSTEM_SEEN: Map<u64, u64> = Map::new("prompts-system-seen/");
pub(crate) const CONTEXT_SEEN: Map<u64, u64> = Map::new("prompts-context-seen/");

pub(crate) fn root(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    let role = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs::Query::Program(files::PROGRAM.into());
    let entry = match ctx.query::<programs::Query, programs::Reply>(&role, &asked)? {
        programs::Reply::Program { entry, .. } => entry,
        other => return Err(unexpected_reply(&role, "Program", &other)),
    };
    let Some(entry) = entry else {
        return Ok(None);
    };
    if entry.params.is_empty() {
        return Ok(None);
    }
    let roots: Vec<files::paths::Root> =
        abi::decode(&entry.params).map_err(::program::kernel::error_from)?;
    let me = &ctx.env().program;
    let owns = |root: &files::paths::Root| match &root.owner {
        Some(files::paths::Owner::Program(program)) => program == me,
        Some(files::paths::Owner::Named) | None => false,
    };
    Ok(roots
        .into_iter()
        .find(owns)
        .map(|root| format!("/{}", root.name)))
}

pub(crate) fn beneath(root: &str, path: &str) -> bool {
    let inside = path
        .strip_prefix(root)
        .is_some_and(|rest| rest.starts_with('/'));
    inside || path == root
}

pub(crate) fn left_out(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let Some(root) = root(ctx)? else {
        return Ok(None);
    };
    if !beneath(&root, path) {
        return Ok(Some(format!("outside {root}, where harness keeps prompts")));
    }
    if kept(ctx, path)? {
        return Ok(None);
    }
    Ok(Some(
        "not harness's: the nearest write list at or above it is not harness's own".to_owned(),
    ))
}

fn kept(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    match guarded(ctx, path)? {
        Some(nearest) => held(ctx, &nearest),
        None => Ok(false),
    }
}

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

pub(crate) fn carried(ctx: &QueryCtx, target: &str, payload: &[u8]) -> Result<(), Error> {
    if target != files::PROGRAM {
        return Ok(());
    }
    let Some(root) = root(ctx)? else {
        return Ok(());
    };
    let Ok(op) = abi::decode::<files::Op>(payload) else {
        return Err(unauthorized(format!(
            "harness carries no files op it can't read while {root} is its own"
        )));
    };
    let paths: Vec<String> = match &op {
        files::Op::Commit { changes, .. } => changes
            .iter()
            .flat_map(|change| change.paths())
            .map(str::to_owned)
            .collect(),
        files::Op::SealedCommit {
            folder, changes, ..
        } => std::iter::once(folder.as_str())
            .chain(changes.iter().flat_map(|change| change.paths()))
            .map(str::to_owned)
            .collect(),
        files::Op::Guard { path }
        | files::Op::Unguard { path }
        | files::Op::SealFolder { path, .. }
        | files::Op::CommitFolder { path, .. }
        | files::Op::Rejoin { path } => vec![path.clone()],
        files::Op::Vacate { paths } => paths.clone(),
        files::Op::Pin { .. }
        | files::Op::Unpin { .. }
        | files::Op::Watch { .. }
        | files::Op::AdoptOwners { .. }
        | files::Op::HoldHead { .. }
        | files::Op::Migrate { .. }
        | files::Op::PublishKeyPackages { .. }
        | files::Op::Sweep { .. } => Vec::new(),
    };
    match paths.iter().find(|path| beneath(&root, path)) {
        Some(path) => Err(unauthorized(format!(
            "{path} is beneath {root}, which harness alone writes: change a prompt with harness Revise"
        ))),
        None => Ok(()),
    }
}

enum Owned {
    Agent(Agent),
    Context,
    Person { in_context: bool },
}

fn owned_by(ctx: &QueryCtx, root: &str, path: &str) -> Result<Owned, Error> {
    let context = crate::network_context::root(ctx)?;
    if let Some(context) = context {
        let rule = format!("{context}/{RULE}");
        if path == rule {
            return Ok(Owned::Person { in_context: false });
        }
        if beneath(&context, path) {
            let by_a_person = crate::network_context::revised_by_a_person(ctx, &context, path)?;
            return Ok(match by_a_person {
                true => Owned::Person { in_context: true },
                false => Owned::Context,
            });
        }
    }
    let below = path.strip_prefix(root).unwrap_or_default();
    let folder = below
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or_default();
    let agent = match folder.parse::<AccountNumber>() {
        Ok(number) => harnessed_agent(ctx, number)?,
        Err(_) => None,
    };
    agent.map(Owned::Agent).ok_or_else(|| {
        invalid(format!(
            "{path} is neither an agent's prompt ({root}/<account>/…) nor the network's context"
        ))
    })
}

fn is_user(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    Ok(profile(ctx, account)?.is_some_and(|profile| profile.kind == Kind::User))
}

fn caller(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    match ctx.env().sender {
        Some(Principal::Account(number)) => Ok(number),
        Some(Principal::Root) | None => Err(unauthorized("an account asks for this")),
    }
}

fn may_revise(
    ctx: &QueryCtx,
    owned: &Owned,
    path: &str,
    by: AccountNumber,
    author: &Principal,
) -> Result<(), Error> {
    let by_user = is_user(ctx, by)?;
    match owned {
        Owned::Agent(agent) => {
            let its_own = by == agent.number;
            let its_manager = by == agent.manager;
            let admitted = its_own || its_manager || by_user;
            match admitted {
                true => Ok(()),
                false => Err(unauthorized(format!(
                    "resolve: {}'s prompt is revised by the agent, its manager or a person",
                    agent.name
                ))),
            }
        }
        Owned::Context => {
            let from_a_person = match author {
                Principal::Account(number) => is_user(ctx, *number)?,
                Principal::Root => false,
            };
            match from_a_person {
                true => Ok(()),
                false => Err(unauthorized(
                    "source: the network's context is revised on a person's message",
                )),
            }
        }
        Owned::Person { .. } => match by_user {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "resolve: {path} is revised by a person, not on a person's message"
            ))),
        },
    }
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
    owned: &Owned,
    model_of: Option<AccountNumber>,
    by: AccountNumber,
) -> Result<Agent, Error> {
    let named = match owned {
        Owned::Agent(agent) => Some(agent.number),
        Owned::Context | Owned::Person { .. } => None,
    };
    let number = model_of.or(named).unwrap_or(by);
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

async fn put(
    ctx: &Ctx,
    base: Option<BlobId>,
    message: String,
    files: Vec<(String, Vec<u8>)>,
    removed: Vec<String>,
    line: &[u8],
) -> Result<BlobId, Error> {
    let mut changes = Vec::new();
    for (index, (path, bytes)) in files.into_iter().enumerate() {
        let held = [line, b"/", &(index as u64).to_be_bytes()].concat();
        let content = crate::tools::files::chunked(ctx, &held, &bytes)?;
        changes.push(files::Change::Put {
            path,
            exec: false,
            meta: BTreeMap::new(),
            content,
        });
    }
    changes.extend(
        removed
            .into_iter()
            .map(|path| files::Change::Remove { path }),
    );
    let commit = files::Op::Commit {
        base,
        message,
        changes,
    };
    let answer = ctx.call_raw(files::PROGRAM, abi::encode(&commit)).await;
    ctx.blob_release_lines(line.to_vec());
    abi::decode(&answer?).map_err(::program::kernel::error_from)
}

fn revised(ctx: &ExecCtx, owned: &Owned) -> Result<(), Error> {
    let scope = match owned {
        Owned::Agent(agent) => format!("agent/{}", agent.number),
        Owned::Context | Owned::Person { in_context: true } => NETWORK.to_owned(),
        Owned::Person { in_context: false } => return Ok(()),
    };
    let next = REVISIONS.get(ctx)?.unwrap_or(0) + 1;
    REVISIONS.put(ctx, &next);
    REVISED.put(ctx, &scope, &next);
    Ok(())
}

pub(crate) fn system_refresh(
    ctx: &QueryCtx,
    thread: u64,
    agent: AccountNumber,
) -> Result<Option<u64>, Error> {
    let revised = REVISED.get(ctx, &format!("agent/{agent}"))?.unwrap_or(0);
    let seen = SYSTEM_SEEN.get(ctx, &thread)?.unwrap_or(0);
    Ok((revised > seen).then_some(revised))
}

pub(crate) fn system_refreshed(ctx: &ExecCtx, thread: u64, revision: u64) {
    SYSTEM_SEEN.put(ctx, &thread, &revision);
}

pub(crate) fn context_refresh(ctx: &QueryCtx, thread: u64) -> Result<Option<u64>, Error> {
    let revised = REVISED.get(ctx, &NETWORK.to_owned())?.unwrap_or(0);
    let seen = CONTEXT_SEEN.get(ctx, &thread)?.unwrap_or(0);
    Ok((revised > seen).then_some(revised))
}

pub(crate) fn context_refreshed(ctx: &ExecCtx, thread: u64, revision: u64) {
    CONTEXT_SEEN.put(ctx, &thread, &revision);
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) {
    SYSTEM_SEEN.remove(ctx, &thread);
    CONTEXT_SEEN.remove(ctx, &thread);
}

fn the_root(ctx: &QueryCtx) -> Result<String, Error> {
    root(ctx)?.ok_or_else(|| {
        not_found("files' params name no root harness owns, so harness keeps no prompts")
    })
}

pub(crate) fn compaction_instruction(
    ctx: &QueryCtx,
    agent: AccountNumber,
) -> Result<Option<String>, Error> {
    let network = match crate::network_context::root(ctx)? {
        Some(context) => instruction_in(ctx, &format!("{context}/{COMPACTION}"))?,
        None => None,
    };
    let own = match root(ctx)? {
        Some(root) => {
            let path = format!("{root}/{agent}/{COMPACTION}");
            match kept(ctx, &path)? {
                true => instruction_in(ctx, &path)?,
                false => None,
            }
        }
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
    let root = the_root(ctx)?;
    if !beneath(&root, &path) {
        return Err(invalid(format!("resolve: {path} is not beneath {root}")));
    }
    let by = caller(ctx)?;
    let owned = owned_by(ctx, &root, &path)?;
    let (snapshot, before) = before_revise(ctx, &path)?;
    let message = source_message(ctx, by, &source)?;
    may_revise(ctx, &owned, &path, by, &message.author)?;
    let (_, rule) = rule_text(ctx)?;
    let agent = repassing(ctx, &owned, model_of, by)?;
    let existed = before.is_some();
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
    let mut files = vec![(path.clone(), written.clone().into_bytes())];
    if existed {
        files.push((
            replaced_at(&root, snapshot, &path),
            text.as_bytes().to_vec(),
        ));
    }
    let at = put(
        ctx,
        Some(snapshot),
        commit_message,
        files,
        Vec::new(),
        &line,
    )
    .await?;
    let read_in_prompts = file_name(&path) != COMPACTION;
    if read_in_prompts {
        revised(ctx, &owned)?;
    }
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

fn may_adopt(ctx: &ExecCtx, agent: &Agent) -> Result<(), Error> {
    if by_the_vote_or_the_names_holder(ctx, "adopts an agent's prompt").is_ok() {
        return Ok(());
    }
    let by = caller(ctx)?;
    let its_manager = by == agent.manager;
    let admitted = its_manager || is_user(ctx, by)?;
    if admitted {
        return Ok(());
    }
    Err(unauthorized(format!(
        "{}'s prompt is adopted by its manager, a person or whoever holds harness's name",
        agent.name
    )))
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

async fn locked(ctx: &Ctx, root: &str) -> Result<(), Error> {
    if guarded(ctx, root)?.as_deref() == Some(root) {
        if held(ctx, root)? {
            return Ok(());
        }
        return Err(unauthorized(format!(
            "{root} keeps a write list harness does not hold: its owner removes it before harness keeps prompts there"
        )));
    }
    let guard = files::Op::Guard {
        path: root.to_owned(),
    };
    ctx.call_raw(files::PROGRAM, abi::encode(&guard)).await?;
    Ok(())
}

fn unclaimed(ctx: &QueryCtx, root: &str, folder: &str) -> Result<(), Error> {
    let mut claimed = Vec::new();
    for path in files_beneath(ctx, folder)? {
        if !kept(ctx, &path)? {
            claimed.push(path);
        }
    }
    if claimed.is_empty() {
        return Ok(());
    }
    Err(unauthorized(format!(
        "{} beneath {folder} keep their writers' own lists, written before harness guarded {root}: their writers remove them first",
        claimed.join(", ")
    )))
}

fn replaced_at(root: &str, snapshot: BlobId, path: &str) -> String {
    let below = path.strip_prefix(root).unwrap_or(path);
    format!("{root}/{REPLACED}/{}{below}", abi::hex(snapshot.digest()))
}

pub(crate) async fn adopt(
    ctx: &Ctx,
    number: AccountNumber,
    with: Vec<String>,
) -> Result<(), Error> {
    let root = the_root(ctx)?;
    let Some(agent) = harnessed_agent(ctx, number)? else {
        return Err(not_found(format!(
            "account {number} is no agent harness runs"
        )));
    };
    may_adopt(ctx, &agent)?;
    if beneath(&root, &agent.path) {
        return Err(invalid(format!(
            "{}'s prompt is beneath {root} already",
            agent.name
        )));
    }
    let folder = format!("{root}/{number}");
    let (base, config) = crate::agents::read(ctx, &agent.path, None)?;
    let parsed = PromptConfig::parse(&config)
        .map_err(|malformed| invalid(format!("{}: {malformed}", agent.path)))?;
    let mut files = Vec::new();
    let mut opens = Vec::new();
    let mut sources = vec![agent.path.clone()];
    for path in parsed.pin.opens_with.iter().chain(&with) {
        let (_, bytes) = crate::agents::read(ctx, path, None)?;
        let to = format!("{folder}/{}", file_name(path));
        files.push((to.clone(), bytes));
        opens.push(to);
        if !sources.contains(path) {
            sources.push(path.clone());
        }
    }
    let config = with_opens(&config, &opens)
        .map_err(|malformed| invalid(format!("{}: {malformed}", agent.path)))?;
    let to = format!("{folder}/{CONFIG}");
    files.push((to.clone(), config.into_bytes()));
    locked(ctx, &root).await?;
    unclaimed(ctx, &root, &folder)?;
    let message = format!(
        "move {}'s prompt from {} to {folder}",
        agent.name, agent.path
    );
    let line = format!("adopt/{number}").into_bytes();
    put(ctx, Some(base), message, files, sources, &line).await?;
    let set = identity::Op::SetScript {
        account: number,
        script: Some(Script {
            calls: ctx.env().program.clone(),
            config: to.clone(),
        }),
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    ctx.call_raw_as(number, identity, abi::encode(&set)).await?;
    ctx.set_return_data(abi::encode(&to));
    Ok(())
}

pub(crate) async fn adopt_context(ctx: &Ctx, rule: String) -> Result<(), Error> {
    by_the_vote_or_the_names_holder(ctx, "adopts the network's context")?;
    let root = the_root(ctx)?;
    let Some(from) = crate::network_context::root(ctx)? else {
        return Err(not_found("the network names no context to adopt"));
    };
    if beneath(&root, &from) {
        return Err(invalid(format!(
            "the network's context is beneath {root} already"
        )));
    }
    let to = format!("{root}/{NETWORK}");
    let mut files = Vec::new();
    for path in files_beneath(ctx, &from)? {
        let (_, bytes) = crate::agents::read(ctx, &path, None)?;
        let below = path.strip_prefix(&from).unwrap_or(&path);
        files.push((format!("{to}{below}"), bytes));
    }
    let (base, bytes) = crate::agents::read(ctx, &rule, None)?;
    files.push((format!("{to}/{RULE}"), bytes));
    locked(ctx, &root).await?;
    unclaimed(ctx, &root, &to)?;
    let mut sources = vec![from.clone()];
    if !beneath(&from, &rule) {
        sources.push(rule.clone());
    }
    let message = format!("move the network's context from {from}, its revise rule from {rule}");
    put(ctx, Some(base), message, files, sources, b"adopt/context").await?;
    crate::network_context::moved(ctx, to.clone());
    ctx.set_return_data(abi::encode(&to));
    Ok(())
}

fn files_beneath(ctx: &QueryCtx, folder: &str) -> Result<Vec<String>, Error> {
    let mut paths = Vec::new();
    let mut page = store::PageRequest::every();
    loop {
        let asked = files::Query::Find {
            prefix: format!("{folder}/"),
            at: None,
            page,
        };
        let listing = match ctx.query(files::PROGRAM, &asked)? {
            files::Reply::Listing { entries, .. } => entries,
            other => return Err(unexpected_reply(files::PROGRAM, "Find", &other)),
        };
        let found = listing
            .items
            .into_iter()
            .filter_map(|entry| match entry.node {
                files::Node::File { .. } => Some(entry.path),
                files::Node::Dir { .. } | files::Node::Symlink { .. } => None,
            });
        paths.extend(found);
        let Some(after) = listing.next else {
            return Ok(paths);
        };
        page = store::PageRequest {
            after: Some(after),
            ..store::PageRequest::every()
        };
    }
}

pub(crate) async fn restore(ctx: &Ctx, path: String, snapshot: BlobId) -> Result<(), Error> {
    let root = the_root(ctx)?;
    if !beneath(&root, &path) {
        return Err(invalid(format!("{path} is not beneath {root}")));
    }
    let by = caller(ctx)?;
    if !is_user(ctx, by)? {
        return Err(unauthorized("a prompt is restored by a person"));
    }
    let owned = owned_by(ctx, &root, &path)?;
    let kept = replaced_at(&root, snapshot, &path);
    if let Some(reason) = left_out(ctx, &kept)? {
        return Err(unauthorized(format!("{kept} is {reason}")));
    }
    let (head, now) = crate::agents::read(ctx, &path, None)?;
    let (_, bytes) = crate::agents::read(ctx, &kept, None).map_err(|error| {
        if error.code != code::NOT_FOUND {
            return error;
        }
        not_found(format!(
            "no Revise of {path} replaced it as it read at {snapshot:?}: Restore takes the snapshot a Revise answers as replaced"
        ))
    })?;
    let message = format!("restore {path} as it read at {snapshot:?}, by account {by}");
    let line = format!("restore/{}/{by}", ctx.env().height).into_bytes();
    let (before, after) = (now.len() as u64, bytes.len() as u64);
    let back = replaced_at(&root, head, &path);
    let files = vec![(path, bytes), (back, now)];
    let at = put(ctx, Some(head), message, files, Vec::new(), &line).await?;
    revised(ctx, &owned)?;
    let answer = Revised {
        snapshot: at,
        replaced: head,
        before,
        after,
        note: format!("restored as it read at {snapshot:?}"),
    };
    ctx.set_return_data(abi::encode(&answer));
    Ok(())
}

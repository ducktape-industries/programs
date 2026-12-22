//! The create form as one `op.bulk`: identity's `CreateAgent`, a files commit of its configuration
//! (chunk blobs put first), the file's guard and policy, `SetScript` and `SetOwnership` filled with
//! the new account; all land or none. Resume and edit send the same steps for an account that is.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::methods::{BlobBody, BulkStep, Bulked, NewBlob, OpBulk, PutBlobs, bulk_fill, encode};
use view::prelude::*;

use access_contract::Writers;
use harness_contract::{AgentSetup, BlobId, Config, Configured, Pin, Thinking};
use identity_contract::{Contract as Identity, Ownership, Party, Script};
use policy_view::link;

use crate::read::{self, Detail};
use crate::{Agents, Screen, applied};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Draft {
    pub name: TextField,
    pub path: TextField,
    // the model as its vendor names it, and the provider whose route reaches it
    #[serde(default)]
    pub vendor: TextField,
    #[serde(default)]
    pub provider: Option<String>,
    pub max_tokens: TextField,
    pub thinking: Option<Thinking>,
    pub system: TextField,
    // an edit's prompt as it opened: the body is written only once the field moves from it
    #[serde(default)]
    pub prompt: String,
    pub answers: Answers,
    pub listed: TextField,
    /// who may change the configuration file, as an edit picks it; none keeps its list
    pub changers: Option<Changers>,
    pub changers_listed: TextField,
    /// the two lists as an edit opened with them: what it sends only when they change
    pub was: Option<Lists>,
    pub created: Option<u64>,
    pub again: bool,
    pub base: Option<[u8; 32]>,
    pub script_path: Option<String>,
    pub problem: Option<String>,
    #[serde(skip)]
    pub sending: Option<Task<()>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Answers {
    Manager,
    #[default]
    Anyone,
    Listed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Changers {
    Manager,
    Listed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lists {
    pub answers: Answers,
    pub listed: String,
    pub changers: Option<Changers>,
    pub changers_listed: String,
}

pub(crate) struct Form {
    pub path: String,
    pub writes: Writes,
    pub ownership: Ownership,
    /// the file's own list, when an edit picks one
    pub changers: Option<Ownership>,
}

pub(crate) enum Writes {
    Whole { config: Config, provider: String },
    Edit { body: Option<String> },
}

struct Plan {
    keep: Option<Ownership>,
    script: bool,
    answer: Option<Ownership>,
}

struct Made {
    name: String,
    account: Option<u64>,
    base: Option<[u8; 32]>,
    from: String,
    me: u64,
}

pub(crate) const VENDOR_HINT: &str = "The model as its vendor names it, like claude-opus-5-5.";
pub(crate) const PROVIDER_PICK_HINT: &str =
    "The provider whose accounts answer it: Models lists each one's.";
pub(crate) const CREATE_INTRO: &str = "A new account you manage, handed to harness.";
pub(crate) const EDIT_INTRO: &str = "Saving writes the configuration file's system prompt and keeps its front matter, which the agent's Setup edits; the next model call reads it.";

pub(crate) fn off_the_list(provider: &str) -> String {
    format!("The models {provider} lists. You can also type one that isn’t here.")
}

pub(crate) fn proposed_path(name: &str) -> String {
    let slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c.is_alphanumeric() || c == '-' || c == '_' {
            true => c,
            false => '-',
        })
        .collect();
    let named = match slug.is_empty() {
        true => "<name>".to_owned(),
        false => slug,
    };
    format!("/shared/agents/{named}/agent.md")
}

impl Draft {
    /// What the form's one press does next.
    pub fn verb(&self) -> &'static str {
        match (self.again, self.created) {
            (true, _) => "Save",
            (false, None) => "Create",
            (false, Some(_)) => "Continue",
        }
    }

    /// What a create sends, as one confirm.
    pub fn steps(&self) -> Vec<&'static str> {
        vec![
            "Create the account",
            "Write its configuration",
            "Make it yours alone to change",
            "Hand it to harness",
            "Who it answers, if more than you",
        ]
    }

    pub fn path(&self) -> String {
        let typed = self.path.text().trim().to_owned();
        match typed.is_empty() {
            true => proposed_path(&self.name.text()),
            false => typed,
        }
    }

    pub fn checked(&self) -> Result<Form, String> {
        if self.name.text().trim().is_empty() {
            return Err("Name the agent.".into());
        }
        let path = self.path();
        let system = self.system.text().trim().to_owned();
        let writes = match self.again {
            true => Writes::Edit {
                body: (system != self.prompt).then_some(system),
            },
            false => {
                let config = self.config(system)?;
                let Some(provider) = self.provider.clone() else {
                    return Err(crate::setup::PICK_PROVIDER.into());
                };
                Writes::Whole { config, provider }
            }
        };
        let ownership = match self.answers {
            Answers::Manager => Ownership::Owner,
            Answers::Anyone => Ownership::Anyone,
            Answers::Listed => match parse_listed_parties(&self.listed.text()) {
                Some(parties) => Ownership::Listed(parties),
                None => {
                    return Err(
                        "List the account numbers and programs it answers, like 7, 12, forge."
                            .into(),
                    );
                }
            },
        };
        let changers = match self.changers {
            None => None,
            Some(Changers::Manager) => Some(Ownership::Owner),
            Some(Changers::Listed) => match parse_listed_parties(&self.changers_listed.text()) {
                Some(parties) => Some(Ownership::Listed(parties)),
                None => {
                    return Err(
                        "List the account numbers and programs that may change the configuration, like 7, 12."
                            .into(),
                    );
                }
            },
        };
        Ok(Form {
            path,
            writes,
            ownership,
            changers,
        })
    }

    fn config(&self, system: String) -> Result<Config, String> {
        let model = self.vendor.text().trim().to_owned();
        if model.is_empty() {
            return Err(crate::setup::NAME_MODEL.into());
        }
        let max_tokens = match self.max_tokens.text().trim().parse::<u32>() {
            Ok(max) if max > 0 => max,
            _ => return Err("Max output tokens is a whole number, at least 1.".into()),
        };
        Ok(Config {
            model,
            max_tokens,
            wait: None,
            thinking: self.thinking,
            server_tools: Vec::new(),
            listen: Vec::new(),
            compact_at: None,
            system,
            single_conversation: false,
        })
    }

    fn lists(&self) -> Lists {
        Lists {
            answers: self.answers,
            listed: self.listed.text().trim().to_owned(),
            changers: self.changers,
            changers_listed: self.changers_listed.text().trim().to_owned(),
        }
    }

    fn plan(&self, form: &Form) -> Plan {
        let moved = self.script_path.as_deref() != Some(form.path.as_str());
        let (now, was) = (self.lists(), self.was.clone().unwrap_or_default());
        let relisted = self.again
            && now.changers.is_some()
            && (now.changers, &now.changers_listed) != (was.changers, &was.changers_listed);
        let answers_more = match self.again {
            true => (now.answers, &now.listed) != (was.answers, &was.listed),
            false => form.ownership != Ownership::Anyone,
        };
        Plan {
            keep: (moved || relisted).then(|| form.changers.clone().unwrap_or(Ownership::Owner)),
            script: moved,
            answer: answers_more.then(|| form.ownership.clone()),
        }
    }
}

impl Draft {
    fn editing(detail: &Detail, setup: &AgentSetup, name: &str) -> Draft {
        let prompt = setup
            .configured
            .config()
            .map(|(_, config)| config.system.clone());
        let prompt = prompt.unwrap_or_default();
        let (answers, listed) = match &detail.ownership {
            Ownership::Owner => (Answers::Manager, String::new()),
            Ownership::Anyone => (Answers::Anyone, String::new()),
            Ownership::Listed(parties) => (Answers::Listed, parties_as_field_text(parties)),
        };
        let (changers, changers_listed) = match &detail.config_writers {
            Some(Writers::Listed { at, list, .. }) if *at == setup.path => match list {
                Ownership::Owner => (Some(Changers::Manager), String::new()),
                Ownership::Listed(parties) => {
                    (Some(Changers::Listed), parties_as_field_text(parties))
                }
                Ownership::Anyone => (None, String::new()),
            },
            Some(_) | None => (None, String::new()),
        };
        let was = Lists {
            answers,
            listed: listed.clone(),
            changers,
            changers_listed: changers_listed.clone(),
        };
        Draft {
            name: TextField::new(name),
            path: TextField::new(setup.path.clone()),
            system: TextField::new(prompt.clone()),
            prompt,
            answers,
            listed: TextField::new(listed),
            changers,
            changers_listed: TextField::new(changers_listed),
            was: Some(was),
            created: Some(setup.agent),
            again: true,
            base: base_of(&setup.configured),
            script_path: Some(setup.path.clone()),
            ..Draft::default()
        }
    }
}

fn party(word: &str) -> Party {
    match word.parse::<u64>() {
        Ok(number) => Party::Account(number),
        Err(_) => Party::Program(word.to_owned()),
    }
}

fn parse_listed_parties(listed: &str) -> Option<Vec<Party>> {
    let parties: Vec<Party> = listed
        .split([',', ' '])
        .filter(|word| !word.is_empty())
        .map(party)
        .collect();
    (!parties.is_empty()).then_some(parties)
}

fn parties_as_field_text(parties: &[Party]) -> String {
    let words: Vec<String> = parties
        .iter()
        .map(|party| match party {
            Party::Account(number) => number.to_string(),
            Party::Program(program) => program.clone(),
        })
        .collect();
    words.join(", ")
}

pub(crate) fn base_of(configured: &Configured) -> Option<[u8; 32]> {
    let snapshot = match configured {
        Configured::Unreadable { .. } | Configured::External => None,
        Configured::Malformed { snapshot, .. }
        | Configured::Provided { snapshot, .. }
        | Configured::Unprovided { snapshot, .. } => Some(*snapshot),
    };
    match snapshot {
        Some(BlobId::Sha256(digest)) => Some(digest),
        Some(BlobId::Sha1(_)) | None => None,
    }
}

async fn holds(host: &Host, path: &str, bytes: &[u8]) -> Result<bool, String> {
    let asked = files_contract::ask::Read {
        path: path.to_owned(),
        at: None,
        offset: 0,
        len: files_contract::CHUNK_SIZE,
    };
    match host.query(asked).await {
        Ok(held) => Ok(held.bytes == bytes),
        Err(refusal) if refusal.code == files_contract::code::NOT_FOUND => Ok(false),
        Err(refusal) => Err(design::sentence(&refusal)),
    }
}

pub(crate) async fn write_file(
    host: &Host,
    path: String,
    base: Option<[u8; 32]>,
    bytes: Vec<u8>,
    message: String,
) -> Result<(), String> {
    let op = commit_of(host, path, base, bytes, message).await?;
    applied(host.ask::<Submit<files_contract::Contract>>(op).await).map(|_| ())
}

async fn commit_of(
    host: &Host,
    path: String,
    base: Option<[u8; 32]>,
    bytes: Vec<u8>,
    message: String,
) -> Result<files_contract::Op, String> {
    let size = bytes.len() as u64;
    let blobs: Vec<NewBlob> = bytes
        .chunks(files_contract::CHUNK_SIZE as usize)
        .map(|chunk| NewBlob {
            kind: files_contract::CHUNK.into(),
            body: BlobBody::Bytes(chunk.to_vec()),
        })
        .collect();
    let digests = match blobs.is_empty() {
        true => Vec::new(),
        false => host
            .put(PutBlobs { blobs })
            .await
            .map_err(|refusal| design::sentence(&refusal))?,
    };
    let chunks = digests.into_iter().map(BlobId::Sha256).collect();
    Ok(files_contract::Op::Commit {
        base: base.map(BlobId::Sha256),
        message,
        changes: vec![files_contract::Change::Put {
            path,
            exec: false,
            meta: BTreeMap::new(),
            content: files_contract::Content::Chunks { size, chunks },
        }],
    })
}

async fn bundle(host: &Host, made: &Made, form: Form, plan: Plan) -> Result<Vec<BulkStep>, String> {
    let said = |refusal: Error| design::sentence(&refusal);
    let mut steps = Vec::new();
    if made.account.is_none() {
        let create = identity_contract::Op::CreateAgent {
            name: made.name.clone(),
        };
        steps.push(link::step::<Identity>(&create));
    }
    if let Some(commit) = configuration(host, made, &form).await? {
        steps.push(link::step::<files_contract::Contract>(&commit));
    }
    if let Some(list) = plan.keep {
        let path = form.path.clone();
        let write = link::writers(&list);
        let listed = link::access_step(host, files_contract::PROGRAM, &path, &write).await;
        steps.extend(listed.map_err(said)?);
        let guarded = host
            .query(files_contract::ask::Guarded { path: path.clone() })
            .await
            .map_err(said)?;
        if guarded.as_deref() != Some(path.as_str()) {
            let guard = files_contract::Op::Guard { path: path.clone() };
            steps.push(link::step::<files_contract::Contract>(&guard));
        }
        let item = policy_view::Item {
            program: files_contract::PROGRAM.to_owned(),
            key: files_contract::guard_key(&path),
            label: path,
        };
        let owner = ownership_contract::Party::Account(made.me);
        let first = steps.len() as u32;
        let linked = link::link(host, item, owner, write, first).await;
        steps.extend(linked.map_err(said)?);
    }
    if plan.script {
        let script = Script {
            calls: harness_contract::PROGRAM.to_owned(),
            config: form.path.clone(),
        };
        steps.push(for_agent(made.account, |account| {
            identity_contract::Op::SetScript {
                account,
                script: Some(script.clone()),
            }
        })?);
    }
    if let Some(ownership) = plan.answer {
        steps.push(for_agent(made.account, |account| {
            identity_contract::Op::SetOwnership {
                account,
                ownership: ownership.clone(),
            }
        })?);
    }
    Ok(steps)
}

async fn configuration(
    host: &Host,
    made: &Made,
    form: &Form,
) -> Result<Option<files_contract::Op>, String> {
    let bytes = match &form.writes {
        Writes::Whole { config, provider } => {
            let pin = Pin {
                provider: Some(provider.clone()),
                ..Pin::default()
            };
            let whole = config.write(&pin).into_bytes();
            if holds(host, &form.path, &whole).await? {
                return Ok(None);
            }
            whole
        }
        Writes::Edit { body } => {
            let file = read::file(host, &made.from, made.base.map(BlobId::Sha256)).await?;
            match body {
                Some(system) => harness_contract::config::with_body(&file, system)
                    .map_err(|malformed| {
                        format!(
                            "The file keeps no front matter to write the prompt under: {malformed}."
                        )
                    })?
                    .into_bytes(),
                None => file,
            }
        }
    };
    let message = match made.account {
        Some(account) => format!("Configure agent {} (account {account})", made.name),
        None => format!("Configure agent {}", made.name),
    };
    let commit = commit_of(host, form.path.clone(), made.base, bytes, message).await?;
    Ok(Some(commit))
}

fn for_agent(
    account: Option<u64>,
    op: impl Fn(u64) -> identity_contract::Op,
) -> Result<BulkStep, String> {
    let Some(account) = account else {
        let fill = bulk_fill(0, &encode(&op(0)), &encode(&op(u64::MAX)))?;
        let mut step = link::step::<Identity>(&op(0));
        step.fills.push(fill);
        return Ok(step);
    };
    Ok(link::step::<Identity>(&op(account)))
}

impl Agents {
    pub(crate) fn start_create(&mut self, cx: &mut Context<Self>) {
        self.draft = Draft::default();
        self.go(Screen::Create, cx);
    }

    pub(crate) fn resume(&mut self, agent: u64, name: &str, cx: &mut Context<Self>) {
        self.draft = Draft {
            name: TextField::new(name),
            created: Some(agent),
            ..Draft::default()
        };
        self.go(Screen::Create, cx);
    }

    fn editing(&self, name: &str) -> Option<Draft> {
        let detail = self.detail.ready()?;
        Some(Draft::editing(detail, detail.setup.as_ref()?, name))
    }

    pub(crate) fn edit(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.editing(name) else {
            return;
        };
        self.draft = draft;
        self.go(Screen::Create, cx);
    }

    pub(crate) fn advance(&mut self, cx: &mut Context<Self>) {
        if self.draft.sending.is_some() {
            return;
        }
        let form = match self.draft.checked() {
            Ok(form) => form,
            Err(problem) => {
                self.draft.problem = Some(problem);
                return cx.notify();
            }
        };
        let Some(me) = self.me else {
            return;
        };
        self.draft.problem = None;
        let plan = self.draft.plan(&form);
        let made = Made {
            name: self.draft.name.text().trim().to_owned(),
            account: self.draft.created,
            base: self.draft.base,
            from: (self.draft.script_path.clone()).unwrap_or_else(|| form.path.clone()),
            me,
        };
        let creating = made.account.is_none();
        let host = cx.host();
        let work = async move {
            let steps = match bundle(&host, &made, form, plan).await {
                Ok(steps) => steps,
                Err(problem) => return Ok(Err(problem)),
            };
            if steps.is_empty() {
                return Ok(Ok(None));
            }
            host.ask::<OpBulk>(steps)
                .await
                .map(|bulked| Ok(Some(bulked)))
        };
        self.draft.sending = Some(cx.land(work, move |view, answer, cx| {
            view.draft.sending = None;
            view.bulked(answer, creating, cx);
        }));
        cx.notify();
    }

    fn bulked(
        &mut self,
        answer: Result<Result<Option<Bulked>, String>, Error>,
        creating: bool,
        cx: &mut Context<Self>,
    ) {
        let sent = match answer {
            Ok(Ok(Some(sent))) => Ok(sent),
            Ok(Ok(None)) => return self.finish(self.draft.created, cx),
            Ok(Err(problem)) => return self.refused(problem, cx),
            Err(unsent) => Err(unsent),
        };
        if let Ok(Bulked::Applied { outputs, .. }) = &sent {
            let agent = match self.draft.created {
                Some(agent) => Ok(agent),
                None => outputs
                    .first()
                    .ok_or_else(|| "No account number came back.".to_owned())
                    .and_then(|output| {
                        view::methods::decode::<u64>(output)
                            .map_err(|error| format!("No account number came back: {error}"))
                    }),
            };
            return match agent {
                Ok(agent) => self.finish(Some(agent), cx),
                Err(problem) => self.refused(problem, cx),
            };
        }
        let in_doubt = matches!(sent, Ok(Bulked::InDoubt { .. }));
        let mut problem = design::failure(&sent.map(Bulked::submitted))
            .expect("only a landed bulk has no failure");
        if creating && in_doubt {
            problem.push_str(" Look for the account before you create another.");
        }
        self.refused(problem, cx);
    }

    fn finish(&mut self, agent: Option<u64>, cx: &mut Context<Self>) {
        self.draft = Draft::default();
        match agent {
            Some(agent) => self.go(Screen::Agent(agent), cx),
            None => cx.notify(),
        }
    }

    fn refused(&mut self, problem: String, cx: &mut Context<Self>) {
        self.draft.problem = Some(problem);
        cx.notify();
    }
}

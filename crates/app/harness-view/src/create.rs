//! The create form as one `op.bulk`: identity's `CreateAgent`, a files commit of its configuration
//! (chunk blobs put first), the file's guard and policy, `SetScript` and `SetOwnership` filled with
//! the new account; all land or none. Resume and edit send the same steps for an account that is.
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::methods::{BlobBody, BulkStep, NewBlob, PutBlobs, bulk_fill, decode, encode};
use view::prelude::*;

use both_edits::both;
use harness_contract::{AgentSetup, BlobId, Config, Pin, Thinking, config};
use identity_contract::{Contract as Identity, Ownership, Party, Script};
use ownership_contract::{Party as Changer, Writers};
use policy_view::link::{self, Act, Change};
use starting_team::ONBOARDING;

use crate::problem::{self, Problem};
use crate::read::{self, Changing, Detail, StandingFile};
use crate::sends::{self, Sent, Undone};
use crate::words::{Called, asks_a_model, may_change};
use crate::{Agents, Screen};

pub(crate) const NEW_PLACE: &str = "create";
pub(crate) const EDIT_PLACE: &str = "edit/";

const GROUP: &str = "group#";
const VOTE: &str = "#vote";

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
    /// what the words in the field were written over, where that is not the prompt as it opened
    #[serde(default)]
    pub began: Option<String>,
    pub answers: Answers,
    pub listed: TextField,
    /// who may change the configuration file, as an edit picks it; none keeps its list
    pub changers: Option<Changers>,
    pub changers_listed: TextField,
    /// the two lists as an edit opened with them: what it sends only when they change
    pub was: Option<Lists>,
    pub created: Option<u64>,
    pub again: bool,
    /// whether a form was opened in it since the last one was sent
    #[serde(default)]
    pub is_open: bool,
    /// who may change the file an edit opened on, where that is none of what the form lets pick
    #[serde(default)]
    pub unpicked: Option<String>,
    pub script_path: Option<String>,
    #[serde(skip)]
    pub problem: Option<Problem>,
    #[serde(skip)]
    pub sending: Option<Rc<Sent>>,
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
    pub changers: Option<Writers>,
}

pub(crate) enum Writes {
    Whole { config: Config, provider: String },
    Edit { began: String, body: Option<String> },
}

struct Plan {
    /// what becomes of who may change the configuration file
    keep: Option<Act>,
    script: bool,
    answers: Vec<Answering>,
}

/// One step of whom an agent answers: who may picked anew, or one party come or gone.
enum Answering {
    Anew(Ownership),
    Party { party: Party, answered: bool },
    Narrowed(Party),
}

impl Answering {
    fn op(&self, account: u64) -> identity_contract::Op {
        match self {
            Self::Anew(ownership) => identity_contract::Op::SetOwnership {
                account,
                ownership: ownership.clone(),
            },
            Self::Party { party, answered } => identity_contract::Op::AnswerParty {
                account,
                party: party.clone(),
                answered: *answered,
            },
            Self::Narrowed(party) => identity_contract::Op::NarrowTo {
                account,
                party: party.clone(),
            },
        }
    }
}

struct Made {
    name: String,
    account: Option<u64>,
    from: String,
    me: u64,
}

/// What a save sends as one, and the file that stood where it writes.
struct Bundle {
    steps: Vec<BulkStep>,
    over: Option<StandingFile>,
}

pub(crate) const CREATE_INTRO: &str = "A new agent account, managed by you.";
const HAND_INTRO: &str = "Its account stays as it is; harness answers for it from here on.";
const EDIT_INTRO: &str = "Saving writes the configuration file's system prompt and keeps its front matter, which the agent's Setup edits; the next model call reads it.";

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
    /// The form's place in the window's history: whose it is, and whether it edits or begins.
    pub fn place(&self) -> String {
        match (self.again, self.created) {
            (_, None) => NEW_PLACE.to_owned(),
            (false, Some(agent)) => format!("{NEW_PLACE}/{agent}"),
            (true, Some(agent)) => format!("{EDIT_PLACE}{agent}"),
        }
    }

    pub fn stands_at(&self, place: &str) -> bool {
        self.is_open && self.place() == place
    }

    /// What the form does: edits an agent, makes one, or hands harness one that has an account.
    pub fn title(&self) -> String {
        let name = self.name.text();
        match (self.again, self.created) {
            (true, _) => format!("Edit {name}"),
            (false, None) => "Create an agent".to_owned(),
            (false, Some(_)) => format!("Run {name} on harness"),
        }
    }

    pub fn intro(&self) -> &'static str {
        match (self.again, self.created) {
            (true, _) => EDIT_INTRO,
            (false, None) => CREATE_INTRO,
            (false, Some(_)) => HAND_INTRO,
        }
    }

    /// What the form's one press does next.
    pub fn verb(&self) -> &'static str {
        match (self.again, self.created) {
            (true, _) => "Save",
            (false, None) => "Create",
            (false, Some(_)) => "Run on harness",
        }
    }

    fn doing(&self) -> String {
        let name = self.name.text().trim().to_owned();
        match (self.again, self.created) {
            (true, _) => format!("Saving {name}"),
            (false, None) => format!("Creating {name}"),
            (false, Some(_)) => format!("Handing {name} to harness"),
        }
    }

    /// What the form sends, as one confirm.
    pub fn steps(&self) -> Vec<&'static str> {
        let made = self.created.is_none().then_some("Create the account");
        let then = [
            "Write its configuration",
            "Make it yours alone to change",
            "Hand it to harness",
            "Who it answers, if more than you",
        ];
        made.into_iter().chain(then).collect()
    }

    pub fn path(&self) -> String {
        let typed = self.path.text().trim().to_owned();
        match typed.is_empty() {
            true => proposed_path(&self.name.text()),
            false => typed,
        }
    }

    pub fn checked(&self) -> Result<Form, Problem> {
        problem::name(&self.name)?;
        let path = self.path();
        let system = self.system.text().trim().to_owned();
        let writes = match self.again {
            true => {
                let began = self.began.as_ref().unwrap_or(&self.prompt).clone();
                let body = (system != began).then_some(system);
                Writes::Edit { began, body }
            }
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
            Some(Changers::Manager) => Some(Writers::Owner),
            Some(Changers::Listed) => match listed_in(&self.changers_listed.text(), changer) {
                Some(parties) => Some(Writers::Listed(parties)),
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

    fn config(&self, system: String) -> Result<Config, Problem> {
        let model = self.vendor.text().trim().to_owned();
        if model.is_empty() {
            return Err(crate::setup::NAME_MODEL.into());
        }
        let max_tokens = problem::max_tokens(&self.max_tokens)?;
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
        let listed_on = (!moved && was.changers == Some(Changers::Listed))
            .then(|| listed_in(&was.changers_listed, changer).unwrap_or_default());
        let keep = match (listed_on, form.changers.clone().unwrap_or(Writers::Owner)) {
            (Some(were), Writers::Listed(now)) => Act::Change(Change::between(&were, &now)),
            (_, picked) => Act::Pick(picked),
        };
        Plan {
            keep: (moved || relisted).then_some(keep),
            script: moved,
            answers: match self.again {
                true => answers_changed(&was, &form.ownership),
                false => answers_of_a_new_agent(&form.ownership),
            },
        }
    }
}

impl Draft {
    /// A new agent's form as it opens, its answers as long as the first team's are let be.
    fn begun() -> Draft {
        Draft {
            max_tokens: TextField::new(ONBOARDING.max_tokens.to_string()),
            is_open: true,
            ..Draft::default()
        }
    }

    fn editing(detail: &Detail, setup: &AgentSetup, name: &str, called: Called) -> Draft {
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
            Some(Changing::Guarded { at, write, .. }) if *at == setup.path => match write {
                Writers::Owner => (Some(Changers::Manager), String::new()),
                Writers::Listed(parties) => {
                    (Some(Changers::Listed), changers_as_field_text(parties))
                }
                Writers::Anyone => (None, String::new()),
            },
            Some(_) | None => (None, String::new()),
        };
        let stands = detail
            .config_writers
            .as_ref()
            .filter(|_| changers.is_none());
        let unpicked = stands.map(|writers| may_change(writers, &setup.path, called));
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
            unpicked,
            created: Some(setup.agent),
            again: true,
            is_open: true,
            script_path: Some(setup.path.clone()),
            ..Draft::default()
        }
    }
}

fn answers_of_a_new_agent(ownership: &Ownership) -> Vec<Answering> {
    match ownership {
        Ownership::Anyone => Vec::new(),
        Ownership::Owner | Ownership::Listed(_) => vec![Answering::Anew(ownership.clone())],
    }
}

fn answers_changed(was: &Lists, now: &Ownership) -> Vec<Answering> {
    match (was.answers, now) {
        (Answers::Manager, Ownership::Owner) | (Answers::Anyone, Ownership::Anyone) => Vec::new(),
        (_, Ownership::Owner | Ownership::Anyone) => vec![Answering::Anew(now.clone())],
        (Answers::Anyone, Ownership::Listed(now)) => {
            now.iter().cloned().map(Answering::Narrowed).collect()
        }
        (Answers::Manager | Answers::Listed, Ownership::Listed(now)) => {
            let was = parse_listed_parties(&was.listed).unwrap_or_default();
            let come = now.iter().filter(|party| !was.contains(party));
            let gone = was.iter().filter(|party| !now.contains(party));
            (come.map(|party| (party, true)))
                .chain(gone.map(|party| (party, false)))
                .map(|(party, answered)| Answering::Party {
                    party: party.clone(),
                    answered,
                })
                .collect()
        }
    }
}

fn party(word: &str) -> Party {
    match word.parse::<u64>() {
        Ok(number) => Party::Account(number),
        Err(_) => Party::Program(word.to_owned()),
    }
}

// A policy names a group and the vote too. No program's id holds a '#', so neither reads as one.
fn changer(word: &str) -> Changer {
    let group = word.strip_prefix(GROUP).and_then(|id| id.parse().ok());
    match (group, word) {
        (Some(group), _) => Changer::Group(group),
        (None, VOTE) => Changer::Vote,
        (None, word) => link::party(&party(word)),
    }
}

fn listed_in<T>(text: &str, read: impl Fn(&str) -> T) -> Option<Vec<T>> {
    let words = text.split([',', ' ']).filter(|word| !word.is_empty());
    let parties: Vec<T> = words.map(read).collect();
    (!parties.is_empty()).then_some(parties)
}

fn parse_listed_parties(listed: &str) -> Option<Vec<Party>> {
    listed_in(listed, party)
}

fn changers_as_field_text(parties: &[Changer]) -> String {
    let words: Vec<String> = parties
        .iter()
        .map(|party| match party {
            Changer::Account(number) => number.to_string(),
            Changer::Program(program) => program.clone(),
            Changer::Group(group) => format!("{GROUP}{group}"),
            Changer::Vote => VOTE.to_owned(),
        })
        .collect();
    words.join(", ")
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

pub(crate) async fn write_file(
    host: &Host,
    path: String,
    base: Option<BlobId>,
    file: StandingFile,
    message: String,
) -> Result<(), Undone> {
    let op = commit_of(host, path, base, file, message).await?;
    sends::op::<files_contract::Contract>(host, op)
        .await
        .map(|_| ())
}

async fn commit_of(
    host: &Host,
    path: String,
    base: Option<BlobId>,
    file: StandingFile,
    message: String,
) -> Result<files_contract::Op, String> {
    let size = file.bytes.len() as u64;
    let blobs: Vec<NewBlob> = file
        .bytes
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
        base,
        message,
        changes: vec![files_contract::Change::Put {
            path,
            exec: file.exec,
            meta: file.meta,
            content: files_contract::Content::Chunks { size, chunks },
        }],
    })
}

async fn bundle(host: &Host, made: &Made, form: &Form, plan: &Plan) -> Result<Bundle, String> {
    let said = |refusal: Error| design::sentence(&refusal);
    let (mut steps, mut over) = (Vec::new(), None);
    if made.account.is_none() {
        let create = identity_contract::Op::CreateAgent {
            name: made.name.clone(),
        };
        steps.push(link::step::<Identity>(&create));
    }
    if let Some((commit, stood)) = configuration(host, made, form).await? {
        steps.push(link::step::<files_contract::Contract>(&commit));
        over = stood;
    }
    if let Some(keep) = &plan.keep {
        let path = form.path.clone();
        let listed = keep.access_step(host, files_contract::PROGRAM, &path).await;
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
            label: policy_view::Label::Name(path),
        };
        let owner = ownership_contract::Party::Account(made.me);
        let first = steps.len() as u32;
        let linked = keep.clone().steps(host, item, owner, first).await;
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
    for answering in &plan.answers {
        steps.push(for_agent(made.account, |account| answering.op(account))?);
    }
    Ok(Bundle { steps, over })
}

/// The commit of the configuration file, and what it goes over. A file the form was not opened from
/// is never written over: one that stands at the path is refused, whoever put it there.
async fn configuration(
    host: &Host,
    made: &Made,
    form: &Form,
) -> Result<Option<(files_contract::Op, Option<StandingFile>)>, String> {
    let edits = matches!(form.writes, Writes::Edit { .. });
    let is_opened_from = edits & (made.from == form.path);
    if let (Writes::Edit { body: None, .. }, true) = (&form.writes, is_opened_from) {
        return Ok(None);
    }
    let stands = read::standing(host, &form.path).await?;
    let file = match &form.writes {
        Writes::Whole { config, provider } => {
            let pin = Pin {
                provider: Some(provider.clone()),
                ..Pin::default()
            };
            StandingFile {
                bytes: config.write(&pin).into_bytes(),
                exec: false,
                meta: BTreeMap::new(),
            }
        }
        Writes::Edit { began, body } => {
            let opened = match is_opened_from {
                true => stands.file.clone(),
                false => read::standing(host, &made.from).await?.file,
            };
            let Some(file) = opened else {
                return Err(format!("No file is at {}.", made.from));
            };
            match body {
                Some(system) => StandingFile {
                    bytes: with_both(&file.bytes, began, system)?,
                    ..file
                },
                None => file,
            }
        }
    };
    match stands.file.as_ref().filter(|_| !is_opened_from) {
        Some(there) if there.bytes == file.bytes => return Ok(None),
        Some(_) => {
            let path = &form.path;
            return Err(format!(
                "Another file is at {path} already. Pick another path."
            ));
        }
        None => {}
    }
    let message = match made.account {
        Some(account) => format!("Configure agent {} (account {account})", made.name),
        None => format!("Configure agent {}", made.name),
    };
    let commit = commit_of(host, form.path.clone(), stands.snapshot, file, message).await?;
    Ok(Some((commit, stands.file)))
}

/// The configuration file with the prompt a person wrote, and in it what someone else changed of it
/// since theirs began.
fn with_both(file: &[u8], began: &str, system: &str) -> Result<Vec<u8>, String> {
    let malformed =
        |why| format!("The file keeps no front matter to write the prompt under: {why}.");
    let text = std::str::from_utf8(file).map_err(|_| malformed(config::Malformed::NotText))?;
    let [.., stands] = config::front_matter_parts(text).map_err(malformed)?;
    let both = both(began, stands.trim(), system);
    let written = config::with_body(file, &both).map_err(malformed)?;
    Ok(written.into_bytes())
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

/// The agent the form is about, once all it asks for ran. Where the file it writes over changed while
/// it was on its way, it is put together again over what stands and goes again.
async fn send(host: &Host, made: Made, form: Form, plan: Plan) -> Result<Option<u64>, Undone> {
    let doubted = match made.account {
        None => " Look for the account before you create another.",
        Some(_) => "",
    };
    let goes_on = host.past(view::host::is_stale);
    let mut bundled = bundle(host, &made, &form, &plan).await?;
    let outputs = loop {
        if bundled.steps.is_empty() {
            return Ok(made.account);
        }
        let ended = sends::steps(&goes_on, bundled.steps).await;
        if !ended.is_stale() {
            break sends::output(ended, doubted)?;
        }
        match bundle(host, &made, &form, &plan).await {
            Ok(again) if again.over != bundled.over => bundled = again,
            again => {
                host.failed();
                again?;
                break sends::output(ended, doubted)?;
            }
        }
    };
    match made.account {
        Some(agent) => Ok(Some(agent)),
        None => Ok(Some(account_made(&outputs)?)),
    }
}

fn account_made(outputs: &[u8]) -> Result<u64, String> {
    let unread = |error: String| format!("No account number came back: {error}");
    let outputs: Vec<Vec<u8>> = decode(outputs).map_err(unread)?;
    let account = outputs.first().ok_or("No account number came back.")?;
    decode(account).map_err(unread)
}

impl Agents {
    pub(crate) fn start_create(&mut self, cx: &mut Context<Self>) {
        self.draft = Draft::begun();
        self.show_unsent_prompt();
        self.enter(Screen::Create, cx);
    }

    pub(crate) fn opens_the_form(&self) -> Option<&'static str> {
        if self.active_screen().agent().is_some() {
            let setup = self.agent_shown()?;
            return self.offers_an_edit(&setup).then_some("agent-edit");
        }
        let is_empty = self.roll().roster.ready()?.is_empty();
        self.me.map(|_| match is_empty {
            true => "agents-empty-create",
            false => "agents-create",
        })
    }

    pub(crate) fn offers_an_edit(&self, setup: &AgentSetup) -> bool {
        self.me == Some(setup.manager) && asks_a_model(setup)
    }

    pub(crate) fn offers_its_front_matter(&self, setup: &AgentSetup) -> bool {
        let is_read = setup.configured.config().is_some();
        self.me.is_some() && asks_a_model(setup) && is_read
    }

    pub(crate) fn resume(&mut self, agent: u64, name: &str, cx: &mut Context<Self>) {
        self.draft = Draft {
            name: TextField::new(name),
            created: Some(agent),
            ..Draft::begun()
        };
        self.show_unsent_prompt();
        self.go(Screen::Create, cx);
    }

    fn editing(&self, name: &str) -> Option<Draft> {
        let detail = self.detail();
        let detail = detail.data.ready()?;
        let setup = detail.setup.as_ref()?;
        Some(Draft::editing(detail, setup, name, self.called()))
    }

    pub(crate) fn edit(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.editing(name) else {
            return;
        };
        self.draft = draft;
        self.show_unsent_prompt();
        self.enter(Screen::Create, cx);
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
            from: (self.draft.script_path.clone()).unwrap_or_else(|| form.path.clone()),
            me,
        };
        let doing = self.draft.doing();
        let from = self.screen;
        let sent = Rc::new(Sent {
            doing,
            from,
            asks: None,
        });
        self.draft.sending = Some(sent.clone());
        let prompt = self.draft.prompt_sent();
        let host = cx.host();
        let work = async move { send(&host, made, form, plan).await };
        cx.hear(work, move |view, agent, cx| {
            view.sent(&sent, &prompt, agent, cx);
        })
        .detach();
        cx.notify();
    }

    fn sent(
        &mut self,
        sent: &Rc<Sent>,
        prompt: &(String, String),
        agent: Result<Option<u64>, Undone>,
        cx: &mut Context<Self>,
    ) {
        let is_open = sends::ends(&mut self.draft.sending, sent);
        let is_in_sight = is_open && self.screen == sent.from;
        match agent {
            Ok(agent) => {
                self.is_done(sent);
                match is_open {
                    true => {
                        self.end_prompt();
                        self.draft = Draft::default();
                    }
                    false => self.end_prompt_sent(prompt),
                }
                if let Some(agent) = agent.filter(|_| is_in_sight) {
                    self.visits.replaces();
                    self.go(Screen::Agent(agent), cx);
                }
            }
            Err(undone) => {
                let why = undone.why();
                let is_elsewhere = !is_in_sight;
                if let Some(why) = why.as_ref().filter(|_| is_elsewhere) {
                    self.notice = Some(sent.notice(why));
                }
                if is_open {
                    self.draft.problem = why.map(Problem::from);
                }
            }
        }
        cx.notify();
    }
}

//! Who reads, and what they change on the Programs page: by their account a program that fills no
//! role, else by the validators' vote (a `Role` motion for the programs role), else nothing. The
//! app's confirm card is the yes for every op, and a form's op is built by a pure function.
use programs_contract::{Change, Contract as Programs, NOTICE, Pending, Scheduled};
use valset_contract::{Contract as Valset, Motion};
use view::prelude::*;
use view::{Task, WeakEntity};

use crate::Explorer;
use crate::state::{Network, Note};

const SLACK: u64 = 30;
const LEAD_MS: u64 = 10 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Path {
    Account,
    Vote,
}

impl Path {
    pub(crate) fn upgrade_word(self) -> &'static str {
        match self {
            Path::Account => "Upgrade",
            Path::Vote => "Propose upgrade",
        }
    }

    pub(crate) fn remove_word(self) -> &'static str {
        match self {
            Path::Account => "Remove",
            Path::Vote => "Propose remove",
        }
    }

    pub(crate) fn cancel_word(self) -> &'static str {
        match self {
            Path::Account => "Cancel",
            Path::Vote => "Propose cancel",
        }
    }
}

#[derive(Default)]
pub(crate) struct Reader {
    pub(crate) account: Option<u64>,
    signer: Option<Vec<u8>>,
    voices: Vec<Vec<u8>>,
    hearing: Option<Standing>,
}

enum Sender {
    Form(WeakEntity<Form>),
    Cancel { height: u64, program: String },
}

pub(crate) struct Changing {
    by: Sender,
    _sent: Task<()>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Upgrade { name: String, view: bool },
    Remove { name: String, view: bool },
    Add,
}

impl Edit {
    pub(crate) fn press_id(&self) -> String {
        match self {
            Edit::Upgrade { name, .. } => format!("explorer-upgrade-{name}"),
            Edit::Remove { name, .. } => format!("explorer-remove-{name}"),
            Edit::Add => "explorer-add".into(),
        }
    }
}

pub(crate) struct Offer {
    pub(crate) edit: Edit,
    pub(crate) path: Path,
    pub(crate) word: &'static str,
}

pub(crate) struct Form {
    pub(crate) edit: Edit,
    pub(crate) path: Path,
    pub(crate) code: TextField,
    pub(crate) height: TextField,
    pub(crate) name: TextField,
    pub(crate) params: TextField,
    pub(crate) view: bool,
    pub(crate) problem: Option<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) sentence: String,
    pub(crate) at: Option<FormField>,
}

impl Problem {
    fn at(field: FormField, sentence: impl Into<String>) -> Problem {
        Problem {
            sentence: sentence.into(),
            at: Some(field),
        }
    }

    fn whole(sentence: impl Into<String>) -> Problem {
        Problem {
            sentence: sentence.into(),
            at: None,
        }
    }

    pub(crate) fn of(problem: Option<&Problem>, field: FormField) -> Option<&str> {
        problem
            .filter(|problem| problem.at == Some(field))
            .map(|problem| problem.sentence.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Field(FormField),
    Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormField {
    Name,
    Code,
    Params,
    Height,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Takes {
    Number,
    Id,
    Hex,
}

impl FormField {
    pub(crate) fn id(self) -> &'static str {
        match self {
            FormField::Name => "explorer-form-name",
            FormField::Code => "explorer-form-code",
            FormField::Params => "explorer-form-params",
            FormField::Height => "explorer-form-height",
        }
    }

    pub(crate) fn is_required(self) -> bool {
        self != FormField::Params
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            FormField::Name => "Name",
            FormField::Code => "Code id",
            FormField::Params => "Params",
            FormField::Height => "At block",
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            FormField::Name => "program id",
            FormField::Code => "sha256:… of the published code",
            FormField::Params => "params hex, or empty",
            FormField::Height => "block height",
        }
    }

    pub(crate) fn takes(self) -> Takes {
        match self {
            FormField::Height => Takes::Number,
            FormField::Name | FormField::Code => Takes::Id,
            FormField::Params => Takes::Hex,
        }
    }
}

impl Form {
    fn open(edit: Edit, path: Path, height: String) -> Self {
        Self {
            edit,
            path,
            code: TextField::default(),
            height: TextField::new(height),
            name: TextField::default(),
            params: TextField::default(),
            view: false,
            problem: None,
        }
    }

    fn says(&mut self, problem: Option<Problem>, cx: &mut Context<Self>) {
        self.problem = problem;
        cx.notify();
    }

    pub(crate) fn asks(&self) -> Vec<Asked> {
        let field = Asked::Field;
        let mut asks = match self.edit {
            Edit::Add => vec![field(FormField::Name), Asked::Kind, field(FormField::Code)],
            Edit::Upgrade { .. } => vec![field(FormField::Code)],
            Edit::Remove { .. } => Vec::new(),
        };
        if self.edit == Edit::Add && !self.view {
            asks.push(field(FormField::Params));
        }
        asks.push(field(FormField::Height));
        asks
    }

    pub(crate) fn text(&self, field: FormField) -> &TextField {
        match field {
            FormField::Name => &self.name,
            FormField::Code => &self.code,
            FormField::Params => &self.params,
            FormField::Height => &self.height,
        }
    }

    pub(crate) fn title(&self) -> String {
        match (&self.edit, self.path) {
            (Edit::Upgrade { name, .. }, Path::Account) => format!("Upgrade {name}"),
            (Edit::Upgrade { name, .. }, Path::Vote) => format!("Propose upgrade · {name}"),
            (Edit::Remove { name, .. }, Path::Account) => format!("Remove {name}"),
            (Edit::Remove { name, .. }, Path::Vote) => format!("Propose remove · {name}"),
            (Edit::Add, _) => "Add a program".into(),
        }
    }

    pub(crate) fn verb(&self) -> &'static str {
        match self.path {
            Path::Account => "Schedule",
            Path::Vote => "Propose",
        }
    }

    pub(crate) fn notes(&self, network: &Network, tip: u64) -> Vec<String> {
        let lands = match self.path {
            Path::Account => format!(
                "Block {} or later: the validators get {NOTICE} blocks to look, and can cancel it by vote until it lands.",
                design::grouped(earliest(tip))
            ),
            Path::Vote => "Lands at this block once the validators carry the vote.".into(),
        };
        let kept = match &self.edit {
            Edit::Upgrade { name, view: false } => network
                .programs
                .iter()
                .find(|entry| &entry.program == name)
                .map(|entry| {
                    format!(
                        "Params kept: {}, as {name} runs now.",
                        design::plural(entry.params.len() as u64, "byte", "bytes")
                    )
                }),
            _ => None,
        };
        std::iter::once(lands).chain(kept).collect()
    }
}

impl Reader {
    pub(crate) fn votes(&self) -> bool {
        !self.voices.is_empty()
    }
}

impl Explorer {
    pub(crate) fn path(&self, program: &str) -> Option<Path> {
        if self.account_changes(program) {
            return Some(Path::Account);
        }
        self.reader.votes().then_some(Path::Vote)
    }

    pub(crate) fn edits(&self, network: &Network, name: &str, listed: bool) -> Vec<Offer> {
        let Some(path) = self.path(name) else {
            return Vec::new();
        };
        let bound = network
            .roles
            .as_ref()
            .is_none_or(|roles| programs_contract::role_bound(roles, name));
        let mut out = vec![Offer {
            edit: Edit::Upgrade {
                name: name.to_owned(),
                view: listed,
            },
            path,
            word: path.upgrade_word(),
        }];
        let removes = match path {
            Path::Account if network.is_hook(name) => self.reader.votes().then_some(Path::Vote),
            path => Some(path),
        };
        if let Some(path) = removes.filter(|_| !bound) {
            out.push(Offer {
                edit: Edit::Remove {
                    name: name.to_owned(),
                    view: listed,
                },
                path,
                word: path.remove_word(),
            });
        }
        out
    }

    pub(crate) fn cancels(&self, pending: &Pending) -> Option<Path> {
        match pending.by {
            Some(_) if self.account_changes(pending.change.program()) => Some(Path::Account),
            _ => self.reader.votes().then_some(Path::Vote),
        }
    }

    pub(crate) fn account_changes(&self, program: &str) -> bool {
        let (Some(network), Some(_)) = (self.network.ready(), self.reader.account) else {
            return false;
        };
        network.roles.is_some() && !network.fills_a_role(program)
    }

    pub(crate) fn adds(&self) -> bool {
        self.network.ready().is_some() && self.reader.account.is_some()
    }

    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.form = None;
            cx.notify();
        }
        if self.session_chain != session.chain_id {
            self.session_chain = session.chain_id;
            cx.notify();
        }
        let signer = design::unhex(&session.signer).filter(|key| !key.is_empty());
        if signer != self.reader.signer || session.account != self.reader.account {
            self.reader = Reader {
                account: session.account,
                signer,
                ..Reader::default()
            };
            self.read_voices(cx);
            cx.notify();
        }
    }

    fn read_voices(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.reader.signer.clone() else {
            return;
        };
        let hearing = cx.watch(
            valset_contract::ask::Voices { key },
            |view, answer, cx| match answer {
                Ok(voices) => {
                    view.reader.voices = voices;
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("whom this key votes for", &refusal),
            },
        );
        self.reader.hearing = Some(hearing);
    }

    pub(crate) fn open_form(&mut self, edit: Edit, path: Path, cx: &mut Context<Self>) {
        let height = match self.status.ready() {
            Some(status) => default_height(path, self.tip(), status.block_time_ms).to_string(),
            None => String::new(),
        };
        self.form = Some(cx.new(|_| Form::open(edit, path, height)));
        cx.notify();
    }

    pub(crate) fn keys_to_the_form(&self, window: &mut Window) {
        let Some(form) = &self.form else {
            return;
        };
        let field = form.get().asks().into_iter().find_map(|asked| match asked {
            Asked::Field(field) => Some(field),
            Asked::Kind => None,
        });
        if let Some(field) = field {
            window.focus(field.id());
        }
    }

    pub(crate) fn close_form(&mut self, cx: &mut Context<Self>) {
        self.form = None;
        cx.notify();
    }

    pub(crate) fn add_view(&mut self, view: bool, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            form.update(cx, |form, cx| {
                form.view = view;
                cx.notify();
            });
        }
    }

    pub(crate) fn waits(&self, pending: &programs_contract::Pending) -> bool {
        let network = self.network.ready();
        network.is_some_and(|network| pending.height <= network.height)
    }

    pub(crate) fn counts_blocks(&self) -> bool {
        let is_counted =
            |pending: &programs_contract::Pending| pending.by.is_some() && !self.waits(pending);
        let network = self.network.ready();
        self.form.is_some() || network.is_some_and(|network| network.changes.iter().any(is_counted))
    }

    pub(crate) fn is_changing(&self) -> bool {
        self.changing.is_some()
    }

    pub(crate) fn is_cancelling(&self, pending: &Pending) -> bool {
        match self.changing.as_ref().map(|changing| &changing.by) {
            Some(Sender::Cancel { height, program }) => {
                (*height, program.as_str()) == (pending.height, pending.change.program())
            }
            _ => false,
        }
    }

    pub(crate) fn is_submitting(&self) -> bool {
        match self.changing.as_ref().map(|changing| &changing.by) {
            Some(Sender::Form(form)) => self.form.is_some() && form.upgrade() == self.form,
            _ => false,
        }
    }

    pub(crate) fn submit_form(&mut self, cx: &mut Context<Self>) {
        let (Some(form), Some(network)) = (self.form.clone(), self.network.ready()) else {
            return;
        };
        if self.is_changing() {
            return;
        }
        let tip = self.tip();
        let path = form.get().path;
        let op = built(&form.get(), network, tip);
        let problem = op.as_ref().err().cloned();
        form.update(cx, |form, cx| form.says(problem, cx));
        if let Ok(op) = op {
            self.send(path, op, Sender::Form(form.downgrade()), cx);
        }
    }

    pub(crate) fn cancel(&mut self, path: Path, pending: &Pending, cx: &mut Context<Self>) {
        if self.is_changing() {
            return;
        }
        self.form = None;
        let height = pending.height;
        let program = pending.change.program().to_owned();
        let op = programs_contract::Op::Cancel {
            height,
            program: program.clone(),
        };
        self.send(path, op, Sender::Cancel { height, program }, cx);
    }

    fn send(&mut self, path: Path, op: programs_contract::Op, by: Sender, cx: &mut Context<Self>) {
        self.here.note = None;
        let title = programs_contract::describe(&op).title;
        let host = cx.host();
        let send = async move {
            let outcome = match path {
                Path::Account => {
                    let answer = host.ask::<Submit<Programs>>(op).await;
                    match design::failure(&answer) {
                        Some(problem) => Err(problem),
                        None => Ok(format!("Sent to the programs role: {title}.")),
                    }
                }
                Path::Vote => {
                    let vote = valset_contract::Op::Vote(Motion::Role {
                        role: abi::role::PROGRAMS.into(),
                        op: abi::encode(&op),
                    });
                    let answer = host.ask::<Submit<Valset>>(vote.clone()).await;
                    vote_view::submitted(&host, vote, answer)
                        .await
                        .map(|vote| format!("{}: {title}.", vote.message()))
                        .map_err(|undone| undone.why)
                }
            };
            Ok::<_, Error>(outcome)
        };
        let sent = cx.land(send, move |view, answer, cx| {
            let outcome = answer.unwrap_or_else(|error| Err(design::sentence(&error)));
            view.changed(outcome, cx);
        });
        self.changing = Some(Changing { by, _sent: sent });
        cx.notify();
    }

    fn changed(&mut self, outcome: Result<String, String>, cx: &mut Context<Self>) {
        let is_the_forms = self.is_submitting();
        self.changing = None;
        cx.notify();
        let open = self.form.clone().filter(|_| is_the_forms);
        match (outcome, open) {
            (Ok(message), open) => {
                cx.haptic(Haptic::Done);
                if open.is_some() {
                    self.form = None;
                }
                self.here.note = Some(Note::Sent(message));
            }
            (Err(problem), Some(form)) => {
                form.update(cx, |form, cx| form.says(Some(Problem::whole(problem)), cx));
            }
            (Err(problem), None) => self.here.note = Some(Note::Refused(problem)),
        }
    }
}

impl Network {
    pub(crate) fn is_empty(&self) -> bool {
        self.programs.is_empty() && self.views.is_empty() && self.changes.is_empty()
    }

    pub(crate) fn is_hook(&self, name: &str) -> bool {
        self.hooks.iter().any(|hook| hook == name)
    }

    pub(crate) fn role_of(&self, name: &str) -> Option<&str> {
        self.roles
            .as_ref()?
            .iter()
            .find(|(_, program)| program.as_str() == name)
            .map(|(role, _)| role)
    }

    pub(crate) fn fills_a_role(&self, name: &str) -> bool {
        self.roles
            .as_ref()
            .is_some_and(|roles| programs_contract::role_bound(roles, name))
    }
}

pub(crate) fn default_height(path: Path, tip: u64, block_time_ms: u64) -> u64 {
    match path {
        Path::Account => tip + NOTICE + SLACK,
        Path::Vote => tip + LEAD_MS.div_ceil(block_time_ms.max(1)),
    }
}

pub(crate) fn earliest(tip: u64) -> u64 {
    tip + 1 + NOTICE
}

pub(crate) fn built(
    form: &Form,
    network: &Network,
    tip: u64,
) -> Result<programs_contract::Op, Problem> {
    let over = |height: u64, change: Change, expected: Option<abi::BlobId>| {
        programs_contract::Op::ScheduleOver {
            scheduled: Scheduled { height, change },
            expected,
        }
    };
    let running = |name: &str| {
        network
            .programs
            .iter()
            .find(|entry| entry.program == name)
            .ok_or_else(|| Problem::whole(format!("{name} no longer runs here.")))
    };
    let listed = |name: &str| {
        network
            .views
            .iter()
            .find(|view| view.name == name)
            .map(|view| view.view)
            .ok_or_else(|| Problem::whole(format!("{name} is no longer listed here.")))
    };
    Ok(match &form.edit {
        Edit::Upgrade { name, view: false } => {
            let current = running(name.as_str())?;
            let entry = programs_contract::Entry {
                code: release_code_id(form)?,
                ..current.clone()
            };
            let height = height_after_tip(form, tip)?;
            over(height, Change::Set(entry), Some(current.code))
        }
        Edit::Upgrade { name, view: true } => {
            let shown = listed(name.as_str())?;
            let view = programs_contract::View {
                name: name.clone(),
                view: release_code_id(form)?,
            };
            over(
                height_after_tip(form, tip)?,
                Change::SetView(view),
                Some(shown),
            )
        }
        Edit::Remove { name, view: true } => {
            let shown = listed(name.as_str())?;
            let change = Change::RemoveView(name.clone());
            over(height_after_tip(form, tip)?, change, Some(shown))
        }
        Edit::Remove { name, view: false } => {
            let shown = running(name.as_str())?.code;
            let change = Change::Remove(name.clone());
            over(height_after_tip(form, tip)?, change, Some(shown))
        }
        Edit::Add => {
            let name = form.name.text().trim().to_owned();
            if name.is_empty() {
                return Err(Problem::at(FormField::Name, "Name the program."));
            }
            let code = release_code_id(form)?;
            let change = if form.view {
                Change::SetView(programs_contract::View { name, view: code })
            } else {
                let params = form.params.text();
                let params = params.trim().trim_start_matches("0x");
                let params = design::unhex(params).ok_or_else(|| {
                    Problem::at(FormField::Params, "Params are hex digits, or nothing.")
                })?;
                Change::Set(programs_contract::Entry {
                    program: name,
                    code,
                    params,
                })
            };
            over(height_after_tip(form, tip)?, change, None)
        }
    })
}

fn release_code_id(form: &Form) -> Result<abi::BlobId, Problem> {
    let text = form.code.text();
    let text = text.trim();
    let digits = text.strip_prefix("sha256:").unwrap_or(text);
    let digest: Option<[u8; 32]> = design::unhex(digits).and_then(|bytes| bytes.try_into().ok());
    digest
        .map(abi::BlobId::Sha256)
        .ok_or_else(|| Problem::at(FormField::Code, "A code id is sha256: and 64 hex digits."))
}

fn height_after_tip(form: &Form, tip: u64) -> Result<u64, Problem> {
    let height: u64 = form
        .height
        .text()
        .trim()
        .replace(',', "")
        .parse()
        .map_err(|_| Problem::at(FormField::Height, "The height is a block number."))?;
    if height <= tip {
        return Err(Problem::at(
            FormField::Height,
            format!(
                "Block {} has passed: pick a later one.",
                design::grouped(height)
            ),
        ));
    }
    Ok(height)
}

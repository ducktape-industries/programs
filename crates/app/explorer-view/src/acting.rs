//! Who reads, and what they change on the Programs page: by their account a program that is theirs
//! to change and a change to a name they hold (`schedule_view::held`), else by the validators' vote
//! (a `Role` motion for the programs role), else nothing. The app's confirm card is the yes for every
//! op, and a form's op is built by a pure function.
use programs_role::{Change, Holder, NOTICE, Pending, Scheduled};
use schedule_view::Held;
use validators_role::Motion;
use view::prelude::*;
use view::{Task, WeakEntity};

use crate::Explorer;
use crate::state::{Changers, Network, Note};
use crate::tx::described;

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
            Path::Account => say!(upgrade),
            Path::Vote => say!(propose_upgrade),
        }
    }

    pub(crate) fn remove_word(self) -> &'static str {
        match self {
            Path::Account => say!(remove),
            Path::Vote => say!(propose_removal),
        }
    }

    pub(crate) fn cancel_word(self) -> &'static str {
        match self {
            Path::Account => say!(cancel),
            Path::Vote => say!(propose_cancellation),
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
            FormField::Name => say!(name),
            FormField::Code => say!(code_id),
            FormField::Params => say!(params),
            FormField::Height => say!(at_block),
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
            Edit::Add => vec![
                field(FormField::Name),
                Asked::Kind,
                field(FormField::Code),
                field(FormField::Params),
            ],
            Edit::Upgrade { .. } => vec![field(FormField::Code)],
            Edit::Remove { .. } => Vec::new(),
        };
        asks.push(field(FormField::Height));
        asks
    }

    pub(crate) fn takes_nothing(&self, field: FormField) -> bool {
        self.view & (field == FormField::Params)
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
            (Edit::Upgrade { name, .. }, Path::Account) => say!(upgrade_name, name),
            (Edit::Upgrade { name, .. }, Path::Vote) => say!(propose_upgrade_name, name),
            (Edit::Remove { name, .. }, Path::Account) => say!(remove_name, name),
            (Edit::Remove { name, .. }, Path::Vote) => say!(propose_removal_name, name),
            (Edit::Add, _) => say!(add_program).into(),
        }
    }

    pub(crate) fn verb(&self) -> &'static str {
        match self.path {
            Path::Account => say!(schedule),
            Path::Vote => say!(propose),
        }
    }

    pub(crate) fn caption(&self, field: FormField, tip: u64) -> String {
        match field {
            FormField::Name => say!(name_network_runs_it_by).into(),
            FormField::Code => say!(sha256_and_64_hex_digits).into(),
            FormField::Params if self.view => say!(view_has_none).into(),
            FormField::Params => say!(hex_digits_or_nothing).into(),
            FormField::Height => {
                let soonest = match self.path {
                    Path::Account => earliest(tip),
                    Path::Vote => tip + 1,
                };
                say!(block_soonest_or_later, soonest)
            }
        }
    }

    pub(crate) fn notes(&self, network: &Network) -> Vec<String> {
        let lands = match self.path {
            Path::Account => say!(validators_get_blocks_to_look, blocks = NOTICE),
            Path::Vote => say!(it_lands_at_this_block).into(),
        };
        let kept = match &self.edit {
            Edit::Upgrade { name, view: false } => network
                .programs
                .iter()
                .find(|entry| &entry.program == name)
                .filter(|entry| !entry.params.is_empty())
                .map(|entry| say!(params_kept_bytes_as_name, params = entry.params.len(), name)),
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
        match self.is_the_accounts(program, |held| held.changer.as_ref())? {
            true => Some(Path::Account),
            false => self.reader.votes().then_some(Path::Vote),
        }
    }

    pub(crate) fn edits(&self, network: &Network, name: &str, listed: bool) -> Vec<Offer> {
        let Some(path) = self.path(name) else {
            return Vec::new();
        };
        let bound = network
            .roles
            .as_ref()
            .is_none_or(|roles| programs_role::role_bound(roles, name));
        let mut out = vec![Offer {
            edit: Edit::Upgrade {
                name: name.to_owned(),
                view: listed,
            },
            path,
            word: path.upgrade_word(),
        }];
        let removes = match path {
            Path::Account if self.is_hook(name) => self.reader.votes().then_some(Path::Vote),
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
        let is_the_accounts = match pending.by {
            Some(_) => {
                self.is_the_accounts(pending.change.program(), |held| held.holder.as_ref())?
            }
            None => false,
        };
        match is_the_accounts {
            true => Some(Path::Account),
            false => self.reader.votes().then_some(Path::Vote),
        }
    }

    /// Whether the reader's account is one `whose` names of `program`, or none while that is still
    /// read.
    fn is_the_accounts(&self, program: &str, whose: fn(&Held) -> Option<&Holder>) -> Option<bool> {
        let Some(account) = self.reader.account else {
            return Some(false);
        };
        match self.changers.ready() {
            Some(changers) => {
                let whose = changers.of.get(program).and_then(whose);
                Some(whose.is_some_and(|holder| changers.lists(holder, account)))
            }
            None => self.changers.failed().map(|_| false),
        }
    }

    /// Whether the network tells `program` of every op, which is read with who changes it.
    pub(crate) fn is_hook(&self, program: &str) -> bool {
        let changers = self.changers.ready();
        changers.is_some_and(|changers| changers.hooks.contains(program))
    }

    /// Who changes `program`, or none where that is not read.
    pub(crate) fn changed_by(&self, program: &str) -> Option<String> {
        let changers = self.changers.ready()?;
        let changer = changers.of.get(program);
        Some(match changer.and_then(|held| held.changer.as_ref()) {
            None | Some(Holder::Vote | Holder::Key(_)) => say!(validators_vote).to_owned(),
            Some(Holder::Account(held)) => self.name_of(*held),
            Some(Holder::Accounts(held)) => {
                let names: Vec<String> = held.iter().map(|held| self.name_of(*held)).collect();
                names.join(", ")
            }
            Some(holder @ Holder::Group(group)) => match changers.teams.get(group) {
                Some(team) => team.name.clone(),
                None => holder.to_string(),
            },
        })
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
            cx.host().ask_refused_anew();
            self.read_voices(cx);
            self.tell_who_reads(cx);
            cx.notify();
        }
    }

    fn read_voices(&mut self, cx: &mut Context<Self>) {
        let Some(signer) = self.reader.signer.clone() else {
            return;
        };
        let reader = schedule_view::Reader {
            account: self.reader.account,
            signer,
        };
        let hearing = cx.watch(
            validators_role::ask::Voters,
            move |view, answer, cx| match answer {
                Ok(voters) => {
                    let voters = voters.iter().filter_map(|voter| voter.read()).collect();
                    let voices = schedule_view::voices_of(&reader, voters);
                    if view.reader.voices != voices {
                        view.reader.voices = voices;
                        cx.notify();
                    }
                }
                Err(refusal) => cx.log_refused("whom the reader votes for", &refusal),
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

    pub(crate) fn waits(&self, pending: &programs_role::Pending) -> bool {
        let network = self.network.ready();
        network.is_some_and(|network| pending.height <= network.height)
    }

    pub(crate) fn counts_blocks(&self) -> bool {
        let is_counted =
            |pending: &programs_role::Pending| pending.by.is_some() && !self.waits(pending);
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
        let op = programs_role::Op::Cancel {
            height,
            program: program.clone(),
        };
        self.send(path, op, Sender::Cancel { height, program }, cx);
    }

    fn send(&mut self, path: Path, op: programs_role::Op, by: Sender, cx: &mut Context<Self>) {
        self.here.note = None;
        let host = cx.host();
        let send = async move {
            let program = host.seat(abi::role::PROGRAMS).await?;
            let payload = abi::encode(&op);
            let title = described(&host, &program, payload.clone(), None)
                .await
                .title;
            let outcome = match path {
                Path::Account => {
                    let answer = host.send(op).await;
                    match design::failure(&answer) {
                        Some(problem) => Err(problem),
                        None => Ok(say!(sent_to_programs_role_title, title)),
                    }
                }
                Path::Vote => {
                    let vote = validators_role::Op::Vote(Motion::Role {
                        role: abi::role::PROGRAMS.into(),
                        op: payload,
                    });
                    schedule_view::cast(&host, vote)
                        .await
                        .map(|vote| format!("{}: {title}.", vote.message()))
                        .map_err(|undone| undone.why)
                }
            };
            Ok::<_, Error>(outcome)
        };
        let sent = cx.land(send, move |view, answer, cx| {
            let outcome = answer.unwrap_or_else(|error| Err(design::sentence(&error)));
            match outcome {
                Ok(done) => {
                    let shown = cx.once_read_anew(move |view, cx| view.changed(Ok(done), cx));
                    let changing = view.changing.take();
                    view.changing = changing.map(|changing| Changing {
                        _sent: shown,
                        ..changing
                    });
                }
                refused => view.changed(refused, cx),
            }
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
                self.did(message, cx);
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

    pub(crate) fn role_of(&self, name: &str) -> Option<&str> {
        self.roles
            .as_ref()?
            .iter()
            .find(|(_, program)| program.as_str() == name)
            .map(|(role, _)| role)
    }
}

impl Changers {
    fn lists(&self, holder: &Holder, account: u64) -> bool {
        match holder {
            Holder::Account(held) => *held == account,
            Holder::Accounts(held) => held.contains(&account),
            Holder::Group(group) => {
                let team = self.teams.get(group);
                team.is_some_and(|team| team.members.contains(&account))
            }
            Holder::Key(_) | Holder::Vote => false,
        }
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
) -> Result<programs_role::Op, Problem> {
    let over = |height: u64, change: Change, expected: Option<abi::BlobId>| {
        programs_role::Op::ScheduleOver {
            scheduled: Scheduled { height, change },
            expected,
        }
    };
    let running = |name: &str| {
        network
            .programs
            .iter()
            .find(|entry| entry.program == name)
            .ok_or_else(|| Problem::whole(say!(name_no_longer_runs_here, name)))
    };
    let listed = |name: &str| {
        network
            .views
            .iter()
            .find(|view| view.name == name)
            .map(|view| view.view)
            .ok_or_else(|| Problem::whole(say!(name_is_no_longer_listed, name)))
    };
    Ok(match &form.edit {
        Edit::Upgrade { name, view: false } => {
            let current = running(name.as_str())?;
            let entry = programs_role::Entry {
                code: release_code_id(form)?,
                ..current.clone()
            };
            let height = height_after_tip(form, tip)?;
            over(height, Change::Set(entry), Some(current.code))
        }
        Edit::Upgrade { name, view: true } => {
            let shown = listed(name.as_str())?;
            let view = programs_role::View {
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
                return Err(Problem::at(FormField::Name, say!(name_program)));
            }
            let code = release_code_id(form)?;
            let change = if form.view {
                Change::SetView(programs_role::View { name, view: code })
            } else {
                let params = form.params.text();
                let params = params.trim().trim_start_matches("0x");
                let params = design::unhex(params).ok_or_else(|| {
                    Problem::at(FormField::Params, say!(params_are_hex_digits_or))
                })?;
                Change::Set(programs_role::Entry {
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
        .ok_or_else(|| Problem::at(FormField::Code, say!(code_id_is_sha256_and)))
}

fn height_after_tip(form: &Form, tip: u64) -> Result<u64, Problem> {
    let height: u64 = form
        .height
        .text()
        .trim()
        .replace(',', "")
        .parse()
        .map_err(|_| Problem::at(FormField::Height, say!(height_is_block_number)))?;
    if height <= tip {
        return Err(Problem::at(
            FormField::Height,
            say!(block_height_has_passed_pick, height),
        ));
    }
    Ok(height)
}

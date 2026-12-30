//! Adding a storage, or changing where a listed one keeps its files: what a person fills in, and
//! the steps of the one press. The place is tried before the vote, so one that fails adds nothing,
//! and leaving the form takes back what it had set, unless a vote may have listed it.
use abi::role::halo::Sealed;
use blobs_contract::storage::{Label, Storage};
use blobs_contract::{Contract as Blobs, Op as BlobsOp, Query as Asked, Reply as Told};
use delivery::{KEY, Seeds};
use futures::StreamExt;
use hosting_view::{Mine, Press};
use schedule_view::Reader;
use storage_words::{Form, Op, Place, Query as Asks, Reply, Setting, State};
use valset_contract::Contract as Valset;
use view::methods::{Call, HostRandom, NamedChanges, NamedQuery, NamedSubmit, Query, Submit};
use view::prelude::*;
use vote_view::{RoleVote, Undone, Waits};

use super::{Page, copies, unexpected, voted};
use crate::{Nodes, voting, words};

const NAME: &str = "nodes-storage-name";

/// A kind of storage the network can add, and the reader's nodes that can run it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Offered {
    pub(crate) program: String,
    pub(crate) form: Form,
    pub(crate) mine: Vec<Own>,
    code: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    pub(crate) node: Mine,
    pub(crate) place: Option<Place>,
}

#[derive(Default)]
pub(crate) struct Draft {
    pub(crate) name: TextField,
    pub(crate) fields: Vec<TextField>,
    pub(crate) copies: Option<u32>,
    /// The listed storage whose place is changed, none for a storage to add.
    pub(crate) changes: Option<String>,
    pub(crate) problem: Option<Wrong>,
    pub(crate) wrong: Option<String>,
    waits: bool,
    pub(crate) sending: Option<Task<()>>,
    /// The place works and the vote is out, which nothing takes back.
    pub(crate) voting: bool,
    kind: Option<String>,
    node: Option<Vec<u8>>,
    /// Every place the form set, one for each node and kind it tried.
    undo: Vec<Undo>,
}

/// What the form set before the network listed it.
#[derive(Clone, Debug)]
struct Undo {
    program: String,
    node: Vec<u8>,
    ran: bool,
}

/// What keeps a draft from being sent, and the field it is about.
pub(crate) struct Wrong {
    pub(crate) field: Option<String>,
    pub(crate) why: String,
}

/// Where the draft leads as it is filled in now.
pub(crate) struct Target<'a> {
    pub(crate) program: &'a str,
    pub(crate) form: &'a Form,
    pub(crate) node: Option<&'a [u8]>,
    pub(crate) place: Option<&'a Place>,
    runs: Option<(&'a Mine, &'a str)>,
}

struct Making {
    program: String,
    node: Vec<u8>,
    runs: Option<(Mine, String)>,
    /// What the program asks its owner for where it runs there already.
    asks: Option<hosting_view::Asks>,
    passes_alone: bool,
    settings: Vec<Typed>,
    lists: Option<Lists>,
    waits: Waits,
}

struct Typed {
    name: String,
    value: String,
    secret: bool,
}

struct Lists {
    name: String,
    lane: String,
    copies: Option<u32>,
}

/// What became of the vote on a place that works.
enum Listing {
    /// Nothing was listed, and nothing will be.
    Refused(Undone),
    /// It is listed, or may be once the votes gather, with what the last vote did.
    Cast(Result<String, String>),
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn asked(host: &Host, program: &str, query: Asks) -> Result<Reply, Error> {
    let call = Call {
        target: program.to_owned(),
        body: abi::encode(&query),
    };
    let bytes = host.ask::<NamedQuery>(call).await?;
    abi::decode(&bytes).map_err(|_| not_a_storage(program))
}

fn not_a_storage(program: &str) -> Error {
    let sentence = say!(program_does_not_answer_as, program);
    Error::new("unexpected_reply", sentence)
}

pub(super) async fn form(host: &Host, program: &str) -> Result<Form, Error> {
    let form = match asked(host, program, Asks::Form).await? {
        Reply::Form(form) => form.read(),
        Reply::Place(_) => None,
    };
    form.ok_or_else(|| not_a_storage(program))
}

pub(super) async fn place(host: &Host, program: &str, node: &[u8]) -> Result<Option<Place>, Error> {
    let node = node.to_vec();
    let place = match asked(host, program, Asks::Place { node }).await? {
        Reply::Place(None) => return Ok(None),
        Reply::Place(Some(place)) => place.read(),
        Reply::Form(_) => None,
    };
    place.map(Some).ok_or_else(|| not_a_storage(program))
}

pub(super) async fn kinds(host: &Host) -> Result<Vec<(String, String)>, Error> {
    let Told::Offers(offers) = host.ask::<Query<Blobs>>(Asked::Offers).await? else {
        return Err(unexpected());
    };
    let offers = offers.into_iter().filter_map(|offer| offer.read());
    Ok(offers.map(|offer| (offer.program, offer.title)).collect())
}

async fn offered(host: Host, reader: Reader) -> Result<Vec<Offered>, Error> {
    let offers = self::kinds(&host).await?;
    let mut kinds = Vec::with_capacity(offers.len());
    for (program, _) in offers {
        let form = form(&host, &program).await;
        let named = programs_contract::ask::Program(program.clone());
        let (_, entry) = host.query(named).await?;
        let (Ok(form), Some(entry)) = (form, entry) else {
            continue;
        };
        let code = schedule_view::code_id(&entry.code);
        let (reader, runs) = (reader.clone(), code.clone());
        let hosted = hosting_view::read(host.clone(), reader, program.clone(), runs).await?;
        let mut mine = Vec::new();
        for node in hosted.map(|hosted| hosted.mine).unwrap_or_default() {
            let place = place(&host, &program, &node.key).await?;
            mine.push(Own { node, place });
        }
        kinds.push(Offered {
            program,
            form,
            mine,
            code,
        });
    }
    Ok(kinds)
}

async fn submitted(host: &Host, program: &str, op: &Op) -> Result<(), Undone> {
    let call = Call {
        target: program.to_owned(),
        body: abi::encode(op),
    };
    let sent = host.ask::<NamedSubmit>(call).await;
    Undone::of(&sent).map_or(Ok(()), Err)
}

async fn slot(host: &Host, program: &str, node: &[u8]) -> Result<Option<u64>, Error> {
    let asked = halo_contract::ask::SlotOf {
        program: program.to_owned(),
        node: node.to_vec(),
    };
    Ok(host.query(asked).await?.map(|slot| slot.id))
}

async fn placed(host: &Host, making: &Making, node: &Mine, code: &str) -> Result<(), Undone> {
    let program = &making.program;
    let placed = slot(host, program, &node.key).await.map_err(said)?;
    if placed.is_some() {
        return lets_go_on(host, making, node).await;
    }
    let unvoted = hosting_view::unvoted(host, program, code).await;
    if let Some(row) = unvoted.map_err(said)? {
        let allowed = hosting_view::allow(host, &row.lacks, &making.waits).await;
        if let Some(counted) = allowed?.pop() {
            return Err(counted.into());
        }
    }
    let run = Press::Run(node.clone());
    hosting_view::send(host.clone(), program.clone(), run).await
}

/// The owner's yes to what the program that stands there already asks them for since.
async fn lets_go_on(host: &Host, making: &Making, node: &Mine) -> Result<(), Undone> {
    if node.refuses.is_empty() {
        return Ok(());
    }
    let for_the_vote = making.asks.iter().flat_map(|asks| &asks.for_the_vote);
    let for_the_vote = for_the_vote.filter(|power| node.refuses.contains(power));
    let asks = hosting_view::Asks {
        powers: node.refuses.clone(),
        for_the_vote: for_the_vote.copied().collect(),
    };
    let (node, program) = (node.key.clone(), making.program.clone());
    hosting_view::lets(host.clone(), node, program, asks, making.passes_alone).await
}

async fn sealed(host: &Host, making: &Making, value: &str) -> Result<Setting, String> {
    let drawn = host.ask::<HostRandom>(Seeds::DRAWN as u32).await;
    let drawn = drawn.map_err(said)?;
    let drawn: &[u8; Seeds::DRAWN] =
        (drawn.as_slice().try_into()).map_err(|_| say!(host_random_answered_too_few))?;
    let node: [u8; KEY] = (making.node.as_slice())
        .try_into()
        .map_err(|_| say!(nodes_key_is_bytes, bytes = KEY))?;
    let plain = abi::encode(&Sealed {
        program: making.program.clone(),
        value: value.as_bytes().to_vec(),
    });
    delivery::seal_to_node(&node, &Seeds::of(drawn), &plain)
        .map(Setting::Sealed)
        .map_err(|refused| refused.to_string())
}

/// What the placement found with the settings last set after the block `before`, as it says so.
async fn found(host: &Host, making: &Making, before: Option<u64>) -> Result<Label, String> {
    let mut moved = host.subscribe::<NamedChanges>(making.program.clone());
    loop {
        let now = place(host, &making.program, &making.node).await;
        let now = now.map_err(said)?;
        let now = now.filter(|now| before.is_none_or(|before| now.set_at > before));
        match now.map(|now| (now.state.read(), now.label)) {
            Some((Some(State::Works), Some(label))) => return Ok(label),
            Some((Some(State::Fails(why)), _)) => return Err(why),
            Some((None, _)) => return Err(say!(node_found_something_this_page).to_owned()),
            _ => {}
        }
        match moved.next().await {
            Some(heard) => heard.map(drop).map_err(said)?,
            None => return Err(say!(node_stopped_answering_before_it).to_owned()),
        }
    }
}

async fn made(host: &Host, making: &Making) -> Result<Label, Undone> {
    if let Some((node, code)) = &making.runs {
        placed(host, making, node, code).await?;
    }
    let before = place(host, &making.program, &making.node).await;
    let before = before.map_err(said)?.map(|before| before.set_at);
    let mut settings = Vec::with_capacity(making.settings.len());
    for typed in &making.settings {
        let value = match typed.secret {
            true => sealed(host, making, &typed.value).await?,
            false => Setting::Plain(typed.value.clone()),
        };
        settings.push((typed.name.clone(), value));
    }
    let node = making.node.clone();
    submitted(host, &making.program, &Op::Set { node, settings }).await?;
    Ok(found(host, making, before).await?)
}

async fn listed(host: &Host, storage: Storage, rule: Option<u32>, waits: &Waits) -> Listing {
    let vote = waits.vote(voted(BlobsOp::List { storage }));
    let answer = host.ask::<Submit<Valset>>(vote.clone()).await;
    let vote = match vote_view::taken(host, vote, answer).await {
        Ok(vote) => vote,
        Err(undone) => return Listing::Refused(undone),
    };
    let told = vote.message();
    match (vote, rule) {
        (RoleVote::VoteRefused(_) | RoleVote::ChangeRefused(_), _) => Listing::Refused(told.into()),
        (RoleVote::Unknown, _) => Listing::Cast(Err(told)),
        (RoleVote::Counted { .. } | RoleVote::Applied, None) => Listing::Cast(Ok(told)),
        (RoleVote::Counted { .. } | RoleVote::Applied, Some(rule)) => {
            let ruled = voting::cast(host, waits.vote(copies(rule).motion)).await;
            Listing::Cast(ruled.map_err(|undone| words::only_listed(&undone.why)))
        }
    }
}

/// Takes back a place, and stops its program once the node keeps nothing there: the chain refuses to
/// drop one the network lists, and that one runs on.
async fn undone(host: Host, undo: Undo) -> Result<Option<String>, Error> {
    let Undo { program, node, ran } = undo;
    let dropped = submitted(&host, &program, &Op::Drop { node: node.clone() }).await;
    if place(&host, &program, &node).await?.is_some() {
        return Ok(dropped.err().map(|undone| undone.why));
    }
    let slot = match ran {
        true => slot(&host, &program, &node).await?,
        false => None,
    };
    match slot {
        Some(id) => {
            let stopped = hosting_view::send(host, program, Press::Stop(id)).await;
            Ok(stopped.err().map(|undone| undone.why))
        }
        None => Ok(None),
    }
}

impl Draft {
    pub(crate) fn busy(&self) -> bool {
        self.sending.is_some()
    }

    fn fails(&mut self, undone: Undone) {
        self.sending = None;
        self.voting = false;
        self.problem = (!undone.is_declined).then_some(Wrong {
            field: None,
            why: undone.why,
        });
    }

    /// What is wrong with one field, or with the whole draft where `field` is none.
    pub(crate) fn wrong_with(&self, field: Option<&str>) -> Option<String> {
        let wrong = self.problem.as_ref();
        let wrong = wrong.filter(|wrong| wrong.field.as_deref() == field)?;
        Some(wrong.why.clone())
    }

    pub(crate) fn wrong_with_its_name(&self) -> Option<String> {
        self.wrong_with(Some(NAME))
    }
}

impl Wrong {
    fn of(field: impl Into<String>, why: String) -> Self {
        Self {
            field: Some(field.into()),
            why,
        }
    }
}

impl From<&str> for Wrong {
    fn from(why: &str) -> Self {
        Self {
            field: None,
            why: why.to_owned(),
        }
    }
}

pub(crate) fn field_id(name: &str) -> String {
    format!("nodes-storage-field-{name}")
}

impl Undo {
    fn is_of(&self, program: &str, node: &[u8]) -> bool {
        (self.program.as_str(), self.node.as_slice()) == (program, node)
    }
}

impl Target<'_> {
    /// The value a field had before, or none; a secret one that is set answers an empty one.
    pub(crate) fn before(&self, field: &str) -> Option<&str> {
        let place = self.place?;
        let set = place.settings.iter().find(|(name, _)| name == field)?;
        Some(set.1.as_deref().unwrap_or_default())
    }

    fn typed(&self, fields: &[TextField]) -> Result<Vec<Typed>, Wrong> {
        let mut typed = Vec::new();
        for (field, input) in self.form.asks().iter().zip(fields) {
            let value = input.text().trim().to_owned();
            let kept = field.secret && self.before(&field.name).is_some();
            match (value.is_empty(), kept) {
                (true, true) => {}
                (true, false) => {
                    let why = words::not_filled(&field.title);
                    return Err(Wrong::of(field_id(&field.name), why));
                }
                (false, _) => typed.push(Typed {
                    name: field.name.clone(),
                    value,
                    secret: field.secret,
                }),
            }
        }
        Ok(typed)
    }
}

impl Nodes {
    pub(crate) fn add_storage(&mut self, cx: &mut Context<Self>) {
        self.storages.draft = Draft {
            waits: self.kinds().is_empty(),
            ..Draft::default()
        };
        self.read_offered(cx);
        self.storage_page_shown(Page::Form, cx);
    }

    pub(crate) fn change_storage(&mut self, name: String, cx: &mut Context<Self>) {
        self.storages.draft = Draft {
            changes: Some(name),
            ..Draft::default()
        };
        self.fill_draft();
        self.storage_page_shown(Page::Form, cx);
    }

    pub(crate) fn try_storage(&mut self, name: String, cx: &mut Context<Self>) {
        self.change_storage(name, cx);
        self.send_draft(cx);
    }

    pub(crate) fn read_offered(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        cx.reread_then(
            self,
            |view| &mut view.storages.offered,
            move |_, reading| offered(reading.host(), reader),
            Self::read_offered,
            |view, _| {
                if view.storages.draft.fields.is_empty() {
                    view.fill_draft();
                    view.says_the_form_is_ready();
                }
            },
        );
    }

    fn says_the_form_is_ready(&mut self) {
        let waited = std::mem::take(&mut self.storages.draft.waits);
        if waited & !self.kinds().is_empty() {
            self.storages.results.say(say!(form_is_ready_to_fill));
        }
    }

    pub(crate) fn kinds(&self) -> &[Offered] {
        self.storages.offered.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn draft_offered(&self) -> Option<&Offered> {
        let kinds = self.kinds();
        let picked = self.storages.draft.kind.as_ref();
        let kind = kinds.iter().find(|kind| Some(&kind.program) == picked);
        kind.or(kinds.first())
    }

    /// The reader's nodes that keep nothing for this kind yet: a node has one place of each.
    pub(crate) fn free_nodes(&self) -> Vec<&Own> {
        let Some(kind) = self.draft_offered() else {
            return Vec::new();
        };
        let listed = self.kept().map_or(&[][..], |kept| kept.each.as_slice());
        let taken = |own: &&Own| {
            listed.iter().any(|listed| {
                let storage = &listed.storage;
                (&storage.program, &storage.node) == (&kind.program, &own.node.key)
            })
        };
        kind.mine.iter().filter(|own| !taken(own)).collect()
    }

    pub(crate) fn draft_own(&self) -> Option<&Own> {
        let nodes = self.free_nodes();
        let picked = self.storages.draft.node.as_ref();
        let own = nodes.iter().find(|own| Some(&own.node.key) == picked);
        let able = || {
            let mut nodes = nodes.iter();
            nodes.find(|own| hosting_view::barred(&own.node).is_none())
        };
        own.or_else(able).or(nodes.first()).copied()
    }

    pub(crate) fn draft_target(&self) -> Option<Target<'_>> {
        if let Some(name) = &self.storages.draft.changes {
            let listed = self.kept()?.named(name)?;
            return Some(Target {
                program: &listed.storage.program,
                form: listed.form.as_ref()?,
                node: Some(&listed.storage.node),
                place: listed.place.as_ref(),
                runs: None,
            });
        }
        let kind = self.draft_offered()?;
        let own = self.draft_own();
        Some(Target {
            program: &kind.program,
            form: &kind.form,
            node: own.map(|own| own.node.key.as_slice()),
            place: own.and_then(|own| own.place.as_ref()),
            runs: own.map(|own| (&own.node, kind.code.as_str())),
        })
    }

    pub(crate) fn draft_copies(&self) -> u32 {
        let now = self.kept().map_or(0, |kept| kept.copies);
        let first = self.kept().is_none_or(|kept| kept.each.is_empty());
        let chosen = self.storages.draft.copies;
        chosen.unwrap_or(if first { 1 } else { now })
    }

    fn fill_draft(&mut self) {
        let fields = match self.draft_target() {
            Some(target) => (target.form.asks().iter())
                .map(|field| TextField::new(target.before(&field.name).unwrap_or_default()))
                .collect(),
            None => Vec::new(),
        };
        self.storages.draft.fields = fields;
    }

    pub(super) fn draft_kind(&mut self, index: usize, cx: &mut Context<Self>) {
        let kind = self.kinds().get(index).map(|kind| kind.program.clone());
        self.storages.draft.kind = kind;
        self.storages.draft.node = None;
        self.storages.draft.problem = None;
        self.fill_draft();
        cx.notify();
    }

    pub(super) fn draft_node(&mut self, index: usize, cx: &mut Context<Self>) {
        let node = self.free_nodes().get(index).map(|own| own.node.key.clone());
        self.storages.draft.node = node;
        self.storages.draft.problem = None;
        self.fill_draft();
        cx.notify();
    }

    fn making(&self) -> Result<Making, Wrong> {
        let draft = &self.storages.draft;
        let target = self.draft_target().ok_or(say!(no_app_here_runs_storage))?;
        let node = target.node.ok_or(say!(none_of_your_nodes_can))?;
        let settings = target.typed(&draft.fields)?;
        let computer = self.owned().and_then(|read| read.computers.of(node));
        let may = computer.and_then(|computer| computer.may(target.program));
        let lists = match draft.changes {
            Some(_) => None,
            None => Some(self.listing(&target)?),
        };
        Ok(Making {
            program: target.program.to_owned(),
            node: node.to_vec(),
            runs: target
                .runs
                .map(|(node, code)| (node.clone(), code.to_owned())),
            asks: may.map(|may| may.asks.clone()),
            passes_alone: self.voting.passes_alone(),
            settings,
            lists,
            waits: self.voting.shown(),
        })
    }

    fn listing(&self, target: &Target<'_>) -> Result<Lists, Wrong> {
        let name = self.storages.draft.name.text().trim().to_owned();
        if name.is_empty() {
            return Err(Wrong::of(NAME, say!(give_it_name).to_owned()));
        }
        let now = self.kept();
        if now.is_some_and(|kept| kept.named(&name).is_some()) {
            return Err(Wrong::of(NAME, words::name_taken(&name)));
        }
        let chosen = self.draft_copies();
        let changes = now.is_none_or(|kept| kept.copies != chosen);
        Ok(Lists {
            name,
            lane: target.form.lane.clone(),
            copies: changes.then_some(chosen),
        })
    }

    pub(crate) fn send_draft(&mut self, cx: &mut Context<Self>) {
        if self.storages.draft.busy() {
            return;
        }
        let making = match self.making() {
            Ok(making) => making,
            Err(wrong) => {
                self.storages.draft.wrong = wrong.field.clone();
                self.storages.draft.problem = Some(wrong);
                return cx.notify();
            }
        };
        let fresh = self
            .draft_target()
            .is_some_and(|target| target.place.is_none());
        let draft = &mut self.storages.draft;
        draft.problem = None;
        let mut undos = draft.undo.iter();
        let first = undos.all(|undo| !undo.is_of(&making.program, &making.node));
        if let (true, true, Some((node, _))) = (fresh, first, &making.runs) {
            draft.undo.push(Undo {
                program: making.program.clone(),
                node: making.node.clone(),
                ran: node.slot.is_none(),
            });
        }
        let host = cx.host();
        let trying = async move {
            let found = made(&host, &making).await;
            Ok(found.map(|label| (making, label)))
        };
        let trying = cx.land(trying, |view, answer, cx| {
            match answer.unwrap_or_else(|error| Err(said(error).into())) {
                Err(undone) => view.storages.draft.fails(undone),
                Ok((making, label)) => view.list_draft(making, label, cx),
            }
            cx.notify();
        });
        self.storages.draft.sending = Some(trying);
        cx.notify();
    }

    /// What follows a place that works: the vote that lists it, or nothing where it is listed.
    fn list_draft(&mut self, making: Making, label: Label, cx: &mut Context<Self>) {
        let Making {
            program,
            node,
            lists,
            waits,
            ..
        } = making;
        let Some(lists) = lists else {
            if let Some(name) = &self.storages.draft.changes {
                self.storages.results.say(words::saved(name));
            }
            return self.leave_draft(cx);
        };
        let storage = Storage {
            name: lists.name,
            label,
            program: program.clone(),
            node: node.clone(),
            lane: lists.lane,
        };
        let host = cx.host();
        let listing = async move { Ok(listed(&host, storage, lists.copies, &waits).await) };
        let listing = cx.land(listing, move |view, answer, cx| {
            match answer.unwrap_or_else(|error| Listing::Refused(said(error).into())) {
                Listing::Refused(undone) => view.storages.draft.fails(undone),
                Listing::Cast(outcome) => {
                    view.voting.pressed_on = view.open();
                    view.voting.outcome = Some(outcome);
                    let undo = &mut view.storages.draft.undo;
                    undo.retain(|undo| !undo.is_of(&program, &node));
                    view.leave_draft(cx);
                }
            }
            cx.notify();
        });
        self.storages.draft.voting = true;
        self.storages.draft.sending = Some(listing);
    }

    pub(crate) fn drop_draft(&mut self, cx: &mut Context<Self>) {
        if !self.storages.draft.voting {
            self.leave_draft(cx);
        }
    }

    fn leave_draft(&mut self, cx: &mut Context<Self>) {
        let draft = std::mem::take(&mut self.storages.draft);
        for undo in draft.undo {
            cx.land(undone(cx.host(), undo), |_, answer, cx| {
                let problem = answer.map_err(said).unwrap_or_else(Some);
                if let Some(problem) = problem {
                    cx.log_refused(
                        say!(taking_back_storage_that_was),
                        &Error::new("refused", problem),
                    );
                }
            })
            .detach();
        }
        let page = draft.changes.map_or(Page::List, Page::One);
        self.storage_page_shown(page, cx);
    }
}

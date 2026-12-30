//! Adding a storage, or changing one: what is filled in, and its one press, which has the computer's owner put the
//! storage's program there, sets the place, waits until the program tried it and asks for the vote that lists it. Leaving
//! the form takes back what it had set, unless a vote may list it.
use abi::role::halo::Sealed;
use blobs_contract::Op as BlobsOp;
use blobs_contract::storage::{Label, Storage};
use delivery::{KEY, Seeds};
use futures::StreamExt;
use halo_role::act::Place as Puts;
use halo_role::{Callers, Capability};
use setting_view::{came, run};
use storage_words::{Form, Op, Place, Setting, State};
use validators_role::Motion;
use validators_role::act::Propose;
use view::host::{Ended, is_declined};
use view::methods::{Call, HostRandom, NamedChanges, NamedSubmit};
use view::prelude::*;
use vote_view::Undone;

use crate::kept::{self, Kind, Listed, There, Wanted};
use crate::reads::place;
use crate::{Over, Storages, words};

/// The presses that make a storage, by what goes on under them.
pub(crate) const TRIES: &str = "storage-send";
pub(crate) const TRIES_AGAIN: &str = "storage-try";
pub(crate) const ASKS: &str = "storage-asks";
pub(crate) const NAME: &str = "storage-name";

#[derive(Default)]
pub(crate) struct Draft {
    pub(crate) name: TextField,
    pub(crate) fields: Vec<TextField>,
    pub(crate) copies: Option<u32>,
    pub(crate) wrong: Option<Wrong>,
    kind: Option<String>,
    node: Option<Vec<u8>>,
    /// Every place the form set, one for each computer and kind it tried.
    set: Vec<At>,
}

/// What keeps a draft from being sent, and the field it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wrong {
    pub(crate) field: String,
    pub(crate) why: String,
}

/// One program's place on one computer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct At {
    program: String,
    node: Vec<u8>,
}

/// Where the draft leads as it is filled in now.
pub(crate) struct Target<'a> {
    pub(crate) form: &'a Form,
    pub(crate) place: Option<&'a Place>,
    program: &'a str,
    node: &'a [u8],
    /// Nothing where it is on a computer of somebody else's.
    there: Option<&'a There>,
}

struct Making {
    at: At,
    placing: Option<Vec<Capability>>,
    settings: Vec<Typed>,
    then: Then,
}

/// What follows a place that works.
enum Then {
    Lists(Lists),
    Says(String),
}

struct Lists {
    name: String,
    lane: String,
    /// When validators delete a file from then on, where that is another than now.
    copies: Option<u32>,
}

struct Typed {
    name: String,
    value: String,
    is_secret: bool,
}

pub(crate) fn field_id(name: &str) -> String {
    format!("storage-field-{name}")
}

async fn submitted(host: &Host, program: &str, op: &Op) -> Result<(), Undone> {
    let call = Call {
        target: program.to_owned(),
        body: abi::encode(op),
    };
    let sent = host.ask::<NamedSubmit>(call).await;
    Undone::of(&sent).map_or(Ok(()), Err)
}

/// Takes a place back. The chain refuses one that the network lists.
async fn dropped(host: Host, at: At) -> Result<Vec<String>, Error> {
    let call = Call {
        target: at.program,
        body: abi::encode(&Op::Drop { node: at.node }),
    };
    match host.ask::<NamedSubmit>(call).await {
        Err(refusal) if is_declined(&refusal) => Err(refusal),
        sent => Ok(design::failure(&sent).into_iter().collect()),
    }
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn sealed(host: &Host, at: &At, value: &str) -> Result<Setting, String> {
    let drawn = host.ask::<HostRandom>(Seeds::DRAWN as u32).await;
    let drawn = drawn.map_err(said)?;
    let drawn: &[u8; Seeds::DRAWN] =
        (drawn.as_slice().try_into()).map_err(|_| say!(host_random_answered_too_few))?;
    let node: [u8; KEY] = (at.node.as_slice())
        .try_into()
        .map_err(|_| say!(nodes_key_is_bytes, bytes = KEY))?;
    let plain = abi::encode(&Sealed {
        program: at.program.clone(),
        value: value.as_bytes().to_vec(),
    });
    delivery::seal_to_node(&node, &Seeds::of(drawn), &plain)
        .map(Setting::Sealed)
        .map_err(|refused| refused.to_string())
}

/// What the program found with the settings last set after the block `before`, once it says so.
async fn found(host: &Host, at: &At, before: Option<u64>) -> Result<Label, String> {
    let mut moved = host.subscribe::<NamedChanges>(at.program.clone());
    loop {
        let now = place(host, &at.program, &at.node).await.map_err(said)?;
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
    let At { program, node } = &making.at;
    if let Some(does) = &making.placing {
        let puts = Puts {
            node: node.clone(),
            program: program.clone(),
            does: does.clone(),
            callers: Callers::Named(Vec::new()),
        };
        if let Some(undone) = Undone::at_the_end(&host.act(puts).await) {
            return Err(undone);
        }
    }
    let before = place(host, program, node).await.map_err(said)?;
    let before = before.map(|before| before.set_at);
    let mut settings = Vec::with_capacity(making.settings.len());
    for typed in &making.settings {
        let value = match typed.is_secret {
            true => sealed(host, &making.at, &typed.value).await?,
            false => Setting::Plain(typed.value.clone()),
        };
        settings.push((typed.name.clone(), value));
    }
    let node = node.clone();
    submitted(host, program, &Op::Set { node, settings }).await?;
    Ok(found(host, &making.at, before).await?)
}

impl Draft {
    /// What is wrong with one field.
    pub(crate) fn wrong_with(&self, field: &str) -> Option<String> {
        let wrong = self.wrong.as_ref();
        let wrong = wrong.filter(|wrong| wrong.field == field)?;
        Some(wrong.why.clone())
    }
}

impl Target<'_> {
    /// The value a field had before, or none; a secret one that is set answers an empty one.
    pub(crate) fn before(&self, field: &str) -> Option<&str> {
        let place = self.place?;
        let set = place.settings.iter().find(|(name, _)| name == field)?;
        Some(set.1.as_deref().unwrap_or_default())
    }

    /// What the press asks of the computer's owner first.
    pub(crate) fn placing(&self) -> Option<&[Capability]> {
        self.there?.placing.as_deref()
    }

    pub(crate) fn node(&self) -> &[u8] {
        self.node
    }

    fn at(&self) -> At {
        At {
            program: self.program.to_owned(),
            node: self.node.to_vec(),
        }
    }

    fn typed(&self, fields: &[TextField]) -> Result<Vec<Typed>, Wrong> {
        let mut typed = Vec::new();
        for (field, input) in self.form.asks().into_iter().zip(fields) {
            let value = input.text().trim().to_owned();
            let is_kept = field.secret & self.before(&field.name).is_some();
            match (value.is_empty(), is_kept) {
                (true, true) => {}
                (true, false) => {
                    return Err(Wrong {
                        field: field_id(&field.name),
                        why: say!(title_is_not_filled_in, title = field.title),
                    });
                }
                (false, _) => typed.push(Typed {
                    name: field.name,
                    value,
                    is_secret: field.secret,
                }),
            }
        }
        Ok(typed)
    }
}

impl Storages {
    /// The storage whose page is open.
    pub(crate) fn opened(&self) -> Option<&Listed> {
        self.kept.ready()?.named(self.open.as_deref()?)
    }

    /// Opens the form as the storage that is open is set, or empty where none is.
    pub(crate) fn opens_the_form(&mut self, cx: &mut Context<Self>) {
        self.draft = Draft::default();
        self.fills();
        self.opens(Over::Form, cx);
    }

    /// The kind of storage that is picked, or the first there is.
    pub(crate) fn kind(&self) -> Option<&Kind> {
        let kinds = &self.kept.ready()?.kinds;
        let picked = self.draft.kind.as_ref();
        let kind = kinds.iter().find(|kind| Some(&kind.program) == picked);
        kind.or(kinds.first())
    }

    /// The reader's computers that can keep a storage of that kind.
    pub(crate) fn free(&self) -> Vec<&There> {
        let (kept, votes) = (self.kept.ready(), self.setting.votes.ready());
        let (Some(kept), Some(votes), Some(kind)) = (kept, votes, self.kind()) else {
            return Vec::new();
        };
        kept.free(kind, &votes.open)
    }

    pub(crate) fn target(&self) -> Option<Target<'_>> {
        if let Some(Listed {
            storage,
            form,
            place,
            ..
        }) = self.opened()
        {
            let mut kinds = self.kept.ready()?.kinds.iter();
            let kind = kinds.find(|kind| kind.program == storage.program);
            return Some(Target {
                form: form.as_ref()?,
                place: place.as_ref(),
                program: &storage.program,
                node: &storage.node,
                there: kind.and_then(|kind| kind.on(&storage.node)),
            });
        }
        let (kind, free) = (self.kind()?, self.free());
        let picked = self.draft.node.as_ref();
        let there = free.iter().find(|there| Some(&there.key) == picked);
        let there = *there.or(free.first())?;
        Some(Target {
            form: &kind.form,
            place: there.place.as_ref(),
            program: &kind.program,
            node: &there.key,
            there: Some(there),
        })
    }

    /// When validators delete a file once the storage of the draft is listed.
    pub(crate) fn copies(&self) -> u32 {
        let kept = self.kept.ready();
        let now = kept.map_or(0, |kept| kept.copies);
        let is_first = kept.is_none_or(|kept| kept.each.is_empty());
        self.draft.copies.unwrap_or(if is_first { 1 } else { now })
    }

    fn fills(&mut self) {
        let fields = self.target().map(|target| {
            let asks = target.form.asks().into_iter();
            let before = asks.map(|field| {
                let before = target.before(&field.name).unwrap_or_default();
                TextField::new(before)
            });
            before.collect()
        });
        self.draft.fields = fields.unwrap_or_default();
    }

    /// A kind of storage came, or a computer for it, since the form opened with nothing to fill in.
    pub(crate) fn fills_an_empty_form(&mut self) {
        if self.draft.fields.is_empty() & (self.over == Some(Over::Form)) {
            self.fills();
        }
    }

    pub(crate) fn picks_kind(&mut self, index: usize) {
        let kinds = self.kept.ready().map(|kept| &kept.kinds);
        let kind = kinds.and_then(|kinds| kinds.get(index));
        self.draft.kind = kind.map(|kind| kind.program.clone());
        self.draft.node = None;
        self.draft.wrong = None;
        self.fills();
    }

    pub(crate) fn picks_node(&mut self, index: usize) {
        self.draft.node = self.free().get(index).map(|there| there.key.clone());
        self.draft.wrong = None;
        self.fills();
    }

    fn lists(&self, lane: &str) -> Result<Lists, Wrong> {
        let name = self.draft.name.text().trim().to_owned();
        let wrong = |why: String| Wrong {
            field: NAME.to_owned(),
            why,
        };
        if name.is_empty() {
            return Err(wrong(say!(give_it_name).to_owned()));
        }
        let (kept, votes) = (self.kept.ready(), self.setting.votes.ready());
        let known = kept.zip(votes);
        if known.is_some_and(|(kept, votes)| kept.has_a_storage_named(&name, &votes.open)) {
            return Err(wrong(say!(name_is_taken_by_another, name)));
        }
        let changes = kept.filter(|kept| kept.is_asked & (kept.copies != self.copies()));
        Ok(Lists {
            name,
            lane: lane.to_owned(),
            copies: changes.map(|_| self.copies()),
        })
    }

    fn making(&self, target: &Target) -> Result<Making, Wrong> {
        let then = match &self.open {
            Some(name) => Then::Says(say!(settings_of_name_saved, name)),
            None => Then::Lists(self.lists(&target.form.lane)?),
        };
        let settings = target.typed(&self.draft.fields)?;
        Ok(Making {
            at: target.at(),
            placing: target.placing().map(<[_]>::to_vec),
            settings,
            then,
        })
    }

    pub(crate) fn sends(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target().filter(|_| !self.setting.is_busy()) else {
            return;
        };
        let is_fresh = target.place.is_none() & self.open.is_none();
        let made = self.making(&target);
        self.draft.wrong = made.as_ref().err().cloned();
        let Ok(making) = made else {
            return cx.notify();
        };
        if is_fresh & !self.draft.set.contains(&making.at) {
            self.draft.set.push(making.at.clone());
        }
        self.tries(TRIES, making, cx);
    }

    /// Has the program of the open storage, which stopped, try its place once more as that is set.
    pub(crate) fn tries_again(&mut self, cx: &mut Context<Self>) {
        let (Some(target), Some(name)) = (self.target(), &self.open) else {
            return;
        };
        let making = Making {
            at: target.at(),
            placing: target.placing().map(<[_]>::to_vec),
            settings: Vec::new(),
            then: Then::Says(say!(name_works_again, name)),
        };
        self.tries(TRIES_AGAIN, making, cx);
    }

    fn tries(&mut self, press: &str, making: Making, cx: &mut Context<Self>) {
        let host = cx.host();
        let tries = async move {
            let found = made(&host, &making).await;
            found.map(|label| (making, label))
        };
        run(
            self,
            press.to_owned(),
            tries,
            |view, tried, cx| match tried {
                Ok((making, label)) => view.goes_on(making, label, cx),
                Err(undone) => view.fails(undone, cx),
            },
            cx,
        );
    }

    /// The form stays as it stood, with why it did not go.
    fn fails(&mut self, undone: Undone, cx: &mut Context<Self>) {
        if undone.is_declined {
            self.setting.stops();
            return cx.notify();
        }
        came(self, Ok(vec![undone.why]), String::new(), cx);
    }

    /// What follows a place that works: the vote that lists it, or nothing where it is listed.
    fn goes_on(&mut self, making: Making, label: Label, cx: &mut Context<Self>) {
        let At { program, node } = making.at.clone();
        let (storage, copies) = match making.then {
            Then::Says(done) => {
                self.closes(cx);
                return came(self, Ok(Vec::new()), done, cx);
            }
            Then::Lists(Lists { name, lane, copies }) => {
                let storage = Storage {
                    name,
                    label,
                    program,
                    node,
                    lane,
                };
                (storage, copies)
            }
        };
        let lists = BlobsOp::List {
            storage: storage.clone(),
        };
        let rule = copies.map(|copies| BlobsOp::Copies { copies });
        let Some(motion) = kept::motion([lists].into_iter().chain(rule)) else {
            return;
        };
        self.asks_to_list(making.at, &storage, (motion, copies), cx);
    }

    /// Whatever comes of the ask but a refusal may list the place, so leaving the form while it is out takes that back no
    /// more.
    fn asks_to_list(
        &mut self,
        at: At,
        storage: &Storage,
        (motion, copies): (Motion, Option<u32>),
        cx: &mut Context<Self>,
    ) {
        let (note, from) = (self.note(storage, copies), None);
        let done = say!(add_storage_name, name = storage.name);
        let done = self.setting.asked_for(&done);
        let asks = cx.host().act(Propose { motion, note, from });
        self.draft.set.retain(|set| *set != at);
        self.setting.stops();
        run(
            self,
            ASKS.to_owned(),
            asks,
            move |view, ended, cx| {
                let undone = Undone::at_the_end(&ended);
                let undone = match undone {
                    Some(undone) if ended != Ended::Unknown => {
                        view.draft.set.push(at);
                        return view.fails(undone, cx);
                    }
                    undone => undone,
                };
                view.closes(cx);
                let problems = undone.map(|undone| undone.why).into_iter().collect();
                came(view, Ok(problems), done, cx);
            },
            cx,
        );
    }

    /// What those who are asked read of a storage: its name and kind, who runs it and what it changes.
    pub(crate) fn note(&self, storage: &Storage, becomes: Option<u32>) -> String {
        let (program, node) = (&storage.program, &storage.node);
        let kept = self.kept.ready();
        let own = kept.and_then(|kept| kept.own(node)?.name.clone());
        let computer = own.unwrap_or_else(|| design::short_hex(&abi::hex(node)));
        let kind = kept.map_or(program.as_str(), |kept| kept.title(program));
        let now = kept.map_or(0, |kept| kept.copies);
        let is_the_only_one = kept.is_none_or(|kept| kept.each.is_empty());
        let rule = (now, becomes);
        words::asks_to_add(&storage.name, kind, &computer, rule, is_the_only_one)
    }

    /// Gives up a storage everybody declined: its place goes, while its program stays on that computer until its owner
    /// stops it in Nodes.
    pub(crate) fn gives_up(&mut self, press: &str, wanted: &Storage, cx: &mut Context<Self>) {
        let at = At {
            program: wanted.program.clone(),
            node: wanted.node.clone(),
        };
        let done = say!(name_is_not_added, name = wanted.name);
        let drops = dropped(cx.host(), at);
        setting_view::act(self, press.to_owned(), done, drops, cx);
    }

    /// Asks once more for what everybody declined, in words that say how things are by now.
    pub(crate) fn note_again(&self, wanted: &Wanted) -> String {
        self.note(&wanted.storage, kept::rules(wanted.vote))
    }

    pub(crate) fn drops_the_draft(&mut self, cx: &mut Context<Self>) {
        let draft = std::mem::take(&mut self.draft);
        for at in draft.set {
            let drops = dropped(cx.host(), at);
            cx.land(drops, |_, ended, cx| {
                let problem = match ended {
                    Ok(problems) => problems.into_iter().next(),
                    Err(refusal) => Some(said(refusal)),
                };
                if let Some(problem) = problem {
                    let refused = Error::new("refused", problem);
                    cx.log_refused("taking back a place no storage was added at", &refused);
                }
            })
            .detach();
        }
    }
}

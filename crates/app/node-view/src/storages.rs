//! Where the network has the contents of its files: the storages the validators' vote lists, how
//! each does by what the connected node says (`stowed`), and the votes that change them (README).
use abi::stowed::{Amount, Stowage};
use blobs_contract::storage::{Label, Storage, Stowing};
use blobs_contract::{Contract as Blobs, Op, Query as Asks, Reply};
use hosting_view::Says;
use storage_words::{Form, Place};
use valset_contract::Motion;
use view::methods::Query;
use view::prelude::*;
use vote_view::open::Vote;

use crate::voting::Asked;
use crate::{Nodes, tell, words};

mod adding;
mod picking;

pub(crate) use adding::{Draft, Offers, field_id};
pub(crate) use picking::{Picked, Picking};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) copies: u32,
    pub(crate) stowing: Option<Stowing>,
    pub(crate) each: Vec<Listed>,
    /// Each program that offers a kind of storage, and the kind's title.
    pub(crate) kinds: Vec<(String, String)>,
    /// The programs that would lose the files with the network's first storage.
    pub(crate) readers: Vec<String>,
}

/// A storage of the list, and what its program says of its place, none where that did not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) storage: Storage,
    pub(crate) stopped: Option<String>,
    pub(crate) form: Option<Form>,
    pub(crate) place: Option<Place>,
}

/// The storages the network has yet to list, and how many votes list one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Asking {
    pub(crate) needed: u64,
    pub(crate) each: Vec<Wanted>,
}

/// A storage whose vote is open, or one the reader asked for and everybody declined, whose place still
/// stands as they set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub(crate) storage: Storage,
    pub(crate) vote: Vote,
    pub(crate) was_declined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    Stopped(String),
    Taking,
    Giving,
    Full,
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    List,
    Form,
    One(String),
    TakeOut(String),
    BringBack,
}

#[derive(Default)]
pub(crate) struct Storages {
    pub(crate) kept: Reread<Option<Kept>>,
    pub(crate) asking: Reread<Asking>,
    pub(crate) reader: Option<u64>,
    pub(crate) page: Page,
    pub(crate) offered: Reread<Offers>,
    pub(crate) draft: Draft,
    /// What the reader answers a declined storage with, on its way.
    pub(crate) answering: Option<Task<()>>,
    pub(crate) picking: Option<Picking>,
    pub(crate) search: TextField,
    pub(crate) choices: UniformListScrollHandle,
    pub(crate) results: design::Results,
}

fn plus(one: Amount, other: Amount) -> Amount {
    Amount {
        blobs: one.blobs + other.blobs,
        bytes: one.bytes + other.bytes,
    }
}

fn past(one: Amount, other: Amount) -> Amount {
    Amount {
        blobs: one.blobs.saturating_sub(other.blobs),
        bytes: one.bytes.saturating_sub(other.bytes),
    }
}

pub(crate) fn all(stowage: &Stowage) -> Amount {
    plus(stowage.here, stowage.gone)
}

pub(crate) fn has(stowage: &Stowage, label: &Label) -> Amount {
    stowage.at(label).map(|at| at.has).unwrap_or_default()
}

pub(crate) fn lacks(stowage: &Stowage, label: &Label) -> Amount {
    past(all(stowage), has(stowage, label))
}

impl Kept {
    pub(crate) fn named(&self, name: &str) -> Option<&Listed> {
        self.each.iter().find(|listed| listed.storage.name == name)
    }

    pub(crate) fn kind<'a>(&'a self, program: &'a str) -> &'a str {
        let mut kinds = self.kinds.iter();
        let offered = kinds.find(|(offering, _)| offering == program);
        offered.map_or(program, |(_, title)| title.as_str())
    }

    /// Whether every file of the network is counted: those from before its first storage are looked
    /// at a page at a time.
    pub(crate) fn counted(&self) -> bool {
        !matches!(self.stowing, Some(Stowing::Past { .. }))
    }

    pub(crate) fn doing(&self, listed: &Listed, stowage: Option<&Stowage>) -> Doing {
        let label = &listed.storage.label;
        let at = stowage.and_then(|now| now.at(label));
        let silent = at.and_then(|at| at.unanswered);
        if let Some(why) = listed.stopped.clone().or(silent) {
            return Doing::Stopped(why);
        }
        let Some(stowage) = stowage else {
            return Doing::Unknown;
        };
        if self.copies == 0 && stowage.gone.blobs > 0 {
            return Doing::Giving;
        }
        match self.counted() && lacks(stowage, label).blobs == 0 {
            true => Doing::Full,
            false => Doing::Taking,
        }
    }

    /// Another storage that has every file, so taking this one out loses none.
    pub(crate) fn stands_in(&self, name: &str, stowage: &Stowage) -> Option<&Listed> {
        let others = self.each.iter().filter(|other| other.storage.name != name);
        let mut full = others.filter(|other| self.doing(other, Some(stowage)) == Doing::Full);
        full.next()
    }

    /// The most that only this storage may have: what is not on this node's disk and no other storage
    /// told it to have.
    pub(crate) fn alone(&self, name: &str, stowage: &Stowage) -> Amount {
        let others = self.each.iter().filter(|other| other.storage.name != name);
        let lacked = others.map(|other| lacks(stowage, &other.storage.label));
        let least = lacked.min_by_key(|lacked| lacked.bytes);
        least.map_or(stowage.gone, |lacked| {
            match lacked.bytes < stowage.gone.bytes {
                true => lacked,
                false => stowage.gone,
            }
        })
    }

    pub(crate) fn taken_out(&self, name: &str) -> Vec<Asked> {
        let left = self.each.len().saturating_sub(1) as u32;
        let out = Asked {
            motion: voted(Op::Unlist { name: name.into() }),
            words: words::taken_out(name),
        };
        let fewer = (self.copies > left).then(|| copies(left));
        [Some(out), fewer].into_iter().flatten().collect()
    }
}

fn voted(op: Op) -> Motion {
    Motion::Role {
        role: abi::role::BLOBS.into(),
        op: abi::encode(&op),
    }
}

pub(crate) fn copies(copies: u32) -> Asked {
    Asked {
        motion: voted(Op::Copies { copies }),
        words: words::rule(copies),
    }
}

fn lists(motion: &Motion) -> Option<Storage> {
    let Motion::Role { role, op } = motion else {
        return None;
    };
    match (role == abi::role::BLOBS, abi::decode(op)) {
        (true, Ok(Op::List { storage })) => Some(storage),
        _ => None,
    }
}

pub(crate) fn unexpected() -> Error {
    Error::new("unexpected_reply", say!(blobs_answered_another_question))
}

async fn readers(host: &Host) -> Result<Vec<String>, Error> {
    match host.ask::<Query<Blobs>>(Asks::Readers).await? {
        Reply::Readers(readers) => Ok(readers.read().ok_or_else(unexpected)?.programs),
        _ => Err(unexpected()),
    }
}

async fn read(host: Host) -> Result<Option<Kept>, Error> {
    let network = match host.ask::<Query<Blobs>>(Asks::Storages).await {
        Ok(Reply::Storages(network)) => network.read().ok_or_else(unexpected)?,
        Ok(_) => return Err(unexpected()),
        Err(refused) if refused.code == abi::reason::INVALID_INPUT => return Ok(None),
        Err(refused) => return Err(refused),
    };
    let kinds = adding::kinds(&host).await?;
    let readers = match network.pass() {
        Some(_) => Vec::new(),
        None => readers(&host).await?,
    };
    let mut each = Vec::with_capacity(network.storages.len());
    for (storage, standing) in network.listed() {
        let form = adding::form(&host, &storage.program).await.ok();
        let place = adding::place(&host, &storage.program, &storage.node).await;
        each.push(Listed {
            stopped: standing.and_then(|standing| standing.stopped),
            form,
            place: place.ok().flatten(),
            storage,
        });
    }
    Ok(Some(Kept {
        copies: network.copies,
        stowing: network.pass(),
        each,
        kinds,
        readers,
    }))
}

/// Whether `reader` asked for `wanted`: the place it names stands as they set it.
/// An ask may name anything, so one whose program answers nothing is nobody's.
async fn is_of(host: &Host, wanted: &Storage, reader: Option<u64>) -> bool {
    let place = adding::place(host, &wanted.program, &wanted.node).await;
    let place = place.ok().flatten();
    place.is_some_and(|place| (Some(place.by), place.label) == (reader, Some(wanted.label)))
}

async fn asking(host: Host, reader: Option<u64>) -> Result<Asking, Error> {
    let open = vote_view::open::read(&host, reader).await?;
    let wanted = |vote: Vote, was_declined| {
        let storages: Vec<Storage> = vote.motions().iter().filter_map(lists).collect();
        let each = storages.into_iter().map(move |storage| Wanted {
            storage,
            vote: vote.clone(),
            was_declined,
        });
        each.collect::<Vec<_>>()
    };
    let votes = open.votes.into_iter();
    let mut each: Vec<Wanted> = votes.flat_map(|vote| wanted(vote, false)).collect();
    let declined = open.declined.into_iter();
    for declined in declined.flat_map(|vote| wanted(vote, true)) {
        let label = declined.storage.label;
        let is_asked_anew = each.iter().any(|open| open.storage.label == label);
        if !is_asked_anew && is_of(&host, &declined.storage, reader).await {
            each.push(declined);
        }
    }
    Ok(Asking {
        needed: open.needed,
        each,
    })
}

impl Nodes {
    pub(crate) fn read_storages(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.storages.kept,
            |_, reading| read(reading.host()),
            Self::read_storages,
            |view, cx| {
                let lists = view.kept().is_some_and(|kept| !kept.each.is_empty());
                tell(&view.stowed, cx, |stowed, cx| stowed.listed(lists, cx));
                if matches!(&*view.storages.asking, Loadable::Idle) {
                    view.read_asking(cx);
                }
            },
        );
    }

    /// Reads what the network is asked to list, where its `blobs` takes storages.
    pub(crate) fn read_asking(&mut self, cx: &mut Context<Self>) {
        if self.kept().is_none() {
            return;
        }
        let reader = self.storages.reader;
        cx.reread(
            self,
            |view| &mut view.storages.asking,
            move |_, reading| asking(reading.host(), reader),
            Self::read_asking,
        );
    }

    /// The storages the network has yet to list. One it lists by now came there by another vote.
    pub(crate) fn wanted(&self) -> impl Iterator<Item = &Wanted> {
        let wanted = self.storages.asking.ready().into_iter();
        let wanted = wanted.flat_map(|asking| &asking.each);
        wanted.filter(|wanted| {
            let listed = self.kept().map_or(&[][..], |kept| kept.each.as_slice());
            let mut listed = listed.iter();
            !listed.any(|listed| listed.storage.label == wanted.storage.label)
        })
    }

    /// The storages whose vote is open.
    pub(crate) fn asked(&self) -> impl Iterator<Item = &Storage> {
        let open = self.wanted().filter(|wanted| !wanted.was_declined);
        open.map(|wanted| &wanted.storage)
    }

    /// Whether a storage has `name`, or is to have it once its vote passes. The network keeps one of a
    /// name, so listing a second would take the first off the list, with nobody told.
    pub(crate) fn has_storage_named(&self, name: &str) -> bool {
        let is_listed = self.kept().is_some_and(|kept| kept.named(name).is_some());
        is_listed || self.asked().any(|storage| storage.name == name)
    }

    /// Why the reader cannot add a storage: whoever has a vote here votes for it, and whoever has a computer
    /// to run it asks those who do.
    pub(crate) fn cannot_add(&self) -> Option<Words> {
        if self.voting.votes() {
            return None;
        }
        if self.storages.reader.is_none() {
            return Some(vote_view::ui::NEEDS_AN_ACCOUNT);
        }
        let computers = &self.owned()?.computers;
        match (computers.mine.is_empty(), computers.says) {
            (true, _) => Some(crate::sentences::storage_runs_on_your_computer),
            (false, Says::Nobody) => Some(crate::sentences::storage_is_added_by_validators),
            (false, Says::Votes | Says::Asks) => None,
        }
    }

    pub(crate) fn kept(&self) -> Option<&Kept> {
        self.storages.kept.ready()?.as_ref()
    }

    pub(crate) fn storage_page_shown(&mut self, page: Page, cx: &mut Context<Self>) {
        self.storages.picking = None;
        self.storages.page = page;
        self.pane_moved(cx);
        cx.notify();
    }

    /// One page of the storages back; says whether there was one.
    pub(crate) fn storages_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.storages.picking.take().is_some() {
            cx.notify();
            return true;
        }
        let page = match self.storages.page.clone() {
            Page::List => return false,
            Page::Form => {
                self.drop_draft(cx);
                return true;
            }
            Page::TakeOut(name) => Page::One(name),
            Page::One(_) | Page::BringBack => Page::List,
        };
        self.storage_page_shown(page, cx);
        true
    }

    pub(crate) fn vote_from_storages(&mut self, asked: Vec<Asked>, cx: &mut Context<Self>) {
        if !self.voting.pressable() {
            return;
        }
        self.voting.waits = self.voting.shown();
        self.vote(asked, cx);
        self.storage_page_shown(Page::List, cx);
    }

    pub(crate) fn choose_copies(&mut self, chosen: u32, cx: &mut Context<Self>) {
        let Some(kept) = self.kept().filter(|kept| kept.copies != chosen) else {
            return;
        };
        let comes_back = chosen == 0 && kept.copies > 0;
        match comes_back {
            true => self.storage_page_shown(Page::BringBack, cx),
            false => self.press_asked(vec![copies(chosen)], cx),
        }
    }
}

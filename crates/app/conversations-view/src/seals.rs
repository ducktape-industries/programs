//! Whether a place is sealed, as conversations last answered: nothing written in a place leaves the
//! device before it answers, a refused read never takes back an answer in hand, and a place that was
//! open to all is read again once it is left, for each thing about to leave the device. Where no node's
//! answer came the place is read again at the next block, and a post waits for that. An embedder that takes
//! the place's posts is asked how the next one leaves (`frame::NEXT_POST`): where it seals an open place, or
//! did not say yet, what leaves goes by that (`seal`) while what stands there is still open (`seal_held`).
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::frame::{FilesHere, decode, encode};
use conversations_sealed::frame::{NEXT_POST, NextPost, NextPostAsk};
use view::methods::{FrameAsk, FrameAsking, refusal};
use view::prelude::*;

use crate::Conversation;
use crate::attach::Incoming;
use crate::composer::{Attaching, Target, Waiting};
use crate::delivery::{Attempt, Stage};
use crate::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seal {
    Unknown,
    Open,
    Sealed,
}

/// The seal of the open place, read for as long as the place is open.
pub(crate) struct Followed {
    /// its first answer is still to come
    is_out: bool,
    _heard: view::Task<()>,
}

/// The place whose next post its embedder was asked of last, and what that one had moved by then
/// (`Given::seal`, `Given::start`).
type AskedNext = (String, u64, u64);

#[derive(Default)]
pub(crate) struct Seals {
    known: BTreeMap<String, Seal>,
    told: BTreeMap<String, NextPost>,
    asked_next: Option<AskedNext>,
    /// the newest read of each place that is still out, but for the open place's, which ends with its room
    out: BTreeMap<String, u64>,
    asked: u64,
    picked: Vec<(Target, Vec<Incoming>)>,
}

impl Seals {
    fn held(&self, resource: &str) -> Seal {
        self.known.get(resource).copied().unwrap_or(Seal::Unknown)
    }

    fn of_the_next(&self, resource: &str) -> Seal {
        let asked = self.asked_next.as_ref();
        let is_asked = asked.is_some_and(|(place, ..)| place == resource);
        match (self.held(resource), self.told.get(resource)) {
            (Seal::Open, None) if is_asked => Seal::Unknown,
            (Seal::Open, Some(NextPost::Unread)) => Seal::Unknown,
            (Seal::Open, Some(NextPost::ToAnAgent { .. })) => Seal::Sealed,
            (held, _) => held,
        }
    }
}

impl Conversation {
    /// How what is written in `place` leaves.
    pub(crate) fn seal(&self, place: &str) -> Seal {
        self.seals.of_the_next(&crate::place::resource(place).key())
    }

    /// Whether what stands in `place` is sealed, however the next post leaves.
    pub(crate) fn seal_held(&self, place: &str) -> Seal {
        self.seals.held(&crate::place::resource(place).key())
    }

    /// The agent that what is written in `place` is encrypted for beside its reader.
    pub(crate) fn sealed_to(&self, place: &str) -> Option<u64> {
        match self.seals.told.get(&crate::place::resource(place).key()) {
            Some(NextPost::ToAnAgent { agent }) => Some(*agent),
            _ => None,
        }
    }

    pub(crate) fn seals_to_an_agent(&self, place: &str) -> bool {
        self.sealed_to(place).is_some()
    }

    /// Asks the embedder that takes the open place's posts how the next one leaves, once each time it moved.
    pub(crate) fn ask_next_post(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let place = crate::place::resource(&room.id);
        let asked = (place.key(), self.opened.given, self.embedder_start);
        let rests = !self.posts | (self.seals.asked_next.as_ref() == Some(&asked));
        if rests {
            return;
        }
        self.seals.asked_next = Some(asked.clone());
        let answered = cx.host().ask::<FrameAsk>(FrameAsking {
            kind: NEXT_POST.to_owned(),
            body: encode(&NextPostAsk { place }),
        });
        cx.land(answered, move |chat, answered, cx| {
            let is_the_newest = chat.seals.asked_next.as_ref() == Some(&asked);
            if is_the_newest {
                chat.next_post_told(&asked.0, answered, cx);
            }
        })
        .detach();
    }

    /// Takes the embedder's word on a place's next post: what waited there for it goes on. One whose view
    /// ended says nothing, and the one that comes after it is asked.
    fn next_post_told(
        &mut self,
        resource: &str,
        answered: Result<Vec<u8>, Error>,
        cx: &mut Context<Self>,
    ) {
        let ended = |refused: &Error| refused.code == refusal::UNHEARD;
        if answered.as_ref().is_err_and(ended) {
            return;
        }
        let next = answered.ok().and_then(|body| decode::<NextPost>(&body));
        let left = self.seals.of_the_next(resource);
        let told = &mut self.seals.told;
        told.insert(resource.to_owned(), next.unwrap_or(NextPost::AsItStands));
        if self.seals.of_the_next(resource) != left {
            self.seal_read(resource, false, cx);
        }
        self.follow_sealed_reply(cx);
        cx.notify();
    }

    pub(crate) fn sealed(&self, place: &str) -> bool {
        self.seal(place) == Seal::Sealed
    }

    pub(crate) fn unsealed(&self, place: &str) -> bool {
        self.seal(place) == Seal::Open
    }

    pub(crate) fn room_unsealed(&self) -> bool {
        (self.room.as_ref()).is_some_and(|room| self.seal_held(&room.id) == Seal::Open)
    }

    /// Whether it is still being read that the open conversation is sealed: until then nothing asks
    /// what its messages link.
    pub(crate) fn room_seal_is_coming(&self) -> bool {
        self.room.as_ref().is_some_and(|room| {
            let resource = crate::place::resource(&room.id).key();
            self.seals.held(&resource) == Seal::Unknown && self.seal_is_out(&resource)
        })
    }

    /// Whether an answer to whether `resource` is sealed is still to come.
    fn seal_is_out(&self, resource: &str) -> bool {
        let opened = (self.room.as_ref())
            .filter(|room| crate::place::resource(&room.id).key() == resource)
            .and_then(|room| room.seal_followed.as_ref());
        opened.is_some_and(|followed| followed.is_out) || self.seals.out.contains_key(resource)
    }

    pub(crate) fn follow_seal(&mut self, place: &str, cx: &mut Context<Self>) {
        let is_followed = (self.room.as_ref()).is_none_or(|room| room.seal_followed.is_some());
        if is_followed {
            return;
        }
        self.forget_seals();
        let resource = crate::place::resource(place);
        let key = resource.key();
        self.seals.out.remove(&key);
        let heard = cx.keep(
            move |_, reading| seal_of(reading.host(), resource.clone()),
            move |chat, read, cx| {
                let followed = chat
                    .room
                    .as_mut()
                    .and_then(|room| room.seal_followed.as_mut());
                if let Some(followed) = followed {
                    followed.is_out = false;
                }
                chat.seal_landed(&key, read, cx);
            },
        );
        if let Some(room) = &mut self.room {
            room.seal_followed = Some(Followed {
                is_out: true,
                _heard: heard,
            });
        }
    }

    fn read_seal(&mut self, place: &str, cx: &mut Context<Self>) {
        let resource = crate::place::resource(place);
        let key = resource.key();
        self.seals.asked += 1;
        let number = self.seals.asked;
        self.seals.out.insert(key.clone(), number);
        cx.land(seal_of(cx.host(), resource), move |chat, read, cx| {
            let is_the_newest = chat.seals.out.get(&key) == Some(&number);
            if is_the_newest {
                chat.seal_landed(&key, read, cx);
            }
        })
        .detach();
    }

    fn seal_landed(&mut self, resource: &str, read: Result<Seal, Error>, cx: &mut Context<Self>) {
        self.seals.out.remove(resource);
        let held = self.seals.known.get(resource).copied();
        let is_unheard = read.as_ref().is_err_and(view::host::unheard);
        match read {
            Ok(seal) => {
                self.seals.known.insert(resource.to_owned(), seal);
            }
            Err(refusal) => cx.log_refused("whether the conversation is sealed", &refusal),
        }
        let still_held = held.is_some() & (self.seals.known.get(resource).copied() == held);
        if still_held {
            return;
        }
        self.seal_read(resource, is_unheard, cx);
        self.forget_seals();
        cx.notify();
    }

    fn forget_seals(&mut self) {
        let open = crate::place::resource(&self.room_id()).key();
        let stands = |place: &String, seal: &mut Seal| (*place == open) | (*seal == Seal::Sealed);
        self.seals.known.retain(stands);
    }

    pub(crate) fn seal_wanted(&mut self, place: &str, cx: &mut Context<Self>) -> Seal {
        let seal = self.seal(place);
        let resource = crate::place::resource(place).key();
        if (seal == Seal::Unknown) & !self.seal_is_out(&resource) {
            self.read_seal(place, cx);
        }
        seal
    }

    pub(crate) fn picked_before_the_seal(&mut self, target: &Target, files: Vec<Incoming>) {
        self.seals.picked.push((target.clone(), files));
    }

    /// Reads again whether each place is sealed that a post, or a file of one, waits to leave for, and
    /// goes on with a post whose files no node was there to take.
    pub(crate) fn retry_seals(&mut self, cx: &mut Context<Self>) {
        let mut places: BTreeSet<String> = BTreeSet::new();
        let mut unsent: Vec<Target> = Vec::new();
        for draft in self.drafts.values() {
            let waits = |post: &&Waiting| {
                let has_a_file_to_leave = post.files.iter().any(Attaching::is_held);
                let is_going = post.here && (post.waits_to_leave() || has_a_file_to_leave);
                is_going || post.waits_for_its_seal()
            };
            let waiting = draft.waiting.iter().filter(waits);
            places.extend(waiting.map(|post| post.target.channel().to_owned()));
            let posts = draft.waiting.iter().filter(|post| post.here);
            let held_back = posts.filter(|post| post.waits_with_its_files());
            unsent.extend(held_back.map(|post| post.target.clone()));
        }
        for place in places {
            self.seal_wanted(&place, cx);
        }
        unsent.dedup();
        for target in unsent {
            self.advance(&target, cx);
        }
    }

    fn seal_read(&mut self, resource: &str, is_unheard: bool, cx: &mut Context<Self>) {
        let here = |target: &Target| crate::place::resource(target.channel()).key() == resource;
        let mut targets: Vec<Target> = Vec::new();
        let mut minted: Vec<Attempt> = Vec::new();
        for draft in self.drafts.values() {
            for post in draft.waiting.iter().filter(|post| here(&post.target)) {
                match post.waits_for_its_seal() {
                    true => minted.push(post.attempt()),
                    false => targets.push(post.target.clone()),
                }
            }
        }
        let picked = std::mem::take(&mut self.seals.picked);
        let (landed, others) = picked.into_iter().partition(|(target, _)| here(target));
        self.seals.picked = others;
        let landed: Vec<(Target, Vec<Incoming>)> = landed;
        let is_unread = !self.seals.known.contains_key(resource);
        if is_unread {
            for (target, files) in landed {
                self.refuse_files(&target, &files, &words::SEAL_UNREAD, cx);
            }
            return self.fail_unsent(resource, is_unheard, cx);
        }
        let mut composing = self.composing();
        composing.retain(here);
        for (target, files) in landed {
            self.take_in(&target, files, cx);
        }
        for target in composing.into_iter().chain(targets) {
            self.advance(&target, cx);
        }
        for attempt in minted {
            self.post_minted(attempt, cx);
        }
    }

    pub(crate) fn composing(&self) -> Vec<Target> {
        let Some(room) = &self.room else {
            return Vec::new();
        };
        let threads = room.threads.roots().map(Some);
        let posts = std::iter::once(None).chain(threads);
        posts
            .map(|thread| Target::Post {
                channel: room.id.clone(),
                thread,
            })
            .chain(self.editing())
            .collect()
    }

    /// What waits whole on this device waits on where nothing was heard: [`Conversation::retry_seals`] asks again.
    fn fail_unsent(&mut self, resource: &str, is_unheard: bool, cx: &mut Context<Self>) {
        for mut draft in self.drafts.values_mut() {
            for post in &mut draft.waiting {
                let here = crate::place::resource(post.target.channel()).key() == resource;
                let unsent = matches!(post.stage, Stage::Uploading | Stage::Minting);
                let waits_on = is_unheard && post.waits_to_leave();
                if here & unsent & !waits_on {
                    post.stage = Stage::Failed(words::SEAL_UNREAD.to_owned());
                }
            }
        }
        self.project(cx);
    }

    /// Why no file goes sealed from here, where none does: its embedder or this app sends none.
    pub(crate) fn no_files_sealed(&self) -> Option<String> {
        match &self.files_here {
            FilesHere::Untold => Some(words::SEALED_NO_FILES.to_owned()),
            FilesHere::Refused(why) => Some(why.clone()),
            FilesHere::Sent if self.host_seals_files == Some(false) => {
                Some(words::APP_SEALS_NO_FILES.to_owned())
            }
            FilesHere::Sent => None,
        }
    }

    /// Whether a file attached in `place` goes with a message, as far as is known.
    pub(crate) fn takes_files(&self, place: &str) -> bool {
        !self.sealed(place) || self.no_files_sealed().is_none()
    }

    /// Stops each file whose bytes lie where everybody reads them, or are on their way there, in a place
    /// that turned out sealed: a sealed message goes with none of those.
    pub(crate) fn drop_files_that_are_out(&mut self, target: &Target, cx: &mut Context<Self>) {
        let has_no_place =
            |file: &Attaching| file.is_out() && file.landed().is_none() && file.failed().is_none();
        let key = target.key();
        let Some(mut draft) = self.drafts.get_mut(&key) else {
            return;
        };
        let draft = &mut *draft;
        let composing = draft.attachments.iter().any(has_no_place);
        let waiting = draft.waiting.iter_mut().filter(|post| post.here);
        let files = (draft.attachments.iter_mut())
            .chain(waiting.flat_map(|post| &mut post.files))
            .filter(|file| has_no_place(file));
        let mut files: Vec<&mut Attaching> = files.collect();
        for file in &mut files {
            crate::attach::release(file.file.take(), cx);
        }
        let why = words::SEAL_CHANGED;
        crate::attach::stop(files.into_iter(), &key, &why, &mut self.uploads);
        if composing {
            draft.note = words::SEAL_CHANGED.to_owned();
        }
    }
}

/// Sealed too before its first group starts, where its program takes sealed posts alone: what is
/// attached to the message that starts it goes up sealed.
async fn seal_of(host: Host, resource: conversations_contract::Resource) -> Result<Seal, Error> {
    let group = conversations_contract::ask::Group {
        resource: resource.clone(),
    };
    let sealing = conversations_contract::ask::Sealing {
        resources: vec![resource.clone()],
    };
    let alone = conversations_contract::ask::SealedOnly {
        resource: resource.clone(),
    };
    let (group, sealed_rooms, takes_sealed_alone) =
        futures::try_join!(host.query(group), host.query(sealing), host.query(alone))?;
    let sealed_to_peers = (sealed_rooms.iter()).any(|(room, _)| *room == resource);
    let is_sealed = group.is_some() || sealed_to_peers || takes_sealed_alone;
    Ok(match is_sealed {
        true => Seal::Sealed,
        false => Seal::Open,
    })
}

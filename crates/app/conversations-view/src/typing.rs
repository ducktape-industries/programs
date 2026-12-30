//! Human typing lives only in the current view's offchain publications and announcements.
use crate::Conversation;
use crate::composer::{Draft, Target};
use crate::state::Room;
use std::collections::BTreeMap;
use view::live::Track;
use view::prelude::*;

type Place = (String, Option<u64>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Typist {
    pub(crate) author: conversations_contract::Principal,
    pub(crate) thread: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Typing {
    pub(crate) began: Option<Place>,
    pub(crate) words: BTreeMap<String, bool>,
    at: Option<Place>,
    publication: Option<Track<()>>,
    identity: Option<String>,
    identity_read: Option<Task<()>>,
    watch: Option<(String, Task<()>)>,
    incoming: BTreeMap<(u64, String), Option<u64>>,
}

fn sending(draft: &Draft) -> bool {
    !draft.in_flight.is_empty()
        || draft.submitted.is_some()
        || draft.queued.is_some()
        || !draft.waiting.is_empty()
}

fn typing_room(channel: &str) -> String {
    conversations_contract::typing_room(&crate::place::resource(channel))
}

fn typing_part(channel: &str) -> String {
    conversations_contract::typing_part(&crate::place::address(channel))
}

fn post_key(channel: &str, thread: Option<u64>) -> String {
    let channel = channel.to_owned();
    Target::Post { channel, thread }.key()
}

impl Conversation {
    fn room_there(&self) -> Option<&Room> {
        self.room.as_ref().filter(|room| room.is_there())
    }

    fn typed_place(&self) -> Option<Place> {
        let (channel, thread) = self.typing.began.clone()?;
        let room = self.room_there().filter(|room| room.id == channel)?;
        let shown = thread.is_none_or(|root| room.threads.contains(root));
        let draft = self.drafts.get(&post_key(&channel, thread));
        let words = draft.is_some_and(|draft| !draft.body().is_empty() && !sending(&draft));
        let typing = shown && words && self.may_write();
        typing.then_some((channel, thread))
    }

    fn seed_words(&mut self) {
        let Some(room) = &self.room else {
            return;
        };
        let threads = room.threads.roots().map(Some);
        let shown = std::iter::once(None).chain(threads);
        let shown: Vec<String> = shown.map(|thread| post_key(&room.id, thread)).collect();
        for key in shown {
            let draft = self.drafts.get(&key);
            let words = draft.is_some_and(|draft| !draft.body().is_empty());
            self.typing.words.entry(key).or_insert(words);
        }
        let drafts = &self.drafts;
        self.typing.words.retain(|key, _| drafts.contains_key(key));
    }

    pub(crate) fn settle_typing(&mut self, cx: &mut Context<Self>) {
        self.stand_typing(cx);
        self.seed_words();
        let now = self.typed_place();
        if now.is_none() {
            self.typing.began = None;
        }
        if now == self.typing.at {
            return;
        }
        self.typing.publication = None;
        self.typing.at = None;
        let Some((channel, thread)) = now else { return };
        let Some(account) = self.my_account() else {
            return;
        };
        let Some(identity) = self.typing.identity.as_ref() else {
            self.read_typing_identity(cx);
            return;
        };
        let under = thread.map_or_else(|| "foot".into(), |root| root.to_string());
        let part = typing_part(&channel);
        let name = format!("typing/{account}/{identity}/{part}{under}");
        let request = LivePublish {
            track: LiveTrack {
                room: typing_room(&channel),
                name,
            },
            mode: LiveMode::Datagram,
            priority: 128,
        };
        let waiting_in = channel.clone();
        self.typing.publication = Some(Track::publish(
            cx,
            request,
            move |chat, item, cx| match item {
                Ok(Publishing::Waiting) => chat.prepare_typing(&waiting_in, cx),
                Ok(Publishing::Subscribers(_) | Publishing::Cut { .. }) => {}
                Err(refusal) => {
                    let revoked = refusal.code == "not_granted";
                    cx.log_refused("typing publication", &refusal);
                    if revoked {
                        chat.typing.publication = None;
                        chat.typing.at = None;
                        chat.settle_typing(cx);
                    }
                }
            },
        ));
        self.typing.at = Some((channel, thread));
    }

    fn read_typing_identity(&mut self, cx: &mut Context<Self>) {
        if self.typing.identity_read.is_some() {
            return;
        }
        let random = cx.host().ask::<HostRandom>(32);
        self.typing.identity_read = Some(cx.land(random, |chat, random, cx| {
            chat.typing.identity_read = None;
            match random {
                Ok(bytes) => {
                    chat.typing.identity = Some(abi::hex(&bytes));
                    chat.settle_typing(cx);
                }
                Err(refusal) => cx.log_refused("typing identity", &refusal),
            }
        }));
    }

    fn prepare_typing(&mut self, channel: &str, cx: &mut Context<Self>) {
        let asked = cx
            .host()
            .unfelt()
            .ask::<Submit<::conversations_contract::Contract>>(
                conversations_contract::Op::PrepareLive {
                    resource: crate::place::resource(channel),
                },
            );
        cx.land(asked, |_, result, cx| {
            if let Some(said) = design::failure(&result) {
                cx.host().log(format!("typing permissions: {said}"));
            }
        })
        .detach();
    }
}

impl Conversation {
    fn stand_typing(&mut self, cx: &mut Context<Self>) {
        let room = self.room_there().map(|room| room.id.clone());
        let held = self.typing.watch.as_ref().map(|(room, _)| room);
        if held == room.as_ref() {
            return;
        }
        self.typing.watch = None;
        self.typing.incoming.clear();
        let Some(room) = room else { return };
        let watched = room.clone();
        let part = typing_part(&room);
        let task = cx.follow::<LiveTracks>(typing_room(&room), move |chat, item, cx| {
            if chat.room.as_ref().map(|room| &room.id) != Some(&watched) {
                return;
            }
            match item {
                Ok(Watching::Waiting) => {
                    chat.typing.incoming.clear();
                    chat.prepare_typing(&watched, cx);
                }
                Ok(Watching::Announce(item)) => {
                    let Some(thread) = announced_place(&item, &part) else {
                        return;
                    };
                    let key = (item.by, item.name);
                    if item.up {
                        chat.typing.incoming.insert(key, thread);
                    } else {
                        chat.typing.incoming.remove(&key);
                    }
                }
                Err(refusal) => {
                    chat.typing.incoming.clear();
                    let revoked = refusal.code == "not_granted";
                    cx.log_refused("room typing", &refusal);
                    if revoked {
                        chat.typing.watch = None;
                        chat.stand_typing(cx);
                    }
                }
            }
            cx.notify();
        });
        self.typing.watch = Some((room, task));
    }

    pub(crate) fn typists(&self) -> Vec<Typist> {
        let places: std::collections::BTreeSet<_> = self
            .typing
            .incoming
            .iter()
            .map(|((account, _), thread)| (*account, *thread))
            .collect();
        places
            .into_iter()
            .map(|(account, thread)| Typist {
                author: conversations_contract::Principal::Account(account),
                thread,
            })
            .collect()
    }
}

fn announced_place(item: &LiveAnnounce, part: &str) -> Option<Option<u64>> {
    let mut parts = item.name.split('/');
    if parts.next()? != "typing" {
        return None;
    }
    if parts.next()?.parse::<u64>().ok()? != item.by {
        return None;
    }
    let _identity = parts.next()?;
    let thread = match parts.next()?.strip_prefix(part)? {
        "foot" => None,
        root => Some(root.parse().ok()?),
    };
    if parts.next().is_some() {
        return None;
    }
    Some(thread)
}

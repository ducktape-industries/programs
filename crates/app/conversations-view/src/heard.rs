//! What a person who does not see the conversation hears of it: the line each message is read as, in
//! both layouts, and what is told as it happens: what came, went or failed, and who began to answer.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use view::design::{Said, Told};
use view::prelude::*;
use view::{Div, Stateful};

use crate::attach::Enlarged;
use crate::composer::Draft;
use crate::delivery::Stage;
use crate::message::ChatMessage;
use crate::ui::message::{on_its_way, pending_delivery};
use crate::{Conversation, Pane, words};

/// What one pane has told of its messages.
#[derive(Default)]
pub(crate) struct Telling {
    came: Told,
    sent: Told,
    unsent: Told,
    begun: Told,
    answering: RefCell<Answering>,
}

/// The agents answering the reader in a pane, and how often one has begun since it opened.
#[derive(Default)]
struct Answering {
    under_way: BTreeSet<String>,
    begun: u64,
    said: String,
}

/// What the room has told: a refusal, names that could not be read, a video or a voice that did not
/// play, and why no AI account answers here.
#[derive(Default)]
pub(crate) struct RoomTelling {
    refused: Told,
    names: Told,
    unplayed: Told,
    unanswered: Told,
}

/// What a draft's field has told: a refusal, a message kept back, its files, how a voice is said.
#[derive(Clone, Debug, Default)]
pub struct DraftTelling {
    saying: Told,
    refused: Told,
    kept_back: Told,
    not_up: Told,
    attached: Told,
}

pub(crate) fn over(message: &ChatMessage, day: Option<&str>, is_first_unread: bool) -> Vec<String> {
    let day = day.map(str::to_owned);
    let begins = message.begins.map(|begins| begins.title().to_owned());
    let new = is_first_unread.then(|| words::NEW_MESSAGES.to_owned());
    day.into_iter().chain(begins).chain(new).collect()
}

pub(crate) fn line(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    over: Vec<String>,
) -> SharedString {
    let is_agent = message.agent && message.show_author;
    let said = words::said_by(&message.spoken, is_agent, &chat.heard_of(message));
    let after = after(chat, pane, message).join(", ");
    let parts = over.into_iter().chain([said, after]);
    let parts = parts.filter(|part| !part.is_empty()).map(ended);
    parts.collect::<Vec<_>>().join(" ").into()
}

fn ended(part: String) -> String {
    let part = part.trim_end();
    match part.ends_with(['.', '!', '?', ':', ';', '…', '。', '！', '？']) {
        true => part.to_owned(),
        false => format!("{part}."),
    }
}

fn after(chat: &Conversation, pane: Pane, message: &ChatMessage) -> Vec<String> {
    [
        message.time.map(design::clock),
        message.edited.then(|| words::EDITED.to_owned()),
        (message.in_the_open).then(|| words::EVERYONE_CAN_READ_THIS.to_owned()),
        how_it_goes(chat, message),
        chat.is_saved(message.seq).then(|| words::SAVED.to_owned()),
        replies(chat, pane, message),
        words::reactions(&message.reactions),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn how_it_goes(chat: &Conversation, message: &ChatMessage) -> Option<String> {
    if message.is_written() {
        return Some(words::WRITING.to_owned());
    }
    if let Some(lock) = crate::ui::proof::told(chat, message) {
        return Some(lock.said.to_owned());
    }
    let post = pending_delivery(chat, message)?;
    match &post.stage {
        Stage::Failed(why) => Some(words::not_sent(why)),
        Stage::Lost => Some(words::NOT_CONFIRMED.to_owned()),
        _ if chat.waits_for_the_network(&post) => Some(words::waits_for(&chat.session.chain_id)),
        _ => on_its_way(&post).map(|says| says.said().to_owned()),
    }
}

fn replies(chat: &Conversation, pane: Pane, message: &ChatMessage) -> Option<String> {
    if pane != Pane::Timeline {
        return None;
    }
    if message.thread.is_some() {
        return Some(words::IN_A_THREAD.to_owned());
    }
    let count = message.reply_count;
    (count > 0)
        .then(|| words::replies_heard(&words::replies(count), chat.has_unread_replies(message.seq)))
}

pub(crate) fn told(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
) -> Vec<AnyElement> {
    let Some(place) = place(chat, pane) else {
        return Vec::new();
    };
    let messages = chat.messages(pane);
    let me = chat.me();
    let newest = |mine: bool| {
        let landed = |message: &&ChatMessage| {
            message.seq > 0 && !message.pending && !message.deleted && tells_it(chat, pane, message)
        };
        let is_mine = |message: &&ChatMessage| Some(&message.from) == me.as_ref();
        let mut landed = messages.iter().rev().filter(landed);
        landed.find(|message| is_mine(message) == mine)
    };
    let came = newest(false).map(|message| Said::polite(news(chat, message)).numbered(message.seq));
    let sent = newest(true).map(|message| Said::polite(words::SENT).numbered(message.seq));
    let unsent = unsent(chat, &messages);
    let begun = begun(pane, format!("chat-told-begun-{place}"), cx);
    let held = chat.drawn(pane);
    let telling = &held.borrow().telling;
    let tells =
        |told: &Told, what: &str, said| told.tells(format!("chat-told-{what}-{place}"), said, cx);
    let told = [
        tells(&telling.came, "came", came),
        tells(&telling.sent, "sent", sent),
        tells(&telling.unsent, "unsent", unsent),
    ];
    (told.into_iter().map(IntoElement::into_any_element))
        .chain([begun.into_any_element()])
        .collect()
}

fn begun(pane: Pane, place: String, cx: &mut Context<Conversation>) -> Memo {
    cx.part(place.clone(), move |chat, _, cx| {
        let answering = crate::working::answering_the_reader(chat, pane);
        let held = chat.drawn(pane);
        let telling = &held.borrow().telling;
        let begun = telling.answering.borrow_mut().told(answering);
        telling.begun.tells(place.clone(), begun, cx)
    })
}

fn place(chat: &Conversation, pane: Pane) -> Option<String> {
    let room = chat.room.as_ref()?;
    if chat.inline_post().is_some() {
        return None;
    }
    let (pane, is_read, is_landed) = match pane {
        Pane::Timeline => {
            let is_read = room.messages.ready().is_some();
            ("room".to_owned(), is_read, room.landed)
        }
        Pane::Thread(root) => {
            let thread = room.threads.get(root);
            let is_read = (thread.as_ref()).is_some_and(|thread| thread.replies.ready().is_some());
            let is_landed = room.landed || thread.is_some_and(|thread| thread.has_newer);
            (root.to_string(), is_read, is_landed)
        }
    };
    let window = match (is_read, is_landed) {
        (false, _) => "unread",
        (true, true) => "landed",
        (true, false) => "newest",
    };
    let reader = chat.my_account().unwrap_or_default();
    let tag = (chat.filtered()).map_or("", |filter| filter.tag.as_str());
    let id = &room.id;
    Some(format!("{id}-{pane}-{window}-{reader}-{tag}"))
}

fn tells_it(chat: &Conversation, pane: Pane, message: &ChatMessage) -> bool {
    let thread = message.thread.filter(|_| pane == Pane::Timeline);
    let threads = chat.room.as_ref().map(|room| &room.threads);
    let is_told_by_its_thread =
        thread.is_some_and(|root| threads.is_some_and(|threads| threads.get(root).is_some()));
    !is_told_by_its_thread
}

fn news(chat: &Conversation, message: &ChatMessage) -> String {
    let said = chat.heard_of(message);
    let first = said.lines().find(|line| !line.trim().is_empty());
    words::said_by(&message.spoken, false, first.unwrap_or_default())
}

fn unsent(chat: &Conversation, messages: &[ChatMessage]) -> Option<Said> {
    let why = |message: &ChatMessage| {
        let post = pending_delivery(chat, message)?;
        match &post.stage {
            Stage::Failed(why) => Some(why.clone()),
            Stage::Lost => Some(words::MAY_BE_SENT.to_owned()),
            _ => None,
        }
    };
    let whys: Vec<String> = messages.iter().filter_map(why).collect();
    let last = whys.last()?;
    Some(Said::alert(words::unsent(whys.len(), last)))
}

impl Answering {
    fn told(&mut self, now: BTreeMap<String, String>) -> Option<Said> {
        let began = now
            .iter()
            .filter(|(mark, _)| !self.under_way.contains(*mark));
        let began: Vec<String> = began.map(|(_, name)| name.clone()).collect();
        if let Some((names, doing)) = words::answering_under(&began) {
            self.begun += 1;
            self.said = format!("{names} {doing}");
        }
        self.under_way = now.into_keys().collect();
        let stands = !self.under_way.is_empty();
        stands.then(|| Said::polite(self.said.clone()).numbered(self.begun))
    }
}

pub(crate) fn refused_here(chat: &Conversation) -> Option<String> {
    if !chat.notice.is_empty() {
        return Some(chat.notice.clone());
    }
    let session = chat.session_unread.as_deref();
    let session = session.map(words::unreadable_session);
    session.or_else(|| older_unread(chat))
}

pub(crate) fn older_unread(chat: &Conversation) -> Option<String> {
    let room = chat.room.as_ref()?;
    room.older_failed.as_deref().map(words::unreadable_room)
}

/// Why names could not be read, where there is a message to miss them: a room or thread that could not be read
/// says so itself.
pub(crate) fn names_unread(chat: &Conversation) -> Option<String> {
    let mut drawn = chat.drawn_panes().into_iter();
    let nothing_is_read = drawn.all(|pane| chat.unread(pane).is_some());
    let refusal = chat.accounts.refused().filter(|_| !nothing_is_read)?;
    Some(words::unreadable_names(&design::sentence(refusal)))
}

fn unanswered(chat: &Conversation, cx: &App) -> Option<String> {
    let drawn = chat.drawn_panes().into_iter();
    let told = drawn.flat_map(|pane| crate::standstill::told(chat, pane, cx));
    let said: Vec<String> = told.map(|told| told.said).collect();
    (!said.is_empty()).then(|| said.join(" "))
}

pub(crate) fn told_of_the_room(chat: &Conversation, cx: &App) -> Vec<Stateful<Div>> {
    let Some(room) = &chat.room else {
        return Vec::new();
    };
    let telling = &chat.telling;
    let tells = |told: &Told, what: &str, said| {
        told.tells(format!("chat-told-{what}-{}", room.id), said, cx)
    };
    let mut told = vec![
        tells(
            &telling.refused,
            "refused",
            refused_here(chat).map(Said::alert),
        ),
        tells(
            &telling.names,
            "names",
            names_unread(chat).map(Said::polite),
        ),
        tells(
            &telling.unanswered,
            "unanswered",
            unanswered(chat, cx).map(Said::polite),
        ),
    ];
    let is_behind_a_gallery = matches!(chat.enlarged, Some(Enlarged::Gallery(_)));
    if !is_behind_a_gallery {
        told.extend(told_of_the_files(chat, cx));
    }
    told
}

pub(crate) fn told_of_the_files(chat: &Conversation, cx: &App) -> Vec<Stateful<Div>> {
    let unplayed = chat.files().unplayed.clone();
    let unplayed = unplayed.map(|(number, why)| Said::alert(why).numbered(number));
    let telling = &chat.telling;
    vec![(telling.unplayed).tells_wherever("chat-told-unplayed", unplayed, cx)]
}

pub(crate) fn told_of_the_draft(draft: &Draft, key: &str, cx: &App) -> Vec<Stateful<Div>> {
    let refused = Some(&draft.note).filter(|note| !note.is_empty());
    let unsent = (draft.offers_what_was_not_sent()).then(|| words::UNSENT.to_owned());
    let files = || draft.attachments.iter().filter(|file| !file.sent);
    let not_up = files()
        .rev()
        .find_map(|file| Some(words::not_up(&file.original, file.failed()?)));
    let is_going_up = files().any(|file| file.landed().is_none() && file.failed().is_none());
    let up: Vec<&str> = files()
        .filter(|file| file.landed().is_some())
        .map(|file| file.original.as_str())
        .collect();
    let attached = words::files_attached(&up).filter(|_| !is_going_up);
    let saying = draft.saying.as_ref().map(|saying| &saying.stage);
    let saying = saying.and_then(|stage| match stage {
        crate::voice::Stage::Refused(refusal) => Some(Said::alert(refusal.why.clone())),
        crate::voice::Stage::Recording(_) => Some(Said::polite(words::IS_RECORDING)),
        crate::voice::Stage::Opening | crate::voice::Stage::Ending(_) => None,
    });
    let telling = &draft.telling;
    let tells = |told: &Told, what: &str, said| told.tells(format!("{key}/told-{what}"), said, cx);
    vec![
        tells(&telling.saying, "saying", saying),
        tells(
            &telling.refused,
            "refused",
            refused.cloned().map(Said::alert),
        ),
        tells(&telling.kept_back, "kept-back", unsent.map(Said::alert)),
        tells(&telling.not_up, "not-up", not_up.map(Said::alert)),
        tells(&telling.attached, "attached", attached.map(Said::polite)),
    ]
}

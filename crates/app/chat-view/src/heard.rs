//! What chat says to a person who does not see it: a room's row read as one line, and what came of
//! an act, a search or a typed name, told once.
use view::design::{Results, Said, Told};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{ChannelInfo, Chat, words};

/// What chat has told so far, and the result of the reader's last act.
#[derive(Default)]
pub(crate) struct Telling {
    pub(crate) results: Results,
    refused: Told,
    names: Told,
    started_again: Told,
    huddle: Told,
    searched: Told,
    matched: Told,
}

pub(crate) fn row(chat: &Chat, info: &ChannelInfo, name: String) -> String {
    let id = info.channel.id.as_str();
    let is_members_only = !chat_contract::is_direct(id) && info.channel.members_only();
    let unread = chat.unread_count(info);
    let said = [
        Some(name),
        unread.map(|count| words::unread(&count)),
        is_members_only.then(|| words::MEMBERS_ONLY.to_owned()),
        (chat.huddles.live.contains(id)).then(|| words::HUDDLE_LIVE.to_owned()),
    ];
    said.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Why names could not be read, where no room stands: a room's conversation reads the same names and says so
/// itself.
fn names_unread(chat: &Chat) -> Option<String> {
    let draws_a_room = chat.room.is_some() && !chat.inbox_open;
    let refusal = chat.accounts.refused().filter(|_| !draws_a_room)?;
    Some(words::unreadable_names(&design::sentence(refusal)))
}

pub(crate) fn told(chat: &Chat, place: &str, cx: &App) -> [Stateful<Div>; 6] {
    let telling = &chat.telling;
    let refused = match chat.notice.is_empty() {
        true => chat
            .session_unread
            .as_deref()
            .map(words::unreadable_session),
        false => Some(chat.notice.clone()),
    };
    let refused = refused.map(Said::alert);
    let names = names_unread(chat).map(Said::polite);
    let again = (chat.shared.started_again()).then(|| Said::polite(words::SETTINGS_STARTED_AGAIN));
    let huddle = (chat.huddles.room.is_some()).then(|| Said::polite(words::HUDDLE_LIVE));
    let at = |what: &str| format!("chat-told-{what}/{place}");
    let huddle_in = at(&format!("huddle/{}", chat.room_id()));
    [
        telling.results.told_in(at("results"), cx),
        telling.refused.tells(at("refused"), refused, cx),
        telling.names.tells(at("names"), names, cx),
        telling.started_again.tells(at("started-again"), again, cx),
        telling.huddle.tells(huddle_in, huddle, cx),
        telling.searched.tells(at("searched"), found(chat), cx),
    ]
}

fn found(chat: &Chat) -> Option<Said> {
    let Loadable::Ready(hits) = &chat.search.hits else {
        return None;
    };
    let is_asked = !chat.search.query.is_empty();
    let rooms = chat.found_rooms().len();
    let said = words::found(hits.rows.len(), rooms, &chat.search.query);
    is_asked.then(|| Said::polite(said))
}

pub(crate) fn matched(
    chat: &Chat,
    at: &'static str,
    said: Option<String>,
    cx: &App,
) -> Stateful<Div> {
    let at = format!("{at}/matched");
    (chat.telling.matched).tells(at, said.map(Said::polite), cx)
}

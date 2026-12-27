//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).
use chat_contract::ChannelRow;
use conversations_sealed::{Afar, PeerKeys};

use crate::choices::Choice;
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const DISMISS: &str = "Dismiss";
pub(crate) const UNNAMED_PLACE: &str = "Comments";

pub(crate) const SENT_ON_MARK: &str = "↗";
pub(crate) const SENT_ON: &str = "The other network took this message";
pub(crate) fn sent_on_to(network: &str) -> String {
    format!("{SENT_ON_MARK} {network}")
}
pub(crate) fn taken_by(network: &str) -> String {
    format!("{network} took this message")
}
pub(crate) const OWED_MARK: &str = "◷";
pub(crate) const OWED: &str = "Waiting for the other network to take this message";
pub(crate) const NOT_DELIVERED: &str = "Not delivered";
pub(crate) const NOT_DELIVERED_HINT: &str = "The other network did not take this message";
pub(crate) const SHOW_REASON: &str = "Show reason";
pub(crate) const HIDE_REASON: &str = "Hide reason";
pub(crate) const NAME: &str = "Name";
pub(crate) const RENAME: &str = "Rename";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const PEOPLE: &str = "People";
pub(crate) const NEW_CHANNEL: &str = "New channel";
pub(crate) const JOIN: &str = "Join";
pub(crate) const JOINED: &str = "Joined";
pub(crate) const LEAVE: &str = "Leave";
pub(crate) const LEAVE_CHANNEL: &str = "Leave channel";
pub(crate) const BROWSE_CHANNELS: &str = "Browse channels";
pub(crate) const FIND_CHANNEL: &str = "Find a channel";
pub(crate) const SEARCH_CHANNELS: &str = "Search channels";
pub(crate) const NO_CHANNEL_MATCHES: &str = "No open channel matches.";
pub(crate) const INVITE_PEOPLE: &str = "Invite people";
pub(crate) const DONE: &str = "Done";

pub(crate) fn reading(room: &str) -> String {
    format!("You’re reading #{room}. Join to keep it in your list; posting here joins you too.")
}

pub(crate) fn members(count: u64) -> String {
    view::design::plural(count, "member", "members")
}

pub(crate) fn has_joined(room: &str, joined: bool) -> String {
    match joined {
        true => format!("Joined {room}"),
        false => format!("Left {room}"),
    }
}

pub(crate) fn renamed(name: &str) -> String {
    format!("Renamed to {name}")
}

pub(crate) fn is_archived(archived: bool) -> &'static str {
    match archived {
        true => "Channel archived",
        false => "Channel unarchived",
    }
}

pub(crate) fn is_member(name: &str, member: bool) -> String {
    match member {
        true => format!("{name} added"),
        false => format!("{name} removed"),
    }
}

pub(crate) fn chosen(what: &str, choice: &str) -> String {
    format!("{what}: {choice}")
}

pub(crate) fn text_saved(what: &str, cleared: bool) -> String {
    match cleared {
        true => format!("{what} cleared"),
        false => format!("{what} saved"),
    }
}

pub(crate) fn invited(names: &[String]) -> String {
    format!("Invited: {}", names.join(", "))
}

pub(crate) fn first_match(name: &str, of: usize) -> String {
    format!("{name}, 1 of {of}")
}

pub(crate) fn matches(count: usize) -> String {
    view::design::plural(count as u64, "match", "matches")
}

pub(crate) fn found(messages: usize, rooms: usize, query: &str) -> String {
    let messages = view::design::plural(messages as u64, "message", "messages");
    match rooms {
        0 => format!("{messages} for “{query}”"),
        rooms => {
            let rooms = view::design::plural(rooms as u64, "room", "rooms");
            format!("{rooms} and {messages} for “{query}”")
        }
    }
}

pub(crate) const CHAT_SETTINGS: &str = "Chat settings";
pub(crate) const FOLD_LONG_MESSAGES: &str = "Fold long messages";
pub(crate) const FOLD_LONG_MESSAGES_ABOUT: &str = "Messages over ten lines of text show ten, with Show more. Pictures, files and quotes always show whole.";
pub(crate) const FULL_WIDTH_MESSAGES: &str = "Full-width messages (Beta)";
pub(crate) const FULL_WIDTH_MESSAGES_ABOUT: &str = "Words take the whole width, and yours stand in a box on the right. Off, each message stands beside its face.";
pub(crate) const FULL_WIDTH_MESSAGES_ABOUT_ON_DESKTOPS: &str = "Words take the whole width, and yours stand in a box on the right. A room’s name lists your rooms. Off, each message stands beside its face.";
pub(crate) const THREADS_BELOW: &str = "Open threads below their message";
pub(crate) const THREADS_BELOW_ABOUT: &str =
    "A thread unfolds under its message in the room. Off, it opens in a pane beside the room.";
pub(crate) const THREADS_BELOW_ABOUT_ON_PHONES: &str =
    "A thread unfolds under its message in the room. Off, it opens on a page of its own.";

pub(crate) const CHAT: &str = "Chat";
pub(crate) const CHANNELS: &str = "Channels";
pub(crate) const INBOX: &str = "Inbox";
pub(crate) const DIRECT_MESSAGES: &str = "Direct messages";
pub(crate) const NOT_IN_A_FOLDER: &str = "Not in a folder";
pub(crate) const YOUR_ROOMS: &str = "Your rooms";
// search's head over the rooms whose names match
pub(crate) const ROOMS: &str = "Rooms";
pub(crate) const LOADING_ROOMS: &str = "Reading the rooms";
pub(crate) const LOADING_CHANNELS: &str = "Reading the channels";
pub(crate) const SEARCH_MESSAGES: &str = "Search messages";
pub(crate) const SEARCHING: &str = "Searching";
pub(crate) const AGENT: &str = "Agent";

// someone answering in a room before they post: who, and what they say they are doing

// who is answering under a root, on its reply row in the channel

pub(crate) const FIND_SOMEONE: &str = "Find a person or agent";
pub(crate) const SEARCH_PEOPLE: &str = "Search by name or number";
pub(crate) const OPEN_PROFILE: &str = "Open profile";

pub(crate) fn profile_of(name: &str) -> String {
    format!("Profile of {name}")
}

pub(crate) const NO_ONE_MATCHES: &str = "Nobody matches that name or number";
pub(crate) const ALL_SIT_HERE: &str = "Everyone who matches is a member already";
pub(crate) const LOADING_PEOPLE: &str = "Reading the people";
pub(crate) const TO_JOIN: &str = "join a channel";
pub(crate) const TO_MESSAGE: &str = "message someone";
pub(crate) const TO_CREATE: &str = "create a channel";

pub(crate) const OPEN: &str = "Open";
pub(crate) const MEMBERS_ONLY: &str = "Members only";

/// A room's huddle control, the line under its name while one is live, and the mark beside a
/// room in the list holding one.
pub(crate) const HUDDLE: &str = "Huddle";
pub(crate) fn join_huddle(joined: u64) -> String {
    format!("Join huddle \u{b7} {joined}")
}
pub(crate) const RETURN_TO_HUDDLE: &str = "Return to huddle";
pub(crate) fn huddle_live(joined: u64) -> String {
    format!("A huddle is live \u{b7} {joined} in it")
}
pub(crate) fn in_this_huddle(joined: u64) -> String {
    format!("You're in this huddle \u{b7} {joined} in it")
}
pub(crate) fn in_this_thread(verb: &str) -> String {
    format!("{verb} in this thread")
}
pub(crate) const HUDDLE_LIVE: &str = "Huddle live";
pub(crate) const ARCHIVED: &str = "Archived";
pub(crate) const WHO_MAY_POST: &str = "Who may post";

pub(crate) fn policy(channel: &ChannelRow) -> &'static str {
    match (channel.archived, channel.members_only()) {
        (true, _) => ARCHIVED,
        (false, true) => MEMBERS_ONLY,
        (false, false) => OPEN,
    }
}

pub(crate) fn unfiled(problem: &str) -> String {
    format!("The room was made, but not put in the folders you typed. {problem}")
}

pub(crate) fn folder(name: &str) -> String {
    format!("{name} folder")
}

pub(crate) fn unread(count: &str) -> String {
    format!("{count} unread")
}

pub(crate) fn unread_rooms(count: usize) -> String {
    match count {
        1 => "1 unread room".to_owned(),
        count => format!("{count} unread rooms"),
    }
}

pub(crate) fn drops_your_rooms(room: &str) -> String {
    format!("{room}, your rooms")
}

pub(crate) const FEWER_ROOMS: &str = "Fewer rooms";

/// Never of one: the board shows a list that short whole.
pub(crate) fn all_rooms(count: usize) -> String {
    format!("All {count} rooms")
}

pub(crate) fn more_unread_rooms(count: usize) -> String {
    match count {
        1 => "1 more unread room".to_owned(),
        count => format!("{count} more unread rooms"),
    }
}

pub(crate) fn folder_described(unread: usize) -> Option<String> {
    (unread > 0).then(|| unread_rooms(unread))
}

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

pub(crate) const CHANNEL_DETAILS: &str = "Channel details";
pub(crate) const CONVERSATION_DETAILS: &str = "Conversation details";
pub(crate) const THREAD: &str = "Thread";

/// What the details of a room chat does not hold say: a direct room is made by its first message,
/// any other was only ever a link.
pub(crate) fn unheld(dm: bool) -> &'static str {
    match dm {
        true => "No messages here yet.",
        false => "There's nothing at this link.",
    }
}

pub(crate) const NO_SUCH_CHANNEL: &str = "This network has no channel at that address.";

pub(crate) fn unreadable_names(why: &str) -> String {
    format!("Couldn’t read who’s who, so people show without their names: {why}")
}

pub(crate) const IS_ARCHIVED: &str =
    "This channel is archived. It keeps its history and takes no new messages.";

pub(crate) const NEW_MESSAGE: &str = "New message";
pub(crate) const OPENING_DM: &str = "Opening the conversation";

pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const ROOM_ACTIONS: &str = "Room actions";
pub(crate) const LINK_COPIED: &str = "Link copied";

pub(crate) const MEMBERS: &str = "Members";
pub(crate) const NO_MEMBERS: &str = "No members added. An open channel needs none.";
pub(crate) const READING_MEMBERS: &str = "Reading the members";
pub(crate) const ARCHIVE_CHANNEL: &str = "Archive channel";
pub(crate) const UNARCHIVE_CHANNEL: &str = "Unarchive channel";
pub(crate) const UNARCHIVE: &str = "Unarchive";
pub(crate) const RENAME_CHANNEL: &str = "Rename channel";
pub(crate) const NAME_OR_NUMBER: &str = "Name or account number";
pub(crate) const RULES: &str = "Agent instructions";
pub(crate) const DESCRIPTION: &str = "Description";
pub(crate) const NO_DESCRIPTION: &str = "No description";
pub(crate) const DESCRIPTION_HINT: &str = "What this channel is for";
pub(crate) const INSTRUCTIONS_HINT: &str = "Guidance for agents, or a files path";
pub(crate) const INSTRUCTIONS_DELIVERY: &str =
    "Agents read a change before they next answer in this channel.";
pub(crate) const NO_RULES: &str = "No agent instructions";
pub(crate) const SET_RULES: &str = "Save instructions";
pub(crate) const SET_DESCRIPTION: &str = "Save description";
pub(crate) const HAS_RULES: &str = "Agent instructions";
pub(crate) const RULES_READING: &str = "Reading agent instructions";

pub(crate) fn rules_from(path: &str) -> String {
    format!("From {path}")
}
pub(crate) const NOTIFICATIONS: &str = "Notifications";
pub(crate) const NOTICES: &str = "About this room";
pub(crate) const READING_DETAILS: &str = "Reading the details";
pub(crate) const AGENTS_NOTICES: &str = "Your agents";
pub(crate) const ALL_AGENTS: &str = "All agents";
pub(crate) const ALL_AGENTS_HEAR: &str = "What your agents hear";
pub(crate) const MIXED: &str = "Mixed";

pub(crate) fn choice(choice: Choice, dm: bool) -> (&'static str, &'static str) {
    match choice {
        Choice::All => ("All", "Every new message, in every thread too"),
        Choice::Mentions if dm => ("On", "Every message"),
        Choice::Mentions => (
            "Mentions",
            "The default: @you, @channel, @here, @all and threads you're in",
        ),
        Choice::Off => ("Off", "Nothing from here"),
    }
}

pub(crate) fn managed_choice(choice: Choice) -> (&'static str, &'static str) {
    match choice {
        Choice::All => ("All", "Every new message, in every thread too"),
        Choice::Mentions => (
            "Mentions",
            "The default: mentions, @channel and threads it is in",
        ),
        Choice::Off => ("Off", "Nothing from here"),
    }
}

pub(crate) fn held_choice(label: &str, about: &str) -> String {
    format!("{label}, chosen, {about}")
}

pub(crate) fn managed_notices(name: &str) -> String {
    format!("What {name} hears")
}

pub(crate) const WIDGET: &str = "Widget";
pub(crate) const WIDGET_LOADING: &str = "Reading";
pub(crate) const WIDGET_EMPTY: &str = "Nothing to show.";
pub(crate) const WIDGET_NOT_TEXT: &str =
    "The widget’s file is not text: save the widget file as UTF-8 text";

pub(crate) fn widget_not_a_file(path: &str) -> String {
    format!("No widget file at {path}.")
}

pub(crate) fn widget_unreadable(why: &str) -> String {
    format!("The widget’s file doesn’t read: {why}")
}

pub(crate) fn widget_reply(why: &str) -> String {
    format!("The reply doesn’t read: {why}")
}

pub(crate) fn widget_asked(program: &str, why: &str) -> String {
    format!("Asking {program}: {why}")
}

pub(crate) fn widget_no_next(path: &str) -> String {
    format!(
        "there is no `{path}` to read the next page from: point the widget at the reply field containing the next cursor"
    )
}

pub(crate) fn widget_misfit(program: &str, why: &str) -> String {
    format!("The widget doesn’t fit {program}’s schema: {why}")
}

pub(crate) fn widget_rows_misfit(why: &str) -> String {
    format!("`rows` names no part of the reply: {why}")
}

pub(crate) fn widget_cursor_misfit(why: &str) -> String {
    format!("`cursor` is a path in the query, from the query’s own variant: {why}")
}

// the file a widget reads beside its source, not there
pub(crate) fn widget_no_text(path: &str) -> String {
    format!("Nothing at {path} yet.")
}

pub(crate) fn widget_not_a_list(path: &str) -> String {
    format!("`{path}` is not a list")
}

pub(crate) fn widget_nothing_at(path: &str) -> String {
    format!("there is nothing at `{path}`")
}

pub(crate) fn close_widget(title: &str) -> String {
    format!("Close {title}")
}

pub(crate) fn checked(item: &str, done: bool) -> String {
    match done {
        true => format!("{item}, done"),
        false => format!("{item}, not done"),
    }
}

pub(crate) const ALL: &str = "All";
pub(crate) const ROOM_FILTER: &str = "Room filter";

pub(crate) const SEAL_WAITS: &str = "🔒 This device hasn't joined this conversation yet. Send a message to join. Older messages open once a device of yours that has them is back.";

pub(crate) fn not_in_the_account(why: &str) -> String {
    format!(
        "🔒 This device couldn't join your sealed conversations. Sending a message tries again. {why}"
    )
}
pub(crate) const SETTINGS_STARTED_AGAIN: &str = "Your chat settings started again. No device of yours could open the old ones, so what only they held is gone.";
pub(crate) const SEALED_UNOPENED: &str = "🔒 This message doesn't open on this device";
pub(crate) const CANT_SEAL_YET: &str = "This app can't seal conversations yet: update it first";
pub(crate) const PEER_CANT_SEAL: &str = "The other person hasn't opened chat on a device that can seal yet. This conversation seals by itself once they do; your message waits here until then.";
pub(crate) const DEVICE_NOT_LIVE: &str = "This device's key isn't on the network yet. Your message waits here and goes sealed once it is.";
pub(crate) const SEAL_PENDING: &str = "🔓 Not sealed yet: this conversation seals by itself once you both have opened chat on a device that can seal. Nothing is sent until then.";
pub(crate) const NO_BLOCK: &str = "the network didn’t take it in time.";
pub(crate) const SEAL_NOT_LANDED: &str =
    "No block took this conversation's seal in time. Send again to seal it.";

pub(crate) fn not_sealed(agent: &str) -> String {
    format!(
        "Not encrypted. {agent} runs on the network, so anyone who reads the network can read this conversation, and {agent}'s model provider receives what {agent} reads."
    )
}

pub(crate) fn sealing_with(afar: &Afar) -> Option<String> {
    let network = &afar.network;
    Some(match &afar.keys {
        PeerKeys::Untaken => format!(
            "🔓 Not sealed yet: {network} runs a version that can't seal messages with other networks. Nothing is sent until it updates."
        ),
        PeerKeys::Closed => {
            format!("🔓 Not sealed: the link to {network} is closed, so nothing is sent.")
        }
        PeerKeys::Asked => format!(
            "🔓 Not sealed yet: waiting for {network} to answer. Nothing is sent until it does."
        ),
        PeerKeys::Held | PeerKeys::Unasked | PeerKeys::Refused(_) => return None,
    })
}

pub(crate) fn waits_for(afar: &Afar) -> String {
    let network = &afar.network;
    let until = match afar.keys {
        PeerKeys::Untaken => "updates",
        _ => "answers",
    };
    format!("Your message waits here and goes sealed once {network} {until}.")
}

pub(crate) fn link_closed(network: &str) -> String {
    format!("The link to {network} is closed, so nothing can be sent there.")
}

pub(crate) fn keys_refused(network: &str, why: &str) -> String {
    format!(
        "{network} gave no key to seal this message with, so it wasn't sent: {why}. Send it again to ask once more."
    )
}

pub(crate) const DONT_SEND: &str = "Don't send";
pub(crate) const STOPPED: &str = "You stopped it before it went";

pub(crate) fn press_not_to_send(why: &str) -> String {
    format!("{why} Press to stop it.")
}

pub(crate) const NEVER_SEALED: &str = "This is an agent, and a conversation with an agent isn't sealed, so your message wasn't sent. Send it again to send it unsealed.";
pub(crate) const SEALED_NO_FILES: &str = "Files can't be sent in a sealed conversation yet";
pub(crate) const SEALING: &str = "Sealing";
pub(crate) const SEAL_CHANNEL: &str = "Seal this channel";
pub(crate) const SEAL_CHANNEL_CAPTION: &str = "From then on only members' devices read its messages, and someone removed reads nothing new. It can't be undone, and sealed messages can't be edited or carry files.";
pub(crate) const SEALED_GROUP: &str = "🔒 Messages are sealed: only members' devices read them. The channel's name, description and rules stay public.";

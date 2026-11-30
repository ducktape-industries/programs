//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).
use chat::ChannelRow;

#[cfg(not(feature = "notifier"))]
use crate::notifier::Choice;
#[cfg(not(feature = "notifier"))]
use crate::session::Gate;
pub(crate) const SEND: &str = "Send";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const DELETE: &str = "Delete";
pub(crate) const DISMISS: &str = "Dismiss";
pub(crate) const RESTORE: &str = "Restore";
pub(crate) const EDITED: &str = "edited";

pub(crate) const APPROVE: &str = "Approve";
pub(crate) const DECLINE: &str = "Decline";
pub(crate) const DECLINED: &str = "Declined";
const APPROVED: &str = "Approved: ";
pub(crate) const POST_OUTCOME: &str = "Post the outcome";
pub(crate) const ARGUMENTS: &str = "Arguments";
pub(crate) const PROGRAM: &str = "Program";
pub(crate) const READING_PROPOSAL: &str = "Reading the proposed op…";
pub(crate) const PROPOSAL_ABSENT: &str = "The proposal's file is not in files.";
pub(crate) const PROPOSAL_NOT_TEXT: &str = "The proposal's file does not read as text.";

pub(crate) fn proposal_not_json(why: &str) -> String {
    format!("The proposal is not {{program, op, why}} JSON: {why}")
}

pub(crate) fn proposed_op(program: &str, op: &str) -> String {
    format!("{op} on {program}")
}

pub(crate) fn fact_label(label: &str) -> String {
    format!("{label}:")
}

pub(crate) fn named_account(name: &str, number: u64) -> String {
    format!("{name} (#{number})")
}

pub(crate) fn bytes_of(len: u64, preview: &str) -> String {
    format!("{len} bytes: {preview}")
}

pub(crate) fn signed_as(name: &str, account: u64) -> String {
    format!("Signed as you ({name}, #{account})")
}

pub(crate) fn proposed_by(name: &str) -> String {
    format!("Proposed by {name}")
}

pub(crate) fn outcome_unposted(said: &str, why: &str) -> String {
    format!("Sent, but its outcome did not post ({why}): {said}")
}

pub(crate) fn answers_unread(why: &str) -> String {
    format!("Who answered is not read: {why}")
}

pub(crate) fn approved_applied(frame: &str) -> String {
    format!("{APPROVED}applied (frame {frame})")
}

pub(crate) fn approved_refused(why: &str) -> String {
    format!("{APPROVED}refused: {why}")
}

pub(crate) fn approved_in_doubt(frame: &str) -> String {
    format!("{APPROVED}sent, no answer yet (frame {frame})")
}

pub(crate) fn is_outcome(line: &str) -> bool {
    line == DECLINED || line.starts_with(APPROVED)
}

pub(crate) fn delivery(delivery: &chat::PeerDelivery) -> String {
    match delivery {
        chat::PeerDelivery::Owed => "on its way to the other network".into(),
        chat::PeerDelivery::Delivered => "delivered".into(),
        chat::PeerDelivery::Refused(refusal) => format!("not delivered: {}", refusal.sentence),
    }
}
pub(crate) const NAME: &str = "Name";
pub(crate) const RENAME: &str = "Rename";
pub(crate) const PEOPLE: &str = "People";
pub(crate) const NEW_CHANNEL: &str = "New channel";
pub(crate) const JOIN: &str = "Join";
pub(crate) const JOINED: &str = "Joined";
pub(crate) const LEAVE_CHANNEL: &str = "Leave channel";
pub(crate) const BROWSE_CHANNELS: &str = "Browse channels";
pub(crate) const FIND_CHANNEL: &str = "Find a channel";
pub(crate) const SEARCH_CHANNELS: &str = "Search channels";
pub(crate) const NO_CHANNEL_MATCHES: &str = "No open channel matches.";
pub(crate) const INVITE_PEOPLE: &str = "Invite people";
pub(crate) const INVITE_AND_SEND: &str = "Invite and send";
pub(crate) const SEND_WITHOUT_INVITING: &str = "Send without inviting";
pub(crate) const DONE: &str = "Done";

pub(crate) fn reading(room: &str) -> String {
    format!("You’re reading #{room}. Join to keep it in your list; posting here joins you too.")
}

pub(crate) fn not_in_room(names: &str, room: &str) -> String {
    format!("Not in #{room}: {names}. Invite them? The mention reaches them either way.")
}

pub(crate) fn members(count: u64) -> String {
    view::design::plural(count, "member", "members")
}

pub(crate) const TODAY: &str = "Today";
pub(crate) const YESTERDAY: &str = "Yesterday";
pub(crate) const NOTICE_MARK: &str = "●";
pub(crate) const COPY_CODE: &str = "Copy code";
pub(crate) const CHAT_SETTINGS: &str = "Chat settings";
pub(crate) const FOLD_LONG_MESSAGES: &str = "Fold long messages";
pub(crate) const FOLD_LONG_MESSAGES_ABOUT: &str = "Messages over ten lines of text show ten, with Show more. Pictures, files and quotes always show whole.";
pub(crate) const THREADS_BELOW: &str = "Open threads below their message";
pub(crate) const THREADS_BELOW_ABOUT: &str =
    "A thread unfolds under its message in the room. Off, it opens in a pane beside the room.";
pub(crate) const RESIZE_THREAD: &str = "Resize the thread";
pub(crate) const NOTICE_FOR: &str = "for";

pub(crate) const CHAT: &str = "Chat";
pub(crate) const CHANNELS: &str = "Channels";
pub(crate) const INBOX: &str = "Inbox";
pub(crate) const DIRECT_MESSAGES: &str = "Direct messages";
// search's head over the rooms whose names match
pub(crate) const ROOMS: &str = "Rooms";
pub(crate) const LOADING_ROOMS: &str = "Loading rooms…";
pub(crate) const LOADING_CHANNELS: &str = "Loading channels…";
pub(crate) const SEARCH_MESSAGES: &str = "Search messages";
pub(crate) const MORE_RESULTS: &str = "More results";
pub(crate) const AGENT: &str = "Agent";

// someone answering in a room before they post: who, and what they say they are doing
pub(crate) const ANSWERING: &str = "is answering…";

pub(crate) fn answering(name: &str) -> String {
    format!("{name} {ANSWERING}")
}

// who is answering under a root, on its reply row in the channel
pub(crate) fn answering_under(names: &[String]) -> Option<String> {
    match names {
        [] => None,
        [name] => Some(answering(name)),
        [names @ .., last] => Some(format!("{} and {last} are answering…", names.join(", "))),
    }
}

pub(crate) fn doing(what: &str) -> String {
    format!("{what}…")
}

pub(crate) fn busy(name: &str, height: u64) -> String {
    format!("{name} is answering here since block {height}")
}

pub(crate) fn since(height: u64) -> String {
    format!("since block {height}")
}

pub(crate) const BREAK: &str = "Break";

pub(crate) const FIND_SOMEONE: &str = "Find a person or agent";
pub(crate) const SEARCH_PEOPLE: &str = "Search by name or number";
pub(crate) const NO_ONE_MATCHES: &str = "Nobody matches that name or number";
pub(crate) const LOADING_PEOPLE: &str = "Loading people…";
pub(crate) const DM_NEEDS_ACCOUNT: &str = "Create an account to message someone";
pub(crate) const CREATE_NEEDS_ACCOUNT: &str = "Create an account to create a channel";

pub(crate) const OPEN: &str = "Open";
pub(crate) const MEMBERS_ONLY: &str = "Members only";

/// A room's huddle control, the line under its name while one is live, and the mark beside a
/// room in the list holding one.
pub(crate) const HUDDLE: &str = "Huddle";
pub(crate) fn join_huddle(joined: u64) -> String {
    format!("Join huddle \u{b7} {joined}")
}
pub(crate) fn huddle_live(joined: u64) -> String {
    format!("A huddle is live \u{b7} {joined} in it")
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

pub(crate) fn folder(name: &str) -> String {
    format!("{name} folder")
}

pub(crate) fn unread_rooms(count: usize) -> String {
    match count {
        1 => "1 unread room".to_owned(),
        count => format!("{count} unread rooms"),
    }
}

pub(crate) fn folder_described(members_only: bool, unread: usize) -> Option<String> {
    match (members_only, unread) {
        (false, 0) => None,
        (false, unread) => Some(unread_rooms(unread)),
        (true, 0) => Some(MEMBERS_ONLY.to_owned()),
        (true, unread) => Some(format!("{MEMBERS_ONLY}, {}", unread_rooms(unread))),
    }
}

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

pub(crate) const CHANNEL_DETAILS: &str = "Channel details";
pub(crate) const CONVERSATION_DETAILS: &str = "Conversation details";
pub(crate) const THREAD: &str = "Thread";
pub(crate) const LOADING_MESSAGES: &str = "Loading messages…";
pub(crate) const LOADING_THREAD: &str = "Loading the thread…";
pub(crate) const LOADING_OLDER: &str = "Loading older messages…";
pub(crate) const NO_REPLIES: &str = "No replies yet";

pub(crate) fn unreadable_room(why: &str) -> String {
    format!("Couldn’t read this room: {why}")
}

pub(crate) fn unreadable_names(why: &str) -> String {
    format!("Couldn’t read who’s who, so people show as account numbers: {why}")
}

pub(crate) const MESSAGE_DELETED: &str = "Message deleted";

#[cfg(not(feature = "notifier"))]
pub(crate) fn gate(gate: Gate) -> &'static str {
    match gate {
        Gate::Archived => {
            "This channel is archived. It keeps its history and takes no new messages."
        }
        Gate::NotMember => {
            "This channel is members-only and your key is not on its roster. Ask a member to add your key from Channel details."
        }
        Gate::NoAccount => {
            "To send messages, create or join an account in Account. You can read this channel without an account."
        }
        Gate::Locked => {
            "This device's key is locked. Unlock it to send messages. You can read this channel meanwhile."
        }
    }
}

pub(crate) fn open_in(program: &str) -> String {
    format!("Open in {program}")
}

pub(crate) fn open_thread(replies: &str) -> String {
    format!("Open thread, {replies}")
}

pub(crate) const NEW_MESSAGE: &str = "New message";
pub(crate) const REPLY: &str = "Reply";
pub(crate) const EDITED_MESSAGE: &str = "Edited message";
pub(crate) const UNSENT: &str = "An earlier message wasn’t sent";
pub(crate) const OPENING_DM: &str = "Opening the conversation";

pub(crate) const MESSAGE_ACTIONS: &str = "Message actions";
pub(crate) const WHO_REACTED: &str = "Who reacted";

pub(crate) fn open(name: &str) -> String {
    format!("Open {name}")
}
pub(crate) const ADD_REACTION: &str = "Add reaction";
pub(crate) const SAVE_MESSAGE: &str = "Save message";
pub(crate) const REMOVE_FROM_SAVED: &str = "Remove from saved";
pub(crate) const SAVED: &str = "Saved";
pub(crate) const ADD_EMOJI: &str = "Add emoji";
pub(crate) const CUSTOM_EMOJI: &str = "Custom";
pub(crate) const NO_CUSTOM_EMOJI: &str = "No custom emoji yet";
pub(crate) const SEALED_CUSTOM_EMOJI: &str = "A sealed room takes standard emoji only";
pub(crate) const EMOJI_NAME: &str = "Emoji name";
pub(crate) const NOT_A_PICTURE: &str = "That file is not a picture";
pub(crate) const REPLY_IN_THREAD: &str = "Reply in thread";
pub(crate) const ALSO_TO_CHANNEL: &str = "Also send to channel";
pub(crate) const IN_A_THREAD: &str = "Replied in a thread";
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const OPEN_SEPARATELY: &str = "Open separately";
pub(crate) const UNFOLD_LINK: &str = "Show it here";
pub(crate) const FOLD_LINK: &str = "Hide it";
pub(crate) const HIDE_THREAD: &str = "Hide thread";
pub(crate) const LINK_PREVIEW: &str = "Link preview";
pub(crate) const PREVIEW_READING: &str = "Reading the preview…";
pub(crate) const MOVE_UP: &str = "Move up";
pub(crate) const MOVE_DOWN: &str = "Move down";
pub(crate) const EDIT_MESSAGE: &str = "Edit message";
pub(crate) const DELETE_MESSAGE: &str = "Delete message";
pub(crate) const DELETE_QUESTION: &str = "Delete this message?";
pub(crate) const MESSAGE_LINK: &str = "message link";
pub(crate) const COPY_TEXT: &str = "Copy text";
pub(crate) const COPY_IMAGE: &str = "Copy image";
pub(crate) const COPIED_IMAGE: &str = "Copied image";
pub(crate) const MESSAGE_TEXT: &str = "message text";
pub(crate) const ROOM_ACTIONS: &str = "Room actions";
pub(crate) const ROOM_LINK: &str = "room link";
pub(crate) const EMOJI_CATEGORIES: &str = "Emoji categories";
pub(crate) const RECENT_EMOJI: &str = "Recent";
pub(crate) const SEARCH_EMOJI: &str = "Search emoji";
pub(crate) const SKIN_TONE: &str = "Skin tone";
pub(crate) const FIND_EMOJI: &str = "Find an emoji to react with";
pub(crate) const SKIN_TONES: [&str; 6] = [
    "No skin tone",
    "Light skin tone",
    "Medium-light skin tone",
    "Medium skin tone",
    "Medium-dark skin tone",
    "Dark skin tone",
];
pub(crate) const EMOJI: &str = "Emoji";

pub(crate) fn matches_for(count: usize, query: &str) -> String {
    match count {
        1 => format!("1 match for “{query}”"),
        count => format!("{count} matches for “{query}”"),
    }
}

pub(crate) fn no_emoji_matches(query: &str) -> String {
    format!("No emoji matches “{query}”")
}

pub(crate) fn add_named(name: &str) -> String {
    format!("Add :{name}: as custom emoji")
}

pub(crate) fn react_with(emoji: &str) -> String {
    format!("React with {emoji}")
}

pub(crate) const MEMBERS: &str = "Members";
pub(crate) const NO_MEMBERS: &str = "No members added. An open channel needs none.";
pub(crate) const ARCHIVE_CHANNEL: &str = "Archive channel";
pub(crate) const UNARCHIVE_CHANNEL: &str = "Unarchive channel";
pub(crate) const UNARCHIVE: &str = "Unarchive";
pub(crate) const UNLOCK: &str = "Unlock";
pub(crate) const RENAME_CHANNEL: &str = "Rename channel";
pub(crate) const ACCOUNT_NUMBER: &str = "Account number";
pub(crate) const RULES: &str = "Agent instructions";
pub(crate) const DESCRIPTION: &str = "Description";
pub(crate) const NO_DESCRIPTION: &str = "No description";
pub(crate) const DESCRIPTION_HINT: &str = "What this channel is for";
pub(crate) const INSTRUCTIONS_HINT: &str = "Guidance for agents, or a files path";
pub(crate) const INSTRUCTIONS_DELIVERY: &str =
    "Agents receive changes before their next eligible message from this channel.";
pub(crate) const NO_RULES: &str = "No agent instructions";
pub(crate) const SET_RULES: &str = "Save instructions";
pub(crate) const CLEAR_RULES: &str = "Clear instructions";
pub(crate) const HAS_RULES: &str = "Agent instructions";
pub(crate) const RULES_READING: &str = "Reading agent instructions…";
pub(crate) const RULES_FILES: &str = "files' live heads, for the room's rules";

pub(crate) fn rules_from(path: &str) -> String {
    format!("From {path}")
}
pub(crate) const NOTIFICATIONS: &str = "Notifications";
pub(crate) const AGENTS_NOTICES: &str = "Your agents";
pub(crate) const ALL_AGENTS: &str = "All agents";
pub(crate) const ALL_AGENTS_HEAR: &str = "What your agents hear";
pub(crate) const MIXED: &str = "Mixed";

#[cfg(not(feature = "notifier"))]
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

#[cfg(not(feature = "notifier"))]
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

#[cfg(not(feature = "notifier"))]
pub(crate) fn managed_notices(name: &str) -> String {
    format!("What {name} hears")
}

pub(crate) const ATTACH: &str = "Attach files";
pub(crate) const SAVE: &str = "Save";
pub(crate) const DETAILS: &str = "Details";
pub(crate) const SHOW_LESS: &str = "Show less";

fn lines(count: usize) -> String {
    match count {
        1 => "1 line".to_owned(),
        count => format!("{count} lines"),
    }
}

pub(crate) fn show_all_lines(count: usize) -> String {
    format!("Show all {}", lines(count))
}

pub(crate) fn snippet(count: usize, bytes: u64) -> String {
    format!("{} · {}", lines(count), size(bytes))
}

pub(crate) fn snippet_cut(count: usize, bytes: u64) -> String {
    format!(
        "The first {} of {}: Save for the whole file",
        lines(count),
        size(bytes)
    )
}

pub(crate) const PLAY: &str = "Play";
pub(crate) const STOP: &str = "Stop";
pub(crate) const PLAYING: &str = "Playing…";
pub(crate) const PAUSE: &str = "Pause";
pub(crate) const VIDEO_UNSUPPORTED: &str =
    "This device doesn't play videos here yet: Save it to watch it.";
pub(crate) const VIDEO_FAILED: &str = "The video didn't play.";
pub(crate) const OPEN_IN_FILES: &str = "Open in Files";
pub(crate) const UPLOADING: &str = "Uploading…";
pub(crate) const PUT_CLOSED: &str = "The upload stopped before the network held the file";
pub(crate) const NOT_THERE: &str = "The file isn’t there";
pub(crate) const FILE_READING: &str = "Reading…";
pub(crate) const OPENING: &str = "Opening…";
pub(crate) const FILE_FAILED: &str = "Couldn’t read the file";
pub(crate) const FILE_MISSING: &str = "Missing from files";
pub(crate) const NOT_LANDED: &str =
    "No block took the upload in time: remove it and attach it again";
pub(crate) const FILES_MOVED: &str = "files blocks, for the pictures not there yet";

pub(crate) fn uploading((sent, all): (u64, u64)) -> String {
    let percent = match all {
        0 => 100,
        all => sent.min(all) * 100 / all,
    };
    format!("Uploading {percent}%")
}

pub(crate) fn remove_file(name: &str) -> String {
    format!("Remove {name}")
}

pub(crate) fn attached(name: &str) -> String {
    format!("Attach {name} to a chat message")
}

pub(crate) fn unattached(name: &str) -> String {
    format!("Take {name} out of a chat draft")
}

pub(crate) fn not_up(name: &str, why: &str) -> String {
    format!("{name} didn’t upload: {why}")
}

pub(crate) fn waiting_for(names: &[&str]) -> String {
    match names {
        [names @ .., last] if !names.is_empty() => {
            format!("Waiting for {} and {last} to upload", names.join(", "))
        }
        names => format!("Waiting for {} to upload", names.join("")),
    }
}

pub(crate) fn not_up_because(why: &str, path: &str) -> String {
    why.replace(path, "this file")
}

pub(crate) fn link_sized(status: u16, content_type: Option<&str>, total: Option<u64>) -> String {
    let kind = content_type.unwrap_or("Unknown type");
    let answered = (200..300).contains(&status);
    match (answered, total) {
        (true, Some(total)) => format!("{kind} · {}", size(total)),
        (true, None) => kind.to_owned(),
        (false, _) => format!("The link answered {status}"),
    }
}

pub(crate) fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    match bytes {
        1 => "1 byte".to_owned(),
        bytes if bytes < KB => format!("{bytes} bytes"),
        bytes if bytes < MB => format!("{:.1} KB", bytes as f64 / KB as f64),
        bytes => format!("{:.1} MB", bytes as f64 / MB as f64),
    }
}

pub(crate) const WIDGET: &str = "Widget";
pub(crate) const WIDGET_LOADING: &str = "Loading…";
pub(crate) const WIDGET_EMPTY: &str = "Nothing to show.";
pub(crate) const WIDGET_NOT_TEXT: &str =
    "The widget’s file is not text: save the widget file as UTF-8 text";

pub(crate) fn widget_heads(program: &str) -> String {
    format!("{program}'s live heads for a widget")
}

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

pub(crate) fn widget_code_unread(program: &str, why: &str) -> String {
    format!("Reading {program}’s code: {why}")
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

pub(crate) fn widget_no_program(program: &str) -> String {
    format!("This network runs no program called {program}.")
}

pub(crate) fn widget_no_code(program: &str) -> String {
    format!("This node doesn’t hold {program}’s code.")
}

pub(crate) fn widget_no_schema(program: &str) -> String {
    format!(
        "{program}’s code carries no schema, so a widget can’t read it: rebuild the program with its schema before using it in a widget"
    )
}

pub(crate) fn widget_bad_schema(program: &str) -> String {
    format!("{program}’s schema doesn’t read.")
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

pub(crate) fn no_tagged(tag: &str) -> String {
    format!("No #{tag} posts yet")
}

pub(crate) fn program_burst(
    program: &str,
    count: usize,
    failures: usize,
    expanded: bool,
) -> String {
    if expanded {
        return "Hide messages".into();
    }
    let failed = match failures {
        0 => String::new(),
        count => format!(" · {count} failed"),
    };
    format!("{program} · {count} messages{failed}")
}

pub(crate) const PREVIOUS_IMAGE: &str = "Previous image";
pub(crate) const NEXT_IMAGE: &str = "Next image";
pub(crate) const CLOSE_GALLERY: &str = "Close gallery";

pub(crate) const SEALED_LOCK: &str = "🔒 End-to-end: only the members' devices hold the key. A member can still share what they read.";
pub(crate) const SEAL_WAITING: &str = "🔒 Waiting for a key: open this chat on a device that's already in it, another of yours or another member's, and this one joins.";
pub(crate) const SEALED_UNOPENED: &str = "🔒 This message doesn't open on this device";
pub(crate) const CANT_SEAL_YET: &str = "This app can't seal conversations yet: update it first";
pub(crate) const PEER_CANT_SEAL: &str = "The other person hasn't opened chat on a device that can seal yet. This conversation seals by itself once they do; your message waits here until then.";
pub(crate) const DEVICE_NOT_LIVE: &str = "This device's key isn't on the network yet. Your message waits here and goes sealed once it is.";
pub(crate) const SEAL_PENDING: &str = "🔓 Not sealed yet: this conversation seals by itself once you both have opened chat on a device that can seal. Nothing is sent until then.";
pub(crate) const SEAL_NOT_LANDED: &str =
    "No block took this conversation's seal in time. Send again to seal it.";

pub(crate) fn not_sealed(agent: &str) -> String {
    format!(
        "Not encrypted. {agent} runs on the network, so anyone who reads the network can read this conversation, and {agent}'s model provider receives what {agent} reads."
    )
}
pub(crate) const SEALED_NO_EDIT: &str = "Sealed messages can't be edited";
pub(crate) const SEALED_NO_FILES: &str = "Files can't be sent in a sealed conversation yet";
pub(crate) const SEALING: &str = "Sealing";
pub(crate) const SEAL_CHANNEL: &str = "Seal this channel";
pub(crate) const SEAL_CHANNEL_CAPTION: &str = "From then on only members' devices read its messages, and someone removed reads nothing new. It can't be undone, and sealed messages can't be edited or carry files.";
pub(crate) const SEALED_GROUP: &str = "🔒 Messages are sealed: only members' devices read them. The channel's name, description and rules stay public.";

pub(crate) fn joined(by: Option<&str>) -> String {
    match by {
        Some(by) => format!("joined the channel, added by {by}"),
        None => "joined the channel".to_owned(),
    }
}

pub(crate) const ARMOR_FOR: &str = "Armor for…";
pub(crate) const ARMOR_SEND: &str = "Armor and send";
pub(crate) const ARMOR_WHAT: &str = "What to send";
pub(crate) const ARMOR_WHAT_HINT: &str = "A key, a password, a note";
pub(crate) const ARMOR_HOW: &str = "It's sealed with age to each person's device keys and yours. Only they open it; anyone can copy the armor.";
pub(crate) const ARMOR_READING: &str = "Reading device keys…";
pub(crate) const ARMOR_NO_ONE: &str = "No one else here can be picked.";
pub(crate) const ARMOR_NO_KEY: &str = "No device key yet";
pub(crate) const ARMOR_MISSING: &str = "Someone you picked has no device key now.";
pub(crate) const ARMOR_OPEN: &str = "Open";
pub(crate) const ARMOR_HIDE: &str = "Hide";
pub(crate) const ARMOR_COPY: &str = "Copy armor";
pub(crate) const ARMOR_COPY_TEXT: &str = "Copy";
pub(crate) const ARMOR_COPIED: &str = "armor";
pub(crate) const ARMOR_COPIED_TEXT: &str = "text";
pub(crate) const ARMOR_ELSEWHERE: &str = "It isn't sealed to this device.";
pub(crate) const ARMOR_UNREAD: &str = "This armor doesn't read as an age file.";
pub(crate) const ARMOR_THEIRS: &str = "Only they can open it.";
pub(crate) const ARMOR_YOU: &str = "you";

pub(crate) fn armored_for(names: &str) -> String {
    format!("Armored for {names}")
}

pub(crate) fn armor_devices(n: usize) -> String {
    match n {
        1 => "1 device".to_owned(),
        n => format!("{n} devices"),
    }
}

pub(crate) const EXIT_READING: &str = "Reading the exit";
pub(crate) const EXIT_UNPUBLISHED: &str = "Not published yet";
pub(crate) const EXIT_UNREADABLE: &str = "The exit's file doesn't read";
pub(crate) const EXIT_PUBLISH: &str = "Publish device key";
pub(crate) const EXIT_NO_KEY: &str = "The exit admits a device by its key. Publish this device's key, and the exit lets it in on the next block.";
pub(crate) const EXIT_WAITING: &str =
    "This device's key is live. The exit hasn't listed it yet; this page updates when it does.";
pub(crate) const EXIT_WAITING_BADGE: &str = "Waiting";
pub(crate) const EXIT_READY_BADGE: &str = "Ready";
pub(crate) const EXIT_COPY: &str = "Copy sing-box profile";
pub(crate) const EXIT_COPIED: &str = "Profile copied";
pub(crate) const EXIT_HOW: &str = "Paste it into sing-box as a new profile. It goes out by REALITY or Hysteria2, whichever answers faster. The address is opened on this device only and leaves it only through the clipboard.";

pub(crate) fn exit_title(name: &str) -> String {
    format!("Exit · {name}")
}

pub(crate) fn exit_of(owner: &str) -> String {
    format!("{owner}'s exit")
}

pub(crate) fn exit_unpublished(owner: &str) -> String {
    format!("{owner}'s exit hasn't published where to reach it yet.")
}

pub(crate) fn exit_not_in_group(owner: &str) -> String {
    format!("You aren't in the group {owner}'s exit admits. Ask {owner} to add you.")
}

pub(crate) fn exit_admitted(owner: &str) -> String {
    format!("{owner}'s exit · this device is admitted")
}

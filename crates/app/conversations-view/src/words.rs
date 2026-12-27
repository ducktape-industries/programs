//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).

use view::design;

use view::nobody::Nobody;

use crate::session::Gate;
pub(crate) const UNFINISHED: &str = "Unfinished work linked in this thread";
pub(crate) const UNFOLD_UNFINISHED: &str = "Show all unfinished work";
pub(crate) const FOLD_UNFINISHED: &str = "Show only the first";
pub(crate) const UNDER_WAY: &str = "Under way here";
pub(crate) const THIS_MESSAGE: &str = "This message";
pub(crate) const SEND: &str = "Send";
pub(crate) const SAVE: &str = "Save";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const DISMISS: &str = "Dismiss";
pub(crate) const RESTORE: &str = "Restore";
pub(crate) const QUOTED: &str = "Quoted message";
pub(crate) const QUOTED_IS_GONE: &str = "Quoted message · unavailable";
pub(crate) const UNNAMED_PLACE: &str = "Comments";
pub(crate) const UNNAMED_ROOM: &str = "a room";
pub(crate) const EDITED: &str = "edited";
pub(crate) const NEW_MESSAGES: &str = "New messages";
pub(crate) const LATEST: &str = "Latest";
pub(crate) const SHOWS_ITS_ACTIONS: &str = "Enter shows a message’s actions";
pub(crate) const SENT: &str = "Sent";
const AGENT: &str = "agent";

/// What the way to the newest message shows, and its name: how many are `new` below the reader.
pub(crate) fn latest(new: usize) -> [String; 2] {
    if new == 0 {
        return [LATEST.into(), LATEST.into()];
    }
    let said = design::plural(new as u64, "new message", "new messages");
    [format!("{new} new"), format!("Go to {said}")]
}

pub(crate) fn said_by(author: &str, is_agent: bool, said: &str) -> String {
    match is_agent {
        true => format!("{author}, {AGENT}: {said}"),
        false => format!("{author}: {said}"),
    }
}

pub(crate) fn file_heard(file: &conversations_contract::message::Attachment) -> String {
    use view::file_preview::{Preview, Shows, of_type};
    let name = &file.name;
    match of_type(&file.content_type, name, Shows { svg: true }) {
        Preview::Sound if name == crate::voice::NAME => VOICE.to_owned(),
        Preview::Picture => format!("Picture {name}"),
        Preview::Video => format!("Video {name}"),
        Preview::Sound => format!("Sound {name}"),
        _ => format!("File {name}"),
    }
}

pub(crate) fn reactions(reactions: &[conversations_contract::Reaction]) -> Option<String> {
    let each = reactions.iter().map(|reaction| {
        let yours = match reaction.reacted_by_me {
            true => " with yours",
            false => "",
        };
        format!("{} {}{yours}", reaction.count, reaction.emoji)
    });
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| format!("Reactions: {}", each.join(", ")))
}

pub(crate) fn replies_heard(replies: &str, is_unread: bool) -> String {
    match is_unread {
        true => format!("{replies}, unread"),
        false => replies.to_owned(),
    }
}

pub(crate) fn unsent(count: usize, why: &str) -> String {
    match count {
        1 => not_sent(why),
        count => format!("{count} messages not sent: {why}"),
    }
}

pub(crate) fn files_attached(names: &[&str]) -> Option<String> {
    match names {
        [] => None,
        [name] => Some(format!("{name} attached")),
        names => Some(format!("{} files attached", names.len())),
    }
}

pub(crate) fn typing(name: &str) -> String {
    format!("{name} is {TYPING}")
}

pub(crate) const APPROVE: &str = "Approve";
pub(crate) const DECLINE: &str = "Decline";
pub(crate) const DECLINED: &str = "Declined";
const APPROVED: &str = "Approved: ";
pub(crate) const POST_OUTCOME: &str = "Post the outcome";
pub(crate) const ARGUMENTS: &str = "Arguments";
pub(crate) const PROGRAM: &str = "Program";
pub(crate) const READING_PROPOSAL: &str = "Reading the proposed op";
pub(crate) const PROPOSAL_ABSENT: &str = "The proposal's file is not in files.";
pub(crate) const PROPOSAL_NOT_TEXT: &str = "The proposal's file does not read as text.";
pub(crate) const PROPOSAL_NO_PROGRAM: &str = "The proposal names no program and no role.";

pub(crate) fn and_others(count: u64, more: bool) -> String {
    match (count, more) {
        (0, _) => "more".to_owned(),
        (_, true) => format!("{count}+"),
        (_, false) => format!("+{count}"),
    }
}

pub(crate) fn asked_ago(ago: &str) -> String {
    asked(&format!("{ago} ago"))
}

pub(crate) fn asked(when: &str) -> String {
    format!("asked {when}")
}

pub(crate) fn as_vote(role: &str) -> String {
    format!("Sent as the validators' vote for the {role} role")
}

pub(crate) fn role_unbound(role: &str) -> String {
    format!("No program fills the {role} role on this network.")
}

pub(crate) fn role_fills(role: &str, program: &str) -> String {
    format!("The {role} role is filled by {program}, not the program the proposal names.")
}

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

pub(crate) fn approved_vote(result: &str, frame: &str) -> String {
    format!("{APPROVED}{result} (frame {frame})")
}

fn carried_in(frame: Option<&str>) -> String {
    frame.map_or_else(String::new, |frame| format!(" (frame {frame})"))
}

pub(crate) fn approved_applied(frame: Option<&str>) -> String {
    format!("{APPROVED}applied{}", carried_in(frame))
}

pub(crate) fn approved_refused(why: &str) -> String {
    format!("{APPROVED}refused: {why}")
}

pub(crate) fn approved_in_doubt(frame: Option<&str>) -> String {
    format!("{APPROVED}sent, no answer yet{}", carried_in(frame))
}

pub(crate) fn is_outcome(line: &str) -> bool {
    line == DECLINED || line.starts_with(APPROVED)
}

pub(crate) const TODAY: &str = "Today";
pub(crate) const STARTED_AGAIN: &str = "Started again";
pub(crate) const STARTED_AGAIN_CAPTION: &str =
    "Closed messages above open once a device of yours that had them is back.";
pub(crate) const YESTERDAY: &str = "Yesterday";
pub(crate) const NOTICE_MARK: &str = "●";
pub(crate) const COPY_CODE: &str = "Copy code";
pub(crate) const COPIED_CODE: &str = "Code copied";
pub(crate) const RESIZE_THREAD: &str = "Resize the thread";
pub(crate) const NOTICE_FOR: &str = "for";

pub(crate) const CHAT: &str = "Chat";

// someone answering in a room before they post: who, and what they say they are doing
pub(crate) const ANSWERING: &str = "is answering";
pub(crate) const TYPING: &str = "typing";

pub(crate) fn answering(name: &str) -> String {
    format!("{name} {ANSWERING}")
}

// who is answering under a root, on its reply row in the channel
pub(crate) fn answering_under(names: &[String]) -> Option<(String, &'static str)> {
    match names {
        [] => None,
        [name] => Some((name.clone(), "is answering")),
        [names @ .., last] => Some((format!("{} and {last}", names.join(", ")), "are answering")),
    }
}

pub(crate) fn busy(name: Option<&str>, height: Option<u64>) -> String {
    match (name, height) {
        (Some(name), Some(height)) => format!("{name} is answering here since block {height}"),
        (Some(name), None) => answering(name),
        (None, Some(height)) => format!("since block {height}"),
        (None, None) => "Answering here".to_owned(),
    }
}

pub(crate) const BREAK: &str = "Break";

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

pub(crate) const THREAD: &str = "Thread";
pub(crate) const LOADING_MESSAGES: &str = "Reading messages";
pub(crate) const LOADING_THREAD: &str = "Reading the thread";
pub(crate) const LOADING_OLDER: &str = "Reading older messages";
pub(crate) const SHOW_OLDER: &str = "Show older messages";
pub(crate) const SHOW_OLDER_REPLIES: &str = "Show older replies";
pub(crate) const NO_REPLIES: &str = "No replies yet";
pub(crate) const NO_MESSAGES: &str = "No messages yet";
pub(crate) const SAY_THE_FIRST_THING: &str = "Say the first thing.";
pub(crate) const NOTHING_SAID: &str = "Nobody has said anything here.";

pub(crate) fn no_tagged(tag: &str) -> String {
    format!("No #{tag} posts yet")
}

pub(crate) fn unreadable_room(why: &str) -> String {
    format!("Couldn’t read this room: {why}")
}

pub(crate) fn unreadable_thread(why: &str) -> String {
    format!("Couldn’t read this thread: {why}")
}

pub(crate) fn unreadable_names(why: &str) -> String {
    format!("Couldn’t read who’s who, so people show without their names: {why}")
}

pub(crate) const MESSAGE_DELETED: &str = "Message deleted";

pub(crate) const NO_CONVERSATION: &str = "No conversation";

pub(crate) const OPEN_A_CONVERSATION: &str = "Open a conversation's link to read it here.";

pub(crate) fn gate(gate: &Gate) -> String {
    let said = match gate {
        Gate::Closed => "This conversation takes no new messages. It keeps its history.",
        Gate::Sealed => SEALED_UNHEARD,
        Gate::Nobody(Nobody::NoAccount) => {
            "To send messages, create or join an account in Account. You can read this channel without an account."
        }
        Gate::Nobody(Nobody::Locked) => {
            "This device's key is locked. Unlock it to send messages. You can read this channel meanwhile."
        }
        Gate::Nobody(Nobody::KeyFailed(why)) => {
            return format!(
                "This device's key could not be opened: {why}. You can read this channel meanwhile."
            );
        }
        Gate::Opening => "",
    };
    said.to_owned()
}

pub(crate) fn open_in(program: &str) -> String {
    format!("Open in {program}")
}

pub(crate) fn open_thread(replies: &str) -> String {
    format!("{OPEN_THREAD}, {replies}")
}

pub(crate) fn with_unread_replies(name: &str) -> String {
    format!("{name}, unread replies")
}

pub(crate) const NEW_MESSAGE: &str = "New message";
pub(crate) const REPLY: &str = "Reply";
pub(crate) const EDITED_MESSAGE: &str = "Edited message";
pub(crate) const UNSENT: &str = "An earlier message wasn’t sent";

pub(crate) const MESSAGE_ACTIONS: &str = "Message actions";
pub(crate) const CLOSE_ACTIONS: &str = "Close message actions";
pub(crate) const WHO_REACTED: &str = "Who reacted";

pub(crate) fn who_chose(named: &[String], others: u64) -> String {
    let named = named.join(", ");
    match others {
        0 => named,
        _ if named.is_empty() => String::new(),
        others => format!("{named} and {others} more"),
    }
}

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
pub(crate) const NO_PICTURE: &str = "The picture could not be read";
pub(crate) const REPLY_IN_THREAD: &str = "Reply in thread";
pub(crate) const ALSO_TO_CHANNEL: &str = "Share to channel";
pub(crate) const IN_A_THREAD: &str = "Replied in a thread";
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const OPEN_SEPARATELY: &str = "Open separately";
pub(crate) const HIDE: &str = "Hide";
pub(crate) const OPEN_THREAD: &str = "Open thread";
pub(crate) const HIDE_THREAD: &str = "Hide thread";

pub(crate) fn replies(count: u64) -> String {
    match count {
        0 => THREAD.to_owned(),
        count => design::plural(count, "reply", "replies"),
    }
}

pub(crate) fn hide_replies(count: u64) -> String {
    match count {
        0 => HIDE_THREAD.to_owned(),
        count => format!("{HIDE} {}", replies(count)),
    }
}
pub(crate) const EDIT_MESSAGE: &str = "Edit message";
pub(crate) const DELETE_MESSAGE: &str = "Delete message";
pub(crate) const SLIDE_TO_DELETE: &str = "Slide to delete";
pub(crate) const DELETING: &str = "Deleting";
pub(crate) const DELETE_QUESTION: &str = "Delete this message?";
pub(crate) const DELETE_LEAVES: &str = "It leaves the room for everyone.";
pub(crate) const DELETE_ASKED: &str = "Delete this message? It leaves the room for everyone.";
pub(crate) const MESSAGE_LINK: &str = "message link";

pub(crate) fn copied(what: &str) -> String {
    format!("Copied {what}")
}

pub(crate) const COPY: &str = "Copy";
pub(crate) const WRITTEN_COPIED: &str = "What you wrote is copied";
pub(crate) const COPY_TEXT: &str = "Copy text";
pub(crate) const COPY_QUOTE: &str = "Copy quote";
pub(crate) const QUOTE: &str = "Quote";
pub(crate) const QUOTE_MESSAGE: &str = "Quote message";
pub(crate) const EDIT: &str = "Edit";
pub(crate) const MORE: &str = "More";
pub(crate) const COPY_IMAGE: &str = "Copy image";
pub(crate) const IMAGE: &str = "image";
pub(crate) const MESSAGE_TEXT: &str = "message text";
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

pub(crate) const NO_EMOJI_MATCHES: &str = "No emoji matches";

pub(crate) fn emoji_matching(count: usize) -> String {
    match count {
        0 => NO_EMOJI_MATCHES.to_owned(),
        count => design::plural(count as u64, "match", "matches"),
    }
}

pub(crate) fn add_named(name: &str) -> String {
    format!("Add :{name}: as custom emoji")
}

pub(crate) fn react_with(emoji: &str) -> String {
    format!("React with {emoji}")
}

pub(crate) const ATTACH: &str = "Attach files";
pub(crate) const FROM_THIS_DEVICE: &str = "From this device";
pub(crate) const ALREADY_HERE: &str = "Already in this conversation";
pub(crate) const NO_FILES_HERE: &str = "No files here yet";
pub(crate) const DOWNLOAD: &str = "Download";
pub(crate) const DOWNLOADED: &str = "Downloaded";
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
        "The first {} of {}: Download for the whole file",
        lines(count),
        size(bytes)
    )
}

pub(crate) const PLAY: &str = "Play";
pub(crate) const STOP: &str = "Stop";
pub(crate) const PLAYING: &str = "Playing";
pub(crate) const PAUSE: &str = "Pause";
pub(crate) const VOICE: &str = "Voice message";
pub(crate) const SAY_A_VOICE: &str = "Record a voice message";
pub(crate) const RECORDING: &str = "Recording a voice message";
pub(crate) const IS_RECORDING: &str = "Recording";
pub(crate) const KEEP_VOICE: &str = "Stop and keep it";
pub(crate) const DISCARD_VOICE: &str = "Discard the voice message";
pub(crate) const AWAITING_MICROPHONE: &str = "Waiting for the microphone";
pub(crate) const MICROPHONE_OFF: &str = "The microphone is off for this app.";
pub(crate) const MICROPHONE_BUSY: &str = "Another app is using the microphone.";
pub(crate) const NO_MICROPHONE: &str = "No microphone is connected.";
pub(crate) const MICROPHONE_GONE: &str = "The microphone was disconnected.";
pub(crate) const MICROPHONE_FAILED: &str = "The microphone did not start.";
pub(crate) const OPEN_SETTINGS: &str = "Open settings";
pub(crate) const NOTHING_HEARD: &str = "Nothing was recorded.";
pub(crate) const VOICE_FAILED: &str = "This sound can’t be played here.";
pub(crate) const VOICE_LOST: &str = "The recording is gone. Record it again.";
pub(crate) const WRITE_DOWN: &str = "Write down the words";
pub(crate) const WRITING_DOWN: &str = "Writing down the words";
pub(crate) const NO_WORDS: &str = "No words in it";
pub(crate) const NOT_WRITTEN_DOWN: &str = "The words could not be written down.";

pub(crate) fn lasted(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn lasts(ms: u64) -> String {
    lasted(ms.next_multiple_of(1000))
}
pub(crate) const VIDEO_UNSUPPORTED: &str =
    "This device doesn't play videos here yet: Download it to watch it.";
pub(crate) const VIDEO_FAILED: &str = "The video didn't play.";
pub(crate) const OPEN_IN_FILES: &str = "Open in Files";
pub(crate) const UPLOADING: &str = "Uploading";
pub(crate) const PUT_CLOSED: &str = "The upload stopped before the network held the file";
pub(crate) const NOT_THERE: &str = "The file isn’t there";
/// Drawn while a pick is open, which covers it, and after that until the files are on this device: a
/// photo may still have to come from the cloud.
pub(crate) const GETTING_PICKED: &str = "Getting what you picked";
pub(crate) const FILE_READING: &str = "Reading";
pub(crate) const OPENING: &str = "Opening";
pub(crate) const OPENING_THE_THREAD: &str = "Opening the thread";
pub(crate) const FILE_FAILED: &str = "Couldn’t read the file";
pub(crate) const FILE_MISSING: &str = "Missing from files";
pub(crate) const NOT_LANDED: &str =
    "No block took the upload in time: remove it and attach it again";

pub(crate) fn does_to(does: &str, name: &str) -> String {
    format!("{does} {name}")
}

pub(crate) fn with_state(name: &str, state: Option<&str>) -> String {
    match state {
        Some(state) => format!("{name}, {state}"),
        None => name.to_owned(),
    }
}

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

pub(crate) fn attach_files_again(files: usize) -> String {
    match files {
        1 => "Attach again".to_owned(),
        files => format!("Attach {files} files again"),
    }
}

pub(crate) fn attached(name: &str) -> String {
    format!("Attach {name} to a chat message")
}

pub(crate) fn refused_beside(refused: &conversations_contract::Refused) -> String {
    let names: Vec<&str> = (refused.files.iter())
        .map(|path| path.rsplit('/').next().unwrap_or(path))
        .collect();
    match names.is_empty() {
        true => format!("No one was told of this message: {}", refused.why),
        false => format!("{} is still in Files: {}", names.join(", "), refused.why),
    }
}

pub(crate) fn unattached(name: &str) -> String {
    format!("Take {name} out of a chat draft")
}

pub(crate) fn not_up(name: &str, why: &str) -> String {
    format!("{name} didn’t upload: {why}")
}

pub(crate) fn not_up_because(why: &str, path: &str) -> String {
    why.replace(path, "this file")
}

pub(crate) const SENDING: &str = "Sending";
pub(crate) const SENT_ENCRYPTED: &str = "Sent · Encrypted";
pub(crate) const ENCRYPTED: &str = "Encrypted";
pub(crate) const ENCRYPTION: &str = "Encryption details";
pub(crate) const DOES_NOT_OPEN: &str = "🔒 This message doesn't open on this device";
pub(crate) const YOU_WROTE: &str = "You wrote";
pub(crate) const ENCRYPTED_MESSAGE: &str = "Encrypted message";
pub(crate) const ENCRYPTED_NOT_FOUND: &str = "Encrypted message not found.";
pub(crate) const LOADING_ENCRYPTED: &str = "Loading encrypted message";
pub(crate) const PUBLIC_KEYS: &str = "Public keys in this conversation";

pub(crate) fn public_key_of(who: &str) -> String {
    format!("public key of {who}")
}

pub(crate) fn wrote(author: &str) -> String {
    format!("{author} wrote")
}

pub(crate) fn opens_the_card_of(spoken: &str) -> String {
    format!("Open {spoken}’s card")
}

pub(crate) const ATTACHING: &str = "Attaching files";
pub(crate) const CHECKING: &str = "Checking it went through";
pub(crate) const NOT_SENT: &str = "Not sent";
pub(crate) const NOT_CONFIRMED: &str = "Not confirmed";
pub(crate) const MAY_BE_SENT: &str =
    "Nothing can say whether this post went out. Sending it again never posts it twice.";
pub(crate) const NEVER_TWICE: &str = "Sending it again never posts it twice.";
pub(crate) const SEND_AGAIN: &str = "Send again";
pub(crate) const DISCARD: &str = "Discard";
pub(crate) const PICK_AGAIN: &str = "Choose the file again.";
pub(crate) const STOPPED_BEFORE_SENDING: &str = "Sending stopped before the post went out.";
pub(crate) const ATTACHED_SEND_AGAIN: &str = "The files are attached. Send it again.";
pub(crate) const ACCOUNT_CHANGED: &str = "The account changed before the post went out.";
pub(crate) const NOT_REGISTERED: &str = "The post wasn’t registered in time.";

pub(crate) fn not_sent(why: &str) -> String {
    format!("Not sent: {why}")
}

pub(crate) fn attach_again(name: &str) -> String {
    format!("Attach {name} again")
}

pub(crate) fn pick_file(name: &str) -> String {
    format!("Choose {name}.")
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

pub(crate) fn agents_burst(names: &[String], count: usize) -> String {
    let messages = design::plural(count as u64, "message", "messages");
    format!("{}, {messages}", design::listed(names))
}

pub(crate) const PREVIOUS_FILE: &str = "Previous";
pub(crate) const NEXT_FILE: &str = "Next";
pub(crate) const ZOOM_IN: &str = "Zoom in (+)";
pub(crate) const ZOOM_OUT: &str = "Zoom out (-)";
pub(crate) const FIT: &str = "Fit";
pub(crate) const CLOSE_GALLERY: &str = "Close gallery";
pub(crate) fn of_files(at: usize, files: usize) -> String {
    format!("{at} of {files}")
}

pub(crate) const FILE_SHOWN: &str = "File shown";

pub(crate) fn zoomed(factor: f32) -> String {
    format!("Zoom {:.0}%", factor * 100.)
}

pub(crate) fn not_drawn(name: &str) -> String {
    format!("{name} can't be shown here. Download it to open it elsewhere.")
}

pub(crate) fn downloaded(name: &str) -> String {
    format!("{DOWNLOADED} {name}")
}

pub(crate) const SEALED_NO_FILES: &str = "Files can't be sent in a sealed conversation yet";

pub(crate) const HANDED_UNSENT: &str =
    "This message wasn't sent: what sends this conversation's posts didn't answer. Try again.";

pub(crate) const SEALED_UNHEARD: &str =
    "This conversation is sealed, and this view writes no sealed message.";
pub(crate) const SEAL_UNREAD: &str =
    "Couldn't check whether this conversation is sealed, so nothing was sent. Try again.";
pub(crate) const SEALED_NO_EDIT: &str = "Sealed messages can't be edited";

pub(crate) fn joined(by: Option<&str>) -> String {
    match by {
        Some(by) => format!("joined the channel, added by {by}"),
        None => "joined the channel".to_owned(),
    }
}

pub(crate) const REPORTS: &str = "Reports";
pub(crate) const READING_REPORTS: &str = "Reading the reports";
pub(crate) const NO_REPORTS: &str = "No reports";
pub(crate) const NEW: &str = "New";
pub(crate) const SETTLED: &str = "Settled";
pub(crate) const OPEN_MESSAGE: &str = "Open message";
pub(crate) const DELETE_THIS_MESSAGE: &str = "Delete this message?";
pub(crate) const REPORTED_DELETED: &str = "The message is deleted.";
pub(crate) const REPORTED_IS_DELETED: &str = "Message deleted";
pub(crate) const MARK_SETTLED: &str = "Mark settled";
pub(crate) const WHAT_SETTLING_DOES: &str = "Settling it clears the notice for everyone.";

pub(crate) fn no_reports(network: &str) -> String {
    format!("What people report on {network} shows here, and you are told when it does.")
}

pub(crate) fn report_heard(title: &str, stands: &str, by: &str, ago: &str) -> String {
    format!("{title}, {stands}, {by}, {ago}")
}

pub(crate) fn as_reported(by: &str) -> String {
    format!("As it stood when {by} reported it")
}

pub(crate) fn note_of(by: &str) -> String {
    format!("{by}’s note")
}

pub(crate) fn reported(by: &str, ago: &str, place: Option<&str>) -> String {
    let place = place.map_or_else(String::new, |place| format!(" · in {place}"));
    format!("Reported by {by} · {ago}{place}")
}

pub(crate) fn settled(by: &str, ago: &str) -> String {
    format!("Settled by {by} · {ago}")
}

pub(crate) fn what_the_delete_does(network: &str, name: &str) -> String {
    format!(
        "You run {network}, so this takes {name}’s message down for everyone. Its place in the room stays."
    )
}

pub(crate) const WRITING: &str = "Writing";
pub(crate) const WAITING: &str = "Waiting";
pub(crate) const STOPPED: &str = "Stopped";
pub(crate) const MODEL_DID_NOT_ANSWER: &str = "The model did not answer.";
pub(crate) const TRY_AGAIN: &str = "Try again";

pub(crate) fn working_since(time: u64) -> String {
    format!("Working since {}", design::clock(time))
}

pub(crate) fn waiting(hold: &str) -> String {
    format!("{WAITING} {hold}")
}

pub(crate) fn more_made(count: usize) -> String {
    format!("Show {count} more")
}

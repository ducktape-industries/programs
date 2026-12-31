//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).

use view::design;
use view::nobody::Nobody;
use view::prelude::*;
use view::sentence;

use crate::session::Gate;
pub(crate) const UNFINISHED: Words = crate::sentences::unfinished_work_linked_in_this;
pub(crate) const UNFOLD_UNFINISHED: Words = crate::sentences::show_all_unfinished_work;
pub(crate) const FOLD_UNFINISHED: Words = crate::sentences::show_only_first;
pub(crate) const UNDER_WAY: Words = crate::sentences::under_way_here;
pub(crate) const THIS_MESSAGE: Words = crate::sentences::this_message;
pub(crate) const SEND: Words = crate::sentences::send;
pub(crate) const SAVE: Words = crate::sentences::save;
pub(crate) const CANCEL: Words = crate::sentences::cancel;
pub(crate) const DISMISS: Words = crate::sentences::dismiss;
pub(crate) const RESTORE: Words = crate::sentences::restore;
pub(crate) const QUOTE_MARK: Words = Words::as_is("Quoted message");
pub(crate) const QUOTED: Words = crate::sentences::quoted_message;
pub(crate) const QUOTED_IS_GONE: Words = crate::sentences::quoted_message_unavailable;
pub(crate) const UNNAMED_PLACE: Words = crate::sentences::comments;
pub(crate) const UNNAMED_ROOM: Words = crate::sentences::room;
pub(crate) const EDITED: Words = crate::sentences::edited;
pub(crate) const EVERYONE_CAN_READ_THIS: Words = crate::sentences::everyone_can_read_this;
pub(crate) const NEW_MESSAGES: Words = crate::sentences::new_messages;
pub(crate) const LATEST: Words = crate::sentences::latest;
pub(crate) const SHOWS_ITS_ACTIONS: Words = crate::sentences::enter_shows_messages_actions;
pub(crate) const SENT: Words = crate::sentences::sent;
pub(crate) const AGENT: Words = crate::sentences::agent;

/// What the way to the newest message shows, and its name: how many are `new` below the reader.
pub(crate) fn latest(new: usize) -> [String; 2] {
    if new == 0 {
        return [LATEST.into(), LATEST.into()];
    }
    [say!(new_count, new), say!(go_to_new_messages, new)]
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
        Preview::Picture => say!(picture_name, name),
        Preview::Video => say!(video_name, name),
        Preview::Sound => say!(sound_name, name),
        _ => say!(file_name, name),
    }
}

pub(crate) fn reactions(reactions: &[conversations_contract::Reaction]) -> Option<String> {
    let each = reactions.iter().map(|reaction| {
        let (count, emoji) = (reaction.count, &reaction.emoji);
        match reaction.reacted_by_me {
            true => say!(count_emoji_with_yours, count, emoji),
            false => format!("{count} {emoji}"),
        }
    });
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| say!(reactions_each, each = each.join(", ")))
}

pub(crate) fn replies_heard(replies: &str, is_unread: bool) -> String {
    match is_unread {
        true => say!(replies_unread, replies),
        false => replies.to_owned(),
    }
}

pub(crate) fn unsent(count: usize, why: &str) -> String {
    match count {
        1 => not_sent(why),
        count => say!(count_messages_not_sent_why, count, why),
    }
}

pub(crate) fn files_attached(names: &[&str]) -> Option<String> {
    match names {
        [] => None,
        [name] => Some(say!(name_attached, name)),
        names => Some(say!(names_files_attached, names = names.len())),
    }
}

pub(crate) fn typing(name: &str) -> String {
    say!(name_is_typing, name)
}

pub(crate) const APPROVE: Words = crate::sentences::approve;
pub(crate) const DECLINE: Words = crate::sentences::decline;
pub(crate) const DECLINED: Words = Words::as_is("Declined");
const APPROVED: Words = Words::as_is("Approved: ");
const APPLIED: Words = Words::as_is("applied");
const REFUSED: Words = Words::as_is("refused");
const UNANSWERED: Words = Words::as_is("sent, no answer yet");
const FRAME: Words = Words::as_is("frame");
pub(crate) const POST_OUTCOME: Words = crate::sentences::post_outcome;
pub(crate) const ARGUMENTS: Words = crate::sentences::arguments;
pub(crate) const PROGRAM: Words = crate::sentences::program;
pub(crate) const READING_PROPOSAL: Words = crate::sentences::reading_proposed_op;
pub(crate) const PROPOSAL_ABSENT: Words = crate::sentences::proposals_file_is_not_in;
pub(crate) const PROPOSAL_NOT_TEXT: Words = crate::sentences::proposals_file_does_not_read;
pub(crate) const PROPOSAL_NO_PROGRAM: Words = crate::sentences::proposal_names_no_program_and;

pub(crate) fn and_others(count: u64, more: bool) -> String {
    match (count, more) {
        (0, _) => say!(more_in_text).to_owned(),
        (_, true) => format!("{count}+"),
        (_, false) => format!("+{count}"),
    }
}

pub(crate) fn asked_ago(ago: &str) -> String {
    say!(asked_ago_ago, ago)
}

pub(crate) fn asked(when: &str) -> String {
    say!(asked_when, when)
}

pub(crate) fn as_vote(role: &str) -> String {
    say!(sent_as_validators_vote_for, role)
}

pub(crate) fn role_unbound(role: &str) -> String {
    say!(no_program_fills_role_role, role)
}

pub(crate) fn role_fills(role: &str, program: &str) -> String {
    say!(role_role_is_filled_by, role, program)
}

pub(crate) fn proposal_not_json(why: &str) -> String {
    say!(proposal_is_not_program_op, why)
}

pub(crate) fn proposed_op(program: &str, op: &str) -> String {
    say!(op_on_program, op, program)
}

pub(crate) fn fact_label(label: &str) -> String {
    format!("{label}:")
}

pub(crate) fn named_account(name: &str, number: u64) -> String {
    format!("{name} (#{number})")
}

pub(crate) fn signed_as(name: &str, account: u64) -> String {
    say!(signed_as_you_name_account, name, account)
}

pub(crate) fn proposed_by(name: &str) -> String {
    say!(proposed_by_name, name)
}

pub(crate) fn outcome_unposted(said: &str, why: &str) -> String {
    say!(sent_but_its_outcome_did, why, said = said)
}

pub(crate) fn answers_unread(why: &str) -> String {
    say!(who_answered_is_not_read, why)
}

pub(crate) fn approved_vote(result: &str, frame: &str) -> String {
    format!("{APPROVED}{result} ({FRAME} {frame})")
}

fn carried_in(frame: Option<&str>) -> String {
    frame.map_or_else(String::new, |frame| format!(" ({FRAME} {frame})"))
}

pub(crate) fn approved_applied(frame: Option<&str>) -> String {
    format!("{APPROVED}{APPLIED}{}", carried_in(frame))
}

pub(crate) fn approved_refused(refusal: &Error) -> String {
    let why = sentence::in_english(|| design::sentence(refusal));
    format!("{APPROVED}{REFUSED}: {why}")
}

pub(crate) fn approved_in_doubt(frame: Option<&str>) -> String {
    format!("{APPROVED}{UNANSWERED}{}", carried_in(frame))
}

pub(crate) fn is_outcome(line: &str) -> bool {
    line == DECLINED.said() || line.starts_with(APPROVED.said())
}

pub(crate) const TODAY: Words = crate::sentences::today;
pub(crate) const SEALED_FROM_HERE: Words = crate::sentences::sealed_from_here_on;
pub(crate) const SEALED_FROM_HERE_CAPTION: Words =
    crate::sentences::what_stands_above_stays_readable;
pub(crate) const STARTED_AGAIN: Words = crate::sentences::started_again;
pub(crate) const STARTED_AGAIN_CAPTION: Words = crate::sentences::closed_messages_above_open_once;
pub(crate) const YESTERDAY: Words = crate::sentences::yesterday;
pub(crate) const NOTICE_MARK: &str = "●";
pub(crate) const COPY_CODE: Words = crate::sentences::copy_code;
pub(crate) const COPIED_CODE: Words = crate::sentences::code_copied;
pub(crate) const RESIZE_THREAD: Words = crate::sentences::resize_thread;
pub(crate) const NOTICE_FOR: Words = crate::sentences::for_;

pub(crate) fn notice_status(
    status: conversations_contract::message::Status,
) -> Option<&'static str> {
    use conversations_contract::message::Status;
    match status {
        Status::Note => None,
        Status::Running => Some(say!(notice_running)),
        Status::Passed => Some(say!(notice_passed)),
        Status::Failed => Some(say!(notice_failed)),
    }
}

pub(crate) const CHAT: Words = crate::sentences::chat;

// someone answering in a room before they post: who, and what they say they are doing
pub(crate) const ANSWERING: Words = crate::sentences::is_answering;
pub(crate) const TYPING: Words = crate::sentences::typing;

pub(crate) fn answering(name: &str) -> String {
    format!("{name} {ANSWERING}")
}

// who is answering under a root, on its reply row in the channel
pub(crate) fn answering_under(names: &[String]) -> Option<(String, &'static str)> {
    match names {
        [] => None,
        [name] => Some((name.clone(), say!(is_answering))),
        [names @ .., last] => Some((
            say!(names_and_last, names = names.join(", "), last),
            say!(are_answering),
        )),
    }
}

pub(crate) fn busy(name: Option<&str>) -> String {
    match name {
        Some(name) => answering(name),
        None => say!(answering_here).to_owned(),
    }
}

pub(crate) const BREAK: Words = crate::sentences::break_;

pub(crate) fn account(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) const THREAD: Words = crate::sentences::thread;
pub(crate) const LOADING_MESSAGES: Words = crate::sentences::reading_messages;
pub(crate) const LOADING_THREAD: Words = crate::sentences::reading_thread;
pub(crate) const READING_REPLIES: Words = crate::sentences::reading_replies;
pub(crate) const LOADING_OLDER: Words = crate::sentences::reading_older_messages;
pub(crate) const SHOW_OLDER: Words = crate::sentences::show_older_messages;
pub(crate) const SHOW_OLDER_REPLIES: Words = crate::sentences::show_older_replies;
pub(crate) const NO_REPLIES: Words = crate::sentences::no_replies_yet;
pub(crate) const NO_MESSAGES: Words = crate::sentences::no_messages_yet;
pub(crate) const SAY_THE_FIRST_THING: Words = crate::sentences::say_first_thing;
pub(crate) const NOTHING_SAID: Words = crate::sentences::nobody_has_said_anything_here;

pub(crate) fn no_tagged(tag: &str) -> String {
    say!(no_tag_posts_yet, tag)
}

pub(crate) fn unreadable_room(why: &str) -> String {
    say!(couldnt_read_this_room_why, why)
}

pub(crate) fn unreadable_thread(why: &str) -> String {
    say!(couldnt_read_this_thread_why, why)
}

pub(crate) fn unreadable_session(why: &str) -> String {
    say!(couldnt_read_session_why, why)
}

pub(crate) fn unreadable_names(why: &str) -> String {
    say!(couldnt_read_whos_who_so, why)
}

pub(crate) const MESSAGE_DELETED: Words = crate::sentences::message_deleted;

pub(crate) const NO_CONVERSATION: Words = crate::sentences::no_conversation;

pub(crate) const OPEN_A_CONVERSATION: Words = crate::sentences::open_conversations_link_to_read;

pub(crate) fn gate(gate: &Gate) -> String {
    let said = match gate {
        Gate::Closed => say!(this_conversation_takes_no_new),
        Gate::Sealed => SEALED_UNHEARD.said(),
        Gate::NoThreads => say!(sealed_conversation_with_agent_has),
        Gate::Nobody(Nobody::NoAccount) => {
            say!(to_send_messages_create_or)
        }
        Gate::Nobody(Nobody::Locked) => {
            say!(this_devices_key_is_locked)
        }
        Gate::Nobody(Nobody::KeyFailed(why)) => {
            return say!(this_devices_key_could_not, why);
        }
        Gate::Opening | Gate::Nobody(Nobody::ReadsOnly) => "",
    };
    said.to_owned()
}

pub(crate) fn open_in(program: &str) -> String {
    say!(open_in_program, program)
}

pub(crate) fn open_thread(replies: &str) -> String {
    format!("{OPEN_THREAD}, {replies}")
}

pub(crate) fn with_unread_replies(name: &str) -> String {
    say!(name_unread_replies, name)
}

pub(crate) const NEW_MESSAGE: Words = crate::sentences::new_message;
pub(crate) const REPLY: Words = crate::sentences::reply;
pub(crate) const EDITED_MESSAGE: Words = crate::sentences::edited_message;
pub(crate) const UNSENT: Words = crate::sentences::earlier_message_wasnt_sent;

pub(crate) const MESSAGE_ACTIONS: Words = crate::sentences::message_actions;
pub(crate) const CLOSE_ACTIONS: Words = crate::sentences::close_message_actions;
pub(crate) const WHO_REACTED: Words = crate::sentences::who_reacted;

pub(crate) fn who_chose(named: &[String], others: u64) -> String {
    let named = named.join(", ");
    match others {
        0 => named,
        _ if named.is_empty() => String::new(),
        others => say!(named_and_others_more, named, others),
    }
}

pub(crate) fn open(name: &str) -> String {
    say!(open_name, name)
}
pub(crate) const ADD_REACTION: Words = crate::sentences::add_reaction;
pub(crate) const SAVE_MESSAGE: Words = crate::sentences::save_message;
pub(crate) const REMOVE_FROM_SAVED: Words = crate::sentences::remove_from_saved;
pub(crate) const REMOVED_FROM_SAVED: Words = crate::sentences::removed_from_saved;
pub(crate) const UNDO: Words = crate::sentences::undo;
pub(crate) const SAVED_MESSAGES: Words = crate::sentences::saved_messages;
pub(crate) const SAVED_ACTIONS: Words = crate::sentences::saved_message_actions;
pub(crate) const LOADING_SAVED: Words = crate::sentences::reading_what_you_saved;
pub(crate) const NOTHING_SAVED: Words = crate::sentences::nothing_saved;
pub(crate) const NOTHING_SAVED_DETAIL: Words = crate::sentences::save_message_from_its_menu;
pub(crate) const WHAT_YOU_SAVED: Words = crate::sentences::what_you_saved;
pub(crate) const LINK_COPIED: Words = crate::sentences::link_copied;
pub(crate) const DELETED_SINCE: Words = crate::sentences::this_message_was_deleted;
pub(crate) const IS_AN_AGENT: Words = crate::sentences::agent_as_badge;
pub(crate) const SAVED: Words = crate::sentences::saved;
pub(crate) const ADD_EMOJI: Words = crate::sentences::add_emoji;
pub(crate) const CUSTOM_EMOJI: Words = crate::sentences::custom;
pub(crate) const NO_CUSTOM_EMOJI: Words = crate::sentences::no_custom_emoji_yet;
pub(crate) const SEALED_CUSTOM_EMOJI: Words = crate::sentences::sealed_room_takes_standard_emoji;
pub(crate) const EMOJI_NAME: Words = crate::sentences::emoji_name;
pub(crate) const NOT_A_PICTURE: Words = crate::sentences::that_file_is_not_picture;
pub(crate) const NO_PICTURE: Words = crate::sentences::picture_could_not_be_read;
pub(crate) const REPLY_IN_THREAD: Words = crate::sentences::reply_in_thread;
pub(crate) const ALSO_TO_CHANNEL: Words = crate::sentences::share_to_channel;
pub(crate) const IN_A_THREAD: Words = crate::sentences::replied_in_thread;
pub(crate) const COPY_LINK: Words = crate::sentences::copy_link;
pub(crate) const COPY_LINK_ADDRESS: Words = crate::sentences::copy_link_address;
pub(crate) const COPY_MESSAGE_LINK: Words = crate::sentences::copy_message_link;
pub(crate) const OPEN_SEPARATELY: Words = crate::sentences::open_separately;
pub(crate) const HIDE: Words = crate::sentences::hide;
pub(crate) const OPEN_THREAD: Words = crate::sentences::open_thread;
pub(crate) const HIDE_THREAD: Words = crate::sentences::hide_thread;

pub(crate) fn replies(count: u64) -> String {
    match count {
        0 => THREAD.to_owned(),
        count => say!(count_of_replies, count),
    }
}

pub(crate) fn hide_replies(count: u64) -> String {
    match count {
        0 => HIDE_THREAD.to_owned(),
        count => does_to(&HIDE, &replies(count)),
    }
}

pub(crate) const EDIT_MESSAGE: Words = crate::sentences::edit_message;
pub(crate) const DELETE_MESSAGE: Words = crate::sentences::delete_message;
pub(crate) const SLIDE_TO_DELETE: Words = crate::sentences::slide_to_delete;
pub(crate) const DELETING: Words = crate::sentences::deleting;
pub(crate) const DELETE_QUESTION: Words = crate::sentences::delete_this_message;
pub(crate) const DELETE_LEAVES: Words = crate::sentences::it_leaves_room_for_everyone;
pub(crate) const DELETE_ASKED: Words = crate::sentences::delete_this_message_it_leaves;
pub(crate) const MESSAGE_LINK: Words = crate::sentences::message_link;
pub(crate) const LINK_ADDRESS: Words = crate::sentences::link_address;

pub(crate) fn copied(what: &str) -> String {
    say!(copied_what, what)
}

pub(crate) const COPY: Words = crate::sentences::copy;
pub(crate) const WRITTEN_COPIED: Words = crate::sentences::what_you_wrote_is_copied;
pub(crate) const COPY_TEXT: Words = crate::sentences::copy_text;
pub(crate) const SELECT: Words = crate::sentences::select;
pub(crate) const SELECT_TEXT: Words = crate::sentences::select_text;
pub(crate) const COPY_QUOTE: Words = crate::sentences::copy_quote;
pub(crate) const QUOTE: Words = crate::sentences::quote;
pub(crate) const QUOTE_MESSAGE: Words = crate::sentences::quote_message;
pub(crate) const EDIT: Words = crate::sentences::edit;
pub(crate) const MORE: Words = crate::sentences::more;
pub(crate) const COPY_IMAGE: Words = crate::sentences::copy_image;
pub(crate) const IMAGE: Words = crate::sentences::image;
pub(crate) const MESSAGE_TEXT: Words = crate::sentences::message_text;
pub(crate) const EMOJI_CATEGORIES: Words = crate::sentences::emoji_categories;
pub(crate) const RECENT_EMOJI: Words = crate::sentences::recent;
pub(crate) const SEARCH_EMOJI: Words = crate::sentences::search_emoji;
pub(crate) const SKIN_TONE: Words = crate::sentences::skin_tone;
pub(crate) const FIND_EMOJI: Words = crate::sentences::find_emoji_to_react_with;
pub(crate) const SKIN_TONES: [Words; 6] = [
    crate::sentences::no_skin_tone,
    crate::sentences::light_skin_tone,
    crate::sentences::medium_light_skin_tone,
    crate::sentences::medium_skin_tone,
    crate::sentences::medium_dark_skin_tone,
    crate::sentences::dark_skin_tone,
];
pub(crate) const EMOJI: Words = crate::sentences::emoji;

pub(crate) const NO_EMOJI_MATCHES: Words = crate::sentences::no_emoji_matches;

pub(crate) fn emoji_matching(count: usize) -> String {
    match count {
        0 => NO_EMOJI_MATCHES.to_owned(),
        count => say!(matches, count),
    }
}

pub(crate) fn add_named(name: &str) -> String {
    say!(add_name_as_custom_emoji, name)
}

pub(crate) fn react_with(emoji: &str) -> String {
    say!(react_with_emoji, emoji)
}

pub(crate) const ATTACH: Words = crate::sentences::attach_files;
pub(crate) const FROM_THIS_DEVICE: Words = crate::sentences::from_this_device;
pub(crate) const ALREADY_HERE: Words = crate::sentences::already_in_this_conversation;
pub(crate) const NO_FILES_HERE: Words = crate::sentences::no_files_here_yet;
pub(crate) const DOWNLOAD: Words = crate::sentences::download;
pub(crate) const DETAILS: Words = crate::sentences::details;
pub(crate) const SHOW_LESS: Words = crate::sentences::show_less;

fn lines(count: usize) -> String {
    match count {
        1 => say!(n1_line).to_owned(),
        count => say!(count_lines, count),
    }
}

pub(crate) fn show_all_lines(count: usize) -> String {
    say!(show_all_count, count = lines(count))
}

pub(crate) fn snippet(count: usize, bytes: u64) -> String {
    format!("{} · {}", lines(count), size(bytes))
}

pub(crate) fn snippet_cut(count: usize, bytes: u64) -> String {
    say!(
        first_count_of_bytes_download,
        count = lines(count),
        bytes = size(bytes)
    )
}

pub(crate) const PLAY: Words = crate::sentences::play;
pub(crate) const STOP: Words = crate::sentences::stop;
pub(crate) const PLAYING: Words = crate::sentences::playing;
pub(crate) const PAUSE: Words = crate::sentences::pause;
pub(crate) const VOICE: Words = crate::sentences::voice_message;
pub(crate) const SAY_A_VOICE: Words = crate::sentences::record_voice_message;
pub(crate) const RECORDING: Words = crate::sentences::recording_voice_message;
pub(crate) const IS_RECORDING: Words = crate::sentences::recording;
pub(crate) const KEEP_VOICE: Words = crate::sentences::stop_and_keep_it;
pub(crate) const DISCARD_VOICE: Words = crate::sentences::discard_voice_message;
pub(crate) const AWAITING_MICROPHONE: Words = crate::sentences::waiting_for_microphone;
pub(crate) const MICROPHONE_OFF: Words = crate::sentences::microphone_is_off_for_this;
pub(crate) const MICROPHONE_BUSY: Words = crate::sentences::another_app_is_using_microphone;
pub(crate) const NO_MICROPHONE: Words = crate::sentences::no_microphone_is_connected;
pub(crate) const MICROPHONE_GONE: Words = crate::sentences::microphone_was_disconnected;
pub(crate) const MICROPHONE_FAILED: Words = crate::sentences::microphone_did_not_start;
pub(crate) const OPEN_SETTINGS: Words = crate::sentences::open_settings;
pub(crate) const NOTHING_HEARD: Words = crate::sentences::nothing_was_recorded;
pub(crate) const VOICE_FAILED: Words = crate::sentences::this_sound_cant_be_played;
pub(crate) const VOICE_LOST: Words = crate::sentences::recording_is_gone_record_it;
pub(crate) const WRITE_DOWN: Words = crate::sentences::write_down_words;
pub(crate) const WRITING_DOWN: Words = crate::sentences::writing_down_words;
pub(crate) const NO_WORDS: Words = crate::sentences::no_words_in_it;
pub(crate) const NOT_WRITTEN_DOWN: Words = crate::sentences::words_could_not_be_written;

pub(crate) fn lasts(ms: u64) -> String {
    design::lasted(ms.next_multiple_of(1000))
}
pub(crate) const VIDEO_UNSUPPORTED: Words = crate::sentences::this_device_doesnt_play_videos;
pub(crate) const VIDEO_FAILED: Words = crate::sentences::video_didnt_play;
pub(crate) const OPEN_IN_FILES: Words = crate::sentences::open_in_files;
pub(crate) const UPLOADING: Words = crate::sentences::uploading;
pub(crate) const PUT_CLOSED: Words = crate::sentences::upload_stopped_before_network_held;
pub(crate) const NOT_THERE: Words = crate::sentences::file_isnt_there;
/// Drawn while a pick is open, which covers it, and after that until the files are on this device: a
/// photo may still have to come from the cloud.
pub(crate) const GETTING_PICKED: Words = crate::sentences::getting_what_you_picked;
pub(crate) const OPENING: Words = crate::sentences::opening;
pub(crate) const OPENING_THE_THREAD: Words = crate::sentences::opening_thread;
pub(crate) const FILE_FAILED: Words = crate::sentences::couldnt_read_file;
pub(crate) const FILE_MISSING: Words = crate::sentences::missing_from_files;
pub(crate) const NOT_LANDED: Words = crate::sentences::no_block_took_upload_in;

pub(crate) fn does_to(does: &str, name: &str) -> String {
    say!(does_name, does, name)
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
    say!(uploading_percent, percent)
}

pub(crate) fn remove_file(name: &str) -> String {
    say!(remove_name, name)
}

pub(crate) fn attach_files_again(files: usize) -> String {
    match files {
        1 => say!(attach_again).to_owned(),
        files => say!(attach_files_files_again, files),
    }
}

const ATTACHES: Words = Words::as_is("Attach");
const TO_A_MESSAGE: Words = Words::as_is("to a chat message");
const TAKES: Words = Words::as_is("Take");
const OUT_OF_A_DRAFT: Words = Words::as_is("out of a chat draft");

pub(crate) fn attached(name: &str) -> String {
    format!("{ATTACHES} {name} {TO_A_MESSAGE}")
}

pub(crate) fn refused_beside(refused: &conversations_contract::Refused) -> String {
    let names: Vec<&str> = (refused.files.iter())
        .map(|path| path.rsplit('/').next().unwrap_or(path))
        .collect();
    match names.is_empty() {
        true => say!(no_one_was_told_of, why = refused.why),
        false => say!(
            names_is_still_in_files,
            names = names.join(", "),
            why = refused.why
        ),
    }
}

pub(crate) fn unattached(name: &str) -> String {
    format!("{TAKES} {name} {OUT_OF_A_DRAFT}")
}

pub(crate) fn not_up(name: &str, why: &str) -> String {
    say!(name_didnt_upload_why, name, why)
}

pub(crate) fn not_up_because(why: &str, path: &str) -> String {
    why.replace(path, say!(this_file))
}

pub(crate) const SENDING: Words = crate::sentences::sending;

pub(crate) fn waits_for(chain: &str, why: &str) -> String {
    let network = design::network_called(chain);
    say!(goes_out_once_network_opens, network, why)
}

pub(crate) const SENT_ENCRYPTED: Words = crate::sentences::sent_encrypted;
pub(crate) const DOES_NOT_OPEN: Words = crate::sentences::this_message_doesnt_open_on;
pub(crate) const YOU_WROTE: Words = crate::sentences::you_wrote;
pub(crate) const ENCRYPTED_MESSAGE: Words = crate::sentences::encrypted_message;
pub(crate) const ENCRYPTED_NOT_FOUND: Words = crate::sentences::encrypted_message_not_found;
pub(crate) const LOADING_ENCRYPTED: Words = crate::sentences::loading_encrypted_message;
pub(crate) const PUBLIC_KEYS: Words = crate::sentences::public_keys_in_this_conversation;

pub(crate) fn wrote(author: &str) -> String {
    say!(author_wrote, author)
}

pub(crate) fn opens_the_card_of(spoken: &str) -> String {
    say!(open_spoken_s_card, spoken)
}

pub(crate) const ATTACHING: Words = crate::sentences::attaching_files;
pub(crate) const CHECKING: Words = crate::sentences::checking_it_went_through;
pub(crate) const NOT_SENT: Words = crate::sentences::not_sent;
pub(crate) const NOT_CONFIRMED: Words = crate::sentences::not_confirmed;
pub(crate) const MAY_BE_SENT: Words = crate::sentences::nothing_can_say_whether_this;
pub(crate) const NEVER_TWICE: Words = crate::sentences::sending_it_again_never_posts;
pub(crate) const SEND_AGAIN: Words = crate::sentences::send_again;
pub(crate) const DISCARD: Words = crate::sentences::discard;
pub(crate) const PICK_AGAIN: Words = crate::sentences::choose_file_again;
pub(crate) const STOPPED_BEFORE_SENDING: Words = crate::sentences::sending_stopped_before_post_went;
pub(crate) const ATTACHED_SEND_AGAIN: Words = crate::sentences::files_are_attached_send_it;
pub(crate) const ACCOUNT_CHANGED: Words = crate::sentences::account_changed_before_post_went;
pub(crate) const NOT_REGISTERED: Words = crate::sentences::post_wasnt_registered_in_time;

pub(crate) fn not_sent(why: &str) -> String {
    say!(not_sent_why, why)
}

pub(crate) fn attach_again(name: &str) -> String {
    say!(attach_name_again, name)
}

pub(crate) fn pick_file(name: &str) -> String {
    say!(choose_name, name)
}

pub(crate) fn link_sized(status: u16, content_type: Option<&str>, total: Option<u64>) -> String {
    let kind = content_type.unwrap_or(say!(unknown_type));
    let answered = (200..300).contains(&status);
    match (answered, total) {
        (true, Some(total)) => format!("{kind} · {}", size(total)),
        (true, None) => kind.to_owned(),
        (false, _) => say!(link_answered_status, status),
    }
}

const KILO: Words = Words::as_is("KB");
const MEGA: Words = Words::as_is("MB");

pub(crate) fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    match bytes {
        1 => say!(n1_byte).to_owned(),
        bytes if bytes < KB => say!(bytes_bytes, bytes),
        bytes if bytes < MB => format!("{:.1} {KILO}", bytes as f64 / KB as f64),
        bytes => format!("{:.1} {MEGA}", bytes as f64 / MB as f64),
    }
}

pub(crate) fn program_burst(
    program: &str,
    count: usize,
    failures: usize,
    expanded: bool,
) -> String {
    if expanded {
        return say!(hide_messages).into();
    }
    match failures {
        0 => say!(program_count_messages, program, count),
        failed => say!(program_count_messages_failed, program, count, failed),
    }
}

pub(crate) fn not_drawn(name: &str) -> String {
    say!(name_cant_be_shown_here, name)
}

pub(crate) fn downloaded(name: &str) -> String {
    say!(downloaded_name, name)
}

pub(crate) const SEALED_NO_FILES: Words = crate::sentences::files_cant_be_sent_in;
pub(crate) const APP_SEALS_NO_FILES: Words = crate::sentences::app_cant_send_files_in_sealed;
pub(crate) const APP_OPENS_NO_COPY: Words = crate::sentences::app_cant_open_file_you_added;
pub(crate) const SEAL_CHANGED: Words = crate::sentences::attach_files_again_as_seal_changed;

pub(crate) const HANDED_UNSENT: Words = crate::sentences::this_message_wasnt_sent_what;

pub(crate) const SEALED_UNHEARD: Words = crate::sentences::this_conversation_is_sealed_and;
pub(crate) const NOT_SEALED_NOW: Words = crate::sentences::this_conversation_isnt_sealed_now;
pub(crate) const SEAL_UNREAD: Words = crate::sentences::couldnt_check_whether_this_conversation;
pub(crate) const NOT_SEALED_NOT_ATTACHED: Words =
    crate::sentences::it_wasnt_attached_as_not_encrypted;
pub(crate) const SEALED_NO_EDIT: Words = crate::sentences::sealed_messages_cant_be_edited;

pub(crate) fn joined(by: Option<&str>) -> String {
    match by {
        Some(by) => say!(joined_channel_added_by_by, by),
        None => say!(joined_channel).to_owned(),
    }
}

pub(crate) const REPORTS: Words = crate::sentences::reports;
pub(crate) const READING_REPORTS: Words = crate::sentences::reading_reports;
pub(crate) const NO_REPORTS: Words = crate::sentences::no_reports;
pub(crate) const NEW: Words = crate::sentences::new_report;
pub(crate) const SETTLED: Words = crate::sentences::settled;
pub(crate) const OPEN_MESSAGE: Words = crate::sentences::open_message;
pub(crate) const DELETE_THIS_MESSAGE: Words = crate::sentences::delete_this_message;
pub(crate) const REPORTED_DELETED: Words = crate::sentences::message_is_deleted;
pub(crate) const REPORTED_IS_DELETED: Words = crate::sentences::message_deleted;
pub(crate) const MARK_SETTLED: Words = crate::sentences::mark_settled;
pub(crate) const WHAT_SETTLING_DOES: Words = crate::sentences::settling_it_clears_notice_for;

fn saved_when(ago: &str) -> String {
    say!(saved_ago, ago)
}

pub(crate) fn saved_ago(now: u64, then: u64) -> String {
    saved_when(&view::design::ago(now, then))
}

pub(crate) fn saved_label(author: &str, place: &str, ago: &str) -> String {
    say!(author_in_place_ago, author, place, ago = saved_when(ago))
}

pub(crate) fn saved_words(said: &str, file: Option<&str>) -> String {
    let file = file.map(|name| say!(file_name, name));
    view::design::heard([said.to_owned(), file.unwrap_or_default()])
}

pub(crate) fn open_in_place(place: &str) -> String {
    say!(open_in_place, place)
}

pub(crate) fn not_saved(said: &str) -> String {
    say!(saved_didnt_change_why, why = said)
}

pub(crate) fn no_reports(network: &str) -> String {
    say!(what_people_report_on_network, network)
}

pub(crate) fn report_heard(title: &str, stands: &str, by: &str, ago: &str) -> String {
    format!("{title}, {stands}, {by}, {ago}")
}

pub(crate) fn as_reported(by: &str) -> String {
    say!(as_it_stood_when_by, by)
}

pub(crate) fn note_of(by: &str) -> String {
    say!(by_s_note, by)
}

pub(crate) fn reported(by: &str, ago: &str, place: Option<&str>) -> String {
    match place {
        Some(place) => say!(reported_by_by_ago_place, by, ago, place),
        None => say!(reported_by_by_ago, by, ago),
    }
}

pub(crate) fn settled(by: &str, ago: &str) -> String {
    say!(settled_by_by_ago, by, ago)
}

pub(crate) fn what_the_delete_does(network: &str, name: &str) -> String {
    say!(you_run_network_so_this, network, name)
}

pub(crate) const WRITING: Words = crate::sentences::writing;
pub(crate) const WAITING: Words = crate::sentences::waiting;
pub(crate) const STOPPED: Words = crate::sentences::stopped;
pub(crate) const MODEL_DID_NOT_ANSWER: Words = crate::sentences::model_did_not_answer;
pub(crate) const OPEN_TO_TRY_AGAIN: Words = crate::sentences::open_to_try_again;
pub(crate) const TRY_AGAIN: Words = crate::sentences::try_again;

pub(crate) fn working_since(time: u64, app: &App) -> String {
    say!(working_since_time, time = moment(time, app))
}

/// A time by its clock, with its day before that once that day is over.
pub(crate) fn moment(time: u64, app: &App) -> String {
    let is_today = app.timed(move |now| design::day(now) == design::day(time));
    let clock = design::clock(time);
    match is_today {
        Some(false) => format!("{} {clock}", design::day(time)),
        Some(true) | None => clock,
    }
}

pub(crate) fn waiting(hold: &str) -> String {
    say!(waiting_for_hold, hold)
}

pub(crate) fn more_made(count: usize) -> String {
    say!(show_count_more, count)
}

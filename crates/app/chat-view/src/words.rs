//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).
use agents_trait::NotAnswered;
use chat_contract::ChannelRow;
use chat_sealed::Awaits;
use conversations_sealed::{Afar, PeerKeys};
use view::Words;

use crate::choices::Choice;

pub(crate) const CANCEL: Words = crate::sentences::cancel;
pub(crate) const DISMISS: Words = crate::sentences::dismiss;
pub(crate) const UNNAMED_PLACE: Words = crate::sentences::comments;

pub(crate) const SENT_ON_MARK: Words = Words::as_is("↗");
pub(crate) const SENT_ON: Words = crate::sentences::other_network_took_this_message;
pub(crate) fn sent_on_to(network: &str) -> String {
    format!("{SENT_ON_MARK} {network}")
}
pub(crate) fn taken_by(network: &str) -> String {
    say!(network_took_this_message, network)
}
pub(crate) const OWED_MARK: Words = Words::as_is("◷");
pub(crate) const OWED: Words = crate::sentences::waiting_for_other_network_to;
pub(crate) const NOT_DELIVERED: Words = crate::sentences::not_delivered;
pub(crate) const NOT_DELIVERED_HINT: Words = crate::sentences::other_network_did_not_take;
pub(crate) const SHOW_REASON: Words = crate::sentences::show_reason;
pub(crate) const HIDE_REASON: Words = crate::sentences::hide_reason;
pub(crate) const NAME: Words = crate::sentences::name;
pub(crate) const RENAME: Words = crate::sentences::rename;
pub(crate) const CLOSE: Words = crate::sentences::close;
pub(crate) const PEOPLE: Words = crate::sentences::people;
pub(crate) const NEW_CHANNEL: Words = crate::sentences::new_channel;
pub(crate) const JOIN: Words = crate::sentences::join;
pub(crate) const JOINED: Words = crate::sentences::joined;
pub(crate) const LEAVE: Words = crate::sentences::leave;
pub(crate) const LEAVE_CHANNEL: Words = crate::sentences::leave_channel;
pub(crate) fn done_to(what: Words, room: &str) -> String {
    say!(what_room, what, room)
}

pub(crate) const BROWSE_CHANNELS: Words = crate::sentences::browse_channels;
pub(crate) const FIND_CHANNEL: Words = crate::sentences::find_channel;
pub(crate) const SEARCH_CHANNELS: Words = crate::sentences::search_channels;
pub(crate) const NO_CHANNEL_MATCHES: Words = crate::sentences::no_open_channel_matches;
pub(crate) const INVITE_PEOPLE: Words = crate::sentences::invite_people;
pub(crate) const DONE: Words = crate::sentences::done;

pub(crate) fn reading(room: &str) -> String {
    say!(youre_reading_room_join_to, room)
}

pub(crate) fn members(count: u64) -> String {
    say!(count_of_members, count)
}

pub(crate) fn has_joined(room: &str, joined: bool) -> String {
    match joined {
        true => say!(joined_room, room),
        false => say!(left_room, room),
    }
}

pub(crate) fn renamed(name: &str) -> String {
    say!(renamed_to_name, name)
}

pub(crate) fn is_archived(archived: bool) -> &'static str {
    match archived {
        true => say!(channel_archived),
        false => say!(channel_unarchived),
    }
}

pub(crate) fn is_member(name: &str, member: bool) -> String {
    match member {
        true => say!(name_added, name),
        false => say!(name_removed, name),
    }
}

pub(crate) fn chosen(what: &str, choice: &str) -> String {
    format!("{what}: {choice}")
}

pub(crate) fn text_saved(what: &str, cleared: bool) -> String {
    match cleared {
        true => say!(what_cleared, what),
        false => say!(what_saved, what),
    }
}

pub(crate) fn invited(names: &[String]) -> String {
    say!(invited_names, names = names.join(", "))
}

pub(crate) fn first_match(name: &str, of: usize) -> String {
    say!(name_1_of_of, name, of)
}

pub(crate) fn matches(count: usize) -> String {
    let count = count as u64;
    say!(matches, count)
}

pub(crate) fn found(messages: usize, rooms: usize, query: &str) -> String {
    let messages = say!(count_of_messages, messages);
    match rooms {
        0 => say!(messages_for_query, messages, query),
        rooms => {
            let rooms = matched_rooms(rooms);
            say!(rooms_and_messages_for_query, rooms, messages, query)
        }
    }
}

pub(crate) fn matched_rooms(count: usize) -> String {
    let count = count as u64;
    say!(count_of_rooms, count)
}

pub(crate) fn results(count: usize) -> String {
    let count = count as u64;
    say!(count_of_results, count)
}

pub(crate) fn widget_rows(count: usize) -> String {
    let count = count as u64;
    say!(rows, count)
}

pub(crate) const CHAT_SETTINGS: Words = crate::sentences::chat_settings;
pub(crate) const FOLD_LONG_MESSAGES: Words = crate::sentences::fold_long_messages;
pub(crate) const FOLD_LONG_MESSAGES_ABOUT: Words = crate::sentences::messages_over_ten_lines_of;
pub(crate) const FULL_WIDTH_MESSAGES: Words = crate::sentences::full_width_messages_beta;
pub(crate) const FULL_WIDTH_MESSAGES_ABOUT: Words = crate::sentences::words_take_whole_width_and;
pub(crate) const FULL_WIDTH_MESSAGES_ABOUT_ON_DESKTOPS: Words =
    crate::sentences::words_take_whole_width_and_yours;
pub(crate) const FULL_WIDTH_THREADS_ABOUT: Words =
    crate::sentences::thread_opens_wide_beside_its_room;
pub(crate) const THREADS_BELOW: Words = crate::sentences::open_threads_below_their_message;
pub(crate) const THREADS_BELOW_ABOUT: Words = crate::sentences::thread_unfolds_under_its_message;

pub(crate) const CHAT: Words = crate::sentences::chat;
pub(crate) const OWNER: Words = crate::sentences::owner;
pub(crate) const YOU: Words = crate::sentences::you;
pub(crate) const CHANNELS: Words = crate::sentences::channels;
pub(crate) const INBOX: Words = crate::sentences::inbox;
pub(crate) const DIRECT_MESSAGES: Words = crate::sentences::direct_messages;
pub(crate) const NOT_IN_A_FOLDER: Words = crate::sentences::not_in_folder;
pub(crate) const YOUR_ROOMS: Words = crate::sentences::your_rooms;
// search's head over the rooms whose names match
pub(crate) const ROOMS: Words = crate::sentences::rooms;
pub(crate) const LOADING_ROOMS: Words = crate::sentences::reading_rooms;
pub(crate) const LOADING_CHANNEL: Words = crate::sentences::reading_channel;
pub(crate) const LOADING_CHANNELS: Words = crate::sentences::reading_channels;
pub(crate) const SEARCH_MESSAGES: Words = crate::sentences::search_messages;
pub(crate) const SEARCHING: Words = crate::sentences::searching;
pub(crate) const AGENT: Words = crate::sentences::agent;

// someone answering in a room before they post: who, and what they say they are doing

// who is answering under a root, on its reply row in the channel

pub(crate) const FIND_SOMEONE: Words = crate::sentences::find_person_or_agent;
pub(crate) const SEARCH_PEOPLE: Words = crate::sentences::search_by_name_or_number;
pub(crate) const OPEN_PROFILE: Words = crate::sentences::open_profile;

pub(crate) fn profile_of(name: &str) -> String {
    say!(profile_of_name, name)
}

pub(crate) const NO_ONE_MATCHES: Words = crate::sentences::nobody_matches_that_name_or;
pub(crate) const ALL_SIT_HERE: Words = crate::sentences::everyone_who_matches_is_member;
pub(crate) const LOADING_PEOPLE: Words = crate::sentences::reading_people;
pub(crate) const TO_JOIN: Words = crate::sentences::join_channel;
pub(crate) const TO_MESSAGE: Words = crate::sentences::message_someone;
pub(crate) const TO_CREATE: Words = crate::sentences::create_channel_in_text;

pub(crate) const OPEN: Words = crate::sentences::open_to_everyone;
pub(crate) const MEMBERS_ONLY: Words = crate::sentences::members_only;

/// A room's huddle control, the line under its name while one is live, and the mark beside a
/// room in the list holding one.
pub(crate) const HUDDLE: Words = crate::sentences::huddle;
pub(crate) fn join_huddle(joined: u64) -> String {
    say!(join_huddle_joined, joined)
}
pub(crate) const RETURN_TO_HUDDLE: Words = crate::sentences::return_to_huddle;
pub(crate) fn huddle_live(joined: u64) -> String {
    say!(huddle_is_live_joined_in, joined)
}
pub(crate) fn in_this_huddle(joined: u64) -> String {
    say!(youre_in_this_huddle_joined, joined)
}
pub(crate) fn in_this_thread(verb: &str) -> String {
    say!(verb_in_this_thread, verb)
}
pub(crate) const HUDDLE_LIVE: Words = crate::sentences::huddle_live;
pub(crate) const ARCHIVED: Words = crate::sentences::archived;
pub(crate) const WHO_MAY_POST: Words = crate::sentences::who_may_post;

pub(crate) fn policy(channel: &ChannelRow) -> &'static str {
    match (channel.archived, channel.members_only()) {
        (true, _) => ARCHIVED.said(),
        (false, true) => MEMBERS_ONLY.said(),
        (false, false) => OPEN.said(),
    }
}

pub(crate) fn unfiled(problem: &str) -> String {
    say!(room_was_made_but_not, problem)
}

pub(crate) fn folder(name: &str) -> String {
    say!(name_folder, name)
}

pub(crate) fn unread(count: &str) -> String {
    say!(count_unread, count)
}

pub(crate) fn unread_rooms(count: usize) -> String {
    match count {
        1 => say!(n1_unread_room).to_owned(),
        count => say!(count_unread_rooms, count),
    }
}

pub(crate) fn drops_your_rooms(room: &str) -> String {
    say!(room_your_rooms, room)
}

pub(crate) const FEWER_ROOMS: Words = crate::sentences::fewer_rooms;

/// Never of one: the board shows a list that short whole.
pub(crate) fn all_rooms(count: usize) -> String {
    say!(all_count_rooms, count)
}

pub(crate) fn more_unread_rooms(count: usize) -> String {
    match count {
        1 => say!(n1_more_unread_room).to_owned(),
        count => say!(count_more_unread_rooms, count),
    }
}

pub(crate) fn folder_described(unread: usize) -> Option<String> {
    (unread > 0).then(|| unread_rooms(unread))
}

const ACCOUNT: Words = Words::as_is("account");

pub(crate) fn handle(number: u64) -> String {
    format!("{ACCOUNT} {number}")
}

pub(crate) fn account(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) const CHANNEL_DETAILS: Words = crate::sentences::channel_details;
pub(crate) const CONVERSATION_DETAILS: Words = crate::sentences::conversation_details;
pub(crate) const THREAD: Words = crate::sentences::thread;

/// What the details of a room chat does not hold say: a direct room is made by its first message,
/// any other was only ever a link.
pub(crate) fn unheld(dm: bool) -> &'static str {
    match dm {
        true => say!(no_messages_here_yet),
        false => say!(theres_nothing_at_this_link),
    }
}

pub(crate) const NO_SUCH_CHANNEL: Words = crate::sentences::this_network_has_no_channel;

pub(crate) fn unreadable_session(why: &str) -> String {
    say!(couldnt_read_session_why, why)
}

pub(crate) fn unreadable_names(why: &str) -> String {
    say!(couldnt_read_whos_who_so, why)
}

pub(crate) const IS_ARCHIVED: Words = crate::sentences::this_channel_is_archived;

pub(crate) const NEW_MESSAGE: Words = crate::sentences::new_message;
pub(crate) const OPENING_DM: Words = crate::sentences::opening_conversation;

pub(crate) const COPY_LINK: Words = crate::sentences::copy_link;
pub(crate) const ROOM_ACTIONS: Words = crate::sentences::room_actions;
pub(crate) const LINK_COPIED: Words = crate::sentences::link_copied;

pub(crate) const MEMBERS: Words = crate::sentences::members;
pub(crate) const NO_MEMBERS: Words = crate::sentences::no_members_added_open_channel;
pub(crate) const READING_MEMBERS: Words = crate::sentences::reading_members;
pub(crate) const ARCHIVE_CHANNEL: Words = crate::sentences::archive_channel;
pub(crate) const UNARCHIVE_CHANNEL: Words = crate::sentences::unarchive_channel;
pub(crate) const UNARCHIVE: Words = crate::sentences::unarchive;
pub(crate) const RENAME_CHANNEL: Words = crate::sentences::rename_channel;
pub(crate) const NAME_OR_NUMBER: Words = crate::sentences::name_or_account_number;
pub(crate) const RULES: Words = crate::sentences::agent_instructions;
pub(crate) const DESCRIPTION: Words = crate::sentences::description;
pub(crate) const NO_DESCRIPTION: Words = crate::sentences::no_description;
pub(crate) const DESCRIPTION_HINT: Words = crate::sentences::what_this_channel_is_for;
pub(crate) const INSTRUCTIONS_HINT: Words = crate::sentences::guidance_for_agents_or_files;
pub(crate) const INSTRUCTIONS_DELIVERY: Words = crate::sentences::agents_read_change_before_they;
pub(crate) const NO_RULES: Words = crate::sentences::no_agent_instructions;
pub(crate) const SET_RULES: Words = crate::sentences::save_instructions;
pub(crate) const SET_DESCRIPTION: Words = crate::sentences::save_description;
pub(crate) const HAS_RULES: Words = crate::sentences::agent_instructions;
pub(crate) const RULES_READING: Words = crate::sentences::reading_agent_instructions;

pub(crate) fn rules_from(path: &str) -> String {
    say!(from_path, path)
}
pub(crate) const NOTIFICATIONS: Words = crate::sentences::notifications;
pub(crate) const NOTICES: Words = crate::sentences::about_this_room;
pub(crate) const READING_DETAILS: Words = crate::sentences::reading_details;
pub(crate) const AGENTS_NOTICES: Words = crate::sentences::your_agents;
pub(crate) const ALL_AGENTS: Words = crate::sentences::all_agents;
pub(crate) const ALL_AGENTS_HEAR: Words = crate::sentences::what_your_agents_hear;
pub(crate) const MIXED: Words = crate::sentences::mixed;

pub(crate) fn choice(choice: Choice, dm: bool) -> (&'static str, &'static str) {
    match choice {
        Choice::All => (say!(all), say!(every_new_message_in_every)),
        Choice::Mentions if dm => (say!(on), say!(every_message)),
        Choice::Mentions => (say!(mentions), say!(default_you_channel_here_all)),
        Choice::Off => (say!(off), say!(nothing_from_here)),
    }
}

pub(crate) fn managed_choice(choice: Choice) -> (&'static str, &'static str) {
    match choice {
        Choice::All => (say!(all), say!(every_new_message_in_every)),
        Choice::Mentions => (say!(mentions), say!(default_mentions_persons_here_and)),
        Choice::Off => (say!(off), say!(nothing_from_here)),
    }
}

pub(crate) fn held_choice(label: &str, about: &str) -> String {
    say!(label_chosen_about, label, about)
}

pub(crate) fn managed_notices(name: &str) -> String {
    say!(what_name_hears, name)
}

pub(crate) const WIDGET: Words = crate::sentences::widget;
pub(crate) const WIDGET_LOADING: Words = crate::sentences::reading;
pub(crate) const WIDGET_EMPTY: Words = crate::sentences::nothing_to_show;
pub(crate) const WIDGET_NOT_TEXT: Words = crate::sentences::widgets_file_is_not_text;

pub(crate) fn widget_not_a_file(path: &str) -> String {
    say!(no_widget_file_at_path, path)
}

pub(crate) fn widget_unreadable(why: &str) -> String {
    say!(widgets_file_doesnt_read_why, why)
}

pub(crate) fn widget_reply(why: &str) -> String {
    say!(reply_doesnt_read_why, why)
}

pub(crate) fn widget_asked(program: &str, why: &str) -> String {
    say!(asking_program_why, program, why)
}

pub(crate) fn widget_no_next(path: &str) -> String {
    say!(there_is_no_path_to, path)
}

pub(crate) fn widget_misfit(program: &str, why: &str) -> String {
    say!(widget_doesnt_fit_program_s, program, why)
}

pub(crate) fn widget_rows_misfit(why: &str) -> String {
    say!(rows_names_no_part_of, why)
}

pub(crate) fn widget_cursor_misfit(why: &str) -> String {
    say!(cursor_is_path_in_query, why)
}

// the file a widget reads beside its source, not there
pub(crate) fn widget_no_text(path: &str) -> String {
    say!(nothing_at_path_yet, path)
}

pub(crate) fn widget_not_a_list(path: &str) -> String {
    say!(path_is_not_list, path)
}

pub(crate) fn widget_nothing_at(path: &str) -> String {
    say!(there_is_nothing_at_path, path)
}

pub(crate) fn close_widget(title: &str) -> String {
    say!(close_title, title)
}

pub(crate) fn checked(item: &str, done: bool) -> String {
    match done {
        true => say!(item_done, item),
        false => say!(item_not_done, item),
    }
}

pub(crate) const ALL: Words = crate::sentences::all;
pub(crate) const ROOM_FILTER: Words = crate::sentences::room_filter;

pub(crate) const SEAL_WAITS: Words = crate::sentences::this_device_hasnt_joined_this;
pub(crate) const SEAL_TAKEN: Words = crate::sentences::this_conversation_doesnt_open_here;

pub(crate) fn not_in_the_account(why: &str) -> String {
    say!(this_device_couldnt_join_your, why)
}
pub(crate) const SETTINGS_STARTED_AGAIN: Words = crate::sentences::your_chat_settings_started_again;
pub(crate) const SEALED_UNOPENED: Words =
    Words::as_is("🔒 This message doesn't open on this device");
pub(crate) const CANT_SEAL_YET: Words = crate::sentences::this_app_cant_seal_conversations;
pub(crate) const PEER_CANT_SEAL: Words = crate::sentences::other_person_hasnt_opened_chat;
pub(crate) const DEVICE_NOT_LIVE: Words = crate::sentences::this_devices_key_isnt_on;

pub(crate) fn awaits(awaits: &Awaits) -> String {
    match awaits {
        Awaits::ThisDevice => DEVICE_NOT_LIVE.to_owned(),
        Awaits::TheirDevice => PEER_CANT_SEAL.to_owned(),
        Awaits::TheirNetwork(afar) => waits_for(afar),
        Awaits::Key { .. } => KEY_NOT_MADE.to_owned(),
    }
}

pub(crate) const KEY_NOT_MADE: Words = crate::sentences::this_conversations_key_is_being;
pub(crate) const KEY_NOT_HERE: Words = crate::sentences::this_device_cant_open_some;
pub(crate) const NEXT_IS_SEALED: Words = crate::sentences::your_next_message_is_sealed;
pub(crate) const SEALED_TALK: Words = crate::sentences::sealed_you_can_read_this;
pub(crate) const TALK_NO_THREADS: Words = crate::sentences::sealed_conversation_with_agent_has;
pub(crate) const WHO_CAN_READ: Words = crate::sentences::who_can_read_this;

/// Why the newest message to an agent has no answer.
pub(crate) fn has_no_answer(agent: &str, why: &NotAnswered) -> String {
    match why {
        NotAnswered::Failed(why) if why.is_empty() => say!(agent_didnt_answer, agent),
        NotAnswered::Failed(why) => say!(agent_didnt_answer_why, agent, why),
        NotAnswered::Refused => say!(agents_model_refused_your_message, agent),
        NotAnswered::Paused => say!(agent_takes_no_messages_now, agent),
        NotAnswered::Unheard => say!(agent_doesnt_answer_you_whoever, agent),
        NotAnswered::Silent => say!(agent_read_your_last_message, agent),
    }
}

pub(crate) const ASK_AGAIN: Words = crate::sentences::ask_again;
pub(crate) const ASKED_AGAIN: Words = crate::sentences::asked_again;
pub(crate) const YOU_READ: Words = crate::sentences::you_who_read;

pub(crate) fn on_your_devices(agent: &str) -> String {
    say!(on_your_devices_agent_hears, agent)
}

pub(crate) const COMPUTER_THAT_ANSWERS: Words = crate::sentences::computer_that_answers;
pub(crate) const READS_WHILE_IT_ANSWERS: Words = crate::sentences::it_reads_this_conversation_while;
pub(crate) const NO_COMPUTER_ANSWERS: Words = crate::sentences::none_can_answer_now;

pub(crate) fn computer(owner: Option<&str>, name: &str) -> String {
    match owner {
        Some(owner) => say!(owners_computer_name, owner, name),
        None => say!(the_computer_name, name),
    }
}

pub(crate) fn runs_the_model(agent: &str) -> String {
    say!(it_runs_agents_model, agent)
}

pub(crate) const EVERYONE_ELSE_SEES: Words = crate::sentences::everyone_else_on_this_network;

pub(crate) fn everyone_still_reads(agent: &str) -> String {
    say!(they_do_read_what_agent, agent)
}

pub(crate) const NOTES: Words = crate::sentences::notes;
pub(crate) const CLEAR_NOTES: Words = crate::sentences::clear_notes;
pub(crate) const NOTES_CLEARED: Words = crate::sentences::notes_cleared;

pub(crate) fn notes_about(agent: &str) -> String {
    say!(what_agent_keeps_for_this, agent)
}

pub(crate) const NOT_ENCRYPTED: Words = crate::sentences::not_encrypted;
pub(crate) const SEAL_PENDING: Words = crate::sentences::not_sealed_yet_this_conversation;
pub(crate) const NO_BLOCK: Words = crate::sentences::network_didnt_take_it_in;
pub(crate) const SEAL_NOT_LANDED: Words = crate::sentences::no_block_took_this_conversations;

pub(crate) fn not_sealed(agent: &str) -> String {
    say!(not_encrypted_agent_runs_on, agent)
}

pub(crate) fn sealing_with(afar: &Afar) -> Option<String> {
    let network = &afar.network;
    Some(match &afar.keys {
        PeerKeys::Untaken => say!(not_sealed_yet_network_runs, network),
        PeerKeys::Closed => {
            say!(not_sealed_link_to_network, network)
        }
        PeerKeys::Asked => say!(not_sealed_yet_waiting_for, network),
        PeerKeys::Held | PeerKeys::Unasked | PeerKeys::Refused(_) => return None,
    })
}

pub(crate) fn waits_for(afar: &Afar) -> String {
    let network = &afar.network;
    match afar.keys {
        PeerKeys::Untaken => say!(your_message_waits_here_and, network),
        _ => say!(your_message_waits_here_and_goes, network),
    }
}

pub(crate) fn link_closed(network: &str) -> String {
    say!(link_to_network_is_closed, network)
}

pub(crate) fn keys_refused(network: &str, why: &str) -> String {
    say!(network_gave_no_key_to, network, why)
}

pub(crate) const DONT_SEND: Words = crate::sentences::dont_send;
pub(crate) const STOPPED: Words = crate::sentences::you_stopped_it_before_it;

pub(crate) fn press_not_to_send(why: &str) -> String {
    say!(why_press_to_stop_it, why)
}

pub(crate) const NEVER_SEALED: Words = crate::sentences::this_is_agent_and_this;
pub(crate) const NO_FILES_ACROSS: Words = crate::sentences::files_cant_go_to_another_network;
pub(crate) const SEALING: Words = crate::sentences::sealing;
pub(crate) const SEAL_CHANNEL: Words = crate::sentences::seal_this_channel;
pub(crate) const SEAL_CHANNEL_BRIEF: Words = crate::sentences::from_then_on_only_members_devices;
pub(crate) const SEAL_CHANNEL_CAPTION: Words = crate::sentences::from_then_on_only_members;
pub(crate) const SLIDE_TO_SEAL: Words = crate::sentences::slide_to_seal;
pub(crate) const SEALED_GROUP: Words = crate::sentences::messages_are_sealed_only_members;

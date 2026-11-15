pub(crate) const LOCKED: &str = "Unlock ducktape to use Telegram.";
pub(crate) const NO_KEY_STORE: &str =
    "This device has no key store, so Telegram forgets this sign-in when ducktape closes.";
pub(crate) const UPDATE_DUCKTAPE: &str = "Update ducktape to use Telegram.";
pub(crate) const STARTING: &str = "Reading this device's Telegram session…";
pub(crate) const CONNECTING: &str = "Connecting to Telegram…";
pub(crate) const CONNECTED: &str = "Connected to Telegram";
pub(crate) const IMPORT_FAILED: &str =
    "Authorization transfer failed. Connect to return to your previous data centre.";
pub(crate) const RECONNECTING: &str = "Reconnecting to Telegram…";
pub(crate) const SIGNUP: &str =
    "New Telegram accounts cannot be created here. Register in Telegram first.";
pub(crate) const WRONG_CODE: &str = "That code is incorrect. Try again.";
pub(crate) const EXPIRED_CODE: &str = "That code expired. Request a new one.";
pub(crate) const WRONG_PASSWORD: &str = "That password is incorrect. Try again.";
pub(crate) const CODE_SENT: &str = "Enter the code Telegram sent you.";
pub(crate) const EMAIL_CODE_SENT: &str = "Enter the code Telegram sent to your email.";
pub(crate) const EMAIL_SETUP: &str =
    "Telegram requires setting up a sign-in email. Email setup is not supported in this view.";
pub(crate) const PASSWORD_NEEDED: &str = "Enter your Telegram two-step verification password.";
pub(crate) const SIGNED_IN: &str = "Signed in to Telegram";
pub(crate) const LOCAL_KEYS_REMOVED: &str = "This device's Telegram keys have been removed locally. Telegram still lists this device. End its session from Telegram's Settings > Devices on another device.";
pub(crate) const SIGNED_OUT: &str = "Logged out. This device's Telegram keys have been removed.";
pub(crate) const REMOVING_KEYS: &str = "Removing this device's Telegram keys…";
pub(crate) const REMOVE_KEYS_AGAIN: &str = "Remove the keys again";
pub(crate) const READ_REFUSED: &str =
    "Telegram didn't mark that chat as read. Open it again to retry.";

pub(crate) const CONNECT: &str = "Connect";
pub(crate) const PRESS_CONNECT: &str = "Telegram connects when you press Connect.";
pub(crate) const HOME_KEY_LOST: &str =
    "Telegram no longer knows this device's home key. Sign in again.";
pub(crate) const DC_KEY_LOST: &str =
    "Telegram no longer knows this data centre's key. Creating a new key.";
pub(crate) fn transport_status(status: i32) -> String {
    format!("Telegram transport status: {status}")
}

pub(crate) fn replaced_store(key: &str) -> String {
    format!("This device's Telegram {key} could not be read and was removed. Starting it again.")
}

pub(crate) const TITLE: &str = "Telegram";
pub(crate) const DESCRIPTION: &str = "Your Telegram chats, connected from this device.";
pub(crate) const READING_CHATS: &str = "Reading chats…";
pub(crate) const NO_CHATS: &str = "No Telegram chats yet.";
pub(crate) const NO_CHATS_DETAIL: &str = "Start a chat in Telegram, then choose Refresh chats.";
pub(crate) const LOGOUT: &str = "Log out";
pub(crate) const READING_MESSAGES: &str = "Reading messages…";
pub(crate) const NO_MESSAGES: &str = "No messages yet.";
pub(crate) const NO_MESSAGES_DETAIL: &str = "Messages in this chat will appear here.";
pub(crate) const MESSAGE: &str = "Message";
pub(crate) const SEND: &str = "Send";
pub(crate) const RANDOM_LENGTH: &str = "host.random returned the wrong length";
pub(crate) const UNKNOWN_DC: &str = "Telegram named an unknown data centre";
pub(crate) const TEXT_FRAME: &str = "Telegram sent a text WebSocket frame";
pub(crate) const NO_PASSWORD_PARAMETERS: &str = "Telegram has not supplied password parameters";
pub(crate) const PASSWORD_ALGORITHM: &str = "This Telegram password algorithm is not supported";
pub(crate) const BAD_PASSWORD_PARAMETERS: &str = "Telegram password parameters did not verify";
pub(crate) const NO_PASSWORD_PUBLIC: &str = "Telegram omitted the password public value";
pub(crate) const BAD_PASSWORD_PUBLIC: &str = "Telegram password public value did not verify";
pub(crate) const NO_PASSWORD_SESSION: &str = "Telegram omitted the password session";
pub(crate) const SESSION_ENDED: &str = "The Telegram session ended. Sign in again.";
pub(crate) const CODE_DELIVERY: &str = "Telegram requires a different code delivery method";
pub(crate) const NO_CHANNEL_HASH: &str =
    "Telegram has not supplied this channel's access hash. Refresh chats.";
pub(crate) const NO_CHANNEL_STATE: &str = "Telegram omitted the channel state";
pub(crate) const NO_CHANNEL_POSITION: &str = "Telegram omitted the channel position";
pub(crate) const UNEXPECTED_AUTH: &str = "Unexpected Telegram authentication message";
pub(crate) const NO_KEY: &str = "Missing Telegram auth key";
pub(crate) const SHORT_ENVELOPE: &str = "Short Telegram envelope";
pub(crate) const BAD_SESSION: &str = "Telegram session id did not verify";
pub(crate) const BAD_MESSAGE_LENGTH: &str = "Invalid Telegram message length";
pub(crate) const BAD_PADDING: &str = "Invalid Telegram padding";
pub(crate) const BAD_MESSAGE_ID: &str = "Invalid Telegram message id or sequence";
pub(crate) const BAD_CONTAINER: &str = "Invalid Telegram container";
pub(crate) const BAD_CONTAINER_ID: &str = "Invalid Telegram container message id or sequence";
pub(crate) const BAD_CONTAINER_LENGTH: &str = "Invalid Telegram container length";
pub(crate) const TRAILING_CONTAINER: &str = "Trailing Telegram container data";
pub(crate) const AUTH_TIMEOUT: &str = "Telegram authentication timed out";
pub(crate) const PONG_TIMEOUT: &str = "Telegram stopped answering keep-alive";
pub(crate) const NO_CHAT_HASH: &str =
    "Telegram has not supplied this chat's access hash. Refresh chats.";
pub(crate) const UNAVAILABLE: &str = "Message unavailable";
pub(crate) const SERVICE: &str = "Service message";
pub(crate) const BAD_PQ_NONCE: &str = "Invalid Telegram PQ nonce or size";
pub(crate) const UNKNOWN_RSA: &str = "Telegram's RSA key is unknown";
pub(crate) const BAD_PQ: &str = "Invalid Telegram PQ";
pub(crate) const UNFACTORED_PQ: &str = "Telegram PQ could not be factored";
pub(crate) const BAD_PQ_FACTORS: &str = "Invalid Telegram PQ factors";
pub(crate) const DH_DECLINED: &str = "Telegram declined the DH exchange";
pub(crate) const BAD_DH_LENGTH: &str = "Invalid Telegram DH answer length";
pub(crate) const BAD_DH_HASH: &str = "Telegram DH hash did not verify";
pub(crate) const BAD_PRIME: &str = "Telegram's DH prime or generator did not verify";
pub(crate) const KEY_DECLINED: &str = "Telegram declined the new auth key; reconnect to try again";
pub(crate) const INCOMPLETE_DH: &str = "DH exchange is incomplete";
pub(crate) const BAD_KEY_CONFIRMATION: &str = "Telegram auth key confirmation did not verify";
pub(crate) const BAD_NONCES: &str = "Telegram DH nonces did not verify";
pub(crate) const BAD_PUBLIC: &str = "Telegram DH public value is outside the safe range";
pub(crate) const PHOTO: &str = "photo";
pub(crate) const FILE: &str = "file";
pub(crate) const LOCATION: &str = "location";
pub(crate) const CONTACT: &str = "contact";
pub(crate) const POLL: &str = "poll";
pub(crate) const STORY: &str = "story";
pub(crate) const DICE: &str = "dice";
pub(crate) const MEDIA: &str = "media";

pub(crate) fn wait(seconds: u32) -> String {
    format!("Telegram asks to wait {seconds} seconds")
}
pub(crate) fn protocol_rejection(code: i32) -> String {
    format!("Telegram rejected a protocol message ({code})")
}
pub(crate) fn invalid_frame(length: i32) -> String {
    format!("Invalid Telegram transport frame: {length}")
}
pub(crate) fn user(id: i64) -> String {
    format!("User {id}")
}
pub(crate) fn group(id: i64) -> String {
    format!("Group {id}")
}
pub(crate) fn channel(id: i64) -> String {
    format!("Channel {id}")
}

pub(crate) const CHAT_LIST: &str = "Chats";
pub(crate) const SEARCH: &str = "Search";
pub(crate) const PICK_A_CHAT: &str = "Choose a chat to read it.";
pub(crate) const NO_MATCH: &str = "No chat by that name.";
pub(crate) const YESTERDAY: &str = "Yesterday";
pub(crate) const TODAY: &str = "Today";
pub(crate) const BACK: &str = "Back";
pub(crate) const SIGN_IN_TITLE: &str = "Sign in to Telegram";
pub(crate) const SIGN_IN_LEAD: &str = "Check the country code and enter your phone number.";
pub(crate) const PHONE_LABEL: &str = "Phone number";
pub(crate) const PHONE_EXAMPLE: &str = "+82 10 1234 5678";
pub(crate) const CODE_LEAD: &str = "We sent a code to the Telegram app on your other device.";
pub(crate) const SMS_CODE_LEAD: &str = "We sent a code to this number by SMS.";
pub(crate) const EMAIL_CODE_LEAD: &str = "We sent a code to your email.";
pub(crate) const CODE_LABEL: &str = "Code";
pub(crate) const CODE_TITLE: &str = "Enter the code";
pub(crate) const PASSWORD_TITLE: &str = "Enter your password";
pub(crate) const PASSWORD_LEAD: &str =
    "Two-step verification is on, so this account needs its password as well as the code.";
pub(crate) const PASSWORD_LABEL: &str = "Password";
pub(crate) const SIGN_IN: &str = "Sign in";
pub(crate) const OTHER_NUMBER: &str = "Use a different number";
pub(crate) fn hint(hint: &str) -> String {
    format!("Hint: {hint}")
}

pub(crate) const ACCOUNT: &str = "Account";
pub(crate) const PINNED: &str = "Pinned";
pub(crate) const PINNED_MESSAGE: &str = "Pinned message";
pub(crate) const UNREAD_MESSAGES: &str = "Unread messages";
pub(crate) const DRAFT: &str = "Draft:";
pub(crate) const YOU: &str = "You";
pub(crate) const REPLY: &str = "Reply";
pub(crate) const EDITED: &str = "edited";
pub(crate) const TYPING: &str = "typing…";
pub(crate) const VOICE: &str = "Voice message";
pub(crate) const PHOTO_WORD: &str = "Photo";
pub(crate) const OPEN_PHOTO: &str = "Open photo";
pub(crate) const CLOSE_PHOTO: &str = "Close photo";
pub(crate) const COMMENTS: &str = "Comments";
pub(crate) const GO_TO_QUOTED: &str = "Go to the quoted message";
pub(crate) const VIDEO: &str = "video";
pub(crate) const STICKER: &str = "sticker";
pub(crate) const STICKERS: &str = "Stickers";
pub(crate) const RECENT: &str = "Recent";
pub(crate) const NO_STICKERS: &str = "No stickers";
pub(crate) const READING_STICKERS: &str = "Reading stickers…";
pub(crate) const BOT: &str = "bot";
pub(crate) const ONLINE: &str = "online";
pub(crate) const SEEN_RECENTLY: &str = "last seen recently";
pub(crate) const SEEN_LAST_WEEK: &str = "last seen within a week";
pub(crate) const SEEN_LAST_MONTH: &str = "last seen within a month";
pub(crate) const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

pub(crate) fn speaker(name: &str) -> String {
    format!("{name}:")
}
pub(crate) fn is_typing(name: &str) -> String {
    format!("{name} is typing…")
}
pub(crate) fn last_seen(when: &str) -> String {
    format!("last seen {when}")
}
pub(crate) fn members(members: i32, online: i32) -> String {
    let members = match members {
        1 => "1 member".to_owned(),
        _ => format!("{members} members"),
    };
    match online > 1 {
        true => format!("{members}, {online} online"),
        false => members,
    }
}
pub(crate) fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
pub(crate) fn bytes(size: i64) -> String {
    let size = size.max(0) as f64;
    match size {
        size if size < 1024. => format!("{size} B"),
        size if size < 1024. * 1024. => format!("{:.1} KB", size / 1024.),
        size if size < 1024. * 1024. * 1024. => format!("{:.1} MB", size / 1024. / 1024.),
        size => format!("{:.1} GB", size / 1024. / 1024. / 1024.),
    }
}
pub(crate) fn duration(seconds: i32) -> String {
    let seconds = seconds.max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
pub(crate) fn joined(who: &str) -> String {
    format!("{who} joined")
}
pub(crate) fn added(who: &str, whom: &str) -> String {
    format!("{who} added {whom}")
}
pub(crate) fn left(who: &str) -> String {
    format!("{who} left")
}
pub(crate) fn removed(who: &str, whom: &str) -> String {
    format!("{who} removed {whom}")
}
pub(crate) fn created(who: &str, title: &str) -> String {
    format!("{who} created “{title}”")
}
pub(crate) fn renamed(who: &str, title: &str) -> String {
    format!("{who} renamed the chat to “{title}”")
}
pub(crate) fn pinned(who: &str) -> String {
    format!("{who} pinned a message")
}
pub(crate) fn topic_renamed(who: &str, title: &str) -> String {
    format!("{who} renamed the topic to “{title}”")
}
pub(crate) fn topic_closed(who: &str) -> String {
    format!("{who} closed the topic")
}
pub(crate) fn topic_reopened(who: &str) -> String {
    format!("{who} reopened the topic")
}
pub(crate) fn topic_icon(who: &str) -> String {
    format!("{who} changed the topic icon")
}
pub(crate) const TOPICS: &str = "Topics";
pub(crate) const NEW_TOPIC: &str = "New topic";
pub(crate) const EDIT_TOPIC: &str = "Edit topic";
pub(crate) const TOPIC_NAME: &str = "Topic name";
pub(crate) const TOPIC_COLOR: &str = "Colour";
pub(crate) const TOPIC_ICON: &str = "Icon";
pub(crate) const NO_ICON: &str = "No icon";
pub(crate) const CREATE: &str = "Create";
pub(crate) const SAVE: &str = "Save";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const TOPIC_ACTIONS: &str = "Topic actions";
pub(crate) const PIN: &str = "Pin";
pub(crate) const UNPIN: &str = "Unpin";
pub(crate) const MUTE: &str = "Mute";
pub(crate) const UNMUTE: &str = "Unmute";
pub(crate) const CLOSE_TOPIC: &str = "Close topic";
pub(crate) const REOPEN_TOPIC: &str = "Reopen topic";
pub(crate) const DELETE_TOPIC: &str = "Delete topic";
pub(crate) const TOPIC_IS_CLOSED: &str = "This topic is closed.";
pub(crate) const REOPEN: &str = "Reopen";
pub(crate) const READING_TOPICS: &str = "Reading topics…";
pub(crate) const NO_TOPICS: &str = "No topics yet";
pub(crate) const PICK_A_TOPIC: &str = "Choose a topic to read it.";
pub(crate) const COLOR_NAMES: [&str; 5] = ["Blue", "Yellow", "Violet", "Green", "Red"];
pub(crate) const COUNTRY_LABEL: &str = "Country";
pub(crate) const COUNTRY_FROM_CODE: &str = "From the number's code";
pub(crate) const NEXT: &str = "Next";
pub(crate) const SEND_BY_SMS: &str = "Send the code by SMS";
pub(crate) const SHOW_PASSWORD: &str = "Show password";

pub(crate) fn comments(count: i32) -> String {
    match count {
        0 => "Leave a comment".into(),
        1 => "1 comment".into(),
        count => format!("{count} comments"),
    }
}

pub(crate) fn forwarded(from: &str) -> String {
    match from.is_empty() {
        true => "Forwarded message".into(),
        false => format!("Forwarded from {from}"),
    }
}

pub(crate) const ARCHIVE: &str = "Archive";
pub(crate) const UNARCHIVE: &str = "Unarchive";
pub(crate) const ARCHIVED: &str = "Archived";
pub(crate) const DELETE_CHAT: &str = "Delete";
pub(crate) const LEAVE_CHAT: &str = "Leave";
pub(crate) const DELETE_CHAT_TITLE: &str = "Delete chat";
pub(crate) const CANCEL_REPLY: &str = "Cancel reply";

pub(crate) fn delete_chat_question(name: &str, leaving: bool) -> String {
    match leaving {
        true => format!("Leave {name}? It leaves your chat list too."),
        false => format!("Delete your chat with {name}? It leaves your chat list too."),
    }
}

pub(crate) fn replying_to(name: &str) -> String {
    format!("Reply to {name}")
}

//! What Email says.
pub(crate) const NAME: &str = "Email";
pub(crate) const READING: &str = "Reading";
pub(crate) const SIGNED_OUT: &str = "Sign in to read mail";
pub(crate) const SIGNED_OUT_HINT: &str = "An address is read by the accounts it was opened to.";
pub(crate) const ADDRESSES_UNREAD: &str = "Your addresses did not read";
pub(crate) const NO_ADDRESS: &str = "No address yet";
pub(crate) const NO_ADDRESS_HINT: &str =
    "The people who own this network add an address and say who reads it.";
pub(crate) const NO_ADDRESS_OWNER_HINT: &str =
    "Add one, like support@example.org. Its mail comes here, sealed to the people you pick.";
pub(crate) const PICK: &str = "Pick a mail";
pub(crate) const PICK_HINT: &str = "It opens here, with everything that was answered.";
pub(crate) const INBOX: &str = "Inbox";
pub(crate) const ARCHIVE: &str = "Archive";
pub(crate) const THREADS_UNREAD: &str = "This mail did not read";
pub(crate) const NO_MAIL: &str = "No mail yet";
pub(crate) const NOTHING_ARCHIVED: &str = "Nothing in the archive";
pub(crate) const NOTHING_ARCHIVED_HINT: &str =
    "What you archive waits here. A new answer brings it back to the inbox.";
pub(crate) const MORE: &str = "Older mail";
pub(crate) const READING_MORE: &str = "Reading older mail";
pub(crate) const MORE_UNREAD: &str = "Older mail did not read";
pub(crate) const SEALED_MAIL: &str = "Sealed mail";
pub(crate) const NO_SUBJECT: &str = "No subject";
pub(crate) const HAS_FILES: &str = "has files";
pub(crate) const UNREAD: &str = "unread";

pub(crate) const NEW_MAIL: &str = "New mail";
pub(crate) const PEOPLE: &str = "People";
pub(crate) const TO: &str = "To";
pub(crate) const TO_HINT: &str = "name@example.com";
pub(crate) const SUBJECT: &str = "Subject";
pub(crate) const TEXT: &str = "What to say";
pub(crate) const SEND: &str = "Send";
pub(crate) const ATTACH: &str = "Attach files";
pub(crate) const TO_WHOM: &str = "Say whom it goes to.";
pub(crate) const NO_WORDS: &str = "Write something first.";
pub(crate) const NOT_OPENED_YET: &str = "The mail you are answering is still opening.";

pub(crate) const THREAD_UNREAD: &str = "This mail did not read";
pub(crate) const THREAD_GONE: &str = "This mail is gone";
pub(crate) const THREAD_GONE_HINT: &str = "Someone who reads this address deleted it.";
pub(crate) const TO_ARCHIVE: &str = "Archive";
pub(crate) const OUT_OF_ARCHIVE: &str = "Move to inbox";
pub(crate) const DELETE: &str = "Delete";
pub(crate) const DELETE_ASK: &str = "Delete this mail for everyone?";
pub(crate) const DELETE_SAID: &str =
    "The whole thread goes, for everyone who reads this address, and can't be brought back.";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const BODY_UNREAD: &str = "This mail did not open";
pub(crate) const NO_TEXT: &str = "This mail has no text.";
pub(crate) const QUOTED: &str = "Show what it quotes";
pub(crate) const QUOTED_OPEN: &str = "Hide what it quotes";
pub(crate) const COPY_TEXT: &str = "Copy text";
pub(crate) const COPIED: &str = "Copied";
pub(crate) const NOT_CONFIRMED: &str = "Sender not confirmed";
pub(crate) const NOT_CONFIRMED_SAID: &str =
    "This address may not be the one that wrote this. Don't act on it alone.";

pub(crate) const SENDING: &str = "Sending";
pub(crate) const STILL_SENDING: &str = "Still on its way";
pub(crate) const STILL_SENDING_SAID: &str = "Nothing came back about it yet.";
pub(crate) const SENT: &str = "Sent";
pub(crate) const NOT_SENT: &str = "Not sent";
pub(crate) const CHANGE: &str = "Change";
pub(crate) const NOT_TAKEN: &str = "Not sent";
pub(crate) const NOT_TAKEN_SAID: &str =
    "The mail server outside could not be reached or could not open it. Nothing went out.";
pub(crate) const UNKNOWN: &str = "We can't tell if this went out";
pub(crate) const SEND_AGAIN: &str = "Send again";

pub(crate) const YOU: &str = "You";
pub(crate) const ITS_READER: &str = "its reader";
pub(crate) const WHO_READS: &str = "Who reads and answers";
pub(crate) const SEALED: &str =
    "Sealed. Only the people here open its mail, each on their own devices.";
pub(crate) const ADD_SOMEONE: &str = "Add someone";
pub(crate) const ADDING: &str = "Adding";
pub(crate) const SEARCH: &str = "Search people";
pub(crate) const READS_ALL: &str = "They will read everything that came before, too.";
pub(crate) const TAKE_OFF: &str = "Take off";
pub(crate) const TAKE_OFF_SAID: &str = "They open nothing that comes from now on. New mail waits outside until one of you who stays opens Email.";
pub(crate) const LAST_ONE: &str = "Someone has to read this address, so the last one stays.";
pub(crate) const ASK_AN_OWNER: &str = "The people who own this network say who reads it.";

pub(crate) const ADD_ADDRESS: &str = "Add an address";
pub(crate) const ADDRESS: &str = "Address";
pub(crate) const ADD: &str = "Add";
pub(crate) const ADD_ADDRESS_SAID: &str =
    "You read it first. Add the others who answer it on the next page.";
pub(crate) const NO_DOMAIN: &str = "No domain is connected yet";
pub(crate) const NO_DOMAIN_SAID: &str = "Ask an agent here to connect one: it needs the domain and its mail server, once. Then you add addresses on it.";
pub(crate) const DOMAINS_UNREAD: &str = "The connected domains did not read";

pub(crate) const NOT_YOURS_HINT: &str =
    "You can say who reads it, and add yourself, on its people page.";
pub(crate) const LOCK_OWED: &str = "New mail is waiting outside";
pub(crate) const LOCK_OWED_SAID: &str = "Someone left this address, so its lock is being changed. Mail comes in again by itself once that is done.";
pub(crate) const LOCK_FIRST: &str = "Making this address's lock";
pub(crate) const LOCK_FIRST_SAID: &str = "Mail comes in once that is done.";
pub(crate) const LOCK_AT_IT: &str = "Changing the lock";
pub(crate) const LOCK_REFUSED: &str = "This address's lock could not be changed";
pub(crate) const LOCK_UNREAD: &str = "This address's lock did not read";
pub(crate) const NO_LOCK_HERE: &str = "This device can't open this mail yet";
pub(crate) const NO_LOCK_HERE_SAID: &str =
    "Open Ducktape on another device of yours, and it opens here by itself.";
pub(crate) const OLD_APP: &str = "This app can't open sealed mail. Update it to read this address.";
pub(crate) const OLD_APP_FILES: &str = "This app can't save a sealed file. Update it to save this.";

pub(crate) const UNOPENED: &str = "This device can't open this mail.";
pub(crate) const UNREADABLE: &str = "What came is not written as a mail.";
pub(crate) const DEVICE_WAITS: &str =
    "This device waits for another one of yours to let it open this address.";
pub(crate) const NO_BLOCK: &str = "The network did not take it. Try again.";
pub(crate) const NO_ANSWER: &str = "no answer came back";
pub(crate) const TOO_FEW_BYTES: &str = "This device gave too few random bytes.";
pub(crate) const UNSEALED: &str = "It could not be sealed, so nothing left this device.";
pub(crate) const TOO_LARGE: &str = "These files are too large: a mail takes 25 MB at most.";
pub(crate) const NO_KEY_YET: &str = "This address has no lock yet. Try again once mail comes in.";
pub(crate) const NO_NUMBER: &str = "The network took it and named no number for it.";

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => format!("account {number}"),
    }
}

pub(crate) fn no_mail_hint(address: &str) -> String {
    format!("What people write to {address} comes here.")
}

pub(crate) fn not_yours(address: &str) -> String {
    format!("{address} isn't yours to read")
}

pub(crate) fn written_by(who: &str, first_words: &str) -> String {
    format!("{who}: {first_words}")
}

pub(crate) fn as_address(who: &str, address: &str) -> String {
    format!("{who} as {address}")
}

pub(crate) fn to_whom(names: &str) -> String {
    format!("to {names}")
}

pub(crate) fn also_sent_to(addresses: &str) -> String {
    format!("Also sent to {addresses}")
}

pub(crate) fn answer_too(addresses: &str) -> String {
    format!("Answer {addresses} too")
}

pub(crate) fn from_whom(address: &str) -> String {
    format!("Goes out from {address}")
}

pub(crate) fn answer(who: &str) -> String {
    format!("Answer {who}")
}

pub(crate) fn pictures_left_out(count: u32) -> String {
    let pictures = match count {
        1 => "1 picture was left out. Opening it".to_owned(),
        count => format!("{count} pictures were left out. Opening them"),
    };
    format!("{pictures} would tell the sender you read this.")
}

pub(crate) fn unknown_said(who: &str) -> String {
    format!(
        "The computer that carried it stopped before it answered. Sent again, {who} may get it twice."
    )
}

pub(crate) fn no_carrier(domain: &str) -> String {
    format!("Nothing carries mail for {domain}, so it can't go out.")
}

pub(crate) fn no_address(written: &str) -> String {
    format!("\"{written}\" isn't an address.")
}

pub(crate) fn take_off_named(who: &str) -> String {
    format!("Take {who} off")
}

pub(crate) fn take_off_ask(who: &str) -> String {
    format!("Take {who} off this address?")
}

pub(crate) fn save_named(file: &str) -> String {
    format!("Save {file}")
}

pub(crate) fn leave_out_named(file: &str) -> String {
    format!("Leave {file} out")
}

pub(crate) fn address_on(domain: &str) -> String {
    format!("support@{domain}")
}

//! Every sentence the desk shows.
pub(crate) const DESK: &str = "Inbox";
pub(crate) const WAITING_ON_YOU: &str = "Waiting on you";
pub(crate) const RESIZE_LIST: &str = "Resize the list";
pub(crate) const SAVED: &str = "Saved";
pub(crate) const ANSWERED: &str = "Answered";
pub(crate) const ANSWERED_ASKS: &str = "Answered asks";
pub(crate) const LOADING_ANSWERED: &str = "Loading what you answered…";
pub(crate) const NOTHING_ANSWERED: &str = "Nothing answered";
pub(crate) const NOTHING_ANSWERED_DETAIL: &str =
    "Once you answer an ask, here or in its thread, it is listed here, the newest first.";
pub(crate) const SHOW_MORE: &str = "Show more";
pub(crate) const SAVED_MESSAGES: &str = "Saved messages";
pub(crate) const SAVED_ACTIONS: &str = "Saved message actions";
pub(crate) const LOADING_SAVED: &str = "Loading what you saved…";
pub(crate) const NOTHING_SAVED: &str = "Nothing saved";
pub(crate) const NOTHING_SAVED_DETAIL: &str =
    "Save a message from its menu in any room, and it waits for you here.";
pub(crate) const REMOVED: &str = "Removed from Saved";
pub(crate) const UNDO: &str = "Undo";
pub(crate) const REMOVE_FROM_SAVED: &str = "Remove from saved";
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const DELETED: &str = "This message was deleted.";
pub(crate) const NOTHING_WAITING: &str = "Nothing waiting";
pub(crate) const NOTHING_WAITING_DETAIL: &str =
    "When someone asks you something in a room or a thread, it waits for you here.";
pub(crate) const LOADING: &str = "Loading what is waiting on you…";
pub(crate) const AGENT: &str = "Agent";
pub(crate) const OPEN_THREAD: &str = "Open the thread";
pub(crate) const BLOCKED: &str = "Blocked";
pub(crate) const RECOMMENDED: &str = "Recommended";
pub(crate) const ASKED_BACK: &str = "Asked back";
pub(crate) const ASK_BACK: &str = "Ask back";
pub(crate) const KEEP_ANSWER: &str = "Keep as answer";
pub(crate) const ANSWER_FIELD: &str = "Answer in your own words, or ask back";
pub(crate) const KEEP: &str = "Keep";
pub(crate) const ANSWER_OR_ASK: &str = "Answer or ask";
pub(crate) const LATER: &str = "Later";
pub(crate) const DISMISS: &str = "Dismiss";
pub(crate) const NEXT: &str = "Next";
pub(crate) const PREVIOUS_ASK: &str = "Previous ask";
pub(crate) const NEXT_ASK: &str = "Next ask";
pub(crate) const ALL_ASKS: &str = "All asks";
pub(crate) const OPEN_ASK: &str = "No options: answer in your own words, or ask back.";
pub(crate) const SEALED_ANSWER: &str =
    "This conversation is sealed, so Inbox can't answer it: answer in the thread.";

pub(crate) fn not_sent(said: &str) -> String {
    format!("Not sent: {said}")
}

pub(crate) fn not_dismissed(said: &str) -> String {
    format!("Not dismissed: {said}")
}

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

pub(crate) fn waiting_count(threads: usize, asks: usize) -> String {
    format!(
        "{} · {} · blocked first, then oldest",
        plural_of(threads, "thread", "threads"),
        plural_of(asks, "ask", "asks")
    )
}

pub(crate) fn plural_of(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

pub(crate) fn ask_of(at: usize, asks: usize) -> String {
    format!("Ask {} of {asks}", at + 1)
}

pub(crate) fn waiting_on(name: &str) -> String {
    format!("Waiting on {name}")
}

pub(crate) fn waiting_card(name: &str) -> String {
    format!("You asked {name} back. This ask stays open until you answer it with the rest.")
}

pub(crate) fn earlier_replies(count: usize) -> String {
    plural_of(count, "earlier reply", "earlier replies")
}

pub(crate) fn answered_of(picked: usize, asks: usize) -> String {
    format!("{picked} of {asks} answered")
}

pub(crate) fn send_answers(picked: usize, asks: usize) -> String {
    match picked {
        _ if asks == 1 => "Send answer".into(),
        0 => "Send answers".into(),
        all if all == asks => format!("Send {}", plural_of(asks, "answer", "answers")),
        some => format!("Send {some} of {asks} answers"),
    }
}

pub(crate) fn your_answer(words: &str) -> String {
    format!("Your answer: {words}")
}

pub(crate) fn in_reply_to(author: &str) -> String {
    format!("In reply to {author}")
}

pub(crate) fn waited(ago: &str) -> String {
    format!("{ago} waiting")
}

pub(crate) fn answered_ago(ago: &str) -> String {
    format!("Answered {ago}")
}

pub(crate) fn asked_in(author: &str, place: &str) -> String {
    format!("{author} asked in {place}")
}

pub(crate) fn saved_ago(ago: &str) -> String {
    format!("Saved {ago}")
}

pub(crate) fn saved_label(author: &str, place: &str) -> String {
    format!("{author} in {place}")
}

pub(crate) fn open_in(place: &str) -> String {
    format!("Open in {place}")
}

pub(crate) fn not_saved(said: &str) -> String {
    format!("Saved didn't change: {said}")
}

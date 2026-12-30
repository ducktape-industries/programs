//! The controls of a message's row in the order they are drawn: the cells the arrows step through
//! after its words. The action strip's come last wherever it lies, since it comes and goes and no
//! other control may change its number by that. A drawn control asks here whether the arrows are on
//! it, a key which control a cell is.
use conversations_contract::frame::Slot;

use crate::message::ChatMessage;
use crate::threads_open::StripShows;
use crate::ui::reply_mark::ThreadButton;
use crate::{Control, Conversation, Pane};

pub(super) struct Cells {
    active: Option<usize>,
    controls: Vec<Control>,
}

impl Cells {
    pub(super) fn of(
        chat: &Conversation,
        message: &ChatMessage,
        pane: Pane,
        active: Option<usize>,
    ) -> Self {
        let controls = active.map(|_| controls(chat, message, pane));
        Self {
            active,
            controls: controls.unwrap_or_default(),
        }
    }

    pub(super) fn on_the_words(&self) -> bool {
        self.active == Some(0)
    }

    pub(super) fn on(&self, control: &Control) -> bool {
        self.active() == Some(control)
    }

    pub(super) fn active(&self) -> Option<&Control> {
        self.controls.get(self.active?.checked_sub(1)?)
    }
}

pub(crate) fn controls(chat: &Conversation, message: &ChatMessage, pane: Pane) -> Vec<Control> {
    let accessory = |slot| {
        let pressed = crate::ui::accessory::pressable(chat, message, slot);
        pressed.then(|| crate::ui::accessory::control(message, slot))
    };
    let lock = crate::ui::proof::lock(chat, message);
    let mut controls = Vec::new();
    match message.show_author {
        _ if chat.floats => {}
        true => {
            let has_a_name = !crate::ui::full::is_own(chat, message);
            let name = message.from.account().filter(|_| has_a_name);
            controls.extend(name.map(Control::Profile));
            controls.extend(crate::origins::control(message));
            controls.extend((lock.filter(|lock| lock.opens)).map(|_| Control::Proof));
            let block = chat.post_debug.block(message.height);
            controls.extend(block.map(crate::links::block_link).map(Control::Height));
            controls.extend(accessory(Slot::Byline));
        }
        false => match lock {
            Some(lock) => controls.extend(lock.opens.then_some(Control::Proof)),
            None => controls.extend(accessory(Slot::Gutter)),
        },
    }
    controls.extend(crate::ui::story::controls(chat, message));
    let post = message.system.as_ref();
    let door = post.and_then(|post| super::program_door(chat, message, post));
    controls.extend(door.map(Control::ProgramOpen));
    if let Some(card) = chat.proposal(message) {
        let verbs = crate::ui::proposal::verbs(&card);
        controls.extend(verbs.into_iter().map(|verb| verb.control));
    }
    let folds = crate::folds::toggle(chat, pane, message).is_some();
    controls.extend(folds.then(|| Control::Fold(message.id.clone())));
    controls.extend(accessory(Slot::Under));
    let marks = match crate::ui::strip::stands(chat) {
        true => Vec::new(),
        false => crate::working::who_is_beside(chat, pane, message),
    };
    let work = |(agent, conversation)| Control::Work {
        agent,
        conversation,
    };
    controls.extend(marks.into_iter().map(work));
    let offered = chat.offered(pane, message.seq);
    if offered.react && !message.reactions.is_empty() {
        controls.extend(message.reactions.iter().map(super::reacts_with));
        controls.extend(chat.opens_over().then_some(Control::AddReaction));
    }
    let replies = ThreadButton::stands(chat, message, pane);
    controls.extend(replies.then(|| Control::Replies(message.in_thread())));
    let standing = !message.pending && !message.deleted;
    let has_a_strip = standing && !chat.floats;
    if has_a_strip && chat.strip_shows(pane, message.seq) == StripShows::Always {
        controls.extend((offered.thread).then(|| Control::Thread(message.in_thread())));
        controls.extend(offered.react.then_some(Control::ThumbsUp));
        let picks = offered.react && chat.opens_over();
        controls.extend(picks.then_some(Control::React));
        controls.extend((chat.may_save(pane, message.seq)).then_some(Control::Save));
        controls.extend(chat.opens_over().then_some(Control::More));
    }
    controls
}

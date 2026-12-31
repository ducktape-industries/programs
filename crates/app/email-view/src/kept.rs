//! How a reader has their inboxes stand, shared across their account's devices through files-sealed
//! settings: the addresses they pinned, the order of the others, and the agent they showed a mail to last.
use files_sealed::settings::{self, Kind, Seat, Shared, Sharing, Write};
use view::prelude::*;

use crate::Email;
use crate::inboxes::Arranged;

const PROGRAM: &str = "email";
const PINNED: &str = "pinned";
const ORDER: &str = "order";
const SHOWN_LAST: &str = "shown_last";

impl Sharing for Email {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, _: Vec<String>, cx: &mut Context<Self>) {
        self.read_pinned(cx);
        cx.notify();
    }

    fn shared_loaded(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Email {
    pub(crate) fn arranged(&self) -> Arranged {
        let list = |key: &str| self.shared.value(key).unwrap_or_default();
        Arranged {
            pinned: list(PINNED),
            order: list(ORDER),
        }
    }

    pub(crate) fn load_kept(&mut self, session: &Session, cx: &mut Context<Self>) {
        let fields = [
            settings::field(PINNED, Kind::TextList),
            settings::field(ORDER, Kind::TextList),
            settings::field(SHOWN_LAST, Kind::Number),
        ];
        let seat = Seat::of(session);
        if let Err(refusal) = Shared::open(self, PROGRAM, fields.to_vec(), seat, cx) {
            cx.log_refused("opening the shared settings of Email", &refusal);
        }
    }

    pub(crate) fn arrange(&mut self, to: Arranged, cx: &mut Context<Self>) {
        let Arranged { pinned, order } = to;
        let items = [(PINNED, pinned), (ORDER, order)];
        let items = items.map(|(key, list)| (key.to_owned(), Some(settings::encode(&list))));
        if let Err(refusal) = Shared::edit(self, Write::Edit, items.to_vec(), cx) {
            cx.log_refused("keeping how the inboxes stand", &refusal);
        }
    }

    pub(crate) fn shown_last(&self) -> Option<u64> {
        self.shared.value(SHOWN_LAST)
    }

    pub(crate) fn keep_shown_last(&mut self, agent: u64, cx: &mut Context<Self>) {
        let item = (SHOWN_LAST.to_owned(), Some(settings::encode(&agent)));
        if let Err(refusal) = Shared::edit(self, Write::Edit, vec![item], cx) {
            cx.log_refused("keeping whom a mail was shown to", &refusal);
        }
    }
}

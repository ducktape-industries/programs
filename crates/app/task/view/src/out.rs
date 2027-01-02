//! How far what a person sent of a task is. It is over once the task was read again with it: until then
//! the screen shows what stood before, so its line stays busy, and the read it awaits asks anew, for
//! an answer kept from before says nothing of it.
use view::prelude::*;

pub(crate) enum Out {
    Sent { _ends: Task<()> },
    Landed,
    Read,
}

impl Out {
    pub(crate) fn lands(&mut self) {
        *self = Out::Landed;
    }

    pub(crate) fn awaits_a_read(&self) -> bool {
        matches!(self, Out::Landed)
    }

    pub(crate) fn begins_a_read(&mut self) {
        if self.awaits_a_read() {
            *self = Out::Read;
        }
    }

    pub(crate) fn is_read(&self) -> bool {
        matches!(self, Out::Read)
    }
}

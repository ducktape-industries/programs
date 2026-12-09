//! Whether the open conversation takes thread replies: its resource's program says so with
//! conversations' Threads switch, read once for each program a conversation opens under.
use conversations::Switch;
use view::prelude::*;

use crate::Chat;

impl Chat {
    pub(crate) fn settle_switches(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let program = crate::place::resource(&room.id).program;
        if self.switches.contains_key(&program) {
            return;
        }
        let read = cx.host().query(conversations::ask::Switches {
            program: program.clone(),
        });
        let landed = program.clone();
        let reading = cx.land(read, move |chat, read, cx| {
            chat.switches.insert(landed, read.into());
            cx.notify();
            chat.settle(crate::settle::Moved::PLACE, cx);
        });
        self.switches.insert(program, Loadable::Loading(reading));
    }

    pub(crate) fn takes_threads(&self) -> Option<bool> {
        let room = self.room.as_ref()?;
        let program = crate::place::resource(&room.id).program;
        let switches = self.switches.get(&program)?.ready()?;
        let threads = switches
            .iter()
            .find(|(switch, _)| *switch == Switch::Threads);
        threads.map(|(_, on)| *on)
    }
}

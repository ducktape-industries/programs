//! Files holds its program's personal folder key as every view that shares settings does, with no
//! setting of its own: holding the key is what opens the user files on this device, and the view
//! reads the open page again once it holds it.
use files_sealed::settings::{FILES, Seat, Shared, Sharing};
use view::prelude::*;

use crate::Files;

impl Sharing for Files {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, _keys: Vec<String>, _cx: &mut Context<Self>) {}

    fn shared_held(&mut self, held: bool, cx: &mut Context<Self>) {
        let arrived = held && !self.folder_held;
        self.folder_held = held;
        if arrived {
            self.read_page(cx);
        }
    }
}

impl Files {
    pub(crate) fn share(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        self.folder_held = false;
        if let Err(refusal) = Shared::open(self, FILES, Vec::new(), seat, cx) {
            cx.log_refused("holding the personal folder key", &refusal);
        }
    }
}

//! Files holds its program's personal folder key as every view that shares settings does. Its one
//! setting is the passwords of the links its reader made (shareable-view): holding the key is what opens
//! the user files on this device, and the view reads the open page again once it holds it, and once a new
//! folder a person started stands.
use files_sealed::settings::{FILES, Seat, Shared, Sharing};
use view::prelude::*;

use crate::Files;
use crate::sealing::Stands;
use crate::state::Note;

impl Sharing for Files {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, _keys: Vec<String>, _cx: &mut Context<Self>) {}

    fn shared_started(&mut self, ended: Result<(), Error>, cx: &mut Context<Self>) {
        let Some(page) = self.out.page_that_starts_a_folder().map(str::to_owned) else {
            return;
        };
        match ended {
            Ok(()) => self.out.lands(&page),
            Err(refusal) => {
                self.out.ends(&page);
                self.note = Some(Note::Refused(design::sentence(&refusal)));
                self.read_page(cx);
            }
        }
        cx.notify();
    }

    fn shared_held(&mut self, held: bool, cx: &mut Context<Self>) {
        let is_new = held && !self.folder_held;
        self.folder_held = held;
        let opens = is_new || (held && self.awaits_the_folder_key());
        let page = self.page().path();
        let is_read_again = opens || self.out.awaits_a_read(&page);
        if is_read_again {
            self.read_page(cx);
        }
    }
}

impl Files {
    fn awaits_the_folder_key(&self) -> bool {
        let shown = self.folder_shown().ready();
        let seal = shown.and_then(|shown| shown.sealed.as_ref());
        seal.is_some_and(|seal| seal.stands == Stands::FolderKey)
    }

    pub(crate) fn share(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        self.folder_held = false;
        if let Err(refusal) = Shared::open(self, FILES, vec![shareable_view::kept()], seat, cx) {
            cx.log_refused("holding the personal folder key", &refusal);
        }
    }
}

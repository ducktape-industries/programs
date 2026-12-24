//! The faces a spec names by account number. A spec holds a number and nothing of whose it is, so
//! each is asked of the view's own accounts the first time a chart draws it, and the screens are
//! drawn again as names and pictures come.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use view::faces::Wearer;
use view::prelude::*;

use crate::surface::Surfaces;

#[derive(Default)]
pub(crate) struct Met {
    worn: BTreeMap<u64, Wearer>,
    accounts: Option<view::faces::Faces>,
}

pub(crate) type Faces = Rc<RefCell<Met>>;

impl Met {
    pub(crate) fn of(&mut self, number: u64) -> Wearer {
        let worn = self.worn.entry(number);
        worn.or_insert_with(Wearer::unknown).clone()
    }
}

impl Surfaces {
    pub fn wear<V: View>(&self, accounts: &view::faces::Faces, cx: &mut Context<V>) {
        let before = self.faces().borrow_mut().accounts.replace(accounts.clone());
        let pictures = accounts.portraits();
        let followed = before.is_some_and(|before| before.portraits() == pictures);
        if let Some(pictures) = pictures.filter(|_| !followed) {
            let surfaces = self.clone();
            cx.observe(pictures, move |_, _, cx| surfaces.read_the_named(cx))
                .detach();
        }
        self.read_the_named(cx);
    }

    pub(crate) fn read_the_named<V: View>(&self, cx: &mut Context<V>) {
        let faces = self.faces();
        let named: Vec<u64> = faces.borrow().worn.keys().copied().collect();
        let accounts = faces.borrow().accounts.clone();
        let Some(accounts) = accounts.filter(|_| !named.is_empty()) else {
            return;
        };
        let named = named.into_iter();
        let worn: BTreeMap<u64, Wearer> = named
            .map(|number| (number, accounts.of(number, cx)))
            .collect();
        if faces.borrow().worn == worn {
            return;
        }
        faces.borrow_mut().worn = worn;
        self.draw_again();
        cx.notify();
    }
}

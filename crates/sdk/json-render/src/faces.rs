//! The faces a spec names by account number. A spec holds a number and nothing of whose it is, so
//! each is read the first time a chart draws it, and the screens are drawn again as names and
//! pictures come.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use view::Entity;
use view::faces::{Portraits, Wearer};
use view::prelude::*;

use crate::surface::Surfaces;

#[derive(Default)]
pub(crate) struct Met {
    worn: BTreeMap<u64, Wearer>,
    portraits: Option<Entity<Portraits>>,
}

pub(crate) type Faces = Rc<RefCell<Met>>;

impl Met {
    pub(crate) fn of(&mut self, number: u64) -> Wearer {
        let worn = self.worn.entry(number);
        worn.or_insert_with(Wearer::unknown).clone()
    }
}

impl Surfaces {
    pub(crate) fn read_the_named<V: View>(&self, cx: &mut Context<V>) {
        let faces = self.faces();
        let named: Vec<u64> = faces.borrow().worn.keys().copied().collect();
        if named.is_empty() {
            return;
        }
        let held = faces.borrow().portraits.clone();
        let portraits = held.unwrap_or_else(|| self.portraits(cx));
        let worn: BTreeMap<u64, Wearer> = portraits.update(cx, |portraits, cx| {
            let named = named.into_iter();
            named
                .map(|number| (number, portraits.worn_by(number, cx)))
                .collect()
        });
        if faces.borrow().worn == worn {
            return;
        }
        faces.borrow_mut().worn = worn;
        self.draw_again();
        cx.notify();
    }

    fn portraits<V: View>(&self, cx: &mut Context<V>) -> Entity<Portraits> {
        let portraits = cx.new(|_| Portraits::default());
        let surfaces = self.clone();
        cx.observe(&portraits, move |_, _, cx| surfaces.read_the_named(cx))
            .detach();
        self.faces().borrow_mut().portraits = Some(portraits.clone());
        portraits
    }
}

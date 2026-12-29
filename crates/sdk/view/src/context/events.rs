//! What an entity tells the entities that hear it: `cx.notify()` its observers, `cx.emit(event)` its
//! subscribers, and what a global's observers hear as it is set and a pane's as the host draws it or
//! stops. Raised during an update and delivered once the outermost update is done, when no entity is
//! borrowed, so a parent that hears its child may update the child back. However often an entity
//! notified by then, its observers hear it once. An entity no handle holds any more is heard by no one,
//! and what was kept for it goes. Who hears runs under the press that raised it.
use super::App;
use crate::host::Press;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum About {
    Notified(u64),
    Emitted(u64, TypeId),
    Global(TypeId),
    Drawn,
}

impl About {
    fn is_of(self, gone: &[u64]) -> bool {
        match self {
            Self::Notified(entity) | Self::Emitted(entity, _) => gone.contains(&entity),
            Self::Global(_) | Self::Drawn => false,
        }
    }
}

type Hear = Rc<RefCell<dyn FnMut(&dyn Any, &mut App)>>;

enum Raised {
    Told(About, Box<dyn Any>),
    Deferred(Box<dyn FnOnce(&mut App)>),
}

struct Hearer {
    id: u64,
    about: About,
    hear: Hear,
}

#[derive(Default)]
pub(crate) struct Events {
    next: Cell<u64>,
    hearers: RefCell<Vec<Hearer>>,
    raised: RefCell<VecDeque<(Option<Press>, Raised)>>,
    standing: RefCell<BTreeSet<About>>,
    released: RefCell<Vec<u64>>,
    depth: Cell<usize>,
}

impl Events {
    pub(crate) fn listen(
        &self,
        about: About,
        hear: impl FnMut(&dyn Any, &mut App) + 'static,
    ) -> u64 {
        let id = self.next.get();
        self.next.set(id + 1);
        self.hearers.borrow_mut().push(Hearer {
            id,
            about,
            hear: Rc::new(RefCell::new(hear)),
        });
        id
    }

    pub(crate) fn forget(&self, id: u64) {
        let gone = {
            let mut hearers = self.hearers.borrow_mut();
            let at = hearers.iter().position(|hearer| hearer.id == id);
            at.map(|at| hearers.remove(at))
        };
        drop(gone);
    }

    fn is_heard(&self, about: About) -> bool {
        let hearers = self.hearers.borrow();
        hearers.iter().any(|hearer| hearer.about == about)
    }

    pub(crate) fn raise(&self, about: About, press: Option<Press>) {
        if self.is_heard(about) && self.standing.borrow_mut().insert(about) {
            let told = Raised::Told(about, Box::new(()));
            self.raised.borrow_mut().push_back((press, told));
        }
    }

    pub(crate) fn emit(&self, about: About, event: impl Any, press: Option<Press>) {
        if self.is_heard(about) {
            let told = Raised::Told(about, Box::new(event));
            self.raised.borrow_mut().push_back((press, told));
        }
    }

    fn defer(&self, run: impl FnOnce(&mut App) + 'static, press: Option<Press>) {
        let deferred = Raised::Deferred(Box::new(run));
        self.raised.borrow_mut().push_back((press, deferred));
    }

    pub(crate) fn release(&self, entity: u64) {
        self.released.borrow_mut().push(entity);
    }
}

impl App {
    pub(crate) fn update<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        let is_outermost = self.inner.events.depth.get() == 0;
        self.update_unheard(|app| {
            let result = f(app);
            if is_outermost {
                app.deliver();
            }
            result
        })
    }

    pub(crate) fn update_unheard<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        let depth = self.inner.events.depth.get();
        self.inner.events.depth.set(depth + 1);
        let result = f(self);
        self.inner.events.depth.set(depth);
        result
    }

    /// Runs `f` once the update under way is done and no entity is borrowed.
    #[track_caller]
    pub fn defer(&mut self, f: impl FnOnce(&mut App) + 'static) {
        if self.inner.drawing.refuses("cx.defer") {
            return;
        }
        self.update(|app| app.inner.events.defer(f, app.inner.host.press()));
    }

    fn deliver(&mut self) {
        loop {
            self.release_dropped_entities();
            let raised = self.inner.events.raised.borrow_mut().pop_front();
            let Some((press, raised)) = raised else {
                return;
            };
            self.host().under(press, || match raised {
                Raised::Deferred(run) => run(self),
                Raised::Told(about, event) => self.tell(about, &*event),
            });
        }
    }

    fn tell(&mut self, about: About, event: &dyn Any) {
        let inner = self.inner.clone();
        let events = &inner.events;
        events.standing.borrow_mut().remove(&about);
        let hearers: Vec<(u64, Hear)> = (events.hearers.borrow().iter())
            .filter(|hearer| hearer.about == about)
            .map(|hearer| (hearer.id, hearer.hear.clone()))
            .collect();
        for (id, hear) in hearers {
            let listens = (events.hearers.borrow().iter()).any(|hearer| hearer.id == id);
            if listens {
                (hear.borrow_mut())(event, self);
            }
        }
    }

    fn release_dropped_entities(&mut self) {
        let gone = std::mem::take(&mut *self.inner.events.released.borrow_mut());
        if gone.is_empty() {
            return;
        }
        let mut hearers = self.inner.events.hearers.borrow_mut();
        let unheard: Vec<Hearer> = hearers
            .extract_if(.., |hearer| hearer.about.is_of(&gone))
            .collect();
        drop(hearers);
        drop(unheard);
    }
}

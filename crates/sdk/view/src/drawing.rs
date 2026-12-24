//! Whether the view is being drawn. A draw reads the state and does nothing else: what a person,
//! an answer or a block moved goes into the state where it is heard. A notify made in a draw is
//! dropped, as gpui drops it; a debug build fails at it, and at what a draw asks, tells or starts.
use std::cell::Cell;

pub(crate) struct Drawing {
    now: Cell<bool>,
    checks: Cell<bool>,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            now: Cell::new(false),
            checks: Cell::new(cfg!(debug_assertions)),
        }
    }
}

impl Drawing {
    pub fn begin(&self) {
        self.now.set(true);
    }

    pub fn end(&self) {
        self.now.set(false);
    }

    pub fn is_on(&self) -> bool {
        self.now.get()
    }

    pub fn checks(&self) -> bool {
        self.checks.get()
    }

    pub fn set_checks(&self, checks: bool) {
        self.checks.set(checks);
    }

    #[track_caller]
    pub fn refuses(&self, act: &str) -> bool {
        let refused = self.now.get();
        assert!(
            !refused || !self.checks.get(),
            "{act} while the view is drawn: a render reads the state and nothing else, so do it \
             where what it answers to is heard"
        );
        refused
    }
}

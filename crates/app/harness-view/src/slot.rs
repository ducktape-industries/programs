//! One read of many that together make a page: what it last answered, why it was refused since, and
//! the question that stands for it.
use view::prelude::*;

pub(crate) struct Slot<T> {
    pub(crate) read: Option<T>,
    pub(crate) refused: Option<Error>,
    pub(crate) follows: Option<Task<()>>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            read: None,
            refused: None,
            follows: None,
        }
    }
}

impl<T> Slot<T> {
    pub(crate) fn land(&mut self, read: Result<T, Error>) {
        match read {
            Ok(read) => {
                self.read = Some(read);
                self.refused = None;
            }
            Err(refusal) => self.refused = Some(refusal),
        }
    }

    pub(crate) fn stands(&self) -> bool {
        self.follows.is_some() && self.refused.is_none()
    }
}

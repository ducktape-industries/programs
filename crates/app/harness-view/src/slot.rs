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

impl<T> From<Option<T>> for Slot<T> {
    fn from(read: Option<T>) -> Self {
        Self {
            read,
            ..Self::default()
        }
    }
}

impl<T: PartialEq> Slot<T> {
    /// Says whether the answer says otherwise than what stood.
    pub(crate) fn land(&mut self, read: Result<T, Error>) -> bool {
        match read {
            Ok(read) => {
                let was_refused = self.refused.take().is_some();
                let says_otherwise = was_refused || self.read.as_ref() != Some(&read);
                self.read = Some(read);
                says_otherwise
            }
            Err(refusal) => {
                let says_otherwise = self.refused.as_ref() != Some(&refusal);
                self.refused = Some(refusal);
                says_otherwise
            }
        }
    }
}

impl<T> Slot<T> {
    pub(crate) fn is_heard(&self) -> bool {
        self.read.is_some() || self.refused.is_some()
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.follows.is_some() || self.refused.is_some()
    }

    pub(crate) fn stands(&self) -> bool {
        self.follows.is_some() && self.refused.is_none()
    }

    pub(crate) fn rest(&mut self) {
        self.refused = None;
        self.follows = None;
    }
}

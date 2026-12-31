//! A feed that is encrypted, for a view that has its key opened: what comes before the key does waits.
use sealed_words::feed::{Begun, Frames, Hearing, Key, Said};
use view::prelude::*;

#[derive(Default)]
pub(super) struct Encrypted {
    frames: Frames,
    begun: Option<Begun>,
    hearing: Option<Hearing>,
    waiting: Vec<Vec<u8>>,
    /// Held for as long as its answer is wanted.
    pub(super) asked: Option<Task<()>>,
}

impl Encrypted {
    /// Takes in more of the feed, cut anywhere, and answers the words it says by it.
    pub(super) fn take(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        for frame in self.frames.read(bytes) {
            match self.begun {
                Some(_) => self.waiting.push(frame),
                None => self.begun = Begun::read(&frame),
            }
        }
        self.read()
    }

    /// How it began, until its key is asked for.
    pub(super) fn unasked(&self) -> Option<&Begun> {
        self.begun.as_ref().filter(|_| self.asked.is_none())
    }

    /// The words it said until its key came.
    pub(super) fn opened(&mut self, key: &Key) -> Vec<Vec<u8>> {
        self.hearing = self.begun.as_ref().map(|begun| begun.hears(key));
        self.read()
    }

    fn read(&mut self) -> Vec<Vec<u8>> {
        let Some(hearing) = &mut self.hearing else {
            return Vec::new();
        };
        let said = self.waiting.drain(..);
        let said = said.filter_map(|frame| match hearing.read(&frame)? {
            Said::Words(words) => Some(words),
            Said::Answer(_) => None,
        });
        said.collect()
    }
}

/// The call that posts the reply's text: its key goes by the agent, the conversation and that call.
pub(super) fn call_of(begun: &Begun) -> Option<String> {
    let mut named = begun.item.split('/').skip(2);
    named.next().map(str::to_owned)
}

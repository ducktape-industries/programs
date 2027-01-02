//! A room as new code takes it over from the code before, and as a pane opened again takes it from
//! the one that was shut. Nothing in it is entered anew: its rows and its open threads are in the
//! view's state, and so is where the reader stands in each list (`Stood`), so the first picture is the
//! last one, and a field drawn within a row keeps the keys and what is being composed in it. What is
//! read again joins the rows it finds.
use std::cell::RefCell;
use std::rc::Rc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::prelude::*;

use crate::room::{Lands, names_a_message, room_of};
use crate::{Aim, Conversation, Drawn, Shape};

/// What of a list's [`Drawn`] new code goes on from. The rows of a tag are read anew, so there it is
/// the row the reader stood at before the tag.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Stood {
    at: Option<Aim>,
    before_a_tag: Option<Aim>,
    opened_on: Option<u64>,
    was_laid: bool,
}

impl Stood {
    fn in_the_list(drawn: &Drawn) -> Self {
        let is_of_a_tag = matches!(drawn.list, Some((Shape::Tagged, _)));
        Self {
            at: drawn.reader_stands().filter(|_| !is_of_a_tag),
            before_a_tag: drawn.stood_before_a_tag.clone(),
            opened_on: drawn.opened_on,
            was_laid: drawn.is_laid() && !is_of_a_tag,
        }
    }

    fn goes_on(self) -> Drawn {
        Drawn {
            aim: self.at,
            stood_before_a_tag: self.before_a_tag,
            opened_on: self.opened_on,
            was_laid: self.was_laid,
            ..Drawn::default()
        }
    }
}

pub(crate) fn serialize<S: Serializer>(
    drawn: &Rc<RefCell<Drawn>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    view::undrawn::serialize(&Stood::in_the_list(&drawn.borrow()), s)
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Rc<RefCell<Drawn>>, D::Error> {
    let stood: Stood = view::undrawn::deserialize(d)?;
    Ok(Rc::new(RefCell::new(stood.goes_on())))
}

impl Conversation {
    /// Runs once, at the head of the first `settle`. The pane's size is told by then, and a room read anew
    /// reads as many rows as it holds. No list is laid out yet: that takes the place it is to stand at, and
    /// leaves one behind where none was known.
    pub(crate) fn take_over(&mut self, cx: &mut Context<Self>) {
        self.today = cx.timed(crate::message::day_of);
        let Some(room) = &self.room else { return };
        let (id, target) = (room.id.clone(), room.target);
        let threads: Vec<(u64, u64)> = (room.threads.values())
            .map(|thread| (thread.root, thread.target))
            .collect();
        if self.alone().is_none() {
            match self.stands_in_its_room() {
                true => self.goes_on_in_its_room(cx),
                false => self.open_at(id, target, cx),
            }
        }
        for (root, target) in threads {
            match self.stands_in_its_thread(root) {
                true => self.goes_on_in_its_thread(root),
                false => self.read_thread(root, target, cx),
            }
        }
        cx.notify();
    }

    /// Whether the room's rows are read and it is known where the reader stands among them, which the
    /// state of older code does not say.
    fn stands_in_its_room(&self) -> bool {
        let drawn = self.timeline_drawn.borrow();
        let is_known = drawn.reader_stands().is_some() || drawn.stood_before_a_tag.is_some();
        let rows = self.room.as_ref().and_then(|room| room.messages.ready());
        rows.is_some_and(|rows| rows.is_empty() || is_known)
    }

    fn stands_in_its_thread(&self, root: u64) -> bool {
        let thread = self.thread(root);
        thread.is_some_and(|thread| thread.replies.ready().is_some())
    }

    fn goes_on_in_its_room(&mut self, cx: &mut Context<Self>) {
        let room = room_of(self);
        room.settle();
        room.read_placement(cx);
        if let Some(landing) = room.lands.as_ref().map(Lands::on) {
            self.land_once_read(landing, cx);
        }
    }

    fn goes_on_in_its_thread(&self, root: u64) {
        if let Some(thread) = self.thread(root).filter(|thread| thread.target == 0) {
            thread.drawn.borrow_mut().aim.get_or_insert(Aim::End);
        }
    }

    /// The route a pane is opened with is told to the view that takes up the state of the pane before
    /// it too. Where it names the place that view stands in, and no message there, the reader is
    /// there.
    pub(crate) fn stands_where_it_is_opened(
        &self,
        place: &str,
        seq: u64,
        thread: Option<u64>,
    ) -> bool {
        let is_here = (self.room.as_ref()).is_some_and(|room| room.id == place)
            && self.routed_thread == thread;
        let stands = match thread {
            Some(root) => self.stands_in_its_thread(root),
            None => self.stands_in_its_room(),
        };
        is_here && stands && !names_a_message(seq, thread) && !self.opens_latest
    }
}

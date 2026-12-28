//! What goes by itself once there was time to read it. A line keeps how long it still stands for as
//! long as it is drawn, and the host's clock is followed only while one is up in a pane that is drawn.
//! An app in the background ticks no view, so what came while nobody looked still has its time once
//! somebody does. A host that gives the view no clock leaves the line up, for the reader to put away.
use crate::methods::ClockTicks;
use crate::{App, AppContext, SharedString, Task, Window};
use futures::StreamExt;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

const BEAT: Duration = Duration::from_secs(1);

type Goes = Rc<dyn Fn(&(), &mut Window, &mut App)>;

struct Line {
    words: SharedString,
    beats_left: Cell<u128>,
    goes: RefCell<Goes>,
}

#[derive(Default)]
pub(crate) struct Lines {
    up: RefCell<Vec<Weak<Line>>>,
    clock: RefCell<Option<Task<()>>>,
}

impl Lines {
    fn takes(&self, line: &Rc<Line>) {
        let mut up = self.up.borrow_mut();
        let is_it = |up: &Weak<Line>| std::ptr::eq(up.as_ptr(), Rc::as_ptr(line));
        if !up.iter().any(is_it) {
            up.push(Rc::downgrade(line));
        }
    }

    fn are_up(&self) -> bool {
        let mut up = self.up.borrow_mut();
        up.retain(|line| line.upgrade().is_some_and(|line| line.beats_left.get() > 0));
        !up.is_empty()
    }

    fn read_by_now(&self) -> Vec<Goes> {
        let up: Vec<Rc<Line>> = self.up.borrow().iter().filter_map(Weak::upgrade).collect();
        let standing = up.iter().filter(|line| line.beats_left.get() > 0);
        let read = standing.filter(|line| {
            line.beats_left.set(line.beats_left.get() - 1);
            line.beats_left.get() == 0
        });
        read.map(|line| line.goes.borrow().clone()).collect()
    }
}

impl App {
    /// Where an element is lowered: `goes` runs once `words` stood there for `stands`. Other words
    /// in the same place stand for a time of their own.
    pub(crate) fn goes_once_read(
        &mut self,
        words: SharedString,
        stands: Duration,
        goes: impl Fn(&(), &mut Window, &mut App) + 'static,
    ) {
        let goes: Goes = Rc::new(goes);
        let says_the_same = |line: &Line| line.words == words;
        let line = self.keeps_while_drawn(says_the_same, |_| Line {
            words: words.clone(),
            beats_left: Cell::new(stands.as_millis().div_ceil(BEAT.as_millis())),
            goes: RefCell::new(goes.clone()),
        });
        line.goes.replace(goes);
        self.inner.once_read.takes(&line);
    }

    /// Follows the clock from the first line that is up in a pane that `is_drawn` to the last, and
    /// says whether it began or stopped.
    pub(crate) fn keeps_time(&mut self, is_drawn: bool) -> bool {
        let runs = is_drawn & self.inner.once_read.are_up();
        let is_running = self.inner.once_read.clock.borrow().is_some();
        if runs == is_running {
            return false;
        }
        let clock = runs.then(|| self.follows_the_clock());
        self.inner.once_read.clock.replace(clock);
        true
    }

    fn follows_the_clock(&self) -> Task<()> {
        let period = i64::try_from(BEAT.as_millis()).expect("a second");
        let mut beats = self.host().subscribe::<ClockTicks>(period);
        self.spawn(async move |cx| {
            while let Some(Ok(())) = beats.next().await {
                if cx.with_app(App::a_beat_passed).is_err() {
                    return;
                }
            }
        })
    }

    fn a_beat_passed(&mut self) {
        for goes in self.inner.once_read.read_by_now() {
            let mut window = self.window();
            goes(&(), &mut window, self);
        }
    }
}

#[cfg(test)]
mod tests;

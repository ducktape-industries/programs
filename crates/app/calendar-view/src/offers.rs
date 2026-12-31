//! What can be done with the event that is open and with the days, each as a line of a menu, and
//! what stands over the page.
use calendar_contract::{Answer, EventId, Op, Stands, Time, Whole, ask};
use view::prelude::*;

use crate::Calendar;
use crate::drawn::over;
use crate::held::{Of, Span, there};
use crate::moves::Moving;
use crate::sends::{ActId, Then};

pub(crate) enum Over {
    Menu(Menu),
    Move(Box<Moving>),
    /// Which place's clock the reader goes by, with what they typed to find it.
    Clock(TextField),
    /// Whose days and which lists stand here, with whom they look for.
    Whose(TextField),
    /// A calendar to add by its address (`Pasting`).
    Address,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    /// The event that is open.
    Event,
    /// How the days are shown, where there is no room for all of it beside them.
    Days,
}

/// A line of a menu.
pub(crate) struct Offer {
    pub(crate) words: String,
    pub(crate) icon: &'static str,
    pub(crate) does: Does,
    pub(crate) is_danger: bool,
    pub(crate) is_picked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Does {
    Changes,
    AsksWhereTo,
    WorksNow,
    CallsOff(Option<Time>),
    BringsBack(Option<Time>),
    Finishes(bool),
    Shows(Span),
    AsksWhose,
    AsksWhichClock,
}

fn offer(words: impl Into<String>, icon: &'static str, does: Does) -> Offer {
    Offer {
        words: words.into(),
        icon,
        does,
        is_danger: false,
        is_picked: false,
    }
}

impl Over {
    /// It waits for how this act ends.
    pub(crate) fn waits_for(&self, act: ActId) -> bool {
        matches!(self, Over::Move(moving) if moving.out == Some(act))
    }
}

/// Whether somebody marks it done by hand: what is due with a thing that takes place once is over
/// as soon as that thing is.
fn is_marked(whole: &Whole) -> Option<bool> {
    let due = whole.shown.due.as_ref()?.read()?;
    let is_done = due
        .stands
        .read()
        .as_ref()
        .is_some_and(|stands| over(stands).is_some());
    (!due.by_the_thing).then_some(is_done)
}

impl Calendar {
    pub(crate) fn offers(&self, menu: Menu) -> Vec<Offer> {
        match menu {
            Menu::Event => self
                .open
                .whole()
                .map(|whole| self.of_event(whole))
                .unwrap_or_default(),
            Menu::Days => {
                let spans = [
                    (Span::Week, say!(week), "calendar-days"),
                    (Span::Month, say!(month), "calendar"),
                    (Span::Plan, say!(plan), "chart-gantt"),
                ];
                let is_listed = self.alone & (self.span() == Span::Day);
                let shown = if is_listed { Span::Week } else { self.span() };
                let spans = spans.into_iter().map(|(span, words, icon)| Offer {
                    is_picked: span == shown,
                    ..offer(words, icon, Does::Shows(span))
                });
                let mut offers: Vec<Offer> = spans.collect();
                offers.push(offer(say!(what_stands_here), "users", Does::AsksWhose));
                offers.push(offer(say!(your_clock), "clock", Does::AsksWhichClock));
                offers
            }
        }
    }

    fn of_event(&self, whole: &Whole) -> Vec<Offer> {
        let shown = &whole.shown;
        if !self.may_write() | (shown.is_private & !self.is_in(shown)) {
            return Vec::new();
        }
        let is_on = shown.stands == Stands::On;
        let time = Some(shown.time);
        let has_agents = there(&shown.people)
            .iter()
            .any(|there| there.does.is_some());
        let mut offers = Vec::new();
        if let Some(is_done) = is_marked(whole).filter(|_| is_on) {
            let words = if is_done {
                say!(it_isnt_done)
            } else {
                say!(mark_done)
            };
            offers.push(offer(words, "check", Does::Finishes(!is_done)));
        }
        if whole.event.off.is_some() {
            // all of it was called off, whichever of its times is looked at
            let words = say!(bring_all_back);
            offers.push(offer(words, "undo-2", Does::BringsBack(None)));
            return offers;
        }
        if self.may_rewrite(whole) {
            offers.push(offer(say!(change), "pencil", Does::Changes));
        }
        if is_on {
            offers.push(offer(say!(move_it), "calendar-clock", Does::AsksWhereTo));
        }
        if is_on & has_agents {
            offers.push(offer(say!(do_it_now), "play", Does::WorksNow));
        }
        let danger = |offer: Offer| Offer {
            is_danger: true,
            ..offer
        };
        match (shown.stands, shown.repeats) {
            (Stands::On, true) => {
                let once = offer(say!(call_off_this_time), "x", Does::CallsOff(time));
                let all = offer(say!(call_off_all), "calendar-x", Does::CallsOff(None));
                offers.extend([danger(once), danger(all)]);
            }
            (Stands::On, false) => {
                offers.push(danger(offer(
                    say!(call_off),
                    "calendar-x",
                    Does::CallsOff(None),
                )));
            }
            (Stands::CalledOff, _) => {
                offers.push(offer(say!(bring_it_back), "undo-2", Does::BringsBack(time)));
            }
            _ => {}
        }
        offers
    }

    pub(crate) fn opens_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.over = Some(Over::Menu(menu));
        cx.notify();
    }

    pub(crate) fn has_open(&self, menu: Menu) -> bool {
        matches!(&self.over, Some(Over::Menu(open)) if *open == menu)
    }

    pub(crate) fn closes_over(&mut self, cx: &mut Context<Self>) {
        // whoever puts the question of their clock away wants no form after it
        self.asked = None;
        match self.over {
            Some(Over::Move(_)) => self.leaves_the_move(cx),
            Some(Over::Address) => self.leaves_the_address(cx),
            _ => self.over = None,
        }
        self.people.close();
        cx.notify();
    }

    pub(crate) fn does(&mut self, does: Does, cx: &mut Context<Self>) {
        self.over = None;
        match does {
            Does::Shows(span) => return self.shows_span(span, cx),
            Does::AsksWhose => {
                self.over = Some(Over::Whose(TextField::default()));
                return cx.notify();
            }
            Does::AsksWhichClock => return self.asks_the_clock(cx),
            _ => {}
        }
        let Some(whole) = self.open.whole() else {
            return cx.notify();
        };
        let (event, time) = (whole.shown.event, whole.shown.time);
        let is_there = whole.shown.stands != Stands::NoLonger;
        match does {
            Does::Changes => {
                // a time that takes place no more is changed by the one that comes next
                let time = Some(time).filter(|_| is_there);
                self.changes(event, time, cx);
            }
            Does::AsksWhereTo => self.asks_where_to(&Of::Event(event, time), cx),
            Does::WorksNow => self.works_now(cx),
            Does::CallsOff(time) => {
                let title = self.open_title();
                let back = vec![self.step(&Op::BringBack { event, time })];
                let words = say!(it_is_called_off, name = title);
                self.act(
                    &[Op::CallOff { event, time }],
                    Then::Says { words, back },
                    cx,
                );
            }
            Does::BringsBack(time) => {
                self.act(&[Op::BringBack { event, time }], Then::Nothing, cx);
            }
            Does::Finishes(done) => self.finishes(event, time, done, cx),
            Does::Shows(_) | Does::AsksWhose | Does::AsksWhichClock => {}
        }
        cx.notify();
    }

    /// The reader's own answer, for the time that is open or for every time they said nothing else
    /// for.
    pub(crate) fn answers_whether(
        &mut self,
        answer: Answer,
        this_time: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.open.whole().map(|whole| &whole.shown) else {
            return;
        };
        let op = Op::Answer {
            event: shown.event,
            time: Some(shown.time).filter(|_| this_time),
            answer,
        };
        self.act(&[op], Then::Nothing, cx);
    }

    /// Comes to an event whose people nobody counted the reader among.
    pub(crate) fn joins(&mut self, cx: &mut Context<Self>) {
        let event = self.open.whole().map(|whole| whole.shown.event);
        let Some((event, me)) = event.zip(self.account) else {
            return;
        };
        let comes = Op::AddPeople {
            event,
            people: vec![me],
        };
        let answers = Op::Answer {
            event,
            time: None,
            answer: Answer::Yes,
        };
        self.act(&[comes, answers], Then::Nothing, cx);
    }

    /// Puts a list of another app on everybody's calendar, or takes it off.
    pub(crate) fn shows_a_list(&mut self, list: String, is_shown: bool, cx: &mut Context<Self>) {
        let op = match is_shown {
            true => {
                self.keeps(|kept| kept.whom.turns_list_on(&list), cx);
                Op::Show { list }
            }
            false => Op::Hide { list },
        };
        self.act(&[op], Then::Nothing, cx);
    }

    pub(crate) fn tells_the_clock(&mut self, tells: bool, cx: &mut Context<Self>) {
        let zone = self.zone().map(str::to_owned).filter(|_| tells);
        self.act(&[Op::SetZone { zone }], Then::Nothing, cx);
    }

    /// The zone the reader told the others, where they did.
    pub(crate) fn told_zone(&self) -> Option<&str> {
        self.answers.told.ready()?.as_deref()
    }

    pub(crate) fn asks_the_clock(&mut self, cx: &mut Context<Self>) {
        self.over = Some(Over::Clock(TextField::default()));
        if let Some(account) = self.account {
            cx.stand(
                self,
                |view| &mut view.answers.told,
                ask::ClockOf { account },
                |told| told,
                |_, cx| cx.notify(),
            );
        }
        cx.notify();
    }

    pub(crate) fn finishes(
        &mut self,
        event: EventId,
        time: Time,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        let op = Op::Finish {
            event,
            time: Some(time),
            done,
        };
        self.act(&[op], Then::Nothing, cx);
    }

    /// Has its agents begin: again at a time that nothing came of, else at a time of its own.
    fn works_now(&mut self, cx: &mut Context<Self>) {
        let Some(whole) = self.open.whole() else {
            return;
        };
        let shown = &whole.shown;
        let is_asked_again = (shown.from <= self.now) & !shown.is_over;
        let op = Op::DoNow {
            event: shown.event,
            time: Some(shown.time).filter(|_| is_asked_again),
        };
        let words = say!(it_is_begun, name = self.open_title());
        let back = Vec::new();
        self.act(&[op], Then::Says { words, back }, cx);
    }

    pub(crate) fn open_title(&self) -> String {
        match self.open.whole.ready() {
            Some(Some(whole)) => self.called(&whole.shown),
            Some(None) => say!(no_such_event).to_owned(),
            None => say!(reading_it).to_owned(),
        }
    }
}

//! The hours the page's conversations ran, a column each, as tall as the steps taken in it, with the
//! face of whoever asked something over the hour they did. A hand that goes over them reads the page
//! as it stood then.
use view::design::{CHANGE, Face, Hand, HandOver, eases, rem, rises, space, under_hand};
use view::faces::Wearer;
use view::motion::Motion;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful, relative};

use super::{Look, Sizes};
use crate::Agents;
use crate::hours::{Hours, UNDER_HAND};
use crate::words::steps;

const PART: &str = "conversation-hours-part";
const STRIP: &str = "conversation-hours";
const LIFT: f32 = 8.;
const LEAST: f32 = 4.;
const NOTHING: f64 = 3.;
const PERSON: Face = Face::of(16.);
const PERSON_ROW: f64 = 22.;
const LABEL: f64 = 72.;
const NEAR: usize = 6;

pub(super) fn hour_said(time: u64) -> String {
    design::hour(time)
}

fn is_midnight(time: u64) -> bool {
    const DAY: u64 = 86_400_000;
    design::local(time).is_multiple_of(DAY)
}

fn mark(time: u64) -> String {
    match is_midnight(time) {
        true => say!(midnight).to_owned(),
        false => hour_said(time),
    }
}

#[derive(Clone, PartialEq)]
struct Strip {
    hours: Hours,
    read: Option<usize>,
    people: Vec<(usize, Wearer)>,
}

impl Strip {
    fn of(view: &Agents) -> Option<Strip> {
        let record = view.record();
        let hours = record.hours.clone()?;
        let people = hours.asked_by.iter().enumerate();
        let people = people.filter_map(|(column, by)| Some((column, view.faces().of((*by)?))));
        Some(Strip {
            read: record.rewound.read(&hours),
            people: people.collect(),
            hours,
        })
    }

    fn lit(&self) -> Option<usize> {
        let runs = self.hours.goes_on.then(|| self.hours.last());
        self.read.or(runs)
    }

    fn column(&self, column: usize, look: &Look) -> Div {
        let Look { sizes, theme, .. } = look;
        let most = self.hours.steps.iter().max().copied().unwrap_or(1).max(1);
        let taken = self.hours.steps[column];
        let stand = sizes.high + LIFT;
        let up = relative(LIFT * rises(column, self.read) / stand);
        let is_lit = self.lit() == Some(column);
        let bar = div().id("column").absolute().left_0().w_full().bottom(up);
        let bar = match taken {
            0 => bar.h(rem(NOTHING)).bg(match is_lit {
                true => theme.highlight,
                false => theme.border,
            }),
            _ => {
                let tall = (taken as f32 / most as f32 * sizes.high).max(LEAST);
                bar.h(relative(tall / stand)).bg(match is_lit {
                    true => theme.highlight,
                    false => theme.border_strong,
                })
            }
        };
        div()
            .relative()
            .w_full()
            .h(stands(sizes))
            .child(bar.motion(moves(self.read)))
    }

    fn middle(&self, column: usize) -> f32 {
        (column as f32 + 0.5) / self.hours.steps.len() as f32
    }

    fn people(&self, look: &Look) -> Option<Div> {
        if self.people.is_empty() {
            return None;
        }
        let faces = self.people.iter().map(|(column, wearer)| {
            div()
                .absolute()
                .top_0()
                .left(relative(self.middle(*column)))
                .ml(rem(-8.))
                .child(design::face(wearer.clone(), PERSON, &look.theme))
        });
        Some(div().relative().h(rem(PERSON_ROW)).children(faces))
    }

    fn axis(&self, look: &Look) -> Div {
        let last = self.hours.last();
        let label = |column: usize, said: String| {
            let label = div().absolute().top_0().child(said);
            match column {
                0 => label.left_0(),
                column if column == last => label.right_0(),
                column => label
                    .left(relative(self.middle(column)))
                    .ml(rem(-LABEL / 2.))
                    .w(rem(LABEL))
                    .text_center(),
            }
        };
        let is_near = |one: usize, other: usize| one.abs_diff(other) * NEAR <= last;
        let midnight = (1..last).find(|column| is_midnight(self.hours.begins(*column)));
        let midnight = midnight.filter(|column| !is_near(*column, 0) && !is_near(*column, last));
        let ends = match self.hours.goes_on {
            true => say!(now_in_text).to_owned(),
            false => mark(self.hours.begins(last)),
        };
        let marks = [
            Some((0, mark(self.hours.begins(0)))),
            midnight.map(|column| (column, say!(midnight).to_owned())),
            Some((last, ends)),
        ];
        let marks = marks.into_iter().flatten().map(|(column, said)| {
            let gives_way = self.read.is_some_and(|read| is_near(read, column));
            let seen = match gives_way {
                true => 0.,
                false => 1.,
            };
            label(column, said)
                .id(("hour-mark", column))
                .text_color(look.theme.muted)
                .opacity(seen)
                .motion(moves(self.read))
        });
        let read = self.read.map(|read| {
            label(read, hour_said(self.hours.begins(read)))
                .id("conversation-hour-read")
                .font_weight(FontWeight::SEMIBOLD)
        });
        div()
            .relative()
            .mt(space::XXS)
            .h(rem(18.))
            .text_type(look.sizes.small)
            .children(marks)
            .children(read)
    }

    fn drawn(&self, hand: &HandOver, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let heard = cx.listener(|view: &mut Agents, hand: &Hand, _, cx| {
            view.hand_on_the_hours(*hand, cx);
        });
        let strip = under_hand(UNDER_HAND, say!(hours_it_ran), hand, ladder, theme, heard);
        let strip = strip.gap(sizes.gap).at(self.read);
        let columns = 0..self.hours.steps.len();
        let strip = columns.fold(strip, |strip, column| {
            let begins = self.hours.begins(column);
            let id = format!("conversation-hour-{begins}");
            let said = format!("{}: {}", hour_said(begins), steps(self.hours.steps[column]));
            strip.place(id, said, self.column(column, look))
        });
        look.inset(div().id(STRIP))
            .pt(rem(18.))
            .flex()
            .flex_col()
            .children(self.people(look))
            .child(div().mx(-sizes.gap / 2.).h(stands(sizes)).child(strip))
            .child(self.axis(look))
    }
}

fn stands(sizes: &Sizes) -> Rems {
    rem(f64::from(sizes.high + LIFT))
}

fn moves(read: Option<usize>) -> Motion {
    let mut timing = CHANGE;
    if read.is_some() {
        timing.duration_ms /= 2;
    }
    eases(timing)
}

pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let strip = Strip::of(view).map(|strip| {
            let hand = view.record().rewound.hand.clone();
            cx.memo(STRIP, strip.clone(), move |_, _, cx| {
                strip.drawn(&hand, &look, cx)
            })
        });
        div().id(PART).flex_none().children(strip)
    })
}

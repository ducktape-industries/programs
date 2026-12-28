//! An agent's last day as a person reads it: its face and the day in words, its hours as columns cut
//! by what came of their work, and the pieces of work that took the most of it, in the same columns.
//! The hour under a hand, or the one it kept, is read in all three.
use view::design::{CHANGE, Face, Hand, HandOver, Ladder, Presses, Rim, Stirs, Type, rem};
use view::design::{appears_in_turn, eases, placeholder, rises, slides_in, space, under_hand};
use view::faces::Worn;
use view::motion::{Motion, Timing};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful, relative};
use working_view::work_link;

use super::tokens::short;
use super::ways::inset;
use super::work::called;
use super::{side_fits, worn_face};
use crate::day::{Day, HOURS, Parts, Row};
use crate::waits::held_by;
use crate::walked::List;
use crate::work::{About, Outcome, Shelf, Stands, shelf};
use crate::{Agents, Look, Screen};

const WIDE: Pixels = px(560.);
const NOW: usize = HOURS - 1;
const LIFT: f32 = 8.;
const APART: f32 = 2.;
const LEAST: f32 = 3.;
const LEAST_FAILED: f32 = 6.;
const CELL: f64 = 12.;
const LABEL: f64 = 64.;
const STANDS_BACK: f32 = 0.3;
const MARKS: [usize; 4] = [0, 6, 12, 18];

/// How large the day is drawn in the room it has.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Sizes {
    face: Face,
    beside_the_face: Rems,
    words: Rems,
    apart: Rems,
    gap: Rems,
    high: f32,
    lines: usize,
    line: Rems,
    is_narrow: bool,
}

const IN_A_WINDOW: Sizes = Sizes {
    face: Face::of(72.),
    beside_the_face: rem(20.),
    words: rem(80.),
    apart: rem(18.),
    gap: rem(5.),
    high: 140.,
    lines: 5,
    line: rem(52.),
    is_narrow: false,
};

const IN_LITTLE_ROOM: Sizes = Sizes {
    face: Face::of(56.),
    beside_the_face: rem(16.),
    words: rem(66.),
    apart: rem(14.),
    gap: rem(3.),
    high: 92.,
    lines: 3,
    line: rem(74.),
    is_narrow: true,
};

impl Sizes {
    pub(super) fn of(view: &Agents, ladder: &Ladder, cx: &App) -> Sizes {
        match !ladder.touch && side_fits(view, WIDE, cx) {
            true => IN_A_WINDOW,
            false => IN_LITTLE_ROOM,
        }
    }
}

/// The type of the day's words, under a pointer and under a finger.
#[derive(Clone, Copy)]
struct Types {
    big: Type,
    said: Type,
    small: Type,
}

const TITLE: Type = Type::lined(17., 23.);
const LINE_TITLE: Type = Type::lined(14., 19.);

impl Types {
    fn of(ladder: &Ladder) -> Types {
        match ladder.touch {
            true => Types {
                big: Type::lined(20., 26.),
                said: Type::lined(14., 20.),
                small: Type::lined(13., 20.),
            },
            false => Types {
                big: Type::lined(22., 30.),
                said: Type::lined(13., 20.),
                small: Type::lined(12., 20.),
            },
        }
    }
}

/// The other hours step back as one is read, and come forward a little slower.
fn steps_back(read: Option<usize>) -> Motion {
    let duration_ms = match read {
        Some(_) => 160,
        None => 220,
    };
    eases(Timing {
        duration_ms,
        ..CHANGE
    })
}

fn tone(outcome: Outcome, theme: &Theme) -> Hsla {
    match outcome {
        Outcome::Finished => theme.success,
        Outcome::Open => theme.highlight,
        Outcome::Failed => theme.danger,
    }
}

fn clock(day: &Day, hour: usize) -> String {
    design::hour(day.begins(hour))
}

fn when(day: &Day, read: Option<usize>) -> String {
    match read {
        None => say!(last_24_hours).to_owned(),
        Some(NOW) => say!(since_day, day = clock(day, NOW)),
        Some(hour) => say!(
            hour_to_day,
            hour = clock(day, hour),
            day = clock(day, hour + 1)
        ),
    }
}

fn model_calls(calls: u64) -> String {
    say!(calls_model_calls, count = calls, calls = short(calls))
}

fn things(many: u64) -> String {
    say!(things, many)
}

/// What is said of the day or of the hour that is read.
#[derive(Clone, PartialEq)]
enum Says {
    /// The one piece of work it is all of.
    Title(String),
    /// How many pieces it holds, or what the agent was at, with how many came to what.
    Words(String, Vec<(Outcome, String)>),
}

#[derive(Clone, PartialEq)]
struct Stage {
    worn: Worn,
    rim: Option<Rim>,
    when: String,
    says: Says,
    calls: Option<String>,
}

/// The shape of an agent's page that opens on its day: its tabs, the face and the words, and the
/// hours with nothing in them yet.
pub(super) fn to_come(id: String, sizes: &Sizes, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let (types, fill) = (Types::of(ladder), theme.surface_raised);
    let line = |role: Type, width: f32| placeholder::line(role, relative(width), fill);
    let words = design::beside(div())
        .h(sizes.words)
        .flex()
        .flex_col()
        .justify_center()
        .child(line(types.said, 0.4))
        .child(line(types.big, 0.7))
        .child(line(types.said, 0.5));
    let stage = div()
        .flex()
        .items_center()
        .gap(sizes.beside_the_face)
        .child(placeholder::face(sizes.face, fill))
        .child(words);
    let hours = (0..HOURS).map(|_| div().flex_1().h(rem(3.)).bg(fill));
    let hours = div()
        .h(rem(f64::from(sizes.high + LIFT)))
        .flex()
        .items_end()
        .gap(sizes.gap)
        .children(hours);
    let tabs = div()
        .h(ladder.hit)
        .flex()
        .items_center()
        .child(line(ladder.body, 0.8));
    let day = div()
        .flex()
        .flex_col()
        .gap(sizes.apart)
        .child(stage)
        .child(hours);
    let shapes = div().flex().flex_col().gap(space::BLOCK);
    inset(
        placeholder::region(id, say!(reading), shapes.child(tabs).child(day)),
        ladder,
    )
}

impl Stage {
    fn of(view: &Agents, day: &Day, read: Option<usize>, sizes: &Sizes, cx: &App) -> Stage {
        let (rim, stirs) = wears(view, day, read, cx);
        let is_at_it = matches!(stirs, Some(Stirs::AtWork { .. }));
        let pieces = read.map_or(day.pieces, |hour| day.hours[hour].pieces);
        let calls = read.map_or_else(|| day.calls(), |hour| day.hours[hour].calls.all());
        let words = |words: &str| Says::Words(words.to_owned(), Vec::new());
        let says = match (read, pieces.all(), day.alone()) {
            (_, 0, _) if is_at_it => words(say!(at_work)),
            (None, 0, _) => words(say!(nothing_ran)),
            (Some(_), 0, _) => words(say!(asleep)),
            (None, _, Some(alone)) => Says::Title(called(view, &alone.about, &alone.lead).0),
            (Some(_), _, Some(_)) if pieces.failed > 0 => words(say!(stopped_on_error)),
            (Some(_), _, Some(_)) => words(say!(at_work)),
            (_, many, None) => Says::Words(things(many), came_to(pieces, sizes)),
        };
        let calls = match (read, pieces.all()) {
            (_, 1..) => Some(model_calls(calls)),
            (Some(_), 0) if !is_at_it => Some(say!(nothing_ran_in_text).to_owned()),
            (_, 0) => None,
        };
        Stage {
            worn: view.faces().stirring(day.agent, stirs),
            rim,
            when: when(day, read),
            says,
            calls,
        }
    }

    fn drawn(self, sizes: &Sizes, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let types = Types::of(ladder);
        let muted = |words: String| div().flex_none().text_color(theme.muted).child(words);
        let calls = self.calls.map(muted);
        let when = muted(self.when)
            .id("day-when")
            .font_weight(FontWeight::MEDIUM);
        let words = design::tall(design::beside(div()), sizes.words, ladder)
            .flex()
            .flex_col()
            .justify_center()
            .text_type(types.said);
        let words = match self.says {
            Says::Title(title) => {
                let head = div().flex().gap(space::SM).child(when).children(calls);
                let title = div()
                    .id("day-words")
                    .text_type(TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!ladder.narrow, |title| title.line_clamp(2))
                    .child(title);
                words.child(head).child(title)
            }
            Says::Words(said, came_to) => {
                let said = design::one_line(div().id("day-words"), ladder)
                    .text_type(types.big)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(said);
                let came_to = came_to.into_iter().map(|(outcome, said)| {
                    let square = div().flex_none().size(rem(8.)).bg(tone(outcome, theme));
                    let said = match outcome {
                        Outcome::Failed => div().text_color(theme.danger).child(said),
                        Outcome::Finished | Outcome::Open => div().child(said),
                    };
                    let part = div().flex_none().flex().items_center().gap(rem(5.));
                    part.child(square).child(said)
                });
                let one_line = design::tall(div().id("day-came-to"), types.said.line_h(), ladder)
                    .when(!ladder.narrow, Styled::overflow_hidden)
                    .flex()
                    .flex_wrap()
                    .gap_x(rem(14.))
                    .children(came_to)
                    .children(calls);
                words.child(when).child(said).child(one_line)
            }
        };
        let face = worn_face("day-face", self.worn, self.rim, sizes.face, theme);
        let stage = div().id("day-stage").flex().gap(sizes.beside_the_face);
        design::wraps(stage, ladder)
            .items_center()
            .child(face)
            .child(words)
    }
}

/// The face of a past hour goes by what ran in it, of the hour under way and of the day by now.
fn wears(view: &Agents, day: &Day, read: Option<usize>, cx: &App) -> (Option<Rim>, Option<Stirs>) {
    let Some(hour) = read.filter(|hour| *hour != NOW) else {
        let roll = view.roll();
        let roster = roll.roster.ready();
        let card = roster.and_then(|roster| roster.card(day.agent));
        return card.map_or((None, None), |card| view.at_work(card, None, cx));
    };
    let pieces = day.hours[hour].pieces;
    match (pieces.failed, pieces.all()) {
        (1.., _) => (Some(Rim::Stopped), Some(Stirs::Stuck)),
        (0, 1..) => (None, Some(Stirs::AtWork { called: false })),
        (0, 0) => (None, Some(Stirs::Asleep { nods_off: None })),
    }
}

fn came_to(pieces: Parts, sizes: &Sizes) -> Vec<(Outcome, String)> {
    let failed = match sizes.is_narrow {
        true => say!(count_stopped, count = pieces.failed),
        false => say!(count_stopped_on_error, count = pieces.failed),
    };
    let each = [
        (Outcome::Failed, pieces.failed, failed),
        (
            Outcome::Finished,
            pieces.finished,
            say!(count_finished, count = pieces.finished),
        ),
        (
            Outcome::Open,
            pieces.open,
            say!(count_still_open, count = pieces.open),
        ),
    ];
    let each = each.into_iter().filter(|(_, many, _)| *many > 0);
    each.map(|(outcome, _, said)| (outcome, said)).collect()
}

/// How tall what failed, what is open and what is finished stand in an hour's column, from its top.
/// Each that is there is seen, however few its calls were.
type Cut = [u16; 3];

fn cut(calls: Parts, pieces: Parts, busiest: u64, high: f32) -> Cut {
    let parts = [
        (pieces.failed, calls.failed, LEAST_FAILED),
        (pieces.open, calls.open, LEAST),
        (pieces.finished, calls.finished, LEAST),
    ];
    let there = parts.iter().filter(|(pieces, ..)| *pieces > 0);
    let least: f32 = there.clone().map(|(.., least)| least).sum();
    let apart = APART * (there.count() as f32 - 1.).max(0.);
    let all = calls.all().max(1) as f32;
    let tall = high * calls.all() as f32 / busiest.max(1) as f32;
    let over = (tall - apart).max(LEAST_FAILED).max(least) - least;
    parts.map(|(pieces, calls, least)| match pieces {
        0 => 0,
        _ => (least + over * calls as f32 / all).round() as u16,
    })
}

#[derive(Clone, PartialEq)]
struct Hours {
    from: u64,
    read: Option<usize>,
    named: Vec<String>,
    cut: Vec<Cut>,
    marks: [String; MARKS.len()],
    said: Option<String>,
}

impl Hours {
    fn of(day: &Day, read: Option<usize>, sizes: &Sizes) -> Hours {
        let busiest = day.hours.iter().map(|hour| hour.calls.all()).max();
        let busiest = busiest.unwrap_or_default();
        let hours = day.hours.iter().enumerate();
        let named = hours.map(|(at, hour)| {
            let what = match hour.pieces.all() {
                0 => say!(nothing_ran_in_text).to_owned(),
                many => {
                    let came_to = came_to(hour.pieces, sizes).into_iter();
                    let said = [things(many)]
                        .into_iter()
                        .chain(came_to.map(|(_, said)| said));
                    let said = said.chain([model_calls(hour.calls.all())]);
                    said.collect::<Vec<_>>().join(", ")
                }
            };
            format!("{}: {what}", when(day, Some(at)))
        });
        let cut = day.hours.iter();
        let cut = cut.map(|hour| self::cut(hour.calls, hour.pieces, busiest, sizes.high));
        Hours {
            from: day.from,
            read,
            named: named.collect(),
            cut: cut.collect(),
            marks: MARKS.map(|hour| clock(day, hour)),
            said: read.map(|hour| match hour {
                NOW => say!(now).to_owned(),
                hour => clock(day, hour),
            }),
        }
    }

    fn column(&self, hour: usize, sizes: &Sizes, theme: &Theme) -> Div {
        let stand = sizes.high + LIFT;
        let up = relative(LIFT * rises(hour, self.read) / stand);
        let cut = self.cut[hour];
        let there = cut.iter().filter(|tall| **tall > 0).count();
        let steps_back = steps_back(self.read);
        let is_read = self.read == Some(hour);
        let column = div().id("hour").absolute().left_0().w_full().bottom(up);
        let column = match there {
            0 => {
                let line = match is_read {
                    true => theme.foreground,
                    false => theme.border_strong,
                };
                column.h(rem(3.)).bg(line)
            }
            _ => {
                let tall = f32::from(cut.iter().sum::<u16>()) + APART * (there as f32 - 1.);
                let outcomes = [Outcome::Failed, Outcome::Open, Outcome::Finished];
                let parts = outcomes.into_iter().zip(cut).filter(|(_, part)| *part > 0);
                let parts = parts.map(|(outcome, part)| {
                    let share = relative(f32::from(part) / tall);
                    div().flex_none().w_full().h(share).bg(tone(outcome, theme))
                });
                let is_back = self.read.is_some() && !is_read;
                column
                    .h(relative(tall / stand))
                    .flex()
                    .flex_col()
                    .gap(rem(f64::from(APART)))
                    .when(is_back, |column| column.opacity(STANDS_BACK))
                    .children(parts)
            }
        };
        div()
            .relative()
            .w_full()
            .h(rem(f64::from(stand)))
            .child(column.motion(steps_back))
    }

    fn drawn(
        self,
        hand: &HandOver,
        sizes: &Sizes,
        cx: &mut Context<Agents>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Stateful<Div> {
        let heard = cx.listener(|view: &mut Agents, hand: &Hand, _, cx| {
            view.hand_on_the_day(*hand, cx);
        });
        let strip = under_hand(
            "day-hours",
            say!(the_last_24_hours),
            hand,
            ladder,
            theme,
            heard,
        );
        let strip = strip.gap(sizes.gap).at(self.read);
        let strip = (0..HOURS).fold(strip, |strip, hour| {
            let id = format!("day-hour-{}", self.from + hour as u64 * crate::tokens::HOUR);
            let column = self.column(hour, sizes, theme);
            strip.place(id, self.named[hour].clone(), column)
        });
        let axis = self.axis(sizes, theme, ladder);
        div()
            .id("day-hours-and-axis")
            .flex()
            .flex_col()
            .child(div().h(rem(f64::from(sizes.high + LIFT))).child(strip))
            .child(axis)
    }

    fn axis(self, sizes: &Sizes, theme: &Theme, ladder: &Ladder) -> Div {
        let half = sizes.gap / 2.;
        let label = |hour: usize, said: String| {
            let label = div().absolute().top_0().child(said);
            match hour {
                0 => label.left(half),
                NOW => label.right(half),
                _ => {
                    let centre = relative((hour as f32 + 0.5) / HOURS as f32);
                    let label = label.left(centre).ml(rem(-LABEL / 2.)).w(rem(LABEL));
                    label.text_center()
                }
            }
        };
        let (room, shown) = match (ladder.narrow, sizes.is_narrow) {
            (true, _) => (NOW / 2, 1),
            (false, true) => (3, MARKS.len()),
            (false, false) => (2, MARKS.len()),
        };
        let read = self.read;
        let marks = MARKS.into_iter().zip(self.marks).take(shown);
        let marks = marks.chain([(NOW, say!(now).to_owned())]);
        let marks = marks.map(|(hour, said)| {
            let gives_way = read.is_some_and(|read| read.abs_diff(hour) <= room);
            let seen = match gives_way {
                true => 0.,
                false => 1.,
            };
            label(hour, said)
                .id(("mark", hour))
                .text_color(theme.muted)
                .opacity(seen)
                .motion(steps_back(read))
        });
        let said = read.zip(self.said).map(|(hour, said)| {
            label(hour, said)
                .id("day-hour-read")
                .font_weight(FontWeight::SEMIBOLD)
        });
        div()
            .relative()
            .mx(-half)
            .mt(space::XXS)
            .h(rem(20.))
            .text_type(Types::of(ladder).small)
            .children(marks)
            .children(said)
    }
}

/// What a piece of work ran in one hour: as deep as its calls are many beside the most of any.
#[derive(Clone, Copy, PartialEq)]
struct Ran {
    outcome: Outcome,
    percent: u8,
}

fn depth(calls: u64, deepest: u64) -> u8 {
    let share = (calls as f32 / deepest.max(1) as f32).min(1.);
    (26. + 74. * share.sqrt()).round() as u8
}

#[derive(Clone, PartialEq)]
struct Line {
    about: About,
    conversation: u64,
    title: String,
    stands: (String, Hsla),
    calls: u64,
    ran: Vec<Option<Ran>>,
    read: Option<usize>,
    link: Option<String>,
}

fn stands(view: &Agents, row: &Row, theme: &Theme) -> (String, Hsla) {
    let called = view.called();
    match &row.stands {
        Stands::Working => (say!(working_now).to_owned(), theme.highlight),
        Stands::Held(hold) if shelf(&row.stands, called.names, None) == Shelf::Held => {
            let held = held_by(hold, row.lead.agent, called, &view.waits());
            (say!(waiting_held, held), theme.warning)
        }
        stands => {
            let outcome = stands.outcome();
            let said = match outcome {
                Outcome::Finished => say!(done),
                Outcome::Open => say!(still_open),
                Outcome::Failed => say!(stopped_on_error),
            };
            (said.to_owned(), tone(outcome, theme))
        }
    }
}

impl Line {
    fn of(view: &Agents, day: &Day, row: &Row, read: Option<usize>, theme: &Theme) -> Line {
        let ran = row.calls.iter().enumerate().map(|(hour, calls)| {
            let outcome = row.outcome_in(hour);
            let is_there = *calls > 0 || outcome == Outcome::Failed;
            is_there.then(|| Ran {
                outcome,
                percent: depth(*calls, day.deepest),
            })
        });
        let link = match view.look {
            Look::Work => view.link_to_work(&row.about),
            Look::Log | Look::Activity => {
                work_link(&view.chain, row.lead.agent, row.lead.conversation)
            }
        };
        Line {
            link,
            about: row.about.clone(),
            conversation: row.lead.conversation,
            title: called(view, &row.about, &row.lead).0,
            stands: stands(view, row, theme),
            calls: row.calls_in(read),
            ran: ran.collect(),
            read,
        }
    }

    fn id(&self) -> String {
        format!("day-line-{}", self.about.key())
    }

    fn heard(&self) -> String {
        let calls = model_calls(self.calls);
        design::heard([self.title.clone(), self.stands.0.clone(), calls])
    }

    fn cells(&self, sizes: &Sizes, theme: &Theme) -> Div {
        let read = self.read;
        let cells = self.ran.iter().enumerate().map(|(hour, ran)| {
            let is_back = read.is_some_and(|read| read != hour);
            let cell = div().id(("ran", hour)).flex_1().motion(steps_back(read));
            let (cell, back) = match ran {
                Some(Ran { outcome, percent }) => {
                    let ground = tone(*outcome, theme).opacity(f32::from(*percent) / 100.);
                    (cell.h_full().bg(ground), 0.38)
                }
                None => (cell.h(rem(2.)).bg(theme.border), 0.7),
            };
            cell.when(is_back, |cell| cell.opacity(back))
        });
        div()
            .h(rem(CELL))
            .flex()
            .items_center()
            .gap(sizes.gap)
            .children(cells)
    }

    fn drawn(self, lit: bool, sizes: &Sizes, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let types = Types::of(ladder);
        let cells = self.cells(sizes, theme);
        let id = SharedString::from(self.id());
        let (said, tone) = self.stands;
        let title = div().min_w_0().text_type(LINE_TITLE);
        let calls = div()
            .flex_none()
            .text_type(types.said)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted)
            .child(short(self.calls));
        let head = div().flex().items_start().gap(space::BLOCK);
        let head = match sizes.is_narrow {
            true => {
                let title = title.flex_1().child(self.title);
                head.child(title.when(!ladder.narrow, |title| title.line_clamp(2)))
            }
            false => {
                let said = div()
                    .flex_none()
                    .max_w(relative(0.4))
                    .truncate()
                    .text_type(types.small)
                    .text_color(tone)
                    .child(said);
                head.child(title.truncate().child(self.title))
                    .child(said)
                    .child(div().flex_1())
            }
        };
        let line = design::tall(div().id(id), sizes.line, ladder)
            .pt(rem(3.))
            .flex()
            .flex_col()
            .gap(rem(5.))
            .when(lit, |line| line.bg(theme.surface))
            .child(head.child(calls))
            .child(cells);
        design::pressed_row(line, ladder)
    }
}

fn lines(
    view: &Agents,
    day: &Day,
    read: Option<usize>,
    sizes: Sizes,
    cx: &mut Context<Agents>,
    theme: Theme,
    ladder: Ladder,
) -> Div {
    const CHANGE_PLACES: Timing = Timing {
        duration_ms: 300,
        ..CHANGE
    };
    let drawn = day.rows.iter().take(sizes.lines);
    let drawn: Vec<Line> = drawn
        .map(|row| Line::of(view, day, row, read, &theme))
        .collect();
    let of_the_day = sizes.lines.min(day.pieces.all() as usize);
    let room = design::tall(div(), Rems(sizes.line.0 * of_the_day as f32), &ladder);
    if drawn.is_empty() {
        return room;
    }
    let presses = drawn.iter().map(|line| {
        let (about, conversation) = (line.about.clone(), line.conversation);
        let open = cx.listener(
            move |view: &mut Agents, _: &ClickEvent, _, cx| match view.look {
                Look::Work => view.open_work_from_here(about.key(), cx),
                Look::Log | Look::Activity => view.enter(Screen::Thread(conversation), cx),
            },
        );
        Presses::of(line.id()).press(open)
    });
    let presses = presses.collect();
    let list = view.walks(List::Day, say!(what_it_was_at), presses, cx);
    let (list, made) = design::partly(list, drawn.len() < day.pieces.all() as usize);
    let came = view.day().came.turns(drawn.iter().map(Line::id), cx);
    let lines = drawn.into_iter().enumerate().map(|(at, line)| {
        let id = line.id();
        let motion = appears_in_turn(came.get(&id).copied(), slides_in(CHANGE_PLACES));
        let row = div()
            .id(SharedString::from(format!("{id}-row")))
            .motion(motion);
        let (made, lit) = (made.clone(), made.is_lit(at));
        let deps = (line.clone(), sizes, made.kept(at));
        row.child(cx.memo(id, deps, move |_, _, _| {
            let (heard, link) = (line.heard(), line.link.clone());
            let line = line.clone().drawn(lit, &sizes, &theme, &ladder);
            let line = made.option(at, line, false).aria_label(heard);
            line.when_some(link, |line, link| line.resource(link))
        }))
    });
    let lines: Vec<_> = lines.collect();
    room.child(list.flex().flex_col().children(lines))
}

/// The day of the agent whose page stands, apart from its head and its shelves, which rest as a hand
/// goes over it or a call more is counted.
pub(super) fn of_agent(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    const ID: &str = "agent-day";
    let (theme, ladder) = (*theme, *ladder);
    cx.part(ID, move |view, _, cx| {
        let page = div().id(ID).flex().flex_col();
        let state = view.day();
        let Some(day) = &state.day else {
            return page;
        };
        let sizes = Sizes::of(view, &ladder, cx);
        let read = state.read();
        let stage = Stage::of(view, day, read, &sizes, cx);
        let stage = cx.memo("day-stage-drawn", (stage.clone(), sizes), move |_, _, _| {
            stage.clone().drawn(&sizes, &theme, &ladder)
        });
        let (hours, hand) = (Hours::of(day, read, &sizes), state.hand.clone());
        let hours = cx.memo(
            "day-hours-drawn",
            (hours.clone(), sizes),
            move |_, _, cx| hours.clone().drawn(&hand, &sizes, cx, &theme, &ladder),
        );
        let lines = day
            .is_of_many()
            .then(|| lines(view, day, read, sizes, cx, theme, ladder));
        page.gap(sizes.apart)
            .when(ladder.touch, |page| page.px(space::BLOCK))
            .pt(space::SM)
            .child(stage)
            .child(hours)
            .children(lines)
            .child(div().h(px(1.)).bg(theme.border))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(failed: u64, open: u64, finished: u64) -> Parts {
        Parts {
            finished,
            open,
            failed,
        }
    }

    #[test]
    fn a_column_is_as_tall_as_its_hour_was_busy_and_cut_by_what_came_of_it() {
        let two = parts(0, 1, 1);
        let [failed, open, finished] = cut(parts(0, 50, 50), two, 100, 140.);
        assert_eq!((failed, open), (0, finished));
        assert_eq!(open + finished + 2, 140);
        assert_eq!(cut(parts(0, 0, 50), parts(0, 0, 1), 100, 140.), [0, 0, 70]);
    }

    #[test]
    fn what_there_is_the_least_of_in_an_hour_is_seen() {
        let of_each = parts(1, 1, 1);
        let [failed, open, finished] = cut(parts(1, 1, 5000), of_each, 5002, 140.);
        assert_eq!((failed, open), (6, 3));
        assert_eq!(failed + open + finished + 4, 140);
        assert_eq!(cut(parts(1, 1, 1), of_each, 5000, 140.), [6, 3, 3]);
        assert_eq!(cut(parts(0, 0, 1), parts(0, 0, 1), 5000, 140.), [0, 0, 6]);
        let without_a_call = cut(parts(0, 0, 0), parts(1, 0, 0), 5000, 140.);
        assert_eq!(without_a_call, [6, 0, 0], "an error it made no call after");
        assert_eq!(cut(parts(0, 0, 0), parts(0, 0, 0), 5000, 140.), [0, 0, 0]);
    }

    #[test]
    fn a_piece_is_as_deep_as_its_calls_are_many_beside_the_most_of_any() {
        assert_eq!(depth(100, 100), 100);
        assert_eq!(depth(25, 100), 63);
        assert_eq!(
            depth(300, 100),
            100,
            "a piece only an hour that is kept lists"
        );
        assert!(depth(1, 100_000) >= 26);
    }

    #[test]
    fn calls_are_said_as_the_models() {
        assert_eq!(model_calls(0), "0 model calls");
        assert_eq!(model_calls(1), "1 model call");
        assert_eq!(model_calls(4_120), "4.1k model calls");
    }
}

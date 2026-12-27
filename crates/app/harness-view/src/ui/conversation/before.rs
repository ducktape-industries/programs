//! What was before what stands on top, the newest first: each line said of the work, what a person
//! asked or was told, and what agents said among themselves in one line. One unfolds in its place to
//! all it says and the kinds of step that led to it, from where those steps open in the record. One
//! that holds no more than its two lines stands whole, and nothing there is pressed.
use view::design::{Face, rem, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};

use super::about::asker;
use super::kinds::{self, Mark, Taken};
use super::{Look, said_in};
use crate::Agents;
use crate::page::Stretch;
use crate::record::State;
use crate::ui::opened;
use crate::ui::said::Text;
use crate::way::{Moment, What, With};
use crate::words::{lasted, steps, when};

const PART: &str = "conversation-before";
const TO_COME: &str = "What was said and done here is still being read through, and shows once that is done. Record has every step now.";
const DAY: u64 = 24 * 60 * 60 * 1000;
const FACE: Face = Face::of(32.);
const AMONG: Face = Face::of(18.);
const CUT_TO: usize = 2;

pub(super) fn said_by(name: &str, aside: &str, look: &Look) -> Div {
    let Look {
        sizes,
        ladder,
        theme,
        ..
    } = look;
    design::wraps(div().flex_1().min_w_0().flex(), ladder)
        .items_baseline()
        .gap_x(space::SM)
        .child(
            div()
                .when(!ladder.narrow, |name| name.flex_none())
                .text_type(sizes.words)
                .font_weight(FontWeight::SEMIBOLD)
                .child(name.to_owned()),
        )
        .child(
            design::caption_lines(div().min_w_0(), ladder)
                .text_type(sizes.small)
                .text_color(theme.muted)
                .child(aside.to_owned()),
        )
}

/// The steps that led to a moment.
#[derive(Clone, PartialEq)]
struct Led {
    said: String,
    stretch: Stretch,
    taken: Option<Taken>,
    every: bool,
}

#[derive(Clone, PartialEq)]
struct Voice {
    wearer: Wearer,
    name: String,
    aside: String,
    said: Text,
}

#[derive(Clone, PartialEq)]
enum Said {
    Line(Text),
    By(Voice),
    Among {
        wearer: Option<Wearer>,
        said: String,
        each: Vec<Voice>,
    },
}

#[derive(Clone, PartialEq)]
struct Row {
    key: String,
    time: String,
    day: Option<String>,
    said: Said,
    led: Option<Led>,
    is_open: bool,
    /// Whether it unfolds to more than it says shut, which its words tell once they are laid.
    holds_more: Option<bool>,
}

pub(super) fn day(now: u64, time: u64) -> String {
    match design::day(time) {
        day if day == design::day(now) => "Today".to_owned(),
        day if day == design::day(now.saturating_sub(DAY)) => "Yesterday".to_owned(),
        day => day,
    }
}

fn among(view: &Agents, record: &State, with: &With, said: &[Moment]) -> (Option<Wearer>, String) {
    let count = design::plural(said.len() as u64, "message", "messages");
    match with {
        With::Agent(agent) => {
            let theirs = said
                .iter()
                .filter(|moment| moment.by == Some(*agent))
                .count();
            let way = match theirs {
                0 => "to",
                theirs if theirs == said.len() => "from",
                _ => "with",
            };
            let name = view.called().name(*agent);
            let wearer = view.faces().of(*agent);
            (Some(wearer), format!("{count} {way} {name}"))
        }
        With::At(at) => {
            let by = said.first().and_then(|moment| moment.by);
            let wearer = by.map(|by| view.faces().of(by));
            let place = at.as_ref().map(|at| said_in(view, record, at));
            let said = [Some(count), place].into_iter().flatten();
            (wearer, said.collect::<Vec<_>>().join(" "))
        }
    }
}

fn voice(view: &Agents, record: &State, moment: &Moment) -> Option<Voice> {
    let text = |words| Text::of(words, &record.labels, view.called().names);
    let time = when(record.now, moment.time, "yesterday");
    let (name, aside, words) = match &moment.what {
        What::Line(_) | What::Among { .. } => return None,
        What::Asked { name, at, words } => {
            let place = at.as_ref().map(|at| said_in(view, record, &at.resource));
            (name.as_ref(), place, words)
        }
        What::Posted { to, at, words } => {
            let to = to.map(|to| format!("to {}", view.called().name(to)));
            let place = at.as_ref().map(|at| said_in(view, record, &at.resource()));
            let told = [to, place].into_iter().flatten().collect::<Vec<_>>();
            (None, (!told.is_empty()).then(|| told.join(" ")), words)
        }
    };
    let (wearer, name) = asker(view, moment.by, name);
    let aside = [Some(time), aside].into_iter().flatten();
    Some(Voice {
        wearer,
        name,
        aside: aside.collect::<Vec<_>>().join(", "),
        said: text(words),
    })
}

impl Row {
    fn of(view: &Agents, record: &State, moment: &Moment, above: Option<&Moment>) -> Row {
        let is_open = record.is_unfolded(moment);
        let every = opened(view, &moment.key, false);
        let led = record.led_by(moment).map(|(from, leg)| Led {
            said: format!("{}, {}", lasted(moment.time - from), steps(leg.steps)),
            stretch: Stretch {
                leg,
                from,
                to: moment.time,
            },
            taken: is_open.then(|| Taken::of(record, &leg)),
            every,
        });
        let said = match &moment.what {
            What::Line(words) => Said::Line(Text::of(words, &record.labels, view.called().names)),
            What::Among { with, said } => {
                let (wearer, told) = among(view, record, with, said);
                let each = said.iter().filter(|_| is_open);
                Said::Among {
                    wearer,
                    said: told,
                    each: each.filter_map(|said| voice(view, record, said)).collect(),
                }
            }
            What::Asked { .. } | What::Posted { .. } => {
                let voice = voice(view, record, moment).expect("somebody said it");
                Said::By(voice)
            }
        };
        let above = above.map_or(record.now, |above| above.time);
        let is_another_day = design::day(above) != design::day(moment.time);
        let is_among = matches!(said, Said::Among { .. });
        let holds_more = match led.is_some() || is_among {
            true => Some(true),
            false => record.goes_on(moment),
        };
        Row {
            key: moment.key.clone(),
            time: design::clock(moment.time),
            day: is_another_day.then(|| day(record.now, moment.time)),
            said,
            led,
            is_open,
            holds_more,
        }
    }

    fn id(&self) -> String {
        format!("moment-{}", self.key)
    }

    fn words(
        &self,
        said: &Text,
        ink: Hsla,
        look: &Look,
        view: &Agents,
        cx: &mut Context<Agents>,
    ) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let names = view.called().names;
        let words = div().min_w_0().text_type(sizes.words).text_color(ink);
        if !self.is_open && self.holds_more == Some(true) {
            return words.line_clamp(CUT_TO).child(said.line(names));
        }
        let read = (names, &view.fences);
        let id = format!("{}-whole", self.id());
        let whole = said.whole(id, sizes.words, read, cx, theme, ladder);
        if self.is_open || self.holds_more.is_some() {
            return words.child(whole);
        }
        let lines = |lines: f32| Rems(sizes.words.line_h().0 * lines);
        let past = lines(CUT_TO as f32 + 0.5).to_pixels(cx.rem_size());
        let key = self.key.clone();
        let laid = cx.listener(move |view: &mut Agents, laid: &Bounds<Pixels>, _, cx| {
            view.moment_is_laid(key.clone(), laid.size.height > past, cx);
        });
        let whole = sensor(format!("{}-laid", self.id()), whole).flex_shrink_0();
        words
            .flex()
            .flex_col()
            .max_h(lines(CUT_TO as f32))
            .overflow_hidden()
            .child(whole.on_bounds(laid))
    }

    fn mark(&self, look: &Look) -> Stateful<Div> {
        design::fold_mark(self.is_open, rem(11.)).text_color(look.theme.faint)
    }

    fn foot(&self, said: &str, look: &Look) -> Div {
        div()
            .flex()
            .items_center()
            .gap(space::XXS)
            .text_type(look.sizes.small)
            .text_color(look.theme.muted)
            .child(said.to_owned())
            .child(self.mark(look))
    }

    fn named(&self) -> String {
        let led = self.led.as_ref().map(|led| led.said.clone());
        let mut lines = match &self.said {
            Said::Line(_) => vec![self.time.clone()],
            Said::By(voice) => vec![format!("{}, {}", voice.name, voice.aside)],
            Said::Among { said, .. } => vec![self.time.clone(), said.clone()],
        };
        lines.extend(led);
        design::heard(lines)
    }

    fn line(&self, view: &Agents) -> String {
        let said = match &self.said {
            Said::Line(said) | Said::By(Voice { said, .. }) => said,
            Said::Among { .. } => return String::new(),
        };
        design::heard([said.line(view.called().names)])
    }

    fn among(&self, wearer: Option<&Wearer>, said: &str, look: &Look) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .text_type(sizes.small)
            .text_color(theme.muted)
            .children(wearer.map(|wearer| design::face(wearer.clone(), AMONG, theme)))
            .child(design::caption_lines(div().min_w_0(), ladder).child(said.to_owned()))
            .child(self.mark(look))
    }

    fn margin(&self, look: &Look) -> Div {
        let Look { sizes, theme, .. } = look;
        let margin = div().flex_none().w(sizes.gutter);
        match &self.said {
            Said::By(voice) => margin.child(design::face(voice.wearer.clone(), FACE, theme)),
            Said::Line(_) | Said::Among { .. } => margin
                .text_type(design::Type {
                    line: sizes.words.line,
                    ..sizes.small
                })
                .text_color(theme.muted)
                .child(self.time.clone()),
        }
    }

    fn drawn(&self, view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let (said, reads_whole) = match &self.said {
            Said::Line(said) => {
                let words = self.words(said, theme.muted, look, view, cx);
                (div().child(words), self.is_open)
            }
            Said::By(voice) => {
                let words = self.words(&voice.said, theme.foreground, look, view, cx);
                let who = said_by(&voice.name, &voice.aside, look);
                (div().child(who).child(words), self.is_open)
            }
            Said::Among { wearer, said, .. } => (self.among(wearer.as_ref(), said, look), false),
        };
        let said = said.flex_1().min_w_0();
        let led = self.led.as_ref().map(|led| led.said.as_str());
        let key = self.key.clone();
        let unfold = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.unfold_moment(key.clone(), cx);
        });
        let id = self.id();
        let press = |press: Div| {
            let press = press.id(SharedString::from(format!("{id}-press")));
            design::pressed_row(press.min_h(ladder.hit), ladder)
                .role(Role::Button)
                .aria_expanded(self.is_open)
                .focusable()
                .on_click(unfold)
        };
        let told = div().min_w_0().flex();
        let told = match (reads_whole, self.holds_more) {
            (false, None | Some(false)) => {
                told.child(self.margin(look)).child(said).into_any_element()
            }
            (true, _) => {
                let foot = press(self.foot(led.unwrap_or("Show less"), look));
                let said = said.child(foot);
                told.child(self.margin(look)).child(said).into_any_element()
            }
            (false, Some(true)) => {
                let is_among = matches!(self.said, Said::Among { .. });
                let foot = led.filter(|_| !is_among);
                let foot = foot.map(|led| self.foot(led, look).pt(space::XXS));
                let (said, words) = (said.children(foot), self.line(view));
                press(told.child(self.margin(look)).child(said))
                    .aria_label(self.named())
                    .when(!words.is_empty(), |press| press.aria_description(words))
                    .into_any_element()
            }
        };
        let day = self.day.clone().map(|day| {
            div()
                .id(SharedString::from(format!("{id}-day")))
                .role(Role::Heading)
                .aria_level(3)
                .pb(space::SM)
                .text_type(sizes.small)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted)
                .child(day)
        });
        let held = self.held(look, view, cx);
        div()
            .id(SharedString::from(id.clone()))
            .pb(rem(18.))
            .children(day)
            .child(told)
            .child(design::unfolded(format!("{id}-unfolded"), held))
    }

    fn held(&self, look: &Look, view: &Agents, cx: &mut Context<Agents>) -> Option<Div> {
        if !self.is_open {
            return None;
        }
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let names = view.called().names;
        let each = match &self.said {
            Said::Among { each, .. } => &each[..],
            Said::Line(_) | Said::By(_) => &[],
        };
        let each = each.iter().map(|voice| {
            let words = div()
                .when(!ladder.narrow, |words| words.line_clamp(3))
                .text_type(sizes.words)
                .text_color(theme.muted)
                .child(voice.said.line(names));
            div()
                .pt(space::SM)
                .flex()
                .gap(space::SM)
                .child(design::face(voice.wearer.clone(), AMONG, theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(said_by(&voice.name, &voice.aside, look))
                        .child(words),
                )
        });
        let each: Vec<Div> = each.collect();
        let led = self.led.as_ref().map(|led| {
            let taken = led.taken.as_ref();
            let kinds =
                taken.map(|taken| kinds::listed(&self.key, taken, led.every, Mark::Kind, look, cx));
            let stretch = led.stretch;
            let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.see_steps(stretch, cx);
            });
            let taken = stretch.leg.steps;
            let label = match taken {
                1 => "See this step".to_owned(),
                taken => format!("See these {}", steps(taken)),
            };
            let see = div()
                .id(SharedString::from(format!("{}-steps", self.id())))
                .mt(space::SM)
                .min_h(ladder.control)
                .px(space::MD)
                .flex()
                .items_center()
                .gap(space::MD)
                .border_1()
                .border_color(theme.border_strong)
                .text_type(sizes.words);
            let see = design::pressed_row(see, ladder)
                .role(Role::Button)
                .aria_label(label.clone())
                .focusable()
                .on_click(open)
                .child(div().flex_1().min_w_0().child(label))
                .child(design::icon("arrow-right", rem(16.)).text_color(theme.muted));
            div().pt(space::XS).children(kinds).child(see)
        });
        Some(div().pl(sizes.gutter).children(each).children(led))
    }

    fn row(self, look: Look, cx: &Context<Agents>) -> Memo {
        cx.memo(self.id(), self.clone(), move |view, _, cx| {
            self.drawn(view, &look, cx)
        })
    }
}

/// What was last said to somebody or asked here, whole.
pub(super) fn newest(
    view: &Agents,
    look: &Look,
    cx: &mut Context<Agents>,
) -> Option<Stateful<Div>> {
    let voice = {
        let record = view.record();
        let (before, _) = record.before_that();
        before
            .into_iter()
            .find_map(|moment| voice(view, &record, moment))?
    };
    let Look {
        sizes,
        ladder,
        theme,
        ..
    } = look;
    let read = (view.called().names, &view.fences);
    let said = voice
        .said
        .whole("conversation-words", sizes.words, read, cx, theme, ladder);
    let who = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(design::face(voice.wearer.clone(), AMONG, theme))
        .child(said_by(&voice.name, &voice.aside, look));
    let newest = look.inset(div().id("conversation-newest"));
    Some(newest.pt(rem(14.)).child(who).child(said))
}

pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let Look { ladder, theme, .. } = look;
        let before = look.inset(div().id(PART)).flex_none();
        let (rows, more, reads, is_to_come) = {
            let record = view.record();
            let (before, more) = record.before_that();
            let above = std::iter::once(None).chain(before.iter().map(|moment| Some(*moment)));
            let rows = before.iter().zip(above);
            let rows = rows.map(|(moment, above)| Row::of(view, &record, moment, above));
            let rows = rows.collect::<Vec<Row>>();
            (rows, more, record.reads_earlier(), record.is_to_come())
        };
        let is_told = !rows.is_empty() || more || is_to_come;
        if !is_told {
            return before.pb(space::BLOCK);
        }
        let rows: Vec<Memo> = rows.into_iter().map(|row| row.row(look, cx)).collect();
        let more = more.then(|| {
            let earlier =
                cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_earlier(cx));
            let label = "Show earlier";
            let button = design::button("conversation-earlier", label, &ladder, &theme, earlier);
            let button = button.kind(design::Kind::Outline).busy(reads);
            div().pb(space::BLOCK).flex().child(button)
        });
        let to_come = is_to_come.then(|| {
            div()
                .id("conversation-to-come")
                .min_w_0()
                .text_type(look.sizes.words)
                .text_color(theme.muted)
                .child(TO_COME)
        });
        before
            .pt(look.sizes.apart)
            .pb(space::BLOCK)
            .child(
                look.section("conversation-before-head", "Before that")
                    .pb(space::MD),
            )
            .children(rows)
            .children(more)
            .children(to_come)
    })
}

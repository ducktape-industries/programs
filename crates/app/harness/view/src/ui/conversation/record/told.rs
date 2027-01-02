//! What a record says, as each of it is drawn: a message with the face of whoever wrote it, what the
//! agent wrote and nobody was sent, what a program or the agent's own work told it, and the line a
//! stretch of work folds into.
use std::ops::Range;

use view::design::{Type, rem, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, HighlightStyle, Rems, Stateful};
use working_view::steps;

use super::super::Look;
use super::rail::{self, Hung, Joined, Lane};
use crate::Agents;
use crate::news::Tone;
use crate::spoken::Words;
use crate::talk::Talk;
use crate::ui::said::Text;
use crate::ui::{copy_as, copy_chip, opened, toggler};
use crate::words::lasted;

/// How many lines stand of words too long to stand whole.
const LINES: usize = 3;
/// More letters than those lines have in the narrower and the wider body.
const LONG: usize = 200;
const LONG_IN_A_WINDOW: usize = 360;
const CUT_AT: usize = 600;

/// How far a row that is pressed keeps its words from those over and under it.
pub(super) fn room(look: &Look) -> Rems {
    match look.ladder.touch {
        true => rem(11.),
        false => rem(7.),
    }
}

/// `words` with some of them in a colour of their own.
pub(super) fn toned(
    words: String,
    tones: impl IntoIterator<Item = (Range<usize>, Hsla)>,
) -> StyledText {
    let tones = tones.into_iter().map(|(range, tone)| {
        let style = HighlightStyle {
            color: Some(tone),
            ..HighlightStyle::default()
        };
        (range, style)
    });
    StyledText::new(words).with_highlights(tones)
}

pub(super) fn small(look: &Look) -> Div {
    div()
        .text_type(look.sizes.small)
        .text_color(look.theme.muted)
}

fn at_the_end(look: &Look) -> Div {
    small(look).flex_none().whitespace_nowrap()
}

pub(super) fn clock(time: u64, look: &Look) -> Div {
    at_the_end(look).child(design::clock(time))
}

/// Words of the record: whole where they are few, else their first lines until they are pressed.
#[derive(Clone, PartialEq)]
pub(super) struct Saying {
    key: String,
    meta: String,
    copied: Option<design::Answered>,
    text: Text,
    line: String,
    is_long: bool,
    is_open: bool,
}

impl Saying {
    /// None where they say nothing. Words that were read as they were written stay open.
    pub(super) fn of(
        view: &Agents,
        talk: &Talk,
        key: &str,
        words: &Words,
        was_read: bool,
        look: &Look,
        (meta, cx): (&str, &App),
    ) -> Option<Saying> {
        let names = view.called().names;
        let text = Text::of(words, &talk.labels, names);
        let line = text.line(names);
        let long = match look.ladder.touch {
            true => LONG,
            false => LONG_IN_A_WINDOW,
        };
        let says = !line.trim().is_empty();
        says.then(|| Saying {
            is_long: line.chars().nth(long).is_some() || words.blocks.len() > LINES,
            is_open: opened(view, key, was_read),
            meta: meta.to_owned(),
            copied: view.answers.of(meta, cx),
            line: line.chars().take(CUT_AT).collect(),
            key: key.to_owned(),
            text,
        })
    }

    /// The clock with the space it needs above and below the words for its press target.
    pub(super) fn clock(
        &self,
        id: &str,
        time: u64,
        room: Rems,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> (AnyElement, Rems) {
        let label = clock(time, look);
        if self.is_long {
            return (label.into_any_element(), room);
        }
        let reach = design::hit_reach(look.sizes.small.line_h(), &look.ladder);
        let chip = div()
            .id(SharedString::from(format!("{id}-meta")))
            .flex_none()
            .min_w(look.ladder.hit)
            .min_h(look.ladder.hit)
            .my(-reach)
            .justify_center();
        let clock = copy_as(chip, label, self.meta.clone(), self.copied, cx, &look.theme);
        (clock.into_any_element(), Rems(room.0.max(reach.0)))
    }

    fn whole(&self, id: &str, size: Type, view: &Agents, look: &Look, cx: &mut App) -> AnyElement {
        let read = (view.called().names, &view.fences);
        let id = format!("{id}-whole");
        let whole = self
            .text
            .whole(id, size, read, cx, &look.theme, &look.ladder);
        whole.into_any_element()
    }

    /// `named` is what a press on them unfolds.
    pub(super) fn drawn(
        &self,
        id: &str,
        named: String,
        size: Type,
        view: &Agents,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Div {
        let Look { ladder, theme, .. } = look;
        if !self.is_long {
            return div().child(self.whole(id, size, view, look, cx));
        }
        let press = div().id(SharedString::from(format!("{id}-press")));
        let press = design::pressed_row(press, ladder)
            .min_h(ladder.hit)
            .role(Role::Button)
            .aria_expanded(self.is_open)
            .focusable()
            .on_click(toggler(self.key.clone(), cx));
        if !self.is_open {
            let press = press
                .aria_label(named)
                .aria_description(design::heard([self.line.clone()]))
                .text_type(size)
                .line_clamp(LINES)
                .child(self.line.clone());
            return div().child(press);
        }
        let less = press
            .aria_label(say!(show_less))
            .flex()
            .items_center()
            .text_type(look.sizes.small)
            .text_color(theme.muted)
            .child(say!(show_less));
        let meta = copy_chip(
            format!("{id}-meta"),
            self.meta.clone(),
            self.copied,
            cx,
            theme,
            ladder,
        );
        let actions = design::wraps(div().flex(), ladder)
            .items_center()
            .gap_x(space::LG);
        div()
            .child(self.whole(id, size, view, look, cx))
            .child(actions.child(less).child(meta))
    }
}

/// Something said to the agent, or by it where others read it.
#[derive(Clone, PartialEq)]
pub(super) struct Message {
    pub by: By,
    pub time: u64,
    pub saying: Option<Saying>,
    pub files: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub(super) enum By {
    /// Whoever asked, and whether they did while the agent was at work.
    Asker {
        wearer: Wearer,
        name: String,
        notes: Vec<String>,
    },
    Agent {
        wearer: Wearer,
        name: String,
    },
    /// The agent, to somebody who asked before the one it stands under.
    AgentTo(String),
}

impl Message {
    pub(super) fn drawn(
        &self,
        id: &str,
        joined: Joined,
        view: &Agents,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let lane = Lane::of(look);
        let (mark, tall, name, aside) = match &self.by {
            By::Asker {
                wearer,
                name,
                notes,
            } => {
                let face = design::face(wearer.clone(), lane.asker, theme);
                let aside = (!notes.is_empty()).then(|| notes.join(" · "));
                (face.into_any_element(), lane.asker.side, Some(name), aside)
            }
            By::Agent { wearer, name } => {
                let face = design::face(wearer.clone(), lane.own, theme);
                (face.into_any_element(), lane.own.side, Some(name), None)
            }
            By::AgentTo(name) => {
                let mark = rail::icon("corner-down-right", theme.muted);
                let aside = say!(to_to, to = name.clone());
                (mark, sizes.small.line_h(), None, Some(aside))
            }
        };
        let time = design::clock(self.time);
        let heard = name.into_iter().chain(&aside).chain([&time]);
        let heard = design::heard(heard.cloned());
        let name = name.map(|name| {
            div()
                .min_w_0()
                .text_type(sizes.words)
                .font_weight(FontWeight::MEDIUM)
                .child(name.clone())
        });
        let saying = self.saying.as_ref();
        let (stamp, room) = match saying {
            Some(saying) => saying.clock(id, self.time, space::SM, look, cx),
            None => (clock(self.time, look).into_any_element(), space::SM),
        };
        let head = design::wraps(div().flex(), ladder)
            .items_baseline()
            .gap_x(space::SM)
            .children(name)
            .children(aside.map(|aside| small(look).child(aside)))
            .child(stamp);
        let saying = saying.map(|saying| saying.drawn(id, heard, sizes.words, view, look, cx));
        let hung = Hung {
            mark,
            tall,
            room,
            joined,
        };
        let row = div().id(SharedString::from(id.to_owned()));
        let files = self.files.iter().map(|name| {
            small(look)
                .flex()
                .items_center()
                .gap(space::XS)
                .child(design::icon("paperclip", rail::ICON))
                .child(div().min_w_0().child(name.clone()))
        });
        hung.drawn(
            row,
            div().child(head).children(saying).children(files),
            look,
        )
    }
}

/// What was written and nobody was sent.
pub(super) fn wrote(
    id: &str,
    (saying, time): (&Saying, u64),
    joined: Joined,
    view: &Agents,
    look: &Look,
    cx: &mut Context<Agents>,
) -> Stateful<Div> {
    let named = design::heard([say!(written_to_nobody).to_owned(), design::clock(time)]);
    let (stamp, room) = saying.clock(id, time, space::SM, look, cx);
    let saying = saying.drawn(id, named, look.sizes.small, view, look, cx);
    let words = div()
        .child(small(look).child(say!(written_to_nobody)))
        .child(saying);
    let words = div()
        .flex()
        .items_start()
        .gap(space::SM)
        .text_color(look.theme.muted)
        .child(words.flex_1().min_w_0())
        .child(stamp);
    let hung = Hung {
        mark: rail::icon("message-square-off", look.theme.faint),
        tall: look.sizes.small.line_h(),
        room,
        joined,
    };
    hung.drawn(div().id(SharedString::from(id.to_owned())), words, look)
}

/// A reaction or an explicit mark that no reply is due.
pub(super) fn nodded(emoji: Option<&String>, joined: Joined, look: &Look) -> Div {
    let (icon, words) = match emoji {
        Some(emoji) => ("face-slightly-smiling", say!(reacted_with, emoji)),
        None => ("minus", say!(closed_without_words).to_owned()),
    };
    let hung = Hung {
        mark: rail::icon(icon, look.theme.muted),
        tall: look.sizes.small.line_h(),
        room: space::XS,
        joined,
    };
    hung.drawn(div(), small(look).child(words), look)
}

/// What reached the agent that nobody said to it, and in whose words else the same was told.
#[derive(Clone, PartialEq)]
pub(super) struct Told {
    pub key: String,
    pub icon: &'static str,
    pub tone: Tone,
    pub name: Option<String>,
    pub saying: Option<Saying>,
    pub others: Vec<(String, Saying)>,
    pub has_body: bool,
    pub reminders: Vec<(String, String)>,
    pub link: Option<String>,
    pub time: u64,
    pub is_open: bool,
    /// Whether it is that something was lost.
    pub is_alarm: bool,
}

/// What a press on news does.
enum Press {
    Unfolds,
    Opens(String),
    Nothing,
}

impl Told {
    /// Others told of the same thing: what they said stands under its own words once it is opened, and
    /// how the thing went is taken from the one that knows.
    pub(super) fn joined_by(&mut self, others: Vec<Told>) {
        let knows = others.iter().find(|told| told.tone != Tone::Quiet);
        if let Some(knows) = knows.filter(|_| self.tone == Tone::Quiet) {
            (self.icon, self.tone) = (knows.icon, knows.tone);
        }
        for told in others {
            self.link = self.link.take().or(told.link);
            let name = told.name.unwrap_or_default();
            self.others.extend(told.saying.map(|saying| (name, saying)));
        }
    }

    fn ink(&self, theme: &Theme) -> Hsla {
        match self.tone {
            Tone::Quiet => theme.muted,
            Tone::Good => theme.success,
            Tone::Warning => theme.warning,
            Tone::Danger => theme.danger,
        }
    }

    fn press(&self) -> Press {
        let is_cut = self.saying.as_ref().is_some_and(|saying| saying.is_long);
        let unfolds = self.has_body || is_cut || !self.others.is_empty();
        match &self.link {
            _ if unfolds => Press::Unfolds,
            Some(link) => Press::Opens(link.clone()),
            None => Press::Nothing,
        }
    }

    /// Its words on one line, with its name before them.
    fn line(&self, theme: &Theme) -> (String, StyledText) {
        let name = self.name.clone().unwrap_or_default();
        let line = self.saying.as_ref().filter(|_| !self.is_open);
        let line = line.map(|saying| saying.line.clone()).unwrap_or_default();
        let words = match (name.is_empty(), line.is_empty()) {
            (false, false) => format!("{name} · {line}"),
            _ => format!("{name}{line}"),
        };
        let named = match (self.is_alarm, name.is_empty()) {
            (true, _) => (0..words.len(), theme.danger),
            (false, true) => (0..words.len(), theme.foreground),
            (false, false) => (0..name.len(), theme.foreground),
        };
        (words.clone(), toned(words, [named]))
    }

    fn held(
        &self,
        id: &str,
        view: &Agents,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let whole = self.saying.as_ref();
        let whole = whole.map(|saying| saying.whole(id, sizes.small, view, look, cx));
        let others = self.others.iter().enumerate().map(|(at, (name, saying))| {
            let whole = saying.whole(&format!("{id}-{at}"), sizes.small, view, look, cx);
            let name = (!name.is_empty()).then(|| name.clone());
            let name = name.map(|name| div().text_color(theme.foreground).child(name));
            div().children(name).child(whole)
        });
        let others: Vec<Div> = others.collect();
        let open = self
            .link
            .iter()
            .map(|link| (say!(open).to_owned(), link.clone()));
        let links = open.chain(self.reminders.iter().cloned());
        let opens = links.enumerate().map(|(i, (label, link))| {
            let address = link.clone();
            let key = if i == 0 {
                format!("{id}-opens")
            } else {
                format!("{id}-opens-{i}")
            };
            let open = div()
                .id(SharedString::from(key))
                .resource(address)
                .min_h(ladder.hit)
                .flex()
                .items_center()
                .gap(space::XS);
            design::pressed(open, ladder)
                .role(Role::Link)
                .focusable()
                .on_click(move |_, _, cx| cx.host().open_link(&link))
                .child(label)
                .child(design::icon("arrow-up-right", rail::ICON))
        });
        small(look)
            .id(SharedString::from(format!("{id}-held")))
            .pb(space::SM)
            .flex()
            .flex_col()
            .items_start()
            .gap(space::SM)
            .children(whole)
            .children(others)
            .children(opens)
    }

    pub(super) fn drawn(
        &self,
        id: &str,
        joined: Joined,
        view: &Agents,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Stateful<Div> {
        let Look { ladder, theme, .. } = look;
        let press = self.press();
        let mark = match &press {
            Press::Unfolds => {
                let mark = design::fold_mark(self.is_open, ladder.icon_row);
                Some(mark.text_color(theme.faint).into_any_element())
            }
            Press::Opens(_) => Some(design::chevron(ladder, theme).into_any_element()),
            Press::Nothing => None,
        };
        let (heard, line) = self.line(theme);
        let folds = !self.is_open && matches!(&press, Press::Unfolds);
        let words = small(look)
            .flex_1()
            .min_w_0()
            .when(folds, |words| words.line_clamp(LINES))
            .child(line);
        let end = div()
            .flex_none()
            .h(look.sizes.small.line_h())
            .flex()
            .items_center()
            .gap(space::SM)
            .child(clock(self.time, look))
            .children(mark);
        let words = div()
            .flex()
            .items_start()
            .gap(space::SM)
            .child(words)
            .child(end);
        let hung = Hung {
            mark: rail::icon(self.icon, self.ink(theme)),
            tall: look.sizes.small.line_h(),
            room: room(look),
            joined,
        };
        let row = div().id(SharedString::from(format!("{id}-press")));
        let row = hung.drawn(row, words, look);
        let heard = design::heard([heard, design::clock(self.time)]);
        let row = match press {
            Press::Unfolds => design::pressed_row(row, ladder)
                .min_h(ladder.hit)
                .role(Role::Button)
                .aria_label(heard)
                .aria_expanded(self.is_open)
                .focusable()
                .on_click(toggler(self.key.clone(), cx)),
            Press::Opens(link) => {
                let address = link.clone();
                design::pressed_row(row, ladder)
                    .min_h(ladder.hit)
                    .resource(address)
                    .role(Role::Link)
                    .aria_label(heard)
                    .focusable()
                    .on_click(move |_, _, cx| cx.host().open_link(&link))
            }
            Press::Nothing => row,
        };
        let held = self.is_open.then(|| self.held(id, view, look, cx));
        let held = held.map(|held| rail::passed(held, joined, look));
        let told = div()
            .id(SharedString::from(id.to_owned()))
            .child(row)
            .child(design::unfolded(format!("{id}-unfolded"), held));
        match self.is_alarm {
            true => alarmed(told, look),
            false => told,
        }
    }
}

/// On the ground of what went wrong and that the agent was told nothing else of.
pub(super) fn alarmed(row: Stateful<Div>, look: &Look) -> Stateful<Div> {
    let edge = div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(space::HAIR)
        .bg(look.theme.danger);
    row.relative().bg(look.theme.danger_soft).child(edge)
}

/// The work between two things that were told, in one line until it is opened.
#[derive(Clone, PartialEq)]
pub(super) struct Folded {
    pub seq: u64,
    pub did: Vec<String>,
    pub failed: Option<String>,
    /// How long it took, none while it goes on.
    pub took: Option<u64>,
    pub is_open: bool,
}

impl Folded {
    pub(super) fn drawn(
        &self,
        joined: Joined,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Stateful<Div> {
        let Look { ladder, theme, .. } = look;
        let words = self.did.iter().chain(&self.failed);
        let words = words.cloned().collect::<Vec<_>>().join(" · ");
        let failed = self.failed.as_ref().map(|failed| {
            let from = words.len() - failed.len();
            (from..words.len(), theme.danger)
        });
        let goes_on = self.took.is_none();
        let took = self.took.filter(|took| *took >= 1_000).map(lasted);
        let state = goes_on.then(|| say!(working).to_owned());
        let heard = [words.clone()].into_iter().chain(took.clone()).chain(state);
        let heard = design::heard(heard);
        let end = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::SM)
            .children(took.map(|took| at_the_end(look).child(took)))
            .child(design::fold_mark(self.is_open, ladder.icon_row).text_color(theme.faint));
        let line = small(look)
            .flex_1()
            .min_w_0()
            .when(goes_on, |line| line.text_color(theme.foreground))
            .child(toned(words, failed));
        let line = div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(line)
            .child(end);
        let mark = match goes_on {
            true => steps::ring(theme).into_any_element(),
            false => rail::dot(look).into_any_element(),
        };
        let hung = Hung {
            mark,
            tall: look.sizes.small.line_h(),
            room: room(look),
            joined,
        };
        let seq = self.seq;
        let row = div().id(SharedString::from(format!("work-{seq}")));
        design::pressed_row(hung.drawn(row, line, look), ladder)
            .min_h(ladder.hit)
            .role(Role::Button)
            .aria_label(heard)
            .aria_expanded(self.is_open)
            .focusable()
            .on_click(
                cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                    view.fold_work(seq, cx);
                }),
            )
    }
}

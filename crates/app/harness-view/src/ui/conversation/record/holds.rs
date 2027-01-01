//! What the conversation holds now, in one line over its record: whether it works, whom it owes an
//! answer, what still runs and what it waits for. Pressed, it opens to a row for each of them that
//! leads to where it lies, and to the places it talks in.
use harness_contract::{Holding, OWN_NOTE, Owed, Place};
use view::design::{rem, space};
use view::prelude::*;
use view::{Div, Memo, Rems, Stateful};
use working_view::steps;

use super::super::before::day;
use super::super::{Ink, Look};
use super::told::{small, toned};
use crate::Agents;
use crate::entries::{Entry, waiting};
use crate::holds::Holds;
use crate::places::is_a_room;
use crate::record::How;
use crate::talk::Talk;
use crate::ui::{opened, toggler};
use crate::words::lasted;

const PART: &str = "record-holds";
const DOT: Rems = rem(8.);
const ICON: Rems = rem(16.);
const CUT_AT: usize = 200;

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Icon(&'static str),
    Runs,
}

/// One thing it holds.
struct One {
    mark: Mark,
    ink: Ink,
    /// What it is, before whose or which it is.
    lead: Option<&'static str>,
    named: String,
    says: Option<String>,
    since: Option<u64>,
    link: Option<String>,
}

fn one(icon: &'static str, named: String) -> One {
    One {
        mark: Mark::Icon(icon),
        ink: Ink::Muted,
        lead: None,
        named,
        says: None,
        since: None,
        link: None,
    }
}

fn since(now: u64, then: u64) -> String {
    lasted(now.saturating_sub(then))
}

/// When what it owes an answer was said, and its words, where the record that is read holds it.
fn asked(view: &Agents, talk: &Talk, owed: &Owed) -> Option<(u64, String)> {
    let told = talk.groups.iter().rev().flat_map(|group| &group.told);
    let mut asked = told.flat_map(|told| {
        let heard = told.entries.iter().filter_map(|entry| match entry {
            Entry::Heard(heard) => Some(heard),
            _ => None,
        });
        heard.map(|heard| (told.time, heard))
    });
    let (time, heard) = asked.find(|(_, heard)| heard.owed() == Some(owed.id))?;
    let names = view.called().names;
    let text = crate::ui::said::Text::of(&heard.words, &talk.labels, names);
    Some((time, text.line(names)))
}

/// What a place is called, where its program or its room says it.
fn place_name(view: &Agents, holds: &Holds, place: &Place) -> Option<String> {
    let at = place.resource();
    if is_a_room(&at) {
        return Some(super::rows::room_name(view, &at));
    }
    holds.opening(place)?.title.clone()
}

fn link_to(view: &Agents, holds: &Holds, place: &Place) -> Option<String> {
    holds.opening(place)?.link(&view.chain)
}

fn held_as(view: &Agents, talk: &Talk, holds: &Holds, holding: &Holding) -> One {
    match holding {
        Holding::Owes { owed, name } => {
            let place = Place::from(owed.at.clone());
            let asked = asked(view, talk, owed);
            let at = match &asked {
                Some((time, _)) => design::clock(*time),
                None => say!(message_number, number = owed.seq.to_string()),
            };
            let says = asked.as_ref().map(|(_, words)| words.clone());
            One {
                ink: Ink::Warning,
                lead: Some(say!(owes)),
                says: says.or_else(|| place_name(view, holds, &place)),
                since: asked.map(|(time, _)| time),
                link: link_to(view, holds, &place),
                ..one("inbox", format!("{name} · {at}"))
            }
        }
        Holding::Runs { doing, since, .. } => One {
            mark: Mark::Runs,
            since: *since,
            ..one("", design::capital(doing))
        },
        Holding::Awaits {
            program,
            about,
            since,
        } => {
            let named = about.as_ref().map(|link| talk.labels.shown(link));
            One {
                since: *since,
                link: about.clone(),
                ..one(
                    "clock",
                    named.unwrap_or_else(|| design::program_called(program)),
                )
            }
        }
        Holding::Handed { taker, place } => {
            let name = view.called().name(*taker);
            let named = match place_name(view, holds, place) {
                Some(place) => say!(name_in_place, name, place),
                None => name,
            };
            One {
                link: link_to(view, holds, place),
                ..one("at-sign", named)
            }
        }
        Holding::Booked {
            height, time, note, ..
        } => {
            let now = view.record().now;
            let named = match time {
                Some(time) => format!("{} {}", day(now, *time), design::clock(*time)),
                None => say!(at_block, height = *height),
            };
            let note = note.as_ref();
            let note = note.map(|note| note.strip_prefix(OWN_NOTE).unwrap_or(note).trim());
            One {
                says: note.filter(|note| !note.is_empty()).map(str::to_owned),
                ..one("play", named)
            }
        }
        Holding::AsksAgain { .. } => one("rotate-cw", design::capital(say!(asks_its_model_again))),
    }
}

/// What reached it and waits for its turn to end to be told to it.
fn untold(view: &Agents, talk: &Talk) -> Vec<One> {
    let shown = talk.shown().into_iter();
    let waits = shown.flat_map(|shown| &shown.held).flat_map(waiting);
    let waits = waits.map(|waits| {
        let (_, name) = super::super::about::asker(view, waits.by, waits.name.as_ref());
        One {
            lead: Some(say!(waiting)),
            says: Some(waits.text),
            ..one("message-square", name)
        }
    });
    waits.collect()
}

/// The places it was given or bound to, by name.
fn talks_in(view: &Agents, holds: &Holds) -> Option<One> {
    let names = holds.places.iter();
    let mut names: Vec<String> = names
        .filter_map(|place| place_name(view, holds, place))
        .collect();
    names.dedup();
    (!names.is_empty()).then(|| One {
        lead: Some(say!(talks_in)),
        ..one("hash", names.join(" · "))
    })
}

/// The line that says it all: how it stands, before what it holds.
fn head(view: &Agents, talk: &Talk) -> (Ink, String, Vec<String>) {
    let record = view.record();
    let read = talk.holds.read.as_ref();
    let held = read.into_iter().flat_map(|holds| &holds.held);
    let (mut owed, mut runs, mut waits) = (Vec::new(), 0_u64, 0_u64);
    for holding in held {
        match holding {
            Holding::Owes { name, .. } if owed.contains(name) => {}
            Holding::Owes { name, .. } => owed.push(name.clone()),
            Holding::Runs { .. } => runs += 1,
            Holding::Awaits { .. }
            | Holding::Handed { .. }
            | Holding::Booked { .. }
            | Holding::AsksAgain { .. } => waits += 1,
        }
    }
    let owes = (!owed.is_empty()).then(|| say!(owes_names, names = design::listed(&owed)));
    let runs = (runs > 0).then(|| say!(running_count, count = runs));
    let waits = (waits > 0).then(|| say!(waits_count, count = waits));
    let stands = match record.how(talk.id) {
        How::Works => {
            let act = record.doing(talk.id).act();
            let rest = [Some(act), owes, runs, waits].into_iter().flatten();
            return (Ink::Highlight, say!(working).to_owned(), rest.collect());
        }
        How::Stopped => Some((Ink::Danger, say!(stopped_on_error).to_owned())),
        How::AsksAgain => Some((Ink::Warning, design::capital(say!(asks_its_model_again)))),
        How::Waits(..) | How::Answered(_) | How::Inactive | How::Rests => None,
    };
    let owes = owes.map(|owes| (Ink::Warning, owes));
    let runs = runs.map(|runs| (Ink::Highlight, runs));
    let waits = waits.map(|waits| (Ink::Muted, waits));
    let mut all = [stands, owes, runs, waits].into_iter().flatten();
    let Some((ink, first)) = all.next() else {
        return match read {
            Some(_) => (Ink::Plain, say!(nothing_waiting).to_owned(), Vec::new()),
            None => (Ink::Plain, String::new(), Vec::new()),
        };
    };
    (ink, first, all.map(|(_, words)| words).collect())
}

impl One {
    fn drawn(&self, at: usize, look: &Look) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let mark = match self.mark {
            Mark::Icon(icon) => {
                let tone = self.ink.hue(theme);
                let icon = design::icon(icon, ICON).text_color(tone);
                icon.into_any_element()
            }
            Mark::Runs => steps::ring(theme).into_any_element(),
        };
        let mark = div()
            .flex_none()
            .size(ICON)
            .h(sizes.small.line_h())
            .flex()
            .items_center()
            .justify_center()
            .child(mark);
        let (words, tones) = match self.lead {
            Some(lead) => {
                let words = format!("{lead} {}", self.named);
                let named = lead.len()..words.len();
                let tones = [
                    (0..lead.len(), self.ink.hue(theme)),
                    (named, theme.foreground),
                ];
                (words, tones.to_vec())
            }
            None => {
                let whole = 0..self.named.len();
                (self.named.clone(), vec![(whole, theme.foreground)])
            }
        };
        let says = self.says.as_ref().map(|says| {
            let says: String = says.chars().take(CUT_AT).collect();
            design::one_line(div(), ladder).child(says)
        });
        let heard = design::heard([words.clone()].into_iter().chain(self.says.clone()));
        let words = small(look)
            .flex_1()
            .min_w_0()
            .child(toned(words, tones))
            .children(says);
        let since = self.since.map(|then| {
            let id = SharedString::from(format!("{PART}-{at}-since"));
            small(look).flex_none().child(design::aged(id, then, since))
        });
        let row = div().id(SharedString::from(format!("{PART}-{at}")));
        let row = look
            .inset(row)
            .min_h(ladder.hit)
            .py(space::MD)
            .flex()
            .items_start()
            .gap(space::MD)
            .border_t_1()
            .border_color(theme.border)
            .child(mark)
            .child(words)
            .children(since);
        let Some(link) = self.link.clone() else {
            return row;
        };
        let address = link.clone();
        design::pressed_row(row.resource(address), ladder)
            .role(Role::Link)
            .aria_label(heard)
            .focusable()
            .on_click(move |_, _, cx| cx.host().open_link(&link))
            .child(design::chevron(ladder, theme))
    }
}

/// A band under the tabs, which stands however little there is to say, so that the record under it
/// stays where it is.
pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let Look { ladder, theme, .. } = &look;
        let band = div()
            .id(PART)
            .flex_none()
            .max_h_full()
            .bg(theme.surface_raised)
            .border_b_1()
            .border_color(theme.border);
        let Some(talk) = view.talk() else {
            return band.min_h(ladder.hit);
        };
        let holds = talk.holds.read.as_ref();
        let mut every = untold(view, &talk);
        if let Some(holds) = holds {
            let held = holds.held.iter();
            let held = held.map(|holding| held_as(view, &talk, holds, holding));
            every.splice(0..0, held.collect::<Vec<One>>());
            every.extend(talks_in(view, holds));
        }
        let key = format!("{PART}-{}", talk.id);
        let opens = !every.is_empty();
        let is_open = opens && opened(view, &key, false);
        let (ink, first, rest) = head(view, &talk);
        let is_hollow = matches!(ink, Ink::Plain);
        let dot = div().flex_none().size(DOT).rounded_full();
        let dot = match is_hollow {
            true => dot.border_1().border_color(theme.faint),
            false => dot.bg(ink.hue(theme)),
        };
        let words = [first.clone()].into_iter().chain(rest);
        let words = words.collect::<Vec<_>>().join(" · ");
        let tone = match is_hollow {
            true => theme.muted,
            false => theme.foreground,
        };
        let said = toned(words.clone(), [(0..first.len(), tone)]);
        let line = design::one_line(small(&look).flex_1().min_w_0(), ladder).child(said);
        let mark = design::drop_mark(is_open, ladder.icon_row).text_color(theme.faint);
        let head = div().id("record-holds-head");
        let head = look
            .inset(head)
            .min_h(ladder.hit)
            .flex()
            .items_center()
            .gap(space::SM)
            .child(dot)
            .child(line)
            .children(opens.then_some(mark));
        let head = match opens {
            true => design::pressed_row(head, ladder)
                .role(Role::Button)
                .aria_label(design::heard([words]))
                .aria_expanded(is_open)
                .focusable()
                .on_click(toggler(key, cx)),
            false => head,
        };
        let rows = is_open.then(|| {
            let rows = every.iter().enumerate();
            let rows: Vec<Stateful<Div>> = rows.map(|(at, one)| one.drawn(at, &look)).collect();
            div()
                .id("record-holds-rows")
                .max_h(rem(360.))
                .overflow_y_scroll()
                .children(rows)
        });
        band.child(head)
            .child(design::unfolded("record-holds-unfolded", rows))
    })
}

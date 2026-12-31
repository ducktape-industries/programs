//! A call in the record: what it did on one line and what it took on another, and, unfolded in its
//! place, what was sent and what came back by the fields each has. A press on either opens it whole.
use serde_json::Value;
use view::design::{fonts, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::Look;
use crate::Agents;
use crate::entries::{Call, said};
use crate::talk::Talk;
use crate::ui::payload::Opened;
use crate::ui::{copy_chip, placeholders};
use crate::unfolded::{Back, Unfolded};

const FIELDS: usize = 8;
const LINES: usize = 4;
const PLAIN: usize = 10;
const ACROSS: usize = 240;
const NAME: usize = 14;
/// How wide a letter of the data face is, in its size.
const LETTER: f32 = 0.6;

/// An unfolded call, as far as it is read.
#[derive(Clone, PartialEq)]
struct Shown {
    took: Option<String>,
    back: Option<Back>,
    unread: Option<String>,
    in_parts: Option<u64>,
    meta: String,
    copied: Option<design::Answered>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Made {
    is_refused: bool,
    shown: Option<Shown>,
}

/// What was sent or came back, as its fields or as it was written.
struct Table<'a> {
    key: String,
    label: &'static str,
    opens: &'static str,
    text: &'a str,
    is_refused: bool,
}

impl Shown {
    fn of(view: &Agents, talk: &Talk, call: &Call, meta: &str, cx: &App) -> Shown {
        let end = talk.ended(call);
        let read = end.and_then(|end| end.read.as_ref());
        let seq = read.and_then(Unfolded::ended).map(|end| end.seq);
        let withheld = talk.shown().into_iter().flat_map(|shown| &shown.withheld);
        let mut withheld = withheld.filter(|withheld| Some(withheld.seq) == seq);
        let took = |read: &Unfolded| read.took(call);
        let answered = call.answered.clone().map(Back::Answered);
        Shown {
            took: call.took.clone().or_else(|| read.and_then(took)),
            back: answered.or_else(|| read.map(|read| read.back(call, &talk.results))),
            unread: end
                .and_then(|end| end.refused.as_ref())
                .map(design::sentence),
            in_parts: withheld.next().map(|withheld| withheld.size),
            copied: view.answers.of(meta, cx),
            meta: meta.to_owned(),
        }
    }
}

impl Made {
    pub(super) fn of(view: &Agents, talk: &Talk, call: &Call, meta: &str, cx: &App) -> Made {
        let is_open = talk.is_open(call);
        Made {
            is_refused: call.why.is_some() || talk.is_refused(&call.part),
            shown: is_open.then(|| Shown::of(view, talk, call, meta, cx)),
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    pub(super) fn is_refused(&self) -> bool {
        self.is_refused
    }

    pub(super) fn line(&self, call: &Call) -> String {
        let line = match &call.why {
            Some(why) => crate::words::first_line(why),
            None => call.line(),
        };
        line.chars().take(ACROSS).collect()
    }

    pub(super) fn says(&self, call: &Call, look: &Look) -> Option<Div> {
        let ink = match call.why.is_some() {
            true => look.theme.danger,
            false => look.theme.muted,
        };
        let line = self.line(call);
        let is_told = !line.is_empty();
        is_told.then(|| {
            let line = design::one_line(div(), &look.ladder).child(line);
            mono(line, look).text_color(ink)
        })
    }

    pub(super) fn held(
        &self,
        id: &str,
        call: &Call,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Option<Div> {
        let Look { ladder, theme, .. } = look;
        let shown = self.shown.as_ref()?;
        let unread = shown.unread.clone().map(|why| {
            let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
            design::refused(&format!("{id}-unread"), why, ladder, theme, again)
        });
        let is_reading = unread.is_none() && shown.back.is_none();
        let to_come =
            is_reading.then(|| placeholders::words(format!("{id}-loading"), theme, ladder));
        let stays = call
            .is_hidden
            .then(|| quiet(say!(what_it_held_stays_on_its_computer), look));
        let took = shown.took.as_deref().filter(|_| !call.is_hidden);
        let took = took.map(|took| {
            let table = Table {
                key: format!("{id}-sent"),
                label: say!(sent),
                opens: say!(open_what_was_sent),
                text: took,
                is_refused: false,
            };
            table.drawn(look, cx)
        });
        let back = shown
            .back
            .as_ref()
            .map(|back| came_back(id, call, back, look, cx));
        let in_parts = shown.in_parts.map(|size| {
            let size = say!(bytes, size);
            let words = say!(size_more_than_agent_reads, size);
            quiet(&words, look)
        });
        let meta = copy_chip(
            format!("{id}-meta"),
            shown.meta.clone(),
            shown.copied,
            cx,
            theme,
            ladder,
        );
        Some(
            div()
                .pb(space::SM)
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(took)
                .children(stays)
                .children(back)
                .children(in_parts)
                .children(to_come)
                .children(unread)
                .child(div().flex().child(meta)),
        )
    }
}

fn mono(element: Div, look: &Look) -> Div {
    element
        .font_family(fonts::FAMILY_MONO)
        .text_type(look.ladder.secondary)
}

fn quiet(words: &str, look: &Look) -> Div {
    div()
        .text_type(look.sizes.small)
        .text_color(look.theme.muted)
        .child(words.to_owned())
}

fn came_back(
    id: &str,
    call: &Call,
    back: &Back,
    look: &Look,
    cx: &mut Context<Agents>,
) -> AnyElement {
    let (text, is_refused) = match back {
        Back::Reading => {
            let id = format!("{id}-back-loading");
            return placeholders::words(id, &look.theme, &look.ladder).into_any_element();
        }
        Back::StillRuns => return quiet(say!(has_not_come_back_yet), look).into_any_element(),
        Back::Voided => return quiet(say!(taken_back_before_it_ran), look).into_any_element(),
        Back::ToCome => {
            let words = say!(what_came_back_is_still);
            return quiet(words, look).into_any_element();
        }
        Back::Well => return quiet(say!(came_back_well), look).into_any_element(),
        Back::Answered(text) => (text, false),
        Back::Refused(text) => (text, true),
    };
    if text.is_empty() {
        let words = match is_refused {
            true => say!(refused_and_no_more_of),
            false => say!(came_back_with_nothing),
        };
        return quiet(words, look).into_any_element();
    }
    let table = Table {
        key: format!("{id}-back"),
        label: match is_refused {
            true => say!(refused),
            false => say!(came_back),
        },
        opens: match call.why {
            Some(_) => say!(open_why_it_was_refused),
            None => say!(open_what_came_back),
        },
        text,
        is_refused,
    };
    table.drawn(look, cx).into_any_element()
}

fn clipped(text: &str, lines: usize) -> String {
    let lines = text.lines().take(lines);
    let lines = lines.map(|line| line.chars().take(ACROSS * LINES).collect::<String>());
    lines.collect::<Vec<_>>().join("\n")
}

impl Table<'_> {
    fn heard(&self) -> String {
        let drawn: Vec<String> = match serde_json::from_str(self.text) {
            Ok(Value::Object(fields)) => {
                let fields = fields.iter().take(FIELDS);
                fields
                    .map(|(name, value)| format!("{name}: {}", clipped(&said(value), LINES)))
                    .collect()
            }
            Ok(Value::String(text)) => vec![clipped(&text, PLAIN)],
            _ => vec![clipped(self.text, PLAIN)],
        };
        design::heard(drawn)
    }

    fn fields(fields: &serde_json::Map<String, Value>, look: &Look) -> Div {
        let longest = fields.keys().map(|name| name.chars().count()).max();
        let letters = longest.unwrap_or(0).min(NAME) as f32;
        let across = look.ladder.secondary.size * (letters * LETTER) + space::HAIR;
        let rows = fields.iter().take(FIELDS).map(|(name, value)| {
            let value = clipped(&said(value), LINES);
            div()
                .flex()
                .gap(space::MD)
                .child(
                    div()
                        .flex_none()
                        .w(across)
                        .truncate()
                        .text_color(look.theme.muted)
                        .child(name.clone()),
                )
                .child(div().flex_1().min_w_0().line_clamp(LINES).child(value))
        });
        let rows: Vec<Div> = rows.collect();
        let more = fields.len().saturating_sub(FIELDS);
        let more = (more > 0).then(|| {
            let more = say!(more_fields, more);
            quiet(&more, look)
        });
        mono(div(), look)
            .flex()
            .flex_col()
            .gap(space::HAIR)
            .children(rows)
            .children(more)
    }

    fn drawn(&self, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let body = match serde_json::from_str(self.text) {
            Ok(Value::Object(fields)) => Table::fields(&fields, look),
            Ok(Value::String(text)) => {
                mono(div().line_clamp(PLAIN), look).child(clipped(&text, PLAIN))
            }
            _ => mono(div().line_clamp(PLAIN), look).child(clipped(self.text, PLAIN)),
        };
        let opened = Opened::of(&self.key, self.label, self.text, self.is_refused);
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
            view.open_payload(opened.clone(), window, cx);
        });
        let head = div()
            .flex()
            .items_center()
            .text_type(sizes.small)
            .text_color(match self.is_refused {
                true => theme.danger,
                false => theme.muted,
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.label),
            )
            .child(design::chevron(ladder, theme).flex_none());
        let table = div()
            .id(SharedString::from(Opened::row_of(&self.key)))
            .min_h(ladder.hit)
            .min_w_0()
            .px(space::MD)
            .py(space::SM)
            .flex()
            .flex_col()
            .gap(space::XXS)
            .bg(theme.surface);
        design::pressed_row(table, ladder)
            .role(Role::Button)
            .aria_label(self.opens)
            .aria_description(self.heard())
            .focusable()
            .on_click(open)
            .child(head)
            .child(body)
    }
}

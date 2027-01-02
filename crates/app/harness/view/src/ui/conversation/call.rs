//! A call of the record, opened in its place: what was sent and what came back in one box, a command
//! and what it printed as a shell shows them, any other by the fields each has. A press on either
//! opens it whole.
use harness_contract::ToolKind;
use serde_json::Value;
use view::design::{fonts, space};
use view::prelude::*;
use view::{Div, Stateful};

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
pub(super) struct Shown {
    took: Option<String>,
    back: Option<Back>,
    unread: Option<String>,
    in_parts: Option<u64>,
    meta: String,
    copied: Option<design::Answered>,
}

/// What was sent or came back, as it is drawn.
struct Half<'a> {
    key: String,
    label: &'static str,
    opens: &'static str,
    text: &'a str,
    is_refused: bool,
    /// Whether it is a command or what one printed, which is drawn as a shell shows it.
    is_a_shells: bool,
}

impl Shown {
    pub(super) fn of(view: &Agents, talk: &Talk, call: &Call, meta: &str, cx: &App) -> Shown {
        let end = talk.ended(call);
        let read = end.and_then(|end| end.read.as_ref());
        let seq = read.and_then(Unfolded::ended).map(|end| end.seq);
        let withheld = talk.shown().into_iter().flat_map(|shown| &shown.withheld);
        let mut withheld = withheld.filter(|withheld| Some(withheld.seq) == seq);
        let took = |read: &Unfolded| read.took(call);
        let answered = call.answered.clone().map(Back::Answered);
        Shown {
            took: call.took.clone().or_else(|| read.and_then(took)),
            back: answered.or_else(|| {
                read.map(|read| read.back(call, &talk.results, talk.why(call).is_some()))
            }),
            unread: end
                .and_then(|end| end.refused.as_ref())
                .map(design::sentence),
            in_parts: withheld.next().map(|withheld| withheld.size),
            copied: view.answers.of(meta, cx),
            meta: meta.to_owned(),
        }
    }

    fn command(&self) -> Option<String> {
        let took = serde_json::from_str::<Value>(self.took.as_deref()?).ok()?;
        took["command"].as_str().map(str::to_owned)
    }

    pub(super) fn drawn(
        &self,
        id: &str,
        call: &Call,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Div {
        let Look { ladder, theme, .. } = look;
        let unread = self.unread.clone().map(|why| {
            let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
            design::refused(&format!("{id}-unread"), why, ladder, theme, again)
        });
        let is_reading = unread.is_none() && self.back.is_none();
        let to_come =
            is_reading.then(|| placeholders::words(format!("{id}-loading"), theme, ladder));
        let to_come = to_come.map(|to_come| padded(look).child(to_come).into_any_element());
        let stays = call.is_hidden().then(|| {
            let stays = quiet(say!(what_it_held_stays_on_its_computer), look);
            padded(look).child(stays).into_any_element()
        });
        let is_a_shells = call.kind == Some(ToolKind::Runs) && self.command().is_some();
        let took = self.took.as_deref().filter(|_| !call.is_hidden());
        let took = took.map(|took| {
            let half = Half {
                key: format!("{id}-sent"),
                label: say!(sent),
                opens: say!(open_what_was_sent),
                text: took,
                is_refused: false,
                is_a_shells,
            };
            half.drawn(look, cx).into_any_element()
        });
        let back = self.back.as_ref();
        let back = back.map(|back| came_back(id, call, back, is_a_shells, look, cx));
        let halves = [took, stays, back, to_come].into_iter().flatten();
        let halves = halves.enumerate().map(|(at, half)| {
            div()
                .when(at > 0, |half| half.border_t_1().border_color(theme.border))
                .child(half)
        });
        let halves: Vec<Div> = halves.collect();
        let is_boxed = !halves.is_empty();
        let boxed = is_boxed.then(|| {
            div()
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface)
                .children(halves)
        });
        let in_parts = self.in_parts.map(|size| {
            let size = say!(bytes, size);
            let words = say!(size_more_than_agent_reads, size);
            quiet(&words, look)
        });
        let meta = copy_chip(
            format!("{id}-meta"),
            self.meta.clone(),
            self.copied,
            cx,
            theme,
            ladder,
        );
        div()
            .pb(space::SM)
            .flex()
            .flex_col()
            .gap(space::XS)
            .children(boxed)
            .children(in_parts)
            .children(unread)
            .child(div().flex().child(meta))
    }
}

fn padded(look: &Look) -> Div {
    div()
        .min_h(look.ladder.hit)
        .px(space::MD)
        .py(space::SM)
        .flex()
        .flex_col()
        .justify_center()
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
    is_a_shells: bool,
    look: &Look,
    cx: &mut Context<Agents>,
) -> AnyElement {
    let said = |words: &str| {
        let said = padded(look).child(quiet(words, look));
        said.into_any_element()
    };
    let (text, is_refused) = match back {
        Back::Reading => {
            let id = format!("{id}-back-loading");
            let to_come = placeholders::words(id, &look.theme, &look.ladder);
            return padded(look).child(to_come).into_any_element();
        }
        Back::StillRuns => return said(say!(has_not_come_back_yet)),
        Back::Voided => return said(say!(taken_back_before_it_ran)),
        Back::ToCome => return said(say!(what_came_back_is_still)),
        Back::Well => return said(say!(came_back_well)),
        Back::Answered(text) => (text, false),
        Back::Refused(text) => (text, true),
    };
    if text.is_empty() {
        return match is_refused {
            true => said(say!(refused_and_no_more_of)),
            false => said(say!(came_back_with_nothing)),
        };
    }
    let half = Half {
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
        is_a_shells,
    };
    half.drawn(look, cx).into_any_element()
}

fn clipped(text: &str, lines: usize) -> String {
    let lines = text.lines().take(lines);
    let lines = lines.map(|line| line.chars().take(ACROSS * LINES).collect::<String>());
    lines.collect::<Vec<_>>().join("\n")
}

impl Half<'_> {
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

    /// What a shell shows of it: the command it was given, or what that printed.
    fn in_a_shell(&self) -> Option<String> {
        if !self.is_a_shells {
            return None;
        }
        let read: Value = serde_json::from_str(self.text).ok()?;
        if let Some(command) = read["command"].as_str() {
            return Some(format!("$ {command}"));
        }
        let printed = ["stdout", "stderr"].map(|stream| read[stream].as_str());
        let printed = printed.into_iter().flatten().map(str::trim_end);
        let printed: Vec<&str> = printed.filter(|text| !text.is_empty()).collect();
        (!printed.is_empty()).then(|| printed.join("\n"))
    }

    fn drawn(&self, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let plain = |text: &str| mono(div().line_clamp(PLAIN), look).child(clipped(text, PLAIN));
        let shell = self.in_a_shell();
        let is_a_shells = shell.is_some();
        let body = match (shell, serde_json::from_str(self.text)) {
            (Some(shell), _) => plain(&shell),
            (None, Ok(Value::Object(fields))) => Half::fields(&fields, look),
            (None, Ok(Value::String(text))) => plain(&text),
            (None, _) => plain(self.text),
        };
        let opened = Opened::of(&self.key, self.label, self.text, self.is_refused);
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
            view.open_payload(opened.clone(), window, cx);
        });
        let label = (!is_a_shells).then(|| {
            div()
                .text_type(sizes.small)
                .text_color(match self.is_refused {
                    true => theme.danger,
                    false => theme.muted,
                })
                .child(self.label)
        });
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .children(label)
            .child(body);
        let half = div()
            .id(SharedString::from(Opened::row_of(&self.key)))
            .min_h(ladder.hit)
            .min_w_0()
            .px(space::MD)
            .py(space::SM)
            .flex()
            .items_start()
            .gap(space::SM);
        design::pressed_row(half, ladder)
            .role(Role::Button)
            .aria_label(self.opens)
            .aria_description(self.heard())
            .focusable()
            .on_click(open)
            .child(words)
            .child(design::chevron(ladder, theme))
    }
}

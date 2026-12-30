//! Everyone's work as it is drawn (`front`): what stopped in red over what waits on the reader, who is
//! at what, what waits on others and what finished, with a rule between sections alone. Each line is
//! drawn again only as its words move.
use view::design::{Ladder, Rim, Type, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};
use working_view::aloud;
use working_view::asks::{Asks, Under, asks};
use working_view::day::{Column, Day, day};
use working_view::lists::{Look, Sizes, is_wide, section_head, tool_card};

use crate::front::{
    ASKED, Front, Group, LISTED, Line, Listed, OPENS, Person, Piece, Stop, WAITING, Wants, Way,
};
use crate::read::Unserved;
use crate::ui::opens;
use crate::ui::tokens::clock_of;
use crate::words::age;
use crate::work::Shelf;

const DOES_ACROSS: Rems = rem(240.);
pub(super) const BESIDE_THE_WORDS: f64 = 16.;

fn wants(
    wants: Wants,
    cx: &Context<Front>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |_: &mut Front, _: &ClickEvent, _, cx| cx.emit(wants.clone()))
}

fn leaves(
    way: Way,
    wants: Wants,
    cx: &Context<Front>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |front: &mut Front, _: &ClickEvent, _, cx| {
        front.left_by(way.clone());
        cx.emit(wants.clone());
    })
}

fn section() -> Div {
    div().flex().flex_col().flex_none()
}

fn pressable(row: Stateful<Div>, look: &Look) -> Stateful<Div> {
    let raised = look.theme.surface;
    let row = design::wraps(row, &look.ladder)
        .flex()
        .flex_none()
        .items_start()
        .gap_x(rem(12.))
        .px(rem(look.sizes.side))
        .py(look.sizes.above)
        .hover(move |style| style.bg(raised));
    design::pressed_row(row, &look.ladder)
        .role(Role::Button)
        .focusable()
}

fn worded(size: Type, ink: Hsla, words: impl Into<SharedString>) -> Div {
    div().text_type(size).text_color(ink).child(words.into())
}

fn words() -> Div {
    design::beside(div()).flex().flex_col().gap(space::XXS)
}

fn title(said: &str, lines: usize, look: &Look) -> Div {
    let said = div()
        .min_w_0()
        .text_type(look.sizes.title)
        .font_weight(look.sizes.title_weight)
        .child(said.to_owned());
    look.sizes.lines(said, lines)
}

fn titled(line: &Line, lines: usize, look: &Look) -> Div {
    let Look { sizes, theme, .. } = look;
    design::wraps(div(), &look.ladder)
        .flex()
        .items_start()
        .gap_x(rem(12.))
        .child(design::beside(title(&line.title, lines, look)))
        .child(
            div()
                .text_type(sizes.small)
                .text_color(theme.muted)
                .flex_none()
                .pt(rem(2.))
                .children(line.since.map(|since| design::aged("ago", since, age))),
        )
}

fn drawn(line: &Line, each: &str, look: &Look, cx: &Context<Front>) -> Memo {
    let id = line.id(each);
    let (line, look) = (line.clone(), *look);
    let deps = (line.clone(), look.sizes);
    cx.memo(id.clone(), deps, move |_, _, cx| {
        let Look { sizes, theme, .. } = &look;
        let titled = titled(&line, sizes.title_lines.min(2), &look);
        let said = worded(sizes.now, theme.muted, line.words.clone());
        let said = sizes.lines(said, 2);
        let way = vec![id.clone()];
        let row = div()
            .id(id.clone())
            .motion(design::slides())
            .aria_label(aloud(&line.title))
            .aria_description(line.heard(cx))
            .when_some(line.link.clone(), |row, link| row.resource(link))
            .on_click(leaves(way, Wants::Open(line.key.clone()), cx));
        pressable(row, &look)
            .child(design::face(line.wearer.clone(), sizes.face, theme))
            .child(words().child(titled).child(said))
    })
}

fn lines(lines: &[Line], each: &str, look: &Look, cx: &Context<Front>) -> Vec<Memo> {
    lines
        .iter()
        .map(|line| drawn(line, each, look, cx))
        .collect()
}

fn more(
    (of, named): (&str, &'static str),
    shelf: Shelf,
    listed: &Listed,
    look: &Look,
    cx: &Context<Front>,
) -> Option<Stateful<Div>> {
    listed.more.then(|| {
        let press = wants(Wants::More(shelf), cx);
        let id = SharedString::from(format!("work-{of}-more"));
        let button = design::button(id, say!(show_more), &look.ladder, &look.theme, press)
            .named(named)
            .small();
        div()
            .id(format!("work-{of}-more-line"))
            .motion(design::slides())
            .flex()
            .px(rem(look.sizes.side))
            .py(space::SM)
            .child(button)
    })
}

fn folded(
    id: String,
    said: Div,
    is_open: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    look: &Look,
) -> Stateful<Div> {
    let raised = look.theme.surface;
    let line = div()
        .id(id)
        .motion(design::slides())
        .flex()
        .flex_none()
        .items_center()
        .gap(rem(12.))
        .px(rem(look.sizes.side))
        .py(space::SM)
        .min_h(look.ladder.hit)
        .hover(move |style| style.bg(raised))
        .child(said)
        .child(design::fold_mark(is_open, look.ladder.icon_row));
    design::pressed_row(line, &look.ladder)
        .role(Role::Button)
        .aria_expanded(is_open)
        .focusable()
        .on_click(press)
}

impl Front {
    fn stop(&self, stop: &Stop, look: &Look, cx: &Context<Front>) -> Memo {
        let conversation = stop.line.conversation;
        let is_whole = self.is_whole(conversation);
        let is_asked = self.read.asks_again == Some(conversation);
        let is_open = is_asked || !self.read.sending;
        let id = stop.line.id(LISTED);
        let copy = format!("{id}-error");
        let copied = self.answers.of(&copy, cx);
        let models = self.read.models.clone();
        let (stop, look) = (stop.clone(), *look);
        let state = (is_whole, is_asked, is_open, copied);
        let deps = (stop.clone(), state, models.clone(), look.sizes);
        cx.memo(id.clone(), deps, move |front, _, cx| {
            let Look {
                sizes,
                ladder,
                theme,
            } = &look;
            let Stop {
                line,
                why,
                whole,
                unserved,
            } = &stop;
            let called = aloud(&line.title);
            let face = design::face(line.wearer.clone(), sizes.face, theme);
            let face = design::rimmed("face", face, sizes.face, Some(Rim::Stopped), theme);
            let on = match (unserved, models.clone()) {
                (Some(Unserved::Held(_)), _) => None,
                (Some(Unserved::NoAccount(_)), Some(link)) => {
                    let models = opens("models".to_owned(), say!(open_models), link, theme, ladder);
                    let models = models.named(say!(open_models_called, called));
                    Some(models.small().into_any_element())
                }
                _ => {
                    let again = wants(Wants::Retry(conversation), cx);
                    let again = design::button("again", say!(try_again), ladder, theme, again)
                        .named(say!(try_again_called, called))
                        .busy(is_asked)
                        .enabled(is_open);
                    Some(again.small().into_any_element())
                }
            };
            let error = whole.is_some().then(|| {
                let press = cx.listener(move |front: &mut Front, _: &ClickEvent, _, cx| {
                    front.shows_whole(conversation, cx);
                });
                let label = worded(sizes.now, theme.muted, say!(whole_error));
                let fold = div()
                    .id("whole")
                    .flex()
                    .items_center()
                    .gap(space::XS)
                    .min_h(ladder.hit)
                    .child(label)
                    .child(design::fold_mark(is_whole, ladder.icon_row));
                design::pressed(fold, ladder)
                    .role(Role::Button)
                    .aria_label(say!(whole_error_called, called))
                    .aria_expanded(is_whole)
                    .focusable()
                    .on_click(press)
            });
            let whole = whole.clone().filter(|_| is_whole).map(|whole| {
                let what = say!(whole_error_called_in_text, called);
                let whole = design::value_to_copy(copy.clone(), what, whole, ladder, theme);
                let whole = whole.copies(&front.answers, |front| &mut front.answers, cx);
                div()
                    .text_type(sizes.small)
                    .text_color(theme.muted)
                    .p(rem(12.))
                    .bg(theme.surface_raised)
                    .child(whole)
            });
            let presses = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(rem(16.))
                .pt(space::XS)
                .children(on)
                .children(error);
            let row = div()
                .id(OPENS)
                .aria_label(say!(called_stopped, called))
                .aria_description(line.heard(cx))
                .when_some(line.link.clone(), |row, link| row.resource(link))
                .on_click(leaves(stop.way(), Wants::Open(line.key.clone()), cx));
            let under_the_words = match sizes.narrow {
                true => rem(sizes.side),
                false => rem(sizes.side + 12.) + sizes.face,
            };
            let said = words().child(titled(line, 3, &look)).child(worded(
                sizes.now,
                theme.danger,
                why.clone(),
            ));
            div()
                .id(id.clone())
                .motion(design::slides())
                .flex()
                .flex_col()
                .child(pressable(row, &look).child(face).child(said))
                .child(
                    div()
                        .pl(under_the_words)
                        .pr(rem(sizes.side))
                        .pb(sizes.above)
                        .child(presses)
                        .children(whole),
                )
        })
    }

    fn stopped(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let stopped = &self.read.stopped;
        if stopped.is_empty() {
            return None;
        }
        let said = say!(stopped_stopped, stopped = stopped.len());
        let head = section_head("stopped", said, None, look).text_color(look.theme.danger);
        let rows: Vec<Memo> = stopped
            .iter()
            .map(|stop| self.stop(stop, look, cx))
            .collect();
        Some(section().child(head).children(rows))
    }

    fn asked(&self, across: Rems, look: &Look, cx: &mut Context<Front>) -> Option<Stateful<Div>> {
        let ages = self.read.asked_since.iter().map(|since| {
            let ago = since.map(|since| design::aged("ago", since, age));
            div().children(ago).into_any_element()
        });
        let shown = Asks {
            asks: &self.read.asks,
            ages: ages.collect(),
            hand: &self.hand,
            laid: self.laid,
            room: look.sizes.cards_room(across, self.read.asks.len()),
            under: Under::default(),
        };
        asks(shown, ASKED, look, cx)
    }

    fn piece(&self, piece: &Piece, look: &Look, cx: &Context<Front>) -> Memo {
        let id = piece.id();
        let (piece, look) = (piece.clone(), *look);
        let deps = (piece.clone(), look.sizes);
        cx.memo(id.clone(), deps, move |front, _, cx| {
            let Look { sizes, theme, .. } = &look;
            let doing = front.does(&piece);
            let before = (front.said).row(piece.conversation, doing.words.clone(), cx);
            let before = before.map(|moved| (SharedString::from(moved.from), moved.times));
            let card = tool_card(&doing.icon, sizes.tool, rem(14.), false, theme);
            let does = worded(sizes.now, theme.highlight, doing.words.clone());
            let does = match sizes.narrow {
                true => div().child(does),
                false => design::rolled_line(does.truncate(), before.clone(), 0),
            };
            let way = vec![id.clone()];
            let row = div()
                .id(id.clone())
                .motion(design::slides())
                .aria_label(aloud(&piece.title))
                .aria_description(doing.words)
                .when_some(piece.link.clone(), |row, link| row.resource(link))
                .on_click(leaves(way, Wants::At(piece.conversation), cx));
            let row = pressable(row, &look).child(card);
            match sizes.wide {
                true => row
                    .items_center()
                    .py(sizes.above_one)
                    .child(design::beside(title(&piece.title, 1, &look)))
                    .child(does.w(DOES_ACROSS).flex_none()),
                false => row.child(words().child(title(&piece.title, 2, &look)).child(does)),
            }
        })
    }

    fn group(&self, group: &Group, look: &Look, cx: &Context<Front>) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let agent = group.agent;
        let known = self.read.agents.get(&agent);
        let called = known.map_or_else(|| say!(agent_agent, agent), |(name, _)| name.clone());
        let face = known.map(|(_, wearer)| design::face(wearer.clone(), sizes.face, theme));
        let many = (group.count > 1).then(|| say!(count_things_at_once, count = group.count));
        let name = worded(sizes.title, theme.foreground, called.clone())
            .min_w_0()
            .font_weight(FontWeight::SEMIBOLD);
        let head = design::wraps(div(), ladder)
            .id(format!("work-of-{agent}"))
            .motion(design::slides())
            .flex()
            .flex_none()
            .items_center()
            .gap_x(rem(12.))
            .px(rem(sizes.side))
            .py(space::SM)
            .children(face)
            .child(design::one_line(name, ladder))
            .children(many.map(|many| worded(sizes.small, theme.muted, many).flex_none()));
        let first = self.first(group);
        let rows = group.pieces[..first].iter();
        let rows: Vec<Memo> = rows.map(|piece| self.piece(piece, look, cx)).collect();
        let left = self.left(group);
        let rest = left.map(|left| {
            let is_open = first == group.pieces.len();
            let said = match is_open {
                true => say!(fewer).to_owned(),
                false => say!(left_more, left),
            };
            let press = cx.listener(move |front: &mut Front, _: &ClickEvent, _, cx| {
                front.shows_every(agent, cx);
            });
            let heard = format!("{said}: {called}");
            let said = worded(sizes.now, theme.muted, said);
            folded(format!("work-now-of-{agent}"), said, is_open, press, look).aria_label(heard)
        });
        section().child(head).children(rows).children(rest)
    }

    fn working(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let groups = self.groups(&self.busy());
        let count: usize = groups.iter().map(|group| group.count).sum();
        if count == 0 {
            return None;
        }
        let said = say!(count_being_worked_on_now, count);
        let groups = groups.iter().map(|group| self.group(group, look, cx));
        let head = section_head("working", said, None, look);
        Some(section().child(head).children(groups))
    }

    fn person(&self, person: &Person, look: &Look, cx: &Context<Front>) -> Div {
        let shown = person.lines.as_deref().unwrap_or_default();
        let lines = lines(shown, &person.id(), look, cx);
        section()
            .child(self.person_row(person, look, cx))
            .children(lines)
    }

    fn person_row(&self, person: &Person, look: &Look, cx: &Context<Front>) -> Memo {
        let (person, look) = (person.clone(), *look);
        cx.memo(
            person.id(),
            (person.clone(), look.sizes),
            move |_, _, cx| {
                let Look { sizes, theme, .. } = &look;
                let waits = person.said(cx);
                let said = design::wraps(div(), &look.ladder)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_x(rem(12.))
                    .child(design::face(person.wearer.clone(), sizes.face, theme))
                    .child(words().child(title(&person.name, 1, &look)).child(worded(
                        sizes.now,
                        theme.muted,
                        waits.clone(),
                    )));
                let press = wants(Wants::Person(person.account), cx);
                folded(person.id(), said, person.lines.is_some(), press, &look)
                    .aria_label(format!("{}, {waits}", person.name))
            },
        )
    }

    fn others(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let others = &self.read.others;
        if others.is_empty() {
            return None;
        }
        let count = self.read.waits_on_others;
        let said = say!(count_waiting_on_others, count);
        let others = others.iter().map(|person| self.person(person, look, cx));
        let within = Some(say!(from_last_24_hours).to_owned());
        let head = section_head("others", said, within, look);
        Some(section().child(head).children(others))
    }

    fn finished(&self, look: &Look, cx: &mut Context<Front>) -> Option<Div> {
        let finished = &self.read.finished;
        if finished.count == 0 {
            return None;
        }
        let hours = self.read.hours.iter();
        let hours = hours.map(|(began, count)| Column::counted(*count, clock_of(*began)));
        let hours: Vec<Column> = hours.collect();
        let shown = Day {
            id: "work-hour",
            named: say!(what_finished_in_last_24),
            columns: &hours,
            told: self.hour(),
            hand: &self.hours,
            ink: (look.theme.success, look.theme.success_soft),
            tall: 72.,
            apart: match look.sizes.narrow {
                true => 1.,
                false => 3.,
            },
        };
        let columns = day(&shown, Front::hand_on_the_day, look, cx);
        let columns = div()
            .id("work-day")
            .motion(design::slides())
            .flex_none()
            .child(columns);
        let refused = self.read.refused.clone().map(|refused| {
            let again = wants(Wants::Answers, cx);
            design::refused("work-answers", refused, &look.ladder, &look.theme, again)
                .motion(design::slides())
        });
        let tall = match look.sizes.touch {
            true => rem(380.),
            false => rem(300.),
        };
        let rows = section()
            .when(self.read.hour.is_some(), |rows| rows.min_h(tall))
            .children(refused)
            .children(lines(&finished.lines, LISTED, look, cx))
            .children(more(
                ("finished", say!(show_more_finished)),
                Shelf::Finished,
                finished,
                look,
                cx,
            ));
        let said = say!(count_finished, count = finished.count);
        let within = Some(say!(in_last_24_hours).to_owned());
        let head = section_head("finished", said, within, look);
        Some(section().child(head).child(columns).child(rows))
    }

    fn waiting(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let waiting = &self.read.waiting;
        if waiting.count == 0 {
            return None;
        }
        let said = say!(count_waiting_on_something_else, count = waiting.count);
        let said = div()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x(space::SM)
            .child(div().text_type(look.sizes.now).child(said))
            .child(worded(
                look.sizes.small,
                look.theme.muted,
                say!(from_last_24_hours),
            ));
        let is_open = !waiting.lines.is_empty();
        let press = wants(Wants::Unfold(Shelf::Waiting), cx);
        let head = folded(WAITING.to_owned(), said, is_open, press, look)
            .mt(space::SM)
            .border_t_1()
            .border_color(look.theme.border);
        Some(
            section()
                .child(head)
                .children(lines(&waiting.lines, LISTED, look, cx))
                .children(more(
                    ("waiting", say!(show_more_waiting)),
                    Shelf::Waiting,
                    waiting,
                    look,
                    cx,
                )),
        )
    }
}

pub(super) fn look(wide: bool, ladder: Ladder, theme: Theme) -> Look {
    let mut sizes = Sizes::of(&ladder, wide);
    if !ladder.touch {
        sizes.side = BESIDE_THE_WORDS;
    }
    Look {
        sizes,
        ladder,
        theme,
    }
}

impl Render for Front {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        let across = super::front_across(ladder.touch, cx, |across| across);
        let look = look(is_wide(across), ladder, *cx.global::<Theme>());
        let rems = Rems(across / f32::from(window.rem_size()));
        let stopped = self.stopped(&look, cx);
        let asked = self.asked(rems, &look, cx);
        let working = self.working(&look, cx);
        let others = self.others(&look, cx);
        let finished = self.finished(&look, cx);
        let waiting = self.waiting(&look, cx);
        let beside = match ladder.touch {
            true => rem(0.),
            false => rem(-BESIDE_THE_WORDS),
        };
        div()
            .id("front")
            .flex()
            .flex_col()
            .mx(beside)
            .pb(space::LG)
            .children(stopped)
            .children(asked)
            .children(working)
            .children(others)
            .children(finished)
            .children(waiting)
    }
}

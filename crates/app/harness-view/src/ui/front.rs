//! Everyone's work as it is drawn (`front`): what stopped in red over what waits on the reader, who is
//! at what, what waits on others and what finished, with a rule between sections alone. Each line is
//! drawn again only as its words move.
use view::design::{Ladder, Rim, Type, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};
use working_view::asks::{Asks, asks};
use working_view::day::{Column, Day, day};
use working_view::lists::{Look, Sizes, is_wide, section_head, tool_card};

use crate::front::{ASKED, Front, Group, Line, Listed, Person, Piece, Stop, Wants};
use crate::ui::tokens::clock_of;
use crate::work::Shelf;

const CARD: (f64, f64) = (28., 32.);
const DOES_ACROSS: Rems = rem(240.);
pub(super) const BESIDE_THE_WORDS: f64 = 12.;

fn wants(
    wants: Wants,
    cx: &Context<Front>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |_: &mut Front, _: &ClickEvent, _, cx| cx.emit(wants.clone()))
}

fn section() -> Div {
    div().flex().flex_col().flex_none()
}

fn pressable(row: Stateful<Div>, look: &Look) -> Stateful<Div> {
    let raised = look.theme.surface;
    let row = row
        .flex()
        .flex_none()
        .items_start()
        .gap(rem(12.))
        .px(rem(look.sizes.side))
        .py(look.sizes.above)
        .cursor_pointer()
        .hover(move |style| style.bg(raised));
    design::pressed_row(row, &look.ladder)
        .role(Role::Button)
        .focusable()
}

fn worded(size: Type, ink: Hsla, words: impl Into<SharedString>) -> Div {
    div().text_type(size).text_color(ink).child(words.into())
}

fn words() -> Div {
    div().flex_1().min_w_0().flex().flex_col().gap(space::XXS)
}

fn title(said: &str, lines: usize, look: &Look) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_type(look.sizes.title)
        .font_weight(FontWeight::MEDIUM)
        .line_clamp(lines)
        .child(said.to_owned())
}

fn drawn(line: &Line, each: &str, look: &Look, cx: &Context<Front>) -> Memo {
    let id = format!("{each}-{}", line.key);
    let (line, look) = (line.clone(), *look);
    let deps = (line.clone(), look.sizes);
    cx.memo(id.clone(), deps, move |_, _, cx| {
        let Look { sizes, theme, .. } = &look;
        let titled = div()
            .flex()
            .items_start()
            .gap(rem(12.))
            .child(title(&line.title, sizes.title_lines.min(2), &look))
            .child(
                worded(sizes.small, theme.faint, line.aside.clone())
                    .flex_none()
                    .pt(rem(2.)),
            );
        let said = worded(sizes.now, theme.muted, line.words.clone()).line_clamp(2);
        let row = div()
            .id(id)
            .aria_label(line.title.clone())
            .aria_description(line.words.clone())
            .on_click(wants(Wants::Open(line.key.clone()), cx));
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

fn more(id: &str, shelf: Shelf, listed: &Listed, look: &Look, cx: &Context<Front>) -> Option<Div> {
    listed.more.then(|| {
        let press = wants(Wants::More(shelf), cx);
        let id = SharedString::from(format!("{id}-more"));
        let button = design::button(id, "Show more", &look.ladder, &look.theme, press).small();
        div()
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
        .flex()
        .flex_none()
        .items_center()
        .gap(rem(12.))
        .px(rem(look.sizes.side))
        .py(space::SM)
        .min_h(look.ladder.hit)
        .cursor_pointer()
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
        let sending = self.read.sending;
        let id = format!("work-{}", stop.line.key);
        let (stop, look) = (stop.clone(), *look);
        let deps = (stop.clone(), is_whole, sending, look.sizes);
        cx.memo(id.clone(), deps, move |_, _, cx| {
            let Look {
                sizes,
                ladder,
                theme,
            } = &look;
            let Stop { line, why, whole } = &stop;
            let face = design::face(line.wearer.clone(), sizes.face, theme);
            let face = design::rimmed("face", face, sizes.face, Some(Rim::Stopped), theme);
            let again = wants(Wants::Retry(conversation), cx);
            let again = design::button("again", "Try again", ladder, theme, again)
                .enabled(!sending)
                .small();
            let error = whole.is_some().then(|| {
                let press = cx.listener(move |front: &mut Front, _: &ClickEvent, _, cx| {
                    front.shows_whole(conversation, cx);
                });
                let label = worded(sizes.now, theme.muted, "The whole error");
                let line = div()
                    .id("whole")
                    .flex()
                    .items_center()
                    .gap(space::XS)
                    .min_h(ladder.hit)
                    .cursor_pointer()
                    .child(label)
                    .child(design::fold_mark(is_whole, ladder.icon_row));
                design::pressed(line, ladder)
                    .role(Role::Button)
                    .aria_label("The whole error")
                    .aria_expanded(is_whole)
                    .focusable()
                    .on_click(press)
            });
            let whole = whole.clone().filter(|_| is_whole).map(|whole| {
                worded(sizes.small, theme.muted, whole)
                    .p(rem(12.))
                    .bg(theme.surface_raised)
            });
            let presses = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(rem(16.))
                .pt(space::XS)
                .child(again)
                .children(error);
            let row = div()
                .id("opens")
                .aria_label(format!("{} stopped", line.title))
                .aria_description(line.words.clone())
                .on_click(wants(Wants::Open(line.key.clone()), cx));
            let said = div()
                .flex()
                .items_start()
                .gap(rem(12.))
                .child(title(&line.title, 3, &look))
                .child(
                    worded(sizes.small, theme.faint, line.aside.clone())
                        .flex_none()
                        .pt(rem(2.)),
                );
            let said = words()
                .child(said)
                .child(worded(sizes.now, theme.danger, why.clone()));
            div()
                .id(id)
                .flex()
                .flex_col()
                .child(pressable(row, &look).child(face).child(said))
                .child(
                    div()
                        .pl(rem(sizes.side + 12.) + sizes.face)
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
        let said = format!("{} stopped", stopped.len());
        let head = section_head("stopped", said, None, look).text_color(look.theme.danger);
        let rows: Vec<Memo> = stopped
            .iter()
            .map(|stop| self.stop(stop, look, cx))
            .collect();
        Some(section().child(head).children(rows))
    }

    fn asked(&self, across: Rems, look: &Look, cx: &mut Context<Front>) -> Option<Stateful<Div>> {
        let ages = self.read.asked_ago.iter();
        let ages = ages.map(|ago| div().child(ago.clone()).into_any_element());
        let shown = Asks {
            asks: &self.read.asks,
            ages: ages.collect(),
            hand: &self.hand,
            laid: self.laid,
            room: look.sizes.cards_room(across, self.read.asks.len()),
        };
        asks(shown, ASKED, look, cx)
    }

    fn piece(&self, piece: &Piece, look: &Look, cx: &Context<Front>) -> Memo {
        let before = self.said.row(piece.conversation, piece.does.clone(), cx);
        let before = before.map(|moved| (SharedString::from(moved.from), moved.times));
        let id = format!("work-now-{}", piece.conversation);
        let (piece, look) = (piece.clone(), *look);
        let deps = (piece.clone(), before.clone(), look.sizes);
        cx.memo(id.clone(), deps, move |_, _, cx| {
            let Look { sizes, theme, .. } = &look;
            let card = tool_card(&piece.icon, CARD, rem(14.), false, theme);
            let does = worded(sizes.now, theme.agent, piece.does.clone());
            let does = design::rolled_line(does.truncate(), before, 0);
            let row = div()
                .id(id)
                .aria_label(piece.title.clone())
                .aria_description(piece.does.clone())
                .on_click(wants(Wants::At(piece.conversation), cx));
            let row = pressable(row, &look).child(card);
            match sizes.wide {
                true => row
                    .items_center()
                    .child(title(&piece.title, 1, &look))
                    .child(does.w(DOES_ACROSS).flex_none()),
                false => row.child(words().child(title(&piece.title, 2, &look)).child(does)),
            }
        })
    }

    fn group(&self, group: &Group, look: &Look, cx: &Context<Front>) -> Div {
        let Look { sizes, theme, .. } = look;
        let agent = group.agent;
        let known = self.read.agents.get(&agent);
        let name = known.map_or_else(|| format!("Agent {agent}"), |(name, _)| name.clone());
        let face = known.map(|(_, wearer)| design::face(wearer.clone(), sizes.face, theme));
        let many = (group.count > 1).then(|| format!("{} things at once", group.count));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(rem(12.))
            .px(rem(sizes.side))
            .py(space::SM)
            .children(face)
            .child(
                worded(sizes.title, theme.foreground, name)
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .children(many.map(|many| worded(sizes.small, theme.muted, many).flex_none()));
        let first = self.first(group);
        let rows = group.pieces[..first].iter();
        let rows: Vec<Memo> = rows.map(|piece| self.piece(piece, look, cx)).collect();
        let left = self.left(group);
        let rest = left.map(|left| {
            let is_open = first == group.pieces.len();
            let said = match is_open {
                true => "Fewer".to_owned(),
                false => format!("{left} more"),
            };
            let press = cx.listener(move |front: &mut Front, _: &ClickEvent, _, cx| {
                front.shows_every(agent, cx);
            });
            let said = worded(sizes.now, theme.muted, said);
            folded(format!("work-now-of-{agent}"), said, is_open, press, look)
        });
        section().child(head).children(rows).children(rest)
    }

    fn working(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let groups = self.groups();
        let count: usize = groups.iter().map(|group| group.count).sum();
        if count == 0 {
            return None;
        }
        let said = format!("{count} being worked on now");
        let groups = groups.iter().map(|group| self.group(group, look, cx));
        let head = section_head("working", said, None, look);
        Some(section().child(head).children(groups))
    }

    fn person(&self, person: &Person, look: &Look, cx: &Context<Front>) -> Div {
        let Look { sizes, theme, .. } = look;
        let account = person.account;
        let said = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(rem(12.))
            .child(design::face(person.wearer.clone(), sizes.face, theme))
            .child(words().child(title(&person.name, 1, look)).child(worded(
                sizes.now,
                theme.muted,
                person.said.clone(),
            )));
        let press = wants(Wants::Person(account), cx);
        let id = format!("work-on-{account}");
        let row = folded(id.clone(), said, person.lines.is_some(), press, look)
            .aria_label(format!("{}, {}", person.name, person.said));
        let shown = person.lines.as_deref().unwrap_or_default();
        section().child(row).children(lines(shown, &id, look, cx))
    }

    fn others(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let others = &self.read.others;
        if others.is_empty() {
            return None;
        }
        let count = self.read.waits_on_others;
        let said = format!("{count} waiting on others");
        let others = others.iter().map(|person| self.person(person, look, cx));
        let within = Some("from the last 24 hours".to_owned());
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
            named: "What finished in the last 24 hours",
            columns: &hours,
            told: self.hour(),
            hand: &self.hours,
            ink: (look.theme.success, look.theme.success_soft),
            tall: 72.,
            apart: 3.,
        };
        let columns = day(&shown, Front::hand_on_the_day, look, cx);
        let refused = self.read.refused.clone().map(|refused| {
            let again = wants(Wants::Answers, cx);
            design::refused("work-answers", refused, &look.ladder, &look.theme, again)
        });
        let tall = match look.sizes.touch {
            true => rem(380.),
            false => rem(300.),
        };
        let rows = section()
            .when(self.read.hour.is_some(), |rows| rows.min_h(tall))
            .children(refused)
            .children(lines(&finished.lines, "work", look, cx))
            .children(more("work-finished", Shelf::Finished, finished, look, cx));
        let said = format!("{} finished", design::grouped(finished.count as u64));
        let within = Some("in the last 24 hours".to_owned());
        let head = section_head("finished", said, within, look);
        Some(section().child(head).child(columns).child(rows))
    }

    fn waiting(&self, look: &Look, cx: &Context<Front>) -> Option<Div> {
        let waiting = &self.read.waiting;
        if waiting.count == 0 {
            return None;
        }
        let said = format!("{} waiting on something else", waiting.count);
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
                "from the last 24 hours",
            ));
        let is_open = !waiting.lines.is_empty();
        let press = wants(Wants::Unfold(Shelf::Waiting), cx);
        let head = folded("work-waiting".to_owned(), said, is_open, press, look);
        let rule = section()
            .mt(space::SM)
            .border_t_1()
            .border_color(look.theme.border);
        Some(
            rule.child(head)
                .children(lines(&waiting.lines, "work", look, cx))
                .children(more("work-waiting", Shelf::Waiting, waiting, look, cx)),
        )
    }
}

pub(super) fn look(across: f32, ladder: Ladder, theme: Theme) -> Look {
    let mut sizes = Sizes::of(&ladder, is_wide(across));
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
        let ladder = design::ladder(window.touch());
        let across = super::front_across(ladder.touch, cx);
        let look = look(across, ladder, *cx.global::<Theme>());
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

//! The Stats page as it is drawn (`stats`): how much was used beside what is usual, an hour or a day a
//! column and a week's hours as a map, whose and which model's it was, and whether anything stopped.
//! In a wide pane the bars stand beside the map and the agents beside the rest.
use view::design::{Hand, Ladder, Presses, Type, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful, relative};
use working_view::day::{Column, Day, day};
use working_view::lists::{Look, is_wide};

use super::front::{BESIDE_THE_WORDS, look};
use super::tokens::{
    against, against_the_days_before, against_the_usual, amount, clock_of, day_name, dollars,
    short, when, worded,
};
use crate::Agents;
use crate::stats::{State, Stopped, Wants};
use crate::tokens::{HOUR, Range, Span, Unit, Used, Usual, days, of_day, sums, whole};
use crate::walked::List;

const APART_FROM: f32 = 780.;
const LEFT_OF_IT: f32 = 0.58;
const HOURS_A_DAY: usize = 24;
const DAYS_ACROSS: f64 = 44.;
const CLOCKS: [usize; 4] = [0, 6, 12, 18];
const DIMMED: f32 = 0.35;
const TOTAL: (Type, Type) = (Type::lined(40., 46.), Type::lined(36., 42.));
const BESIDE_THE_TOTAL: Type = Type::lined(17., 24.);

pub(crate) fn page(view: &Agents) -> AnyElement {
    let page = view.stats_page().map(IntoElement::into_any_element);
    page.unwrap_or_else(|| div().into_any_element())
}

fn tall_with_nothing_beside(look: &Look) -> f64 {
    match look.sizes.touch {
        true => 96.,
        false => 104.,
    }
}

fn apart_where_thirty_fill_a_row(look: &Look) -> f64 {
    match look.sizes.touch {
        true => 3.,
        false => 5.,
    }
}

/// One hour of the map: how deep it is drawn, and what is told of it.
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    deep: u8,
    said: String,
    is_lit: bool,
}

impl State {
    fn controls(&self, look: &Look, cx: &mut Context<State>) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let choices = Range::ALL.map(|range| {
            let id = SharedString::from(format!("stats-range-{}", range.key()));
            let label = match ladder.touch {
                true => range.label_on_a_phone(),
                false => range.label(),
            };
            (ElementId::from(id), SharedString::from(label))
        });
        let picked = Range::ALL.iter().position(|each| *each == self.range);
        let entity = cx.entity().downgrade();
        let ranges = design::segmented(
            "stats-range",
            say!(how_far_back),
            ladder,
            theme,
            picked,
            choices,
            move |index, _, cx| {
                let range = Range::ALL[index.min(Range::ALL.len() - 1)];
                let _ = entity.update(cx, |stats, cx| stats.ranges(range, cx));
            },
        );
        let priced = match self.has_a_price() {
            Some(true) => self.price_switch(look, cx),
            Some(false) => worded(sizes.now, theme.muted, say!(no_price_set))
                .id("stats-no-price")
                .flex()
                .items_center()
                .min_h(ladder.hit),
            None => div().id("stats-price-to-come").min_h(ladder.hit),
        };
        let across = match ladder.touch {
            true => 176.,
            false => 264.,
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(space::SM)
            .px(rem(sizes.side))
            .child(ranges.flex_none().w(rem(across)).max_w_full())
            .child(priced.flex_initial().max_w_full())
    }

    fn price_switch(&self, look: &Look, cx: &mut Context<State>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let is_on = self.unit() == Unit::Dollars;
        let ink = match is_on {
            true => theme.foreground,
            false => theme.muted,
        };
        let said = say!(estimated_price);
        let turns =
            cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.turns_the_price(cx));
        design::switch("stats-priced", said, is_on, true, ladder, theme, turns)
            .flex_row_reverse()
            .gap(space::SM)
            .child(worded(sizes.now, ink, said).min_w_0())
    }

    fn total(&self, used: &Used, look: &Look) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let unit = self.unit();
        let sum = whole(&used.rows, used.span, self.prices());
        let (big, beside) = match unit {
            Unit::Tokens => (short(sum.tokens()), say!(tokens_in_text).to_owned()),
            Unit::Dollars => {
                let counted = short(sum.tokens() - sum.unpriced);
                (dollars(sum.cost.all()), say!(for_counted_tokens, counted))
            }
        };
        let size = match sizes.touch {
            true => TOTAL.0,
            false => TOTAL.1,
        };
        let total = design::wraps(div().flex(), ladder)
            .items_center()
            .gap_x(space::SM)
            .child(worded(size, theme.foreground, big).font_weight(FontWeight::SEMIBOLD))
            .child(design::on_baseline(
                worded(BESIDE_THE_TOTAL, theme.muted, beside),
                BESIDE_THE_TOTAL.size,
                size.size,
            ));
        let days = used.range.label();
        let usual = self.usual().map(|usual| match usual {
            Usual::FirstUsed(hour) => {
                let began = design::day(hour);
                say!(days_before_cant_be_compared, days, began)
            }
            Usual::Was(usual, by) => {
                let was = match by == unit {
                    true => amount(usual, by),
                    false => say!(usual_tokens, usual = short(usual)),
                };
                let against = against(sum.much(by), usual);
                match used.range {
                    Range::Day => against_the_usual(against, &was),
                    Range::Week | Range::Month => against_the_days_before(against, days, &was),
                }
            }
        });
        let is_to_come = self.waits_for_the_usual();
        let usual = (usual.is_some() || is_to_come).then(|| {
            worded(sizes.now, theme.muted, usual.unwrap_or_default())
                .id("stats-usual")
                .min_h(sizes.now.line_h())
        });
        let falls_short = (!used.complete).then(|| {
            let said = say!(oldest_hours_are_still_being);
            worded(sizes.now, theme.muted, said)
        });
        div()
            .flex()
            .flex_col()
            .px(rem(sizes.side))
            .child(total)
            .children(usual)
            .children(falls_short)
    }

    fn day(&self, used: &Used, look: &Look, cx: &mut Context<State>) -> Div {
        let (theme, unit) = (&look.theme, self.unit());
        let each = sums(&used.rows, used.span, self.prices(), |row| row.hour);
        let columns = used.span.hours().map(|hour| {
            let much = each.get(&hour).map_or(0, |sum| sum.much(unit));
            let clock = clock_of(hour);
            Column {
                much,
                said: say!(unit_at_clock, unit = amount(much, unit), clock),
                name: clock,
                amount: None,
            }
        });
        let columns: Vec<Column> = columns.collect();
        let picked = self.picked();
        let told = picked.and_then(|told| used.span.hours().position(|hour| told.holds(hour)));
        let shown = Day {
            id: "stats-hour",
            named: say!(what_was_used_in_last_24_hours),
            columns: &columns,
            told,
            hand: &self.columns,
            ink: (theme.highlight, theme.highlight_soft),
            tall: tall_with_nothing_beside(look),
            apart: apart_where_thirty_fill_a_row(look),
        };
        day(&shown, State::hand_on_the_columns, look, cx)
    }

    fn a_column_a_day(&self, used: &Used, tall: f64, look: &Look, cx: &mut Context<State>) -> Div {
        let (theme, unit, prices) = (&look.theme, self.unit(), self.prices());
        let days = days(used.span);
        let now = used.span.to - HOUR;
        let columns = days.iter().map(|day| {
            let much = whole(&used.rows, *day, prices).much(unit);
            Column {
                much,
                said: format!("{} {}", amount(much, unit), when(*day, used.range, now)),
                name: day_name(day.from, used.range, now),
                amount: (used.range == Range::Week).then(|| amount(much, unit)),
            }
        });
        let columns: Vec<Column> = columns.collect();
        let picked = self.picked();
        let told = picked.and_then(|told| days.iter().position(|day| day.holds(told.from)));
        let (named, apart) = match (used.range, look.sizes.touch) {
            (Range::Month, _) => (
                say!(what_was_used_in_last_30_days),
                apart_where_thirty_fill_a_row(look),
            ),
            (_, true) => (say!(what_was_used_in_last_7_days), 5.),
            (_, false) => (say!(what_was_used_in_last_7_days), 8.),
        };
        let shown = Day {
            id: "stats-day",
            named,
            columns: &columns,
            told,
            hand: &self.columns,
            ink: (theme.highlight, theme.highlight_soft),
            tall,
            apart,
        };
        day(&shown, State::hand_on_the_columns, look, cx)
    }

    fn map(&self, used: &Used, look: &Look, cx: &mut Context<State>) -> Div {
        let Look { sizes, theme, .. } = look;
        let unit = self.unit();
        let each = sums(&used.rows, used.span, self.prices(), |row| row.hour);
        let most = each.values().map(|sum| sum.much(unit)).max();
        let most = most.unwrap_or_default().max(1);
        let (now, picked) = (used.span.to - HOUR, self.picked());
        let rows = days(used.span).into_iter().enumerate().map(|(at, day)| {
            let mut cells: Vec<Option<Cell>> = vec![None; HOURS_A_DAY];
            for hour in day.hours() {
                let much = each.get(&hour).map_or(0, |sum| sum.much(unit));
                let told = when(Span::hour(hour), used.range, now);
                cells[of_day(hour)] = Some(Cell {
                    deep: (much as f64 * 100. / most as f64).ceil() as u8,
                    said: format!("{} {told}", amount(much, unit)),
                    is_lit: picked.is_none_or(|picked| picked.holds(hour)),
                });
            }
            let told = picked.filter(|picked| picked.is_an_hour() && day.holds(picked.from));
            let told = told.map(|told| of_day(told.from));
            let is_told = picked.is_some_and(|picked| day.holds(picked.from));
            self.day_of_the_map(
                at,
                day_name(day.from, used.range, now),
                cells,
                (told, is_told),
                look,
                cx,
            )
        });
        let rows: Vec<Memo> = rows.collect();
        let is_narrow = look.ladder.narrow;
        let hour = picked.filter(|picked| picked.is_an_hour());
        let under = match hour {
            Some(hour) => {
                let much = each.get(&hour.from).map_or(0, |sum| sum.much(unit));
                let said = format!("{} {}", amount(much, unit), when(hour, used.range, now));
                let said = worded(sizes.small, theme.highlight, said);
                div().child(said.font_weight(FontWeight::MEDIUM))
            }
            None => {
                let clocks = [say!(n12_am), say!(n6_am), say!(n12_pm), say!(n6_pm)]
                    .into_iter()
                    .zip(CLOCKS);
                let clocks = clocks.step_by(if is_narrow { 2 } else { 1 });
                div().relative().children(clocks.map(|(clock, at)| {
                    worded(sizes.small, theme.muted, clock)
                        .absolute()
                        .top_0()
                        .left(relative(at as f32 / HOURS_A_DAY as f32))
                }))
            }
        };
        let beside_the_days = match is_narrow {
            true => 0.,
            false => DAYS_ACROSS,
        };
        let under = under.ml(rem(beside_the_days)).pt(space::XS).min_h(rem(24.));
        div()
            .flex()
            .flex_col()
            .gap(rem(2.))
            .px(rem(sizes.side))
            .children(rows)
            .child(under)
    }

    fn day_of_the_map(
        &self,
        at: usize,
        name: String,
        cells: Vec<Option<Cell>>,
        told: (Option<usize>, bool),
        look: &Look,
        cx: &Context<State>,
    ) -> Memo {
        let (hand, look) = (self.map[at].clone(), *look);
        let deps = (
            name.clone(),
            cells.clone(),
            told,
            look.sizes,
            look.ladder.narrow,
        );
        let row = format!("stats-map-{at}-row");
        cx.memo(row.clone(), deps, move |_, _, cx| {
            let Look {
                sizes,
                ladder,
                theme,
            } = &look;
            let heard = cx.listener(move |stats: &mut State, hand: &Hand, _, cx| {
                stats.hand_on_the_map(at, *hand, cx);
            });
            let id = format!("stats-map-{at}");
            let named = say!(hours_of_name, name);
            let (told, is_told) = told;
            let tall = match sizes.touch {
                true => rem(22.),
                false => rem(24.),
            };
            let mut strip = design::under_hand(id.clone(), named, &hand, ladder, theme, heard)
                .gap(rem(if ladder.narrow { 0. } else { 2. }))
                .at(told);
            for (hour, cell) in cells.iter().enumerate() {
                let stands = div().h(tall);
                let (said, stands) = match cell {
                    None => (say!(not_yet).to_owned(), stands),
                    Some(cell) => {
                        let deep = f32::from(cell.deep) / 100.;
                        let ink = theme.surface_raised.blend(theme.highlight.opacity(deep));
                        let lit = match cell.is_lit {
                            true => 1.,
                            false => DIMMED,
                        };
                        (cell.said.clone(), stands.bg(ink).opacity(lit))
                    }
                };
                strip = strip.place(format!("{id}-{hour}"), said, stands);
            }
            let weight = match is_told {
                true => FontWeight::MEDIUM,
                false => FontWeight::NORMAL,
            };
            let name = worded(sizes.small, theme.muted, name.clone()).font_weight(weight);
            design::wraps(div().id(row.clone()).flex(), ladder)
                .items_center()
                .child(name.flex_none().w(rem(DAYS_ACROSS)))
                .child(design::beside(div()).child(strip))
        })
    }

    fn over_time(&self, used: &Used, apart: bool, look: &Look, cx: &mut Context<State>) -> Div {
        let shown = div().flex();
        match (used.range, apart) {
            (Range::Day, _) => shown.flex_col().child(self.day(used, look, cx)),
            (Range::Month, _) => {
                let days = self.a_column_a_day(used, tall_with_nothing_beside(look), look, cx);
                shown.flex_col().child(days)
            }
            (Range::Week, true) => {
                let days = div().w(relative(LEFT_OF_IT)).flex_none();
                let hours = div().flex_1().min_w_0().pt(space::SM);
                shown
                    .child(days.child(self.a_column_a_day(used, 154., look, cx)))
                    .child(hours.child(self.map(used, look, cx)))
            }
            (Range::Week, false) => {
                let tall = match look.sizes.touch {
                    true => 84.,
                    false => 92.,
                };
                shown
                    .flex_col()
                    .gap(space::MD)
                    .child(self.a_column_a_day(used, tall, look, cx))
                    .child(self.map(used, look, cx))
            }
        }
    }

    fn stopped(&self, stopped: &[Stopped], look: &Look, cx: &mut Context<State>) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let raised = theme.surface;
        let row = |id: String| {
            let row = div()
                .id(id)
                .flex()
                .items_center()
                .gap(space::SM)
                .px(rem(sizes.side))
                .py(space::SM)
                .min_h(ladder.hit)
                .hover(move |style| style.bg(raised));
            design::pressed_row(design::wraps(row, ladder), ladder)
        };
        let wants =
            |wants: Wants| cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| cx.emit(wants));
        let count = say!(stopped_stopped, stopped = stopped.len());
        let count = worded(sizes.title, theme.danger, count).font_weight(FontWeight::SEMIBOLD);
        let opens = || design::chevron(ladder, theme).flex_none();
        if self.read.beside_work {
            let why = design::beside(worded(sizes.now, theme.muted, say!(work_says_why)));
            let line = row("stats-stopped".to_owned())
                .role(Role::Button)
                .focusable()
                .on_click(wants(Wants::Work));
            return div().child(line.child(count).child(why).child(opens()));
        }
        let row_id = |stopped: &Stopped| format!("stats-failing-{}", stopped.conversation);
        let presses = stopped.iter().map(|stopped| {
            let opens = wants(Wants::Conversation(stopped.conversation));
            Presses::of(row_id(stopped)).press(opens)
        });
        let presses = presses.collect();
        let (list, made) = self.walks(List::Failing, say!(stopped), presses, cx);
        let rows = stopped.iter().enumerate().map(|(at, stopped)| {
            let title = worded(sizes.now, theme.foreground, stopped.title.clone());
            let why = worded(sizes.small, theme.muted, stopped.why.clone());
            let said = design::beside(div())
                .flex()
                .flex_col()
                .child(design::one_line(title, ladder).font_weight(FontWeight::MEDIUM))
                .child(design::caption_lines(why, ladder));
            let row = row(row_id(stopped))
                .when(made.is_lit(at), |row| row.bg(raised))
                .child(said)
                .child(opens());
            made.option(at, row, false)
                .aria_label(design::heard([stopped.title.clone()]))
                .aria_description(stopped.why.clone())
        });
        let rows: Vec<Stateful<Div>> = rows.collect();
        let count = count
            .id("stats-stopped-head")
            .role(Role::Heading)
            .aria_level(2)
            .px(rem(sizes.side))
            .pb(space::XS);
        let list = list.flex().flex_col().children(rows);
        div().flex().flex_col().child(count).child(list)
    }

    fn health(&self, used: &Used, look: &Look, cx: &mut Context<State>) -> Option<Stateful<Div>> {
        let Look { sizes, theme, .. } = look;
        let stopped = self.read.stopped.as_deref()?;
        let (made, failed) = used.asks.values().fold((0, 0), |(made, failed), asks| {
            (made + asks.made, failed + asks.failed)
        });
        let over = say!(in_last_range, range = used.range.label());
        let asked = match (made, failed) {
            (0, _) => say!(no_model_was_asked_anything, over),
            (1, 0) => say!(one_request_to_model_over, over),
            (_, 0) => say!(all_made_requests_to_model, made, over),
            _ => say!(failed_of_requests_to_model, failed, made, over),
        };
        let (mark, said) = match stopped.is_empty() {
            true => {
                let mark = design::icon("check", rem(18.)).text_color(theme.success);
                (
                    Some(div().flex_none().child(mark)),
                    say!(nothing_is_stopped_asked, asked),
                )
            }
            false => (None, asked),
        };
        let said = div()
            .flex()
            .items_start()
            .gap(rem(10.))
            .px(rem(sizes.side))
            .children(mark)
            .child(worded(sizes.now, theme.muted, said).flex_1().min_w_0());
        let stopped = (!stopped.is_empty()).then(|| self.stopped(stopped, look, cx));
        let health = div()
            .id("stats-health")
            .motion(design::slides())
            .flex()
            .flex_col()
            .gap(space::XS)
            .mt(space::SM)
            .py(rem(14.))
            .border_t_1()
            .border_color(theme.border)
            .children(stopped)
            .child(said);
        Some(health)
    }

    fn counted(&self, apart: bool, look: &Look, cx: &mut Context<State>) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let column = || div().flex().flex_col();
        let Some(used) = self.shown() else {
            if let Some(refusal) = self.used.failed() {
                let again = cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.read(cx));
                let said = design::sentence(refusal);
                let refused = design::refused("stats", said, ladder, theme, again);
                return column().px(rem(sizes.side)).child(refused);
            }
            let lines = super::placeholders::lines("stats-loading".to_owned(), theme, ladder);
            let side = match sizes.touch {
                true => 0.,
                false => sizes.side,
            };
            return column().px(rem(side)).child(lines);
        };
        let refused = self.prices.failed().filter(|_| self.priced).map(|refusal| {
            let again = cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.read(cx));
            let said = design::sentence(refusal);
            let refused = design::refused("stats-prices", said, ladder, theme, again);
            div().px(rem(sizes.side)).child(refused)
        });
        let shown = column()
            .gap(rem(14.))
            .child(self.total(used, look))
            .children(refused);
        if used.rows.is_empty() {
            return shown.children(self.health(used, look, cx));
        }
        let shown = shown.child(self.over_time(used, apart, look, cx));
        let agents = self.by_agent(look, cx);
        let paid_for = design::unfolded("stats-cost", self.paid_for(look));
        let models = self.by_model(look);
        let health = self.health(used, look, cx);
        let about = self.about_the_price(look, cx);
        let rest = column()
            .child(paid_for)
            .children(models)
            .children(health)
            .children(about);
        let whose = match apart {
            false => column().children(agents).child(rest),
            true => {
                let agents = column()
                    .flex_none()
                    .w(relative(LEFT_OF_IT))
                    .border_r_1()
                    .border_color(theme.border)
                    .children(agents);
                div().flex().child(agents).child(rest.flex_1().min_w_0())
            }
        };
        column().child(shown).child(whose)
    }
}

fn look_across(ladder: Ladder, theme: Theme, cx: &App) -> (Look, bool) {
    let (wide, apart) = super::front_across(ladder.touch, cx, move |across| {
        (is_wide(across), !ladder.touch && across >= APART_FROM)
    });
    (look(wide, ladder, theme), apart)
}

impl Render for State {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        let theme = *cx.global::<Theme>();
        let (look, _) = look_across(ladder, theme, cx);
        let is_headed = !ladder.touch && !self.read.beside_work;
        let heading = is_headed.then(|| {
            let heading = design::heading("stats-title", say!(stats), 1, &theme);
            div().px(rem(look.sizes.side)).child(heading)
        });
        let beside = match ladder.touch {
            true => rem(0.),
            false => rem(-BESIDE_THE_WORDS),
        };
        let controls = self.controls(&look, cx);
        let escape = cx.listener(|stats: &mut State, event: &KeyDownEvent, _, cx| {
            let pressed = &event.keystroke;
            let is_escape = pressed.key == "escape" && !pressed.modifiers.modified();
            if is_escape {
                stats.tells_the_whole_range(cx);
            }
        });
        let room = div().id("stats-counted");
        let (range, is_read) = (self.range.key(), self.is_counted());
        let counted = cx.until_read(room, range, is_read, move |stats, _, cx| {
            let (look, apart) = look_across(ladder, theme, cx);
            stats.counted(apart, &look, cx)
        });
        div()
            .id("stats")
            .role(Role::Group)
            .aria_label(say!(stats))
            .when(self.held().is_some(), |page| {
                page.on_key_down(escape).consumes_keys(["escape"])
            })
            .flex()
            .flex_col()
            .gap(space::MD)
            .mx(beside)
            .when(ladder.touch, |page| page.pt(rem(14.)))
            .pb(space::LG)
            .children(heading)
            .child(controls)
            .child(counted)
    }
}

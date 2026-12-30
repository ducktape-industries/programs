//! What an amount is called, and the rows of the Stats page that say whose it was: an agent's with
//! its own hours beside it, a model's, and the parts a price is made of. An agent's row is drawn again
//! only as its words move.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use harness_contract::ModelPrice;
use view::design::{Presses, Rows, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful, relative};
use working_view::lists::{Look, section_head};

use crate::pieces::{Piece, Pieces};
use crate::stats::{State, Wants};
use crate::tokens::{DAY, HOUR, Range, Span, Sum, Unit, day_of, priced_by, sums, whole};
use crate::walked::List;

const DOLLAR: u64 = 1_000_000;
const DAY_NAMES: [Words; 7] = [
    crate::sentences::thu,
    crate::sentences::fri,
    crate::sentences::sat,
    crate::sentences::sun,
    crate::sentences::mon,
    crate::sentences::tue,
    crate::sentences::wed,
];
const COLUMN: (f64, f64) = (3., 18.);
const FACE_OF_A_LITTLE: f64 = 28.;
const SHARE: Rems = rem(48.);
const AMOUNT: Rems = rem(88.);
const HOURS_FROM: Rems = rem(66.);
const OF_OTHER_HOURS: f32 = 0.3;
const PARTS_DEEP: [f32; 4] = [1., 0.62, 0.36, 0.2];
const FIGURES: usize = 1;
const FIRST_PIECE: usize = 2;
const AROUND_A_PIECE: Rems = rem(5.);
const OF_AGENTS: &str = "stats-agents";

pub(crate) fn short(tokens: u64) -> String {
    let units = [(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "k")];
    let tokens = tokens as f64;
    let unit = units.iter().find(|(size, _)| tokens >= size * 0.9995);
    match unit {
        None => tokens.to_string(),
        Some((size, unit)) if tokens / size < 99.95 => format!("{:.1}{unit}", tokens / size),
        Some((size, unit)) => format!("{:.0}{unit}", tokens / size),
    }
}

pub(super) fn dollars(cost: u64) -> String {
    match cost {
        0 => "$0".to_owned(),
        1..DOLLAR => say!(under_one_dollar).to_owned(),
        _ => format!("${}", design::grouped((cost + DOLLAR / 2) / DOLLAR)),
    }
}

/// A price to the cent, or as far below one as it goes.
fn price(cost: u64) -> String {
    let (whole, rest) = (cost / DOLLAR, cost % DOLLAR);
    if rest == 0 {
        return format!("${whole}");
    }
    let rest = format!("{rest:06}");
    let cents = rest.trim_end_matches('0').len().max(2);
    format!("${whole}.{}", &rest[..cents])
}

pub(super) fn amount(much: u64, unit: Unit) -> String {
    match unit {
        Unit::Tokens => short(much),
        Unit::Dollars => dollars(much),
    }
}

fn percent(part: u64, whole: u64) -> f64 {
    part as f64 * 100. / whole.max(1) as f64
}

pub(super) fn share(part: u64, whole: u64) -> String {
    match percent(part, whole) {
        each if each > 0. && each < 1. => say!(under_one_percent).to_owned(),
        each => format!("{each:.0}%"),
    }
}

/// How `now` compares with what it is measured against, as far as it can be told apart from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Against {
    About,
    Less(f64),
    More(f64),
    Times(f64),
}

pub(super) fn against(now: u64, before: u64) -> Against {
    let times = now as f64 / before.max(1) as f64;
    match times {
        _ if (0.95..=1.05).contains(&times) => Against::About,
        _ if times < 1. => Against::Less((1. - times) * 100.),
        _ if times <= 1.5 => Against::More((times - 1.) * 100.),
        _ => Against::Times(times),
    }
}

pub(super) fn against_the_usual(against: Against, was: &str) -> String {
    match against {
        Against::About => say!(about_the_usual_was, was),
        Against::Less(by) => say!(by_less_than_the_usual, by = format_args!("{by:.0}"), was),
        Against::More(by) => say!(by_more_than_the_usual, by = format_args!("{by:.0}"), was),
        Against::Times(times) => {
            say!(times_the_usual_was, times = format_args!("{times:.1}"), was)
        }
    }
}

pub(super) fn against_the_days_before(against: Against, days: &str, was: &str) -> String {
    match against {
        Against::About => say!(about_same_as_days_before, days, was),
        Against::Less(by) => {
            say!(
                by_less_than_days_before,
                by = format_args!("{by:.0}"),
                days,
                was
            )
        }
        Against::More(by) => {
            say!(
                by_more_than_days_before,
                by = format_args!("{by:.0}"),
                days,
                was
            )
        }
        Against::Times(times) => {
            say!(
                times_the_days_before,
                times = format_args!("{times:.1}"),
                days,
                was
            )
        }
    }
}

pub(crate) fn clock_of(hour: u64) -> String {
    design::hour(hour)
}

fn weekday_or_date(time: u64, range: Range) -> String {
    match range {
        Range::Day | Range::Week => DAY_NAMES[(day_of(time) % 7) as usize].said().to_owned(),
        Range::Month => design::day_and_month(time),
    }
}

pub(super) fn day_name(time: u64, range: Range, now: u64) -> String {
    match day_of(time) == day_of(now) {
        true => say!(today).to_owned(),
        false => weekday_or_date(time, range),
    }
}

/// When the hours told were, as a sentence ends with it.
pub(super) fn when(told: Span, range: Range, now: u64) -> String {
    let clock = say!(at_from, from = clock_of(told.from));
    let day = match day_of(told.from) == day_of(now) {
        true => say!(today_in_text).to_owned(),
        false => say!(on_day, day = weekday_or_date(told.from, range)),
    };
    match (range, told.is_an_hour()) {
        (Range::Day, _) => clock,
        (Range::Week, true) => format!("{day} {clock}"),
        (Range::Week, false) | (Range::Month, _) => day,
    }
}

pub(super) fn worded(size: design::Type, ink: Hsla, words: impl Into<SharedString>) -> Div {
    div().text_type(size).text_color(ink).child(words.into())
}

fn bar(part: f64, theme: &Theme) -> Div {
    let its = div()
        .id("share")
        .h_full()
        .min_w(rem(2.))
        .w(relative(part.min(1.) as f32))
        .bg(theme.highlight)
        .motion(design::changes());
    div()
        .flex_1()
        .min_w_0()
        .h(rem(6.))
        .bg(theme.surface_raised)
        .child(its)
}

/// An agent's hours, each as high as it is beside the agent's own most, and those that are told.
#[derive(Clone, Debug, Default, PartialEq)]
struct Hours {
    high: Vec<u8>,
    told: Option<(usize, usize)>,
}

fn time_a_column_stands_for(range: Range) -> u64 {
    match range {
        Range::Day => HOUR,
        Range::Week => 6 * HOUR,
        Range::Month => DAY,
    }
}

impl Hours {
    fn of(
        much: impl Iterator<Item = (u64, u64)>,
        (range, span): (Range, Span),
        told: Option<Span>,
    ) -> Hours {
        let each = time_a_column_stands_for(range);
        let at = |time: u64| ((time - span.from) / each) as usize;
        let mut sums = vec![0; at(span.to - HOUR) + 1];
        for (hour, much) in much.filter(|(hour, _)| span.holds(*hour)) {
            sums[at(hour)] += much;
        }
        let most = sums.iter().copied().max().unwrap_or_default().max(1);
        let high = sums.iter().map(|much| match much {
            0 => 0,
            much => (COLUMN.1 * *much as f64 / most as f64).round().max(1.) as u8,
        });
        Hours {
            high: high.collect(),
            told: told.map(|told| (at(told.from), at(told.to - HOUR))),
        }
    }

    fn drawn(&self, theme: &Theme) -> Div {
        let columns = self.high.iter().enumerate().map(|(at, high)| {
            let is_lit = self.told.is_none_or(|(from, to)| (from..=to).contains(&at));
            let ink = match (high, is_lit) {
                (0, _) => theme.border_strong,
                (_, true) => theme.highlight_soft.blend(theme.highlight.opacity(0.62)),
                (_, false) => theme.highlight_soft,
            };
            let high = f64::from(*high).max(1.);
            div().w(rem(COLUMN.0)).h(rem(high)).bg(ink)
        });
        div()
            .flex_none()
            .h(rem(COLUMN.1))
            .flex()
            .items_end()
            .gap(rem(1.))
            .children(columns)
    }
}

/// An agent's row, by the words it says.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    agent: u64,
    name: String,
    wearer: Option<view::faces::Wearer>,
    amount: String,
    aloud: String,
    part: f64,
    share: String,
    is_little: bool,
    hours: Hours,
    is_open: bool,
}

fn line_id(agent: u64) -> String {
    format!("stats-agent-{agent}")
}

impl Line {
    fn heard(&self) -> String {
        let of_all = say!(share_of_all, share = self.share);
        design::heard([self.name.clone(), self.aloud.clone(), of_all])
    }

    fn drawn(self, at: usize, made: &Rows, look: &Look, cx: &Context<State>) -> Stateful<Div> {
        let raised = look.theme.surface;
        let (heard, is_open) = (self.heard(), self.is_open);
        let row = div()
            .id(line_id(self.agent))
            .flex()
            .items_center()
            .px(rem(look.sizes.side))
            .py(rem(6.))
            .min_h(look.ladder.hit)
            .hover(move |style| style.bg(raised))
            .when(made.is_lit(at), |row| row.bg(raised))
            .aria_label(heard)
            .aria_expanded(is_open)
            .child(self.words(look, cx));
        let row = design::pressed_row(row, &look.ladder);
        made.press(at, 0, row, Role::Button).w_full()
    }

    fn words(self, look: &Look, cx: &Context<State>) -> Memo {
        let id = format!("stats-line-{}", self.agent);
        let look = *look;
        let deps = (self.clone(), look.sizes, look.ladder.narrow);
        cx.memo(id.clone(), deps, move |_, _, _| {
            let Look {
                sizes,
                ladder,
                theme,
            } = &look;
            let (ink, weight) = match self.is_little {
                true => (theme.muted, FontWeight::MEDIUM),
                false => (theme.foreground, FontWeight::SEMIBOLD),
            };
            let size = match (self.is_little, sizes.touch) {
                (true, true) => rem(FACE_OF_A_LITTLE),
                (true, false) => ladder.avatar.side,
                (false, _) => sizes.face,
            };
            let face = self
                .wearer
                .clone()
                .map(|wearer| design::face(wearer, size, theme));
            let face = div()
                .w(sizes.face)
                .flex_none()
                .flex()
                .justify_center()
                .children(face);
            let name = worded(sizes.title, ink, self.name.clone()).font_weight(weight);
            let amount = worded(sizes.title, ink, self.amount.clone())
                .flex_none()
                .font_weight(weight);
            let titled = design::wraps(div().flex(), ladder)
                .items_center()
                .gap_x(rem(12.))
                .child(design::one_line(design::beside(name), ladder))
                .children((!ladder.narrow).then(|| self.hours.drawn(theme)))
                .child(match ladder.narrow {
                    true => amount,
                    false => amount.min_w(HOURS_FROM).text_right(),
                });
            let of_all = (!self.is_little).then(|| {
                let said = worded(sizes.small, theme.muted, self.share.clone());
                div()
                    .flex()
                    .items_center()
                    .child(bar(self.part, theme))
                    .child(said.w(SHARE).flex_none().text_right())
            });
            let said = design::beside(div())
                .flex()
                .flex_col()
                .child(titled)
                .children(of_all);
            design::wraps(div().id(id.clone()).w_full().flex(), ladder)
                .items_center()
                .gap_x(rem(12.))
                .child(face)
                .child(said)
        })
    }
}

/// What of it is told: where every token went to a model no price is set for, how many there were.
fn told(sum: &Sum, unit: Unit) -> String {
    match unit == Unit::Dollars && sum.has_no_price() {
        true => say!(sum_tokens, sum = short(sum.tokens())),
        false => amount(sum.much(unit), unit),
    }
}

/// The same to who hears it: a number of tokens says that it is one.
fn told_aloud(sum: &Sum, unit: Unit) -> String {
    match unit {
        Unit::Tokens => say!(sum_tokens, sum = short(sum.tokens())),
        Unit::Dollars => told(sum, unit),
    }
}

fn ranked<K: Ord>(sums: BTreeMap<K, Sum>, unit: Unit) -> Vec<(K, Sum)> {
    let mut ranked: Vec<(K, Sum)> = sums.into_iter().collect();
    ranked.sort_by_key(|(_, sum)| Reverse((sum.much(unit), sum.tokens())));
    ranked
}

fn figure(number: &str, said: &'static str, look: &Look) -> Div {
    let Look { sizes, theme, .. } = look;
    let number = worded(sizes.now, theme.foreground, number.to_owned());
    div()
        .flex_auto()
        .min_w_0()
        .flex()
        .flex_col()
        .child(number.font_weight(FontWeight::SEMIBOLD))
        .child(design::caption_lines(
            worded(sizes.small, theme.muted, said),
            &look.ladder,
        ))
}

fn piece(piece: &Piece, unit: Unit, is_lit: bool, look: &Look) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let raised = theme.surface;
    let amount = told(&piece.sum, unit);
    let row = div()
        .id(format!("stats-piece-{}", piece.key))
        .flex()
        .items_start()
        .gap(rem(10.))
        .py(AROUND_A_PIECE)
        .hover(move |style| style.bg(raised))
        .when(is_lit, |row| row.bg(raised));
    let icon = design::icon(piece.icon, rem(16.)).text_color(theme.faint);
    let title = design::beside(worded(sizes.now, theme.muted, piece.title.clone()));
    let title = match ladder.narrow {
        true => title,
        false => title.line_clamp(3),
    };
    let heard = design::heard([piece.title.clone(), told_aloud(&piece.sum, unit)]);
    let amount = worded(sizes.now, theme.muted, amount).flex_none();
    design::pressed_row(design::wraps(row, ladder), ladder)
        .aria_label(heard)
        .when_some(piece.link.clone(), |row, link| row.resource(link))
        .child(div().flex_none().pt(rem(2.)).child(icon))
        .child(title)
        .child(amount.max_w(AMOUNT).text_right())
}

const WEB: &str = "https://";

fn price_id(row: &ModelPrice) -> String {
    format!("stats-price-{}-{}-{}", row.provider, row.model, row.from)
}

/// The page a price was read from, where its source is one.
fn link_of(row: &ModelPrice) -> Option<&String> {
    Some(&row.source).filter(|source| source.starts_with(WEB))
}

fn none_used(look: &Look) -> Stateful<Div> {
    let said = worded(look.sizes.now, look.theme.muted, say!(no_tokens_were_used));
    let said = said.id("stats-none-used").motion(design::slides());
    said.px(rem(look.sizes.side))
}

impl State {
    fn name(&self, agent: u64) -> String {
        let known = self.read.agents.get(&agent);
        known.map_or_else(|| say!(agent_agent, agent), |(name, _)| name.clone())
    }

    fn pieces_of(&self, agent: u64) -> Option<&Pieces> {
        self.pieces.ready().filter(|pieces| pieces.agent == agent)
    }

    /// What each press of an agent's row does: its line, and where it is unfolded its figures, each
    /// of its pieces and the rest of them, as `unfolded` draws them.
    fn presses(&self, agent: u64, cx: &Context<State>) -> Presses {
        let opens =
            cx.listener(move |stats: &mut State, _: &ClickEvent, _, cx| stats.opens(agent, cx));
        let held = Presses::of(line_id(agent)).press(opens);
        if self.opened() != Some(agent) {
            return held;
        }
        let usage = cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| {
            cx.emit(Wants::Usage(agent));
        });
        let held = held.press(usage);
        let Some(pieces) = self.pieces_of(agent) else {
            return held;
        };
        let held = pieces.named.iter().fold(held, |held, piece| {
            let (link, conversation) = (piece.link.clone(), piece.conversation);
            held.press(
                cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| match &link {
                    Some(link) => cx.host().open_link_beside(link),
                    None => cx.emit(Wants::Conversation(conversation)),
                }),
            )
        });
        match pieces.left {
            0 => held,
            _ => held.press(
                cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.shows_more(cx)),
            ),
        }
    }

    /// The hours its figures and pieces are of: those kept, not those a hand goes over.
    fn figures(&self, agent: u64, is_lit: bool, look: &Look) -> Option<Stateful<Div>> {
        let ladder = &look.ladder;
        let used = self.shown()?;
        let held = self.held().unwrap_or(used.span);
        let its = sums(&used.rows, held, &[], |row| row.agent);
        let its = its.get(&agent).copied().unwrap_or_default();
        let given = its.usage.input + its.usage.cache_read + its.usage.cache_write;
        let each = its.tokens().checked_div(its.calls).unwrap_or_default();
        let failed = (held == used.span).then(|| {
            let asks = used.asks.get(&agent).copied().unwrap_or_default();
            (design::grouped(asks.failed), say!(failed_in_text))
        });
        let requests = match its.calls {
            1 => say!(request),
            _ => say!(requests_in_text),
        };
        let shown = [
            (design::grouped(its.calls), requests),
            (short(each), say!(tokens_each)),
            (share(its.usage.cache_read, given), say!(from_cache)),
        ];
        let shown: Vec<_> = shown.into_iter().chain(failed).collect();
        let named = say!(how_agent_used_its_models, agent = self.name(agent));
        let lines = shown
            .iter()
            .map(|(number, said)| format!("{number} {said}"));
        let heard = design::heard([named].into_iter().chain(lines));
        let raised = look.theme.surface;
        let row = design::wraps(div().id("stats-figures").flex(), ladder)
            .items_center()
            .gap(space::SM)
            .py(rem(6.))
            .min_h(ladder.hit)
            .hover(move |style| style.bg(raised))
            .when(is_lit, |row| row.bg(raised));
        let figures = shown
            .iter()
            .map(|(number, said)| figure(number, said, look));
        let opens = (!ladder.narrow).then(|| design::chevron(ladder, &look.theme).flex_none());
        let row = design::pressed_row(row, ladder)
            .aria_label(heard)
            .children(figures)
            .children(opens);
        Some(row)
    }

    fn worked_at(
        &self,
        at: usize,
        agent: u64,
        made: &Rows,
        look: &Look,
        cx: &mut Context<State>,
    ) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let rows = div().flex().flex_col();
        if let Some(refusal) = self.pieces_refused() {
            let again =
                cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.read_pieces(cx));
            let said = design::sentence(refusal);
            return rows.child(design::refused("stats-pieces", said, ladder, theme, again));
        }
        let Some(pieces) = self.pieces_of(agent) else {
            let id = "stats-pieces-loading".to_owned();
            let one = super::placeholders::words_of(id, sizes.now, theme);
            return rows.child(one.py(AROUND_A_PIECE));
        };
        let is_lit = |press: usize| made.is_lit(at) && made.met(at) == Some(press);
        let pressed = |press: usize, row| made.press(at, press, row, Role::Button).w_full();
        let named = pieces.named.iter().zip(FIRST_PIECE..);
        let named = named.map(|(its, press)| {
            let row = piece(its, pieces.unit, is_lit(press), look);
            pressed(press, row)
        });
        let named: Vec<_> = named.collect();
        let more = (pieces.left > 0).then(|| {
            let press = FIRST_PIECE + pieces.named.len();
            let said = say!(count_left_more, left = pieces.left);
            let line = div()
                .id("stats-pieces-more")
                .flex()
                .items_center()
                .gap(space::XS)
                .pl(rem(26.))
                .min_h(ladder.hit)
                .when(is_lit(press), |line| line.bg(theme.surface))
                .child(worded(sizes.now, theme.muted, said).font_weight(FontWeight::MEDIUM))
                .child(design::fold_mark(false, ladder.icon_row));
            pressed(press, design::pressed_row(line, ladder))
        });
        rows.children(named).children(more)
    }

    fn unfolded(
        &self,
        at: usize,
        agent: u64,
        made: &Rows,
        look: &Look,
        cx: &mut Context<State>,
    ) -> Div {
        let is_told_of = self.pieces.ready().is_none_or(|pieces| {
            let whole = self.shown().map(|used| used.span);
            let is_told = Some(pieces.span) == self.picked().or(whole);
            pieces.agent != agent || (is_told && pieces.unit == self.unit())
        });
        let is_lit = made.is_lit(at) && made.met(at) == Some(FIGURES);
        let figures = self.figures(agent, is_lit, look);
        let figures = figures.map(|row| made.press(at, FIGURES, row, Role::Button).w_full());
        let within = div()
            .id("told-of")
            .flex()
            .flex_col()
            .opacity(if is_told_of { 1. } else { OF_OTHER_HOURS })
            .motion(design::changes())
            .children(figures)
            .child(self.worked_at(at, agent, made, look, cx));
        let side = rem(look.sizes.side);
        let under_the_name = match look.ladder.narrow {
            true => side,
            false => rem(look.sizes.side + 12.) + look.sizes.face,
        };
        div()
            .flex()
            .flex_col()
            .pl(under_the_name)
            .pr(side)
            .pb(space::SM)
            .child(within)
    }

    pub(super) fn by_agent(&self, look: &Look, cx: &mut Context<State>) -> Option<Div> {
        let used = self.shown()?;
        let (prices, unit) = (self.prices(), self.unit());
        let picked = self.picked();
        let each = sums(&used.rows, picked.unwrap_or(used.span), prices, |row| {
            row.agent
        });
        let all: u64 = each.values().map(|sum| sum.much(unit)).sum();
        let hours = sums(&used.rows, used.span, prices, |row| (row.agent, row.hour));
        let mut of_each: BTreeMap<u64, Vec<(u64, u64)>> = BTreeMap::new();
        for ((agent, hour), sum) in hours {
            let its = of_each.entry(agent).or_default();
            its.push((hour, sum.much(unit)));
        }
        let head = section_head("agents", say!(by_agent).to_owned(), self.when(), look);
        let head = head.children(self.way_back(look, cx));
        let section = div().flex().flex_col().child(head);
        if each.is_empty() {
            return Some(section.child(design::unfolded(OF_AGENTS, Some(none_used(look)))));
        }
        let opened = self.opened();
        let ranked = ranked(each, unit);
        let presses = ranked.iter().map(|(agent, _)| self.presses(*agent, cx));
        let presses = presses.collect();
        let (list, made) = self.walks(List::Usage, say!(by_agent), presses, cx);
        let mut rows = Vec::new();
        for (at, (agent, sum)) in ranked.into_iter().enumerate() {
            let known = self.read.agents.get(&agent);
            let part = sum.much(unit) as f64 / all.max(1) as f64;
            let its = of_each.remove(&agent).unwrap_or_default();
            let is_open = opened == Some(agent);
            let line = Line {
                agent,
                name: self.name(agent),
                wearer: known.map(|(_, wearer)| wearer.clone()),
                amount: told(&sum, unit),
                aloud: told_aloud(&sum, unit),
                part,
                share: share(sum.much(unit), all),
                is_little: part < 0.01,
                hours: Hours::of(its.into_iter(), (used.range, used.span), picked),
                is_open,
            };
            let name = line.name.clone();
            let held = is_open.then(|| self.unfolded(at, agent, &made, look, cx));
            let row = div()
                .id(format!("{}-row", line_id(agent)))
                .flex()
                .flex_col()
                .motion(design::reorders())
                .child(line.drawn(at, &made, look, cx))
                .child(design::unfolded("stats-unfolded", held));
            rows.push(made.row(at, name, row));
        }
        let list = list.flex().flex_col().children(rows);
        Some(section.child(design::unfolded(OF_AGENTS, Some(list))))
    }

    /// The press that leads from the hours that are kept back to all of the range, at the end of the
    /// line that says which they are: that line stays as tall as its words, so nothing moves with it.
    fn way_back(&self, look: &Look, cx: &Context<State>) -> Option<Div> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let range = self.shown()?.range;
        self.held()?;
        let said = say!(show_all_range, range = range.label());
        let press = cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| {
            stats.tells_the_whole_range(cx);
        });
        let button = design::button("stats-whole-range", said, ladder, theme, press).small();
        let end = div().flex_none().ml_auto().flex().items_center();
        let end = match ladder.narrow {
            true => end,
            false => end.self_center().h(sizes.section.line_h()),
        };
        Some(end.child(button))
    }

    pub(super) fn when(&self) -> Option<String> {
        let (used, picked) = (self.shown()?, self.picked()?);
        Some(when(picked, used.range, used.span.to - HOUR))
    }

    pub(super) fn by_model(&self, look: &Look) -> Option<Div> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let used = self.shown()?;
        let unit = self.unit();
        let hours = self.picked().unwrap_or(used.span);
        let each = sums(&used.rows, hours, self.prices(), |row| {
            (row.provider.clone(), row.model.clone())
        });
        let none = each.is_empty().then(|| none_used(look));
        let all: u64 = each.values().map(|sum| sum.much(unit)).sum();
        let rows = ranked(each, unit)
            .into_iter()
            .map(|((provider, model), sum)| {
                let part = sum.much(unit) as f64 / all.max(1) as f64;
                let is_little = part < 0.01;
                let (ink, weight) = match is_little {
                    true => (theme.muted, FontWeight::MEDIUM),
                    false => (theme.foreground, FontWeight::SEMIBOLD),
                };
                let named = match model.is_empty() {
                    true => say!(model_with_no_name).to_owned(),
                    false => self.model(provider.as_deref(), &model),
                };
                let named = design::beside(worded(sizes.title, ink, named));
                let titled = design::wraps(div().flex(), ladder)
                    .items_baseline()
                    .gap_x(rem(12.))
                    .child(design::one_line(named, ladder).font_weight(FontWeight::MEDIUM))
                    .child(match unit == Unit::Dollars && sum.has_no_price() {
                        true => {
                            let said = say!(no_price_set_unit, unit = told(&sum, unit));
                            worded(sizes.now, ink, said).flex_none()
                        }
                        false => worded(sizes.title, ink, told(&sum, unit))
                            .flex_none()
                            .font_weight(weight),
                    });
                let of_all = (!is_little).then(|| {
                    let said = worded(sizes.small, theme.muted, share(sum.much(unit), all));
                    div()
                        .flex()
                        .items_center()
                        .child(bar(part, theme))
                        .child(said.w(SHARE).flex_none().text_right())
                });
                div()
                    .id(format!(
                        "stats-model-{}-{model}",
                        provider.unwrap_or_default()
                    ))
                    .flex()
                    .flex_col()
                    .px(rem(sizes.side))
                    .py(rem(6.))
                    .motion(design::reorders())
                    .child(titled)
                    .children(of_all)
            });
        let head = section_head("models", say!(by_model).to_owned(), self.when(), look);
        let rows: Vec<_> = rows.collect();
        let lines = div().flex().flex_col().children(none).children(rows);
        let lines = design::unfolded("stats-models", Some(lines));
        Some(div().flex().flex_col().child(head).child(lines))
    }

    /// One price cut by what it went to, where there is one.
    pub(super) fn paid_for(&self, look: &Look) -> Option<Div> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let used = self.shown()?;
        if self.unit() != Unit::Dollars {
            return None;
        }
        let hours = self.picked().unwrap_or(used.span);
        let cost = whole(&used.rows, hours, self.prices()).cost;
        let parts = [
            (
                "stats-went-to-cache",
                say!(writing_to_cache),
                cost.cache_write,
            ),
            (
                "stats-went-from-cache",
                say!(reading_from_cache),
                cost.cache_read,
            ),
            ("stats-went-out", say!(thinking_and_writing), cost.output),
            ("stats-went-in", say!(new_input), cost.input),
        ];
        let all = cost.all();
        let inked = |deep: f32| theme.surface_raised.blend(theme.highlight.opacity(deep));
        let each = || parts.into_iter().zip(PARTS_DEEP);
        let cut = each().map(|((id, _, much), deep)| {
            div()
                .id(id)
                .h_full()
                .min_w(rem(2.))
                .w(relative(much as f32 / all.max(1) as f32))
                .bg(inked(deep))
                .motion(design::changes())
        });
        let cut = div()
            .flex()
            .gap(rem(2.))
            .h(rem(28.))
            .mb(space::SM)
            .children(cut);
        let rows = each().map(|((_, said, much), deep)| {
            let named = design::beside(worded(sizes.now, theme.foreground, said));
            design::wraps(div().flex(), ladder)
                .items_center()
                .gap_x(rem(10.))
                .py(rem(4.))
                .child(div().flex_none().size(rem(12.)).bg(inked(deep)))
                .child(design::one_line(named, ladder))
                .child(
                    worded(sizes.now, theme.foreground, dollars(much))
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    worded(sizes.small, theme.muted, share(much, all))
                        .flex_none()
                        .w(rem(56.))
                        .text_right(),
                )
        });
        let said = say!(what_price_is_for).to_owned();
        let shown = div()
            .id("stats-paid-for")
            .motion(design::slides())
            .flex()
            .flex_col()
            .px(rem(sizes.side))
            .child(cut)
            .children(rows);
        let head = section_head("price", said, self.when(), look);
        Some(div().flex().flex_col().child(head).child(shown))
    }

    fn charged(&self, at: usize, row: &ModelPrice, made: &Rows, look: &Look) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let link = link_of(row);
        let read_at = row.source.trim_start_matches(WEB);
        let read_at = read_at.split('/').next().unwrap_or(read_at).to_owned();
        let model = self.model(Some(&row.provider), &row.model);
        let words = say!(
            input_in_output_out_cache_read,
            input = price(row.price.input),
            output = price(row.price.output),
            cache_read = price(row.price.cache_read),
            cache_write = price(row.price.cache_write)
        );
        let heard = design::heard([model.clone(), words.clone(), read_at.clone()]);
        let named = worded(sizes.now, theme.foreground, model.clone());
        let named = named.font_weight(FontWeight::MEDIUM);
        let said = div()
            .id(price_id(row))
            .flex()
            .flex_col()
            .py(space::XS)
            .when(made.is_lit(at), |said| said.bg(theme.surface))
            .aria_label(heard)
            .child(named)
            .child(worded(sizes.now, theme.muted, words))
            .child(worded(sizes.small, theme.muted, read_at));
        let (said, role) = match link {
            Some(_) => {
                let said = design::pressed_row(said, ladder);
                (said, Role::Link)
            }
            None => (said, Role::Label),
        };
        let row = div().id(format!("{}-row", price_id(row)));
        let row = row.child(made.press(at, 0, said, role).w_full());
        made.row(at, model, row)
    }

    pub(super) fn about_the_price(
        &self,
        look: &Look,
        cx: &mut Context<State>,
    ) -> Option<Stateful<Div>> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let used = self.shown()?;
        if self.unit() != Unit::Dollars {
            return None;
        }
        let prices = priced_by(&used.rows, self.prices());
        let oldest = prices.first()?.set_at;
        let is_open = self.shows_prices;
        let press =
            cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.unfolds_the_prices(cx));
        let line = div()
            .id("stats-prices")
            .flex()
            .items_center()
            .gap(space::XS)
            .min_h(ladder.hit)
            .child(
                worded(
                    sizes.now,
                    theme.foreground,
                    say!(prices_as_of_oldest, oldest = design::day(oldest)),
                )
                .font_weight(FontWeight::MEDIUM),
            )
            .child(design::fold_mark(is_open, ladder.icon_row));
        let line = design::pressed_row(line, ladder)
            .role(Role::Button)
            .aria_expanded(is_open)
            .focusable()
            .on_click(press);
        let each = is_open.then(|| {
            let for_what = worded(sizes.now, theme.muted, say!(for_million_tokens));
            let presses = prices.iter().map(|row| {
                let held = Presses::of(price_id(row));
                match link_of(row).cloned() {
                    Some(link) => {
                        held.press(cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| {
                            cx.host().open_link(&link);
                        }))
                    }
                    None => held.idle(),
                }
            });
            let presses = presses.collect();
            let (list, made) = self.walks(List::Prices, say!(prices), presses, cx);
            let rows = prices.iter().enumerate();
            let rows: Vec<_> = rows
                .map(|(at, row)| self.charged(at, row, &made, look))
                .collect();
            let list = list.flex().flex_col().children(rows);
            div().flex().flex_col().child(for_what).child(list)
        });
        let said = say!(this_is_what_api_would);
        Some(
            div()
                .id("stats-about-the-price")
                .motion(design::slides())
                .flex()
                .flex_col()
                .mt(space::SM)
                .border_t_1()
                .border_color(theme.border)
                .px(rem(sizes.side))
                .pt(rem(14.))
                .child(worded(sizes.now, theme.muted, said))
                .child(line)
                .children(each),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_read_at_a_glance_and_never_as_a_thousand_of_the_unit_below() {
        let said = [
            0,
            999,
            1_000,
            18_506_131_245,
            865_000_000,
            99_960_000,
            999_700_000,
        ];
        let said = said.map(short);
        assert_eq!(said, ["0", "999", "1.0k", "18.5B", "865M", "100M", "1.0B"]);
        let said = [0, 400_000, 1_400_000, 9_422_000_000].map(dollars);
        assert_eq!(said, ["$0", "under $1", "$1", "$9,422"]);
        let said = [4_000_000, 200_000, 75_000, 1_500_000].map(price);
        assert_eq!(said, ["$4", "$0.20", "$0.075", "$1.50"]);
    }

    #[test]
    fn a_share_too_small_to_round_is_said_to_be_there() {
        assert_eq!(share(0, 100), "0%");
        assert_eq!(share(1, 1_000), "under 1%");
        assert_eq!(share(874, 1_000), "87%");
        assert_eq!(share(0, 0), "0%");
    }

    #[test]
    fn how_much_more_is_said_as_coarsely_as_it_is_felt() {
        let said = [100, 80, 130, 187].map(|now| against_the_usual(against(now, 100), "$4"));
        assert_eq!(
            said,
            [
                "About the usual $4 a day",
                "20% less than the usual $4 a day",
                "30% more than the usual $4 a day",
                "1.9 times the usual $4 a day",
            ]
        );
    }

    #[test]
    fn an_agents_hours_stand_beside_its_own_most() {
        let span = Span {
            from: 0,
            to: 24 * HOUR,
        };
        let hours = Hours::of(
            [(0, 10), (HOUR, 20)].into_iter(),
            (Range::Day, span),
            Some(Span::hour(HOUR)),
        );
        assert_eq!(hours.high.len(), 24);
        assert_eq!(hours.high[..3], [9, 18, 0]);
        assert_eq!(hours.told, Some((1, 1)));
        let week = Span {
            from: 0,
            to: 150 * HOUR,
        };
        let day = Span {
            from: 24 * HOUR,
            to: 48 * HOUR,
        };
        let hours = Hours::of(
            [(5 * HOUR, 10), (6 * HOUR, 20)].into_iter(),
            (Range::Week, week),
            Some(day),
        );
        assert_eq!((hours.high.len(), &hours.high[..2]), (25, &[9, 18][..]));
        assert_eq!(hours.told, Some((4, 7)));
        let month = Span {
            from: 0,
            to: 29 * DAY + HOUR,
        };
        let days = Hours::of(
            [(5 * HOUR, 10), (DAY + HOUR, 20)].into_iter(),
            (Range::Month, month),
            Some(day),
        );
        assert_eq!((days.high.len(), &days.high[..3]), (30, &[9, 18, 0][..]));
        assert_eq!(days.told, Some((1, 1)));
    }
}

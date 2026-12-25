//! What an amount is called, and the rows of the Stats page that say whose it was: an agent's with
//! its own hours beside it, a model's, and the parts a price is made of. An agent's row is drawn again
//! only as its words move.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use harness_contract::ModelPrice;
use view::design::{rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful, relative};
use working_view::lists::{Look, section_head};

use crate::pieces::{Piece, Pieces};
use crate::stats::{State, Wants};
use crate::tokens::{DAY, HOUR, Range, Span, Sum, Unit, day_of, priced_by, sums, whole};

const DOLLAR: u64 = 1_000_000;
const DAY_NAMES: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const HOURS_A_COLUMN: u64 = 6;
const COLUMN: (f64, f64) = (3., 18.);
const FACE_OF_A_LITTLE: f64 = 28.;
const SHARE: Rems = rem(48.);
const AMOUNT: Rems = rem(88.);
const HOURS_FROM: Rems = rem(66.);
const OF_OTHER_HOURS: f32 = 0.3;
const PARTS_DEEP: [f32; 4] = [1., 0.62, 0.36, 0.2];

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
        1..DOLLAR => "under $1".to_owned(),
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
        each if each > 0. && each < 1. => "under 1%".to_owned(),
        each => format!("{each:.0}%"),
    }
}

/// How `now` compares with what it is measured against, as far as it can be told apart from it.
pub(super) fn against(now: u64, before: u64) -> String {
    let times = now as f64 / before.max(1) as f64;
    match times {
        _ if (0.95..=1.05).contains(&times) => "About".to_owned(),
        _ if times < 1. => format!("{:.0}% less than", (1. - times) * 100.),
        _ if times <= 1.5 => format!("{:.0}% more than", (times - 1.) * 100.),
        _ => format!("{times:.1} times"),
    }
}

pub(crate) fn clock_of(hour: u64) -> String {
    design::clock(hour).replacen(":00", "", 1)
}

/// A day of the last seven, by its name.
pub(super) fn day_name(time: u64, now: u64) -> &'static str {
    match day_of(time) == day_of(now) {
        true => "Today",
        false => DAY_NAMES[(day_of(time) % 7) as usize],
    }
}

/// When the hours told were, as a sentence ends with it.
pub(super) fn when(told: Span, range: Range, now: u64) -> String {
    let clock = format!("at {}", clock_of(told.from));
    let day = match day_name(told.from, now) {
        "Today" => "today".to_owned(),
        day => format!("on {day}"),
    };
    match (range, told.is_an_hour()) {
        (Range::Day, _) => clock,
        (Range::Week, true) => format!("{day} {clock}"),
        (Range::Week, false) => day,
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
        .bg(theme.agent)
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

impl Hours {
    fn of(much: impl Iterator<Item = (u64, u64)>, span: Span, told: Option<Span>) -> Hours {
        let each = match span.to - span.from > DAY {
            true => HOURS_A_COLUMN * HOUR,
            false => HOUR,
        };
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
                (_, true) => theme.agent_soft.blend(theme.agent.opacity(0.62)),
                (_, false) => theme.agent_soft,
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
    part: f64,
    share: String,
    is_little: bool,
    hours: Hours,
    is_open: bool,
}

impl Line {
    fn drawn(self, look: &Look, cx: &Context<State>) -> Memo {
        let id = format!("stats-agent-{}", self.agent);
        let look = *look;
        cx.memo(id.clone(), (self.clone(), look.sizes), move |_, _, cx| {
            let Look {
                sizes,
                ladder,
                theme,
            } = &look;
            let agent = self.agent;
            let (ink, weight) = match self.is_little {
                true => (theme.muted, FontWeight::MEDIUM),
                false => (theme.foreground, FontWeight::SEMIBOLD),
            };
            let size = match self.is_little {
                true => rem(FACE_OF_A_LITTLE),
                false => sizes.face,
            };
            let face = self.wearer.map(|wearer| design::face(wearer, size, theme));
            let face = div()
                .w(sizes.face)
                .flex_none()
                .flex()
                .justify_center()
                .children(face);
            let titled = div()
                .flex()
                .items_center()
                .gap(rem(12.))
                .child(
                    worded(sizes.title, ink, self.name.clone())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(weight),
                )
                .child(self.hours.drawn(theme))
                .child(
                    worded(sizes.title, ink, self.amount.clone())
                        .flex_none()
                        .min_w(HOURS_FROM)
                        .text_right()
                        .font_weight(weight),
                );
            let of_all = (!self.is_little).then(|| {
                let said = worded(sizes.small, theme.muted, self.share.clone());
                div()
                    .flex()
                    .items_center()
                    .child(bar(self.part, theme))
                    .child(said.w(SHARE).flex_none().text_right())
            });
            let said = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(titled)
                .children(of_all);
            let raised = theme.surface;
            let press = cx.listener(move |stats: &mut State, _: &ClickEvent, _, cx| {
                stats.opens(agent, cx);
            });
            let row = div()
                .id(id)
                .flex()
                .items_center()
                .gap(rem(12.))
                .px(rem(sizes.side))
                .py(rem(6.))
                .min_h(ladder.hit)
                .cursor_pointer()
                .hover(move |style| style.bg(raised))
                .motion(design::reorders());
            design::pressed_row(row, ladder)
                .role(Role::Button)
                .aria_label(self.name)
                .aria_description(format!("{}, {} of all", self.amount, self.share))
                .aria_expanded(self.is_open)
                .focusable()
                .on_click(press)
                .child(face)
                .child(said)
        })
    }
}

/// What of it is told: where every token went to a model no price is set for, how many there were.
fn told(sum: &Sum, unit: Unit) -> String {
    match unit == Unit::Dollars && sum.has_no_price() {
        true => format!("{} tokens", short(sum.tokens())),
        false => amount(sum.much(unit), unit),
    }
}

fn ranked<K: Ord>(sums: BTreeMap<K, Sum>, unit: Unit) -> Vec<(K, Sum)> {
    let mut ranked: Vec<(K, Sum)> = sums.into_iter().collect();
    ranked.sort_by_key(|(_, sum)| Reverse((sum.much(unit), sum.tokens())));
    ranked
}

fn figure(number: String, said: &'static str, look: &Look) -> Div {
    let Look { sizes, theme, .. } = look;
    div()
        .flex_auto()
        .min_w_0()
        .flex()
        .flex_col()
        .child(worded(sizes.now, theme.foreground, number).font_weight(FontWeight::SEMIBOLD))
        .child(worded(sizes.small, theme.muted, said).truncate())
}

fn piece(piece: &Piece, unit: Unit, look: &Look, cx: &Context<State>) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let (link, conversation) = (piece.link.clone(), piece.conversation);
    let press = cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| match &link {
        Some(link) => cx.host().open_link_beside(link),
        None => cx.emit(Wants::Conversation(conversation)),
    });
    let raised = theme.surface;
    let amount = told(&piece.sum, unit);
    let row = div()
        .id(format!("stats-piece-{}", piece.key))
        .flex()
        .items_start()
        .gap(rem(10.))
        .py(rem(5.))
        .cursor_pointer()
        .hover(move |style| style.bg(raised));
    design::pressed_row(row, ladder)
        .role(Role::Button)
        .aria_label(piece.title.clone())
        .aria_description(amount.clone())
        .focusable()
        .on_click(press)
        .child(
            div()
                .flex_none()
                .pt(rem(2.))
                .child(design::icon(piece.icon, rem(16.)).text_color(theme.faint)),
        )
        .child(
            worded(sizes.now, theme.muted, piece.title.clone())
                .flex_1()
                .min_w_0()
                .line_clamp(3),
        )
        .child(
            worded(sizes.now, theme.muted, amount)
                .flex_none()
                .max_w(AMOUNT)
                .text_right(),
        )
}

impl State {
    fn name(&self, agent: u64) -> String {
        let known = self.read.agents.get(&agent);
        known.map_or_else(|| format!("Agent {agent}"), |(name, _)| name.clone())
    }

    /// The hours its figures and pieces are of: those kept, not those a hand goes over.
    fn figures(&self, agent: u64, look: &Look, cx: &Context<State>) -> Option<Stateful<Div>> {
        let used = self.shown()?;
        let held = self.held().unwrap_or(used.span);
        let its = sums(&used.rows, held, &[], |row| row.agent);
        let its = its.get(&agent).copied().unwrap_or_default();
        let given = its.usage.input + its.usage.cache_read + its.usage.cache_write;
        let each = its.tokens().checked_div(its.calls).unwrap_or_default();
        let failed = (held == used.span).then(|| {
            let asks = used.asks.get(&agent).copied().unwrap_or_default();
            figure(design::grouped(asks.failed), "failed", look)
        });
        let raised = look.theme.surface;
        let row = div()
            .id("stats-figures")
            .flex()
            .items_center()
            .gap(space::SM)
            .py(rem(6.))
            .min_h(look.ladder.hit)
            .cursor_pointer()
            .hover(move |style| style.bg(raised));
        let press = cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| {
            cx.emit(Wants::Usage(agent));
        });
        let row = design::pressed_row(row, &look.ladder)
            .role(Role::Button)
            .aria_label(format!("How {} used its models", self.name(agent)))
            .focusable()
            .on_click(press)
            .child(figure(design::grouped(its.calls), "requests", look))
            .child(figure(short(each), "tokens each", look))
            .child(figure(
                share(its.usage.cache_read, given),
                "from cache",
                look,
            ))
            .children(failed)
            .child(design::chevron(&look.ladder, &look.theme).flex_none());
        Some(row)
    }

    fn worked_at(&self, agent: u64, look: &Look, cx: &mut Context<State>) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let rows = div().flex().flex_col();
        if let Some(refusal) = self.pieces.failed() {
            let again =
                cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.read_pieces(cx));
            let said = design::sentence(refusal);
            return rows.child(design::refused("stats-pieces", said, ladder, theme, again));
        }
        let of_it = |pieces: &&Pieces| pieces.agent == agent;
        let Some(pieces) = self.pieces.ready().filter(of_it) else {
            return rows.child(super::placeholders::words(
                "stats-pieces-loading".to_owned(),
                theme,
                ladder,
            ));
        };
        let more = (pieces.left > 0).then(|| {
            let press =
                cx.listener(|stats: &mut State, _: &ClickEvent, _, cx| stats.shows_more(cx));
            let said = format!("{} more", design::grouped(pieces.left as u64));
            let line = div()
                .id("stats-pieces-more")
                .flex()
                .items_center()
                .gap(space::XS)
                .pl(rem(26.))
                .min_h(ladder.hit)
                .cursor_pointer()
                .child(worded(sizes.now, theme.muted, said).font_weight(FontWeight::MEDIUM))
                .child(design::fold_mark(false, ladder.icon_row));
            design::pressed_row(line, ladder)
                .role(Role::Button)
                .focusable()
                .on_click(press)
        });
        let named = pieces.named.iter();
        let named: Vec<_> = named.map(|its| piece(its, pieces.unit, look, cx)).collect();
        rows.children(named).children(more)
    }

    fn unfolded(&self, agent: u64, look: &Look, cx: &mut Context<State>) -> Stateful<Div> {
        let is_told_of = self.pieces.ready().is_none_or(|pieces| {
            let whole = self.shown().map(|used| used.span);
            let is_told = Some(pieces.span) == self.picked().or(whole);
            pieces.agent != agent || (is_told && pieces.unit == self.unit())
        });
        let figures = self.figures(agent, look, cx);
        let within = div()
            .id("told-of")
            .flex()
            .flex_col()
            .opacity(if is_told_of { 1. } else { OF_OTHER_HOURS })
            .motion(design::changes())
            .children(figures)
            .child(self.worked_at(agent, look, cx));
        div()
            .id("stats-unfolded")
            .w_full()
            .flex()
            .flex_col()
            .pl(rem(look.sizes.side + 12.) + look.sizes.face)
            .pr(rem(look.sizes.side))
            .pb(space::SM)
            .motion(design::folds())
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
        let opened = self.opened();
        let nothing = each.is_empty().then(|| {
            worded(look.sizes.now, look.theme.muted, "No tokens were used").px(rem(look.sizes.side))
        });
        let mut rows = div().flex().flex_col().children(nothing);
        for (agent, sum) in ranked(each, unit) {
            let known = self.read.agents.get(&agent);
            let part = sum.much(unit) as f64 / all.max(1) as f64;
            let its = of_each.remove(&agent).unwrap_or_default();
            let is_open = opened == Some(agent);
            let line = Line {
                agent,
                name: self.name(agent),
                wearer: known.map(|(_, wearer)| wearer.clone()),
                amount: told(&sum, unit),
                part,
                share: share(sum.much(unit), all),
                is_little: part < 0.01,
                hours: Hours::of(its.into_iter(), used.span, picked),
                is_open,
            };
            rows = rows.child(line.drawn(look, cx));
            if is_open {
                rows = rows.child(self.unfolded(agent, look, cx));
            }
        }
        let head = section_head("agents", "By agent".to_owned(), self.when(), look);
        Some(div().flex().flex_col().child(head).child(rows))
    }

    pub(super) fn when(&self) -> Option<String> {
        let (used, picked) = (self.shown()?, self.picked()?);
        Some(when(picked, used.range, used.span.to - HOUR))
    }

    pub(super) fn by_model(&self, look: &Look) -> Option<Div> {
        let Look { sizes, theme, .. } = look;
        let used = self.shown()?;
        let unit = self.unit();
        let hours = self.picked().unwrap_or(used.span);
        let each = sums(&used.rows, hours, self.prices(), |row| {
            (row.provider.clone(), row.model.clone())
        });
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
                    true => "A model with no name".to_owned(),
                    false => self.model(provider.as_deref(), &model),
                };
                let titled = div()
                    .flex()
                    .items_baseline()
                    .gap(rem(12.))
                    .child(
                        worded(sizes.title, ink, named)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(match unit == Unit::Dollars && sum.has_no_price() {
                        true => {
                            let said = format!("No price set, {}", told(&sum, unit));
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
        let head = section_head("models", "By model".to_owned(), self.when(), look);
        let rows: Vec<_> = rows.collect();
        Some(div().flex().flex_col().child(head).children(rows))
    }

    /// One price cut by what it went to, where there is one.
    pub(super) fn paid_for(&self, look: &Look) -> Option<Div> {
        let Look { sizes, theme, .. } = look;
        let used = self.shown()?;
        if self.unit() != Unit::Dollars {
            return None;
        }
        let hours = self.picked().unwrap_or(used.span);
        let cost = whole(&used.rows, hours, self.prices()).cost;
        let parts = [
            ("Writing to the cache", cost.cache_write),
            ("Reading from the cache", cost.cache_read),
            ("Thinking and writing", cost.output),
            ("New input", cost.input),
        ];
        let all = cost.all();
        let inked = |deep: f32| theme.surface_raised.blend(theme.agent.opacity(deep));
        let each = || parts.into_iter().zip(PARTS_DEEP);
        let cut = each().map(|((said, much), deep)| {
            div()
                .id(said)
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
        let rows = each().map(|((said, much), deep)| {
            div()
                .flex()
                .items_center()
                .gap(rem(10.))
                .py(rem(4.))
                .child(div().flex_none().size(rem(12.)).bg(inked(deep)))
                .child(
                    worded(sizes.now, theme.foreground, said)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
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
        let said = "What the price is for".to_owned();
        let shown = div()
            .flex()
            .flex_col()
            .px(rem(sizes.side))
            .child(cut)
            .children(rows);
        let head = section_head("price", said, self.when(), look);
        Some(div().flex().flex_col().child(head).child(shown))
    }

    fn charged(&self, row: &ModelPrice, look: &Look, cx: &Context<State>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
        } = look;
        let source = row.source.clone();
        let is_a_link = source.starts_with("https://");
        let at = source.trim_start_matches("https://");
        let at = at.split('/').next().unwrap_or(at).to_owned();
        let words = format!(
            "{} in, {} out, {} read from the cache, {} written to it",
            price(row.price.input),
            price(row.price.output),
            price(row.price.cache_read),
            price(row.price.cache_write),
        );
        let said = div()
            .id(format!(
                "stats-price-{}-{}-{}",
                row.provider, row.model, row.from
            ))
            .flex()
            .flex_col()
            .py(space::XS)
            .child(
                worded(
                    sizes.now,
                    theme.foreground,
                    self.model(Some(&row.provider), &row.model),
                )
                .font_weight(FontWeight::MEDIUM),
            )
            .child(worded(sizes.now, theme.muted, words))
            .child(worded(sizes.small, theme.faint, at));
        match is_a_link {
            false => said,
            true => design::pressed_row(said, ladder)
                .role(Role::Link)
                .aria_label(source.clone())
                .cursor_pointer()
                .focusable()
                .on_click(cx.listener(move |_: &mut State, _: &ClickEvent, _, cx| {
                    cx.host().open_link(&source);
                })),
        }
    }

    pub(super) fn about_the_price(&self, look: &Look, cx: &mut Context<State>) -> Option<Div> {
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
            .cursor_pointer()
            .child(
                worded(
                    sizes.now,
                    theme.foreground,
                    format!("Prices as of {}", design::day(oldest)),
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
            let for_what = worded(sizes.now, theme.muted, "For a million tokens:");
            let rows: Vec<_> = prices
                .iter()
                .map(|row| self.charged(row, look, cx))
                .collect();
            div().flex().flex_col().child(for_what).children(rows)
        });
        let said = "This is what the API would charge at its public prices. \
                    An account on a subscription isn’t charged this.";
        Some(
            div()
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
        let said = [100, 80, 130, 187].map(|now| against(now, 100));
        assert_eq!(
            said,
            ["About", "20% less than", "30% more than", "1.9 times"]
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
            span,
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
            week,
            Some(day),
        );
        assert_eq!((hours.high.len(), &hours.high[..2]), (25, &[9, 18][..]));
        assert_eq!(hours.told, Some((4, 7)));
    }
}

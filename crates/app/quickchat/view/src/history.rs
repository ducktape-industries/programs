//! The reader's quickchats as the program's own screen lists them: the newest first, under the day
//! each was opened. This device alone looks through what was said, even in older talks in the clear.
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use conversation::document;
use messaging_trait::Block;

mod search;
use search::matching;
use serde::{Deserialize, Serialize};
use view::design::{Face, Ladder, Nav, Type, space};
use view::prelude::*;
use view::{Div, FontWeight, Paged, Rems, Stateful};

use crate::{Quickchats, Shown, listed, words};

const SEARCH: &str = "quickchat-search";
const WIDE: Rems = design::rem(776.);
const FROM_THE_TOP: Rems = design::rem(28.);
const ROW: Rems = design::rem(44.);
const ROW_UNDER_A_FINGER: Rems = design::rem(64.);
const NAME: Rems = design::rem(72.);
const TIME: Rems = design::rem(72.);
const DAY: u64 = 86_400_000;

type Cursor = Option<Vec<u8>>;

/// A quickchat, the time it stands under, and the message in it that says what was sought.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    shown: Shown,
    time: u64,
    said: Option<Vec<Block>>,
}

/// A page also tells which talks to look through again when a key arrives, whether or not
/// the device could already read something that matched in them.
#[derive(Clone, Debug, PartialEq)]
enum Read {
    Talk(Entry),
    UnderKey(u64, BTreeSet<u32>),
}

impl Read {
    fn entry(&self) -> Option<&Entry> {
        match self {
            Self::Talk(entry) => Some(entry),
            Self::UnderKey(..) => None,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct History {
    search: TextField,
    /// What the entries were asked for, in the words of the search; empty for all of them.
    #[serde(skip)]
    sought: String,
    #[serde(skip)]
    entries: Option<Paged<Read, Quickchats>>,
    #[serde(skip)]
    walked: Option<u64>,
    #[serde(skip)]
    scroll: UniformListScrollHandle,
}

impl History {
    fn typed(&self) -> String {
        ::words::search_terms(&self.search.text()).join(" ")
    }

    pub(crate) fn follows(&mut self, (left, goes_on): (u64, u64)) {
        if self.walked == Some(left) {
            self.walked = Some(goes_on);
        }
    }

    pub(crate) fn shown(&self, quickchat: u64) -> Option<Shown> {
        let entries = self.entries.as_ref()?.rows();
        let mut read = entries.iter().filter_map(Read::entry);
        let entry = read.find(|entry| entry.shown.id == quickchat)?;
        Some(entry.shown.clone())
    }

    fn shut(&self) -> impl Iterator<Item = (u64, &BTreeSet<u32>)> {
        let read = self.entries.iter().flat_map(|entries| entries.rows());
        read.filter_map(|read| match read {
            Read::UnderKey(id, versions) => Some((*id, versions)),
            Read::Talk(Entry { shown, .. }) if !shown.shut.is_empty() => {
                Some((shown.id, &shown.shut))
            }
            Read::Talk(_) => None,
        })
    }
}

/// The history as it is drawn: a line for each day, and under it its talks.
#[derive(Default)]
struct Laid {
    lines: Vec<Line>,
    /// Each talk's line, in the order the arrows walk them.
    talks: Vec<(u64, usize)>,
}

enum Line {
    Day(String),
    Talk {
        nth: usize,
        row: usize,
        entry: Entry,
    },
    Coming {
        row: usize,
    },
}

impl Laid {
    fn of(entries: &[Read], goes_on: bool, day_of: impl Fn(u64) -> String) -> Self {
        let mut laid = Laid::default();
        let (mut under, mut met) = (None, BTreeSet::new());
        for (row, read) in entries.iter().enumerate() {
            let Some(entry) = read.entry() else { continue };
            if !met.insert(entry.shown.id) {
                continue;
            }
            let day = day_of(entry.time);
            if under.as_ref() != Some(&day) {
                laid.lines.push(Line::Day(day.clone()));
                under = Some(day);
            }
            let nth = laid.talks.len();
            laid.talks.push((entry.shown.id, laid.lines.len()));
            laid.lines.push(Line::Talk {
                nth,
                row,
                entry: entry.clone(),
            });
        }
        if goes_on {
            let row = entries.len();
            laid.lines.push(Line::Coming { row });
        }
        laid
    }

    /// The rows read that these lines show, the one on its way among them.
    fn rows(&self, lines: &Range<usize>) -> Option<Range<usize>> {
        let lines = self.lines.get(lines.clone())?.iter();
        let rows = lines.filter_map(|line| match line {
            Line::Day(_) => None,
            Line::Talk { row, .. } | Line::Coming { row } => Some(*row),
        });
        let (first, last) = (rows.clone().min()?, rows.max()?);
        Some(first..last + 1)
    }
}

impl Quickchats {
    /// Reads them for whoever reads here, with nothing of another reader's before.
    pub(crate) fn read_history(&mut self, cx: &mut Context<Self>) {
        self.history.entries = None;
        self.history.sought = self.history.typed();
        self.ask_for_the_entries(None, cx);
    }

    pub(crate) fn follow_the_search(&mut self, cx: &mut Context<Self>) {
        let typed = self.history.typed();
        if self.history.sought == typed {
            return;
        }
        self.history.sought = typed;
        self.history.walked = None;
        (self.history.scroll).scroll_to_item(0, ScrollStrategy::Top);
        let last = self.history.entries.take();
        self.ask_for_the_entries(last, cx);
    }

    fn ask_for_the_entries(&mut self, last: Option<Paged<Read, Self>>, cx: &mut Context<Self>) {
        let Some(account) = self.account.filter(|_| self.keeps_a_history()) else {
            return;
        };
        let sought = self.history.sought.clone();
        let program = self.runs_as.clone();
        let page = move |reading: &Reading, after: Cursor| {
            let (host, sought, program) = (reading.host(), sought.clone(), program.clone());
            async move {
                match sought.is_empty() {
                    true => opened_by(&host, (account, &program), after).await,
                    false => found(&host, (account, &program), &sought, after).await,
                }
            }
        };
        let entries = Paged::new(page, |view: &mut Self| view.history.entries.as_mut(), cx);
        self.history.entries = Some(entries.after(last).on_moved(Self::follow_history_keys));
    }

    fn follow_history_keys(&mut self, cx: &mut Context<Self>) {
        for (id, versions) in self.history.shut() {
            let at = quickchat_contract::resource(&self.runs_as, id);
            self.history_keys.wait(
                &at,
                versions,
                |view| &mut view.history_keys,
                Self::key_here,
                cx,
            );
        }
    }

    pub(crate) fn key_here(&mut self, cx: &mut Context<Self>) {
        if self.opened.is_some() {
            self.reread(cx);
        }
        if let Some(entries) = self.history.entries.as_mut() {
            entries.reread(cx);
        }
    }

    fn walk_to(&mut self, (quickchat, line): (u64, usize), cx: &mut Context<Self>) {
        self.history.walked = Some(quickchat);
        (self.history.scroll).scroll_to_item(line, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Where a circle stands over this screen the talk opens in it, else here.
    fn open_listed(&mut self, quickchat: u64, cx: &mut Context<Self>) {
        self.history.walked = Some(quickchat);
        let link = self.link_to(quickchat).filter(|_| self.has_a_circle());
        match link {
            Some(link) => cx.host().open_link(&link),
            None => self.open(Some(quickchat), cx),
        }
        cx.notify();
    }

    pub(crate) fn history_page(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search = self.nobody().is_none().then(|| {
            let search = Input::new(SEARCH, &self.history.search, say!(search_what_was_said))
                .placeholder(say!(search_what_was_said));
            let search = design::field(search, ladder, theme).lead("search");
            div().mx(space::SM).child(search)
        });
        let head = in_the_middle(div().w_full().children(search))
            .pt(match ladder.touch {
                true => space::BLOCK,
                false => FROM_THE_TOP,
            })
            .children(self.brings_the_circle_back(ladder, theme, cx));
        let asks_here = !self.has_a_circle() & self.nobody().is_none();
        let asks = asks_here.then(|| {
            let asks = self.asks_on_the_page(ladder, theme, cx);
            let asks = div().w_full().max_w(design::widths::DETAIL).child(asks);
            div()
                .id("quickchat-compose")
                .flex_none()
                .p(space::BLOCK)
                .flex()
                .justify_center()
                .border_t_1()
                .border_color(theme.border)
                .child(asks)
        });
        let nowhere = self
            .visits
            .led_nowhere(|view| &mut view.visits, ladder, theme, cx);
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(clear_of_the_bar(head, ladder))
            .children(nowhere)
            .child(self.entries(ladder, theme, cx))
            .children(asks);
        match ladder.touch {
            true => design::page("quickchats", say!(quickchats), Nav::Child, ladder, theme)
                .child(body)
                .into_any_element(),
            false => body.into_any_element(),
        }
    }

    fn brings_the_circle_back(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let is_hidden = self.has_a_circle() & self.circle.is_hidden;
        is_hidden.then(|| {
            let show = cx
                .listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.show_the_circle(cx));
            let show = design::button("quickchat-circle-show", say!(show_it), ladder, theme, show);
            div()
                .id("quickchat-circle-is-hidden")
                .w_full()
                .max_w(WIDE)
                .px(space::SM)
                .pt(space::MD)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(space::SM)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(say!(the_circle_is_hidden))
                .child(show.small())
        })
    }

    fn entries(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let reading = || {
            let rows = design::coming("quickchat-reading", say!(reading), ladder, theme);
            let rows = rows.rows(design::Lead::Face, design::placeholder::PAGE);
            clear_of_the_bar(in_the_middle(rows.build()), ladder).into_any_element()
        };
        let Some(entries) = &self.history.entries else {
            let nobody = self.nobody();
            let nobody = nobody.map(|nobody| {
                let what = say!(your_quickchats);
                let icon = "message-circle";
                nobody.screen("quickchat", icon, what, ladder, theme, cx)
            });
            return nobody.map_or_else(reading, IntoElement::into_any_element);
        };
        if let Some(refused) = entries.failed() {
            let again = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                if let Some(entries) = view.history.entries.as_mut() {
                    entries.reread(cx);
                }
            });
            let why = design::sentence(refused);
            let refused = design::refused("quickchat-list", why, ladder, theme, again);
            return refused.into_any_element();
        }
        if entries.is_loading() {
            return reading();
        }
        if !entries.goes_on() && !entries.rows().iter().any(|read| read.entry().is_some()) {
            let (title, detail) = match self.history.sought.is_empty() {
                true => (say!(no_quickchats_yet), say!(write_to_agent_to_start)),
                false => (say!(nothing_found), say!(no_quickchat_holds_these_words)),
            };
            let icon = "message-circle";
            return design::empty_state("no-quickchats", icon, title, detail, ladder, theme)
                .into_any_element();
        }
        let days = cx.timed(|now| (design::day(now), design::day(now.saturating_sub(DAY))));
        let day_of = move |time| match (design::day(time), &days) {
            (day, Some((today, _))) if day == *today => say!(today).to_owned(),
            (day, Some((_, yesterday))) if day == *yesterday => say!(yesterday).to_owned(),
            (day, _) => day,
        };
        let laid = Laid::of(entries.rows(), entries.goes_on(), day_of);
        self.listed(Rc::new(laid), entries.goes_on(), ladder, theme, cx)
    }

    fn listed(
        &self,
        laid: Rc<Laid>,
        goes_on: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (ladder, theme) = (*ladder, *theme);
        let walked = self.history.walked;
        let stands_on = |(id, _): &(u64, usize)| Some(*id) == walked;
        let active = laid.talks.iter().position(stands_on).unwrap_or(0);
        let (to_walk, to_press) = (laid.clone(), laid.clone());
        let list = design::composite("quickchat-rows", Role::ListBox, say!(quickchats))
            .active(active, laid.talks.len())
            .on_move(
                cx.processor(move |view: &mut Quickchats, nth: usize, _, cx| {
                    if let Some(talk) = to_walk.talks.get(nth) {
                        view.walk_to(*talk, cx);
                    }
                }),
            )
            .on_press(
                cx.listener(move |view: &mut Quickchats, press: &design::Press, _, cx| {
                    if let Some((quickchat, _)) = to_press.talks.get(press.index) {
                        view.open_listed(*quickchat, cx);
                    }
                }),
            );
        let items = list.items().goes_on(goes_on);
        let count = laid.lines.len();
        let rows = cx.processor(move |view: &mut Quickchats, lines: Range<usize>, _, _| {
            if let Some((entries, rows)) = view.history.entries.as_ref().zip(laid.rows(&lines)) {
                entries.show(rows);
            }
            let lines = laid.lines.get(lines).unwrap_or_default();
            let drawn = lines.iter().map(|line| match line {
                Line::Day(day) => day_line(day, &ladder, &theme).into_any_element(),
                Line::Talk { nth, entry, .. } => {
                    let row = view.entry(entry, &ladder, &theme);
                    let is_walked = walked == Some(entry.shown.id);
                    let row = row.when(is_walked, |row| row.bg(theme.hover));
                    let row = items.item(*nth, row, Role::ListBoxOption);
                    in_the_middle(row).into_any_element()
                }
                Line::Coming { .. } => {
                    let row = design::coming("reading", say!(reading), &ladder, &theme);
                    let row = row.names(design::Lead::Nothing, 1).build();
                    in_the_middle(row).h(height(&ladder)).into_any_element()
                }
            });
            drawn.collect::<Vec<_>>()
        });
        let rows = view::uniform_list("quickchat-list", count, rows)
            .track_scroll(&self.history.scroll)
            .flex_1()
            .min_h_0();
        design::focus_shown(list.build(), &theme, |style| style)
            .flex_1()
            .min_h_0()
            .pt(space::SM)
            .flex()
            .flex_col()
            .child(rows)
            .into_any_element()
    }

    fn entry(&self, entry: &Entry, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
        let Entry { shown, time, said } = entry;
        let title = self.title_of(shown);
        let (agent, time) = (self.agent_named(shown.agent), design::clock(*time));
        let quiet = |role: Type| div().text_type(role).text_color(theme.muted);
        let line = || quiet(ladder.secondary).truncate();
        let under = match (said, ladder.touch) {
            (Some(said), _) => {
                let said = document::one_line(said, self.accounts.names());
                let terms = ::words::search_terms(&self.history.sought);
                Some(line().child(::words::from_the_word_found(&said, &terms)))
            }
            (None, true) => {
                let by = agent.as_deref().map(|name| words::by_at(name, &time));
                Some(line().h(ladder.secondary.line_h()).children(by))
            }
            (None, false) => None,
        };
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().truncate().child(title.clone()))
            .children(under);
        let label = match agent.as_deref() {
            Some(name) => words::by(&title, name),
            None => title,
        };
        let aside = (!ladder.touch).then(|| {
            let agent = quiet(ladder.secondary)
                .truncate()
                .flex_none()
                .max_w(NAME)
                .children(agent);
            let time = quiet(ladder.secondary)
                .flex_none()
                .w(TIME)
                .flex()
                .justify_end()
                .child(time);
            [agent, time]
        });
        let face = Face::of(match ladder.touch {
            true => 32.,
            false => 26.,
        });
        let face = design::face(self.accounts.faces().of(shown.agent), face, theme);
        let row = div()
            .id(format!("quickchat-row-{}", shown.id))
            .w_full()
            .h(height(ladder))
            .px(space::SM)
            .flex()
            .items_center()
            .gap(space::LG)
            .border_t_1()
            .border_color(theme.border)
            .text_type(ladder.body)
            .aria_label(label)
            .aria_selected(self.history.walked == Some(shown.id))
            .child(face.flex_none())
            .child(words)
            .children(aside.into_iter().flatten());
        let hover = theme.hover;
        let row = design::pressed_row(row, ladder).hover(move |row| row.bg(hover));
        row.when_some(self.link_to(shown.id), |row, link| row.resource(link))
    }
}

fn height(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => ROW_UNDER_A_FINGER,
        false => ROW,
    }
}

/// What stands over the rows or in their place, in line with them: a list keeps its bar's room.
fn clear_of_the_bar(drawn: Div, ladder: &Ladder) -> Div {
    let room = design::bar_room(ladder.touch);
    div().flex_none().w_full().pr(room).child(drawn)
}

/// `line` as wide as the history is, in the middle of the page.
fn in_the_middle(line: impl IntoElement) -> Div {
    let line = div().w_full().max_w(WIDE).child(line);
    div()
        .flex_none()
        .w_full()
        .px(space::SM)
        .flex()
        .flex_col()
        .items_center()
        .child(line)
}

fn day_line(day: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let day = div()
        .h(height(ladder))
        .px(space::SM)
        .pb(space::SM)
        .flex()
        .items_end()
        .text_type(ladder.secondary)
        .font_weight(FontWeight::NORMAL)
        .text_color(theme.muted)
        .child(day.to_owned());
    in_the_middle(day)
}

async fn opened_by(
    host: &Host,
    (account, program): (u64, &str),
    after: Cursor,
) -> Result<(Vec<Read>, Cursor), Error> {
    let page = quickchat_contract::PageRequest { after, limit: None };
    let mine = host
        .query(quickchat_contract::ask::Mine { account, page })
        .await?;
    let (rows, next) = (mine.items, mine.next);
    let shown = listed::shown(host, program, &rows).await?;
    let entries = rows.iter().zip(shown).map(|(row, shown)| {
        Read::Talk(Entry {
            time: row.opened.time,
            shown,
            said: None,
        })
    });
    Ok((entries.collect(), next))
}

/// The same list while the reader searches: read on past pages with no matches.
async fn found(
    host: &Host,
    (account, program): (u64, &str),
    text: &str,
    mut after: Cursor,
) -> Result<(Vec<Read>, Cursor), Error> {
    let holds = matching(text);
    let mut read = Vec::new();
    loop {
        let page = quickchat_contract::PageRequest { after, limit: None };
        let mine = host
            .query(quickchat_contract::ask::Mine { account, page })
            .await?;
        let (rows, next) = (mine.items, mine.next);
        let found = listed::found_in(host, program, rows, &holds).await?;
        let mut hits = Vec::new();
        let mut messages = Vec::new();
        for (row, found) in found {
            if !found.missing.is_empty() {
                read.push(Read::UnderKey(row.id, found.missing));
            }
            if let Some(said) = found.newest {
                hits.push(row);
                messages.push(said);
            }
        }
        if hits.is_empty() {
            if next.is_none() {
                return Ok((read, None));
            }
            after = next;
            continue;
        }
        let shown = listed::shown(host, program, &hits).await?;
        let entries = hits.iter().zip(shown).zip(messages);
        read.extend(entries.map(|((row, shown), said)| {
            Read::Talk(Entry {
                time: row.opened.time,
                shown,
                said: Some(said),
            })
        }));
        return Ok((read, next));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, time: u64) -> Read {
        Read::Talk(Entry {
            shown: Shown {
                id,
                agent: 21,
                ..Shown::default()
            },
            time,
            said: None,
        })
    }

    fn named(laid: &Laid) -> Vec<String> {
        let lines = laid.lines.iter().map(|line| match line {
            Line::Day(day) => day.clone(),
            Line::Talk { entry, .. } => entry.shown.id.to_string(),
            Line::Coming { .. } => "more".to_owned(),
        });
        lines.collect()
    }

    fn laid(entries: &[Read], goes_on: bool) -> Laid {
        Laid::of(entries, goes_on, |time| format!("day {}", time / 10))
    }

    #[test]
    fn each_day_stands_once_over_its_quickchats() {
        let laid = laid(&[entry(9, 25), entry(7, 21), entry(4, 12)], true);
        assert_eq!(named(&laid), ["day 2", "9", "7", "day 1", "4", "more"]);
        assert_eq!(laid.talks, [(9, 1), (7, 2), (4, 4)]);
    }

    #[test]
    fn a_quickchat_found_again_on_a_later_page_is_not_listed_again() {
        let laid = laid(&[entry(9, 25), entry(7, 21), entry(9, 12)], false);
        assert_eq!(named(&laid), ["day 2", "9", "7"]);
    }

    #[test]
    fn the_lines_on_screen_name_the_rows_they_were_drawn_from() {
        let laid = laid(&[entry(9, 25), entry(9, 21), entry(4, 12)], true);
        assert_eq!(named(&laid), ["day 2", "9", "day 1", "4", "more"]);
        assert_eq!(laid.rows(&(0..2)), Some(0..1));
        assert_eq!(laid.rows(&(2..4)), Some(2..3));
        assert_eq!(laid.rows(&(3..5)), Some(2..4));
        assert_eq!(laid.rows(&(0..1)), None);
        assert_eq!(laid.rows(&(0..9)), None);
    }
}

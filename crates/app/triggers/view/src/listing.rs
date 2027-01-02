//! The complete list and its local search, folds, and keyed viewport. Checked times are read only
//! for the visible rows, independently of the list.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use metrics_contract::Figure;
use serde::{Deserialize, Serialize};
use triggers_contract::{Line, TriggerId, ask};
use view::Each;
use view::accounts::Accounts;
use view::design::wanted::Wanted;
use view::prelude::*;

use crate::{Triggers, words};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum By {
    #[default]
    Status,
    Group,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) enum Status {
    Alert,
    Stopped,
    Watching,
}

impl Status {
    pub(crate) fn of(line: &Line) -> Self {
        match (&line.met, &line.stopped) {
            (Some(_), _) => Self::Alert,
            (None, Some(_)) => Self::Stopped,
            (None, None) => Self::Watching,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Alert => say!(alerts),
            Self::Stopped => say!(not_checking),
            Self::Watching => say!(watching),
        }
    }

    pub(crate) fn since(line: &Line) -> Option<u64> {
        if let Some(met) = line.met {
            return Some(met.since);
        }
        line.stopped
            .as_ref()
            .map(|stopped| stopped.judged)
            .filter(|judged| *judged > line.set)
    }

    pub(crate) fn recipient(line: &Line) -> Option<u64> {
        line.met
            .map(|met| met.holder)
            .or_else(|| line.wake.first().copied())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) enum Section {
    Status(Status),
    Group(Option<String>),
}

impl Section {
    fn of(by: By, line: &Line) -> Self {
        match by {
            By::Status => Self::Status(Status::of(line)),
            By::Group => Self::Group(line.group.clone()),
        }
    }

    pub(crate) fn title(&self) -> &str {
        match self {
            Self::Status(status) => status.title(),
            Self::Group(Some(group)) => group,
            Self::Group(None) => say!(ungrouped),
        }
    }

    fn starts_open(&self) -> bool {
        !matches!(self, Self::Group(Some(_)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Head(Section),
    Row(TriggerId),
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Arrangement {
    pub(crate) by: By,
    turned: BTreeSet<Section>,
}

#[derive(Default)]
pub(crate) struct Counts {
    pub(crate) all: usize,
    pub(crate) alerts: usize,
    pub(crate) stopped: usize,
}

impl Counts {
    fn count(&mut self, status: Status) {
        self.all += 1;
        self.alerts += usize::from(status == Status::Alert);
        self.stopped += usize::from(status == Status::Stopped);
    }
}

#[derive(Default)]
pub(crate) struct Group {
    pub(crate) all: usize,
    pub(crate) found: Counts,
    rows: Vec<TriggerId>,
}

#[derive(PartialEq)]
pub(crate) struct Read {
    pub(crate) lines: BTreeMap<TriggerId, Line>,
    pub(crate) figures: BTreeMap<String, Figure>,
}

pub(crate) struct Listing {
    pub(crate) read: Reread<Read>,
    pub(crate) sought: TextField,
    pub(crate) drawn: ListState,
    pub(crate) keys: Vec<Key>,
    pub(crate) groups: BTreeMap<Section, Group>,
    pub(crate) found: Counts,
    pub(crate) active: usize,
    sought_words: String,
    laid_by: Option<By>,
    pub(crate) checked: Each<TriggerId, (TriggerId, Option<u64>)>,
    turned_while_searching: BTreeSet<Section>,
    seen: Range<usize>,
    shows_checked: bool,
    checked_visibility: Wanted<Option<bool>>,
}

impl Default for Listing {
    fn default() -> Self {
        Self {
            read: Reread::default(),
            sought: TextField::default(),
            drawn: ListState::new(0, ListAlignment::Top, px(0.)),
            keys: Vec::new(),
            groups: BTreeMap::new(),
            found: Counts::default(),
            active: 0,
            sought_words: String::new(),
            laid_by: None,
            checked: Each::default(),
            turned_while_searching: BTreeSet::new(),
            seen: 0..0,
            shows_checked: false,
            checked_visibility: Wanted::default(),
        }
    }
}

impl Listing {
    pub(crate) fn searching(&self) -> bool {
        !self.sought_words.is_empty()
    }

    pub(crate) fn expanded(&self, arrangement: &Arrangement, section: &Section) -> bool {
        match self.searching() {
            true => !self.turned_while_searching.contains(section),
            false => section.starts_open() ^ arrangement.turned.contains(section),
        }
    }

    pub(crate) fn all_open(&self, arrangement: &Arrangement) -> bool {
        self.groups
            .keys()
            .filter(|section| self.groups[*section].found.all > 0)
            .any(|section| self.expanded(arrangement, section))
    }

    fn fold(&mut self, arrangement: &mut Arrangement, section: Section) {
        let turned = match self.searching() {
            true => &mut self.turned_while_searching,
            false => &mut arrangement.turned,
        };
        if !turned.remove(&section) {
            turned.insert(section);
        }
    }

    fn lay(&mut self, arrangement: &Arrangement, accounts: &Accounts) {
        let Some(read) = self.read.ready() else {
            return;
        };
        let sought = self.sought.text().trim().to_lowercase();
        // Another search or grouping is another list, which is read from its top. Anything else
        // that changes the rows leaves their reader where they were.
        let is_another_list = self.sought_words != sought || self.laid_by != Some(arrangement.by);
        self.laid_by = Some(arrangement.by);
        if self.sought_words != sought {
            self.turned_while_searching.clear();
            self.sought_words = sought;
        }
        (self.groups, self.found) = sections(read, arrangement.by, &self.sought_words, accounts);
        let mut groups: Vec<_> = self
            .groups
            .iter()
            .filter(|(_, group)| group.found.all > 0)
            .collect();
        if arrangement.by == By::Group {
            groups.sort_by(|(left, a), (right, b)| {
                order(&a.found)
                    .cmp(&order(&b.found))
                    .then_with(|| left.starts_open().cmp(&right.starts_open()))
                    .then_with(|| left.cmp(right))
            });
        }
        let mut keys = Vec::new();
        for (section, group) in groups {
            keys.push(Key::Head(section.clone()));
            let expanded = self.expanded(arrangement, section);
            if expanded {
                keys.extend(group.rows.iter().copied().map(Key::Row));
            }
        }
        if self.keys == keys {
            return;
        }
        let active = self.keys.get(self.active);
        self.active = active
            .and_then(|active| keys.iter().position(|key| key == active))
            .unwrap_or_else(|| self.active.min(keys.len().saturating_sub(1)));
        match is_another_list {
            true => self.drawn.reset(keys.len()),
            false => self.drawn.follow_from_top(&self.keys, &keys),
        }
        self.keys = keys;
    }
}

fn order(count: &Counts) -> (u8, Reverse<usize>) {
    let tier = match (count.alerts, count.stopped) {
        (1.., _) => 0,
        (0, 1..) => 1,
        (0, 0) => 2,
    };
    (tier, Reverse(count.all))
}

fn sections(
    read: &Read,
    by: By,
    sought: &str,
    accounts: &Accounts,
) -> (BTreeMap<Section, Group>, Counts) {
    let mut sections = BTreeMap::<_, Group>::new();
    let mut found = Counts::default();
    for line in read.lines.values() {
        let section = Section::of(by, line);
        let group = sections.entry(section).or_default();
        group.all += 1;
        if !matches_if_sought(line, &read.figures, sought, accounts) {
            continue;
        }
        let status = Status::of(line);
        group.found.count(status);
        found.count(status);
        group.rows.push(line.trigger);
    }
    for group in sections.values_mut() {
        group.rows.sort_by_cached_key(|id| {
            let line = &read.lines[id];
            (
                Status::of(line),
                Reverse(Status::since(line)),
                line.words.to_lowercase(),
                *id,
            )
        });
    }
    (sections, found)
}

fn matches_if_sought(
    line: &Line,
    figures: &BTreeMap<String, Figure>,
    sought: &str,
    accounts: &Accounts,
) -> bool {
    if sought.is_empty() {
        return true;
    }
    let number = line.trigger.to_string();
    let number = format!("#{number}");
    let mut said = vec![
        line.words.as_str(),
        number.as_str(),
        line.group.as_deref().unwrap_or(say!(ungrouped)),
    ];
    for id in figure_ids(line) {
        said.push(id);
        if let Some(figure) = figures.get(id) {
            said.push(words::title(figure));
        }
    }
    let named = line
        .wake
        .iter()
        .copied()
        .chain(line.met.map(|met| met.holder));
    let named: Vec<_> = named
        .map(|id| words::account(id, accounts.faces().name(id)))
        .collect();
    said.extend(named.iter().map(String::as_str));
    let said = said.join(" ").to_lowercase();
    sought.split_whitespace().all(|word| said.contains(word))
}

fn figure_ids(line: &Line) -> impl Iterator<Item = &str> {
    line.when.iter().flat_map(|part| {
        let whole = match part.is.than() {
            triggers_contract::Than::ShareOf { figure, .. } => Some(figure.as_str()),
            _ => None,
        };
        std::iter::once(part.figure.as_str()).chain(whole)
    })
}

async fn read(host: Host) -> Result<Read, Error> {
    let lines = host
        .query_all_by(crate::PAGE, |page| ask::Listed { page })
        .await?;
    let lines = lines
        .into_iter()
        .map(|row| {
            let line = row
                .read()
                .ok_or_else(|| view::host::malformed(say!(a_trigger_did_not_read).to_owned()))?;
            Ok((line.trigger, line))
        })
        .collect::<Result<BTreeMap<_, _>, Error>>()?;
    let ids: BTreeSet<_> = lines.values().flat_map(figure_ids).collect();
    let figures = futures::future::try_join_all(ids.into_iter().map(|id| {
        let figure = host.query(metrics_contract::ask::Figure {
            figure: id.to_owned(),
        });
        async move {
            figure
                .await?
                .map(|figure| {
                    figure.read().ok_or_else(|| {
                        view::host::malformed(say!(a_figure_did_not_read).to_owned())
                    })
                })
                .transpose()
        }
    }))
    .await?
    .into_iter()
    .flatten()
    .map(|figure| (figure.figure.clone(), figure))
    .collect();
    Ok(Read { lines, figures })
}

impl Triggers {
    pub(crate) fn follows_list(&mut self, cx: &mut Context<Self>) {
        let seen = cx.listener(|view: &mut Self, event: &ListScrollEvent, _, cx| {
            view.list.seen = event.visible_range.clone();
            view.follow_checked(cx);
        });
        self.list.drawn.set_scroll_handler(seen);
        cx.heed(&self.list.checked_visibility, |view, show, cx| {
            if let Some(show) = show {
                view.show_checked(show, cx);
            }
        })
        .detach();
        self.read_list(cx);
    }

    pub(crate) fn read_list(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.list.read,
            |_, reading| read(reading.host()),
            Self::read_list,
            Self::lay_list,
        );
    }

    pub(crate) fn lay_list(&mut self, cx: &mut Context<Self>) {
        self.list.lay(&self.arrangement, &self.accounts);
        self.follow_checked(cx);
        cx.notify();
    }

    pub(crate) fn list_accounts_changed(&mut self, cx: &mut Context<Self>) {
        if self.list.searching() {
            self.lay_list(cx);
        }
    }

    pub(crate) fn note_checked(&self, show: bool) {
        self.list.checked_visibility.note(|noted| {
            if noted.unwrap_or(self.list.shows_checked) == show {
                return false;
            }
            *noted = Some(show);
            true
        });
    }

    fn show_checked(&mut self, show: bool, cx: &mut Context<Self>) {
        if self.list.shows_checked != show {
            self.list.shows_checked = show;
            self.follow_checked(cx);
        }
    }

    fn follow_checked(&mut self, cx: &mut Context<Self>) {
        let list = &mut self.list;
        let lines = list.read.ready().map(|read| &read.lines);
        let keys: BTreeSet<_> = list
            .keys
            .iter()
            .skip(list.seen.start)
            .take(list.seen.len())
            .filter_map(|key| match key {
                Key::Row(id) if list.shows_checked => lines?
                    .get(id)
                    .filter(|line| line.stopped.is_none())
                    .map(|_| *id),
                _ => None,
            })
            .collect();
        list.checked.follow(
            &keys,
            32,
            cx,
            |triggers| ask::Judged { triggers },
            |view| &mut view.list.checked,
        );
    }

    pub(crate) fn press_list(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(key) = self.list.keys.get(at).cloned() else {
            return;
        };
        self.list.active = at;
        match key {
            Key::Head(section) => {
                self.list.fold(&mut self.arrangement, section);
                self.lay_list(cx);
            }
            Key::Row(id) => self.go(crate::Route::Trigger(id), cx),
        }
    }

    pub(crate) fn fold_list(&mut self, cx: &mut Context<Self>) {
        let opens = !self.list.all_open(&self.arrangement);
        let turns: Vec<_> = self
            .list
            .groups
            .iter()
            .filter(|(section, group)| {
                (group.found.all > 0) & (self.list.expanded(&self.arrangement, section) != opens)
            })
            .map(|(section, _)| section.clone())
            .collect();
        for section in turns {
            self.list.fold(&mut self.arrangement, section);
        }
        self.lay_list(cx);
    }
}

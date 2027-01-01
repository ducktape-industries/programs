//! What an empty tab shows, in a pane of its own: a field that finds anything by its name (`find.rs`),
//! then what this device had in front last (`lately.rs`) and shows in no pane now, then the apps, those
//! in use first and the rest folded under one line. Whatever it is stands as a row, its icon and its name.
//! The field keeps the keys and the first of them is picked, so Enter alone opens what was left last.
//! What is picked opens in this tab.
//! How much stands beside each other goes by the pane's own size (`Fits`), never the window's.
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::design::{self, Items, Ladder, placeholder, space};
use view::methods::{ChainHeads, HostShow, Place as HostPlace, SlotRow};
use view::prelude::*;
use view::stamped::Stamped;
use view::wire::KeyClaim;
use view::wire::keyboard::{Key, Named};
use view::{Div, FontWeight, HighlightStyle, Rems, Stateful, StyledText};

use crate::apps::glyph;
use crate::find::{Ends, Find, MISSED, Opens, Row, SEARCHING};
use crate::glances::ink;
use crate::lately::{Lately, Left};
use crate::model::names_an_app;
use crate::phone::on_the_window;
use crate::settled::Step;
use crate::titles::worded;
use crate::{Sidebar, shape};

/// The page of this view an empty tab shows, as the manifest names it (`View::SPOTS`).
pub(crate) const ROUTE: &str = "new-tab";

const FIELD: &str = "new-tab-field";
const CHOICES: &str = "new-tab-choices";
const ALL_APPS_ID: &str = "new-tab-all-apps";
const NEW_TAB: Words = crate::sentences::new_tab;
const OPENS: Words = crate::sentences::open_app_room_page_task;
const LATELY: Words = crate::sentences::opened_lately;
const APPS: Words = crate::sentences::apps;
const ALL_APPS: Words = crate::sentences::all_apps;

const EDGE: f32 = 16.;
const COLUMN: f32 = 560.;
const LEAST_APP: f32 = 140.;
const LEAST_BESIDE_ANOTHER: f32 = 345.;
const LEAST_WITH_ITS_APP: f32 = 400.;
const LEAST_IN_A_COLUMN: usize = 3;

const FIELD_TALL: Rems = design::rem(44.);
const FIELD_SIDE: Rems = design::rem(14.);
const FIELD_ICON: Rems = design::rem(17.);
const ROW_TALL: Rems = design::rem(38.);
const ROW_ICON: Rems = design::rem(16.);
const AGE: Rems = design::rem(40.);
const SECTION: Rems = design::rem(26.);
const SECTION_HEAD: Rems = design::rem(28.);
const TITLE_LINES: usize = 2;
const UNDER_A_MINUTE: u64 = 60_000;

/// What an empty tab alone keeps: whether it was just opened and its line has yet to get the keys, whether
/// the rest of the apps are unfolded, which choice is picked (the first where that one is gone), and what
/// was in front last, none until this device's store said so.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct NewTab {
    is_just_opened: bool,
    unfolded: bool,
    picked: Option<String>,
    lately: Stamped<Option<Lately>>,
    #[serde(skip)]
    reading: Option<Task<()>>,
    #[serde(skip)]
    heads: Option<Task<()>>,
}

impl NewTab {
    pub(crate) fn begun_again(self) -> Self {
        Self {
            is_just_opened: self.is_just_opened,
            unfolded: self.unfolded,
            ..Self::default()
        }
    }
}

/// How much a pane of some size holds: apps to a line and how many lines of them before the rest is
/// unfolded, how far down what was left lately goes and whether it goes on in a second column, and
/// whether a row has room for the name of its app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fits {
    across: usize,
    deep: usize,
    down: usize,
    goes_on_beside: bool,
    names_the_app: bool,
    is_short: bool,
}

impl Fits {
    /// Of a pane measured in the smallest text's pixels. Past `COLUMN` the page takes a third of what is
    /// left and each side another, which is how `in_the_middle` lays it out.
    fn of(width: f32, height: f32) -> Self {
        let room = width - 2. * EDGE;
        let page = room.min(COLUMN) + (room - COLUMN).max(0.) / 3.;
        let held = |least: f32| ((page / least) as usize).max(1);
        let goes_on_beside = held(LEAST_BESIDE_ANOTHER) > 1;
        // where what was left stands in two columns, each is over whole columns of apps
        let across = match goes_on_beside {
            true => held(LEAST_APP) / 2 * 2,
            false => held(LEAST_APP),
        };
        // a pane with fewer to a line has more lines of them
        let (down, deep, apps) = match height {
            ..560.0 => (3, 2, 6),
            560.0..1000.0 => (5, 3, 12),
            _ => (7, 3, 12),
        };
        Self {
            across,
            deep: deep.max(apps / across),
            down,
            goes_on_beside,
            names_the_app: page >= LEAST_WITH_ITS_APP,
            is_short: height < 560.,
        }
    }

    fn now(cx: &App) -> Self {
        let scale = f32::from(cx.rem_size()) / design::ROOT as f32;
        cx.measure(move |size| {
            Self::of(
                f32::from(size.width) / scale,
                f32::from(size.height) / scale,
            )
        })
    }

    /// Of `kept` things left lately, how many stand and in how many columns: as far down in the second
    /// as in the first, or there is none.
    fn lately(&self, kept: usize) -> (usize, usize) {
        let beside = (kept / 2).min(self.down);
        match self.goes_on_beside & (beside >= LEAST_IN_A_COLUMN) {
            true => (beside * 2, 2),
            false => (kept.min(self.down), 1),
        }
    }

    /// Of `apps`, how many stand before the rest is unfolded: whole lines, no more of them than the `used`
    /// ones begin, or one line of all there are. Where none is they are all alike, and fill what fits.
    fn apps(&self, apps: usize, used: usize) -> usize {
        let begun = match used {
            0 => self.deep,
            used => used.div_ceil(self.across).min(self.deep),
        };
        match (apps / self.across).min(begun) {
            0 => apps,
            lines => lines * self.across,
        }
    }
}

/// What a press on a choice does, or Enter while it is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Does {
    Opens(Opens),
    Unfolds,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Choice {
    id: String,
    does: Does,
}

/// The choices in the order they are read, and by their place there the lines they stand in, which the
/// arrows walk.
struct Walk {
    choices: Rc<[Choice]>,
    lines: Vec<Line>,
}

/// The choices beside each other in `across` columns: fewer than that in a line the last ones don't reach.
struct Line {
    places: Vec<usize>,
    across: usize,
}

/// What stands under the field: what may be opened while nothing is typed, or what was found.
enum Shows<'a> {
    Blank(Blank<'a>),
    Found {
        called: Vec<Row>,
        beneath: Vec<(&'a String, Vec<Row>)>,
        ends: Option<Ends>,
    },
}

struct Blank<'a> {
    lately: Vec<Left>,
    beside: usize,
    apps: Vec<&'a SlotRow>,
    rest: Vec<&'a SlotRow>,
    unfolded: bool,
}

/// What everything drawn in one tab shares.
struct Look<'a> {
    theme: &'a Theme,
    ladder: &'a Ladder,
    fits: Fits,
    picked: usize,
    choices: &'a [Choice],
    items: Items,
}

impl Look<'_> {
    /// Choice `at` in the place it stands: picked, under a pointer, pressed.
    fn choice(&self, at: usize, drawn: Stateful<Div>) -> Stateful<Div> {
        let (picked, hovered) = (self.theme.surface_raised, self.theme.surface);
        let drawn = drawn
            .aria_selected(at == self.picked)
            .hover(move |style| style.bg(hovered))
            .when(at == self.picked, |drawn| drawn.bg(picked));
        let drawn = design::pressed(drawn, self.ladder);
        self.items.item(at, drawn, Role::ListBoxOption)
    }

    fn id(&self, at: usize) -> SharedString {
        SharedString::from(self.choices[at].id.clone())
    }

    /// What every choice here is: a line that an icon begins.
    fn row(&self, at: usize) -> Stateful<Div> {
        let tall = match self.ladder.touch {
            true => self.ladder.row_tall,
            false => ROW_TALL,
        };
        div()
            .id(self.id(at))
            .flex()
            .flex_1()
            .items_center()
            .gap(space::LG)
            .min_h(tall)
            .px(space::LG)
            .py(space::XS)
    }

    fn caption(&self, words: impl IntoElement) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .min_h(SECTION_HEAD)
            .text_type(self.ladder.secondary)
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.muted)
            .child(words)
    }
}

/// `count` choices from the one at `from`, in `across` columns read down.
fn columns(from: usize, count: usize, across: usize) -> Vec<Line> {
    let down = count.div_ceil(across);
    let line = |line: usize| {
        let places = (line..count).step_by(down).map(|at| from + at);
        Line {
            places: places.collect(),
            across,
        }
    };
    (0..down).map(line).collect()
}

/// Where an arrow goes from choice `at`: along its line, or to the line over or under it, in the column
/// that stands over or under its own.
fn walked(lines: &[Line], at: usize, key: &str) -> Option<usize> {
    let (line, along) = (lines.iter().enumerate())
        .find_map(|(line, held)| Some((line, held.places.iter().position(|held| *held == at)?)))?;
    let held = &lines[line];
    let onto = |to: &Line| {
        let column = along * to.across / held.across;
        to.places[column.min(to.places.len() - 1)]
    };
    match key {
        "up" => Some(onto(lines.get(line.checked_sub(1)?)?)),
        "down" => Some(onto(lines.get(line + 1)?)),
        "left" => held.places.get(along.checked_sub(1)?).copied(),
        "right" => held.places.get(along + 1).copied(),
        _ => None,
    }
}

/// Rows in the columns their choices are walked in, each column as wide as the next.
fn in_columns(count: usize, across: usize, row: impl Fn(usize) -> Stateful<Div>) -> Vec<Div> {
    let lines = columns(0, count, across).into_iter().map(|line| {
        let places = (0..across).map(|column| {
            let place = div().flex_1().min_w_0().flex().flex_col();
            place.children(line.places.get(column).map(|at| row(*at)))
        });
        div().flex().gap(space::LG).mx(-space::LG).children(places)
    });
    lines.collect()
}

fn since(now: u64, then: u64) -> String {
    match now.saturating_sub(then) < UNDER_A_MINUTE {
        true => crate::sentences::just_now.to_owned(),
        false => design::ago(now, then),
    }
}

/// A finger that opened the page or touched what stands on it has not asked for the keyboard over it.
fn give_the_field_the_keys(window: &mut Window) {
    if !window.touch() {
        window.focus(FIELD);
    }
}

impl Sidebar {
    /// The app says where it opened a tab, once. One that was closed on this page left it as it stood,
    /// and that is not what the next one begins with.
    pub(crate) fn turn_to_a_new_tab(&mut self, cx: &mut Context<Self>) {
        let tab = NewTab {
            is_just_opened: true,
            ..NewTab::default()
        };
        (self.new_tab, self.find) = (Some(tab), None);
        cx.notify();
    }

    pub(crate) fn settle_new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // where it starts again, such as under another key, it is this page again
        cx.set_showing(ROUTE);
        let Some(tab) = &mut self.new_tab else {
            return;
        };
        if self.find.is_none() {
            self.find = Some(Find::asked(cx));
        }
        if std::mem::take(&mut tab.is_just_opened) {
            give_the_field_the_keys(window);
            cx.notify();
        }
        if tab.heads.is_none() {
            tab.heads = Some(cx.follow::<ChainHeads>((), |_, head, cx| match head {
                Ok(head) => cx.time_is(head.time),
                Err(refused) => cx.log_refused("the chain's time", &refused),
            }));
        }
        if tab.reading.is_none() {
            self.read_lately(cx);
        }
        self.once_moved(Step::Things, Self::ask_of_things, cx);
        // every app that may stand unfolded, so that one that comes as the pane grows says it at once
        let (apps, _) = self.apps_by_use();
        let asked = (apps.into_iter())
            .filter_map(|row| self.link(&row.program, &[]))
            .collect();
        self.show_glances(asked, cx);
        self.settle_finding(cx);
    }

    fn read_lately(&mut self, cx: &mut Context<Self>) {
        let store = cx.store();
        let read = async move { store.get::<Lately>(shape::LATELY).await };
        let reading = cx.land(read, |view, read, cx| {
            let Some(tab) = &mut view.new_tab else {
                return;
            };
            match read {
                Ok(lately) => *tab.lately = Some(lately.unwrap_or_default()),
                Err(refused) => {
                    tab.lately.get_or_insert_default();
                    cx.log_refused("what was in front before", &refused);
                }
            }
            cx.notify();
        });
        if let Some(tab) = &mut self.new_tab {
            tab.reading = Some(reading);
        }
    }

    pub(crate) fn lately_written(&mut self, key: &str, cx: &mut Context<Self>) {
        if key == shape::LATELY {
            self.read_lately(cx);
        }
    }

    pub(crate) fn lately_stamp(&self) -> u64 {
        (self.new_tab.as_ref()).map_or(0, |tab| tab.lately.stamp())
    }

    fn kept_lately(&self) -> impl Iterator<Item = &Left> {
        let lately = self.new_tab.as_ref().and_then(|tab| tab.lately.as_ref());
        lately.into_iter().flat_map(Lately::iter)
    }

    /// The things, apps apart, an empty tab may show as left lately: none where this is the sidebar.
    pub(crate) fn left_lately(&self) -> impl Iterator<Item = &Left> {
        self.kept_lately().filter(|left| !names_an_app(&left.item))
    }

    /// What was left lately, the last first and each thing once, by the title its program says it has,
    /// else the one it was left with. What its program says is gone, and whatever is in an app that
    /// Resources doesn't offer, is none of it.
    pub(crate) fn lately(&self) -> Vec<Left> {
        let mut met = BTreeSet::new();
        let shown = self.left_lately().filter_map(|left| {
            let program = self.desk.rows.current(&left.program).to_owned();
            let app = self.slot.offered().find(|row| row.program == program)?;
            let said = self.desk.rows.said_of(&program, &left.item).flatten();
            let is_gone = said.is_some_and(|thing| thing.leaves_lists & thing.title.is_empty());
            let thing = self.desk.rows.belongs(&program, &left.item)?;
            if is_gone | !met.insert((program.clone(), thing)) {
                return None;
            }
            let kept = || match left.title.is_empty() {
                true => app.label.clone(),
                false => left.title.clone(),
            };
            let title = self.title_said(&program, &left.item);
            Some(Left {
                title: title.map_or_else(kept, |title| worded(&title)),
                item: left.item.clone(),
                at: left.at,
                program,
            })
        });
        shown.collect()
    }

    /// What was left lately and shows in no pane: to pick what does would only bring its tab forward,
    /// and an empty tab is opened to have something more.
    fn lately_closed(&self) -> Vec<Left> {
        let rows = &self.desk.rows;
        let thing = |program: &str, item: &str| {
            let program = rows.current(program).to_owned();
            let item = (rows.belongs(&program, item)).unwrap_or_else(|| item.to_owned());
            (program, item)
        };
        let open: BTreeSet<(String, String)> = (self.slot.panes())
            .map(|pane| thing(&pane.program, &pane.item))
            .collect();
        (self.lately().into_iter())
            .filter(|left| !open.contains(&thing(&left.program, &left.item)))
            .collect()
    }

    /// The apps in no group of the rail, those in use first: in a pane now, left lately, opened from
    /// Resources lately, then by how much of theirs stands in Workspace, then those that make what goes
    /// there, which is what anybody's first day begins with. Beside them, how many that is: those after
    /// them are next by name alone.
    fn apps_by_use(&self) -> (Vec<&SlotRow>, usize) {
        let in_panes = self.slot.panes().map(|pane| pane.program.as_str());
        let lately = self.kept_lately().map(|left| left.program.as_str());
        let used: Vec<&str> = (in_panes.chain(lately).chain(self.recent.programs()))
            .map(|program| self.desk.rows.current(program))
            .collect();
        let mut apps = self.apps_by_name();
        apps.retain(|row| row.group.is_none());
        let use_of = |row: &&SlotRow| {
            let used = used.iter().position(|program| *program == row.program);
            let filed = self.known.entries_of(&row.program);
            let mut makers = self.slot.creatables.rows.iter();
            let makes = makers.any(|made| made.program == row.program);
            (used.unwrap_or(usize::MAX), Reverse(filed), !makes)
        };
        let in_use = apps
            .iter()
            .filter(|row| use_of(row) != (usize::MAX, Reverse(0), true));
        let in_use = in_use.count();
        apps.sort_by_cached_key(use_of);
        (apps, in_use)
    }

    fn new_tab_shows(&self, tab: &NewTab, fits: &Fits) -> Shows<'_> {
        if let Some(find) = self.find.as_ref().filter(|find| !find.sought().is_empty()) {
            let (called, beneath) = (self.found_by_name(find), self.beneath(find));
            let ends = self.find_ends(find, called.is_empty() & beneath.is_empty());
            return Shows::Found {
                called,
                beneath,
                ends,
            };
        }
        let mut lately = self.lately_closed();
        let (stand, beside) = fits.lately(lately.len());
        lately.truncate(stand);
        let (mut first, in_use) = self.apps_by_use();
        first.truncate(fits.apps(first.len(), in_use));
        let is_first = |row: &SlotRow| first.iter().any(|held| held.program == row.program);
        let (apps, rest) = (self.apps_by_name().into_iter()).partition(|row| is_first(row));
        Shows::Blank(Blank {
            lately,
            beside,
            apps,
            rest,
            unfolded: tab.unfolded,
        })
    }

    fn walk_of(&self, shows: &Shows, fits: &Fits) -> Walk {
        let opens = |id: String, opens: Opens| Choice {
            id,
            does: Does::Opens(opens),
        };
        let app = |row: &&SlotRow| {
            let id = format!("new-tab-app-{}", row.program);
            opens(id, Opens::App(row.program.clone()))
        };
        let (mut choices, mut lines) = (Vec::new(), Vec::new());
        match shows {
            Shows::Found {
                called, beneath, ..
            } => {
                let beneath = beneath.iter().flat_map(|(_, rows)| rows);
                let found = called.iter().chain(beneath);
                choices.extend(found.map(|row| opens(row.id(), row.opens.clone())));
                lines = columns(0, choices.len(), 1);
            }
            Shows::Blank(blank) => {
                choices.extend(blank.lately.iter().map(|left| {
                    let link = self.listed_link(&left.program, &left.item);
                    let id = format!("lately-{}/{}", left.program, left.item);
                    opens(id, Opens::Link(link.unwrap_or_default()))
                }));
                lines.extend(columns(0, choices.len(), blank.beside));
                lines.extend(columns(choices.len(), blank.apps.len(), fits.across));
                choices.extend(blank.apps.iter().map(app));
                if !blank.rest.is_empty() {
                    lines.extend(columns(choices.len(), 1, 1));
                    choices.push(Choice {
                        id: ALL_APPS_ID.to_owned(),
                        does: Does::Unfolds,
                    });
                }
                if blank.unfolded {
                    lines.extend(columns(choices.len(), blank.rest.len(), fits.across));
                    choices.extend(blank.rest.iter().map(app));
                }
            }
        }
        Walk {
            choices: choices.into(),
            lines,
        }
    }

    /// Everything an empty tab may be asked for stands: what the rail offers and what the store keeps.
    /// Before that the field stands alone, or the apps would change places as the rest is read.
    fn new_tab_is_read(&self, tab: &NewTab) -> bool {
        self.shape_is_read & tab.lately.is_some() & !self.slot.rail.rows.is_empty()
    }

    fn walk_now(&self, cx: &App) -> Option<(Walk, usize)> {
        let tab = self
            .new_tab
            .as_ref()
            .filter(|tab| self.new_tab_is_read(tab))?;
        let fits = Fits::now(cx);
        let walk = self.walk_of(&self.new_tab_shows(tab, &fits), &fits);
        let at = tab.picked_in(&walk.choices);
        Some((walk, at))
    }

    fn pick_in_the_tab(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if let Some(tab) = &mut self.new_tab {
            tab.picked = id;
            cx.notify();
        }
    }

    /// Whether an arrow, or Escape over what is typed, was for what stands under the field.
    fn new_tab_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if event.keystroke.modifiers.modified() {
            return false;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => {
                let typed = self.find.as_mut().filter(|find| !find.text.is_blank());
                let Some(find) = typed else {
                    return false;
                };
                find.text.reset("");
                self.pick_in_the_tab(None, cx);
            }
            "up" | "down" | "left" | "right" => {
                let to = self.walk_now(cx).and_then(|(walk, at)| {
                    let to = walked(&walk.lines, at, key)?;
                    Some(walk.choices[to].id.clone())
                });
                if to.is_some() {
                    self.pick_in_the_tab(to, cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn choose(&mut self, does: &Does, cx: &mut Context<Self>) {
        match does {
            Does::Opens(Opens::App(program)) => self.go_to(self.app_link(program), cx),
            Does::Opens(Opens::Link(link)) => self.go_to(Some(link.clone()), cx),
            Does::Opens(Opens::Page(key)) => {
                cx.host().notify::<HostShow>(HostPlace::Page(key.clone()));
            }
            Does::Unfolds => {
                if let Some(tab) = &mut self.new_tab {
                    tab.unfolded = !tab.unfolded;
                }
                self.pick_in_the_tab(Some(ALL_APPS_ID.to_owned()), cx);
            }
        }
    }

    pub(crate) fn new_tab_page(
        &self,
        tab: &NewTab,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &on_the_window(*theme);
        let fits = Fits::now(cx);
        let over = match fits.is_short {
            true => space::BLOCK,
            false => design::rem(36.),
        };
        let field = self.new_tab_field(theme, ladder, cx);
        let under = self
            .new_tab_is_read(tab)
            .then(|| self.under_the_field(tab, fits, theme, ladder, cx));
        div()
            .id("new-tab")
            .role(Role::Group)
            .aria_label(NEW_TAB)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .child(in_the_middle(field).flex_none().pt(over))
            .children(under)
            .into_any_element()
    }

    fn new_tab_field(&self, theme: &Theme, ladder: &Ladder, cx: &mut Context<Self>) -> Div {
        let blank = TextField::default();
        let text = self.find.as_ref().map_or(&blank, |find| &find.text);
        let sideways = [Named::ArrowLeft, Named::ArrowRight];
        let sideways = sideways.into_iter().filter(|_| text.is_blank());
        let clears = (!text.is_blank()).then_some(Named::Escape);
        let keys = [Named::ArrowUp, Named::ArrowDown];
        let claims = keys.into_iter().chain(sideways).chain(clears);
        let keyed = cx.listener(|view, event: &KeyDownEvent, _, cx| {
            view.new_tab_key(event, cx);
        });
        let typed = cx.listener(|view, _: &view::wire::TextChange, _, cx| {
            view.pick_in_the_tab(None, cx);
        });
        let opens = cx.listener(|view, _: &(), _, cx| {
            let picked = view.walk_now(cx);
            let picked = picked.and_then(|(walk, at)| Some(walk.choices.get(at)?.does.clone()));
            if let Some(does) = picked {
                view.choose(&does, cx);
            }
        });
        let input = Input::new(FIELD, text, OPENS)
            .placeholder(OPENS)
            .virtual_keyboard(VirtualKeyboard::Search)
            .input_action(TextInputAction::Go)
            .walks(CHOICES)
            .claims(claims.map(plainly))
            .on_key(keyed)
            .on_change(typed)
            .on_submit(opens);
        let input = design::field_box(input, ladder, theme)
            .w_full()
            .min_h(FIELD_TALL)
            .pl(FIELD_SIDE + FIELD_ICON + space::MD)
            .pr(FIELD_SIDE);
        let glass = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(FIELD_SIDE)
            .flex()
            .items_center()
            .child(design::icon("search", FIELD_ICON).text_color(theme.muted));
        div().relative().child(input).child(glass)
    }

    fn under_the_field(
        &self,
        tab: &NewTab,
        fits: Fits,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let shows = self.new_tab_shows(tab, &fits);
        let Walk { choices, .. } = self.walk_of(&shows, &fits);
        let picked = tab.picked_in(&choices);
        let (moved, pressed) = (choices.clone(), choices.clone());
        let keys = cx.processor(|view, event: KeyDownEvent, _, cx| view.new_tab_key(&event, cx));
        let list = design::composite(CHOICES, Role::ListBox, NEW_TAB)
            .first(keys)
            .active(picked, choices.len())
            .on_move(cx.processor(move |view, at: usize, _, cx| {
                view.pick_in_the_tab(moved.get(at).map(|choice| choice.id.clone()), cx);
            }))
            .on_press(cx.listener(move |view, press: &design::Press, _, cx| {
                if let Some(choice) = pressed.get(press.index) {
                    view.choose(&choice.does, cx);
                }
            }));
        let look = Look {
            theme,
            ladder,
            fits,
            picked,
            choices: &choices,
            items: list.items(),
        };
        // a press on the list would take them from the field, and what is typed next would go nowhere
        let keeps_the_keys = |_: &MouseDownEvent, window: &mut Window, _: &mut App| {
            give_the_field_the_keys(window);
        };
        // the choice the keys are on wears the ring: one around the list would cut through the rows
        let list = (list.build().focus_visible(|style| style))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, keeps_the_keys);
        let (id, list) = match &shows {
            Shows::Blank(blank) => ("new-tab-blank", list.children(self.blank(blank, &look))),
            Shows::Found {
                called,
                beneath,
                ends,
            } => {
                let found = self.found_in_the_tab(called, beneath, ends.as_ref(), &look);
                ("new-tab-found", list.pt(space::MD).children(found))
            }
        };
        in_the_middle(list)
            .id(id)
            .flex_1()
            .min_h_0()
            .pb(design::rem(36.))
            .overflow_y_scroll()
    }

    fn blank(&self, blank: &Blank, look: &Look) -> Vec<AnyElement> {
        let mut sections = Vec::new();
        let Blank { lately, apps, .. } = blank;
        if !lately.is_empty() {
            let rows = in_columns(lately.len(), blank.beside, |at| {
                self.lately_row(at, &lately[at], look)
            });
            let section = section("new-tab-lately", LATELY)
                .child(look.caption(LATELY))
                .children(rows);
            sections.push(section.into_any_element());
        }
        let across = look.fits.across;
        let apps_from = lately.len();
        if !apps.is_empty() {
            let rows = in_columns(apps.len(), across, |at| {
                self.app_row(apps_from + at, apps[at], look)
            });
            let section = section("new-tab-apps", APPS)
                .child(look.caption(APPS))
                .children(rows);
            sections.push(section.into_any_element());
        }
        if !blank.rest.is_empty() {
            let rest = self.all_apps(apps_from + apps.len(), blank, look);
            sections.push(rest.into_any_element());
        }
        sections
    }

    fn lately_row(&self, at: usize, left: &Left, look: &Look) -> Stateful<Div> {
        let app = self.rail_label(&left.program);
        let row = Row {
            title: left.title.clone(),
            of: app,
            beside: String::new(),
            drawn: self.drawn(&left.program),
            opens: Opens::Link(String::new()),
        };
        let title = StyledText::new(left.title.clone());
        self.one_to_open(at, &row, title, Some(left.at), look)
    }

    /// A row of what may be opened: the icon and the name of the app it is in around its title, which
    /// goes on in a second line before any of it is cut, and how long ago it was left.
    fn one_to_open(
        &self,
        at: usize,
        row: &Row,
        title: StyledText,
        left: Option<u64>,
        look: &Look,
    ) -> Stateful<Div> {
        let Look { theme, ladder, .. } = look;
        let holds = |said: &&str| !said.is_empty();
        let beside = [&*row.of, &*row.beside].into_iter().filter(holds);
        let beside = beside.collect::<Vec<&str>>().join(" \u{b7} ");
        let said = [&*row.title, &*beside].into_iter().filter(holds);
        let said = said.collect::<Vec<&str>>().join(", ");
        let quietly = |words: Div| words.text_type(ladder.secondary).text_color(theme.muted);
        let title = div()
            .flex_1()
            .min_w_0()
            .whitespace_normal()
            .line_clamp(TITLE_LINES)
            .font_weight(FontWeight::MEDIUM)
            .child(title);
        let beside = look.fits.names_the_app.then(|| {
            let words = design::one_line(div(), ladder).max_w(view::relative(0.5));
            quietly(words).flex_none().child(beside)
        });
        let age = left.map(|left| design::aged("left", left, since));
        let age = quietly(div().flex().flex_none().justify_end().min_w(AGE)).children(age);
        let drawn = look
            .row(at)
            .aria_label(said)
            .child(glyph(&row.drawn, &row.of, ROW_ICON, theme.muted, ladder))
            .child(title)
            .children(beside)
            .child(age);
        look.choice(at, drawn)
    }

    /// An app: its icon and its name, never cut, and beside that what it says of itself, or under it
    /// where the two don't fit.
    fn app_row(&self, at: usize, row: &SlotRow, look: &Look) -> Stateful<Div> {
        let Look { theme, ladder, .. } = look;
        let new = (row.badge > 0).then(|| say!(badge_new, badge = row.badge));
        let says = match self.glance_of(&row.program) {
            Some(glance) => Some((glance.words.clone(), ink(glance.mark, theme))),
            None => new.map(|new| (new, theme.muted)),
        };
        let said = (says.iter()).fold(row.label.clone(), |said, (words, _)| {
            format!("{said}, {words}")
        });
        let whole = || div().max_w_full().whitespace_normal();
        let name = whole().font_weight(FontWeight::MEDIUM);
        let says = says.map(|(words, ink)| {
            let says = whole().text_type(ladder.secondary).text_color(ink);
            says.child(words)
        });
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(space::MD)
            .child(name.child(row.label.clone()))
            .children(says);
        let icon = self.drawn(&row.program);
        let drawn = look
            .row(at)
            .aria_label(said)
            .child(glyph(&icon, &row.label, ROW_ICON, theme.muted, ladder))
            .child(words);
        look.choice(at, drawn)
    }

    /// The line that says how many apps there are and unfolds those not in use, and they under it, as
    /// those over it are drawn.
    fn all_apps(&self, at: usize, blank: &Blank, look: &Look) -> Stateful<Div> {
        let Look { theme, ladder, .. } = look;
        let many = (blank.apps.len() + blank.rest.len()).to_string();
        let mark = design::fold_mark(blank.unfolded, ROW_ICON).text_color(theme.muted);
        let line = look
            .row(at)
            .aria_label(format!("{ALL_APPS}, {many}"))
            .aria_expanded(blank.unfolded)
            .child(mark)
            .child(div().font_weight(FontWeight::MEDIUM).child(ALL_APPS))
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(many),
            );
        let unfolded = blank.unfolded.then(|| {
            let rows = in_columns(blank.rest.len(), look.fits.across, |rest| {
                self.app_row(at + 1 + rest, blank.rest[rest], look)
            });
            div().flex().flex_col().children(rows)
        });
        div()
            .id("new-tab-rest")
            .role(Role::Group)
            .aria_label(ALL_APPS)
            .flex_none()
            .flex()
            .flex_col()
            .pt(space::SM)
            .child(div().flex().mx(-space::LG).child(look.choice(at, line)))
            .child(design::unfolded("new-tab-rest-held", unfolded))
    }

    fn found_in_the_tab(
        &self,
        called: &[Row],
        beneath: &[(&String, Vec<Row>)],
        ends: Option<&Ends>,
        look: &Look,
    ) -> Vec<AnyElement> {
        let Look { theme, ladder, .. } = look;
        let typed = self.find.as_ref().map(Find::sought).unwrap_or_default();
        let terms = ::words::search_terms(&typed);
        let lately = self.lately();
        let left = |row: &Row| {
            let Opens::Link(link) = &row.opens else {
                return None;
            };
            let is_it =
                |left: &&Left| self.listed_link(&left.program, &left.item).as_ref() == Some(link);
            lately.iter().find(is_it).map(|left| left.at)
        };
        let rows = |from: usize, rows: &[Row]| -> Vec<Div> {
            let rows = rows.iter().enumerate().map(|(at, row)| {
                let title = marked(&row.title, &terms);
                let row = self.one_to_open(from + at, row, title, left(row), look);
                div().flex().flex_col().mx(-space::LG).child(row)
            });
            rows.collect()
        };
        let mut sections = Vec::new();
        if !called.is_empty() {
            let names = section("new-tab-names", crate::sentences::names).pt(space::HAIR);
            sections.push(names.children(rows(0, called)).into_any_element());
        }
        let mut from = called.len();
        for (program, said) in beneath {
            let label = self.slot.label(program);
            let id = SharedString::from(format!("new-tab-in-{program}"));
            let head = look.caption(label.clone());
            let held = section(id, label).child(head).children(rows(from, said));
            sections.push(held.into_any_element());
            from += said.len();
        }
        sections.extend(ends.map(|ends| {
            match ends {
                Ends::Nothing(text) => look
                    .caption(say!(nothing_matches_text, text))
                    .into_any_element(),
                Ends::Coming => {
                    let coming = design::coming("new-tab-coming", SEARCHING, ladder, theme);
                    let coming = coming.rows(design::Lead::Icon, placeholder::PAGE);
                    coming.build().into_any_element()
                }
                Ends::Missed => look.caption(MISSED).into_any_element(),
            }
        }));
        sections
    }
}

impl NewTab {
    fn picked_in(&self, choices: &[Choice]) -> usize {
        let picked = self.picked.as_ref();
        let at = picked.and_then(|picked| choices.iter().position(|choice| choice.id == *picked));
        at.unwrap_or(0)
    }
}

fn marked(title: &str, terms: &[String]) -> StyledText {
    let found = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    let spans = view::find::spans(title, terms).into_iter();
    let spans: Vec<_> = spans.map(|span| (span, found)).collect();
    StyledText::new(title.to_owned()).with_highlights(spans)
}

fn plainly(key: Named) -> KeyClaim {
    KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

fn section(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(name)
        .flex_none()
        .flex()
        .flex_col()
        .pt(SECTION)
}

/// The page in the middle of the pane, as `Fits` reckons its width.
fn in_the_middle(page: impl Styled + IntoElement) -> Div {
    let side = || div().flex_1();
    div()
        .w_full()
        .flex()
        .px(space::BLOCK)
        .child(side())
        .child(page.flex_auto().min_w_0().w(design::rem(f64::from(COLUMN))))
        .child(side())
}

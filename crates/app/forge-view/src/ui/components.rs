//! The repeated shapes of this view; the ones every view shares (button,
//! empty state, heading, quiet line) come from `view::design`.
use std::ops::Range;
use std::rc::Rc;

use crate::Forge;
use crate::select::Uncompared;
use crate::state::{Dropdown, Menu};
use crate::ui::commits::reading_on;
use crate::ui::landed;
use crate::words;
use forge_contract::{CheckState, LineComment, Query};
use view::design::{Ladder, Step};
pub(crate) use view::design::{badge, button, empty_state, heading, short_hex};
use view::host::Error;
use view::prelude::*;
use view::wire::{
    self,
    keyboard::{Key, Named},
};
use view::{AnchoredPositionMode, Div, Edges, Paged, Point, Rems, Stateful, accesskit};

pub(crate) const PRESS_TARGET: Pixels = px(24.);

pub(crate) use crate::id;
pub(crate) use crate::list::{cursor, list, walked, window};
pub(crate) use crate::words::{path_text, ref_label};

pub(crate) fn step_of(state: &CheckState) -> Option<Step> {
    match state {
        CheckState::Pending => Some(Step::Going),
        CheckState::Passed => Some(Step::Done),
        CheckState::Failed | CheckState::Errored | CheckState::Superseded { .. } => None,
    }
}

pub(crate) fn check_mark(
    forge: &Forge,
    commit: &str,
    row: &str,
    state: &CheckState,
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> AnyElement {
    let now = step_of(state);
    let moved = forge.checks.row(format!("{commit}/{row}"), now, cx);
    let was = moved.and_then(|moved| moved.from);
    let key = id(format!("{row}-mark"));
    if let Some(now) = now {
        return design::step(key, state.word(), now, was, ladder, theme).into_any_element();
    }
    let (glyph, tone) = match state {
        CheckState::Superseded { .. } => ("circle", theme.faint),
        _ => ("circle-x", theme.danger),
    };
    div()
        .id(key)
        .flex_none()
        .role(Role::Image)
        .aria_label(state.word())
        .child(design::icon(glyph, ladder.icon_row).text_color(tone))
        .into_any_element()
}

#[derive(IntoElement)]
pub(crate) struct Row {
    key: String,
    theme: Theme,
    selected: bool,
    active: Option<usize>,
    walked: bool,
    in_grid: bool,
    children: Vec<AnyElement>,
    controls: Vec<AnyElement>,
    made: Option<(design::Items, usize)>,
    said: Option<String>,
    address: Option<String>,
}

pub(crate) fn row(key: impl Into<String>, theme: &Theme) -> Row {
    Row {
        key: key.into(),
        theme: *theme,
        selected: false,
        active: None,
        walked: false,
        in_grid: false,
        children: Vec::new(),
        controls: Vec::new(),
        made: None,
        said: None,
        address: None,
    }
}

impl Row {
    /// What the row opens, by its address.
    pub fn leads_to(mut self, address: Option<String>) -> Self {
        self.address = address;
        self
    }

    pub fn said(mut self, said: String) -> Self {
        self.said = Some(said);
        self
    }

    pub fn made_by(mut self, items: &design::Items, index: usize) -> Self {
        self.made = Some((items.clone(), index));
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// The arrows are on this row, at `cell`: 0 is its press, then each
    /// control in order. A control claims for itself when it is the cell.
    pub fn active(mut self, cell: Option<usize>) -> Self {
        self.active = cell;
        self
    }
    /// The list has been walked with the arrows: its active row shows. At
    /// rest the first row is claimed for the keys but drawn like any other,
    /// since a view cannot see whether its list holds the focus.
    pub fn walked(mut self, walked: bool) -> Self {
        self.walked = walked;
        self
    }
    /// A row of a [`grid`]: its press is the first cell of a `Row` even
    /// when no control sits beside it (the default head's ref, a tag), as
    /// a grid holds rows of cells and never a list box's option.
    pub fn in_grid(mut self) -> Self {
        self.in_grid = true;
        self
    }
    pub fn cell(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
    /// A control of its own at the row's end (a ref's Compare), beside
    /// the row's press rather than inside it: a cell of the grid row.
    pub fn control(mut self, child: impl IntoElement) -> Self {
        self.controls.push(child.into_any_element());
        self
    }
}

impl RenderOnce for Row {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let (chosen, hovered) = (theme.accent_soft, theme.hover);
        let item = div()
            .id(id(self.key.clone()))
            .w_full()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .min_h(design::size::CONTROL)
            .px(design::space::SM)
            .when_some(self.address, |item, address| item.resource(address))
            .when(self.selected, |item| item.bg(chosen))
            .when(
                self.walked && self.active.is_some() && !self.selected,
                |item| item.bg(hovered),
            );
        let Some((items, index)) = self.made else {
            return item
                .role(Role::ListItem)
                .children(self.children)
                .children(self.controls);
        };
        if self.controls.is_empty() && !self.in_grid {
            let option = item
                .hover(move |style| style.bg(hovered))
                .aria_selected(self.selected)
                .when_some(self.said, |option, said| option.aria_label(said))
                .children(self.children);
            return items.item(index, option, Role::ListBoxOption);
        }
        let press = div()
            .id(id(format!("{}-open", self.key)))
            .size_full()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .when(self.selected, |press| {
                press.aria_current(accesskit::AriaCurrent::True)
            })
            .children(self.children);
        let press = div()
            .id(id(format!("{}-open-cell", self.key)))
            .flex_1()
            .min_w(px(0.))
            .self_stretch()
            .role(Role::GridCell)
            .child(items.cell(index, 0, press, Role::Button));
        let key = self.key.clone();
        item.role(Role::Row)
            .hover(move |style| style.bg(hovered))
            .child(press)
            .children(
                self.controls
                    .into_iter()
                    .enumerate()
                    .map(|(index, control)| {
                        div()
                            .id(id(format!("{key}-control-{index}")))
                            .role(Role::GridCell)
                            .child(control)
                    }),
            )
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn grid(
    id_: &'static str,
    label: &str,
    count: usize,
    cells: usize,
    scroll: Option<&UniformListScrollHandle>,
    forge: &Forge,
    cx: &mut Context<Forge>,
    on_press: impl Fn(&mut Forge, usize, usize, &mut Window, &mut Context<Forge>) + 'static,
) -> (Stateful<Div>, design::Items) {
    let (at, cell) = cursor(forge, id_);
    let at = at.min(count.saturating_sub(1));
    let cell = cell.min(cells.saturating_sub(1));
    let mut grid = design::composite(id(id_), Role::Grid, label.to_owned())
        .active(at, count)
        .cells(cell);
    if let Some(scroll) = scroll {
        grid = grid.track_scroll(scroll);
    }
    let grid = grid
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.list_cursor = Some((id_, index, 0));
            cx.notify();
        }))
        .on_move_cell(cx.processor(move |forge, step: design::CellStep, _, cx| {
            let (at, cell) = cursor(forge, id_);
            forge.on_page.list_cursor = Some((id_, at, step.land(cell, cells.saturating_sub(1))));
            cx.notify();
        }))
        .on_press(
            cx.listener(move |forge, press: &design::Press, window, cx| {
                let kept = cursor(forge, id_).1.min(cells.saturating_sub(1));
                on_press(forge, press.index, press.cell.unwrap_or(kept), window, cx)
            }),
        );
    let items = grid.items();
    let grid = grid.build().flex_1().min_h(px(0.)).flex().flex_col();
    let grid = match scroll {
        Some(_) => grid,
        None => grid.overflow_y_scroll(),
    };
    (grid, items)
}

pub(crate) fn loading(id: impl Into<ElementId>, text: &str, theme: &Theme) -> AnyElement {
    view::design::waiting(id, text.to_owned(), theme)
        .p(design::space::MD)
        .into_any_element()
}

pub(crate) fn waiting(text: &'static str, theme: &Theme) -> AnyElement {
    view::design::waiting(text, text, theme).into_any_element()
}

pub(crate) fn rows(
    element_id: &str,
    count: usize,
    widest: Option<usize>,
    scroll: Option<&UniformListScrollHandle>,
    paint: impl Fn(usize) -> AnyElement + 'static,
) -> AnyElement {
    window(element_id, count, widest, scroll, move |range, _, _| {
        range.map(&paint).collect()
    })
}

pub(crate) fn quiet(text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    design::quiet(text, theme).into_any_element()
}

const MENU_W: Pixels = px(320.);
const MENU_ROWS: usize = 12;
const MENU_MIN_ROWS: usize = 5;
const CHECK_W: Pixels = px(12.);
const MENU_MARK: Rems = design::rem(12.);

pub(crate) fn dropdown(
    (menu, picks): (Menu, &str),
    label: String,
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let key = menu.key();
    let open = forge.menu() == Some(menu);
    let on_open = cx.listener(move |forge, event: &ClickEvent, window, cx| {
        forge.open_dropdown(menu, event, window, cx)
    });
    let drawn = cx.listener(move |forge, bounds: &view::Bounds<Pixels>, window, _| {
        let gap = design::space::XXS.to_pixels(window.rem_size());
        let under = f32::from(bounds.origin.y + bounds.size.height + gap);
        forge.hangs_at.insert(key, (bounds.origin.x.into(), under));
    });
    let button = div()
        .id(id(key.to_owned()))
        .h(design::size::ROW)
        .max_w(MENU_W)
        .px(design::space::SM)
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XS)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .font_family(design::fonts::FAMILY_MONO)
        .text_size(design::text::CAPTION)
        .whitespace_nowrap()
        .hover({
            let theme = *theme;
            move |style| style.bg(theme.surface)
        })
        .role(Role::Button)
        .aria_label(format!("{picks}: {label}"))
        .aria_has_popup(view::accesskit::HasPopup::Menu)
        .aria_expanded(open)
        .focusable()
        .on_click(on_open)
        .child(name_cell(label.clone()))
        .child(design::drop_mark(open, MENU_MARK).text_color(theme.faint));
    let button = match open {
        true => button,
        false => whole_name(button, label, theme),
    };
    view::sensor(id(format!("{key}-place")), div().flex().child(button))
        .on_bounds(drawn)
        .flex_none()
        .into_any_element()
}

pub(crate) fn name_cell(label: impl Into<SharedString>) -> Div {
    div()
        .min_w(px(0.))
        .truncate()
        .text_ellipsis_middle()
        .child(label.into())
}

const FIT_THE_NARROWEST_COLUMN: usize = 10;

pub(crate) fn whole_name<E: StatefulInteractiveElement>(
    element: E,
    name: impl Into<SharedString>,
    theme: &Theme,
) -> E {
    let (text, theme) = (name.into(), *theme);
    if text.chars().count() <= FIT_THE_NARROWEST_COLUMN {
        return element;
    }
    element.tooltip(move |_, cx| {
        cx.new(|_| WholeName {
            text: text.clone(),
            theme,
        })
        .into()
    })
}

struct WholeName {
    text: SharedString,
    theme: Theme,
}

impl Render for WholeName {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("forge-whole-name")
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .font_family(design::fonts::FAMILY_MONO)
            .text_size(design::text::CAPTION)
            .child(self.text.clone())
    }
}

fn claimed(key: Named) -> wire::KeyClaim {
    wire::KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

pub(crate) fn menu(
    open: &Dropdown,
    label: &str,
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = open.menu;
    let key = menu.key();
    let refs = forge.menu_list(menu);
    let what = match menu != Menu::Head && open.tags {
        true => "tags",
        false => "branches",
    };
    let filter_id = id(format!("{key}-filter"));
    let filter = Input::new(filter_id.clone(), &open.search, format!("Filter {what}"))
        .placeholder(format!("Filter {what}"))
        .claims([Named::ArrowUp, Named::ArrowDown, Named::Escape].map(claimed))
        .on_key(cx.listener(move |forge, event: &KeyDownEvent, window, cx| {
            let last = forge.menu_list(menu).len().saturating_sub(1);
            let at = forge.menu_row().min(last);
            match event.keystroke.key.as_str() {
                "up" => forge.menu_step(at.saturating_sub(1), cx),
                "down" => forge.menu_step((at + 1).min(last), cx),
                "escape" => forge.close_dropdown(menu, window, cx),
                _ => {}
            }
        }))
        .on_change(cx.listener(|forge, _: &wire::TextChange, _, cx| forge.menu_step(0, cx)))
        .on_submit(cx.listener(move |forge, _: &(), window, cx| {
            let refs = forge.menu_list(menu);
            let at = forge.menu_row().min(refs.len().saturating_sub(1));
            if let Some(name) = refs.get(at) {
                forge.menu_pick(menu, name.clone(), window, cx);
            }
        }))
        .h(design::size::ROW)
        .w_full()
        .px(design::space::SM)
        .border_1()
        .border_color(theme.faint)
        .bg(theme.surface)
        .text_color(theme.foreground)
        .text_size(design::text::CAPTION);
    let mut head = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(filter);
    let mut chrome = 2. * BORDER + 2. * design::spacing::SM as f32 + ROW + 2. * LIST_PAD + BORDER;
    if menu != Menu::Head {
        let card = forge.card().filter(|_| open.search.is_blank());
        let counts = card.map_or([None; 2], |card| [Some(card.branches), Some(card.tags)]);
        let choices = [("branches", "Branches"), ("tags", "Tags")]
            .into_iter()
            .zip(counts)
            .map(|((slug, word), count)| {
                let said = count.map_or(word.to_owned(), |count| format!("{word} {count}"));
                (id(format!("{key}-{slug}")), said.into())
            });
        let pick = cx.processor(move |forge, index: usize, _, cx| {
            forge.menu_of(index == 1, cx);
        });
        let to_the_filter = move |window: &mut Window| window.focus(filter_id.clone());
        let lifted = to_the_filter.clone();
        head = head.child(
            design::segmented(
                id(format!("{key}-kind")),
                words::BRANCHES_OR_TAGS,
                ladder,
                theme,
                Some(usize::from(open.tags)),
                choices,
                pick,
            )
            .self_start()
            .on_click(move |_: &ClickEvent, window, _| to_the_filter(window))
            .capture_any_mouse_up(move |up, window, _| {
                if up.button == MouseButton::Left {
                    lifted(window)
                }
            }),
        );
        chrome += design::spacing::SM as f32 + ROW + 2. * BORDER;
    }
    let total = match menu {
        Menu::Ref | Menu::Source | Menu::Target => {
            forge.card().map_or(0, |card| card.branches + card.tags)
        }
        Menu::Head => forge.card().map_or(0, |card| card.branches),
    };
    let total = usize::try_from(total).unwrap_or(usize::MAX);
    let (_, y) = open.at;
    let fits = cx.measure(move |size| {
        let height = f32::from(size.height);
        let room = |space: f32| ((space - chrome) / ROW).floor().max(1.) as usize;
        let below = room(height - y - design::spacing::SM as f32);
        match below >= MENU_MIN_ROWS {
            true => below,
            false => room(height - 2. * design::spacing::SM as f32),
        }
    });
    let shown = MENU_ROWS.min(fits).min(total.max(1));
    let query = forge.menu_query().unwrap_or_else(|| forge.refs_query());
    let list = (key, words::READING_REFS);
    let listed = landed(forge, |forge| &forge.refs, &query, list, cx, theme, ladder);
    let body: AnyElement = match listed {
        Err(state) => state,
        Ok(listed) if refs.is_empty() & !listed.goes_on() => {
            let none = match open.search.is_blank() {
                true => format!("No {what}"),
                false => format!("No {what} match"),
            };
            div()
                .id(id(format!("{key}-none")))
                .px(design::space::SM)
                .child(quiet(none, theme))
                .into_any_element()
        }
        Ok(listed) => {
            let on = listed.goes_on().then_some(query);
            menu_list(open, label, refs, on, forge, cx, theme)
        }
    };
    let frame = div()
        .id(id(format!("{key}-frame")))
        .flex()
        .flex_col()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .shadow_lg()
        .occlude()
        .child(head)
        .child(
            div()
                .id(id(format!("{key}-rows")))
                .h(px(shown as f32 * ROW + 2. * LIST_PAD))
                .py(px(LIST_PAD))
                .flex()
                .flex_col()
                .child(body),
        );
    let frame = fitted(frame, |size, style| {
        style.w(MENU_W.min(size.width - px(2. * design::spacing::SM as f32)))
    });
    let (x, y) = open.at;
    anchored()
        .position_mode(AnchoredPositionMode::Window)
        .position(Point { x: px(x), y: px(y) })
        .snap_to_window_with_margin(Edges::all(design::space::SM))
        .child(frame)
        .into_any_element()
}

const ROW: f32 = design::height::ROW as f32;
const BORDER: f32 = 1.;
const LIST_PAD: f32 = design::spacing::XXS as f32;

fn menu_list(
    open: &Dropdown,
    label: &str,
    refs: Vec<Vec<u8>>,
    goes_on: Option<Query>,
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let menu = open.menu;
    let count = refs.len();
    let rows = count + usize::from(goes_on.is_some());
    let active = forge.menu_row().min(count.saturating_sub(1));
    let (default, picked) = (forge.default_head(), forge.menu_picked(menu));
    let pressed = cx
        .processor(move |forge, name: Vec<u8>, window, cx| forge.menu_pick(menu, name, window, cx));
    let escape = cx.listener(move |forge, event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
            forge.close_dropdown(menu, window, cx);
        }
    });
    let theme = *theme;
    let refs = Rc::new(refs);
    let names = refs.clone();
    let composite = design::composite(
        id(format!("{}-menu", menu.key())),
        Role::Menu,
        label.to_owned(),
    )
    .active(active, count)
    .track_scroll(&open.scroll)
    .on_move(cx.processor(|forge, index: usize, _, cx| forge.menu_at(index, cx)))
    .on_hand(cx.processor(|forge, index: usize, _, cx| forge.menu_at(index, cx)))
    .on_press(move |press, window, app| pressed(refs[press.index].clone(), window, app));
    let items = composite.items().goes_on(goes_on.is_some());
    let paint = cx.processor(move |forge, range: Range<usize>, _, cx| {
        if let Some(query) = goes_on.as_ref().filter(|_| range.end > count) {
            forge.read_on(query);
        }
        let row = |index: usize| match names.get(index) {
            Some(name) => {
                let row = menu_item(
                    id(format!("forge-ref-{}", path_text(name))),
                    ref_label(name),
                    *name == default,
                    *name == picked,
                    index == active,
                    &theme,
                    items.click(index),
                );
                let row = items.placed(index, row, Role::MenuItemRadio);
                row.into_any_element()
            }
            None => {
                let Some(query) = goes_on.as_ref() else {
                    return div().into_any_element();
                };
                let more = ("forge-refs-more", words::READING_REFS);
                let listed = forge.refs.get(query);
                rest_of(listed, query, more, cx, (&design::POINTER, &theme))
            }
        };
        range.map(row).collect::<Vec<AnyElement>>()
    });
    let list = uniform_list(id(format!("{}-items", menu.key())), rows, paint)
        .track_scroll(&open.scroll)
        .size_full();
    composite
        .build()
        .on_key_down(escape)
        .consumes_keys(["escape"])
        .size_full()
        .child(list)
        .into_any_element()
}

fn menu_item(
    element_id: ElementId,
    label: String,
    is_default: bool,
    selected: bool,
    active: bool,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let theme = *theme;
    let name = words::ref_said(&label, is_default);
    let note = is_default.then(|| div().text_color(theme.muted).child("default"));
    let item = div()
        .id(element_id)
        .w_full()
        .h(design::size::ROW)
        .px(design::space::SM)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .font_family(design::fonts::FAMILY_MONO)
        .text_size(design::text::CAPTION)
        .when(active, |item| item.bg(theme.surface_raised))
        .aria_label(name)
        .aria_toggled(selected.into())
        .on_click(click)
        .child(
            div()
                .w(CHECK_W)
                .flex_none()
                .children(selected.then(|| design::icon("check", design::rem(12.)))),
        )
        .child(name_cell(label.clone()).flex_1())
        .children(note);
    whole_name(item, label, &theme)
}

/// What a tab holds, beside its label. One not read yet keeps the room of a digit, so the tabs
/// after it stand where they will.
#[derive(Clone, Copy)]
pub(crate) enum Count {
    Is(u64),
    Unread,
}

impl From<Option<u64>> for Count {
    fn from(read: Option<u64>) -> Self {
        read.map_or(Self::Unread, Self::Is)
    }
}

impl Count {
    pub(crate) fn drawn(self) -> Div {
        match self {
            Self::Is(count) => div().child(count.to_string()),
            Self::Unread => div().invisible().child("0"),
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "the ladder rides beside the theme into every sized helper; the phone rework of this view reshapes the row"
)]
pub(crate) fn tab(
    element_id: ElementId,
    label: &str,
    count: Option<Count>,
    selected: bool,
    active: bool,
    theme: &Theme,
    ladder: &Ladder,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    design::tab(element_id, label.to_owned(), selected, ladder, theme, click)
        .h_full()
        .px_0()
        .gap(design::space::XS)
        .text_size(design::text::BODY)
        .font_weight(view::FontWeight::NORMAL)
        .when(active && !selected, |tab| tab.bg(theme.surface_raised))
        .children(count.map(|count| {
            (count.drawn())
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
        }))
}

pub(crate) fn copied(value: design::ValueToCopy, forge: &Forge, cx: &Context<Forge>) -> Div {
    value.copies(
        &forge.on_page.answers,
        |forge| &mut forge.on_page.answers,
        cx,
    )
}

pub(crate) fn uncompared(
    forge: &Forge,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Option<AnyElement> {
    let drawn = match forge.uncompared()? {
        Uncompared::Reading => return None,
        Uncompared::Refused(refusal) => {
            let retry = cx.listener(|forge: &mut Forge, _: &ClickEvent, _, cx| {
                if let Some(query) = forge.compare_query() {
                    forge.retry(query, cx);
                }
            });
            let why = design::sentence(refusal);
            design::refused("forge-compare", why, ladder, theme, retry)
        }
        Uncompared::Gone(branch) => empty_state(
            id("forge-compare-gone"),
            "git-branch",
            words::branch_is_gone(&branch),
            words::NOTHING_TO_COMPARE,
            ladder,
            theme,
        ),
    };
    Some(drawn.into_any_element())
}

pub(crate) fn writers_refused(
    key: &str,
    refusal: &Error,
    cx: &Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Stateful<Div> {
    let retry = cx.listener(|forge: &mut Forge, _: &ClickEvent, _, cx| forge.retry_writers(cx));
    design::refused(key, design::sentence(refusal), ladder, theme, retry)
}

fn why(key: &str, refusal: &Error, theme: &Theme) -> Stateful<Div> {
    let line = div()
        .id(id(format!("{key}-refused")))
        .min_w_0()
        .text_size(design::text::SECONDARY)
        .text_color(theme.danger)
        .child(design::sentence(refusal));
    design::alerted(line)
}

pub(crate) fn rest_of<T>(
    list: Option<&Paged<T, Forge>>,
    query: &Query,
    (key, text): (&str, &'static str),
    cx: &Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> AnyElement {
    let Some(design::Further::Refused(refusal)) = list.map(Paged::further) else {
        return match ladder.touch {
            true => crate::ui::phone::reading_on(key, text, ladder, theme),
            false => reading_on(key, text, theme),
        };
    };
    let query = query.clone();
    let retry = cx.listener(move |forge: &mut Forge, _: &ClickEvent, _, cx| {
        forge.read_more(&query, cx);
    });
    let again = id(format!("{key}-retry"));
    let again = design::button(again, words::TRY_AGAIN, ladder, theme, retry).small();
    let tall = match ladder.touch {
        true => ladder.row_tall,
        false => design::size::CONTROL,
    };
    let why = why(key, refusal, theme).truncate();
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(tall)
        .px(design::space::SM)
        .child(whole_name(why, design::sentence(refusal), theme))
        .child(again)
        .into_any_element()
}

pub(crate) fn way_to(
    element_id: ElementId,
    words: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let words = div()
        .id(element_id)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .text_color(theme.link)
        .cursor_pointer()
        .hover(|style| style.text_decoration_1())
        .role(Role::Link)
        .focusable()
        .on_click(press)
        .child(words.into());
    design::pressed(words, ladder)
}

pub(crate) fn line_comment(
    key: String,
    comment: &LineComment,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let path = comment.path.clone();
    let open = cx.listener(move |forge, _: &ClickEvent, _, cx| {
        forge.open_file_comment(path.clone(), cx);
    });
    let theme = *theme;
    let said = words::line_comment(&comment.path, comment.line, &comment.body);
    let line = div()
        .id(id(key))
        .min_h(ladder.hit)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .cursor_pointer()
        .hover(move |style| style.text_color(theme.foreground))
        .role(Role::Link)
        .focusable()
        .on_click(open)
        .child(said);
    design::pressed(line, ladder)
}

//! The picker: a field-like control naming the picked choice that opens, over the page at its place,
//! a search field above every choice a view holds, each typed word narrowing them, or above those a
//! network finds by the text (`sought`). A list read from data, which grows (providers, nodes), is a
//! picker; a fixed few known when the view is written is a `segmented`.
use std::ops::Range;
use std::rc::Rc;

use gpui::relative;

use super::{Ladder, composite, focus_shown, icon, rem, sentence, space};
use crate::host::Error;
use crate::prelude::*;
use crate::wire::keyboard::{Key, Named};
use crate::wire::{self, TextChange};
use crate::{
    Anchor, App, Bounds, Deferred, Div, ElementId, FontWeight, Input, KeyDownEvent, Pixels, Rems,
    Stateful, TextField, UniformListScrollHandle, Window,
};

const SHOWN_ROWS: usize = 12;
/// A phone's keyboard is up for as long as a list is: its search takes the keys as it opens.
const ROWS_OVER_A_KEYBOARD: usize = 6;
/// The most of its row a choice's name keeps where a caption stands beside it.
const NAME_MOST: f32 = 2. / 3.;
const OFF_ITS_CONTROL: Rems = rem(6.);
const FRAME_LINES: Rems = rem(3.);
const SEARCHING: Words = crate::sentences::searching;
const NOTHING_MATCHES: Words = crate::sentences::nothing_matches;

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Moved = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type Pressed = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type Drawn = Rc<dyn Fn() -> AnyElement>;
type Keyed = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// A [`picker`] being built.
pub struct Picker {
    id: ElementId,
    label: SharedString,
    shown: SharedString,
    note: Option<SharedString>,
    open: bool,
    ladder: Ladder,
    theme: Theme,
    on_open: Act,
}

pub fn picker(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shown: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    on_open: impl Fn(&mut Window, &mut App) + 'static,
) -> Picker {
    Picker {
        id: id.into(),
        label: label.into(),
        shown: shown.into(),
        note: None,
        open: false,
        ladder: *ladder,
        theme: *theme,
        on_open: Rc::new(on_open),
    }
}

impl Picker {
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
}

impl IntoElement for Picker {
    type Element = Stateful<Div>;

    fn into_element(self) -> Stateful<Div> {
        let Self {
            id,
            label,
            shown,
            note,
            open,
            ladder,
            theme,
            on_open,
        } = self;
        let clicked = on_open.clone();
        let keyed = move |event: &KeyDownEvent, window: &mut Window, app: &mut App| {
            let plain = !event.keystroke.modifiers.modified();
            let asks = matches!(event.keystroke.key.as_str(), "enter" | "space" | "down");
            if plain && asks {
                on_open(window, app);
            }
        };
        let note = note.map(|note| {
            div()
                .flex_none()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(note)
        });
        let control = div()
            .id(id)
            .role(Role::ComboBox)
            .aria_label(label)
            .aria_expanded(open)
            .focusable()
            .w_full()
            .min_h(ladder.control)
            .px(space::LG)
            .flex()
            .items_center()
            .gap(space::SM)
            .border_1()
            .border_color(theme.faint)
            .bg(theme.background)
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .whitespace_nowrap()
            .on_click(move |_, window, app| clicked(window, app))
            .on_key_down(keyed)
            .child(super::one_line(div().flex_1().min_w_0(), &ladder).child(shown))
            .children(note)
            .child(
                icon("chevron-down", ladder.icon)
                    .flex_none()
                    .text_color(theme.muted),
            );
        focus_shown(control, &theme, |style| style)
    }
}

/// One choice of a [`picker_list`].
pub struct PickerChoice {
    id: ElementId,
    label: SharedString,
    caption: Option<SharedString>,
    face: Option<Drawn>,
    picked: bool,
    click: Act,
}

pub fn picker_choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    click: impl Fn(&mut Window, &mut App) + 'static,
) -> PickerChoice {
    PickerChoice {
        id: id.into(),
        label: label.into(),
        caption: None,
        face: None,
        picked: false,
        click: Rc::new(click),
    }
}

impl PickerChoice {
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    /// What its words stand beside, drawn as often as its row is: the face of whom it names.
    pub fn face(mut self, face: impl Fn() -> AnyElement + 'static) -> Self {
        self.face = Some(Rc::new(face));
        self
    }

    pub fn picked(mut self, picked: bool) -> Self {
        self.picked = picked;
        self
    }

    fn holds(&self, words: &[String]) -> bool {
        let caption = self.caption.as_deref().unwrap_or_default();
        let said = format!("{} {caption}", self.label).to_lowercase();
        words.iter().all(|word| said.contains(word.as_str()))
    }

    fn drawn(&self, active: bool, ladder: Ladder, theme: Theme) -> Stateful<Div> {
        let mark = self.picked.then(|| {
            icon("check", ladder.icon_row)
                .flex_none()
                .text_color(theme.foreground)
        });
        let caption = self.caption.clone().map(|caption| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(caption)
        });
        let words = match caption {
            Some(_) => div().flex_initial().min_w_0().max_w(relative(NAME_MOST)),
            None => div().flex_1().min_w_0(),
        };
        let words = super::one_line(words, &ladder)
            .when(self.picked, |words| words.font_weight(FontWeight::MEDIUM))
            .child(self.label.clone());
        div()
            .id(self.id.clone())
            .w_full()
            .map(|row| super::tall(row, ladder.control, &ladder))
            .px(space::LG)
            .flex()
            .items_center()
            .gap(space::SM)
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .whitespace_nowrap()
            .hover(move |style| style.bg(theme.surface))
            .when(active, |row| row.bg(theme.surface_raised))
            .aria_selected(self.picked)
            .aria_label(self.label.clone())
            .when_some(self.caption.clone(), |row, caption| {
                row.aria_description(caption)
            })
            .child(div().w(ladder.icon_row).flex_none().children(mark))
            .children(self.face.as_ref().map(|face| face()))
            .child(words)
            .children(caption)
    }
}

/// Whether choices found elsewhere are those of the text typed, and what an Enter does.
struct Sought {
    is_answered: bool,
    enter: Act,
}

fn shown_rows(ladder: &Ladder) -> usize {
    match ladder.touch {
        true => ROWS_OVER_A_KEYBOARD,
        false => SHOWN_ROWS,
    }
}

fn holding(choices: &[PickerChoice], typed: &str) -> Vec<usize> {
    let typed = typed.to_lowercase();
    let words: Vec<String> = typed.split_whitespace().map(str::to_owned).collect();
    let choices = choices.iter().enumerate();
    let holding = choices.filter(|(_, choice)| choice.holds(&words));
    holding.map(|(at, _)| at).collect()
}

/// A [`picker`]'s open list being built.
pub struct PickerList {
    id: SharedString,
    label: SharedString,
    over: Bounds<Pixels>,
    out_from: Option<(Anchor, Rems)>,
    search: TextField,
    scroll: UniformListScrollHandle,
    placeholder: Option<SharedString>,
    ladder: Ladder,
    theme: Theme,
    choices: Vec<PickerChoice>,
    active: usize,
    sought: Option<Sought>,
    refused: Option<(String, Pressed)>,
    on_move: Option<Moved>,
    on_dismiss: Option<Act>,
    on_escape: Option<Act>,
    on_tab: Option<Keyed>,
}

pub fn picker_list(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    over: Bounds<Pixels>,
    search: &TextField,
    scroll: &UniformListScrollHandle,
    ladder: &Ladder,
    theme: &Theme,
) -> PickerList {
    PickerList {
        id: id.into(),
        label: label.into(),
        over,
        out_from: None,
        search: search.clone(),
        scroll: scroll.clone(),
        placeholder: None,
        ladder: *ladder,
        theme: *theme,
        choices: Vec::new(),
        active: 0,
        sought: None,
        refused: None,
        on_move: None,
        on_dismiss: None,
        on_escape: None,
        on_tab: None,
    }
}

pub fn picker_search(id: &str) -> SharedString {
    format!("{id}-search").into()
}

impl PickerList {
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// It stands clear of its control, not over it, and as wide as this: over the control or under it as
    /// `corner` of that is an upper or a lower one, and out from that corner along it.
    pub fn out_from(mut self, corner: Anchor, wide: Rems) -> Self {
        self.out_from = Some((corner, wide));
        self
    }

    pub fn choice(mut self, choice: PickerChoice) -> Self {
        self.choices.push(choice);
        self
    }

    pub fn active(mut self, index: usize) -> Self {
        self.active = index;
        self
    }

    /// The choices are those something else finds by the text typed, as a network does by a name, so
    /// the list narrows none itself, and `enter` is the view's to do: the choices drawn may be of the
    /// text before, and it picks the first once the text typed `is_answered`.
    pub fn sought(
        mut self,
        is_answered: bool,
        enter: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let enter = Rc::new(enter);
        self.sought = Some(Sought { is_answered, enter });
        self
    }

    /// Why the choices sought did not come: said under those there are, with a press that asks again.
    pub fn refused(
        mut self,
        why: Option<&Error>,
        again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.refused = why.map(|why| -> (String, Pressed) { (sentence(why), Rc::new(again)) });
        self
    }

    pub fn on_move(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }

    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }

    /// What Escape does in place of `on_dismiss`, where the keys go back to something else than the
    /// control. A press outside may have given them to what it was on.
    pub fn on_escape(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_escape = Some(Rc::new(f));
        self
    }

    /// What Tab does, and Tab back, where the keys lead on from here to what the view says comes next, as
    /// from a cell to the one beside it. It leaves the list for the next stop of the page otherwise.
    pub fn on_tab(mut self, f: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_tab = Some(Rc::new(f));
        self
    }
}

fn claimed(key: Named) -> wire::KeyClaim {
    wire::KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

/// A picker's `control` and its `list` while that is open, drawn just before it: the app gives the
/// keys of what goes to the next stop after it, here the control, unless a press outside has put them
/// elsewhere already. So a view moves none as it closes a list.
pub fn picker_with(control: impl IntoElement, list: Option<PickerList>) -> Div {
    div()
        .relative()
        .children(list.map(PickerList::drawn))
        .child(control)
}

impl PickerList {
    fn drawn(self) -> Deferred {
        let Self {
            id,
            label,
            over,
            out_from,
            search,
            scroll,
            placeholder,
            ladder,
            theme,
            choices,
            active,
            sought,
            refused,
            on_move,
            on_dismiss,
            on_escape,
            on_tab,
        } = self;
        let choices: Rc<[PickerChoice]> = choices.into();
        let is_answered = sought.as_ref().is_none_or(|sought| sought.is_answered);
        let drawn = search.text();
        let matches: Rc<[usize]> = match &sought {
            Some(_) => (0..choices.len()).collect(),
            None => holding(&choices, &drawn).into(),
        };
        let count = matches.len();
        let shown_rows = shown_rows(&ladder);
        let opened = match sought.is_some() {
            true if ladder.touch => shown_rows,
            true => count,
            false => choices.len(),
        };
        let last = count.saturating_sub(1);
        let active = active.min(last);
        let moved: Moved = on_move.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let dismiss: Act = on_dismiss.unwrap_or_else(|| Rc::new(|_, _| {}));
        let escape = on_escape.unwrap_or_else(|| dismiss.clone());
        let stepped = {
            let (moved, scroll) = (moved.clone(), scroll.clone());
            Rc::new(move |index: usize, window: &mut Window, app: &mut App| {
                scroll.scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                moved(index, window, app)
            })
        };
        let mut claims = [Named::ArrowUp, Named::ArrowDown, Named::Escape]
            .map(claimed)
            .to_vec();
        if on_tab.is_some() {
            let mut back = claimed(Named::Tab);
            back.modifiers.shift = true;
            claims.extend([claimed(Named::Tab), back]);
        }
        let keys = {
            let stepped = stepped.clone();
            move |event: &KeyDownEvent, window: &mut Window, app: &mut App| match event
                .keystroke
                .key
                .as_str()
            {
                "up" => stepped(active.saturating_sub(1), window, app),
                "down" => stepped((active + 1).min(last), window, app),
                "escape" => escape(window, app),
                "tab" => {
                    if let Some(tabbed) = &on_tab {
                        tabbed(event, window, app);
                    }
                }
                _ => {}
            }
        };
        let retyped = {
            let stepped = stepped.clone();
            move |_: &TextChange, window: &mut Window, app: &mut App| stepped(0, window, app)
        };
        let submitted = {
            let (choices, search) = (choices.clone(), search.clone());
            move |_: &(), window: &mut Window, app: &mut App| {
                if let Some(sought) = &sought {
                    return (sought.enter)(window, app);
                }
                let typed = search.text();
                let on = if typed == drawn { active } else { 0 };
                if let Some(at) = holding(&choices, &typed).get(on) {
                    (choices[*at].click)(window, app);
                }
            }
        };
        let words_shown = placeholder.unwrap_or_else(|| label.clone());
        let input = Input::new(picker_search(&id), &search, words_shown.to_string())
            .placeholder(words_shown.to_string())
            .claims(claims)
            .walks(SharedString::from(format!("{id}-choices")))
            .on_key(keys)
            .on_change(retyped)
            .on_submit(submitted)
            .w_full()
            .min_h(ladder.control)
            .pl(space::LG + ladder.icon_row + space::SM)
            .pr(space::LG)
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body);
        let glass = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(space::LG)
            .flex()
            .items_center()
            .child(icon("search", ladder.icon_row).text_color(theme.muted));
        let head = div()
            .relative()
            .border_b_1()
            .border_color(theme.border)
            .child(input)
            .child(glass);
        let refused = refused.map(|(why, again)| {
            let again = move |event: &ClickEvent, window: &mut Window, app: &mut App| {
                again(event, window, app)
            };
            super::refused(&id, why, &ladder, &theme, again)
        });
        let body = match count {
            0 if refused.is_some() => None,
            0 if !is_answered => {
                let searching = SharedString::from(format!("{id}-searching"));
                let waiting = super::reading(searching, SEARCHING, &theme);
                let waiting = waiting.h(ladder.control).px(space::LG);
                Some(waiting.into_any_element())
            }
            0 => Some(
                div()
                    .id(SharedString::from(format!("{id}-none")))
                    .h(ladder.control)
                    .px(space::LG)
                    .flex()
                    .items_center()
                    .text_type(ladder.body)
                    .text_color(theme.muted)
                    .child(NOTHING_MATCHES)
                    .into_any_element(),
            ),
            _ => {
                let (pressed, listed) = ((choices.clone(), matches.clone()), choices.clone());
                let list = composite(
                    SharedString::from(format!("{id}-choices")),
                    Role::ListBox,
                    label,
                )
                .active(active, count)
                .track_scroll(&scroll)
                .on_move(move |index, window, app| moved(index, window, app))
                .on_press(move |press, window, app| {
                    let (choices, matches) = &pressed;
                    (choices[matches[press.index]].click)(window, app);
                });
                let items = list.items();
                let paint = move |range: Range<usize>, _: &mut Window, _: &mut App| {
                    range
                        .map(|index| {
                            let choice = &listed[matches[index]];
                            let row = choice.drawn(index == active, ladder, theme);
                            items
                                .item(index, row, Role::ListBoxOption)
                                .into_any_element()
                        })
                        .collect::<Vec<_>>()
                };
                let rows =
                    crate::uniform_list(SharedString::from(format!("{id}-rows")), count, paint)
                        .track_scroll(&scroll)
                        .h(Rems(ladder.control.0 * count.min(shown_rows) as f32));
                let list = list.build().py(space::XXS).child(rows);
                Some(list.into_any_element())
            }
        };
        let (wide, held_by, off): (gpui::Length, _, _) = match out_from {
            None => (over.size.width.into(), Anchor::TopLeft, Rems(0.)),
            Some((corner, wide)) => {
                let (held_by, off) = match corner {
                    Anchor::TopLeft => (Anchor::BottomLeft, -OFF_ITS_CONTROL),
                    Anchor::TopRight => (Anchor::BottomRight, -OFF_ITS_CONTROL),
                    Anchor::BottomRight => (Anchor::TopRight, OFF_ITS_CONTROL),
                    _ => (Anchor::TopLeft, OFF_ITS_CONTROL),
                };
                (wide.into(), held_by, off)
            }
        };
        let frame = div()
            .id(SharedString::from(format!("{id}-frame")))
            .w(wide)
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.background)
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(move |event, window, app| {
                let on_its_picker = over.contains(&event.position);
                if !on_its_picker {
                    dismiss(window, app);
                }
            })
            .child(head)
            .children(body)
            .children(refused);
        let rows = opened.clamp(1, shown_rows) as f32;
        let height_it_opened_with =
            Rems(ladder.control.0 * (1. + rows)) + space::XXS + space::XXS + FRAME_LINES;
        let held = div()
            .id(SharedString::from(format!("{id}-held")))
            .min_h(height_it_opened_with)
            .child(frame);
        crate::deferred(
            crate::anchored()
                .anchor(held_by)
                .position(over.corner(out_from.map_or(Anchor::TopLeft, |(corner, _)| corner)))
                .offset(gpui::point(Rems(0.), off))
                .snap_to_window_with_margin(gpui::Edges::all(space::SM))
                .child(held),
        )
    }
}

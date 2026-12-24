//! The picker: a field-like control naming the picked choice that opens, over the page at its place,
//! a search field above every choice a view holds, each typed word narrowing them. A list read from
//! data, which grows (providers, nodes), is a picker; a fixed few known when the view is written is a `segmented`.
use std::ops::Range;
use std::rc::Rc;

use super::{Ladder, composite, focus_shown, icon, space};
use crate::methods::Haptic;
use crate::prelude::*;
use crate::wire::keyboard::{Key, Named};
use crate::wire::{self, TextChange};
use crate::{
    App, Bounds, Deferred, Div, ElementId, FontWeight, Input, KeyDownEvent, Pixels, Rems, Stateful,
    TextField, UniformListScrollHandle, Window,
};

const SHOWN_ROWS: usize = 12;

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Moved = Rc<dyn Fn(usize, &mut Window, &mut App)>;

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
                .text_type(ladder.caption)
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
            .border_color(theme.border_strong)
            .bg(theme.background)
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .whitespace_nowrap()
            .cursor_pointer()
            .on_click(move |_, window, app| clicked(window, app))
            .on_key_down(keyed)
            .child(div().flex_1().min_w_0().truncate().child(shown))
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
        picked: false,
        click: Rc::new(click),
    }
}

impl PickerChoice {
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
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
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(caption)
        });
        let words = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .when(self.picked, |words| words.font_weight(FontWeight::MEDIUM))
            .child(self.label.clone());
        div()
            .id(self.id.clone())
            .w_full()
            .h(ladder.control)
            .px(space::LG)
            .flex()
            .items_center()
            .gap(space::SM)
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface))
            .when(active, |row| row.bg(theme.surface_raised))
            .aria_selected(self.picked)
            .aria_label(self.label.clone())
            .child(div().w(ladder.icon_row).flex_none().children(mark))
            .child(words)
            .children(caption)
    }
}

/// A [`picker`]'s open list being built.
pub struct PickerList {
    id: SharedString,
    label: SharedString,
    over: Bounds<Pixels>,
    search: TextField,
    scroll: UniformListScrollHandle,
    placeholder: Option<SharedString>,
    ladder: Ladder,
    theme: Theme,
    choices: Vec<PickerChoice>,
    active: usize,
    on_move: Option<Moved>,
    on_dismiss: Option<Act>,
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
        search: search.clone(),
        scroll: scroll.clone(),
        placeholder: None,
        ladder: *ladder,
        theme: *theme,
        choices: Vec::new(),
        active: 0,
        on_move: None,
        on_dismiss: None,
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

    pub fn choice(mut self, choice: PickerChoice) -> Self {
        self.choices.push(choice);
        self
    }

    pub fn active(mut self, index: usize) -> Self {
        self.active = index;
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
}

fn claimed(key: Named) -> wire::KeyClaim {
    wire::KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

impl IntoElement for PickerList {
    type Element = Deferred;

    fn into_element(self) -> Deferred {
        let Self {
            id,
            label,
            over,
            search,
            scroll,
            placeholder,
            ladder,
            theme,
            choices,
            active,
            on_move,
            on_dismiss,
        } = self;
        let typed = search.text().to_lowercase();
        let words: Vec<String> = typed.split_whitespace().map(str::to_owned).collect();
        let matches: Rc<[PickerChoice]> = choices
            .into_iter()
            .filter(|choice| choice.holds(&words))
            .collect();
        let count = matches.len();
        let last = count.saturating_sub(1);
        let active = active.min(last);
        let moved: Moved = on_move.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let dismiss: Act = on_dismiss.unwrap_or_else(|| Rc::new(|_, _| {}));
        let stepped = {
            let (moved, scroll) = (moved.clone(), scroll.clone());
            Rc::new(move |index: usize, window: &mut Window, app: &mut App| {
                scroll.scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                moved(index, window, app)
            })
        };
        let keys = {
            let (stepped, dismiss) = (stepped.clone(), dismiss.clone());
            move |event: &KeyDownEvent, window: &mut Window, app: &mut App| match event
                .keystroke
                .key
                .as_str()
            {
                "up" => stepped(active.saturating_sub(1), window, app),
                "down" => stepped((active + 1).min(last), window, app),
                "escape" => dismiss(window, app),
                _ => {}
            }
        };
        let retyped = {
            let stepped = stepped.clone();
            move |_: &TextChange, window: &mut Window, app: &mut App| stepped(0, window, app)
        };
        let submitted = {
            let matches = matches.clone();
            move |_: &(), window: &mut Window, app: &mut App| {
                if let Some(choice) = matches.get(active) {
                    (choice.click)(window, app);
                }
            }
        };
        let words_shown = placeholder.unwrap_or_else(|| label.clone());
        let input = Input::new(picker_search(&id), &search, words_shown.to_string())
            .placeholder(words_shown.to_string())
            .claims([Named::ArrowUp, Named::ArrowDown, Named::Escape].map(claimed))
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
        let body = match count {
            0 => div()
                .id(SharedString::from(format!("{id}-none")))
                .h(ladder.control)
                .px(space::LG)
                .flex()
                .items_center()
                .text_type(ladder.body)
                .text_color(theme.muted)
                .child(format!("Nothing matches “{}”", search.text().trim()))
                .into_any_element(),
            _ => {
                let pressed = matches.clone();
                let list = composite(
                    SharedString::from(format!("{id}-choices")),
                    Role::ListBox,
                    label,
                )
                .active(active, count)
                .track_scroll(&scroll)
                .on_move(move |index, window, app| moved(index, window, app))
                .on_press(move |press, window, app| {
                    let choice = &pressed[press.index];
                    if app.touch() && !choice.picked {
                        app.host().feel_for_the_view(Haptic::Touch);
                    }
                    (choice.click)(window, app);
                });
                let items = list.items();
                let paint = move |range: Range<usize>, _: &mut Window, _: &mut App| {
                    range
                        .map(|index| {
                            let row = matches[index].drawn(index == active, ladder, theme);
                            items
                                .item(index, row, Role::ListBoxOption)
                                .into_any_element()
                        })
                        .collect::<Vec<_>>()
                };
                let rows =
                    crate::uniform_list(SharedString::from(format!("{id}-rows")), count, paint)
                        .track_scroll(&scroll)
                        .h(Rems(ladder.control.0 * count.min(SHOWN_ROWS) as f32));
                list.build().py(space::XXS).child(rows).into_any_element()
            }
        };
        let frame = div()
            .id(SharedString::from(format!("{id}-frame")))
            .w(over.size.width)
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
            .child(body);
        crate::deferred(
            crate::anchored()
                .position(over.origin)
                .snap_to_window_with_margin(gpui::Edges::all(space::SM))
                .child(frame),
        )
    }
}

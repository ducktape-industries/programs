//! What the sidebar draws: Starred, then the mode picker and the + button over the list of the way
//! it shows, the item rows of Linear, the lines of Workspace and Resources, and the menu.
use std::rc::Rc;

use view::design::{self, Ladder};
use view::prelude::*;
use view::preview::PreviewBody;
use view::{Anchor, AnchoredPositionMode, AnyElement, Div, Edges, FontWeight, Stateful};

use crate::model::{self, OpenItem};
use crate::resources::{self, Line, Raise, Raised, Wears};
use crate::workspace::Holder;
use crate::{
    LIST, LOADING, MENU, Menu, Mode, NAMING, Naming, Offer, STARRED, Shown, Sidebar, Spot, Writing,
    spot_of,
};

/// One entry of Linear's list: a section's head, or an item's row.
enum Entry<'a> {
    Head(&'static str, &'static str),
    Row { key: &'a String, item: &'a OpenItem },
}

impl Entry<'_> {
    fn spot(&self) -> Option<Spot> {
        match self {
            Entry::Head(..) => None,
            Entry::Row { key, .. } => Some(Spot::Row((*key).clone())),
        }
    }

    fn drawn(&self) -> Option<String> {
        match self {
            Entry::Head(..) => None,
            Entry::Row { key, .. } => Some((*key).clone()),
        }
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::POINTER;
        let row = ladder.row_tall.to_pixels(window.rem_size());
        let fits = (window.viewport_size().height / row).floor() as u32;
        if fits != self.fits {
            self.fits = fits;
            self.refit(cx);
        }
        let starred = self.starred(&ladder, &theme, cx);
        let head = self.head(&ladder, &theme, cx);
        let body = match self.mode {
            Mode::Workspace => {
                let lines = self.workspace_lines();
                self.lines(lines, &ladder, &theme, cx).into_any_element()
            }
            Mode::Resources => {
                let lines = self.resource_lines();
                self.lines(lines, &ladder, &theme, cx).into_any_element()
            }
            Mode::Linear => self.items(&ladder, &theme, cx).into_any_element(),
        };
        let column = div()
            .id("sidebar")
            .role(view::Role::Group)
            .aria_label("Sidebar")
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .on_hover(cx.listener(|view, over: &bool, _, cx| {
                if !*over {
                    view.close_preview(cx);
                }
            }))
            .children(starred)
            .child(head)
            .child(body);
        let popup = (self.menu.as_ref()).and_then(|menu| self.popup(menu, &ladder, &theme, cx));
        let close = cx.listener(|view, _: &(), window, cx| view.close_menu(window, cx));
        let overlay = modal_overlay("sidebar-menu-overlay", "New", column, popup).on_dismiss(close);
        div()
            .id("sidebar-root")
            .size_full()
            .child(overlay)
            .children(self.preview_card(&theme))
    }
}

impl Sidebar {
    fn head(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let picked = Mode::ALL.iter().position(|mode| *mode == self.mode);
        let choices = [
            ("mode-workspace", "Workspace"),
            ("mode-linear", "Linear"),
            ("mode-resources", "Resources"),
        ]
        .map(|(id, label)| (ElementId::from(id), SharedString::from(label)));
        let pick = cx.processor(|view, index: usize, _, cx| view.pick_mode(index, cx));
        let modes = design::segmented(
            "sidebar-mode",
            "Sidebar mode",
            ladder,
            theme,
            picked,
            choices,
            pick,
        );
        let opens =
            cx.listener(|view, _: &ClickEvent, window, cx| view.open_menu(None, None, window, cx));
        let new = design::icon_button(
            "sidebar-new",
            design::icon("plus", ladder.icon),
            "New",
            ladder,
            theme,
            opens,
        );
        let waits =
            (self.menu.as_ref()).is_some_and(|menu| menu.folder.is_none() & menu.at.is_none());
        let new = div()
            .relative()
            .child(new)
            .when(waits, |new| new.child(self.anchor(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::SM)
            .py(design::space::XS)
            .child(modes.flex_1())
            .child(new)
    }

    fn anchor(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let placed = cx.listener(|view, bounds: &Bounds<Pixels>, window, cx| {
            view.place_menu(*bounds, window, cx)
        });
        sensor("sidebar-menu-anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    }

    fn list(
        &self,
        id: &'static str,
        label: &'static str,
        spots: Vec<Spot>,
        at: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let spots: Rc<[Spot]> = spots.into();
        let (moved, pressed, keyed) = (spots.clone(), spots.clone(), spots.clone());
        let keys = cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            view.key_down(event, &keyed, window, cx)
        });
        design::composite(id, view::Role::ListBox, label)
            .active(at.unwrap_or(0), spots.len())
            .on_move(cx.processor(move |view, index: usize, _, cx| {
                if let Some(spot) = moved.get(index) {
                    view.pick(spot.clone(), cx);
                }
            }))
            .on_press(cx.processor(move |view, index: usize, _, cx| {
                if let Some(spot) = pressed.get(index) {
                    view.press(spot, cx);
                }
            }))
            .build()
            .on_key_down(keys)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
    }

    fn entries(&self) -> Vec<Entry<'_>> {
        let mut entries = Vec::new();
        let open: Vec<_> = (self.rows.shown().into_iter())
            .filter(|(_, item)| !item.favourite)
            .collect();
        if !open.is_empty() {
            entries.push(Entry::Head("open", "Open"));
            entries.extend(open.into_iter().map(|(key, item)| Entry::Row { key, item }));
        }
        entries
    }

    fn items(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let front = model::front(&self.windows);
        let entries = self.entries();
        let spots: Vec<Spot> = entries.iter().filter_map(Entry::spot).collect();
        let at = self.picked_at(&spots);
        let drawn: Rc<[String]> = entries.iter().filter_map(Entry::drawn).collect();
        let mut index = 0;
        let mut children: Vec<AnyElement> = Vec::new();
        for entry in &entries {
            let child = match entry {
                Entry::Head(id, label) => {
                    design::section_head(*id, *label, ladder, theme).into_any_element()
                }
                Entry::Row { key, item } => {
                    index += 1;
                    let active = Some(index - 1) == at;
                    let row = self.item_row(key, item, front.as_deref(), 0, active, cx);
                    row.into_any_element()
                }
            };
            children.push(child);
        }
        let list = self.list(LIST, "Sidebar", spots, at, cx);
        self.dragged(list, drawn, cx).children(children)
    }

    fn starred(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let starred: Vec<(&String, &OpenItem)> = (self.rows.shown().into_iter())
            .filter(|(_, item)| item.favourite)
            .collect();
        if starred.is_empty() {
            return None;
        }
        let front = model::front(&self.windows);
        let spots: Vec<Spot> = (starred.iter())
            .map(|(key, _)| Spot::Row((*key).clone()))
            .collect();
        let at = self.picked_at(&spots);
        let drawn: Rc<[String]> = starred.iter().map(|(key, _)| (*key).clone()).collect();
        let mut children =
            vec![design::section_head("starred", "Starred", ladder, theme).into_any_element()];
        for (index, (key, item)) in starred.iter().enumerate() {
            let row = self.item_row(key, item, front.as_deref(), 0, Some(index) == at, cx);
            children.push(row.into_any_element());
        }
        let list = self.list(STARRED, "Starred", spots, at, cx);
        Some(self.dragged(list, drawn, cx).flex_none().children(children))
    }

    fn dragged(
        &self,
        list: Stateful<Div>,
        drawn: Rc<[String]>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (held, over) = (drawn.clone(), drawn);
        let hold = cx.listener(move |view, event: &MouseDownEvent, _, _| {
            view.hold_row(event.position, &held)
        });
        let drag =
            cx.listener(
                move |view, event: &MouseMoveEvent, _, cx| match event.pressed_button {
                    Some(MouseButton::Left) => view.drag_row(event.position, &over, cx),
                    _ => view.put_down(cx),
                },
            );
        let land = cx.listener(|view, _: &MouseUpEvent, _, cx| view.drop_row(cx));
        list.on_mouse_down(MouseButton::Left, hold)
            .on_mouse_move(drag)
            .on_mouse_up(MouseButton::Left, land)
    }

    fn naming_row(
        &self,
        writing: &Writing,
        depth: usize,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let named = cx.listener(|view, _: &(), window, cx| view.named(window, cx));
        let label = match writing.naming {
            Naming::NewFolder(_) | Naming::Rename(_) => "Folder name",
            Naming::Describe(_) => "What goes in this folder",
        };
        let field = view::Input::new(NAMING, &writing.field, label)
            .on_submit(named)
            .flex_1();
        let row = design::sidebar_folder("folder-naming-row", true, depth, ladder, theme)
            .aria_label(label)
            .aria_selected(true)
            .child(field);
        design::item(row, view::Role::ListBoxOption, true).into_any_element()
    }

    fn item_row(
        &self,
        key: &str,
        item: &OpenItem,
        front: Option<&str>,
        depth: usize,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.item_link(item);
        let wears = self.wears(front, &item.program, &item.item);
        let star_key = key.to_owned();
        let remove_key = key.to_owned();
        let (star, star_name) = match item.favourite {
            true => ("star-off", "Unstar"),
            false => ("star", "Star"),
        };
        let title = item.shown_title();
        let placed_key = key.to_owned();
        let heard = cx.listener(move |view, bounds: &Bounds<Pixels>, _, _| {
            view.drawn_rows.insert(placed_key.clone(), *bounds);
        });
        let placed = sensor(format!("bounds-{key}"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard);
        let hovered = key.to_owned();
        let hover = cx.listener(move |view, over: &bool, _, cx| {
            if *over {
                view.preview(&hovered, cx);
                view.pick(Spot::Row(hovered.clone()), cx);
            }
        });
        let row_id = SharedString::from(format!("row-{key}"));
        let mut row = resources::item_row(row_id, wears, active, depth, ladder, &theme)
            .aria_selected(wears.front)
            .relative()
            .child(placed)
            .on_hover(hover);
        let opens = div()
            .id(SharedString::from(format!("open-{key}")))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)));
        let icon = self.icon(&item.program);
        let opens = resources::face(opens, key, &icon, &title, wears, ladder, &theme);
        row = row.child(pressable(opens, title));
        if let Some(after) = self.landing(key) {
            let edged = match after {
                true => row.border_b_2(),
                false => row.border_t_2(),
            };
            row = edged.border_color(theme.accent);
        }
        let stars = div()
            .id(SharedString::from(format!("star-{key}")))
            .cursor_pointer()
            .child(design::icon(star, ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.star(&star_key, cx)));
        let removes = div()
            .id(SharedString::from(format!("remove-{key}")))
            .cursor_pointer()
            .child(design::icon("x", ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.remove(&remove_key, cx)));
        let row = row
            .child(pressable(stars, star_name))
            .child(pressable(removes, "Remove"));
        design::item(row, view::Role::ListBoxOption, active)
    }

    fn wears(&self, front: Option<&str>, program: &str, item: &str) -> Wears {
        let key = model::open_key(program, item);
        Wears {
            front: front == Some(key.as_str()),
            unread: self.rows.is_unread(program, item),
        }
    }

    fn lines(
        &self,
        lines: Vec<(usize, Line)>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let line_spots: Rc<[Option<Spot>]> = lines.iter().map(|(_, line)| spot_of(line)).collect();
        let spots: Vec<Spot> = line_spots.iter().flatten().cloned().collect();
        let picked = self.picked.clone();
        let at = self.picked_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(|(_, line)| line.id()).collect();
        let (raised, drawn) = (line_spots.clone(), ids.clone());
        let raise: Raise = Rc::new(cx.listener(
            move |view, raise: &Raised, window, cx| match raise {
                Raised::Pressed(at) => {
                    if let Some(Some(spot)) = raised.get(*at) {
                        view.press(spot, cx);
                    }
                }
                Raised::Hovered(at) => {
                    if let Some(Some(spot)) = raised.get(*at) {
                        view.pick(spot.clone(), cx);
                    }
                }
                Raised::Folded(at) => {
                    if let Some(Some(Spot::Filed(address))) = raised.get(*at) {
                        view.toggle_held(Holder::Entry(address.clone()), cx);
                    }
                }
                Raised::Menu(at, point) => {
                    if let Some(Some(Spot::Folder(folder))) = raised.get(*at) {
                        view.open_menu(Some(*folder), Some(*point), window, cx);
                    }
                }
                Raised::Drawn(at, bounds) => {
                    if let Some(id) = drawn.get(*at) {
                        view.drawn_rows.insert(id.clone(), *bounds);
                    }
                }
            },
        ));
        let front = model::front(&self.windows);
        let mut children: Vec<AnyElement> = Vec::new();
        for (index, (depth, line)) in lines.iter().enumerate() {
            let renamed = match (line, self.naming.as_ref()) {
                (Line::Naming, Some(writing)) => Some(writing),
                (Line::Folder { folder, .. }, Some(writing)) => match writing.naming {
                    Naming::Rename(named) | Naming::Describe(named) if named == *folder => {
                        Some(writing)
                    }
                    _ => None,
                },
                _ => None,
            };
            if let Some(writing) = renamed {
                children.push(self.naming_row(writing, *depth, ladder, theme, cx));
                continue;
            }
            let active = line_spots[index].is_some() & (line_spots[index] == picked);
            let landing = self.lands_on_line(&ids[index]);
            let wears = match line {
                Line::Filed { program, item, .. } | Line::Entry { program, item, .. } => {
                    self.wears(front.as_deref(), program, item)
                }
                _ => Wears::default(),
            };
            children.push(resources::line(
                index, *depth, line, active, landing, wears, ladder, theme, &raise,
            ));
        }
        let list = self.list(LIST, "Sidebar", spots, at, cx);
        self.dragged(list, ids, cx).children(children)
    }

    fn preview_card(&self, theme: &Theme) -> Option<AnyElement> {
        let previewing = self.previewing.as_ref()?;
        let bounds = self.drawn_rows.get(&previewing.key)?;
        let item = self.rows.open.get(&previewing.key)?;
        let (title, caption, said) = match &previewing.shown {
            Shown::Reading => (item.shown_title(), LOADING.to_owned(), None),
            Shown::Unread => (item.shown_title(), String::new(), None),
            Shown::Read(preview) => (
                preview.title.clone(),
                preview.caption.clone(),
                said(&preview.body),
            ),
        };
        let said = said.map(|said| {
            div()
                .pt(design::space::XS)
                .border_t_1()
                .border_color(theme.border)
                .child(said)
        });
        let card = div()
            .id("sidebar-preview")
            .role(view::Role::Group)
            .aria_label(title.clone())
            .w(design::widths::DETAIL)
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .shadow_lg()
            .occlude()
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(
                div()
                    .text_size(design::text::CAPTION)
                    .text_color(theme.muted)
                    .child(caption),
            )
            .children(said);
        let beside = anchored()
            .position(bounds.top_right())
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window_with_margin(Edges::all(design::space::SM))
            .anchor(Anchor::TopLeft)
            .child(card);
        Some(deferred(beside).into_any_element())
    }

    fn popup(
        &self,
        menu: &Menu,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<design::Menu> {
        let at = menu.at?;
        let moved = cx.processor(|view, index: usize, _, cx| view.move_in_menu(index, cx));
        let label = match menu.folder {
            Some(_) => "Folder",
            None => "New",
        };
        let popup = design::menu(MENU, label, at, theme)
            .active(menu.active)
            .on_move(moved);
        let offers = self.offers(menu).into_iter();
        Some(offers.fold(popup, |popup, offer| {
            let (slug, label, glyph) = match offer {
                Offer::NewFolder => ("folder".to_owned(), "New folder".to_owned(), "folder"),
                Offer::New(at) => {
                    let made = (self.creatables.rows.get(at))
                        .map_or_else(String::new, |row| row.label.to_lowercase());
                    (format!("new-{made}"), format!("New {made}"), "plus")
                }
                Offer::Rename => ("rename".to_owned(), "Rename".to_owned(), "pencil"),
                Offer::Describe => ("describe".to_owned(), "Describe".to_owned(), "info"),
                Offer::Delete => ("delete".to_owned(), "Delete".to_owned(), "trash-2"),
            };
            let run = cx.listener(move |view, _: &ClickEvent, window, cx| {
                view.run_offer(offer, window, cx)
            });
            let item =
                design::menu_item(format!("{MENU}/{slug}"), label, ladder, theme, run).icon(glyph);
            popup.item(match offer {
                Offer::Delete => item.danger(),
                Offer::NewFolder | Offer::New(_) | Offer::Rename | Offer::Describe => item,
            })
        }))
    }
}

fn said(body: &PreviewBody) -> Option<String> {
    match body {
        PreviewBody::Words(said) => Some(said.clone()),
        PreviewBody::Lines { lines, .. } => Some(lines.join("\n")),
        PreviewBody::Nothing | PreviewBody::Page | PreviewBody::Op { .. } => None,
    }
}

fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(view::Role::Button).aria_label(name).focusable()
}

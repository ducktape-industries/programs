//! What the sidebar draws: the mode picker and the + button over the list of the way it shows, the
//! group heads and item rows of Group and Linear, Resources with its bands, and the menu.
use std::rc::Rc;

use view::design::{self, Ladder};
use view::prelude::*;
use view::preview::PreviewBody;
use view::{Anchor, AnchoredPositionMode, AnyElement, BackEvent, Div, Edges, FontWeight, Stateful};

use crate::model::{self, OpenItem, Sections};
use crate::resources::{self, Raise, Raised};
use crate::{LIST, LOADING, MENU, Menu, Mode, NAMING, Offer, Shown, Sidebar, Spot, spot_of};

/// One entry of a list: a section's head, a group's head, or an item's row, `depth` groups in.
enum Entry<'a> {
    Head(&'static str, &'static str),
    Group {
        id: u64,
        depth: usize,
    },
    Row {
        key: &'a String,
        item: &'a OpenItem,
        depth: usize,
    },
}

impl Entry<'_> {
    fn spot(&self) -> Option<Spot> {
        match self {
            Entry::Head(..) => None,
            Entry::Group { id, .. } => Some(Spot::Group(*id)),
            Entry::Row { key, .. } => Some(Spot::Row((*key).clone())),
        }
    }

    fn drawn(&self) -> Option<String> {
        match self {
            Entry::Head(..) => None,
            Entry::Group { id, .. } => Some(model::group_key(*id)),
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
        let head = self.head(&ladder, &theme, cx);
        let body = match self.mode {
            Mode::Resources => self.resources(&ladder, &theme, cx).into_any_element(),
            Mode::Group | Mode::Linear => self.items(&ladder, &theme, cx).into_any_element(),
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
            .child(head)
            .child(body);
        let popup = (self.menu.as_ref()).and_then(|menu| self.popup(menu, &ladder, &theme, cx));
        let close = cx.listener(|view, _: &(), window, cx| view.close_menu(window, cx));
        let overlay = modal_overlay("sidebar-menu-overlay", "New", column, popup).on_dismiss(close);
        let goes_back = (self.mode == Mode::Resources) & !self.stack.is_empty();
        let back = cx.listener(|view, _: &BackEvent, _, cx| {
            let depth = view.stack.len().saturating_sub(1);
            view.back_to(depth, cx)
        });
        div()
            .id("sidebar-root")
            .size_full()
            .when(goes_back, |root| root.on_back(back))
            .child(overlay)
            .children(self.preview_card(&theme))
    }
}

impl Sidebar {
    fn head(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let picked = Mode::ALL.iter().position(|mode| *mode == self.mode);
        let choices = [
            ("mode-group", "Group"),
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
            (self.menu.as_ref()).is_some_and(|menu| menu.group.is_none() & menu.at.is_none());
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

    fn list(&self, spots: Vec<Spot>, at: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let spots: Rc<[Spot]> = spots.into();
        let (moved, pressed, keyed) = (spots.clone(), spots.clone(), spots.clone());
        let keys = cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            view.key_down(event, &keyed, window, cx)
        });
        design::composite(LIST, view::Role::ListBox, "Sidebar")
            .active(at, spots.len())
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

    fn entries<'a>(&'a self, sections: &Sections<'a>) -> Vec<Entry<'a>> {
        let mut entries = Vec::new();
        let (starred, open): (Vec<_>, Vec<_>) = match self.mode {
            Mode::Linear => (self.rows.shown().into_iter()).partition(|(_, item)| item.favourite),
            _ => (sections.starred.clone(), sections.open.clone()),
        };
        if !starred.is_empty() {
            entries.push(Entry::Head("starred", "Starred"));
            let rows = starred.into_iter().map(|(key, item)| Entry::Row {
                key,
                item,
                depth: 0,
            });
            entries.extend(rows);
        }
        if self.mode == Mode::Group {
            self.groups_under(None, 0, sections, &mut entries);
        }
        if !open.is_empty() {
            entries.push(Entry::Head("open", "Open"));
            let rows = open.into_iter().map(|(key, item)| Entry::Row {
                key,
                item,
                depth: 0,
            });
            entries.extend(rows);
        }
        entries
    }

    fn groups_under<'a>(
        &'a self,
        parent: Option<u64>,
        depth: usize,
        sections: &Sections<'a>,
        entries: &mut Vec<Entry<'a>>,
    ) {
        for (id, _) in self.rows.children(parent) {
            entries.push(Entry::Group { id, depth });
            if self.folded.contains(&id) {
                continue;
            }
            for &(key, item) in sections.grouped.get(&id).into_iter().flatten() {
                entries.push(Entry::Row {
                    key,
                    item,
                    depth: depth + 1,
                });
            }
            self.groups_under(Some(id), depth + 1, sections, entries);
        }
    }

    fn items(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let front = model::front(&self.windows);
        let sections = self.rows.sections();
        let entries = self.entries(&sections);
        let spots: Vec<Spot> = entries.iter().filter_map(Entry::spot).collect();
        let at = self.picked_at(&spots);
        let drawn: Rc<[String]> = entries.iter().filter_map(Entry::drawn).collect();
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
        let mut index = 0;
        let mut children: Vec<AnyElement> = Vec::new();
        for entry in &entries {
            let child = match entry {
                Entry::Head(id, label) => {
                    design::section_head(*id, *label, ladder, theme).into_any_element()
                }
                Entry::Group { id, depth } => {
                    index += 1;
                    let active = index - 1 == at;
                    self.group_head(*id, *depth, active, &sections, ladder, theme, cx)
                }
                Entry::Row { key, item, depth } => {
                    index += 1;
                    let active = index - 1 == at;
                    let row = self.item_row(key, item, front.as_deref(), *depth, active, cx);
                    row.into_any_element()
                }
            };
            children.push(child);
        }
        self.list(spots, at, cx)
            .on_mouse_down(MouseButton::Left, hold)
            .on_mouse_move(drag)
            .on_mouse_up(MouseButton::Left, land)
            .children(children)
    }

    #[allow(clippy::too_many_arguments)]
    fn group_head(
        &self,
        id: u64,
        depth: usize,
        active: bool,
        sections: &Sections,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(group) = self.rows.groups.get(&id) else {
            return div().into_any_element();
        };
        let folded = self.folded.contains(&id);
        let lit = sections.lit.contains(&id);
        let toggle = cx.listener(move |view, _: &ClickEvent, _, cx| view.fold_group(id, cx));
        let menu = cx.listener(move |view, event: &MouseDownEvent, window, cx| {
            view.open_menu(Some(id), Some(event.position), window, cx)
        });
        let hover = cx.listener(move |view, over: &bool, _, cx| {
            if *over {
                view.pick(Spot::Group(id), cx);
            }
        });
        let drawn_key = model::group_key(id);
        let heard = cx.listener(move |view, bounds: &Bounds<Pixels>, _, _| {
            view.drawn_rows.insert(drawn_key.clone(), *bounds);
        });
        let placed = sensor(format!("bounds-group-{id}"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard);
        let mut row = design::sidebar_folder(format!("group-{id}"), active, depth, ladder, theme)
            .relative()
            .child(placed)
            .cursor_pointer()
            .aria_label(group.name.clone())
            .aria_selected(active)
            .aria_expanded(!folded)
            .on_click(toggle)
            .on_mouse_down(MouseButton::Right, menu)
            .on_hover(hover);
        let naming = self.naming.as_ref().filter(|naming| naming.group == id);
        row = match naming {
            Some(naming) => {
                let named = cx.listener(|view, _: &(), window, cx| view.name_group(window, cx));
                let field = view::Input::new(NAMING, &naming.field, "Group name")
                    .on_submit(named)
                    .flex_1();
                row.child(field)
            }
            None => row.child(design::sidebar_folder_name(group.name.clone(), lit, theme)),
        };
        let lit_folded = lit & folded;
        if lit_folded {
            row = row.child(design::sidebar_mark(format!("group-lit-{id}"), None, theme));
        }
        row = row.child(design::sidebar_fold(
            format!("group-fold-{id}"),
            !folded,
            ladder,
            theme,
        ));
        let landing =
            (self.drag.as_ref()).is_some_and(|drag| drag.onto == Some(model::Onto::Group(id)));
        if landing {
            row = row.border_b_2().border_color(theme.accent);
        }
        let waits =
            (self.menu.as_ref()).is_some_and(|menu| (menu.group == Some(id)) & menu.at.is_none());
        if waits {
            row = row.child(self.anchor(cx));
        }
        design::item(row, view::Role::ListBoxOption, active).into_any_element()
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
        let is_front = front == Some(key);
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
        let unread = self.rows.unread.contains(key);
        let strong = is_front || unread;
        let row_id = SharedString::from(format!("row-{key}"));
        let mut row = design::sidebar_row(row_id, is_front || active, ladder, &theme)
            .aria_selected(is_front)
            .relative()
            .child(placed)
            .on_hover(hover);
        if depth > 0 {
            row = row.pl(design::sidebar_indent(depth));
        }
        let mut opens = div()
            .id(SharedString::from(format!("open-{key}")))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)));
        if let Some(icon) = self.icon(&item.program) {
            let drawn = view::svg().path(icon).size(ladder.icon_row).flex_none();
            opens = opens.child(design::sidebar_lead(drawn, strong, &theme));
        }
        opens = opens.child(
            design::sidebar_title(title.clone(), strong, &theme)
                .flex_1()
                .min_w_0(),
        );
        if unread {
            let mark = SharedString::from(format!("unread-{key}"));
            opens = opens.child(design::sidebar_mark(mark, None, &theme));
        }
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

    fn resources(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let front = model::front(&self.windows);
        let starred: Vec<(&String, &OpenItem)> = (self.rows.shown().into_iter())
            .filter(|(_, item)| item.favourite)
            .collect();
        let lines = self.resource_lines();
        let line_spots: Rc<[Spot]> = lines.iter().map(spot_of).collect();
        let spots: Vec<Spot> = (starred.iter())
            .map(|(key, _)| Spot::Row((*key).clone()))
            .chain(line_spots.iter().cloned())
            .collect();
        let at = self.picked_at(&spots);
        let raised = line_spots.clone();
        let raise: Raise = Rc::new(cx.listener(move |view, raise: &Raised, _, cx| match raise {
            Raised::Pressed(at) => {
                if let Some(spot) = raised.get(*at) {
                    view.press(spot, cx);
                }
            }
            Raised::Hovered(at) => {
                if let Some(spot) = raised.get(*at) {
                    view.pick(spot.clone(), cx);
                }
            }
            Raised::Band(depth) => view.back_to(*depth, cx),
        }));
        let mut children: Vec<AnyElement> = Vec::new();
        if !starred.is_empty() {
            children
                .push(design::section_head("starred", "Starred", ladder, theme).into_any_element());
        }
        for (index, (key, item)) in starred.iter().enumerate() {
            let row = self.item_row(key, item, front.as_deref(), 0, index == at, cx);
            children.push(row.into_any_element());
        }
        let level = self.level_id();
        for (index, line) in lines.iter().enumerate() {
            let active = starred.len() + index == at;
            children.push(resources::line(
                &level, index, line, active, ladder, theme, &raise,
            ));
        }
        let list = self.list(spots, at, cx).children(children);
        let depth = u32::try_from(self.stack.len()).unwrap_or(u32::MAX);
        let page = div()
            .id(SharedString::from(format!("level-{level}")))
            .page_depth(depth)
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(list);
        let bands = resources::bands(&self.bands(), ladder, theme, &raise);
        div().flex().flex_1().min_h_0().child(bands).child(page)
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
        let label = match menu.group {
            Some(_) => "Group",
            None => "New",
        };
        let popup = design::menu(MENU, label, at, theme)
            .active(menu.active)
            .on_move(moved);
        let offers = self.offers(menu).into_iter();
        Some(offers.fold(popup, |popup, offer| {
            let (slug, label, glyph) = match offer {
                Offer::NewGroup => ("group".to_owned(), "New group".to_owned(), "folder"),
                Offer::New(at) => {
                    let made = (self.creatables.rows.get(at))
                        .map_or_else(String::new, |row| row.label.to_lowercase());
                    (format!("new-{made}"), format!("New {made}"), "plus")
                }
                Offer::Rename => ("rename".to_owned(), "Rename".to_owned(), "pencil"),
                Offer::Delete => ("delete".to_owned(), "Delete".to_owned(), "trash-2"),
            };
            let run = cx.listener(move |view, _: &ClickEvent, window, cx| {
                view.run_offer(offer, window, cx)
            });
            let item =
                design::menu_item(format!("{MENU}/{slug}"), label, ladder, theme, run).icon(glyph);
            popup.item(match offer {
                Offer::Delete => item.danger(),
                Offer::NewGroup | Offer::New(_) | Offer::Rename => item,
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

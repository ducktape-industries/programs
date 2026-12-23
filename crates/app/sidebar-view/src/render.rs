//! What the sidebar draws: Now, Desk, then the mode picker and the + button over the lines of Workspace
//! or Resources, and the menu.
use std::rc::Rc;

use files_sealed::settings::Shared;
use view::design::{self, Ladder};
use view::prelude::*;
use view::preview::PreviewBody;
use view::{
    Anchor, AnchoredPositionMode, AnyElement, Div, Edges, FontWeight, Rems, ResizeHandle, Stateful,
    relative,
};

use crate::model::OpenItem;
use crate::resources::{self, Line, Raise, Raised, Wears};
use crate::tidy::End;
use crate::workspace::Holder;
use crate::{
    DESK, LIST, LOADING, Longer, MENU, Menu, Mode, NAMING, Naming, Offer, Shown, Sidebar, Spot,
    Target, Writing, spot_of, target_of,
};

pub(crate) type Menus = Rc<[Option<(String, Target)>]>;

pub(crate) struct Drawn {
    pub(crate) icon: Option<String>,
    pub(crate) tint: Tint,
}

pub(crate) struct OfferFace {
    pub(crate) slug: String,
    pub(crate) label: String,
    pub(crate) glyph: &'static str,
    pub(crate) danger: bool,
}

pub(crate) const DESK_STARTED_AGAIN: &str = "Your Desk started again";
pub(crate) const DESK_STARTED_AGAIN_WHY: &str =
    "No device of yours could open the old one, so what only it held is gone.";

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        self.desk_row = ladder.row.to_pixels(window.rem_size());
        let row = ladder.row_tall.to_pixels(window.rem_size());
        let fits = cx.measure(move |size| (size.height / row).floor() as u32);
        if fits != self.fits {
            self.fits = fits;
            self.refit(cx);
        }
        if ladder.touch {
            return self.phone(&theme, &ladder, cx);
        }
        let started_again = self.started_again(&theme, cx);
        let now = self.happening(&ladder, &theme, cx);
        let desk = self.desk(&ladder, &theme, cx);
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
            .children(started_again)
            .children(now)
            .children(desk)
            .children(self.day_line(&ladder, &theme, cx))
            .child(head)
            .child(body);
        let popup = (self.menu.as_ref()).and_then(|menu| self.popup(menu, &ladder, &theme, cx));
        let (label, over) = match self.day_card(&theme, cx) {
            Some(card) => (crate::day::TITLE, Some(card)),
            None => ("New", popup.map(|popup| popup.into_any_element())),
        };
        let close = cx.listener(|view, _: &(), window, cx| view.dismiss(window, cx));
        let overlay = modal_overlay("sidebar-menu-overlay", label, column, over).on_dismiss(close);
        div()
            .id("sidebar-root")
            .size_full()
            .child(overlay)
            .children(self.preview_card(&theme))
            .into_any_element()
    }
}

impl Sidebar {
    fn head(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let picked = Mode::ALL.iter().position(|mode| *mode == self.mode);
        let choices = [
            ("mode-workspace", "Workspace"),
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
        let opens = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.open_menu(Target::Folder(None), None, window, cx)
        });
        let new = design::icon_button(
            "sidebar-new",
            design::icon("plus", ladder.icon),
            "New",
            ladder,
            theme,
            opens,
        );
        let waits = (self.menu.as_ref())
            .is_some_and(|menu| (menu.target == Target::Folder(None)) & menu.at.is_none());
        let new = div()
            .relative()
            .child(new)
            .when(waits, |new| new.child(self.anchor(cx)));
        let drawn = self.desk_sensor(
            "sidebar-modes-drawn",
            |view, bounds| view.desk_drawn.modes = bounds,
            cx,
        );
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::SM)
            .py(design::space::XS)
            .child(drawn)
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

    pub(crate) fn list(
        &self,
        id: &'static str,
        label: &'static str,
        spots: Vec<Spot>,
        menus: Menus,
        at: Option<usize>,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, design::Items) {
        let spots: Rc<[Spot]> = spots.into();
        let (moved, pressed, keyed) = (spots.clone(), spots.clone(), spots.clone());
        let named = menus.clone();
        let keys = cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            view.key_down(event, &keyed, &menus, window, cx)
        });
        let list = design::composite(id, view::Role::ListBox, label)
            .active(at.unwrap_or(0), spots.len())
            .on_move(cx.processor(move |view, index: usize, _, cx| {
                if let Some(spot) = moved.get(index) {
                    view.pick(spot.clone(), cx);
                }
            }))
            .on_press(cx.listener(move |view, press: &design::Press, window, cx| {
                if let ClickEvent::Touch(touch) = &press.click {
                    let target =
                        (named.get(press.index).cloned().flatten()).map(|(_, target)| target);
                    match (touch.long_press, target, pressed.get(press.index)) {
                        (true, Some(target), _) => view.open_menu(target, None, window, cx),
                        (false, _, Some(spot)) => view.press(spot, cx),
                        _ => {}
                    }
                    view.picked = None;
                    return;
                }
                let is_a_second_click = press.click.click_count() == 2;
                let item_put_on_desk = match named.get(press.index) {
                    Some(Some((_, Target::Item(item)))) if is_a_second_click => Some(item.clone()),
                    _ => None,
                };
                if let Some(item) = item_put_on_desk {
                    return view.put_on_desk(&item, cx);
                }
                if let Some(spot) = pressed.get(press.index) {
                    view.press(spot, cx);
                }
            }));
        let items = list.items();
        let list = list
            .build()
            .on_key_down(keys)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        (list, items)
    }

    fn desk(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows = self.rows.shown();
        if rows.is_empty() {
            return Vec::new();
        }
        let clears = rows.iter().any(|(_, item)| !item.favourite);
        let whole = self.desk_sensor(
            "sidebar-desk-drawn",
            |view, bounds| view.desk_drawn.whole = bounds,
            cx,
        );
        let desk = div()
            .id("sidebar-desk-group")
            .relative()
            .flex_initial()
            .min_h_0()
            .flex()
            .flex_col()
            .child(whole)
            .child(self.desk_head(clears, ladder, theme, cx));
        if self.desk_folded {
            return vec![desk.into_any_element()];
        }
        let desk = desk.children(self.tidy_status(theme, cx));
        let desk = match self.desk_height {
            Some(height) => desk.h(view::px(height)),
            None => desk.max_h(relative(crate::DESK_SHARE)),
        };
        let shows = self.desk_shows() as usize;
        let known = rows.iter().map(|(key, _)| (*key).clone());
        let came = self.on_desk.turns_of_first(shows, known, cx);
        let more = rows.len() > shows;
        let rows: Vec<(&String, &OpenItem)> = rows.into_iter().take(shows).collect();
        let front = self.rows.front(&self.windows);
        let spots: Vec<Spot> = (rows.iter())
            .map(|(key, _)| Spot::Row((*key).clone()))
            .collect();
        let at = self.picked_at(&spots);
        let drawn: Rc<[String]> = rows.iter().map(|(key, _)| (*key).clone()).collect();
        let menus: Menus = spots.iter().map(|_| None).collect();
        let (list, items) = self.list(DESK, "Desk", spots, menus, at, cx);
        let mut children: Vec<AnyElement> = Vec::new();
        let mut group = None;
        for (index, (key, item)) in rows.iter().enumerate() {
            let shown = item.shown_group();
            if let Some(name) = shown.filter(|_| shown != group) {
                children.push(desk_group(name, theme).into_any_element());
            }
            group = shown;
            let active = Some(index) == at;
            let row = self.item_row(key, item, front.as_deref(), 0, active, cx);
            let row = row.motion(design::appears_in_turn(
                came.get(*key).copied(),
                design::slides(),
            ));
            let row = items.item(index, row, view::Role::ListBoxOption);
            let row = sensor(format!("bounds-{key}"), row).flex_none();
            children.push(row.on_bounds(self.row_heard(key, cx)).into_any_element());
        }
        if more {
            let asked = self.desk_shows();
            let near = cx.listener(move |view, _: &Bounds<Pixels>, _, cx| {
                view.reach(&Longer::Desk, asked, cx)
            });
            let id = Longer::Desk.mark(asked);
            let line = resources::more(id, 0, self.page(ladder), ladder, theme, near);
            children.push(line.into_any_element());
        }
        let list = self.dragged(list, drawn, cx).flex_initial();
        let desk = desk.child(list.children(children));
        vec![
            desk.into_any_element(),
            self.desk_edge(theme, cx).into_any_element(),
        ]
    }

    fn started_again(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let heard = div()
            .id("desk-started-again-heard")
            .flex_none()
            .cursor_pointer()
            .text_size(design::text::CAPTION)
            .text_color(theme.sidebar_foreground)
            .child("Dismiss")
            .on_click(cx.listener(|view, _, _, cx| Shared::heard_started_again(view, cx)));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(design::text::CAPTION)
            .text_color(theme.sidebar_muted)
            .child(
                div()
                    .text_color(theme.sidebar_foreground)
                    .child(DESK_STARTED_AGAIN),
            )
            .child(DESK_STARTED_AGAIN_WHY);
        let note = div()
            .id("desk-started-again")
            .role(view::Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .flex()
            .flex_none()
            .items_start()
            .gap(design::space::SM)
            .px(design::space::SM)
            .py(design::space::XS)
            .child(words)
            .child(pressable(heard, "Dismiss this note about Desk"));
        self.shared.started_again().then_some(note)
    }

    pub(crate) fn page(&self, ladder: &Ladder) -> Rems {
        view::Rems(ladder.row_tall.0 * self.fits.max(1) as f32)
    }

    pub(crate) fn desk_sensor(
        &self,
        id: &'static str,
        heard: fn(&mut Sidebar, Bounds<Pixels>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let heard = cx.listener(move |view, bounds: &Bounds<Pixels>, _, _| heard(view, *bounds));
        sensor(id, div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard)
    }

    fn desk_edge(&self, theme: &Theme, cx: &mut Context<Self>) -> ResizeHandle {
        let store = cx.store();
        design::edge(
            "sidebar-desk-edge",
            "Resize Desk",
            |view: &Sidebar, size| {
                let span = view.desk_span(size.height);
                let held = design::Held::before(span.from, span.least, span.most);
                view.desk_height.map(|_| held)
            },
            theme,
            cx,
            move |view: &mut Sidebar, moved, size| view.size_desk(size.height, moved, &store),
        )
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .h(design::space::SM)
    }

    fn desk_head(
        &self,
        clears: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let unfolded = !self.desk_folded;
        let tidies = (clears | self.tidying().is_some()) & self.tidy.quickchat.runs();
        let tidy = (tidies & unfolded).then(|| self.tidy_head(ladder, theme, cx));
        let clear = (clears & unfolded).then(|| {
            let clear = div()
                .id("desk-clear")
                .cursor_pointer()
                .child(design::sidebar_caption("Clear", theme))
                .on_click(cx.listener(|view, _, _, cx| view.clear(cx)));
            pressable(clear, "Clear")
        });
        let names = div()
            .id("desk-name")
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .aria_expanded(unfolded)
            .child(design::sidebar_folder_name("Desk", false, theme))
            .on_click(cx.listener(|view, _, _, cx| view.fold_desk(cx)));
        let fold = design::sidebar_fold("desk-fold", unfolded, ladder, theme)
            .cursor_pointer()
            .on_click(cx.listener(|view, _, _, cx| view.fold_desk(cx)));
        let drawn = self.desk_sensor(
            "sidebar-desk-head-drawn",
            |view, bounds| view.desk_drawn.head = bounds,
            cx,
        );
        design::sidebar_gap(
            design::sidebar_folder("desk-head", false, 0, ladder, theme),
            true,
        )
        .relative()
        .child(drawn)
        .child(pressable(names, "Desk"))
        .children(tidy)
        .children(clear)
        .child(pressable(fold, "Fold Desk"))
    }

    fn tidy_head(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let words = match self.tidying() {
            Some(_) => "Tidying…",
            None => "Tidy",
        };
        let tidy = div()
            .id("desk-tidy")
            .cursor_pointer()
            .child(design::sidebar_caption(words, theme))
            .on_click(cx.listener(|view, _, window, cx| view.press_tidy(window, cx)));
        let waits = (self.menu.as_ref()).is_some_and(|menu| {
            let tidier = matches!(menu.target, Target::Tidier { .. });
            tidier & menu.at.is_none()
        });
        let pick = div()
            .id("desk-tidier")
            .relative()
            .cursor_pointer()
            .child(design::icon("chevron-down", ladder.icon).text_color(theme.sidebar_muted))
            .on_click(cx.listener(|view, _, window, cx| view.pick_tidier(false, window, cx)))
            .when(waits, |pick| pick.child(self.anchor(cx)));
        div()
            .flex()
            .items_center()
            .child(pressable(tidy, "Tidy Desk"))
            .child(pressable(pick, "Pick who tidies Desk"))
    }

    fn tidy_status(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let stands = self.tidy.quickchat.runs() | self.tidy.undoable;
        if !stands {
            return None;
        }
        let (words, undoes) = match (self.tidying(), self.tidied(), &self.tidy.refused) {
            (Some(tidying), _, _) => {
                let agent = self.agent_name(tidying.agent);
                let words = match self.tidy.in_doubt {
                    true => format!("{agent}: not yet known whether the ask went through"),
                    false => format!("{agent} is tidying in quickchat"),
                };
                (words, false)
            }
            (None, Some(tidied), _) => {
                let agent = self.agent_name(tidied.agent);
                match tidied.end {
                    End::Applied(undo) => {
                        let removed = undo.removed;
                        match self.tidy.undoable {
                            true => (format!("Tidied by {agent} · {removed} removed"), true),
                            false => return None,
                        }
                    }
                    End::Unread(why) => (format!("{agent}'s tidy did not read: {why}"), false),
                    End::Said(words) => (format!("{agent} did not tidy: {words}"), false),
                }
            }
            (None, None, Some((agent, why))) => {
                let agent = self.agent_name(*agent);
                (format!("{agent} was not asked: {why}"), false)
            }
            (None, None, None) => return None,
        };
        let undo = undoes.then(|| {
            let undo = div()
                .id("desk-tidy-undo")
                .cursor_pointer()
                .child(design::sidebar_caption("Undo", theme))
                .on_click(cx.listener(|view, _, _, cx| view.undo_tidy(cx)));
            pressable(undo, "Undo the tidy")
        });
        let line = div()
            .id("desk-tidy-status")
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::SM)
            .py(design::space::XS)
            .child(design::sidebar_caption(words, theme).flex_1().min_w_0())
            .children(undo);
        Some(line)
    }

    fn dragged(
        &self,
        list: Stateful<Div>,
        drawn: Rc<[String]>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (held, over) = (drawn.clone(), drawn);
        let hold = cx.listener(move |view, event: &MouseDownEvent, _, cx| {
            view.hold_row(event.position, &held, cx)
        });
        let drag =
            cx.listener(
                move |view, event: &MouseMoveEvent, _, cx| match event.pressed_button {
                    Some(MouseButton::Left) => view.drag_row(event.position, &over, cx),
                    _ => view.put_down(cx),
                },
            );
        let land = cx.listener(|view, event: &MouseUpEvent, window, cx| {
            view.drop_row(event.position, window, cx)
        });
        list.on_mouse_down(MouseButton::Left, hold)
            .on_mouse_move(drag)
            .on_mouse_up(MouseButton::Left, land)
    }

    fn naming_row(
        &self,
        writing: &Writing,
        depth: usize,
        gap: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let named = cx.listener(|view, _: &(), window, cx| view.named(window, cx));
        let label = match writing.naming {
            Naming::NewFolder(_) | Naming::Rename(_) => "Folder name",
            Naming::NewKept => "Personal Workspace name",
            Naming::Describe(_) => "What goes in this folder",
        };
        let field = view::Input::new(NAMING, &writing.field, label)
            .on_submit(named)
            .flex_1();
        let row = design::sidebar_folder("folder-naming-row", true, depth, ladder, theme);
        let row = design::sidebar_gap(row, gap)
            .aria_label(label)
            .aria_selected(true)
            .child(field);
        design::item(row, view::Role::ListBoxOption, false).into_any_element()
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
        let wears = self.wears(front, &item.program, &item.item);
        let starred = (item.program.clone(), item.item.clone(), item.title.clone());
        let remove_key = key.to_owned();
        let star_name = match item.favourite {
            true => "Unstar",
            false => "Star",
        };
        let title = item.shown_title();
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
            .on_hover(hover);
        let opens = div()
            .id(SharedString::from(format!("open-{key}")))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .cursor_pointer();
        let icon = self.icon(&item.program);
        let place = self.nearest_folder(&item.program, &item.item);
        let opens = resources::face(
            opens,
            key,
            &icon,
            place.as_deref(),
            &title,
            wears,
            ladder,
            &theme,
        );
        row = row.child(opens);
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
            .child(design::struck_icon("star", item.favourite, ladder.icon_row))
            .consumes_click()
            .on_click(cx.listener(move |view, _, _, cx| {
                let (program, item, title) = &starred;
                view.star(program, item, title, cx);
            }));
        let removes = div()
            .id(SharedString::from(format!("remove-{key}")))
            .cursor_pointer()
            .child(design::icon("x", ladder.icon_row))
            .consumes_click()
            .on_click(cx.listener(move |view, _, _, cx| {
                view.remove(&remove_key, cx);
            }));
        row.child(pressable(stars, star_name))
            .child(pressable(removes, "Remove"))
    }

    fn row_heard(
        &self,
        key: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static + use<> {
        let key = key.to_owned();
        cx.listener(move |view, bounds: &Bounds<Pixels>, _, _| {
            view.drawn_rows.insert(key.clone(), *bounds);
        })
    }

    fn wears(&self, front: Option<&str>, program: &str, item: &str) -> Wears {
        let key = self.rows.key(program, item);
        Wears {
            front: front == Some(key.as_str()),
            unread: self.rows.is_unread(program, item),
        }
    }

    pub(crate) fn lines(
        &self,
        lines: Vec<(usize, Line)>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let line_spots: Rc<[Option<Spot>]> = lines.iter().map(|(_, line)| spot_of(line)).collect();
        let spots: Vec<Spot> = line_spots.iter().flatten().cloned().collect();
        let menus: Menus = (lines.iter().zip(line_spots.iter()))
            .filter(|(_, spot)| spot.is_some())
            .map(|((_, line), _)| target_of(line).map(|target| (line.id(), target)))
            .collect();
        let picked = self.picked.clone();
        let at = self.picked_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(|(_, line)| line.id()).collect();
        let items: Rc<[Option<resources::Picked>]> = (lines.iter())
            .map(|(_, line)| resources::picked(line))
            .collect();
        let (raised, drawn) = (line_spots.clone(), ids.clone());
        let raise: Raise = Rc::new(cx.listener(
            move |view, raise: &Raised, window, cx| match raise {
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
                    let target = match (raised.get(*at), items.get(*at)) {
                        (Some(Some(Spot::Folder(folder))), _) => {
                            Some(Target::Folder(Some(*folder)))
                        }
                        (_, Some(Some(item))) => Some(Target::Item(item.clone())),
                        _ => None,
                    };
                    if let Some(target) = target {
                        view.open_menu(target, Some(*point), window, cx);
                    }
                }
                Raised::Drawn(at, bounds) => {
                    if let Some(id) = drawn.get(*at) {
                        view.drawn_rows.insert(id.clone(), *bounds);
                    }
                }
                Raised::Reached(list, asked) => view.reach(list, *asked, cx),
            },
        ));
        let (list, made) = self.list(LIST, "Sidebar", spots, menus, at, cx);
        let front = self.rows.front(&self.windows);
        let gaps = design::sidebar_gaps(
            (lines.iter()).map(|(depth, line)| (*depth, line.opens_a_group())),
        );
        let mut children: Vec<AnyElement> = Vec::new();
        let mut spots_before = 0;
        for (index, (depth, line)) in lines.iter().enumerate() {
            let spot = line_spots[index].as_ref().map(|_| spots_before);
            spots_before += usize::from(spot.is_some());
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
                children.push(self.naming_row(writing, *depth, gaps[index], ladder, theme, cx));
                continue;
            }
            let under_the_cursor = line_spots[index].is_some() & (line_spots[index] == picked);
            let active = under_the_cursor & !ladder.touch;
            let landing = self.lands_on_line(&ids[index]);
            let wears = match line {
                Line::Filed { program, item, .. } | Line::Entry { program, item, .. } => {
                    self.wears(front.as_deref(), program, item)
                }
                _ => Wears::default(),
            };
            children.push(resources::line(
                index,
                *depth,
                line,
                active,
                landing,
                gaps[index],
                wears,
                ladder,
                theme,
                &raise,
                spot,
                &made,
                self.page(ladder),
            ));
        }
        let list = match ladder.touch {
            true => list,
            false => self.dragged(list, ids, cx),
        };
        list.children(children)
    }

    fn preview_card(&self, theme: &Theme) -> Option<AnyElement> {
        let previewing = self.previewing.as_ref()?;
        let bounds = self.drawn_rows.get(&previewing.key)?;
        let item = self.rows.open.get(&previewing.key)?;
        let reading = matches!(previewing.shown, Shown::Reading);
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
            .child({
                let line = div()
                    .id("caption")
                    .text_size(design::text::CAPTION)
                    .text_color(theme.muted)
                    .child(caption.clone());
                match reading {
                    true => design::spinner_after(line, caption, theme),
                    false => line,
                }
            })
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
        let popup = design::menu(MENU, menu.target.label(), at, theme)
            .active(menu.active)
            .on_move(moved);
        let offers = self.offers(menu).into_iter();
        Some(offers.fold(popup, |popup, offer| {
            let face = self.offer_face(menu, offer);
            let run = cx.listener(move |view, _: &ClickEvent, window, cx| {
                view.run_offer(offer, window, cx)
            });
            let item = design::menu_item(
                format!("{MENU}/{}", face.slug),
                face.label,
                ladder,
                theme,
                run,
            )
            .icon(face.glyph);
            popup.item(match face.danger {
                true => item.danger(),
                false => item,
            })
        }))
    }

    pub(crate) fn offer_face(&self, menu: &Menu, offer: Offer) -> OfferFace {
        let (slug, label, glyph) = match offer {
            Offer::NewFolder => ("folder".to_owned(), "New folder".to_owned(), "folder"),
            Offer::NewKept => (
                "personal".to_owned(),
                "New Personal Workspace".to_owned(),
                "lock",
            ),
            Offer::Leave => (
                "leave".to_owned(),
                "Move out, readable by others".to_owned(),
                "lock-open",
            ),
            Offer::Stay => (
                "stay".to_owned(),
                "Keep it in Personal Workspace".to_owned(),
                "lock",
            ),
            Offer::New(at) => {
                let made = (self.creatables.rows.get(at))
                    .map_or_else(String::new, |row| row.label.to_lowercase());
                (format!("new-{made}"), format!("New {made}"), "plus")
            }
            Offer::Rename => ("rename".to_owned(), "Rename".to_owned(), "pencil"),
            Offer::Describe => ("describe".to_owned(), "Describe".to_owned(), "info"),
            Offer::Delete => ("delete".to_owned(), "Delete".to_owned(), "trash-2"),
            Offer::Desk => ("desk".to_owned(), "Put on Desk".to_owned(), "plus"),
            Offer::File => (
                "file".to_owned(),
                "Add to Workspace".to_owned(),
                "folder-plus",
            ),
            Offer::Star => match &menu.target {
                Target::Item(item) if self.rows.is_starred(&item.program, &item.item) => {
                    ("star".to_owned(), "Unstar".to_owned(), "star-off")
                }
                _ => ("star".to_owned(), "Star".to_owned(), "star"),
            },
            Offer::Tidier(at) => {
                let agent = self.tidy.agents.get(at);
                let picked = agent.is_some_and(|agent| Some(agent.agent) == self.tidier());
                let glyph = match picked {
                    true => "check",
                    false => "bot",
                };
                let name = agent.map_or_else(String::new, |agent| agent.name.clone());
                let slug = agent.map_or(0, |agent| agent.agent);
                (format!("tidier-{slug}"), name, glyph)
            }
        };
        OfferFace {
            slug,
            label,
            glyph,
            danger: matches!(offer, Offer::Delete | Offer::Leave),
        }
    }
}

fn said(body: &PreviewBody) -> Option<String> {
    match body {
        PreviewBody::Words(said) => Some(said.clone()),
        PreviewBody::Lines { lines, .. } => Some(lines.join("\n")),
        PreviewBody::Nothing | PreviewBody::Page | PreviewBody::Op { .. } | PreviewBody::Other => {
            None
        }
    }
}

fn desk_group(name: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("desk-group-{name}")))
        .motion(design::slides())
        .flex_none()
        .px(design::space::SM)
        .pt(design::space::SM)
        .child(design::sidebar_caption(name.to_owned(), theme))
}

pub(crate) fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(view::Role::Button).aria_label(name).focusable()
}

//! What the sidebar draws: Now, Desk, then the mode picker and the + button over the lines of Workspace
//! or Resources, and the menu or what Tidy asks.
use std::collections::HashMap;
use std::rc::Rc;

use view::design::{self, Ladder};
use view::prelude::*;
use view::preview::PreviewBody;
use view::wire::{
    Action, KeyClaim,
    keyboard::{Key, Named},
};
use view::{
    Anchor, AnchoredPositionMode, AnyElement, Div, Edges, FontWeight, Rems, ResizeHandle, Stateful,
    relative,
};

use crate::desk::Shown;
use crate::groups::Way;
use crate::menu::{Menu, Naming, Offer, Target, Writing};
use crate::model::{DeskLine, OpenItem};
use crate::picks::{spot_of, target_of};
use crate::resources::{self, Line, Raise, Raised, Wears};
use crate::words::Tongue;
use crate::workspace::Holder;
use crate::{DESK, LIST, LOADING, Longer, MENU, Mode, NAMING, Sidebar, Spot, asking, fits};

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

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let tongue = Tongue::of(window);
        if ladder.touch {
            return self.phone(tongue, &theme, &ladder, cx);
        }
        let notes: Vec<_> = (self.notes())
            .map(|note| self.note(note, &ladder, &theme, cx))
            .collect();
        let now = self.happening(&ladder, &theme, cx);
        let desk = self.desk(tongue, &ladder, &theme, cx);
        let head = self.head(&ladder, &theme, cx);
        let lines = match self.mode {
            Mode::Workspace => self.workspace_lines(),
            Mode::Resources => self.resource_lines(),
        };
        let list = scrolls(self.lines(lines, &ladder, &theme, cx)).flex_1();
        let body = design::carried_within(self, list, cx).flex_1();
        let column = div()
            .id("sidebar")
            .role(view::Role::Group)
            .aria_label("Sidebar")
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .on_hover(cx.listener(|view, over: &bool, _, cx| view.pointed_at(*over, cx)))
            .children(notes)
            .children(now)
            .children(desk)
            .child(head)
            .child(body);
        let popup = (self.over.menu()).and_then(|menu| self.popup(menu, &ladder, &theme, cx));
        let popup = match popup {
            Some(menu) => Some(menu.into_any_element()),
            None => self.ask_popover(tongue, &ladder, &theme, cx),
        };
        let named = match self.over.asking() {
            Some(_) => asking::LABEL,
            None => "New",
        };
        let out = cx.listener(|view, _: &(), window, cx| view.step_out(window, cx));
        let overlay = modal_overlay("sidebar-menu-overlay", named, column, popup).on_dismiss(out);
        div()
            .id("sidebar-root")
            .size_full()
            .child(overlay)
            .children(self.preview_card(&theme))
            .children(self.tells(tongue, cx))
            .into_any_element()
    }
}

fn scrolls(list: Stateful<Div>) -> Stateful<Div> {
    list.min_h_0().overflow_y_scroll()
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
        let waits = (self.over.menu())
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

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn list(
        &self,
        id: &'static str,
        label: &'static str,
        rows: Rc<[String]>,
        spots: Vec<Spot>,
        menus: Menus,
        at: Option<usize>,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, design::Items) {
        let spots: Rc<[Spot]> = spots.into();
        let (moved, pressed, keyed) = (spots.clone(), spots.clone(), spots.clone());
        let named = menus.clone();
        let keys = cx.processor(move |view, event: KeyDownEvent, window, cx| {
            let picked = keyed.get(view.picked_at(&keyed).unwrap_or(0));
            let row = picked.and_then(Spot::row);
            let carried = design::carried_by_keys(view, &rows, row.as_ref(), &event, window, cx);
            carried || view.key_down(&event, &keyed, &menus, window, cx)
        });
        let list = design::composite(id, view::Role::Tree, label)
            .first(keys)
            .active(at.unwrap_or(0), spots.len())
            .on_move(cx.processor(move |view, index: usize, _, cx| {
                if let Some(spot) = moved.get(index) {
                    view.walk_to(spot, cx);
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
        let list = list.build().flex().flex_col();
        (list, items)
    }

    fn desk(
        &self,
        tongue: Tongue,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let kept = self.desk.rows.shown();
        let tidied_away = self.tidy_has_news() | self.undoable().is_some();
        if kept.is_empty() & !tidied_away {
            return Vec::new();
        }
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
            .child(self.desk_head(ladder, theme, cx));
        if self.desk_folded {
            return vec![desk.into_any_element()];
        }
        let desk = desk.children(self.tidy_status(tongue, ladder, theme, cx));
        if kept.is_empty() {
            return vec![desk.into_any_element()];
        }
        let desk = match self.desk_height {
            Some(height) => desk.h(view::px(height)),
            None => desk.max_h(relative(crate::DESK_SHARE)),
        };
        let asked = self.desk_shows(cx);
        let shows = asked as usize;
        let mut lines = self.desk.rows.lines(&kept);
        let more = lines.len() > shows;
        lines.truncate(shows);
        let came = self.came_on_desk(&lines, &kept, cx);
        let front = self.desk.rows.front(&self.slot.windows);
        let (spots, gaps) = (desk_spots(&lines), desk_gaps(&lines));
        let at = self.active_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(DeskLine::id).collect();
        let menus = desk_menus(&lines);
        let raise = raise_on_desk(&spots, &menus, cx);
        let asked_for = menus.clone();
        let (list, items) = self.list(DESK, "Desk", ids.clone(), spots, menus, at, cx);
        let mut drawn = design::CarriedRows::new(self, ids.clone(), theme.sidebar, theme);
        for (index, line) in lines.iter().enumerate() {
            if let Some(writing) = self.named_by(line) {
                drawn.child(self.naming_row(writing, 0, index > 0, ladder, theme, cx));
                if matches!(line, DeskLine::Head(_)) {
                    continue;
                }
            }
            let active = Some(index) == at;
            drawn.row(&ids[index], cx, |cx| {
                let row = match line {
                    DeskLine::Head(head) => resources::line(
                        index,
                        0,
                        head,
                        active,
                        gaps[index],
                        Wears::default(),
                        ladder,
                        theme,
                        &raise,
                        Some(index),
                        &items,
                    )
                    .motion(design::slides()),
                    DeskLine::Row { key, row, depth } => {
                        let item =
                            self.item_row(key, row, front.as_deref(), *depth, active, ladder, cx);
                        let item = design::sidebar_gap(item, gaps[index]).motion(
                            design::appears_in_turn(came.get(*key).copied(), design::slides()),
                        );
                        items.item(index, item, view::Role::TreeItem)
                    }
                };
                shows_its_menu(row, asked_for[index].clone(), cx)
            });
        }
        if more {
            let near = cx.listener(move |view, _: &Bounds<Pixels>, _, cx| {
                view.reach(&Longer::Desk, asked, cx)
            });
            let id = Longer::Desk.mark(asked);
            drawn.child(resources::more(
                id,
                0,
                self.page(ladder, cx),
                ladder,
                theme,
                near,
            ));
        }
        let list = drawn.on(scrolls(list).flex_initial(), false, cx);
        let keys = cx.listener(|view, within: &bool, _, cx| view.keys_on_desk(*within, cx));
        let list = list.on_focus_within(keys);
        let desk = desk.child(design::carried_within(self, list, cx).flex_initial());
        vec![
            desk.into_any_element(),
            self.desk_edge(ladder, theme, cx).into_any_element(),
        ]
    }

    pub(crate) fn came_on_desk(
        &self,
        lines: &[DeskLine],
        kept: &[(&String, &OpenItem)],
        cx: &App,
    ) -> HashMap<String, usize> {
        let drawn: Vec<&String> = lines.iter().filter_map(DeskLine::row_key).collect();
        let known = (drawn.iter().copied()).chain(kept.iter().map(|(key, _)| *key));
        (self.desk.came).turns_of_first(drawn.len(), known.cloned(), cx)
    }

    pub(crate) fn page(&self, ladder: &Ladder, cx: &App) -> Rems {
        view::Rems(ladder.row_tall.0 * fits(cx) as f32)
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

    fn desk_edge(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> ResizeHandle {
        let store = cx.store();
        let row = ladder.row.to_pixels(cx.rem_size());
        design::edge(
            "sidebar-desk-edge",
            "Resize Desk",
            move |view: &Sidebar, size| {
                let span = view.desk_span(size.height, row);
                let held = design::Held::before(span.from, span.least, span.most);
                view.desk_height.map(|_| held)
            },
            theme,
            cx,
            move |view: &mut Sidebar, moved, size| view.size_desk(size.height, row, moved, &store),
        )
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .h(design::space::SM)
    }

    fn desk_head(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let unfolded = !self.desk_folded;
        let tidy = (self.tidies() & unfolded).then(|| {
            let tidy = div()
                .id("desk-tidy")
                .cursor_pointer()
                .child(design::sidebar_caption(self.tidy_word(), ladder, theme))
                .on_click(cx.listener(|view, _, window, cx| view.press_tidy(window, cx)));
            let name = match self.tidying() {
                Some(_) => self.tidy_word(),
                None => asking::LABEL,
            };
            pressable(widely(tidy), name).aria_busy(self.tidying().is_some())
        });
        let clear = (self.desk.rows.clears() & unfolded).then(|| {
            let clear = div()
                .id("desk-clear")
                .cursor_pointer()
                .child(design::sidebar_caption("Clear", ladder, theme))
                .on_click(cx.listener(|view, _, window, cx| view.clear(window, cx)));
            pressable(widely(clear), "Clear")
        });
        let names = div()
            .id("desk-name")
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .aria_expanded(unfolded)
            .child(design::sidebar_folder_name("Desk", false, ladder, theme))
            .on_click(cx.listener(|view, _, _, cx| view.fold_desk(cx)));
        let folds = match unfolded {
            true => "Fold Desk",
            false => "Unfold Desk",
        };
        let fold = design::sidebar_fold("desk-fold", unfolded, ladder, theme)
            .cursor_pointer()
            .aria_expanded(unfolded)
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
        .child(pressable(widely(names), "Desk"))
        .children(tidy)
        .children(clear)
        .child(pressable(fold, folds))
    }

    fn tidy_status(
        &self,
        tongue: Tongue,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let says = self.tidy_says(tongue)?;
        let act = |id: &'static str, label: &'static str| {
            let label =
                design::sidebar_caption(label, ladder, theme).text_color(theme.sidebar_foreground);
            div().id(id).flex_none().cursor_pointer().child(label)
        };
        let chat = says.quickchat.map(|quickchat| {
            let chat = act("desk-tidy-chat", "See chat")
                .on_click(cx.listener(move |view, _, _, cx| view.see_chat(quickchat, cx)));
            pressable(widely(chat), "See chat")
        });
        let undo = says.undoes.then(|| {
            let undo =
                act("desk-tidy-undo", "Undo").on_click(cx.listener(|view, _, window, cx| {
                    view.undo_tidy(cx);
                    view.focus_desk(window);
                }));
            pressable(widely(undo), "Undo the tidy")
        });
        let away = says.is_over.then(|| {
            let cross = design::icon("x", ladder.icon_row);
            resources::end_mark("desk-tidy-heard".to_owned(), cross, "Dismiss", ladder)
                .focusable()
                .on_click(cx.listener(|view, _, window, cx| {
                    view.hear_the_tidy(cx);
                    view.focus_desk(window);
                }))
        });
        let acts = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM);
        let words = says.drawn(ladder.narrow, |words| {
            design::sidebar_caption(words, ladder, theme)
        });
        let words = div()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_x(design::space::SM)
            .py(design::space::XS)
            .child(words.flex_auto().max_w_full())
            .child(acts.children(chat).children(undo));
        let line = div()
            .id("desk-tidy-status")
            .flex()
            .flex_none()
            .items_start()
            .px(design::space::SM)
            .child(words)
            .children(away);
        Some(line)
    }

    pub(crate) fn named_by(&self, line: &DeskLine) -> Option<&Writing> {
        match line {
            DeskLine::Head(_) => self.named_in_place(&line.id()),
            DeskLine::Row { key, .. } => (self.over.naming())
                .filter(|writing| writing.naming == Naming::NewGroup((*key).clone())),
        }
    }

    pub(crate) fn named_in_place(&self, line: &str) -> Option<&Writing> {
        (self.over.naming()).filter(|writing| writing.naming.line().as_deref() == Some(line))
    }

    pub(crate) fn naming_row(
        &self,
        writing: &Writing,
        depth: usize,
        gap: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let named = cx.listener(|view, _: &(), window, cx| view.named(window, cx));
        let dropped = cx.listener(|view, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                view.drop_the_name(window, cx);
            }
        });
        let label = match writing.naming {
            Naming::NewFolder(_) | Naming::Rename(_) => "Folder name",
            Naming::NewKept => "Personal Workspace name",
            Naming::Describe(_) => "What goes in this folder",
            Naming::Group(_) | Naming::NewGroup(_) => "Group name",
        };
        let escape = KeyClaim {
            key: Key::Named(Named::Escape),
            modifiers: Default::default(),
            command: false,
        };
        let field = view::Input::new(NAMING, &writing.field, label)
            .on_submit(named)
            .claims([escape])
            .on_key(dropped)
            .flex_1();
        let row = design::sidebar_folder("folder-naming-row", true, depth, ladder, theme);
        design::sidebar_gap(row, gap)
            .child(field)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn item_row(
        &self,
        key: &str,
        item: &OpenItem,
        front: Option<&str>,
        depth: usize,
        active: bool,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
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
        let target = Target::Row(item.picked());
        let menu = cx.listener(move |view, event: &MouseDownEvent, window, cx| {
            view.open_menu(target.clone(), Some(event.position), window, cx)
        });
        let row_id = SharedString::from(format!("row-{key}"));
        let row = resources::item_row(row_id, wears, active, depth, ladder, &theme)
            .aria_label(resources::said(&title, wears.unread))
            .aria_description(self.described(item))
            .aria_level(depth + 1)
            .aria_selected(wears.front)
            .on_hover(hover)
            .on_mouse_down(MouseButton::Right, menu);
        let opens = design::beside(div())
            .id(SharedString::from(format!("open-{key}")))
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
        let star = design::star(item.favourite, ladder.icon_row, theme.sidebar_foreground);
        let stars = resources::end_mark(format!("star-{key}"), star, star_name, ladder).on_click(
            cx.listener(move |view, _, _, cx| {
                let (program, item, title) = &starred;
                view.star(program, item, title, cx);
            }),
        );
        let cross = design::icon("x", ladder.icon_row);
        let removes = resources::end_mark(format!("remove-{key}"), cross, "Remove", ladder)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.remove(&remove_key, cx);
            }));
        row.child(opens)
            .child(resources::ends().child(stars).child(removes))
    }

    pub(crate) fn described(&self, item: &OpenItem) -> String {
        let of = self.rail_label(&item.program);
        let within = self.nearest_folder(&item.program, &item.item);
        let within = within.map(|folder| format!("in {folder}"));
        let starred = item.favourite.then(|| "starred".to_owned());
        let said: Vec<String> = (std::iter::once(of).chain(within).chain(starred)).collect();
        said.join(", ")
    }

    fn wears(&self, front: Option<&str>, program: &str, item: &str) -> Wears {
        let key = self.desk.rows.key(program, item);
        Wears {
            front: front == Some(key.as_str()),
            unread: self.desk.rows.is_unread(program, item),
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
        let at = self.active_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(|(_, line)| line.id()).collect();
        let items: Rc<[Option<resources::Picked>]> = (lines.iter())
            .map(|(_, line)| resources::picked(line))
            .collect();
        let raised = line_spots.clone();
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
                Raised::Opened(at) => {
                    if let Some(Some(Spot::Program(program))) = raised.get(*at) {
                        view.open_program(program, cx);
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
            },
        ));
        let asked_for = menus.clone();
        let (list, made) = self.list(LIST, "Sidebar", ids.clone(), spots, menus, at, cx);
        let front = self.desk.rows.front(&self.slot.windows);
        let gaps = design::sidebar_gaps(
            (lines.iter()).map(|(depth, line)| (*depth, line.opens_a_group())),
        );
        let mut drawn = design::CarriedRows::new(self, ids.clone(), theme.sidebar, theme);
        let mut spots_before = 0;
        for (index, (depth, line)) in lines.iter().enumerate() {
            let spot = line_spots[index].as_ref().map(|_| spots_before);
            spots_before += usize::from(spot.is_some());
            let renamed = match line {
                Line::Naming => self.over.naming(),
                _ => self.named_in_place(&ids[index]),
            };
            if let Some(writing) = renamed {
                drawn.child(self.naming_row(writing, *depth, gaps[index], ladder, theme, cx));
                continue;
            }
            if let Line::More { list, asked } = line {
                let (list, asked) = (list.clone(), *asked);
                let near = cx
                    .listener(move |view, _: &Bounds<Pixels>, _, cx| view.reach(&list, asked, cx));
                let page = self.page(ladder, cx);
                let id = ids[index].clone();
                drawn.child(resources::more(id, *depth, page, ladder, theme, near));
                continue;
            }
            let under_the_cursor = spot.is_some() & (spot == at);
            let active = under_the_cursor & !ladder.touch;
            let wears = match line {
                Line::Filed { program, item, .. } | Line::Entry { program, item, .. } => {
                    self.wears(front.as_deref(), program, item)
                }
                _ => Wears::default(),
            };
            let of = match line {
                Line::Filed { program, .. } => Some(self.rail_label(program)),
                _ => None,
            };
            let target = spot.and_then(|spot| asked_for[spot].clone());
            drawn.row(&ids[index], cx, |cx| {
                let row = resources::line(
                    index,
                    *depth,
                    line,
                    active,
                    gaps[index],
                    wears,
                    ladder,
                    theme,
                    &raise,
                    spot,
                    &made,
                );
                let row = row.when_some(of.clone(), |row, of| row.aria_description(of));
                shows_its_menu(row, target.clone(), cx)
            });
        }
        match ladder.touch {
            true => drawn.still(list),
            false => drawn.on(list, false, cx),
        }
    }

    fn preview_card(&self, theme: &Theme) -> Option<AnyElement> {
        if self.carrying.carried().is_some() {
            return None;
        }
        let previewing = self.previewing.as_ref()?;
        let bounds = self.carrying.drawn(&previewing.key)?;
        let item = self.desk.rows.open.get(&previewing.key)?;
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
                    .child(caption);
                match reading {
                    true => design::spinner_after(line, theme),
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
                let made = (self.slot.creatables.rows.get(at))
                    .map_or_else(String::new, |row| row.label.to_lowercase());
                (format!("new-{made}"), format!("New {made}"), "plus")
            }
            Offer::Rename => ("rename".to_owned(), "Rename".to_owned(), "pencil"),
            Offer::Describe => ("describe".to_owned(), "Describe".to_owned(), "info"),
            Offer::Delete => {
                let label = match menu.target {
                    Target::Group(_) => "Delete, keep its rows",
                    _ => "Delete",
                };
                ("delete".to_owned(), label.to_owned(), "trash")
            }
            Offer::Move(Way::Up) => ("up".to_owned(), "Move up".to_owned(), "arrow-up"),
            Offer::Move(Way::Down) => ("down".to_owned(), "Move down".to_owned(), "arrow-down"),
            Offer::Groups => {
                let grouped = match &menu.target {
                    Target::Row(item) => self.group_of(item).is_some(),
                    _ => false,
                };
                let label = match grouped {
                    true => "Change its group",
                    false => "Put in a group",
                };
                ("groups".to_owned(), label.to_owned(), "folder-input")
            }
            Offer::NewGroup => ("new-group".to_owned(), "New group".to_owned(), "plus"),
            Offer::Into(at) => {
                let (name, inside) = match &menu.target {
                    Target::Into { row, groups } => {
                        let name = groups.get(at).cloned().unwrap_or_default();
                        let inside = self.group_of(row) == Some(name.as_str());
                        (name, inside)
                    }
                    _ => (String::new(), false),
                };
                let glyph = match inside {
                    true => "check",
                    false => "folder",
                };
                (format!("group-{at}"), name, glyph)
            }
            Offer::Out => (
                "out".to_owned(),
                "Take out of its group".to_owned(),
                "folder-output",
            ),
            Offer::Open => ("open".to_owned(), "Open".to_owned(), "arrow-up-right"),
            Offer::Desk => ("desk".to_owned(), "Put on Desk".to_owned(), "plus"),
            Offer::File => (
                "file".to_owned(),
                "Add to Workspace".to_owned(),
                "folder-plus",
            ),
            Offer::Star => match &menu.target {
                Target::Item(item) | Target::Row(item)
                    if self.desk.rows.is_starred(&item.program, &item.item) =>
                {
                    ("star".to_owned(), "Unstar".to_owned(), "star-off")
                }
                _ => ("star".to_owned(), "Star".to_owned(), "star"),
            },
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

pub(crate) fn desk_spots(lines: &[DeskLine]) -> Vec<Spot> {
    (lines.iter())
        .filter_map(|line| match line {
            DeskLine::Head(head) => spot_of(head),
            DeskLine::Row { key, .. } => Some(Spot::Row((*key).clone())),
        })
        .collect()
}

pub(crate) fn desk_gaps(lines: &[DeskLine]) -> Vec<bool> {
    design::sidebar_gaps(
        lines
            .iter()
            .map(DeskLine::depth_and_whether_it_opens_a_group),
    )
}

pub(crate) fn desk_menus(lines: &[DeskLine]) -> Menus {
    (lines.iter())
        .map(|line| {
            let target = match line {
                DeskLine::Head(Line::Group { name, .. }) => Target::Group(name.clone()),
                DeskLine::Head(_) => return None,
                DeskLine::Row { row, .. } => Target::Row(row.picked()),
            };
            Some((line.id(), target))
        })
        .collect()
}

pub(crate) fn shows_its_menu(
    row: Stateful<Div>,
    menu: Option<(String, Target)>,
    cx: &mut Context<Sidebar>,
) -> Stateful<Div> {
    let Some((line, target)) = menu else {
        return row;
    };
    let shows = cx.listener(move |view, _: &(), window, cx| {
        view.open_line_menu(&line, target.clone(), window, cx)
    });
    row.on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
        shows(&(), window, app)
    })
}

pub(crate) fn raise_on_desk(spots: &[Spot], menus: &Menus, cx: &mut Context<Sidebar>) -> Raise {
    let (spots, menus): (Rc<[Spot]>, Menus) = (spots.into(), menus.clone());
    Rc::new(
        cx.listener(move |view, raised: &Raised, window, cx| match raised {
            Raised::Hovered(at) => view.pick(spots[*at].clone(), cx),
            Raised::Menu(at, point) => {
                if let Some((_, target)) = &menus[*at] {
                    let at = (!view.phone.held).then_some(*point);
                    view.open_menu(target.clone(), at, window, cx);
                }
            }
            Raised::Folded(_) | Raised::Opened(_) => {}
        }),
    )
}

pub(crate) fn widely(word: Stateful<Div>) -> Stateful<Div> {
    let beside = design::space::XXS;
    word.flex()
        .items_center()
        .min_h(design::rem(24.))
        .my(-design::rem(3.))
        .px(beside)
        .mx(-beside)
}

pub(crate) fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(view::Role::Button).aria_label(name).focusable()
}

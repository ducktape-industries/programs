//! What the sidebar draws: Now, what waits on the reader, Desk, then the mode picker and the + button
//! over the lines of Workspace or the apps of Resources, and the menu or what Tidy asks.
use std::collections::HashMap;
use std::rc::Rc;

use store::glance::GlanceMark;
use view::design::{self, Ladder, Way, placeholder};
use view::prelude::*;
use view::preview::PreviewBody;
use view::wire::{
    KeyClaim,
    keyboard::{Key, Named},
};
use view::{
    Anchor, AnchoredPositionMode, AnyElement, Div, Edges, FontWeight, Rems, ResizeHandle, Stateful,
    relative,
};

use crate::desk::Shown;
use crate::menu::{At, COPY_LINK, Menu, Naming, Offer, Over, Target, Writing};
use crate::model::{DeskLine, OpenItem};
use crate::picks::{spot_of, target_of};
use crate::resources::{self, Line, Picked, Stands, Wears};
use crate::rows::DeskRow;
use crate::tidy::Chat;
use crate::{DESK, LIST, Longer, MENU, Mode, NAMING, Sidebar, Spot, fits, words};

pub(crate) type Menus = Rc<[Option<(String, Target)>]>;

#[derive(Clone, PartialEq)]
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
        if ladder.touch {
            return self.phone(&theme, &ladder, cx);
        }
        let notes = self.notes_drawn(|note| self.note(note, &ladder, &theme, cx));
        let now = self.happening(&ladder, &theme, cx);
        let waits = self.waits_line(&ladder, &theme, cx);
        let desk = self.desk(&ladder, &theme, cx);
        let head = self.head(&ladder, &theme, cx);
        let list = match self.mode {
            Mode::Workspace => self.lines(self.workspace_lines(), &ladder, &theme, cx),
            Mode::Resources => self.column_apps(&theme, &ladder, cx),
        };
        let list = scrolls(list).flex_1();
        let body = design::carried_within(self, list, cx)
            .id("sidebar-under-desk")
            .flex_1()
            .flex_basis(Rems(ladder.row.0 * self.rows_under_desk()));
        let column = div()
            .id("sidebar")
            .role(view::Role::Group)
            .aria_label(words::SIDEBAR)
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .on_hover(cx.listener(|view, over: &bool, _, cx| view.pointed_at(*over, cx)))
            .children(self.copy_notice(&ladder, &theme, cx))
            .child(notes)
            .child(now)
            .child(waits);
        let column = match self.shape_is_read {
            true => column.children(desk).child(head).child(body),
            false => column,
        };
        let (named, popup) = match &self.over {
            Over::Menu(menu) => {
                let popup = self.popup(menu, &ladder, &theme, cx);
                let popup = popup.map(IntoElement::into_any_element);
                (menu.target.label().to_owned(), popup)
            }
            Over::Deleting(deleting) => {
                let popup = self.delete_popover(&ladder, &theme, cx);
                (deleting.title(), popup)
            }
            Over::Asking(_) | Over::Naming(_) | Over::Nothing => {
                let popup = self.ask_popover(&ladder, &theme, cx);
                (words::TIDY_DESK.to_owned(), popup)
            }
        };
        let out = cx.listener(|view, _: &(), window, cx| view.step_out(window, cx));
        let overlay = modal_overlay("sidebar-menu-overlay", named, column, popup).on_dismiss(out);
        div()
            .id("sidebar-root")
            .size_full()
            .child(overlay)
            .children(self.preview_card(&ladder, &theme, cx))
            .children(self.tells(cx))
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
            ("mode-workspace", words::WORKSPACE),
            ("mode-resources", words::RESOURCES),
        ]
        .map(|(id, label)| (ElementId::from(id), SharedString::from(label)));
        let pick = cx.processor(|view, index: usize, _, cx| view.pick_mode(index, cx));
        let modes = design::segmented(
            "sidebar-mode",
            say!(sidebar_mode),
            ladder,
            theme,
            picked,
            choices,
            pick,
        );
        let opens = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.open_menu(Target::Folder(None), At::Button, window, cx)
        });
        let new = design::icon_button(
            "sidebar-new",
            design::icon("plus", ladder.icon),
            words::NEW,
            ladder,
            theme,
            opens,
        );
        let waits = self.menu_waits_at(&Target::Folder(None), At::Button);
        let new = div()
            .relative()
            .child(new)
            .when(waits, |new| new.child(self.anchor(cx)));
        let new = self.may_arrange().then_some(new);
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
            .children(new)
    }

    pub(crate) fn anchor(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let placed = cx.listener(|view, bounds: &Bounds<Pixels>, window, cx| {
            view.place_menu(*bounds, window, cx)
        });
        design::lies("sidebar-menu-anchor").on_bounds(placed)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn list(
        &self,
        id: &'static str,
        label: Words,
        rows: Rc<[String]>,
        spots: Vec<Spot>,
        menus: Menus,
        at: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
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
            .on_press(cx.listener(move |view, press: &design::Press, _, cx| {
                if let Some(spot) = pressed.get(press.index) {
                    let target = (named.get(press.index)).and_then(Option::as_ref);
                    let target = target.map(|(_, target)| target);
                    view.pressed(spot, target, &press.click, cx);
                }
            }));
        list.build().flex().flex_col()
    }

    fn desk(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let kept = self.desk.rows.shown();
        let tidied_away = self.tidy_has_news() | self.undoable().is_some();
        let coming = match kept.is_empty() {
            true => self.rows_to_come(ladder, theme, cx),
            false => None,
        };
        let shows_nothing = kept.is_empty() & coming.is_none();
        if shows_nothing & !tidied_away {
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
        let status = self.tidy_status(ladder, theme, cx);
        let desk = desk.child(design::unfolded("desk-tidy-held", status).flex_none());
        if shows_nothing {
            return vec![desk.into_any_element()];
        }
        let desk = match self.desk_height {
            Some(height) => desk.h(view::px(height)),
            None => desk.max_h(relative(crate::DESK_SHARE)),
        }
        .min_h(Rems(
            design::space::SM.0 + ladder.row.0 + resources::desk_entry(ladder).0,
        ))
        .flex_shrink(crate::DESK_YIELDS);
        if let Some(shapes) = coming {
            let desk = desk.child(shapes.flex_initial().min_h_0().overflow_hidden());
            return vec![
                desk.into_any_element(),
                self.desk_edge(ladder, theme, cx).into_any_element(),
            ];
        }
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
        let menus = self.desk_menus(&lines);
        let list = self.list(DESK, words::DESK, ids.clone(), spots, menus, at, cx);
        let mut drawn = design::CarriedRows::new(self, ids.clone(), theme.sidebar, theme);
        for (index, line) in lines.iter().enumerate() {
            if let Some(writing) = self.named_by(line) {
                drawn.child(self.naming_row(writing, 0, index > 0, ladder, theme, cx));
                if matches!(line, DeskLine::Head(_)) {
                    continue;
                }
            }
            let stands = Stands {
                depth: 0,
                active: Some(index) == at,
                leads: index == at.unwrap_or(0),
                gap: gaps[index],
            };
            let (theme, id) = (*theme, &ids[index]);
            match line {
                DeskLine::Head(head) => {
                    let mut shown = head_shown(head, stands);
                    shown.measures_gear = target_of(head)
                        .is_some_and(|target| self.menu_waits_at(&target, At::Button));
                    let head = (shown, *ladder);
                    drawn.row(id, id, head, cx, move |view, (head, ladder), cx| {
                        let row = view.line_row(head, ladder, &theme, cx);
                        resources::desk_frame(row, head.stands.gap, ladder).motion(design::slides())
                    });
                }
                DeskLine::Row { key, row, depth } => {
                    let folder = self.nearest_folder(&row.program, &row.item);
                    let shown = DeskRow {
                        key: (*key).clone(),
                        item: (*row).clone(),
                        title: self.row_title(row),
                        address: self.item_link(row),
                        drawn: self.drawn(&row.program),
                        described: self.described(row, folder.as_deref()),
                        beside: folder,
                        mark: GlanceMark::Rests,
                        wears: self.wears(front.as_deref(), &row.program, &row.item),
                        stands: Stands {
                            depth: *depth,
                            ..stands
                        },
                        came: came.get(*key).copied(),
                        rides: false,
                        hand_is_at: self.hand_at.as_ref() == Some(*key),
                    };
                    let (row, shown) = (shown.id(), (shown, *ladder));
                    drawn.row(id, &row, shown, cx, move |view, (shown, ladder), cx| {
                        let row = view.desk_row(shown, ladder, &theme, cx);
                        resources::desk_frame(row, shown.stands.gap, ladder)
                    });
                }
            }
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
        let scrolled = cx.listener(|view, _: &ScrollEvent, _, cx| view.close_preview(cx));
        let list = scrolls(list)
            .flex_initial()
            .when(self.previewing.is_some(), |list| {
                list.on_scroll_wheel(scrolled)
            });
        let list = drawn.on(list, false, cx);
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
        let entry = resources::desk_entry(ladder).to_pixels(cx.rem_size());
        design::edge(
            "sidebar-desk-edge",
            say!(resize_desk),
            move |view: &Sidebar, size| {
                let span = view.desk_span(size.height, row, entry);
                let held = design::Held::before(span.from, span.least, span.most);
                view.desk_height.map(|_| held)
            },
            theme,
            cx,
            move |view: &mut Sidebar, moved, size| {
                view.size_desk(size.height, row, entry, moved, &store)
            },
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
                .child(design::sidebar_caption(self.tidy_word(), ladder, theme))
                .on_click(cx.listener(|view, _, window, cx| view.press_tidy(window, cx)));
            let name = match self.tidying() {
                Some(_) => words::STOP_TIDYING,
                None => words::TIDY_DESK,
            };
            pressable(widely(tidy), name)
        });
        let clear = (self.desk.rows.clears() & unfolded).then(|| {
            let clear = div()
                .id("desk-clear")
                .child(design::sidebar_caption(words::CLEAR, ladder, theme))
                .on_click(cx.listener(|view, _, window, cx| view.clear(window, cx)));
            pressable(widely(clear), words::CLEAR)
        });
        let names = div()
            .id("desk-name")
            .flex_1()
            .min_w_0()
            .aria_expanded(unfolded)
            .child(design::sidebar_folder_name(
                words::DESK,
                false,
                ladder,
                theme,
            ))
            .on_click(cx.listener(|view, _, _, cx| view.fold_desk(cx)));
        let folds = match unfolded {
            true => say!(fold_desk),
            false => say!(unfold_desk),
        };
        let fold = design::sidebar_fold("desk-fold", unfolded, ladder, theme)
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
        .child(pressable(widely(names), words::DESK))
        .children(tidy)
        .children(clear)
        .child(pressable(fold, folds))
    }

    fn tidy_status(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let says = self.tidy_says()?;
        let act = |id: &'static str, label: Words| {
            let label =
                design::sidebar_caption(label, ladder, theme).text_color(theme.sidebar_foreground);
            div().id(id).flex_none().child(label)
        };
        let agent = says.agent;
        let chat = says.talk.clone().map(|chat| {
            let word = act("desk-tidy-chat", words::SEE_CHAT);
            match chat {
                Chat::At(opened) => {
                    let sees = cx.listener(move |view, _, _, cx| view.see_chat(&opened, cx));
                    pressable(widely(word.on_click(sees)), words::SEE_CHAT)
                }
                Chat::Coming => widely(word)
                    .role(view::Role::Button)
                    .aria_label(words::SEE_CHAT)
                    .aria_disabled(true)
                    .opacity(0.5),
            }
        });
        let undo = says.undoes.then(|| {
            let undo =
                act("desk-tidy-undo", words::UNDO).on_click(cx.listener(|view, _, window, cx| {
                    view.undo_tidy(cx);
                    view.focus_desk(window);
                }));
            pressable(widely(undo), say!(undo_tidy))
        });
        let away = says.is_over.then(|| {
            let cross = design::icon("x", ladder.icon_row);
            resources::end_mark("desk-tidy-heard".to_owned(), cross, design::DISMISS, ladder)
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
            .child(self.once_named(words.flex_auto().max_w_full(), agent))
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
        let is_kept = match writing.naming {
            Naming::NewKept => true,
            Naming::Rename(folder) | Naming::Describe(folder) => self.kept_folder(folder),
            Naming::NewFolder(_) | Naming::Group(_) | Naming::NewGroup(_) => false,
        };
        let (label, hint) = match (&writing.naming, is_kept) {
            (Naming::Describe(_), true) => (say!(what_goes_in_this_folder), say!(what_goes_here)),
            (Naming::Describe(_), false) => (
                say!(what_goes_in_this_folder),
                say!(what_goes_in_this_folder),
            ),
            (Naming::Group(_) | Naming::NewGroup(_), _) => (say!(group_name), say!(group_name)),
            (_, true) => (say!(personal_workspace_name), say!(name)),
            (_, false) => (say!(folder_name), say!(folder_name)),
        };
        let escape = KeyClaim {
            key: Key::Named(Named::Escape),
            modifiers: Default::default(),
            command: false,
        };
        let field = view::Input::new(NAMING, &writing.field, label)
            .placeholder(hint)
            .on_submit(named)
            .claims([escape])
            .on_key(dropped)
            .flex_1();
        let mark = is_kept.then(|| resources::kept_mark("folder-naming", ladder, theme));
        let row = design::sidebar_folder("folder-naming-row", true, depth, ladder, theme);
        design::sidebar_gap(row, gap)
            .child(field)
            .children(mark)
            .into_any_element()
    }

    pub(crate) fn lines(
        &self,
        lines: Vec<(usize, Line)>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let line_spots: Vec<Option<Spot>> = lines.iter().map(|(_, line)| spot_of(line)).collect();
        let spots: Vec<Spot> = line_spots.iter().flatten().cloned().collect();
        let menus: Menus = (lines.iter().zip(line_spots.iter()))
            .filter(|(_, spot)| spot.is_some())
            .map(|((_, line), _)| target_of(line).map(|target| (line.id(), target)))
            .collect();
        let at = self.active_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(|(_, line)| line.id()).collect();
        let list = self.list(LIST, words::SIDEBAR, ids.clone(), spots, menus, at, cx);
        let front = self.desk.rows.front(&self.slot.windows);
        let gaps = design::sidebar_gaps(
            (lines.iter()).map(|(depth, line)| (*depth, line.opens_a_group())),
        );
        let mut drawn = design::CarriedRows::new(self, ids.clone(), theme.sidebar, theme);
        let mut spots_before = 0;
        for (index, (depth, line)) in lines.into_iter().enumerate() {
            let spot = line_spots[index].as_ref().map(|_| spots_before);
            spots_before += usize::from(spot.is_some());
            let renamed = match &line {
                Line::Naming => self.over.naming(),
                _ => self.named_in_place(&ids[index]),
            };
            if let Some(writing) = renamed {
                drawn.child(self.naming_row(writing, depth, gaps[index], ladder, theme, cx));
                continue;
            }
            if let Line::More { list, asked } = line {
                let near = cx
                    .listener(move |view, _: &Bounds<Pixels>, _, cx| view.reach(&list, asked, cx));
                let page = self.page(ladder, cx);
                let id = ids[index].clone();
                drawn.child(resources::more(id, depth, page, ladder, theme, near));
                continue;
            }
            let wears = match &line {
                Line::Filed { program, item, .. } | Line::Entry { program, item, .. } => {
                    self.wears(front.as_deref(), program, item)
                }
                _ => Wears::default(),
            };
            let of = match &line {
                Line::Filed { program, item, .. } => Some(self.is_of(program, item)),
                _ => None,
            };
            let stands = Stands {
                depth,
                active: spot.is_some() & (spot == at) & !ladder.touch,
                leads: spot == Some(at.unwrap_or(0)),
                gap: gaps[index],
            };
            let address = (line_spots[index].as_ref()).and_then(|spot| self.address_of(spot));
            let shown = resources::Shown {
                is_newly_made: self.is_newly_made(&line),
                measures_gear: false,
                line,
                address,
                of,
                wears,
                stands,
            };
            let (theme, id) = (*theme, &ids[index]);
            let shown = (shown, *ladder);
            drawn.row(id, id, shown, cx, move |view, (shown, ladder), cx| {
                view.line_row(shown, ladder, &theme, cx)
            });
        }
        match ladder.touch {
            true => drawn.still(list),
            false => drawn.on(list, false, cx),
        }
    }

    /// The app's own sidebar cuts a row short and has room beside it for the card. In a pane the row
    /// is there whole, so the card comes only with more to say, and short of the row's star and ×.
    fn preview_card(&self, ladder: &Ladder, theme: &Theme, cx: &App) -> Option<AnyElement> {
        if self.carrying.carried().is_some() {
            return None;
        }
        let previewing = self.previewing.as_ref()?;
        let stands_beside = self.slot.holds_this();
        if !(stands_beside | previewing.shown.says_more()) {
            return None;
        }
        let bounds = self.carrying.drawn(&previewing.key)?;
        let item = self.desk.rows.open.get(&previewing.key)?;
        let (title, caption, said) = match &previewing.shown {
            Shown::Reading => {
                let caption = design::POINTER.secondary;
                let bar = placeholder::line(caption, relative(0.7), theme.surface_raised);
                let bar = placeholder::region("caption", words::READING, bar);
                (self.row_title(item), Some(bar), None)
            }
            Shown::Unread => (self.row_title(item), None, None),
            Shown::Read(preview) => {
                let caption = (!preview.caption.is_empty()).then(|| {
                    div()
                        .id("caption")
                        .text_type(design::text::SECONDARY)
                        .child(preview.caption.clone())
                });
                (preview.title.clone(), caption, said(&preview.body))
            }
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
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .children(caption.map(|caption| caption.text_color(theme.muted)))
            .children(said);
        let mut at = bounds.top_right();
        let corner = match stands_beside {
            true => Anchor::TopLeft,
            false => {
                let rem = cx.rem_size();
                let ends = ladder.hit.to_pixels(rem) * 2. + design::space::SM.to_pixels(rem);
                at.x -= ends;
                Anchor::TopRight
            }
        };
        let beside = anchored()
            .position(at)
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window_with_margin(Edges::all(design::space::SM))
            .anchor(corner)
            .child(card);
        Some(deferred(beside).into_any_element())
    }

    pub(crate) fn copy_notice(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let line = div()
            .px(design::space::MD)
            .py(design::space::SM)
            .text_color(theme.foreground)
            .text_type(ladder.body);
        if let Some(why) = &self.copy.refused {
            let dismiss = cx.listener(|view, _: &(), _, cx| {
                view.copy.refused = None;
                cx.notify();
            });
            let said = design::alerted(div().id("sidebar-copy-why")).child(why.clone());
            return Some(design::goes_line(
                "sidebar-copy-refused",
                why.clone(),
                said,
                line,
                ladder,
                theme,
                dismiss,
            ));
        }
        let answer = self.copy.answer.of(COPY_LINK, cx)?;
        let said = say!(link_copied);
        design::done_line(said, answer, line.child(said), theme)
    }

    fn popup(
        &self,
        menu: &Menu,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<design::Menu> {
        let At::Placed(at) = menu.at else {
            return None;
        };
        let moved = cx.processor(|view, index: usize, _, cx| view.move_in_menu(index, cx));
        let popup = design::menu(MENU, menu.target.label(), at, theme)
            .active(menu.active)
            .goes_past_its_pane(self.slot.holds_this() & !ladder.touch)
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
            Offer::NewFolder => ("folder".to_owned(), say!(new_folder).to_owned(), "folder"),
            Offer::NewKept => (
                "personal".to_owned(),
                say!(new_personal_workspace).to_owned(),
                "lock",
            ),
            Offer::Leave => (
                "leave".to_owned(),
                say!(move_out_readable_by_others).to_owned(),
                "lock-open",
            ),
            Offer::Stay => (
                "stay".to_owned(),
                say!(keep_it_in_personal_workspace).to_owned(),
                "lock",
            ),
            Offer::New(at) => {
                let creatable = self.slot.creatables.rows.get(at);
                let label = creatable.map_or("", |row| row.label.as_str());
                let said = creatable.and_then(|row| row.said.as_deref());
                let said = said.unwrap_or(label);
                let made = label.to_lowercase();
                let new = say!(new_label, label = said);
                (format!("new-{made}"), new, "plus")
            }
            Offer::Rename => ("rename".to_owned(), say!(rename).to_owned(), "pencil"),
            Offer::Describe => ("describe".to_owned(), say!(describe).to_owned(), "info"),
            Offer::Delete => {
                let label = match menu.target {
                    Target::Group(_) => say!(delete_keep_its_rows),
                    _ => say!(delete),
                };
                ("delete".to_owned(), label.to_owned(), "trash")
            }
            Offer::Move(Way::Up) => ("up".to_owned(), say!(move_up).to_owned(), "arrow-up"),
            Offer::Move(Way::Down) => ("down".to_owned(), say!(move_down).to_owned(), "arrow-down"),
            Offer::Groups => {
                let grouped = match &menu.target {
                    Target::Row(item) => self.group_of(item).is_some(),
                    _ => false,
                };
                let label = match grouped {
                    true => crate::sentences::change_its_group,
                    false => words::PUT_IN_A_GROUP,
                };
                ("groups".to_owned(), label.to_owned(), "folder-input")
            }
            Offer::NewGroup => ("new-group".to_owned(), say!(new_group).to_owned(), "plus"),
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
                say!(take_out_of_its_group).to_owned(),
                "folder-output",
            ),
            Offer::Open => ("open".to_owned(), words::OPEN.to_owned(), "arrow-up-right"),
            Offer::Desk => ("desk".to_owned(), words::PUT_ON_DESK.to_owned(), "plus"),
            Offer::File => (
                "file".to_owned(),
                say!(add_to_workspace).to_owned(),
                "folder-plus",
            ),
            Offer::CopyLink => (COPY_LINK.to_owned(), say!(copy_link).to_owned(), "link"),
            Offer::RemoveFromDesk => ("remove".to_owned(), say!(remove_from_desk).to_owned(), "x"),
            Offer::Star => {
                let is_starred =
                    |item: Picked| self.desk.rows.is_starred(&item.program, &item.item);
                match self.picked_on(&menu.target).is_some_and(is_starred) {
                    true => ("star".to_owned(), words::UNSTAR.to_owned(), "star-off"),
                    false => ("star".to_owned(), words::STAR.to_owned(), "star"),
                }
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

impl Shown {
    fn says_more(&self) -> bool {
        match self {
            Shown::Read(preview) => !preview.caption.is_empty() | said(&preview.body).is_some(),
            Shown::Reading | Shown::Unread => false,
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

impl Sidebar {
    pub(crate) fn desk_menus(&self, lines: &[DeskLine]) -> Menus {
        (lines.iter())
            .map(|line| {
                let target = match line {
                    DeskLine::Head(head) => target_of(head)?,
                    DeskLine::Row { row, .. } => Target::Row(self.picked_row(row)),
                };
                Some((line.id(), target))
            })
            .collect()
    }
}

pub(crate) fn head_shown(head: &Line, stands: Stands) -> resources::Shown {
    resources::Shown {
        line: head.clone(),
        address: None,
        of: None,
        wears: Wears::default(),
        stands,
        is_newly_made: false,
        measures_gear: false,
    }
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

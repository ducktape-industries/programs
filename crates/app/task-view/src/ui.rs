//! How tasks read on screen: the list, what waits on the reader over what is under way, waiting, not
//! started and finished in the last day, and beside it (or in its place on a link or a narrow body) the opened
//! task, which `detail` draws.
use std::collections::HashMap;
use std::rc::Rc;

use gallery_view::pictures_over;
use view::design::{Items, Ladder, Nav, Page, Press, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};
use working_view::asks::{Asks, asks};
use working_view::lists::{Look, Sizes, is_wide};

use crate::laid::{Fold, Key, Line};
use crate::list::{Began, List, PutAway};
use crate::measures::{Opened, OpenedLook};
use crate::panes::{Details, Panes};
use crate::sections::{Beside, CLOSED, Section};
use crate::task_row::{self, Drawn};
use crate::{Tasks, Word, card, day, detail, find, making, offered, waits};

pub(crate) fn caption(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

pub(crate) fn quiet_line(text: &'static str, theme: &Theme) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(design::quiet(text, theme))
}

pub(crate) const READING: Words = crate::sentences::reading;

pub(crate) fn count(read: usize, goes_on: bool) -> String {
    match goes_on {
        true => format!("{read}+"),
        false => read.to_string(),
    }
}

fn section_words(word: Word, count: Option<u64>, beside: Beside) -> (String, Beside) {
    let section = Section::Of(word);
    let words = section.said();
    if CLOSED.contains(&word) {
        let beside = count.map_or(Beside::Nothing, Beside::Count);
        return (words.to_owned(), beside);
    }
    match count {
        Some(0) => {
            let nothing = section.says_nothing().trim_end_matches('.').to_owned();
            (nothing, Beside::Nothing)
        }
        Some(count) => {
            let count = design::grouped(count);
            let said = say!(count_words, count, words);
            (said, beside)
        }
        None => (design::capital(words), beside),
    }
}

fn head(
    view: &List,
    word: Word,
    place: usize,
    fold: Fold,
    first: bool,
    painting: &Painting,
    cx: &mut Context<List>,
) -> Memo {
    let id = Section::Of(word).named();
    let (said, beside) = section_words(word, view.count_in(word), view.beside_the_count(word));
    let (items, look) = (painting.items.clone(), painting.look);
    let lit = view.laid.is_lit(place);
    let deps = (
        said.clone(),
        beside.clone(),
        first,
        fold,
        lit,
        items.kept(place),
        look.sizes,
    );
    cx.memo(format!("section-{id}"), deps, move |view, _, _| {
        let Look {
            sizes,
            ladder,
            theme,
        } = &look;
        let more = view.says_beside(&beside, &look);
        let label = match &more {
            Some(more) => format!("{said}, {more}"),
            None => said.clone(),
        };
        let words = head_words(said.clone(), more, CLOSED.contains(&word), &look);
        let arrow = match fold {
            Fold::Reading => design::spinner_sized(
                "section-reading",
                say!(reading),
                ladder.icon_row,
                theme.muted,
            ),
            Fold::Shut | Fold::Open => {
                design::fold_mark(fold == Fold::Open, ladder.icon_row).text_color(theme.muted)
            }
        };
        let raised = theme.surface;
        let line = div()
            .id(format!("section-{id}"))
            .flex_none()
            .motion(design::slides())
            .border_t_1()
            .when(first, Styled::border_t_0)
            .border_color(theme.border)
            .px(rem(sizes.side))
            .min_h(if sizes.touch { rem(49.) } else { rem(37.) })
            .flex()
            .items_center()
            .gap(space::SM)
            .hover(move |style| style.bg(raised))
            .when(lit, |line| line.bg(theme.hover))
            .child(words)
            .child(arrow);
        let line = items
            .item(place, design::pressed_row(line, ladder), Role::Button)
            .aria_label(label)
            .aria_busy(fold == Fold::Reading)
            .aria_expanded(fold == Fold::Open);
        heading(format!("section-{id}-head"), 2)
            .flex_none()
            .when(CLOSED.first() == Some(&word), |head| head.pt(space::LG))
            .child(line)
    })
}

fn live_head(view: &List, under_way: Option<u64>, at_work: usize, look: &Look) -> Stateful<Div> {
    let (said, beside) = section_words(Word::Active, under_way, Beside::AtWork(at_work));
    let more = view.says_beside(&beside, look);
    heading("section-active-head", 2)
        .flex_none()
        .px(rem(look.sizes.side))
        .min_h(if look.sizes.touch { rem(49.) } else { rem(37.) })
        .flex()
        .items_center()
        .child(head_words(said, more, false, look))
}

fn head_words(said: String, more: Option<String>, older: bool, look: &Look) -> Div {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_baseline()
        .gap(space::SM);
    let title = div().when(!sizes.narrow, Styled::flex_none).min_w_0();
    let title = match older {
        true => title.text_type(sizes.now),
        false => title
            .text_type(sizes.section)
            .font_weight(FontWeight::SEMIBOLD),
    };
    let caption = more.map(|more| {
        design::caption_lines(div(), ladder)
            .min_w_0()
            .text_type(if older { sizes.now } else { sizes.small })
            .text_color(theme.muted)
            .child(more)
    });
    design::wraps(words, ladder)
        .child(title.child(said))
        .children(caption)
}

pub(crate) fn heading(id: impl Into<ElementId>, level: usize) -> Stateful<Div> {
    div().id(id).role(Role::Heading).aria_level(level)
}

fn find_field(view: &List, look: &Look, cx: &mut Context<List>) -> Option<Div> {
    let finding = view.finding.as_ref()?;
    let typed = cx.listener(List::find_typed);
    let input = Input::new(find::FIELD, &finding.typed, say!(search_tasks))
        .placeholder(say!(number_title_or_words))
        .on_change(typed);
    let field = design::field(input, &look.ladder, &look.theme).lead("search");
    Some(
        div()
            .flex_none()
            .px(rem(look.sizes.side))
            .py(space::SM)
            .child(field),
    )
}

fn yours(view: &List, room: Rems, look: &Look, cx: &mut Context<List>) -> Option<Stateful<Div>> {
    if let Some(refusal) = view.yours.failed() {
        let retry = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.read_yours(cx));
        return Some(refused("asks", refusal, look, retry));
    }
    let ages = view.yours.rows().map(|row| {
        let since = row.wait.as_ref().map_or(row.updated, |wait| wait.since);
        design::aged("ago", since, crate::words::long_ago).into_any_element()
    });
    let shown = Asks {
        asks: &view.yours.asks,
        hand: &view.yours.hand,
        laid: view.yours_laid,
        ages: ages.collect(),
        room,
        under: offered::under(view, look, cx),
    };
    asks(shown, waits::ASKED, look, cx)
}

pub(crate) const LIST: &str = "tasks-list";

/// What every line of the list is drawn with.
#[derive(Clone)]
struct Painting {
    items: Items,
    came: Rc<HashMap<Key, usize>>,
    room: Rems,
    look: Look,
}

fn list(view: &List, room: Rems, look: &Look, cx: &mut Context<List>) -> Stateful<Div> {
    let moved = cx.processor(|view: &mut List, place: usize, _, cx| view.walk_to(place, cx));
    let pressed = cx.listener(|view: &mut List, press: &Press, _, cx| view.press(press, cx));
    let walked = design::composite(LIST, Role::ListBox, say!(tasks))
        .active(view.laid.stands_at(), view.laid.count())
        .on_move(moved)
        .on_press(pressed);
    let painting = Painting {
        items: walked.items().goes_on(view.laid.goes_on()),
        came: Rc::new(view.came(cx)),
        room,
        look: *look,
    };
    let paint =
        cx.processor(move |view: &mut List, at: usize, _, cx| line(view, at, &painting, cx));
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    let lines = view::list("tasks-lines", view.laid.drawn.clone(), paint).min_h_0();
    if view.is_summary() {
        let lines = lines
            .with_sizing_behavior(ListSizingBehavior::Infer)
            .w_full()
            .flex_initial();
        return walked
            .build()
            .flex_initial()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(lines)
            .on_hover(cx.listener(|view: &mut List, over: &bool, _, cx| {
                view.attend(|live| live.over = *over, cx)
            }))
            .capture_any_mouse_down(cx.listener(|view: &mut List, _: &MouseDownEvent, _, cx| {
                view.attend(|live| live.pressed = true, cx)
            }))
            .capture_any_mouse_up(cx.listener(|view: &mut List, _: &MouseUpEvent, _, cx| {
                view.attend(|live| live.pressed = false, cx)
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view: &mut List, _: &MouseUpEvent, _, cx| {
                    view.attend(|live| live.pressed = false, cx)
                }),
            )
            .on_press_cancel(cx.listener(|view: &mut List, _: &(), _, cx| {
                view.attend(|live| live.pressed = false, cx)
            }));
    }
    let lines = lines.flex_1();
    walked
        .build()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(lines)
}

fn line(view: &List, at: usize, painting: &Painting, cx: &mut Context<List>) -> AnyElement {
    let look = &painting.look;
    let Some(line) = view.laid.line(at) else {
        return div().into_any_element();
    };
    let drawn = match line {
        Line::Asks => yours(view, painting.room, look, cx).map(Stateful::into_any_element),
        Line::Head { word, place, fold } => {
            Some(head(view, *word, *place, *fold, at == 0, painting, cx).into_any_element())
        }
        Line::LiveHead { under_way, at_work } => {
            Some(live_head(view, *under_way, *at_work, look).into_any_element())
        }
        Line::DayHead => Some(day::head(view, look).into_any_element()),
        Line::Day => Some(day::columns(view, look, cx).into_any_element()),
        Line::State(section) => state(view, *section, look, cx),
        Line::Task {
            section,
            place,
            row,
            since,
        } => {
            let chain = view.around.chain.as_deref();
            let drawn = Drawn {
                id: section.row_id(row.id),
                address: chain.and_then(|chain| crate::task_link(chain, row.id)),
                shown: view.shown(*section, row),
                since: *since,
                is_lit: view.laid.is_lit(*place),
                turn: painting.came.get(&line.key()).copied(),
                place: *place,
                kept: painting.items.kept(*place),
            };
            Some(task(drawn, painting, cx).into_any_element())
        }
        Line::More(section) => more(view, *section, look, cx).map(Stateful::into_any_element),
        Line::Room(rows) => {
            let room = div().h(day::room_under(*rows, &look.sizes));
            Some(room.into_any_element())
        }
    };
    div()
        .id(line.key().id())
        .flex()
        .flex_col()
        .children(drawn)
        .into_any_element()
}

fn task(drawn: Drawn, painting: &Painting, cx: &mut Context<List>) -> Memo {
    let (items, look) = (painting.items.clone(), painting.look);
    let deps = (drawn.clone(), look.sizes);
    cx.memo(drawn.id.clone(), deps, move |view, _, _| {
        let hands = view.at_it(drawn.shown.row.id);
        task_row::row(&drawn, &hands, &items, &look)
    })
}

fn refused(
    named: &str,
    refusal: &Error,
    look: &Look,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let said = design::sentence(refusal);
    design::refused(named, said, &look.ladder, &look.theme, retry)
        .flex_none()
        .px(rem(look.sizes.side))
}

fn state(view: &List, section: Section, look: &Look, cx: &mut Context<List>) -> Option<AnyElement> {
    let named = section.named();
    if view.is_summary() {
        let refusal = view.live_refusal()?;
        let retry = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.read_anew(cx));
        return Some(refused("tasks-live", refusal, look, retry).into_any_element());
    }
    let (failed, is_being_read, holds_none) = match section {
        Section::Finished => (view.finished.failed(), view.finished.is_being_read(), false),
        Section::Of(_) | Section::Found => {
            let pages = &view.listing(section)?.pages;
            (pages.failed(), pages.is_loading(), pages.rows().is_empty())
        }
    };
    if let Some(refusal) = failed {
        let retry =
            cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| view.read_again(section, cx));
        let refused = refused(&format!("tasks-{named}"), refusal, look, retry);
        return Some(refused.into_any_element());
    }
    if is_being_read {
        let id = format!("tasks-reading-{named}");
        let tasks = design::coming(id, READING, &look.ladder, &look.theme);
        let tasks = tasks.rows(design::Lead::Nothing, design::placeholder::ROWS);
        return Some(tasks.build().into_any_element());
    }
    holds_none.then(|| quiet_line(section.says_nothing(), &look.theme).into_any_element())
}

fn more(
    view: &List,
    section: Section,
    look: &Look,
    cx: &mut Context<List>,
) -> Option<Stateful<Div>> {
    let further = match section {
        Section::Finished => view.finished.further(),
        Section::Of(_) | Section::Found => view.listing(section)?.pages.further(),
    };
    let pressed =
        cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| view.more_in(section, cx));
    let id = section.more_id();
    let of = say!(tasks_of_section, section = section.said());
    let more = design::show_more(further, (id, &of), &look.ladder, &look.theme, pressed)?;
    let line = div()
        .id(format!("{id}-line"))
        .motion(design::slides())
        .flex_none()
        .py(design::space::SM)
        .child(more);
    Some(line)
}

const NO_TASKS_YET: Words = crate::sentences::press_new_task_to_write;

fn listing(view: &List, window: &mut Window, look: &Look, cx: &mut Context<List>) -> Page {
    let Look { ladder, theme, .. } = look;
    let page = design::page("tasks-page", say!(tasks), Nav::Child, ladder, theme);
    let makes = !view.around.has_no_reader;
    let search = view.is_listing().then(|| {
        let pressed = cx.listener(|view: &mut List, _: &ClickEvent, window, cx| {
            view.find(window, cx);
        });
        let (glyph, said) = match view.finding.is_some() {
            true => ("x", say!(close_search)),
            false => ("search", say!(search_tasks)),
        };
        let glyph = design::icon(glyph, ladder.icon);
        design::icon_button("tasks-find", glyph, said, ladder, theme, pressed)
    });
    let new = makes.then(|| {
        let pressed = cx.listener(|_: &mut List, _: &ClickEvent, _, cx| cx.emit(Began));
        let glyph = design::icon("plus", ladder.icon);
        design::icon_button("tasks-new", glyph, making::NEW, ladder, theme, pressed)
    });
    let nowhere = view.around.nowhere.as_deref().map(|route| {
        let dismiss = cx.listener(|_: &mut List, _: &ClickEvent, _, cx| cx.emit(PutAway));
        design::opens_nothing(route, ladder, theme, dismiss)
    });
    let page = page
        .over_content(nowhere)
        .when_some(search, |page, search| page.trailing(search))
        .when_some(new, |page, new| page.trailing(new));
    match (view.counts.failed(), view.is_listing()) {
        (Some(refusal), _) => {
            let retry = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.read_anew(cx));
            page.child(design::refused(
                "tasks",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            ))
        }
        (None, false) => {
            let nothing = design::empty_scene(
                "tasks-empty",
                scene_view::in_a_hammock(),
                say!(no_tasks),
                match makes {
                    true => NO_TASKS_YET.said(),
                    false => say!(task_shows_here_once_someone),
                },
                ladder,
                theme,
            );
            page.child(match ladder.narrow {
                true => div()
                    .id("tasks-nothing")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(nothing),
                false => nothing,
            })
        }
        (None, true) => {
            let room = cards_room(view, window, look, cx);
            page.children(find_field(view, look, cx))
                .child(list(view, room, look, cx))
        }
    }
}

fn cards_room(view: &List, window: &Window, look: &Look, cx: &Context<List>) -> Rems {
    let (panes, sizes) = (view.around.panes, look.sizes);
    let (cards, rem) = (view.yours.asks.len(), f32::from(window.rem_size()));
    cx.measure(move |size| {
        let across = panes.list_across(size.width).unwrap_or_default();
        sizes.cards_room(Rems(across / rem), cards)
    })
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        let panes = self.around.panes;
        let wide = cx.measure(move |size| panes.list_across(size.width).is_some_and(is_wide));
        let look = Look {
            sizes: Sizes::of(&ladder, wide),
            theme: *cx.global::<Theme>(),
            ladder,
        };
        if self.is_summary() {
            let room = cards_room(self, window, &look, cx);
            return list(self, room, &look, cx).into_any_element();
        }
        listing(self, window, &look, cx).into_any_element()
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &window.ladder();
        if !self.framing_heard {
            return div().id("tasks-unframed").w_full().into_any_element();
        }
        if self.is_summary() {
            return div()
                .w_full()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.list().clone())
                .into_any_element();
        }
        if let Some(id) = self.shown().filter(|_| self.in_a_card) {
            return card::card(self, id, ladder, &theme, cx);
        }
        let panes = Panes::of(self);
        let beside = cx.measure(move |size| panes.beside(size.width));
        let list_beside = beside && panes.has_a_task();
        let list_drawn = beside || !panes.has_a_task();
        let list_pane = list_drawn.then(|| {
            let pane = div().h_full().flex().flex_col();
            let pane = match list_beside {
                true => panes.list.pane(pane),
                false => pane.flex_1().min_w(px(0.)),
            };
            pane.child(self.list().clone())
        });
        let list_edge = list_beside.then(|| {
            design::divider(
                "tasks-list-resize",
                say!(resize_task_list),
                |view: &Tasks, size| Panes::of(view).list.held(size),
                &theme,
                cx,
                |view: &mut Tasks, width| view.list_w = width,
            )
        });
        let draft = self.drafted();
        let details = match (draft, self.open.head()) {
            (None, Some(_)) => self.details_stand(cx),
            _ => Details::Folded,
        };
        let shows_details = details == Details::InPlace;
        let task_pane = panes.has_a_task().then(|| {
            let look = OpenedLook {
                sizes: Opened::of(ladder),
                ladder: *ladder,
                theme,
            };
            let cover = match draft {
                Some(making) => {
                    Some(making::page(self, making, beside, ladder, &theme, cx).into_any_element())
                }
                None if shows_details => Some(detail::details_in_place(self, &look, cx)),
                None => None,
            };
            let opened = self.opened.map(|id| {
                let page = detail::task_page(self, id, beside, details, &look, cx);
                match cover.is_some() {
                    true => div().hidden().child(page).into_any_element(),
                    false => page,
                }
            });
            let pane = div()
                .h_full()
                .flex()
                .flex_col()
                .children(cover)
                .children(opened);
            match list_beside {
                true => panes.list.rest(pane),
                false => pane.flex_1().min_w(px(0.)),
            }
        });
        let drafting = draft.is_some();
        let is_pushed = drafting || (self.opened.is_some() && self.visits.pops(1));
        let pushed = shows_details || (!beside && is_pushed);
        let (told_at, told) = self.tells();
        let panes = div()
            .id("tasks-panes")
            .relative()
            .size_full()
            .flex()
            .children(list_pane)
            .children(list_edge)
            .children(task_pane)
            .child(self.told.tells(told_at, told, cx));
        let pictures = self.list().tells(|list| list.seen.clone());
        div()
            .id("tasks")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(pushed, |root| {
                root.on_back(
                    cx.listener(move |view: &mut Tasks, _: &BackEvent, window, cx| {
                        match (drafting, shows_details) {
                            (true, _) => view.leave_the_new_one(cx),
                            (false, true) => return view.toggle_details(cx),
                            (false, false) => view.back(cx),
                        }
                        view.gives_the_list_the_keys(window, cx);
                    }),
                )
            })
            .child(pictures_over("tasks-pictures", panes, pictures))
            .into_any_element()
    }
}

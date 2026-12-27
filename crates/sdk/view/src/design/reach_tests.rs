//! What the keyboard and a screen reader meet in the kit's own parts.
use super::*;
use crate::wire;
use gpui::accesskit::Live;

fn heard<E: crate::IntoElement>(element: impl FnOnce() -> E) -> wire::Node {
    let (node, ..) = crate::testing::lower(|_: &mut Context<()>| element());
    crate::testing::assert_accessible(&node);
    node
}

fn found<'a>(node: &'a wire::Node, role: Role, out: &mut Vec<&'a wire::Interactivity>) {
    let own = node.interactivity().filter(|own| own.role == Some(role));
    out.extend(own);
    for child in node.children() {
        found(child, role, out);
    }
}

fn all(node: &wire::Node, role: Role) -> Vec<&wire::Interactivity> {
    let mut out = Vec::new();
    found(node, role, &mut out);
    out
}

fn places(node: &wire::Node, role: Role) -> Vec<(Option<usize>, Option<usize>)> {
    let place = |item: &wire::Interactivity| (item.aria.position_in_set, item.aria.size_of_set);
    all(node, role).into_iter().map(place).collect()
}

#[test]
fn a_choice_says_its_place_among_the_others() {
    let theme = Theme::light();
    let placed = [(Some(1), Some(2)), (Some(2), Some(2))];
    let tabs = heard(|| {
        let bar = composite("pages", Role::TabList, "Pages")
            .orientation(Orientation::Horizontal)
            .active(0, 2)
            .on_move(|_, _, _| {});
        let items = bar.items();
        let page = |index: usize| {
            let click = items.click(index);
            let page = tab(("page", index), "Page", index == 0, &POINTER, &theme, click);
            items.placed(index, page, Role::Tab)
        };
        strip(bar.build(), &POINTER, &theme).children((0..2).map(page))
    });
    assert_eq!(places(&tabs, Role::Tab), placed);
    let menu = heard(|| {
        let item = |id: &'static str| menu_item(id, id, &POINTER, &theme, |_, _, _| {});
        menu("menu", "Actions", gpui::point(px(0.), px(0.)), &theme)
            .on_move(|_, _, _| {})
            .item(item("Open"))
            .item(item("Remove"))
    });
    assert_eq!(places(&menu, Role::MenuItem), placed);
    for ladder in [&POINTER, &TOUCH] {
        let choice = heard(|| {
            let choices = ["Day", "Week"].map(|name| (name.into(), name.into()));
            segmented("span", "Span", ladder, &theme, None, choices, |_, _, _| {})
        });
        assert_eq!(places(&choice, Role::RadioButton), placed);
    }
}

#[test]
fn a_choice_of_a_list_partly_read_says_its_place_and_not_how_many() {
    let log = |goes_on: bool| {
        heard(move || {
            let list = composite("log", Role::ListBox, "Log").active(0, 2);
            let list = list.on_press(|_, _, _| {});
            let items = list.items().goes_on(goes_on);
            let entry = |at: usize| {
                let entry = div().id(("entry", at)).aria_selected(false);
                items.item(at, entry.child("Entry"), Role::ListBoxOption)
            };
            list.children((0..2).map(entry)).build()
        })
    };
    let whole = [(Some(1), Some(2)), (Some(2), Some(2))];
    assert_eq!(places(&log(false), Role::ListBoxOption), whole);
    let partly = [(Some(1), None), (Some(2), None)];
    assert_eq!(places(&log(true), Role::ListBoxOption), partly);
}

#[test]
fn a_grids_cell_says_no_place_in_a_line() {
    let grid = heard(|| {
        let grid = composite("days", Role::Grid, "Days")
            .grid(2)
            .active(0, 4)
            .on_press(|_, _, _| {});
        let items = grid.items();
        let cell = |day: usize| {
            let cell = div().id(("day", day)).child(format!("{day}"));
            items.item(day, cell, Role::GridCell)
        };
        grid.children((0..4).map(cell)).build()
    });
    assert_eq!(places(&grid, Role::GridCell), [(None, None); 4]);
}

#[test]
fn a_button_under_way_keeps_its_ring_and_its_place_among_the_items() {
    let theme = Theme::light();
    for ladder in [&POINTER, &TOUCH] {
        for kind in [Kind::Outline, Kind::Primary, Kind::Quiet, Kind::Danger] {
            let busy = heard(|| {
                button("save", "Save", ladder, &theme, |_, _, _| {})
                    .kind(kind)
                    .busy(true)
            });
            let [save] = all(&busy, Role::Button)[..] else {
                panic!("one button: {busy:?}")
            };
            assert!(save.focus_visible.is_some(), "{kind:?}");
        }
        let item = heard(|| {
            let row = composite("row", Role::Grid, "Row")
                .active(0, 1)
                .on_press(|_, _, _| {});
            let save = button("save", "Save", ladder, &theme, |_, _, _| {});
            row.children([save.item(true).busy(true)]).build()
        });
        let [save] = all(&item, Role::Button)[..] else {
            panic!("one button: {item:?}")
        };
        assert!(save.aria.active_descendant && !save.focusable);
    }
}

#[test]
fn a_fields_problem_is_told_as_it_lands() {
    let theme = Theme::light();
    let text = crate::TextField::new("ada");
    let form = heard(|| {
        let name = |id: &'static str| field(crate::Input::new(id, &text, id), &POINTER, &theme);
        div()
            .id("form")
            .child(name("name").problem("Too long."))
            .child(name("handle").problem("Taken."))
    });
    let told: Vec<_> = all(&form, Role::Alert)
        .into_iter()
        .map(|alert| (alert.aria.live, alert.aria.value.as_deref()))
        .collect();
    let live = Some(Live::Assertive);
    assert_eq!(told, [(live, Some("Too long.")), (live, Some("Taken."))]);
}

#[test]
fn a_figure_and_a_meter_are_each_heard_as_one_thing() {
    let theme = Theme::light();
    let figure =
        heard(|| figure("state", "Program state", "12 MB", &POINTER, &theme).note("of 1 GB"));
    let [said] = all(&figure, Role::Label)[..] else {
        panic!("one label: {figure:?}")
    };
    let words = Some("Program state, 12 MB, of 1 GB");
    assert_eq!(said.aria.label.as_deref(), words);
    assert_eq!(said.aria.value.as_deref(), words);
    let meter = heard(|| meter("cpu", "CPU", "1 of 2", 0.5, &POINTER, &theme).note("Half"));
    let [said] = all(&meter, Role::Meter)[..] else {
        panic!("one meter: {meter:?}")
    };
    let aria = &said.aria;
    let words = [&aria.label, &aria.value, &aria.description].map(|words| words.as_deref());
    assert_eq!(words, [Some("CPU"), Some("1 of 2"), Some("Half")]);
    assert_eq!(aria.numeric_value, Some(0.5));
}

#[test]
fn a_pane_over_a_body_is_a_dialog_and_the_body_keeps_its_path() {
    let theme = Theme::light();
    let over = |open: bool| {
        heard(|| {
            let body = div().id("list").child("Ada");
            let pane = open.then(|| div().id("detail").child("Ada, 42"));
            super::over("members", "Ada", body, pane, &theme).on_dismiss(|_, _, _| {})
        })
    };
    let wire::Node::Overlay {
        id,
        label,
        on_dismiss,
        children,
        ..
    } = over(true)
    else {
        panic!("a dialog over the body")
    };
    assert_eq!(label.as_deref(), Some("Ada"));
    assert!(on_dismiss.is_some());
    let shut = over(false);
    assert_eq!(shut.identity(), Some(&id));
    assert_eq!(children[0].identity(), shut.children()[0].identity());
}

#[test]
fn a_link_cards_fold_says_whether_it_is_open() {
    let theme = Theme::light();
    for unfolded in [true, false] {
        let card = heard(|| {
            let card = LinkCard {
                link: "duck://net/@a/pages/1",
                label: Some("Plan"),
                caption: Some("Pages · 1"),
                standing: None,
                unfolded,
                shows: LinkShows::Framed(|size| size.height),
                arriving: false,
                slim: false,
            };
            link_card("plan", card, &POINTER, &theme, |_, _, _| {}, |_, _, _| {})
        });
        let [fold] = all(&card, Role::Button)[..] else {
            panic!("one fold: {card:?}")
        };
        assert_eq!(fold.aria.expanded, Some(unfolded));
    }
}

#[test]
fn a_link_card_says_nothing_until_it_is_named_and_then_no_word_twice() {
    let theme = Theme::light();
    let drawn = |label: Option<&str>, caption: &str| {
        let card = LinkCard {
            link: "duck://net-0a1b2c3d/@a/pages/1796724416",
            label,
            caption: Some(caption),
            standing: None,
            unfolded: false,
            shows: LinkShows::Framed(|size| size.height),
            arriving: false,
            slim: false,
        };
        let card = heard(|| link_card("card", card, &POINTER, &theme, |_, _, _| {}, |_, _, _| {}));
        crate::testing::texts(Some(&card))
    };
    assert_eq!(drawn(None, "Pages"), [NOT_SAID, NOT_SAID]);
    assert_eq!(drawn(Some("Pages"), "Pages"), ["Pages", NOT_SAID]);
    assert_eq!(drawn(Some("Roadmap"), "Pages"), ["Roadmap", "Pages"]);
}

#[test]
fn an_unfolded_link_card_writes_its_whole_title_and_no_line_its_view_has_none_for() {
    let theme = Theme::light();
    for slim in [true, false] {
        for unfolded in [true, false] {
            let (card, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
                let card = LinkCard {
                    link: "duck://net-0a1b2c3d/@a/task/7",
                    label: Some("Unlist the relay that takes no calls once its owner says so"),
                    caption: (!unfolded).then_some("Task · 7"),
                    standing: None,
                    unfolded,
                    shows: LinkShows::Framed(|size| size.height),
                    arriving: false,
                    slim,
                };
                link_card("card", card, &TOUCH, &theme, |_, _, _| {}, |_, _, _| {})
            });
            let title = "Unlist the relay that takes no calls once its owner says so";
            let lines: Vec<&str> = match unfolded {
                true => vec![title],
                false => vec![title, "Task · 7"],
            };
            assert_eq!(crate::testing::texts(Some(&card)), lines);
            let cut: Vec<&str> = match unfolded {
                true => vec![],
                false => lines,
            };
            assert_eq!(crate::testing::cut(&card, &styles), cut, "slim {slim}");
        }
    }
}

#[test]
fn what_opens_a_link_is_carried_by_that_link_and_a_cards_fold_by_none() {
    const PLAN: &str = "duck://net/@a/pages/1";
    let theme = Theme::light();
    let carried = |node: &wire::Node, role: Role| -> Vec<Option<String>> {
        let address = |own: &wire::Interactivity| own.resource.as_ref().map(ToString::to_string);
        all(node, role).into_iter().map(address).collect()
    };
    let leads = [Some(PLAN.to_owned())];
    let button = heard(|| open_button("open", "Open the plan", PLAN.to_owned(), &POINTER, &theme));
    assert_eq!(carried(&button, Role::Button), leads);
    let link = heard(|| link("plan", "Plan", PLAN, &POINTER, &theme));
    assert_eq!(carried(&link, Role::Link), leads);
    let card = LinkCard {
        link: PLAN,
        label: Some("Plan"),
        caption: Some("Pages · 1"),
        standing: None,
        unfolded: true,
        shows: LinkShows::Framed(|size| size.height),
        arriving: false,
        slim: false,
    };
    let card = heard(|| link_card("plan", card, &POINTER, &theme, |_, _, _| {}, |_, _, _| {}));
    assert_eq!(carried(&card, Role::Link), leads);
    assert_eq!(carried(&card, Role::Button), [None]);
}

//! Changes: the filter rail with "Needs my judgment" on top, the list, and
//! the form that opens or edits one.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use view::prelude::*;
use view::{Div, Stateful, UntilRead, wire};

use crate::Forge;
use crate::select::Standing;
use crate::state::{ChangeForm, Filter, RepoTab};
use crate::turned::Turned;
use crate::ui::components::{badge, button, empty_state, heading, id, quiet, rest_of};
use crate::ui::{landed, pending, reading, staged, to_come, under};
use crate::words;
use forge_contract::{ChangeState, ChangeSummary, Query, ReviewCounts};
use view::design::Ladder;

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let form = forge.change_form();
    let form = form.map(|form| self::form(form, forge, cx, theme, ladder));
    under(div().id(id("forge-changes")))
        .child(filters(forge, cx, theme, ladder))
        .children(pending(forge, &forge.changes_scope(), cx, theme, ladder))
        .children(form)
        .child(filtered(forge, cx, theme, ladder))
        .into_any_element()
}

fn filtered(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = under(div().id(id("forge-changes-shown")));
    let (which, is_read) = (forge.filter.slug(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        under(div()).child(listed(forge, cx, &theme, &ladder))
    })
}

fn listed(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let ladder = *ladder;
    let Some(query) = forge.changes_query(&forge.repo_name()) else {
        let [nobody, why] = words::nobodys_changes(forge.session_unread.is_some());
        return empty_state(
            id("forge-changes-nobody"),
            "user-round",
            nobody,
            why,
            &ladder,
            theme,
        )
        .into_any_element();
    };
    let state = match query {
        Query::ReviewRequests { .. } => staged(
            forge,
            &query,
            LIST,
            words::READING_CHANGES,
            cx,
            theme,
            &ladder,
        )
        .map(drop),
        _ => landed(
            forge,
            |forge| &forge.changes,
            &query,
            (LIST, words::READING_CHANGES),
            cx,
            theme,
            &ladder,
        )
        .map(drop),
    };
    if let Err(state) = state {
        return state;
    }
    let asked = matches!(query, Query::ReviewRequests { .. });
    let listed = forge.listed_changes(&query);
    let goes_on = forge.changes_go_on(&query);
    let shown = shown(forge, &query);
    let none = shown.is_empty() && !goes_on;
    if none {
        let is_searched = !forge.change_search.text().trim().is_empty();
        let (title, said) = words::no_changes(forge.filter, is_searched);
        return empty_state(
            id("forge-changes-empty"),
            "git-pull-request",
            title,
            said,
            &ladder,
            theme,
        )
        .into_any_element();
    }
    let mut authors = BTreeMap::new();
    for summary in shown.iter().map(|at| &listed[*at]) {
        if !authors.contains_key(&summary.author) {
            authors.insert(
                summary.author.clone(),
                forge.principal_name(&summary.author),
            );
        }
    }
    let count = shown.len();
    let shown = Rc::new(shown);
    let (at, _) = crate::ui::components::cursor(forge, LIST);
    let marks = Rc::new(Marks {
        authors,
        active: at.min(count.saturating_sub(1)),
        walked: crate::ui::components::walked(forge, LIST),
    });
    let pressed = (query.clone(), shown.clone());
    let (list, items) = crate::ui::components::list(
        LIST,
        say!(changes),
        count,
        Some(&forge.changes_scroll),
        forge,
        cx,
        move |forge, index, _, cx| {
            let (query, shown) = &pressed;
            let listed = forge.listed_changes(query);
            let summary = shown.get(index).and_then(|at| listed.get(*at));
            let n = summary.map(|summary| summary.n);
            if n.is_some() {
                forge.open_change(n, cx);
                forge.turns(Turned::Into, cx);
            }
        },
    );
    let items = items.goes_on(goes_on);
    let theme = *theme;
    let rows = crate::ui::components::window(
        "forge-changes-rows",
        count + usize::from(goes_on),
        None,
        Some(&forge.changes_scroll),
        cx.processor(move |forge: &mut Forge, range: Range<usize>, _, cx| {
            if range.end > count {
                forge.read_on(&query);
            }
            let listed = forge.listed_changes(&query);
            let row = |index: usize| {
                if index == count {
                    let more = ("forge-changes-more", words::READING_CHANGES);
                    let listed = forge.changes.get(&query);
                    return rest_of(listed, &query, more, cx, (&ladder, &theme));
                }
                let summary = shown.get(index).and_then(|at| listed.get(*at));
                let row = summary.map(|summary| {
                    let opened = (summary, forge.change_link(summary.n));
                    change_row(opened, asked, index, &marks, &items, &theme, &ladder)
                });
                row.unwrap_or_else(|| div().into_any_element())
            };
            range.map(row).collect::<Vec<AnyElement>>()
        }),
    );
    list.child(rows).into_any_element()
}

pub(crate) const LIST: &str = "forge-changes-list";

pub(crate) fn shown(forge: &Forge, query: &Query) -> Vec<usize> {
    let listed = forge.listed_changes(query);
    let needle = forge.change_search.text().trim().to_lowercase();
    (0..listed.len())
        .filter(|at| listed[*at].title.to_lowercase().contains(&needle))
        .collect()
}

struct Marks {
    authors: BTreeMap<forge_contract::Principal, String>,
    active: usize,
    walked: bool,
}

const SEARCH_W: Pixels = px(220.);
const DOT: Pixels = px(6.);

fn change_row(
    (summary, address): (&ChangeSummary, Option<String>),
    asked: bool,
    index: usize,
    marks: &Marks,
    items: &design::Items,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let n = summary.n;
    let author = marks
        .authors
        .get(&summary.author)
        .cloned()
        .unwrap_or_default();
    let (active, walked) = (index == marks.active, marks.walked);
    let dot = match summary.state {
        ChangeState::Open => theme.success,
        ChangeState::Merged => theme.highlight,
        ChangeState::Closed => theme.faint,
    };
    let theme_ = *theme;
    let mut line = div()
        .id(id(format!("forge-change-{n}")))
        .when_some(address, |line, address| line.resource(address))
        .w_full()
        .flex()
        .items_center()
        .gap(design::space::LG)
        .px(crate::ui::PAGE_X)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .hover(move |style| style.bg(theme_.surface))
        .when(walked && active, |line| line.bg(theme_.surface))
        .aria_selected(false)
        .aria_label(change_said(summary, &author, asked))
        .child(
            div()
                .id(id(format!("forge-change-state-{n}")))
                .size(DOT)
                .flex_none()
                .rounded_full()
                .bg(dot)
                .role(Role::Image)
                .aria_label(words::change_state(summary.state)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::HAIR)
                .child(
                    div()
                        .flex()
                        .gap(design::space::XS)
                        .min_w(px(0.))
                        .child(
                            div()
                                .min_w(px(0.))
                                .truncate()
                                .font_weight(view::FontWeight::MEDIUM)
                                .child(summary.title.clone()),
                        )
                        .child(div().text_color(theme.muted).child(format!("#{n}"))),
                )
                .child(
                    div()
                        .child(words::wanted(summary, &author))
                        .text_type(design::text::SECONDARY)
                        .text_color(theme.muted),
                ),
        );
    if asked {
        line = line.child(badge(
            id(format!("forge-change-requested-{n}")),
            design::capital(say!(review_requested)),
            ladder,
            theme.accent_foreground,
            theme.accent_soft,
        ));
    }
    let line = line.child(verdicts(&summary.verdicts, n, theme)).child(
        div()
            .w(design::widths::LABEL)
            .flex_none()
            .flex()
            .justify_end()
            .child(quiet(words::comments(summary.comment_count), theme)),
    );
    items
        .item(index, line, Role::ListBoxOption)
        .into_any_element()
}

pub(crate) fn change_said(summary: &ChangeSummary, author: &str, asked: bool) -> String {
    let requested = asked.then_some(say!(review_requested));
    let counts = &summary.verdicts;
    let verdicts = (counts.approve + counts.request_changes > 0)
        .then(|| words::verdicts(counts.approve, counts.request_changes));
    design::heard([
        summary.title.clone(),
        format!("#{} · {}", summary.n, words::change_state(summary.state)),
        words::wanted(summary, author),
        requested.unwrap_or_default().to_owned(),
        verdicts.unwrap_or_default(),
        words::comments(summary.comment_count),
    ])
}

pub(crate) fn state_chip(state: ChangeState, n: u64, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let (foreground, background) = match state {
        ChangeState::Open => (theme.success, theme.success_soft),
        ChangeState::Merged => (theme.highlight, theme.highlight_soft),
        ChangeState::Closed => (theme.muted, theme.surface_raised),
    };
    badge(
        id(format!("forge-change-state-{n}")),
        design::capital(words::change_state(state)),
        ladder,
        foreground,
        background,
    )
    .into_any_element()
}

fn verdicts(counts: &ReviewCounts, n: u64, theme: &Theme) -> AnyElement {
    if counts.approve + counts.request_changes + counts.comment == 0 {
        return div().into_any_element();
    }
    div()
        .id(id(format!("forge-change-verdicts-{n}")))
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(words::verdicts(counts.approve, counts.request_changes))
        .into_any_element()
}

fn filters(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const STATES: [Filter; 3] = [Filter::Open, Filter::Merged, Filter::Closed];
    let states = design::segmented(
        id("forge-filter-states"),
        say!(change_state),
        ladder,
        theme,
        STATES.iter().position(|state| *state == forge.filter),
        STATES.map(|filter| {
            let label = match (filter, forge.open_changes()) {
                (Filter::Open, Some(count)) => say!(open_count, count),
                _ => filter.label().to_owned(),
            };
            (id(format!("forge-filter-{}", filter.slug())), label.into())
        }),
        cx.processor(|forge, picked: usize, _, cx| forge.set_filter(STATES[picked], cx)),
    );
    let mut bar = div()
        .id(id("forge-filters"))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .px(crate::ui::PAGE_X)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(states);
    let mine: &[Filter] = match forge.only_reads() {
        true => &[],
        false => &[Filter::Judgment, Filter::Authored, Filter::Involves],
    };
    if !mine.is_empty() {
        bar = bar.child(div().w(px(1.)).h(px(18.)).bg(theme.border));
    }
    for filter in mine.iter().copied() {
        let pick = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.set_filter(filter, cx));
        bar = bar.child(
            button(
                id(format!("forge-filter-{}", filter.slug())),
                filter.label(),
                ladder,
                theme,
                pick,
            )
            .kind(design::Kind::Quiet)
            .selected(forge.filter == filter)
            .enabled(forge.me_principal().is_some()),
        );
    }
    bar.child(
        div().ml_auto().flex_none().w(SEARCH_W).child(
            design::field_box(
                Input::new(
                    id("forge-changes-search"),
                    &forge.change_search,
                    say!(search_changes),
                ),
                &design::POINTER,
                theme,
            )
            .w(SEARCH_W)
            .placeholder(say!(search_titles)),
        ),
    )
    .into_any_element()
}

pub(crate) fn form(
    form: &ChangeForm,
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let submit = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.submit_change(cx);
        let form = forge.change_form();
        if form.is_some_and(|form| !form.error.is_empty()) {
            window.focus(id("forge-change-title"));
        }
    });
    let gives_back = match (form.edit, forge.nav().tab) {
        (Some(_), _) => "forge-edit-change",
        (None, RepoTab::Refs) => crate::ui::refs::LIST,
        (None, _) => "forge-changes-search",
    };
    let cancel = cx.listener(move |forge, _: &ClickEvent, window, cx| {
        forge.cancel_change(cx);
        window.focus(id(gives_back));
    });
    let standing = forge.form_standing().map(|standing| match standing {
        Standing::Said(said) => quiet(said, theme),
        Standing::Comparing => {
            to_come::standing(to_come::NEW_CHANGE, ladder.secondary, theme).into_any_element()
        }
    });
    let endpoints = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(quiet(words::endpoints(&form.from, &form.into), theme))
        .children(standing);
    let card = div()
        .id(id("forge-change-form"))
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .m(design::space::BLOCK)
        .p(design::space::LG)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.surface)
        .child(heading(
            id("forge-change-form-title"),
            match form.edit {
                Some(n) => words::edit_change(n),
                None => say!(new_change).to_owned(),
            },
            2,
            theme,
        ))
        .child(endpoints)
        .child(form_fields(form, forge, cx, theme))
        .child(reviewers(form, forge, cx, theme, ladder));
    card.child(
        div()
            .flex()
            .gap(design::space::SM)
            .child(div().flex_1())
            .child(button(
                id("forge-change-cancel"),
                say!(cancel),
                ladder,
                theme,
                cancel,
            ))
            .child(
                button(
                    id("forge-change-submit"),
                    if form.edit.is_some() {
                        say!(save)
                    } else {
                        say!(open)
                    },
                    ladder,
                    theme,
                    submit,
                )
                .kind(design::Kind::Primary)
                .busy(forge.sending(form.sent))
                .enabled(forge.may_write()),
            ),
    )
    .into_any_element()
}

fn form_fields(form: &ChangeForm, forge: &Forge, cx: &mut Context<Forge>, theme: &Theme) -> Div {
    let sending = forge.sending(form.sent);
    let title = cx.listener(|forge, _: &wire::TextChange, _, cx| {
        if let Some(form) = forge.change_form_mut() {
            form.error.clear();
        }
        cx.notify();
    });
    let title = Input::new(id("forge-change-title"), &form.title, say!(change_title))
        .w_full()
        .placeholder(say!(what_this_change_does))
        .disabled(sending)
        .on_change(title)
        .when(forge.may_write(), |title| {
            title.on_submit(cx.listener(|forge, _: &(), _, cx| forge.submit_change(cx)))
        });
    let title = design::field(title, &design::POINTER, theme)
        .when(!form.error.is_empty(), |title| {
            title.problem(form.error.clone())
        });
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(title)
        .child(
            design::field_box(
                Textarea::new(id("forge-change-body"), &form.body, say!(change_body)),
                &design::POINTER,
                theme,
            )
            .placeholder(say!(why_it_changes))
            .disabled(sending)
            .min_h(design::size::CONTROL * 4.)
            .w_full(),
        )
}

fn reviewers(
    form: &ChangeForm,
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let toggle = |forge: &mut Forge, key: forge_contract::Principal, _: &mut Window| {
        if let Some(form) = forge.change_form_mut() {
            if let Some(at) = form.reviewers.iter().position(|held| *held == key) {
                form.reviewers.remove(at);
            } else {
                form.reviewers.push(key);
            }
        }
    };
    let named = ("forge-reviewers", say!(reviewers));
    let (row, people) = people_picker(forge, named, &form.reviewers, toggle, cx, theme, ladder);
    let row = row
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XXS)
        .child(quiet(say!(reviewers), theme))
        .children(people);
    div()
        .id(id("forge-change-reviewers"))
        .child(row)
        .into_any_element()
}

pub(crate) fn people_picker(
    forge: &Forge,
    (key, label): (&'static str, &'static str),
    chosen: &[forge_contract::Principal],
    pick: impl Fn(&mut Forge, forge_contract::Principal, &mut Window) + Clone + 'static,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> (Stateful<Div>, Vec<AnyElement>) {
    let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.show_more_people(cx));
    let (more, further) = (format!("{key}-more"), forge.people.further());
    let more = design::show_more(further, (&more, say!(people)), ladder, theme, press);
    let more = more.map(|more| more.px_0().into_any_element());
    let offered = forge.offered();
    let others = chosen.iter().filter(|person| !offered.contains(person));
    let people: Vec<forge_contract::Principal> = others.chain(&offered).cloned().collect();
    let numbers: Vec<u64> = people
        .iter()
        .map(|person| person.account().unwrap_or_default())
        .collect();
    let presses = people.iter().zip(&numbers).map(|(person, number)| {
        let (pick, person) = (pick.clone(), person.clone());
        let click = cx.listener(move |forge, _: &ClickEvent, window, cx| {
            pick(forge, person.clone(), window);
            cx.notify();
        });
        design::Presses::of(number.to_string()).press(click)
    });
    let presses: Vec<design::Presses> = presses.collect();
    if presses.is_empty() {
        let nobody = || match forge.people.is_loading() {
            true => reading("forge-people", words::READING_PEOPLE, theme, ladder),
            false => quiet(say!(no_member_has_this_name), theme),
        };
        return (div().id(key), vec![more.unwrap_or_else(nobody)]);
    }
    let stand = &forge.on_page.people;
    let moved = cx.processor(|forge, stand: design::Stand, _, cx| {
        forge.on_page.people = stand;
        cx.notify();
    });
    let list = design::rows(key, label, stand, presses, moved);
    let (list, made) = design::partly(list, forge.people.goes_on());
    let people = people.iter().zip(numbers).enumerate();
    let people = people.map(|(at, (person, number))| {
        let name = forge.names().spoken(person);
        let click = made.click(at, 0);
        let key_of_person = id(format!("{key}-{number}"));
        let person = button(key_of_person, name.clone(), ladder, theme, click)
            .selected(chosen.contains(person));
        made.row(at, name, div().id(id(format!("{key}-row-{number}"))))
            .child(made.button(at, 0, person))
            .into_any_element()
    });
    let people = people.chain(more).collect();
    (list, people)
}

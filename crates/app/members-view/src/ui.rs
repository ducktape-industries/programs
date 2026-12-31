//! The desk's members, drawn under a pointer (the root picks this tree when
//! `window.touch()` is false; the phone's is `phone`): the list on the
//! left, the chosen account docked on the right, or floating over the list
//! when the window is too narrow for both. Colour is kept for what it says:
//! the Highlight on an agent's avatar, and the badges of a standing.
//! Everything else is the window, grey captions and hairlines.
//!
//! Reads the model (`Members`) and `words`; writes the choice, the filter,
//! the chip and the list's dragged width.
use identity_role::{Known, Nature};
use view::design::{Column, Lead, placeholder, size, space, text, widths};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, UntilRead, explorer};

use crate::activity::Recent;
use crate::member::{Member, Row, Stand};
use crate::roster::{Instead, Line};
use crate::{
    Device, Group, Members, Page, Told, name_or_number, no_account, place_of, refused, seat_badge,
    spoken, standing_badge, words,
};
use view::design::Ladder;

mod approvals;
mod guarding;
mod invites;
mod lines;
pub(crate) mod phone;

/// The list pane's width until it is dragged.
const LIST: f32 = 400.;
/// The list's width bounds when docked; the detail keeps its [`DETAIL_MIN`].
const LIST_W: (f32, f32) = (320., 560.);
const DETAIL_MIN: f32 = 440.;
const MARK: Pixels = px(6.);
pub(crate) const WORDS: Rems = design::rem(120.);

/// The desk's members, under a pointer: the list, and the chosen account
/// docked beside it or floating over it.
pub(crate) fn render(
    view: &Members,
    ladder: &Ladder,
    cx: &mut Context<Members>,
) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    // too narrow for the detail beside the list: the list takes the pane
    // and the chosen account floats over it
    let list = beside(view);
    let docked = docks(view, cx);
    let is_over = !docked && view.shows_detail();
    let landed = trust_view::told(view.trust_held(), cx);
    let (under, over) = match is_over {
        true => (None, landed),
        false => (landed, None),
    };
    let screen = div()
        .id("members")
        .relative()
        .flex()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(text::BODY)
        .child(list_pane(view, docked.then_some(list), cx, &theme, ladder))
        .child(view.told.tells("members-told", view.filtered(), cx))
        .child(view.results.told(cx))
        .children(under);
    let screen = match docked {
        true => screen
            .child(design::divider(
                "members-list-resize",
                say!(resize_member_list),
                |view, size| beside(view).held(size),
                &theme,
                cx,
                |view, width| view.list = Some(width),
            ))
            .child(list.rest(detail_pane(view, cx, &theme, ladder))),
        false => screen,
    };
    let detail = is_over.then(|| {
        detail_pane(view, cx, &theme, ladder)
            .relative()
            .children(over)
    });
    let close = cx.listener(|view, _: &(), _, cx| view.close(cx));
    let screen = design::over("members-detail-over", say!(account), screen, detail, &theme)
        .on_dismiss(close);
    crate::trust::over(view, screen, ladder, &theme, cx)
}

/// The list docked: dragged or [`LIST`] wide, within [`LIST_W`] and never
/// taking the detail's [`DETAIL_MIN`].
fn beside(view: &Members) -> design::SidePane {
    let (least, most) = LIST_W;
    design::SidePane::before(least, DETAIL_MIN)
        .at_most(most)
        .wants(view.list.unwrap_or(LIST))
}

fn docks(view: &Members, cx: &App) -> bool {
    let list = beside(view);
    cx.measure(move |size| list.docks(size.width))
}

fn detail_pane(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let pane = div().id("members-detail").min_w(px(0.)).flex().flex_col();
    let page = *view.pages.top();
    if page == Page::Roster {
        let has_whom_to_choose = !view.lists_nobody();
        return pane.children(has_whom_to_choose.then(|| nobody_chosen(theme)));
    }
    let (theme, ladder) = (*theme, *ladder);
    let place = room().id("members-detail-page");
    let is_read = view.detail_has_what_it_opens_with();
    pane.child(
        cx.until_read(place, place_of(page), is_read, move |view, _, cx| {
            let is_over = !docks(view, cx);
            let shown = room_that_scrolls("members-detail-scrolled");
            room().child(shown.children(detail(view, is_over, cx, &theme, &ladder)))
        }),
    )
}

fn room() -> Div {
    div().flex_1().min_h_0().flex().flex_col()
}

fn room_that_scrolls(id: &'static str) -> Stateful<Div> {
    room().id(id).overflow_y_scroll()
}

fn nobody_chosen(theme: &Theme) -> impl IntoElement {
    div()
        .id("members-none")
        .px(space::BLOCK)
        .py(space::BLOCK)
        .child(design::quiet(say!(choose_member), theme))
}

pub(crate) fn roster(
    view: &Members,
    cx: &Context<Members>,
    drawn: impl Fn(&Members, &mut Context<Members>) -> AnyElement + 'static,
) -> UntilRead {
    let is_reading = view.is_reading();
    let which = match is_reading {
        true => "reading",
        false => "listed",
    };
    let is_read = !is_reading | view.lists_nobody();
    let place = room().id("members-listed");
    cx.until_read(place, which, is_read, move |view, _, cx| {
        room().child(drawn(view, cx))
    })
}

fn list_pane(
    view: &Members,
    docked: Option<design::SidePane>,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let count = view.count().map(words::accounts).unwrap_or_default();
    let (its_theme, its_ladder) = (*theme, *ladder);
    let listed = roster(view, cx, move |view, cx| {
        rows(view, docks(view, cx), cx, &its_theme, &its_ladder)
    });
    div()
        .id("members-list-pane")
        // docked, else the list alone takes the screen
        .map(|pane| match docked {
            Some(list) => list.pane(pane),
            None => pane.flex_1().min_w(px(0.)),
        })
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .px(space::BLOCK)
                .pt(space::LG)
                .pb(space::MD)
                .child(design::heading("members-title", say!(members), 1, theme).flex_1())
                .child(
                    div()
                        .text_type(text::SECONDARY)
                        .text_color(theme.muted)
                        .child(count),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .px(space::BLOCK)
                .pb(space::MD)
                .child(
                    design::field_box(
                        Input::new("members-filter", &view.filter, say!(filter_members)),
                        ladder,
                        theme,
                    )
                    .w_full()
                    .placeholder(say!(filter_by_name_or_number)),
                )
                .child(chips(view, cx, ladder, theme)),
        )
        .children(led_nowhere(view, ladder, theme, cx))
        .child(listed)
}

pub(crate) fn led_nowhere(
    view: &Members,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Members>,
) -> Option<Div> {
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

/// All, People, Agents, Programs, each with how many the network holds.
fn chips(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let choices = view.choices();
    let picked = choices.iter().position(|(group, _, _)| *group == view.only);
    let groups: Vec<Option<Group>> = choices.iter().map(|(group, _, _)| *group).collect();
    let segments = choices
        .iter()
        .enumerate()
        .map(|(index, (_, label, count))| {
            (
                ElementId::Name(format!("members-chip-{index}").into()),
                SharedString::from(words::counted(label, *count)),
            )
        });
    design::segmented(
        "members-kinds",
        say!(members),
        ladder,
        theme,
        picked,
        segments,
        cx.processor(move |view: &mut Members, index: usize, _, cx| {
            view.only = groups[index];
            cx.notify();
        }),
    )
    .when(view.counts_are_coming(), |chips| chips.opacity(0.))
}

/// The four states of the roster: loading, refused, empty, ready.
fn rows(
    view: &Members,
    docked: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match view.instead() {
        Some(Instead::Reading) => {
            return roster_to_come(ladder, theme);
        }
        Some(Instead::Refused(refusal)) => {
            return pad(refused(refusal, cx, ladder, theme)).into_any_element();
        }
        Some(Instead::Nobody { id, title, detail }) => {
            return design::empty_state(id, "users", title, detail, ladder, theme)
                .into_any_element();
        }
        None => {}
    }
    let shown = view.laid.members().count();
    let cursor = view.cursor.filter(|_| !docked);
    let cursor = cursor.filter(|place| *place < shown);
    let chosen = view.selected();
    let chosen = chosen.and_then(|number| view.laid.place_of(number));
    let moved = cx.processor(move |view: &mut Members, place: usize, _, cx| {
        view.laid.reveal(place);
        match view.laid.number(place).filter(|_| docked) {
            Some(number) => view.select(number, cx),
            None => {
                view.cursor = Some(place);
                cx.notify();
            }
        }
    });
    let list = design::composite("members-list", Role::ListBox, say!(members))
        .active(chosen.or(cursor).unwrap_or(0), shown)
        .on_move(moved)
        .on_press(cx.listener(|view, press: &design::Press, _, cx| {
            if let Some(number) = view.laid.number(press.index) {
                view.select(number, cx);
            }
        }));
    let items = list.items().goes_on(view.laid.goes_on());
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Members, at: usize, _, cx| {
        line(view, at, (&items, cursor), cx, &theme, &ladder)
    });
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    let lines = view::list("members-lines", view.laid.drawn.clone(), paint)
        .flex_1()
        .min_h(px(0.));
    list.build()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(lines)
        .into_any_element()
}

fn line(
    view: &Members,
    at: usize,
    (items, cursor): (&design::Items, Option<usize>),
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match view.laid.line(at) {
        Some(Line::Head { group, count }) => group_head(*group, count, at > 0, theme),
        Some(Line::Member(place, face)) => {
            let lit = view.selected() == Some(face.number) || cursor == Some(*place);
            member_row(view, face, lit, (items, *place), ladder, theme).into_any_element()
        }
        Some(Line::More(group)) => list_more(view, *group, cx, ladder, theme),
        Some(Line::FoundMore) => found_more(view, cx, ladder, theme),
        Some(Line::Foot) | None => div().into_any_element(),
    }
}

fn group_head(group: Group, count: &str, is_under_another: bool, theme: &Theme) -> AnyElement {
    div()
        .id(format!("members-group-{}", group.slug()))
        .role(Role::Heading)
        .aria_level(2)
        .flex()
        .justify_between()
        .px(space::BLOCK)
        .pt(space::MD)
        .pb(space::XXS)
        .text_type(text::SECONDARY)
        .text_color(theme.muted)
        .when(is_under_another, |head| {
            head.border_t_1().border_color(theme.border)
        })
        .child(group.label())
        .child(design::mono(count.to_owned()).text_type(text::SECONDARY))
        .into_any_element()
}

pub(crate) fn list_more(
    view: &Members,
    group: Group,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let (id, what) = match group {
        Group::People => ("members-people-more", say!(people_in_text)),
        Group::Agents => ("members-agents-more", say!(agents_in_text)),
        Group::Programs => ("members-programs-more", say!(programs_in_text)),
    };
    let press = cx.listener(move |view, _: &ClickEvent, _, cx| {
        if let Some(listed) = group.list()(view) {
            listed.more(cx);
        }
    });
    let listed = view.lists.get(group as usize);
    let further = listed.map_or(design::Further::Ended, |listed| listed.further());
    let more = design::show_more(further, (id, what), ladder, theme, press);
    more.map_or_else(|| div().into_any_element(), IntoElement::into_any_element)
}

pub(crate) fn found_more(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let press = cx.listener(|view, _: &ClickEvent, _, cx| view.find_more(cx));
    let names = ("members-found-more", say!(accounts_that_match));
    let more = design::show_more(view.found.further(), names, ladder, theme, press);
    more.map_or_else(|| div().into_any_element(), IntoElement::into_any_element)
}

fn member_row(
    view: &Members,
    row: &Known,
    selected: bool,
    (items, index): (&design::Items, usize),
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let theme = *theme;
    let number = row.number;
    let dim = row.note().is_some();
    let names = view.names();
    let kind = match row.kind() {
        // an agent: identity's words name its manager and why it no longer
        // acts
        Some(kind @ identity_role::Kind::Program { .. }) => {
            view::design::kind(&kind, |manager| names.called_or_number(manager))
        }
        _ => row.kind_word(),
    };
    let me = view.me == Some(number);
    let row = design::wraps(div(), ladder)
        .id(format!("members-row-{number}"))
        .when_some(view.link_to(Page::Member(number)), |row, address| {
            row.resource(address)
        })
        .flex()
        .items_center()
        .gap(space::MD)
        .min_h(size::CONTROL)
        .flex_shrink_0()
        .px(space::BLOCK)
        .when(selected, |row| row.bg(theme.surface_raised))
        .when(!selected, |row| {
            row.hover(move |style| style.bg(theme.surface))
        })
        .aria_label(row.called())
        .aria_description(if me {
            format!("{} · {kind}", say!(you))
        } else {
            kind.clone()
        })
        .aria_selected(selected)
        .child(design::face(view.wearer(row), size::AVATAR, &theme))
        .child(
            div()
                .map(|name| match ladder.narrow {
                    true => design::room(name, WORDS),
                    false => name.flex_shrink_0(),
                })
                .flex()
                .items_center()
                .gap(space::XS)
                .child(
                    design::one_line(div(), ladder)
                        .when(dim, |name| name.text_color(theme.muted))
                        .child(row.called()),
                )
                .when(me, |line| {
                    line.child(
                        div()
                            .text_type(text::SECONDARY)
                            .text_color(theme.muted)
                            .child(say!(you)),
                    )
                }),
        )
        .child(
            design::one_line(div(), ladder)
                .map(|what| match ladder.narrow {
                    true => what.w_full(),
                    false => what.flex_1().min_w(px(0.)).text_right(),
                })
                .text_type(text::SECONDARY)
                .text_color(theme.muted)
                .child(kind),
        );
    // the list holds focus and the arrows; the active row is the one
    // assistive technology is told is active
    items.item(index, row, Role::ListBoxOption)
}

pub(crate) fn roster_to_come(ladder: &Ladder, theme: &Theme) -> AnyElement {
    let roster = design::coming("members-loading", say!(reading_roster), ladder, theme);
    let roster = roster.rows(Lead::Face, placeholder::PAGE);
    roster.build().into_any_element()
}

pub(crate) fn account_to_come(
    id: &'static str,
    face: Option<&Known>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let account = design::coming(id, say!(reading_account), ladder, theme);
    let account = match face {
        Some(_) => account,
        None => account.head(Lead::Face),
    };
    let account = account.facts(placeholder::ROWS);
    account.rows(Lead::Nothing, placeholder::ROWS).build()
}

fn pad(inner: impl IntoElement) -> Div {
    div().px(space::BLOCK).py(space::SM).child(inner)
}

fn detail(
    view: &Members,
    is_over: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match crate::Own::of(*view.pages.top()) {
        Some(own) => Some(own_page(view, own, is_over, cx, theme, ladder)),
        None => Some(account(view, view.member()?, is_over, cx, theme, ladder)),
    }
}

fn own_page(
    view: &Members,
    own: &crate::Own,
    is_over: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let title = design::heading("members-own-title", own.title.said(), 1, theme);
    let close = div().children(is_over.then(|| close(cx, ladder, theme)));
    let pane = own_pane(view, own.page, cx, ladder, theme);
    div()
        .flex()
        .flex_col()
        .p(space::BLOCK)
        .child(design::section_bar(title, close).pb(space::LG))
        .children(pane)
        .into_any_element()
}

/// What a page of the reader's own holds, none for any other page.
pub(crate) fn own_pane(
    view: &Members,
    page: Page,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    match page {
        Page::Approvals => Some(approvals::pane(view, cx, ladder, theme)),
        Page::Invites => Some(invites::pane(view, cx, ladder, theme)),
        Page::Roster | Page::Member(_) => None,
    }
}

/// The ways from the reader's own page to the pages only they have, each by its button's id.
pub(crate) fn own_ways(view: &Members, face: &Known) -> Vec<(&'static str, &'static str, String)> {
    let is_the_reader = view.me == Some(face.number);
    let is_asked = matches!(face.nature(), Some(Nature::Person));
    let ways = [
        (Page::Approvals, "members-approvals", is_asked),
        (Page::Invites, "members-invites", true),
    ];
    let open = ways.into_iter().filter(|(.., has)| is_the_reader & has);
    open.filter_map(|(page, id, _)| {
        let own = crate::Own::of(page)?;
        Some((id, own.title.said(), view.link_to(page)?))
    })
    .collect()
}

fn account(
    view: &Members,
    member: &Entity<Member>,
    is_over: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let read = member.get();
    match read.stand() {
        Stand::Is(row) => whole(view, (member, &read, row), is_over, cx, theme, ladder),
        Stand::Coming => {
            let face = view.face(read.number);
            let reads = account_to_come("members-account-reading", face, ladder, theme);
            match face {
                Some(face) => div()
                    .child(head(view, (face, None), is_over, cx, theme, ladder))
                    .child(reads)
                    .into_any_element(),
                None => instead_of_it(reads, is_over, cx, theme, ladder),
            }
        }
        Stand::Refused(refusal) => {
            let refused = pad(refused(refusal, cx, ladder, theme));
            instead_of_it(refused, is_over, cx, theme, ladder)
        }
        Stand::Nobody => {
            let nobody = no_account(read.number, ladder, theme);
            instead_of_it(nobody, is_over, cx, theme, ladder)
        }
    }
}

fn instead_of_it(
    says: impl IntoElement,
    is_over: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let close = is_over.then(|| {
        let close = close(cx, ladder, theme);
        div()
            .flex()
            .justify_end()
            .px(space::BLOCK)
            .pt(space::BLOCK)
            .child(close)
    });
    div().children(close).child(says).into_any_element()
}

fn close(cx: &mut Context<Members>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let close = cx.listener(|view, _: &ClickEvent, _, cx| view.close(cx));
    design::button("members-detail-close", say!(close), ladder, theme, close).into_any_element()
}

fn whole(
    view: &Members,
    (member, read, row): (&Entity<Member>, &Member, &Row),
    is_over: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let head = head(view, (row, Some(row)), is_over, cx, theme, ladder);
    if row.is_linked() {
        return head.into_any_element();
    }
    let mut detail = div()
        .flex()
        .flex_col()
        .child(head)
        .child(crate::status::section(
            view,
            (member, row),
            cx,
            ladder,
            theme,
        ))
        .child(devices(view, row, cx, ladder, theme));
    detail = detail.children(manages(view, member, cx, theme, ladder));
    let (count, policies) = crate::owned::policy_rows(view, &read.policies, ladder, theme);
    let policies = div().flex().flex_col().mx(-space::BLOCK).children(policies);
    detail = detail.child(section(
        "members-policies",
        say!(policies),
        count,
        vec![policies.into_any_element()],
        ladder,
        theme,
    ));
    let signs = !row.devices.is_empty();
    if signs {
        detail = detail.child(activity(&read.activity, member, theme, ladder));
    }
    let stands_still = !signs || crate::member::is_read(&read.activity);
    let is_said = stands_still && row.group() == Group::Agents;
    if is_said {
        detail = detail.child(
            div()
                .id("members-managed-in-settings")
                .px(space::BLOCK)
                .pt(space::LG)
                .text_type(text::SECONDARY)
                .text_color(theme.muted)
                .child(words::managed_where(row.harnessed)),
        );
    }
    detail.into_any_element()
}

/// The avatar, the name, one caption line of what the account is, its bio,
/// what the reader may do about it, and the two ways out of this screen.
fn head(
    view: &Members,
    (face, whole): (&Known, Option<&Row>),
    is_over: bool,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let text = |text: String| div().child(text).into_any_element();
    // each part keeps its words (and the manager its link) on one line;
    // a narrow pane wraps between parts
    let numbered = view.numbered(face.number);
    let mut caption: Vec<Vec<AnyElement>> = vec![vec![text(numbered.clone())]];
    let mut its_manager = None;
    match face.manager() {
        None => caption.push(vec![text(face.kind_word())]),
        Some(manager) => {
            // what the agent is and `managed by`, then the manager's name
            // as a link that chooses the manager here
            let what = format!("{} · {}", face.kind_word(), say!(managed_by_in_text));
            let label = name_or_number(view.names(), manager);
            its_manager = Some(label.clone());
            let link = div()
                .id("members-manager")
                .when_some(view.link_to(Page::Member(manager)), |link, address| {
                    link.resource(address)
                })
                .text_color(theme.foreground)
                .text_decoration_1()
                .role(Role::Link)
                .aria_label(spoken(view.names(), manager))
                .focusable()
                .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| view.select(manager, cx)))
                .child(label)
                .into_any_element();
            caption.push(vec![text(what), link]);
            caption.extend(
                standing_badge("members-standing", face, ladder, theme)
                    .map(|badge| vec![badge.into_any_element()]),
            );
        }
    }
    let has_devices = face.group() != Group::Programs && !face.is_linked();
    if let Some(row) = whole.filter(|_| has_devices) {
        let devices = words::devices(row.devices.len());
        caption.push(vec![text(devices)]);
    }
    if let Some(seat) = whole.and_then(|row| row.seat) {
        caption.push(vec![seat_badge(seat, ladder, theme).into_any_element()]);
    }
    let last = caption.len() - 1;
    let line = caption.into_iter().enumerate().map(|(index, part)| {
        design::wraps(div(), ladder)
            .flex()
            .items_center()
            .gap_x(space::XS)
            .when(!ladder.narrow, |part| part.whitespace_nowrap())
            .children(part)
            .when(index < last, |part| part.child("·"))
    });
    let caption = div()
        .id("members-caption")
        .mt(space::XXS)
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(space::XS)
        .gap_y(space::HAIR)
        .text_type(text::SECONDARY)
        .text_color(theme.muted)
        .children(line);
    let explorer = explorer::account(face.number);
    let dm = view.dm_link(face);
    let bio = whole.and_then(|row| row.bio.clone());
    let called = face.called();
    let names = [numbered.as_str()]
        .into_iter()
        .chain(its_manager.as_deref());
    let caption = view.accounts.once_named(caption, names);
    let title = design::one_line(div(), ladder)
        .id("members-detail-title")
        .min_w_0()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .role(Role::Heading)
        .aria_level(2)
        .child(called.clone());
    let title = view.accounts.once_named(title, [called.as_str()]);
    let named = design::room(div(), WORDS)
        .flex()
        .items_start()
        .gap(space::LG)
        .child(view.worn(face, design::rem(32.), theme))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space::SM)
                        .child(title)
                        .children(crate::trust::badges(view, face, ladder, theme)),
                )
                .child(caption)
                .when_some(bio.filter(|bio| !bio.trim().is_empty()), |who, bio| {
                    who.child(
                        div()
                            .id("members-bio")
                            .mt(space::SM)
                            .max_w(widths::DETAIL)
                            .child(bio),
                    )
                }),
        );
    let buttons = div()
        .flex()
        .flex_wrap()
        .gap(space::XS)
        .children(crate::trust::verbs(view, face, ladder, theme))
        .when_some(dm, |buttons, link| {
            buttons.child(outline_button(
                "members-open-dm",
                say!(open_dm),
                link,
                ladder,
                theme,
            ))
        })
        .children(
            own_ways(view, face)
                .into_iter()
                .map(|(id, label, link)| outline_button(id, label, link, ladder, theme)),
        )
        .child(outline_button(
            "members-explorer",
            say!(explorer),
            explorer,
            ladder,
            theme,
        ))
        .children(is_over.then(|| close(cx, ladder, theme)));
    design::section(theme)
        .id("members-detail-head")
        .child(design::section_bar(named, buttons))
        .children(crate::trust::told(view, face, ladder, theme))
}

fn outline_button(
    id: &'static str,
    label: &'static str,
    link: String,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    design::open_button(id, label, link, ladder, theme)
}

fn section(
    id: &'static str,
    title: &'static str,
    count: String,
    body: Vec<AnyElement>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    design::section(theme)
        .id(id)
        .child(design::section_bar(
            div()
                .id(SharedString::from(format!("{id}-heading")))
                .role(Role::Heading)
                .aria_level(2)
                .child(design::row_title(title, ladder, theme)),
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(count),
        ))
        .child(div().flex().flex_col().children(body))
}

/// A section with nothing in it says so, quietly.
fn empty(text: &'static str, theme: &Theme) -> AnyElement {
    design::quiet(text, theme).into_any_element()
}

fn devices(
    view: &Members,
    row: &Row,
    cx: &Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let body = if row.devices.is_empty() {
        vec![empty(say!(no_devices), theme)]
    } else {
        row.devices
            .iter()
            .enumerate()
            .map(|(index, device)| {
                let label = device.title(index);
                let row = design::table_row(
                    ElementId::named_usize("members-device", index),
                    ladder,
                    theme,
                );
                row.flex_wrap()
                    .child(design::cell(Column::Fixed(widths::COLUMN), label))
                    .children(leaving(index, device, ladder, theme))
                    .child(
                        div()
                            .text_type(text::SECONDARY)
                            .text_color(theme.muted)
                            .child(key_to_copy(view, index, device, cx, ladder, theme)),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .text_type(ladder.secondary)
                            .text_color(theme.muted)
                            .child(words::added(device.added_at)),
                    )
                    .into_any_element()
            })
            .collect()
    };
    section(
        "members-devices",
        say!(devices),
        row.devices.len().to_string(),
        body,
        ladder,
        theme,
    )
}

/// How far a device is from being taken off, once one of the account's keys has asked for it.
pub(crate) fn leaving(
    index: usize,
    device: &Device,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let leaving = device.leaving?;
    Some(design::badge(
        format!("members-device-{index}-leaving"),
        words::leaving(leaving),
        ladder,
        theme.danger,
        theme.danger_soft,
    ))
}

pub(crate) fn key_to_copy(
    view: &Members,
    index: usize,
    device: &Device,
    cx: &Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let whole = device.hex();
    let short = design::short_hex(&whole);
    let heard = words::device_key(&short);
    let id = format!("members-device-{index}-key");
    design::value_to_copy(id, say!(this_devices_key), whole, ladder, theme)
        .shown(short)
        .heard(heard)
        .mono()
        .copies(&view.answers, |view| &mut view.answers, cx)
}

/// The agents a person manages; pressing one chooses it here.
fn manages(
    view: &Members,
    member: &Entity<Member>,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let read = member.get();
    let managed = &read.managed;
    if managed.rows().is_empty() {
        return None;
    }
    let agents: Vec<&Known> = managed.rows().iter().collect();
    let mut body: Vec<AnyElement> = view::keyed(managed.rows(), |agent| {
        format!("members-manages-{}", agent.number)
    })
    .map(|(id, agent)| {
        let number = agent.number;
        let theme = *theme;
        let about = words::agent(number);
        let row = design::table_row(id, ladder, &theme)
            .flex_wrap()
            .hover(move |style| style.bg(theme.surface))
            .role(Role::Button)
            .aria_label(agent.name.clone())
            .aria_description(format!("{about} · {}", agent.life()))
            .focusable()
            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| view.select(number, cx)))
            .child(design::face(view.wearer(agent), size::AVATAR_SM, &theme))
            .child(design::cell(
                Column::Fixed(widths::COLUMN),
                agent.name.clone(),
            ))
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(about),
            )
            .child(div().ml_auto().children(standing_badge(
                "members-manages-standing",
                agent,
                ladder,
                &theme,
            )));
        row.into_any_element()
    })
    .collect();
    body.extend(crate::owned::more(
        ("members-manages-more", say!(agents_in_text)),
        managed.further(),
        member,
        crate::member::managed_slot,
        ladder,
        theme,
    ));
    let count = crate::known(&agents, managed.goes_on());
    let agents = section("members-manages", say!(manages), count, body, ladder, theme);
    Some(agents.into_any_element())
}

fn activity(
    recent: &Loadable<Recent>,
    member: &Entity<Member>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let number = member.get().number;
    let body = match recent {
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "members-activity-loading";
            let acts = design::coming(id, say!(reading_activity), ladder, theme).inset();
            let acts = acts.names(Lead::Nothing, placeholder::ROWS);
            vec![acts.build().into_any_element()]
        }
        Loadable::Failed(refusal) => vec![
            crate::again(
                "members-activity",
                refusal,
                (member, Member::read_activity),
                ladder,
                theme,
            )
            .px_0()
            .into_any_element(),
        ],
        Loadable::Ready(recent) | Loadable::Reloading(recent, _) if recent.items.is_empty() => {
            vec![
                div()
                    .id("members-no-activity")
                    .child(design::quiet(say!(no_activity_recorded), theme))
                    .into_any_element(),
            ]
        }
        Loadable::Ready(recent) | Loadable::Reloading(recent, _) => recent
            .items
            .iter()
            .enumerate()
            .map(|(index, signed)| {
                let color = verdict(signed.applied, theme);
                let mark = div().size(MARK).flex_shrink_0().bg(color);
                let row = design::table_row(
                    ElementId::named_usize("members-signed", index),
                    ladder,
                    theme,
                );
                let title = design::one_line(design::room(div(), WORDS), ladder)
                    .child(signed.title.clone());
                row.flex_wrap()
                    .child(mark)
                    .child(title)
                    .child(
                        design::link(
                            format!("members-tx-{index}"),
                            words::place(signed),
                            explorer::sent(number, signed.height, signed.position),
                            ladder,
                            theme,
                        )
                        .aria_label(words::opens(signed)),
                    )
                    .child(
                        div()
                            .w(widths::NUMBER)
                            .flex()
                            .justify_end()
                            .text_type(text::SECONDARY)
                            .text_color(theme.muted)
                            .child(design::aged("ago", signed.time, design::ago)),
                    )
                    .into_any_element()
            })
            .collect(),
    };
    section(
        "members-activity",
        say!(recent_activity),
        say!(newest_first).to_owned(),
        body,
        ladder,
        theme,
    )
}

fn verdict(applied: bool, theme: &Theme) -> Hsla {
    match applied {
        true => theme.success,
        false => theme.danger,
    }
}

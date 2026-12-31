//! The window: a repositories rail, one content column, one docked panel.
//! Narrow windows fold the rail and the dock into toggles rather than
//! squeezing three columns into one. Each place that shows one page after
//! another keeps the last until the next is read (`stands.rs`).
pub(crate) mod answers;
pub(crate) mod branch;
pub(crate) mod change;
pub(crate) mod changes;
pub(crate) mod code;
pub(crate) mod commits;
pub(crate) mod components;
pub(crate) mod conversation;
pub(crate) mod counts;
pub(crate) mod diff;
pub(crate) mod dock;
pub(crate) mod editor;
pub(crate) mod line;
pub(crate) mod phone;
pub(crate) mod readme;
pub(crate) mod refs;
pub(crate) mod repos;
pub(crate) mod segments;
pub(crate) mod settings;
pub(crate) mod to_come;

use std::collections::BTreeMap;

use view::nobody::Nobody;
use view::prelude::*;
use view::{Div, FontWeight, Paged, Rems, Stateful, UntilRead};

use crate::editor::Editor;
use crate::select::Writer;
use crate::state::{Dock, Menu, Pending, Progress, RepoTab, Scope, is_narrow};
use crate::words;
use crate::{Forge, Stage};
use components::{Count, badge, button, copied, heading, id, quiet, writers_refused};
use forge_contract::Reply;
use to_come::Reading;
use view::design::{Ladder, placeholder};

const DOCK_W: Pixels = px(300.);
pub(crate) const PAGE_X: Rems = design::space::BLOCK;
pub(crate) const TAB_BAR_H: Pixels = px(38.);
const PAGE_LEAST_H: Pixels = px(420.);

pub(crate) fn render(
    forge: &Forge,
    ladder: &Ladder,
    cx: &mut Context<Forge>,
) -> impl IntoElement + use<> {
    let theme = *cx.global::<Theme>();
    let root = div()
        .id(id("forge"))
        .role(Role::Group)
        .aria_label(say!(forge));
    let root = forge
        .turned
        .ends_at_an_act(root, |forge| &mut forge.turned, cx)
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .child(columns(forge, cx, &theme, ladder))
        .children(crate::policies::sheet(forge, ladder, &theme))
        .children(editor::commit_sheet(forge, cx, ladder, &theme))
        .child(forge.told(cx));
    let (label, floating) = match forge.dropdown() {
        None => match editor::choices(forge, cx, &theme) {
            Some(choices) => (say!(definitions), Some(choices)),
            None => ("", None),
        },
        Some(open) => {
            let (label, listed) = match open.menu {
                Menu::Ref | Menu::Source | Menu::Target => (say!(pick_ref), say!(refs)),
                Menu::Head => (say!(pick_default_head), say!(default_head)),
            };
            let menu = components::menu(open, listed, forge, cx, &theme, ladder);
            (label, Some(menu))
        }
    };
    let mut root = modal_overlay(id("forge-menu-overlay"), label, root, floating);
    if let Some(menu) = forge.menu() {
        root = root.on_dismiss(
            cx.listener(move |forge, _: &(), window, cx| forge.close_dropdown(menu, window, cx)),
        );
    } else if forge
        .editor()
        .is_some_and(|editor| editor.choices.is_some())
    {
        root = root.on_dismiss(cx.listener(|forge, _: &(), _, cx| {
            forge.in_editor(cx, Editor::close_choices);
        }));
    }
    root
}

fn columns(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = div()
        .id(id("forge-columns"))
        .flex()
        .size_full()
        .min_h(px(0.));
    let which = match forge.nav().repo {
        Some(_) => say!(a_repository),
        None => say!(every_repository),
    };
    cx.until_read(room, which, forge.is_page_read(), move |forge, _, cx| {
        let columns = div().flex().size_full().min_h(px(0.));
        let shows_rail = !is_narrow(cx) || forge.layout.tree_open;
        let page = page(forge, cx, &theme, &ladder);
        if !shows_rail || forge.nav().repo.is_none() {
            return columns.child(page);
        }
        columns
            .child(repos::rail(forge, cx, &theme, &ladder))
            .child(design::divider(
                id("forge-rail-resize"),
                say!(resize_repository_list),
                |forge: &Forge, _| forge.layout.tree_held(),
                &theme,
                cx,
                |forge: &mut Forge, width| forge.layout.tree = width,
            ))
            .child(page)
    })
}

fn page(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = beside(div().id(id("forge-shown")));
    let (which, is_read) = (forge.page_that_stands(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        let shows_dock = !is_narrow(cx) || forge.layout.dock_open;
        let dock = forge.nav().dock.filter(|_| shows_dock);
        let dock = dock.filter(|_| forge.nav().change.is_none());
        beside(div())
            .child(main(forge, cx, &theme, &ladder))
            .children(dock.map(|dock| panel(forge, dock, cx, &theme, &ladder)))
    })
}

/// A room that fills the row it stands in, whose own parts stand side by side.
pub(crate) fn beside<E: Styled>(room: E) -> E {
    room.flex_1().min_w(px(0.)).min_h(px(0.)).flex()
}

/// A room that fills the column it stands in, whose own parts stand under each other.
pub(crate) fn under<E: Styled>(room: E) -> E {
    room.flex_1().min_h(px(0.)).flex().flex_col()
}

fn main(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let is_short = cx.measure(|size| size.height < PAGE_LEAST_H);
    let mut column = div()
        .id(id("forge-main"))
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .min_h(px(0.))
        .when(is_short, |column| {
            column
                .role(Role::Group)
                .aria_label(say!(page))
                .overflow_y_scroll()
        });
    if is_narrow(cx) && forge.nav().repo.is_some() {
        column = column.child(narrow_bar(forge, cx, theme, ladder));
    }
    column = match session_unread(forge, theme) {
        Some(unread) => column.child(unread),
        None => {
            let nobody = forge.nobody();
            column.children(nobody.and_then(|nobody| reads_only(&nobody, cx, theme, ladder)))
        }
    };
    let line = div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(design::text::SECONDARY);
    column = column.children(notice(forge, line, cx, theme, ladder));
    let nav = forge.nav();
    let (is_open, change) = (nav.repo.is_some(), nav.change);
    let body: AnyElement = match (code::absent(forge, cx, theme, ladder), change) {
        (Some(absent), _) => absent,
        (None, _) if !is_open => repos::overview(forge, cx, theme, ladder),
        (None, Some(_)) => change::render(forge, cx, theme, ladder),
        (None, None) => repo(forge, cx, theme, ladder),
    };
    let page = match is_short {
        true => div()
            .id(id("forge-page"))
            .flex_none()
            .h(PAGE_LEAST_H)
            .flex()
            .flex_col()
            .child(body)
            .into_any_element(),
        false => body,
    };
    column.child(page).into_any_element()
}

pub(crate) fn notice(
    forge: &Forge,
    line: Div,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let id = "forge-notice";
    let line = line.bg(theme.danger_soft).text_color(theme.danger);
    if forge.notice.is_empty() {
        let lost = Some(forge.on_page.lost_link.clone()).filter(|lost| !lost.is_empty())?;
        let dismiss = cx.listener(|forge, _: &ClickEvent, _, cx| forge.dismiss_lost_link(cx));
        return Some(design::stays_line(id, lost, line, ladder, theme, dismiss));
    }
    let said = forge.notice.clone();
    let dismiss = cx.listener(|forge, _: &(), _, cx| forge.dismiss_notice(cx));
    let words = said.clone();
    Some(design::goes_line(
        id, words, said, line, ladder, theme, dismiss,
    ))
}

pub(crate) fn session_unread(forge: &Forge, theme: &Theme) -> Option<Stateful<Div>> {
    let why = forge.session_unread.as_deref()?;
    let said = words::unreadable_session(why);
    Some(design::standing_line("forge-session-unread", theme).child(said))
}

fn reads_only(
    nobody: &Nobody,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let said = match nobody {
        Nobody::ReadsOnly => return None,
        Nobody::NoAccount => say!(to_create_repositories_push_open).to_owned(),
        Nobody::Locked | Nobody::KeyFailed(_) => nobody.before(say!(write_in_repositories)),
    };
    nobody.line("forge-nobody", said, ladder, theme, cx)
}

fn repo(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let name = forge.repo_name();
    let is_tight = is_narrow(cx);
    let mut tabs = div()
        .id(id("forge-tabs"))
        .map(|bar| match is_tight {
            true => bar.min_h(TAB_BAR_H).flex_none().flex_wrap(),
            false => bar.h(TAB_BAR_H),
        })
        .flex()
        .items_center()
        .gap(design::space::XL)
        .px(PAGE_X)
        .border_b_1()
        .border_color(theme.border)
        .child(ref_picker(forge, cx, theme));
    let active = forge.on_page.tab_cursor.unwrap_or(forge.nav().tab);
    let at = |tab| {
        RepoTab::ALL
            .iter()
            .position(|it| *it == tab)
            .unwrap_or_default()
    };
    let list = design::composite(
        id("forge-tab-list"),
        Role::TabList,
        say!(repository_heading),
    )
    .orientation(design::Orientation::Horizontal)
    .wrap()
    .active(at(active), RepoTab::ALL.len())
    .on_move(cx.processor(|forge, index: usize, _, cx| {
        forge.on_page.tab_cursor = Some(RepoTab::ALL[index]);
        cx.notify();
    }))
    .on_press(cx.listener(|forge, press: &design::Press, _, cx| {
        forge.open_tab(RepoTab::ALL[press.index], cx)
    }));
    let items = list.items();
    let mut list = list
        .build()
        .map(|list| match is_tight {
            true => list.h(TAB_BAR_H).flex_none(),
            false => list.h_full(),
        })
        .flex()
        .items_center()
        .gap(design::space::XL);
    for (index, tab) in RepoTab::ALL.into_iter().enumerate() {
        let count = (tab == RepoTab::Changes).then(|| Count::from(forge.open_changes()));
        list = list.child(items.placed(
            index,
            components::tab(
                id(format!("forge-tab-{}", tab.slug())),
                tab.label(),
                count,
                forge.nav().tab == tab,
                active == tab,
                theme,
                ladder,
                items.click(index),
            ),
            Role::Tab,
        ));
    }
    let about = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.toggle_dock(Dock::About, cx);
        if forge.nav().dock.is_some() {
            window.focus(id("forge-dock-close"));
        }
    });
    tabs = tabs.child(list).child(div().flex_1()).child(
        button(id("forge-dock-about"), say!(about), ladder, theme, about)
            .selected(forge.nav().dock == Some(Dock::About))
            .kind(design::Kind::Quiet),
    );
    under(div().id(id("forge-repo")))
        .child(title(forge, &name, cx, theme, ladder))
        .child(tabs)
        .child(tab(forge, cx, theme, ladder))
        .into_any_element()
}

fn tab(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let look = (*theme, *ladder);
    let room = under(div().id(id("forge-tab-shown")));
    let (which, is_read) = (forge.tab_that_stands(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        let (theme, ladder) = &look;
        under(div()).child(match forge.nav().tab {
            RepoTab::Readme => readme::render(forge, cx, theme, ladder),
            RepoTab::Code => code::render(forge, cx, theme, ladder),
            RepoTab::Commits => commits::render(forge, cx, theme, ladder),
            RepoTab::Changes => changes::render(forge, cx, theme, ladder),
            RepoTab::Refs => refs::render(forge, cx, theme, ladder),
            RepoTab::Settings => settings::render(forge, cx, theme, ladder),
        })
    })
}

const FACTS_TO_COME: Rems = design::rem(256.);

fn title(
    forge: &Forge,
    name: &str,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let url = forge.repo_link(name);
    let address = design::value_to_copy("forge-repo-copy", say!(address), url, ladder, theme);
    let mut title = div()
        .id(id("forge-repo-header"))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .px(PAGE_X)
        .pt(design::space::BLOCK)
        .pb(design::space::XS)
        .child(heading(id("forge-repo-name"), name.to_owned(), 1, theme).min_w_0());
    if forge.archived() {
        title = title.child(badge(
            id("forge-repo-archived"),
            say!(archived),
            ladder,
            theme.warning,
            theme.warning_soft,
        ));
    }
    if matches!(forge.stage(&forge.repo_query()), Stage::Loading) {
        let to_come = placeholder::line(ladder.secondary, FACTS_TO_COME, theme.surface_raised);
        let to_come = div().w(FACTS_TO_COME).child(to_come);
        title = title.child(placeholder::region(
            id("forge-repo-owner-loading"),
            words::READING_REPOSITORY.said,
            to_come,
        ));
    }
    if let Some((info, _)) = forge.repo() {
        let owner = forge.principal_name(&info.repo.owner);
        title = title.child(
            div()
                .id(id("forge-repo-owner"))
                .flex()
                .items_center()
                .gap(design::space::XS)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(say!(
                    owner_owner_refs_active,
                    owner,
                    refs_count = info.repo.refs_count
                ))
                .child(active_link(
                    forge,
                    id("forge-repo-activity"),
                    info.repo.last_activity,
                    theme,
                    ladder,
                )),
        );
    }
    title
        .child(div().flex_1())
        .child(
            div()
                .min_w(px(0.))
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(copied(address.mono(), forge, cx)),
        )
        .into_any_element()
}

pub(crate) fn active_link(
    forge: &Forge,
    id: impl Into<ElementId>,
    height: u64,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let label = forge.moments.day(height);
    design::link(
        id,
        label.clone(),
        view::explorer::block(height),
        ladder,
        theme,
    )
    .aria_label(say!(open_label_in_explorer, label))
}

fn ref_picker(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme) -> AnyElement {
    let head = forge.head_name();
    let label = match forge.is_unborn() {
        true => say!(no_refs_in_text).to_owned(),
        false => components::ref_label(&head),
    };
    let picks = (Menu::Ref, say!(branch_or_tag));
    components::dropdown(picks, label, forge, cx, theme)
}

fn narrow_bar(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let tree = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.layout.tree_open = !forge.layout.tree_open;
        cx.notify();
    });
    let details = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.layout.dock_open = !forge.layout.dock_open;
        cx.notify();
    });
    div()
        .id(id("forge-narrow-bar"))
        .flex()
        .gap(design::space::XXS)
        .px(design::space::SM)
        .py(design::space::XXS)
        .border_b_1()
        .border_color(theme.border)
        .child(
            button(
                id("forge-toggle-rail"),
                say!(repositories),
                ladder,
                theme,
                tree,
            )
            .kind(design::Kind::Outline)
            .selected(forge.layout.tree_open),
        )
        .when(forge.nav().change.is_some(), |bar| {
            bar.child(
                button(
                    id("forge-toggle-dock"),
                    say!(details),
                    ladder,
                    theme,
                    details,
                )
                .kind(design::Kind::Outline)
                .selected(forge.layout.dock_open),
            )
        })
        .into_any_element()
}

fn panel(
    forge: &Forge,
    dock: Dock,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let close = cx.listener(move |forge, _: &ClickEvent, window, cx| {
        forge.toggle_dock(dock, cx);
        window.focus(id("forge-dock-about"));
    });
    let body: AnyElement = match dock {
        Dock::About => about(forge, cx, ladder, theme),
    };
    div()
        .id(id("forge-dock"))
        .w(DOCK_W)
        .flex()
        .flex_col()
        .min_h(px(0.))
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(
            div()
                .id(id("forge-dock-header"))
                .flex()
                .items_center()
                .gap(design::space::SM)
                .px(design::space::MD)
                .py(design::space::SM)
                .child(heading(id("forge-dock-title"), dock.label(), 2, theme))
                .child(div().flex_1())
                .child(button(
                    id("forge-dock-close"),
                    say!(close),
                    ladder,
                    theme,
                    close,
                )),
        )
        .child(
            div()
                .id(id("forge-dock-body"))
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(design::space::MD)
                .pb(design::space::MD)
                .child(body),
        )
        .into_any_element()
}

fn about(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let (query, reading) = (forge.repo_query(), words::READING_REPOSITORY);
    if let Err(state) = staged(forge, &query, "forge-about", reading, cx, theme, ladder) {
        return state;
    }
    let Some((info, bounds)) = forge.repo() else {
        return div().into_any_element();
    };
    let mut column = div()
        .id(id("forge-about"))
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(fact(
            say!(default_head),
            components::ref_label(&info.repo.settings.head),
            theme,
        ))
        .child(fact(say!(hash), words::hash_kind(info.repo.hash), theme))
        .child(fact(
            say!(owner),
            forge.principal_name(&info.repo.owner),
            theme,
        ))
        .child(fact(
            say!(largest_file_shown),
            words::bytes(bounds.blob_bytes),
            theme,
        ))
        .child(heading(id("forge-about-access"), say!(access), 3, theme));
    let writers = match forge.writers_stage() {
        Stage::Ready(list) => Writer::rows(list),
        Stage::Loading => {
            let reading =
                words::READING_WRITERS.drawn(id("forge-about-writers-loading"), ladder, theme);
            return column.child(reading).into_any_element();
        }
        Stage::Failed(refusal) => {
            let look = (ladder, theme);
            let refused = writers_refused("forge-about-writers", refusal, cx, look);
            return column.child(refused).into_any_element();
        }
    };
    if writers.is_empty() {
        column = column.child(quiet(say!(only_owner_writes_here), theme));
    }
    for writer in &writers {
        column = column.child(quiet(forge.writer_name(writer), theme));
    }
    column.into_any_element()
}

pub(crate) fn fact(label: &str, value: impl Into<String>, theme: &Theme) -> AnyElement {
    design::fact(label.to_owned(), value.into(), &design::POINTER, theme).into_any_element()
}

pub(crate) fn pending(
    forge: &Forge,
    scope: &Scope,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let lines = pending_lines(forge, scope, cx, theme, ladder);
    pending_over(forge, scope, lines, theme)
}

pub(crate) fn pending_over(
    forge: &Forge,
    scope: &Scope,
    lines: impl IntoElement,
    theme: &Theme,
) -> Option<Div> {
    let over = id(format!("forge-pending-{scope}-over"));
    let ops = forge.pending_in(scope);
    let is_ended = |op: &&Pending| op.progress != Progress::Submitting;
    match (ops.is_empty(), ops.iter().any(is_ended)) {
        (true, _) => None,
        (false, true) => Some(design::stays_over_content(over, lines, theme)),
        (false, false) => Some(design::passes_over_content(over, lines, theme)),
    }
}

pub(crate) fn pending_lines(
    forge: &Forge,
    scope: &Scope,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let mut column = div()
        .id(id(format!("forge-pending-{scope}")))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(design::space::BLOCK)
        .py(design::space::XXS);
    for op in forge.pending_in(scope) {
        let at = op.id;
        let line = div()
            .id(id(format!("forge-pending-{at}")))
            .flex()
            .items_center()
            .gap(design::space::SM)
            .p(design::space::XXS)
            .bg(theme.surface_raised)
            .text_type(design::text::SECONDARY)
            .child(op.label.clone());
        let (status, tone) = match &op.progress {
            Progress::Submitting => {
                let sign = design::spinner("waiting", say!(submitting), theme);
                column = column.child(line.child(sign));
                continue;
            }
            Progress::Refused(why) => (why.clone(), theme.danger),
            Progress::Unanswered => (say!(not_answered_yet_check_whether).to_owned(), theme.muted),
        };
        let is_refused = matches!(op.progress, Progress::Refused(_));
        let dismiss = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.dismiss(at, cx));
        let key = id(format!("forge-pending-{at}-dismiss"));
        let dismiss = design::button(key, say!(dismiss), ladder, theme, dismiss)
            .named(words::dismiss(&op.label))
            .small();
        let shown = design::quiet(status.clone(), theme).min_w_0();
        let shown = shown.text_color(tone);
        let line = match is_refused {
            true => {
                let goes = cx.listener(move |forge, _: &(), _, cx| forge.dismiss(at, cx));
                let shown = design::goes_once_read(status, shown, goes);
                line.bg(theme.danger_soft).child(shown)
            }
            false => line.child(shown),
        };
        column = column.child(line.child(dismiss));
    }
    column
}

pub(crate) fn staged<'a>(
    forge: &'a Forge,
    query: &forge_contract::Query,
    element_id: &str,
    loading: Reading,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Result<&'a Reply, AnyElement> {
    match forge.stage(query) {
        Stage::Ready(reply) => Ok(reply),
        Stage::Loading => Err(reading(element_id, loading, theme, ladder)),
        Stage::Failed(refusal) => Err(refused(query, element_id, refusal, cx, theme, ladder)),
    }
}

pub(crate) fn landed<'a, T>(
    forge: &'a Forge,
    lists: fn(&Forge) -> &BTreeMap<forge_contract::Query, Paged<T, Forge>>,
    query: &forge_contract::Query,
    (element_id, loading): (&str, Reading),
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Result<&'a Paged<T, Forge>, AnyElement> {
    let list = lists(forge).get(query).filter(|list| !list.is_loading());
    let Some(list) = list else {
        return Err(reading(element_id, loading, theme, ladder));
    };
    match list.failed() {
        Some(refusal) => Err(refused(query, element_id, refusal, cx, theme, ladder)),
        None => Ok(list),
    }
}

pub(crate) fn reading(
    element_id: &str,
    reads: Reading,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = id(format!("{element_id}-loading"));
    reads.drawn(key, ladder, theme).into_any_element()
}

pub(crate) fn refused(
    query: &forge_contract::Query,
    element_id: &str,
    refusal: &view::host::Error,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let query = query.clone();
    let retry = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.retry(query.clone(), cx));
    view::design::refused(element_id, design::sentence(refusal), ladder, theme, retry)
        .m(design::space::SM)
        .into_any_element()
}

pub(crate) fn scroller(name: &str) -> Stateful<Div> {
    div()
        .id(id(name.to_owned()))
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .p(design::space::SM)
}

pub(crate) fn bold(text: impl Into<String>) -> AnyElement {
    div()
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
        .into_any_element()
}

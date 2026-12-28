//! A repository (Expo `app/(tabs)/forge/[repo]/index.tsx`, board 61): its
//! name over its owner, refs and activity, Copy and About in the title
//! row, the ref button beside the address, the six desktop tabs in one
//! sideways strip, then the open tab's body ([`super::tabs`]); and the
//! About sheet (`repo.tsx` `AboutSheet`).
//!
//! Reads `Query::Repo`, `Query::Refs` and the open changes' count; writes
//! the clipboard (Copy) and the browsed ref (through the ref sheet).
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts;
use super::tabs;
use crate::id;
use crate::select::Writer;
use crate::state::{Menu, RepoTab, Sheet};
use crate::ui::components::{Count, writers_refused};
use crate::words::{self, ref_label};
use crate::{Forge, Stage};

pub(super) fn render(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let name = forge.repo_name();
    let mut page = design::page("forge-page-repo", name.clone(), nav, ladder, theme)
        .trailing(copy_button(forge, &name, cx, ladder, theme))
        .trailing(about_button(cx, ladder, theme));
    if let Some((info, _)) = forge.repo() {
        page = page.caption(words::repo_facts(
            &forge.principal_name(&info.repo.owner),
            info.repo.refs_count,
            info.repo.last_activity,
        ));
    }
    let archived = forge.archived().then(|| archived_row(ladder, theme));
    let mut under: Vec<AnyElement> = archived
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect();
    under.extend(parts::notices(forge, cx, ladder, theme));
    under.push(ref_row(forge, &name, cx, ladder, theme).into_any_element());
    under.push(strip(forge, cx, ladder, theme).into_any_element());
    under.push(tabs::shown(forge, cx, ladder, theme).into_any_element());
    page.children(parts::under_the_title(
        ("forge-repo-whole", "The repository"),
        under,
        ladder,
    ))
    .into_any_element()
}

fn archived_row(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id("forge-repo-archived-row"))
        .flex()
        .flex_none()
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .child(parts::badge(
            id("forge-repo-archived"),
            words::ARCHIVED,
            parts::Tint::Warn,
            ladder,
            theme,
        ))
}

fn copy_button(
    forge: &Forge,
    name: &str,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let url = forge.repo_link(name);
    parts::copy_button(
        "forge-repo-copy",
        ["copy", "Copy the address", "Address copied"],
        Some(url),
        forge,
        cx,
        (ladder, theme),
    )
}

fn about_button(cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> impl IntoElement {
    let about = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_sheet(Sheet::About, cx));
    design::icon_button(
        id("forge-dock-about"),
        design::icon("info", ladder.icon),
        "About",
        ladder,
        theme,
        about,
    )
}

fn ref_row(
    forge: &Forge,
    name: &str,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let label = match forge.is_unborn() {
        true => words::NO_REFS_YET.to_owned(),
        false => ref_label(&forge.head_name()),
    };
    let open = cx.listener(|forge, event: &ClickEvent, window, cx| {
        forge.open_dropdown(Menu::Ref, event, window, cx)
    });
    let address = design::beside(parts::caption(forge.repo_link(name), ladder, theme))
        .font_family(design::fonts::FAMILY_MONO)
        .when(!ladder.narrow, Styled::text_ellipsis_middle);
    design::wraps(div().flex().gap(design::space::LG), ladder)
        .id(id("forge-repo-picker-row"))
        .flex_none()
        .items_center()
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .pb(design::space::XS)
        .child(
            parts::small_button(
                id(Menu::Ref.key()),
                label,
                "git-branch",
                ladder,
                theme,
                open,
            )
            .picks(words::BRANCH_OR_TAG),
        )
        .child(address)
}

fn strip(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let tabs = RepoTab::ALL;
    let active = forge.on_page.tab_cursor.unwrap_or(forge.nav().tab);
    let at = |tab: RepoTab| tabs.iter().position(|it| *it == tab).unwrap_or(0);
    let bar = design::composite(id("forge-tab-list"), Role::TabList, "Repository")
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at(active), tabs.len())
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.tab_cursor = tabs.get(index).copied();
            cx.notify();
        }))
        .on_press(cx.listener(move |forge, press: &design::Press, _, cx| {
            if let Some(tab) = tabs.get(press.index) {
                forge.open_tab(*tab, cx);
            }
        }));
    let items = bar.items();
    let mut bar = design::strip(bar.build(), ladder, theme);
    for (index, tab) in tabs.into_iter().enumerate() {
        let count = (tab == RepoTab::Changes).then(|| Count::from(forge.open_changes()));
        bar = bar.child(items.placed(
            index,
            parts::strip_tab(
                id(format!("forge-tab-{}", tab.slug())),
                tab.label(),
                count,
                forge.nav().tab == tab,
                ladder,
                theme,
                items.click(index),
            ),
            Role::Tab,
        ));
    }
    bar
}

pub(super) fn about_sheet(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let close = cx.listener(|forge, _: &(), _, cx| forge.close_sheet(cx));
    let body = div()
        .id(id("forge-about-sheet-body"))
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(design::space::BLOCK)
        .child(design::sheet_title(
            id("forge-about-head"),
            "About",
            ladder,
            theme,
        ))
        .child(about(forge, cx, ladder, theme));
    design::sheet(id("forge-about-sheet"), "About", ladder, theme)
        .on_dismiss(close)
        .child(body)
        .into_any_element()
}

fn about(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let (query, reading) = (forge.repo_query(), words::READING_REPOSITORY);
    let look = (ladder, theme);
    if let Err(state) = parts::stage(forge, &query, "forge-about", reading, cx, look) {
        return state;
    }
    let Some((info, bounds)) = forge.repo() else {
        return div().into_any_element();
    };
    let hash = words::hash_kind(info.repo.hash);
    let fact = |label: &str, value: Div| parts::key_value(label, value, ladder, theme);
    let access = |said: String| fact("Access", div().child(said)).into_any_element();
    let access = match forge.writers_stage() {
        Stage::Loading => {
            let reads = words::READING_WRITERS.said;
            let reads = design::reading("forge-about-writers-loading", reads, theme);
            fact("Access", div().child(reads)).into_any_element()
        }
        Stage::Failed(refusal) => {
            writers_refused("forge-about-writers", refusal, cx, look).into_any_element()
        }
        Stage::Ready(list) => {
            let names = Writer::rows(list).into_iter();
            let names: Vec<String> = names.map(|writer| forge.writer_name(&writer)).collect();
            access(match names.is_empty() {
                true => words::ONLY_THE_OWNER.to_owned(),
                false => names.join(", "),
            })
        }
    };
    div()
        .id(id("forge-about"))
        .flex()
        .flex_col()
        .child(fact(
            words::DEFAULT_HEAD,
            parts::data(ref_label(&info.repo.settings.head)),
        ))
        .child(fact("Hash", parts::data(hash)))
        .child(fact(
            "Owner",
            div().child(forge.principal_name(&info.repo.owner)),
        ))
        .child(fact(
            words::PAGE_SIZE,
            parts::data(bounds.page_size.to_string()),
        ))
        .child(fact(
            words::INLINE_BLOB_BOUND,
            parts::data(words::bytes(bounds.blob_bytes)),
        ))
        .child(access)
        .into_any_element()
}

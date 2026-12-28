//! Forge's root (Expo `app/(tabs)/forge/index.tsx`, board 60): "Forge"
//! over the network and the reader, New repository in the title row, the
//! filter, the changes that need my judgment across every repository,
//! then every repository; and the New repository sheet.
//!
//! Reads `Query::RepoCards`, `Query::ReviewRequests` (for me) and the filter box;
//! writes a new repository (`create_repo`).
use view::design::{Kind, Ladder, Nav, TextType};
use view::prelude::*;
use view::wire;
use view::{Div, Stateful};

use super::parts::{self, Row};
use crate::id;
use crate::state::{Filter, NewRepo, Scope};
use crate::sync::repos_query;
use crate::words;
use crate::{Forge, Stage};
use forge_contract::{ChangeSummary, Reply, RepoCard};

pub(super) fn render(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let new = cx.listener(|forge, _: &ClickEvent, window, cx| forge.start_repo(window, cx));
    let page =
        design::page("forge-page-repos", say!(forge), nav, ladder, theme).caption(place(forge));
    let page = match forge.only_reads() {
        true => page,
        false => page.trailing(design::icon_button(
            id("forge-new-repo"),
            design::icon("plus", ladder.icon),
            say!(new_repository),
            ladder,
            theme,
            new,
        )),
    };
    let (page, room) = page.shrinks(id("forge-repos-scroll"));
    let body = div()
        .id(id("forge-repos-scroll"))
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(room)
        .child(filter(forge, ladder, theme))
        .children(judgment(forge, cx, ladder, theme))
        .children(repositories(forge, cx, ladder, theme));
    page.children(parts::notices(forge, cx, ladder, theme))
        .children(parts::pending(forge, &Scope::Repos, cx, ladder, theme))
        .child(body)
        .into_any_element()
}

fn place(forge: &Forge) -> String {
    let chain = forge.session.chain_id.as_str();
    let network = chain.split_once('#').map_or(chain, |(label, _)| label);
    let me = forge.me_principal().map(|me| forge.principal_name(&me));
    [Some(network.to_owned()), me]
        .into_iter()
        .flatten()
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn filter(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Div {
    let input = Input::new(
        id("forge-repos-search"),
        &forge.search,
        say!(filter_by_name),
    )
    .virtual_keyboard(VirtualKeyboard::Search)
    .placeholder(say!(filter_by_name));
    div()
        .px(design::space::BLOCK)
        .pb(design::space::SM)
        .child(design::field(input, ladder, theme).lead("search"))
}

fn judgment(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(query) = forge.judgment_query() else {
        return Vec::new();
    };
    if matches!(forge.stage(&query), Stage::Loading) {
        return Vec::new();
    }
    let page = match parts::stage(
        forge,
        &query,
        "forge-judgment",
        words::READING_CHANGES,
        cx,
        (ladder, theme),
    ) {
        Ok(Reply::ReviewRequests { page, .. }) => page,
        Ok(_) => return Vec::new(),
        Err(refused) => return vec![refused],
    };
    let asked = (&page.items[..], page.next.is_some());
    if asked.0.is_empty() {
        return Vec::new();
    }
    let head = design::section_head(
        id("forge-judgment-head"),
        Filter::Judgment.label(),
        ladder,
        theme,
    )
    .child(asked.0.len().to_string());
    vec![
        head.into_any_element(),
        judgment_list(asked, forge, cx, ladder, theme).into_any_element(),
    ]
}

fn judgment_list(
    (items, goes_on): (&[ChangeSummary], bool),
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let routes: Vec<String> = items
        .iter()
        .map(|item| format!("{}/{}", item.repo, item.n))
        .collect();
    let rows = items
        .iter()
        .map(|item| parts::change_row(item, true, parts::Listed::Root, forge, ladder, theme))
        .collect();
    parts::rows_list(
        ("forge-judgment-list", Filter::Judgment.label()),
        (rows, goes_on),
        move |forge, index, _, cx| forge.open_route(&routes[index], cx),
        forge,
        cx,
        (ladder, theme),
    )
}

fn repositories(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let cards = match parts::landed(
        forge,
        |forge| &forge.cards,
        &repos_query(),
        ("forge-repos-list", words::READING_REPOSITORIES),
        cx,
        (ladder, theme),
    ) {
        Ok(cards) => cards,
        Err(state) => return vec![section(String::new(), ladder, theme), state],
    };
    let needle = forge.search.text().trim().to_lowercase();
    let shown = cards.rows().iter();
    let shown: Vec<&RepoCard> = shown
        .filter(|card| card.name.to_lowercase().contains(&needle))
        .collect();
    let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.read_more(&repos_query(), cx));
    let named = ("forge-repos-more", say!(repositories_in_text));
    let more = design::show_more(cards.further(), named, ladder, theme, press);
    let more = more.map(IntoElement::into_any_element);
    let count = match (shown.len(), cards.goes_on()) {
        (0, _) => String::new(),
        (count, true) => format!("{count}+"),
        (count, false) => count.to_string(),
    };
    let head = section(count, ladder, theme);
    let none_yet = shown.is_empty() && cards.goes_on();
    if none_yet {
        return std::iter::once(head).chain(more).collect();
    }
    let body = match (shown.is_empty(), cards.rows().is_empty()) {
        (true, true) => design::empty_state(
            id("forge-repos-empty"),
            "hammer",
            say!(no_repositories_yet),
            words::no_repositories(forge.only_reads()),
            ladder,
            theme,
        )
        .into_any_element(),
        (true, false) => design::empty_state(
            id("forge-repos-empty"),
            "search",
            say!(nothing_matches),
            say!(no_repository_here_has_this),
            ladder,
            theme,
        )
        .into_any_element(),
        (false, _) => {
            repo_list((&shown, cards.goes_on()), forge, cx, ladder, theme).into_any_element()
        }
    };
    [head, body].into_iter().chain(more).collect()
}

fn section(count: String, ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::section_head(id("forge-repos-head"), say!(repositories), ladder, theme)
        .children((!count.is_empty()).then_some(count))
        .into_any_element()
}

fn repo_list(
    (shown, goes_on): (&[&RepoCard], bool),
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let names: Vec<String> = shown.iter().map(|info| info.name.clone()).collect();
    let rows = shown
        .iter()
        .map(|info| repo_row(info, forge, ladder, theme))
        .collect();
    parts::rows_list(
        ("forge-repos-list", say!(repositories)),
        (rows, goes_on),
        move |forge, index, _, cx| forge.open_repo(names[index].clone(), cx),
        forge,
        cx,
        (ladder, theme),
    )
}

fn repo_row(card: &RepoCard, forge: &Forge, ladder: &Ladder, theme: &Theme) -> Row {
    let owner = forge.principal_name(&card.repo.owner);
    let facts = words::card_facts(
        &words::ref_label(&card.repo.settings.head),
        card.branches,
        card.open_changes,
        &owner,
    );
    let about = match &card.head {
        Some(head) => head.about.clone().unwrap_or_else(|| head.summary.clone()),
        None => say!(no_commits_yet).to_owned(),
    };
    let checks = card
        .head
        .as_ref()
        .and_then(|head| words::checks(head.checks))
        .map(|(word, tone)| {
            let key = id(format!("forge-repo-{}-checks", card.name));
            design::status(key, word, tone, theme).text_type(ladder.caption)
        });
    Row::titled(id(format!("forge-repo-{}", card.name)), card.name.clone())
        .lead(parts::lead_icon("folder", ladder, theme))
        .caption(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.))
                .child(parts::caption(about, ladder, theme))
                .child(
                    design::wraps(div().flex().gap(design::space::SM), ladder)
                        .items_center()
                        .min_w(px(0.))
                        .children(checks)
                        .child(parts::caption(facts, ladder, theme).min_w(px(0.))),
                ),
        )
        .chevron()
        .tells(crate::ui::repos::repo_said(card, &owner))
}

pub(super) fn new_repository(
    form: &NewRepo,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let close = cx.listener(|forge, _: &(), _, cx| forge.cancel_repo(cx));
    let sending = forge.sending(form.sent);
    let body = div()
        .id(id("forge-new-repo-body"))
        .flex()
        .flex_col()
        .gap(design::space::BLOCK)
        .p(design::space::BLOCK)
        .child(name_field(form, sending, cx, ladder, theme))
        .child(format_choice(form, cx, ladder, theme))
        .child(new_repository_actions(sending, cx, ladder, theme))
        .children(parts::pending_lines(
            forge,
            &Scope::Repos,
            cx,
            ladder,
            theme,
        ));
    let form = div()
        .id(id("forge-new-repo-form"))
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            id("forge-new-repo-head"),
            say!(new_repository),
            ladder,
            theme,
        ))
        .child(body);
    design::sheet(
        id("forge-new-repo-sheet"),
        say!(new_repository),
        ladder,
        theme,
    )
    .on_dismiss(close)
    .child(form)
    .into_any_element()
}

fn name_field(
    form: &NewRepo,
    sending: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let typed = cx.listener(|forge, _: &wire::TextChange, _, cx| {
        if let Some(form) = forge.repo_form_mut() {
            form.is_asked = false;
        }
        cx.notify();
    });
    let create = cx.listener(|forge, _: &(), _, cx| forge.create_repo(cx));
    let input = Input::new(id("forge-new-repo-name"), &form.name, say!(name))
        .placeholder(say!(repository_name))
        .disabled(sending)
        .on_change(typed)
        .on_submit(create);
    design::field(input, ladder, theme)
        .label(say!(name))
        .caption(say!(letters_digits_dot_dash_underscore))
        .when_some(form.problem(), design::Field::problem)
}

fn format_choice(form: &NewRepo, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Div {
    let pick = cx.processor(|forge, picked: usize, _, cx| {
        if let Some(form) = forge.repo_form_mut() {
            form.sha1 = picked == 0;
        }
        cx.notify();
    });
    let formats = design::segmented(
        id("forge-new-repo-format"),
        say!(object_format),
        ladder,
        theme,
        Some(usize::from(!form.sha1)),
        [
            (id("forge-new-repo-sha1"), "SHA-1".into()),
            (id("forge-new-repo-sha256"), "SHA-256".into()),
        ],
        pick,
    );
    let line = |text: &'static str| {
        div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(text)
    };
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(line(say!(object_format)))
        .child(formats)
        .child(line(say!(pick_sha_1_to_push)))
}

fn new_repository_actions(
    sending: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| forge.cancel_repo(cx));
    let create = cx.listener(|forge, _: &ClickEvent, _, cx| forge.create_repo(cx));
    design::wraps(div().flex().gap(design::space::SM), ladder)
        .justify_end()
        .child(
            design::button(
                id("forge-new-repo-cancel"),
                say!(cancel),
                ladder,
                theme,
                cancel,
            )
            .kind(Kind::Quiet),
        )
        .child(
            design::button(
                id("forge-new-repo-create"),
                say!(create),
                ladder,
                theme,
                create,
            )
            .kind(Kind::Primary)
            .busy(sending),
        )
}

//! Expo `src/network/explorer/programs.tsx` (mobile dev 266633c): the
//! Programs page under the strip. What the programs role will change
//! (Scheduled), runs (Running) and lists (Views), and who changes each name
//! (Access); a program's sheet, and Add. Reads the programs role, the
//! accounts, the status and the reader's account and voices (`reader`);
//! writes a Cancel (`press`), which sheet is open (`sheet`) and the form a
//! sheet opens (`open_form`).
use ::programs_contract::{NOTICE, Pending};
use view::design::{mono, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::acting::{Edit, Offer, Path};
use crate::decode::minutes;
use crate::state::Sheet;
use crate::words;
use crate::{Cx, Explorer, Network, Route};

use super::Look;
use super::parts::{
    aside, caption, chevron, column, list_row, module_face, quiet, refused, scroller, section,
    title_and_caption,
};

const UNREAD_BLOCK_MS: u64 = 1000;

pub(super) fn programs(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    let network = match &*view.network {
        Loadable::Ready(network) | Loadable::Reloading(network, _) => network,
        Loadable::Failed(refusal) => return refused(&design::sentence(refusal), cx, k),
        Loadable::Idle | Loadable::Loading(_) => {
            return crate::ui::rows_to_come(
                "explorer-programs-loading",
                say!(reading_programs_role),
                &k.theme,
                &k.ladder,
            );
        }
    };
    let listed = if network.is_empty() {
        vec![quiet(
            "explorer-empty",
            say!(programs_role_of_this_network),
            k,
        )]
    } else {
        [
            scheduled(view, network, cx, k),
            running(view, network, cx, k),
            views(view, network, cx, k),
        ]
        .into_iter()
        .flatten()
        .collect()
    };
    scroller("explorer-page")
        .children(listed)
        .children(access(view, k))
        .child(div().flex_none().h(space::BLOCK))
        .into_any_element()
}

pub(super) fn add(view: &Explorer, page: design::Page, cx: Cx, k: &Look) -> design::Page {
    if !view.adds() {
        return page;
    }
    let open = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.here.sheet = Some(Sheet::Add);
        cx.notify();
    });
    page.trailing(design::icon_button(
        "explorer-add-menu",
        design::icon("plus", k.ladder.icon),
        say!(add),
        &k.ladder,
        &k.theme,
        open,
    ))
}

fn by_words(view: &Explorer, pending: &Pending) -> String {
    let by = match pending.by {
        Some(by) => say!(by_by, by = view.name_of(by)),
        None => say!(by_vote).into(),
    };
    if view.waits(pending) {
        return format!("{by} · {}", say!(due_waits_to_land));
    }
    if pending.by.is_none() {
        return by;
    }
    let tip = view.tip();
    say!(
        by_blocks_to_look,
        by,
        tip = pending.height.saturating_sub(tip)
    )
}

fn scheduled(view: &Explorer, network: &Network, cx: Cx, k: &Look) -> Vec<AnyElement> {
    let count = (!network.changes.is_empty()).then(|| aside(network.changes.len().to_string(), k));
    let head = section("explorer-scheduled-header", say!(scheduled), count, k);
    let none = network.changes.is_empty().then(|| {
        quiet(
            "explorer-no-changes",
            say!(nothing_is_scheduled_against_programs),
            k,
        )
    });
    let rows = network.changes.iter().map(|pending| {
        scheduled_row(view, network, pending, k)
            .children(cancel(view, pending, cx, k))
            .into_any_element()
    });
    std::iter::once(head.into_any_element())
        .chain(none)
        .chain(rows)
        .collect()
}

pub(super) fn scheduled_row(
    view: &Explorer,
    network: &Network,
    pending: &Pending,
    k: &Look,
) -> Stateful<Div> {
    list_row(
        SharedString::from(format!("explorer-change-{}", change_key(pending))),
        k,
    )
    .child(design::lead(
        design::icon("clock", k.ladder.icon_row).text_color(k.theme.muted),
    ))
    .child(title_and_caption(
        design::caption_lines(div(), &k.ladder).child(words::scheduled_words(pending, network)),
        caption(by_words(view, pending), k),
    ))
}

fn cancel(view: &Explorer, pending: &Pending, cx: Cx, k: &Look) -> Option<AnyElement> {
    let path = view.cancels(pending)?;
    let label = path.cancel_word();
    let cancelled = pending.clone();
    let press = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.cancel(path, &cancelled, cx)
    });
    let id = ElementId::Name(format!("explorer-cancel-{}", change_key(pending)).into());
    let change = &pending.change;
    let named = format!("{label}: {}", words::does(change));
    let verb = design::button(id, label, &k.ladder, &k.theme, press)
        .named(named)
        .kind(design::Kind::Quiet)
        .small()
        .enabled(!view.is_changing())
        .busy(view.is_cancelling(pending));
    Some(verb.into_any_element())
}

fn running(view: &Explorer, network: &Network, cx: Cx, k: &Look) -> Vec<AnyElement> {
    let head = section(
        "explorer-running-header",
        say!(running),
        Some(aside(network.programs.len().to_string(), k)),
        k,
    );
    let rows = network.programs.iter().map(|entry| {
        let code = Some(words::code_words(&entry.code));
        let caption = [code, view.changed_by(&entry.program)];
        let caption = caption
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        entry_row(network, &entry.program, caption, cx, k)
    });
    vec![
        head.into_any_element(),
        column("explorer-programs-list", rows.collect()).into_any_element(),
    ]
}

fn views(view: &Explorer, network: &Network, cx: Cx, k: &Look) -> Vec<AnyElement> {
    if network.views.is_empty() {
        return Vec::new();
    }
    let head = section(
        "explorer-views-header",
        say!(views),
        Some(aside(say!(views_count, views = network.views.len()), k)),
        k,
    );
    let rows = network.views.iter().map(|listed| {
        let code = words::code_words(&listed.view);
        let what = Some(format!("{} · {code}", say!(view_only_in_text)));
        let caption = [what, view.changed_by(&listed.name)];
        let caption = caption
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        entry_row(network, &listed.name, caption, cx, k)
    });
    vec![
        head.into_any_element(),
        column("explorer-views-list", rows.collect()).into_any_element(),
    ]
}

fn entry_row(
    network: &Network,
    name: &str,
    caption_words: String,
    cx: Cx,
    k: &Look,
) -> Stateful<Div> {
    let open = {
        let name = name.to_owned();
        cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.here.sheet = Some(Sheet::Program(name.clone()));
            cx.notify();
        })
    };
    let hook = network.is_hook(name).then(|| {
        design::badge(
            SharedString::from(format!("explorer-hook-{name}")),
            say!(hook),
            &k.ladder,
            k.theme.muted,
            k.theme.surface_raised,
        )
    });
    let says = match network.is_hook(name) {
        true => say!(hook_caption_words, caption_words),
        false => caption_words.clone(),
    };
    let says = says.replace(" · ", ", ");
    list_row(SharedString::from(format!("explorer-program-{name}")), k)
        .role(Role::Button)
        .aria_label(name.to_owned())
        .aria_description(says)
        .focusable()
        .on_click(open)
        .child(design::lead(module_face(name, k.ladder.avatar, k)))
        .child(title_and_caption(
            design::one_line(mono(name.to_owned()), &k.ladder).text_type(k.ladder.secondary),
            caption(caption_words, k),
        ))
        .children(hook.filter(|_| !k.ladder.narrow))
        .child(chevron(k))
}

fn access(view: &Explorer, k: &Look) -> Vec<AnyElement> {
    let block_time = view
        .status
        .ready()
        .map_or(UNREAD_BLOCK_MS, |status| status.block_time_ms);
    let wait = words::account_wait(Some(minutes(NOTICE, block_time)));
    let head = section(
        "explorer-access-header",
        say!(access),
        Some(aside(wait, k)),
        k,
    );
    vec![
        head.into_any_element(),
        quiet(
            "explorer-access-rule",
            say!(whoever_row_names_changes_its),
            k,
        ),
    ]
}

fn change_key(pending: &Pending) -> String {
    format!("{}-{}", pending.height, pending.change.program())
}

fn leaves_for(route: Route, cx: Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.go_in(route.clone(), window, cx)
    })
}

fn opens_form(
    edit: Edit,
    path: Path,
    cx: Cx,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.here.sheet = None;
        view.open_form(edit.clone(), path, cx)
    })
}

fn closes(cx: Cx) -> impl Fn(&(), &mut Window, &mut App) + 'static {
    cx.listener(|view: &mut Explorer, _: &(), _, cx| {
        view.here.sheet = None;
        cx.notify();
    })
}

pub(super) fn add_sheet(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    let add = view.adds().then(|| {
        let press = opens_form(Edit::Add, Path::Account, cx);
        design::sheet_row(
            Edit::Add.press_id(),
            say!(add_program),
            &k.ladder,
            &k.theme,
            press,
        )
        .hint(say!(by_your_account))
    });
    design::sheet("explorer-add-menu-sheet", say!(add), &k.ladder, &k.theme)
        .on_dismiss(closes(cx))
        .child(
            div()
                .id("explorer-add-menu-rows")
                .flex()
                .flex_col()
                .children(add),
        )
        .into_any_element()
}

pub(super) fn program_sheet(view: &Explorer, name: &str, cx: Cx, k: &Look) -> Option<AnyElement> {
    let network = view.network.ready()?;
    let listed = view.runs(name).is_none();
    let hook = network.is_hook(name);
    let about = design::sheet_row(
        "explorer-program-about",
        say!(about),
        &k.ladder,
        &k.theme,
        leaves_for(Route::Program(name.to_owned()), cx),
    )
    .hint(say!(capabilities_code_scheduled));
    let transactions = (!listed).then(|| {
        let press = leaves_for(Route::Transactions(Some(name.to_owned())), cx);
        design::sheet_row(
            "explorer-program-txs",
            say!(transactions),
            &k.ladder,
            &k.theme,
            press,
        )
        .hint(say!(to_name, name))
    });
    let edits: Vec<AnyElement> = view
        .edits(network, name, listed)
        .into_iter()
        .map(|offer| edit_row(offer, cx, k))
        .collect();
    Some(
        design::changing_sheet(
            "explorer-program-sheet",
            name.to_owned(),
            &k.ladder,
            &k.theme,
        )
        .on_dismiss(closes(cx))
        .child(
            div()
                .id("explorer-program-rows")
                .flex()
                .flex_col()
                .child(sheet_head(name, listed, hook, k))
                .child(about)
                .children(transactions)
                .children(edits),
        )
        .into_any_element(),
    )
}

fn sheet_head(name: &str, listed: bool, hook: bool, k: &Look) -> Stateful<Div> {
    let kind = words::entry_kind(listed);
    let kind = if hook {
        say!(kind_hook, kind)
    } else {
        kind.to_owned()
    };
    design::sheet_head("explorer-program-head", &k.theme).child(
        div()
            .flex()
            .items_center()
            .gap(space::LG)
            .child(module_face(name, k.ladder.avatar_sheet, k))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        mono(name.to_owned())
                            .text_type(k.ladder.body)
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(caption(kind, k)),
            ),
    )
}

fn edit_row(offer: Offer, cx: Cx, k: &Look) -> AnyElement {
    let id = SharedString::from(offer.edit.press_id());
    let danger = matches!(offer.edit, Edit::Remove { .. });
    let press = opens_form(offer.edit, offer.path, cx);
    design::sheet_row(id, offer.word, &k.ladder, &k.theme, press)
        .when(danger, |row| row.danger())
        .into_any_element()
}

//! The Programs tab: what the programs role runs, lists and will change, who
//! changes each name, and the presses the reader's account or voices
//! allow (`acting.rs`). One program, or one view-only entry, opens as a page
//! ([`program`]): what the role says of it first, and what its code declares
//! last, since that is read once the page is open.
use super::*;
use crate::Network;
use crate::acting::{Edit, Path};
use crate::decode::{self, bytes_preview};
use crate::program::{Declared, OpenProgram, Unlisted};
use ::programs_contract::{NOTICE, Pending};
use view::design::Ladder;

pub(super) fn programs(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let network = match &*view.network {
        Loadable::Ready(network) | Loadable::Reloading(network, _) => network,
        Loadable::Failed(refusal) => return failed(&design::sentence(refusal), cx, theme, ladder),
        Loadable::Idle | Loadable::Loading(_) => {
            return rows_to_come(
                "explorer-programs-loading",
                say!(reading_programs_role),
                theme,
                ladder,
            );
        }
    };
    if network.is_empty() {
        return empty_state(
            "explorer-empty",
            "package",
            say!(no_programs),
            say!(programs_role_of_this_network),
            ladder,
            theme,
        )
        .into_any_element();
    }
    let add = view.adds().then(|| {
        let named = (say!(add), say!(add_program_or_view));
        press_named("explorer-add", named, cx, theme, |view, _, cx| {
            view.open_form(Edit::Add, Path::Account, cx)
        })
    });
    let count = caption(
        say!(programs_count, programs = network.programs.len()),
        theme,
    );
    let running = running(view, network, cx, theme, ladder);
    let views = listed(view, network, cx, theme, ladder);
    let scheduled: Vec<_> = network
        .changes
        .iter()
        .enumerate()
        .map(|(index, change)| scheduled(view, index, change, cx, theme, ladder))
        .collect();
    let nothing_scheduled = scheduled.is_empty().then(|| {
        quiet(
            "explorer-no-changes",
            say!(nothing_is_scheduled_against_programs),
            theme,
        )
    });
    div()
        .id("explorer-list")
        .child(heading(
            "explorer-running-header",
            say!(running),
            Some(beside([Some(count), add])),
            theme,
        ))
        .child(running)
        .when_some(views, |list, views| {
            list.child(heading(
                "explorer-views-header",
                say!(views),
                Some(caption(
                    say!(views_count, views = network.views.len()),
                    theme,
                )),
                theme,
            ))
            .child(views)
        })
        .child(heading(
            "explorer-scheduled-header",
            say!(scheduled),
            None,
            theme,
        ))
        .children(scheduled)
        .children(nothing_scheduled)
        .child(access(view, theme))
        .into_any_element()
}

fn beside(parts: impl IntoIterator<Item = Option<AnyElement>>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .children(parts.into_iter().flatten())
        .into_any_element()
}

fn running(
    view: &Explorer,
    network: &Network,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let list = rows("explorer-programs-list", say!(programs), view);
    network
        .programs
        .iter()
        .fold(list, |list, entry| {
            let route = Route::Program(entry.program.clone());
            let row = row(
                SharedString::from(format!("explorer-program-{}", entry.program)).into(),
                entry.program.clone(),
                says(network, &entry.program),
                theme,
            )
            .child(named(network, &entry.program, theme, ladder))
            .child(
                div()
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(say!(param_bytes, params = entry.params.len())),
            )
            .children(stamp(view, &entry.program, theme))
            .child(mono(short(entry.code.digest())).text_color(theme.muted))
            .children(presses(view, network, &entry.program, false, cx, theme));
            list.row(route, row)
        })
        .build(cx)
}

fn listed(
    view: &Explorer,
    network: &Network,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    if network.views.is_empty() {
        return None;
    }
    let list = rows("explorer-views-list", say!(views), view);
    let list = network.views.iter().fold(list, |list, listed| {
        let route = Route::Program(listed.name.clone());
        let row = row(
            SharedString::from(format!("explorer-view-{}", listed.name)).into(),
            listed.name.clone(),
            format!(
                "{}, {}",
                say!(view_only_in_text),
                says(network, &listed.name)
            ),
            theme,
        )
        .child(named(network, &listed.name, theme, ladder))
        .child(muted(say!(view_only_in_text), theme))
        .child(mono(short(listed.view.digest())).text_color(theme.muted))
        .children(presses(view, network, &listed.name, true, cx, theme));
        list.row(route, row)
    });
    Some(list.build(cx))
}

fn says(network: &Network, name: &str) -> String {
    let changed_by = words::changed_by(network.fills_a_role(name));
    match network.is_hook(name) {
        true => say!(hook_changed_by, changed_by),
        false => changed_by,
    }
}

fn stamp(view: &Explorer, name: &str, theme: &Theme) -> Option<AnyElement> {
    let source @ ::programs_contract::Provenance::Commit(_) = view.source_of(name)? else {
        return None;
    };
    let built = mono(words::built_from(source)).text_color(theme.muted);
    let id = SharedString::from(format!("explorer-built-{name}"));
    Some(built.id(id).into_any_element())
}

fn named(network: &Network, name: &str, theme: &Theme, ladder: &Ladder) -> Div {
    let hook = network.is_hook(name);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .overflow_hidden()
        .child(mono(name.to_owned()))
        .children(hook.then(|| chip(format!("explorer-hook-{name}"), say!(hook), theme, ladder)))
        .child(changers(network, name, theme))
}

fn changers(network: &Network, name: &str, theme: &Theme) -> AnyElement {
    match network.fills_a_role(name) {
        true => muted(say!(validators_vote), theme),
        false => muted(say!(any_account), theme),
    }
}

pub(super) fn program(
    view: &Explorer,
    name: &str,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let network = match &*view.network {
        Loadable::Ready(network) | Loadable::Reloading(network, _) => network,
        Loadable::Failed(refusal) => return failed(&design::sentence(refusal), cx, theme, ladder),
        Loadable::Idle | Loadable::Loading(_) => {
            return page_to_come(
                "explorer-program-loading",
                say!(reading_programs_role),
                theme,
                ladder,
            );
        }
    };
    let entry = view.runs(name);
    let Some(code) = view.code_of(name) else {
        return empty_state(
            "explorer-no-program",
            "search-x",
            words::nothing_called(name),
            say!(programs_role_runs_and_lists),
            ladder,
            theme,
        )
        .into_any_element();
    };
    let listed = entry.is_none();
    let hook = network.is_hook(name);
    let role = network.role_of(name);
    let page = view.program_page(name).map(Entity::get);
    let page = page.as_deref();
    let blob = page.and_then(OpenProgram::blob);
    let manifest = page.and_then(OpenProgram::manifest);
    let title = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .pr(design::space::BLOCK)
        .child(titled(
            words::entry_kind(listed),
            abi::shown_name(name).to_owned(),
            theme,
        ))
        .children(hook.then(|| chip("explorer-program-hook".into(), say!(hook), theme, ladder)))
        .children(role.map(|role| chip("explorer-program-role".into(), role, theme, ladder)))
        .child(div().flex_1())
        .children(copy_button(
            view,
            &Route::Program(name.to_owned()),
            cx,
            theme,
        ))
        .children((!listed).then(|| send::opener(cx, theme)))
        .children(presses(view, network, name, listed, cx, theme));
    let count = manifest.map(|manifest| {
        caption(
            say!(capabilities, capabilities = manifest.capabilities.len()),
            theme,
        )
    });
    let look = (&design::POINTER, theme);
    let code_field = code_id(view, &code, cx, look);
    let built = match view.source_of(name) {
        Some(source) => Some(built_from(view, source, cx, look)),
        None => view.reads_source(name).then(|| mono("\u{a0}")),
    };
    let params = entry.map(|entry| {
        if entry.params.is_empty() {
            muted(say!(none_in_text), theme)
        } else {
            mono(bytes_preview(&entry.params)).into_any_element()
        }
    });
    let about = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(changers(network, name, theme));
    let transactions = (!listed).then(|| {
        line("explorer-program-transactions".into(), theme).child(link(
            view,
            "explorer-program-txs".into(),
            say!(transactions),
            Route::Transactions(Some(name.to_owned())),
            cx,
            theme,
        ))
    });
    let scheduled: Vec<AnyElement> = network
        .changes
        .iter()
        .enumerate()
        .filter(|(_, pending)| pending.change.program() == name)
        .map(|(index, pending)| scheduled(view, index, pending, cx, theme, ladder))
        .collect();
    let nothing_scheduled = scheduled.is_empty().then(|| {
        quiet(
            "explorer-program-no-changes",
            say!(nothing_is_scheduled_for_it),
            theme,
        )
    });
    div()
        .id("explorer-program")
        .flex()
        .flex_col()
        .child(title)
        .children(send::form(view, cx, theme, ladder))
        .child(heading("explorer-about-header", say!(about), None, theme))
        .child(
            design::section(theme)
                .gap(design::space::XXS)
                .child(field(say!(code), code_field, theme))
                .children(built.map(|built| field(say!(built_from), built, theme)))
                .children(params.map(|params| field(say!(params), params, theme)))
                .child(field(say!(changed_by), about, theme)),
        )
        .child(heading(
            "explorer-program-scheduled-header",
            say!(scheduled),
            None,
            theme,
        ))
        .children(scheduled)
        .children(nothing_scheduled)
        .children(transactions)
        .child(heading(
            "explorer-capabilities-header",
            say!(capabilities_heading),
            count,
            theme,
        ))
        .children(capabilities(page, listed, cx, theme, ladder))
        .children(blob.map(|blob| its_code(blob, listed, theme)))
        .into_any_element()
}

fn its_code(blob: &Manifested, listed: bool, theme: &Theme) -> Div {
    let manifest = blob.view.as_ref().and_then(|view| view.manifest.as_ref());
    let declares = manifest.map(|manifest| {
        let says = muted(&words::declares(manifest), theme);
        let width = muted(&words::min_width(manifest.min_width), theme);
        let wire = mono(manifest.wire_id.clone()).text_color(theme.muted);
        [
            field(say!(declares), says, theme).into_any_element(),
            field(say!(min_width), width, theme).into_any_element(),
            field(say!(wire), wire, theme).into_any_element(),
        ]
    });
    let size = muted(&words::code_size(blob, listed), theme);
    div()
        .child(heading("explorer-code-header", say!(its_code), None, theme))
        .child(
            design::section(theme)
                .gap(design::space::XXS)
                .child(field(say!(size), size, theme))
                .children(declares.into_iter().flatten()),
        )
}

fn capabilities(
    page: Option<&OpenProgram>,
    listed: bool,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let declared = page.map_or(Declared::Reading, |page| page.declared(listed));
    let manifest = match declared {
        Declared::Reading => {
            return vec![facts_to_come(
                "explorer-manifest-loading",
                say!(reading_code),
                theme,
                ladder,
            )];
        }
        Declared::Refused(refusal) => {
            return vec![failed(&design::sentence(refusal), cx, theme, ladder)];
        }
        Declared::Nothing(why) => {
            let id = match why {
                Unlisted::NoCode => "explorer-no-code",
                Unlisted::NoView => "explorer-no-view",
                Unlisted::NoListedView | Unlisted::Unreadable => "explorer-unread-view",
                Unlisted::AsksNothing => "explorer-no-capabilities",
            };
            return vec![quiet(id, why.sentence(), theme)];
        }
        Declared::Asks(manifest) => manifest,
    };
    manifest
        .capabilities
        .iter()
        .map(|capability| {
            line(
                SharedString::from(format!("explorer-capability-{}", capability.as_str())).into(),
                theme,
            )
            .py(design::space::SM)
            .child(
                mono(capability.as_str().to_owned())
                    .w(design::widths::LABEL)
                    .flex_shrink_0(),
            )
            .child(div().flex_1().min_w_0().child(capability.allows().said()))
            .into_any_element()
        })
        .collect()
}

fn muted(text: &str, theme: &Theme) -> AnyElement {
    div()
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(text.to_owned())
        .into_any_element()
}

fn chip(id: String, label: &str, theme: &Theme, ladder: &Ladder) -> AnyElement {
    design::badge(
        SharedString::from(id),
        label.to_owned(),
        ladder,
        theme.muted,
        theme.surface,
    )
    .into_any_element()
}

fn presses(
    view: &Explorer,
    network: &Network,
    name: &str,
    listed: bool,
    cx: Cx,
    theme: &Theme,
) -> Vec<AnyElement> {
    view.edits(network, name, listed)
        .into_iter()
        .map(|offer| {
            let (edit, path) = (offer.edit, offer.path);
            let named = format!("{} {}", offer.word, abi::shown_name(name));
            let named = (offer.word, named.as_str());
            press_named(edit.press_id(), named, cx, theme, move |view, _, cx| {
                view.open_form(edit.clone(), path, cx)
            })
        })
        .collect()
}

fn scheduled(
    view: &Explorer,
    index: usize,
    pending: &Pending,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let change = &pending.change;
    let (foreground, background) = match change.code() {
        None => (theme.danger, theme.danger_soft),
        Some(_) => (theme.accent_foreground, theme.accent_soft),
    };
    let by = match pending.by {
        Some(number) => say!(by_number, number = view.name_of(number)),
        None => say!(by_vote).into(),
    };
    let window = match view.waits(pending) {
        true => Some(say!(due_waits_to_land).to_owned()),
        false => pending.by.and(view.status.ready()).map(|status| {
            let blocks = pending.height.saturating_sub(view.tip());
            say!(
                validators_can_cancel_for_block_time_ms,
                block_time_ms = decode::minutes(blocks, status.block_time_ms)
            )
        }),
    };
    let program = change.program();
    let cancel = view.cancels(pending).map(|path| {
        let label = path.cancel_word();
        let named = format!("{label}: {}", words::does(change));
        let id = ElementId::Name(format!("explorer-cancel-{index}").into());
        let cancelled = pending.clone();
        let press = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.cancel(path, &cancelled, cx)
        });
        design::button(id, label, ladder, theme, press)
            .named(named)
            .kind(design::Kind::Outline)
            .enabled(!view.is_changing())
            .busy(view.is_cancelling(pending))
    });
    line(ElementId::named_usize("explorer-change", index), theme)
        .child(design::badge(
            ElementId::named_usize("explorer-change-verb", index),
            words::verb(change),
            ladder,
            foreground,
            background,
        ))
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(mono(program.to_string()))
                .child(muted(&by, theme))
                .children(window.map(|window| muted(&window, theme))),
        )
        .child(
            div()
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(say!(at_height, height = pending.height)),
        )
        .children(
            change
                .code()
                .map(|code| mono(short(code.digest())).text_color(theme.muted)),
        )
        .children(cancel)
        .into_any_element()
}

fn access(view: &Explorer, theme: &Theme) -> Div {
    let minutes = view
        .status
        .ready()
        .map(|status| decode::minutes(NOTICE, status.block_time_ms));
    let notice = caption(words::account_wait(minutes), theme);
    div()
        .child(heading(
            "explorer-access-header",
            say!(access),
            Some(notice),
            theme,
        ))
        .child(quiet(
            "explorer-access-rule",
            say!(any_account_changes_program_that),
            theme,
        ))
}

fn line(id: ElementId, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .min_h(ROW_H)
        .px(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
}

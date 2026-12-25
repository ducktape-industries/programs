//! The Programs tab: what the programs role runs, lists and will change, who
//! changes each name, and the presses the reader's account or voices
//! allow (`acting.rs`). A form opens under the list it changes, outside
//! it: a list takes the arrows and Enter, a form's fields need them. One
//! program, or one view-only entry, opens as a page ([`program`]): what its
//! code declares first, then the code, who changes it and what is coming.
use super::*;
use crate::Network;
use crate::acting::{self, Asked, Edit, FormField, Path, Problem};
use crate::decode::{self, bytes_preview};
use crate::program::{Declared, OpenProgram, Unlisted};
use crate::state::blob_ref;
use ::programs_contract::{NOTICE, Pending};
use view::design::Ladder;

pub(super) fn programs(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let network = match &*view.network {
        Loadable::Ready(network) | Loadable::Reloading(network, _) => network,
        Loadable::Failed(refusal) => return failed(&design::sentence(refusal), cx, theme, ladder),
        Loadable::Idle | Loadable::Loading(_) => {
            return waiting("explorer-programs-loading", words::READING_ROLE, theme);
        }
    };
    if network.is_empty() {
        return empty_state(
            "explorer-empty",
            "package",
            "No programs",
            words::RUNS_NOTHING,
            ladder,
            theme,
        )
        .into_any_element();
    }
    let add = view.adds().then(|| {
        let named = ("Add", "Add a program or a view");
        press_named("explorer-add", named, cx, theme, |view, window, cx| {
            view.open_form(Edit::Add, Path::Account, cx);
            view.keys_to_the_form(window);
        })
    });
    let count = caption(
        plural(network.programs.len() as u64, "program", "programs"),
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
    let nothing_scheduled = scheduled
        .is_empty()
        .then(|| quiet("explorer-no-changes", words::NOTHING_SCHEDULED, theme));
    let running_form = form(view, |edit| !edits_a_view(edit), cx, theme, ladder);
    let views_form = form(view, edits_a_view, cx, theme, ladder);
    div()
        .id("explorer-list")
        .child(heading(
            "explorer-running-header",
            "Running",
            Some(beside([Some(count), add])),
            theme,
        ))
        .child(running)
        .children(running_form)
        .when_some(views, |list, views| {
            list.child(heading(
                "explorer-views-header",
                "Views",
                Some(caption(
                    plural(network.views.len() as u64, "view", "views"),
                    theme,
                )),
                theme,
            ))
            .child(views)
            .children(views_form)
        })
        .child(heading(
            "explorer-scheduled-header",
            "Scheduled",
            None,
            theme,
        ))
        .children(scheduled)
        .children(nothing_scheduled)
        .child(access(view, theme))
        .into_any_element()
}

fn edits_a_view(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::Upgrade { view: true, .. } | Edit::Remove { view: true, .. }
    )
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
    let list = rows("explorer-programs-list", "Programs", view);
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
                    .child(plural(
                        entry.params.len() as u64,
                        "param byte",
                        "param bytes",
                    )),
            )
            .children(stamp(network, &entry.program, theme))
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
    let list = rows("explorer-views-list", "Views", view);
    let list = network.views.iter().fold(list, |list, listed| {
        let route = Route::Program(listed.name.clone());
        let row = row(
            SharedString::from(format!("explorer-view-{}", listed.name)).into(),
            listed.name.clone(),
            format!("{}, {}", words::VIEW_ONLY, says(network, &listed.name)),
            theme,
        )
        .child(named(network, &listed.name, theme, ladder))
        .child(muted(words::VIEW_ONLY, theme))
        .child(mono(short(listed.view.digest())).text_color(theme.muted))
        .children(presses(view, network, &listed.name, true, cx, theme));
        list.row(route, row)
    });
    Some(list.build(cx))
}

fn says(network: &Network, name: &str) -> String {
    let changed_by = words::changed_by(network.fills_a_role(name));
    match network.is_hook(name) {
        true => format!("hook, {changed_by}"),
        false => changed_by,
    }
}

fn stamp(network: &Network, name: &str, theme: &Theme) -> Option<AnyElement> {
    let source @ ::programs_contract::Provenance::Commit(_) = network.source_of(name)? else {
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
        .children(hook.then(|| chip(format!("explorer-hook-{name}"), "hook", theme, ladder)))
        .child(changers(network, name, theme))
}

fn changers(network: &Network, name: &str, theme: &Theme) -> AnyElement {
    match network.fills_a_role(name) {
        true => muted(words::VALIDATORS_VOTE, theme),
        false => muted(words::ANY_ACCOUNT, theme),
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
            return waiting("explorer-program-loading", words::READING_ROLE, theme);
        }
    };
    let entry = view.runs(name);
    let Some(code) = view.code_of(name) else {
        return empty_state(
            "explorer-no-program",
            "search-x",
            words::nothing_called(name),
            words::NO_PROGRAM_HERE,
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
        .children(hook.then(|| chip("explorer-program-hook".into(), "hook", theme, ladder)))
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
    let page_form = form(
        view,
        |edit| match edit {
            Edit::Upgrade { name: edited, .. } | Edit::Remove { name: edited, .. } => {
                edited == name
            }
            Edit::Add => false,
        },
        cx,
        theme,
        ladder,
    );
    let count = manifest.map(|manifest| {
        caption(
            plural(
                manifest.capabilities.len() as u64,
                "capability",
                "capabilities",
            ),
            theme,
        )
    });
    let id = blob_ref(&code);
    let copy = {
        let id = id.clone();
        let answer = view.here.answers.of(COPY_CODE, cx);
        let copy = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.copy(id.clone(), COPY_CODE, cx)
        });
        design::button(COPY_CODE, "Copy", ladder, theme, copy)
            .kind(design::Kind::Outline)
            .result(words::COPIED, answer)
    };
    let code_field = div()
        .flex_1()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .min_w_0()
        .child(
            digest("explorer-code-id", mono(id), &abi::hex(code.digest()))
                .text_size(design::text::SECONDARY)
                .overflow_hidden(),
        )
        .child(copy);
    let sizes = blob.map(|blob| words::code_size(blob, listed));
    let built = network.source_of(name).map(|source| match source {
        ::programs_contract::Provenance::Commit(_) => {
            mono(words::built_from(source)).into_any_element()
        }
        _ => muted(&words::built_from(source), theme),
    });
    let params = entry.map(|entry| {
        if entry.params.is_empty() {
            muted(words::NO_PARAMS, theme)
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
    let declares = manifest.map(|manifest| {
        let mut words = manifest.name.clone();
        if !manifest.description.is_empty() {
            words = format!("{words} · {}", manifest.description);
        }
        words
    });
    let transactions = (!listed).then(|| {
        line("explorer-program-transactions".into(), theme).child(link(
            "explorer-program-txs".into(),
            words::TO_TRANSACTIONS.into(),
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
            words::NOTHING_SCHEDULED_FOR_IT,
            theme,
        )
    });
    div()
        .id("explorer-program")
        .flex()
        .flex_col()
        .child(title)
        .children(page_form)
        .children(send::form(view, cx, theme, ladder))
        .child(heading(
            "explorer-capabilities-header",
            "Capabilities",
            count,
            theme,
        ))
        .children(capabilities(page, listed, cx, theme, ladder))
        .child(heading("explorer-about-header", "About", None, theme))
        .child(
            design::section(theme)
                .gap(design::space::XXS)
                .child(field("Code", code_field, theme))
                .children(built.map(|built| field("Built from", built, theme)))
                .children(sizes.map(|sizes| field("Size", muted(&sizes, theme), theme)))
                .children(params.map(|params| field("Params", params, theme)))
                .child(field("Changed by", about, theme))
                .children(declares.map(|words| field("Declares", muted(&words, theme), theme)))
                .children(manifest.map(|manifest| {
                    field(
                        "Min width",
                        muted(&words::min_width(manifest.min_width), theme),
                        theme,
                    )
                }))
                .children(manifest.map(|manifest| {
                    field(
                        "Wire",
                        mono(manifest.wire_id.clone()).text_color(theme.muted),
                        theme,
                    )
                })),
        )
        .child(heading(
            "explorer-program-scheduled-header",
            "Scheduled",
            None,
            theme,
        ))
        .children(scheduled)
        .children(nothing_scheduled)
        .children(transactions)
        .into_any_element()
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
            return vec![waiting(
                "explorer-manifest-loading",
                words::READING_CODE,
                theme,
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
            .child(
                mono(capability.as_str().to_owned())
                    .w(design::widths::LABEL)
                    .flex_shrink_0(),
            )
            .child(div().child(capability.allows().english))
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
            press_named(
                edit.press_id(),
                named,
                cx,
                theme,
                move |view, window, cx| {
                    view.open_form(edit.clone(), path, cx);
                    view.keys_to_the_form(window);
                },
            )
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
        Some(number) => format!("by {}", view.name_of(number)),
        None => words::BY_VOTE.into(),
    };
    let window = match view.waits(pending) {
        true => Some(words::WAITS_TO_LAND.to_owned()),
        false => pending.by.and(view.status.ready()).map(|status| {
            let blocks = pending.height.saturating_sub(view.tip());
            format!(
                "validators can cancel for {} min",
                decode::minutes(blocks, status.block_time_ms)
            )
        }),
    };
    let program = change.program();
    let cancel = view.cancels(pending).map(|path| {
        let op = acting::cancel(pending);
        let label = path.cancel_word();
        let named = format!("{label} {} {program}", change.verb());
        press_named(
            format!("explorer-cancel-{index}"),
            (label, named.as_str()),
            cx,
            theme,
            move |view, _, cx| view.press(path, op.clone(), cx),
        )
    });
    line(ElementId::named_usize("explorer-change", index), theme)
        .child(design::badge(
            ElementId::named_usize("explorer-change-verb", index),
            change.verb(),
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
                .child(format!("at {}", pending.height)),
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
            "Access",
            Some(notice),
            theme,
        ))
        .child(quiet(
            "explorer-access-rule",
            words::OPEN_TO_ACCOUNTS,
            theme,
        ))
}

fn form(
    view: &Explorer,
    here: impl Fn(&Edit) -> bool,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let form = view.form.as_ref()?.get();
    if !here(&form.edit) {
        return None;
    }
    let network = view.network.ready()?;
    let tip = view.tip();
    let title = form.title();
    let field = |field: FormField| {
        let input = Input::new(field.id(), form.text(field), field.label());
        let input = match Problem::of(form.problem.as_ref(), field) {
            Some(sentence) => input
                .invalid(view::accesskit::Invalid::True)
                .description(sentence.to_owned()),
            None => input,
        };
        design::field_box(input, &design::POINTER, theme)
            .w(px(field_width(field)))
            .max_w_full()
            .required(field.is_required())
            .placeholder(field.hint())
            .into_any_element()
    };
    let kind = |view_kind: bool, label: &str| {
        let pick = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.add_view(view_kind, cx)
        });
        design::button(
            SharedString::from(format!("explorer-form-{label}")),
            label.to_owned(),
            ladder,
            theme,
            pick,
        )
        .selected(form.view == view_kind)
        .into_any_element()
    };
    let fields: Vec<AnyElement> = form
        .asks()
        .into_iter()
        .flat_map(|asked| match asked {
            Asked::Field(asked) => vec![field(asked)],
            Asked::Kind => vec![kind(false, "Program"), kind(true, "View")],
        })
        .collect();
    let notes = form.notes(network, tip);
    let submit = form.verb();
    let send = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.submit_form(cx));
    let opened_by = form.edit.press_id();
    let close = cx.listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.close_form(cx);
        window.focus(opened_by.clone());
    });
    Some(
        div()
            .id("explorer-form")
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(design::heading("explorer-form-title", title, 3, theme))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(design::space::SM)
                    .children(fields),
            )
            .children(notes.into_iter().map(|note| {
                div()
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(note)
            }))
            .children(form.problem.as_ref().map(|problem| {
                design::alerted(div().id("explorer-form-problem"))
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.danger)
                    .child(problem.sentence.clone())
            }))
            .child(
                div()
                    .flex()
                    .gap(design::space::SM)
                    .child(
                        design::button("explorer-form-submit", submit, ladder, theme, send)
                            .kind(design::Kind::Primary)
                            .enabled(!view.is_changing()),
                    )
                    .child(
                        design::button("explorer-form-close", "Close", ladder, theme, close)
                            .kind(design::Kind::Outline),
                    ),
            )
            .into_any_element(),
    )
}

fn field_width(field: FormField) -> f32 {
    match field {
        FormField::Height => 140.,
        FormField::Name | FormField::Params => 160.,
        FormField::Code => 280.,
    }
}

fn line(id: ElementId, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .h(ROW_H)
        .px(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
}

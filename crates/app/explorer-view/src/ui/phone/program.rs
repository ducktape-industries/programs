//! One program, or one view-only entry, over the root: what the list already read of it first, then
//! what is read once the page is open, its code's view and what that declares.
use view::design::space;
use view::prelude::*;
use view::{Div, Stateful};

use crate::decode::bytes_preview;
use crate::program::{Declared, OpenProgram};
use crate::ui::{built_from, code_id};
use crate::words;
use crate::{Cx, Explorer, Network, Route};

use super::Look;
use super::parts::{
    aside, copy_link, data, empty, key_value, opens, over, quiet, refused, scroller, section,
};

pub(super) fn program(view: &Explorer, name: &str, cx: Cx, k: &Look) -> AnyElement {
    let code = view.code_of(name);
    let copy = copy_link(view, &Route::Program(name.to_owned()), cx, k);
    let page = over(
        "explorer-program",
        abi::shown_name(name).to_owned(),
        view,
        cx,
        k,
    );
    let page = if code.is_some() {
        page.caption(words::entry_kind(view.runs(name).is_none()))
    } else {
        page
    };
    let page = match copy {
        Some(copy) => page.trailing(copy),
        None => page,
    };
    let body = match (&*view.network, code) {
        (Loadable::Failed(refusal), _) => refused(&design::sentence(refusal), cx, k),
        (Loadable::Idle | Loadable::Loading(_), _) => crate::ui::page_to_come(
            "explorer-program-loading",
            say!(reading_programs_role),
            &k.theme,
            &k.ladder,
        ),
        (Loadable::Ready(_) | Loadable::Reloading(..), None) => empty(
            "explorer-no-program",
            "search-x",
            words::nothing_called(name),
            say!(programs_role_runs_and_lists),
            k,
        ),
        (Loadable::Ready(network) | Loadable::Reloading(network, _), Some(code)) => {
            detail(view, network, name, &code, cx, k)
        }
    };
    page.child(body).into_any_element()
}

fn detail(
    view: &Explorer,
    network: &Network,
    name: &str,
    code: &abi::BlobId,
    cx: Cx,
    k: &Look,
) -> AnyElement {
    let listed = view.runs(name).is_none();
    let page = view.program_page(name).map(Entity::get);
    let page = page.as_deref();
    scroller("explorer-page")
        .children(standing(network, name, k))
        .child(section("explorer-about-header", say!(about), None, k))
        .children(about(view, network, name, code, cx, k))
        .children(scheduled(view, network, name, k))
        .children((!listed).then(|| super::send::row(cx, k)))
        .children((!listed).then(|| transactions(name, cx, k)))
        .children(capabilities(page, listed, cx, k))
        .children(
            page.and_then(OpenProgram::blob)
                .map(|blob| its_code(blob, listed, k)),
        )
        .into_any_element()
}

fn standing(network: &Network, name: &str, k: &Look) -> Option<Div> {
    let hook = network.is_hook(name);
    let role = network.role_of(name);
    if !hook && role.is_none() {
        return None;
    }
    let badge = |id: &'static str, label: String| {
        design::badge(id, label, &k.ladder, k.theme.muted, k.theme.surface_raised)
    };
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(space::SM)
            .px(space::BLOCK)
            .pt(space::MD)
            .children(hook.then(|| badge("explorer-hook", say!(hook).into())))
            .children(role.map(|role| badge("explorer-role", role.to_owned()))),
    )
}

fn capabilities(page: Option<&OpenProgram>, listed: bool, cx: Cx, k: &Look) -> Vec<AnyElement> {
    let count = page.and_then(OpenProgram::manifest).map(|manifest| {
        aside(
            say!(capabilities, capabilities = manifest.capabilities.len()),
            k,
        )
    });
    let head = section(
        "explorer-capabilities-header",
        say!(capabilities_heading),
        count,
        k,
    );
    let declared = page.map_or(Declared::Reading, |page| page.declared(listed));
    let rows = match declared {
        Declared::Reading => vec![crate::ui::facts_to_come(
            "explorer-manifest-loading",
            say!(reading_code),
            &k.theme,
            &k.ladder,
        )],
        Declared::Refused(refusal) => vec![refused(&design::sentence(refusal), cx, k)],
        Declared::Nothing(why) => vec![quiet("explorer-unlisted", why.sentence(), k)],
        Declared::Asks(manifest) => manifest
            .capabilities
            .iter()
            .map(|capability| {
                key_value(
                    format!("explorer-capability-{}", capability.as_str()),
                    capability.as_str(),
                    div().child(capability.allows().said()),
                    k,
                )
                .into_any_element()
            })
            .collect(),
    };
    std::iter::once(head.into_any_element())
        .chain(rows)
        .collect()
}

fn its_code(blob: &Manifested, listed: bool, k: &Look) -> Div {
    let fact = |id: &'static str, label: &'static str, says: String| {
        key_value(id, label, div().child(says), k)
    };
    let manifest = blob.view.as_ref().and_then(|view| view.manifest.as_ref());
    let declares = manifest.map(|manifest| {
        [
            fact(
                "explorer-field-declares",
                say!(declares),
                words::declares(manifest),
            ),
            key_value(
                "explorer-field-wire",
                say!(wire),
                data(manifest.wire_id.clone()),
                k,
            ),
        ]
    });
    div()
        .flex_none()
        .child(section("explorer-code-header", say!(its_code), None, k))
        .child(fact(
            "explorer-field-size",
            say!(size),
            words::code_size(blob, listed),
        ))
        .children(declares.into_iter().flatten())
}

fn about(
    view: &Explorer,
    network: &Network,
    name: &str,
    code: &abi::BlobId,
    cx: Cx,
    k: &Look,
) -> Vec<AnyElement> {
    let look = (&k.ladder, &k.theme);
    let code = code_id(view, code, cx, look);
    let built = match view.source_of(name) {
        Some(source) => Some(built_from(view, source, cx, look)),
        None => view.reads_source(name).then(|| div().min_h(k.ladder.hit)),
    };
    let params = view.runs(name).map(|entry| params(&entry.params));
    let changed_by = words::changed_by(network.fills_a_role(name));
    [
        Some(key_value("explorer-field-code", say!(code), code, k)),
        built.map(|built| key_value("explorer-field-built", say!(built_from), built, k)),
        params.map(|params| key_value("explorer-field-params", say!(params), params, k)),
        Some(key_value(
            "explorer-field-changed-by",
            say!(changed_by),
            div().child(changed_by),
            k,
        )),
    ]
    .into_iter()
    .flatten()
    .map(IntoElement::into_any_element)
    .collect()
}

fn params(params: &[u8]) -> Div {
    if params.is_empty() {
        div().child(say!(none_in_text))
    } else {
        data(bytes_preview(params))
    }
}

fn scheduled(view: &Explorer, network: &Network, name: &str, k: &Look) -> Vec<AnyElement> {
    let head = section(
        "explorer-program-scheduled-header",
        say!(scheduled),
        None,
        k,
    );
    let rows: Vec<AnyElement> = network
        .changes
        .iter()
        .filter(|pending| pending.change.program() == name)
        .map(|pending| super::programs::scheduled_row(view, network, pending, k).into_any_element())
        .collect();
    let none = rows.is_empty().then(|| {
        quiet(
            "explorer-program-no-changes",
            say!(nothing_is_scheduled_for_it),
            k,
        )
    });
    std::iter::once(head.into_any_element())
        .chain(rows)
        .chain(none)
        .collect()
}

fn transactions(name: &str, cx: Cx, k: &Look) -> Stateful<Div> {
    let title = say!(transactions).to_owned();
    let row = design::row("explorer-program-txs", &k.ladder, &k.theme);
    opens(
        row,
        title.clone(),
        Route::Transactions(Some(name.to_owned())),
        cx,
        k,
    )
    .child(design::one_line(div(), &k.ladder).flex_1().child(title))
}

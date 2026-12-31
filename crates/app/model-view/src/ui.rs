//! The accounts drawn, in the tab of the view that frames them or in a pane of their own, and the forms that
//! open over them as sheets. `tanks` draws what there is at one look, `controls` what picks and sorts the
//! accounts and every menu, `rows` the accounts. Both layouts take their words from `words`.
use model_contract::sign_in::{Blank, WayToAdd};
use view::accounts::Principal;
use view::design::{Ladder, Nav, space};
use view::methods::FrameLayout;
use view::prelude::*;
use view::{Div, Entity, FontWeight, Rems};

use crate::accounts::{Adding, ModelNodes, Needed, Press, Problem};
use crate::form::{Asks, Form, Sending};
use crate::words::{self, Told};
use crate::{Models, Picked};

mod controls;
mod rows;
mod tanks;

const WIDEST: Rems = design::rem(1080.);

fn pressing(
    press: Press,
    cx: &mut Context<Models>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| view.press(press.clone(), cx))
}

fn caption(words: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words.into())
}

pub(crate) fn picker_id(picked: Picked) -> &'static str {
    match picked {
        Picked::Provider => "account-provider",
        Picked::Node => "account-node",
    }
}

fn node_words(view: &Models, placed: &ModelNodes, node: &[u8]) -> (String, Option<String>) {
    let owner = placed.owners.get(node).copied();
    let mine = owner.is_some_and(|owner| view.me == Some(owner));
    let named = owner.and_then(|owner| view.owners.names().name(&Principal::Account(owner)));
    let here = view.served.here() == Some(node);
    words::node(node, named, mine, here)
}

fn titled(view: &Models, provider: &str, name: &str) -> String {
    let named = |row: &&Told| row.account.provider == provider && row.account.name == name;
    let held = view.served.accounts().iter().find(named);
    held.map_or(name.to_owned(), words::title)
}

fn problem(form: &Form, theme: &Theme) -> Option<AnyElement> {
    let problem = form.problem.as_ref()?;
    let is_said_at_its_field = matches!(problem, Problem::Empty(_));
    let line = div()
        .id("account-problem")
        .text_color(theme.danger)
        .child(problem.words().to_owned());
    (!is_said_at_its_field).then(|| line.into_any_element())
}

fn missed(form: &Form, needed: Needed, typed: &TextField) -> Option<String> {
    let problem = form.problem.as_ref()?;
    let is_missed = (*problem == Problem::Empty(needed)) & typed.text().trim().is_empty();
    is_missed.then(|| problem.words().to_owned())
}

/// What the form waits for while a node works on it, for as long as it takes.
fn awaited(form: &Form) -> Option<&'static str> {
    let waits = matches!(form.sending, Some(Sending::Step { .. }));
    waits.then(|| say!(waiting_for_node_that_holds))
}

fn framed(
    id: &'static str,
    title: String,
    parts: Vec<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = div().flex().flex_col().gap(space::LG).children(parts);
    let head = SharedString::from(format!("{id}-head"));
    div()
        .id(id)
        .flex()
        .flex_col()
        .child(design::sheet_title(head, title, ladder, theme))
        .child(body.p(space::BLOCK))
        .into_any_element()
}

fn labelled(label: impl Into<SharedString>, control: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(div().font_weight(FontWeight::MEDIUM).child(label.into()))
        .child(control)
        .into_any_element()
}

fn trigger(
    (view, draft): (&Models, &Adding),
    picked: Picked,
    label: &'static str,
    (shown, note): (String, Option<String>),
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = picker_id(picked);
    let opening =
        cx.listener(move |view: &mut Models, _: &(), _, cx| view.toggle_picker(picked, cx));
    let open = move |window: &mut Window, app: &mut App| opening(&(), window, app);
    let picking = draft
        .picking
        .as_ref()
        .filter(|picking| picking.picked == picked);
    let control = design::picker(id, label, shown, ladder, theme, open).open(picking.is_some());
    let control = match note {
        Some(note) => control.note(note),
        None => control,
    };
    let waits = picking.is_some_and(|picking| picking.over.is_none());
    let placed = cx.listener(|view: &mut Models, bounds: &Bounds<Pixels>, window, cx| {
        view.place_picker(*bounds, window, cx);
    });
    let anchor = sensor(
        SharedString::from(format!("{id}-anchor")),
        div().size_full(),
    )
    .absolute()
    .inset_0()
    .on_bounds(placed);
    let list = picker_list(view, draft, picked, cx, theme, ladder);
    let held = design::picker_with(control, list).children(waits.then_some(anchor));
    labelled(label, held.into_any_element())
}

fn ways(
    view: &Models,
    draft: &Adding,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let ways = draft.provider_ways(&view.served);
    if ways.len() < 2 {
        return None;
    }
    let chosen = draft.offered(&view.served)?;
    let at = ways.iter().position(|way| way.way == chosen.way);
    let options = ways.iter().map(|way| {
        (
            ElementId::Name(format!("account-way-{}", way.way).into()),
            SharedString::from(way.name.clone()),
        )
    });
    let pick = cx.processor(move |view: &mut Models, index: usize, _, cx| {
        view.press(Press::Way(index), cx);
    });
    let ways = design::segmented(
        "account-way",
        say!(sign_in_with),
        ladder,
        theme,
        at,
        options,
        pick,
    );
    Some(labelled(say!(sign_in_with), ways.into_any_element()))
}

fn node_choice(
    view: &Models,
    draft: &Adding,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let label = say!(node_that_holds_it);
    let placed = view.served.model_nodes.ready()?;
    let chosen = draft.chosen_node(&view.served)?;
    let words = node_words(view, placed, &chosen);
    let control = if view.served.nodes().len() > 1 {
        trigger((view, draft), Picked::Node, label, words, cx, theme, ladder)
    } else {
        let (named, note) = words;
        let note = note.map(|note| caption(note, theme, ladder));
        let only = div().id("account-node-only").flex().flex_col().child(named);
        labelled(label, only.children(note).into_any_element())
    };
    let help = caption(say!(node_keeps_login), theme, ladder);
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(control)
            .child(help)
            .into_any_element(),
    )
}

/// What stands in place of the fields of an account to add while no node is known to hold one.
fn no_node_yet(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match &*view.served.model_nodes {
        Loadable::Failed(refusal) => {
            let again = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| {
                view.read_model_nodes(cx);
            });
            let refusal = design::sentence(refusal);
            let line = design::refused("account-node", refusal, ladder, theme, again);
            Some(line.into_any_element())
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let reading = design::reading(
                "account-node-loading",
                say!(reading_nodes_that_run_model),
                theme,
            );
            Some(reading.into_any_element())
        }
        Loadable::Ready(_) | Loadable::Reloading(..) => view.served.runs_nowhere().then(|| {
            let line =
                caption(say!(account_is_held_by_node), theme, ladder).id("account-node-none");
            line.into_any_element()
        }),
    }
}

fn open_nodes(view: &Models, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let link = view.computers.mint(&view.chain, &[])?;
    let open = design::open_button("account-open-nodes", say!(open_nodes), link, ladder, theme);
    Some(open.kind(design::Kind::Primary).into_any_element())
}

fn provider_choices(
    view: &Models,
    draft: &Adding,
    cx: &mut Context<Models>,
) -> Vec<design::PickerChoice> {
    let served = &view.served;
    let picked = draft
        .offered(served)
        .map(|offered| offered.provider.as_str());
    let providers = served.providers().into_iter().enumerate();
    let choices = providers.map(|(place, offered)| {
        let provider = offered.provider.as_str();
        let same = served.ways().filter(|way| way.provider == provider);
        let ways: Vec<&str> = same.map(|way| way.name.as_str()).collect();
        let pick = cx.listener(move |view: &mut Models, _: &(), _, cx| {
            view.pick(Press::Provider(place), cx);
        });
        let id = SharedString::from(format!("account-provider-{provider}"));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        design::picker_choice(id, offered.provider_name.clone(), pressed)
            .caption(ways.join(" · "))
            .picked(Some(provider) == picked)
    });
    choices.collect()
}

fn node_choices(
    view: &Models,
    draft: &Adding,
    cx: &mut Context<Models>,
) -> Vec<design::PickerChoice> {
    let Some(placed) = view.served.model_nodes.ready() else {
        return Vec::new();
    };
    let chosen = draft.chosen_node(&view.served);
    let nodes = view.served.nodes().into_iter().enumerate();
    let choices = nodes.map(|(place, node)| {
        let (title, note) = node_words(view, placed, &node);
        let pick = cx.listener(move |view: &mut Models, _: &(), _, cx| {
            view.pick(Press::Node(place), cx);
        });
        let id = SharedString::from(format!("account-node-{place}"));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        let choice =
            design::picker_choice(id, title, pressed).picked(chosen.as_ref() == Some(&node));
        match note {
            Some(note) => choice.caption(note),
            None => choice,
        }
    });
    choices.collect()
}

fn picker_list(
    view: &Models,
    draft: &Adding,
    picked: Picked,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::PickerList> {
    let picking = draft.picking.as_ref();
    let picking = picking.filter(|picking| picking.picked == picked)?;
    let over = picking.over?;
    let (label, placeholder, choices) = match picked {
        Picked::Provider => (
            say!(providers),
            say!(search_providers),
            provider_choices(view, draft, cx),
        ),
        Picked::Node => (
            say!(nodes),
            say!(search_nodes),
            node_choices(view, draft, cx),
        ),
    };
    let moved = cx.processor(|view: &mut Models, index: usize, _, cx| {
        view.move_in_picker(index, cx);
    });
    let closing = cx.listener(|view: &mut Models, _: &(), _, cx| {
        view.close_picker(cx);
    });
    let id = picker_id(picked);
    let list = design::picker_list(
        id,
        label,
        over,
        &draft.search,
        &draft.choices,
        ladder,
        theme,
    )
    .placeholder(placeholder)
    .active(picking.active)
    .on_move(moved)
    .on_dismiss(move |window, app| closing(&(), window, app));
    Some(choices.into_iter().fold(list, design::PickerList::choice))
}

fn blanks(
    form: &Form,
    draft: &Adding,
    way: &WayToAdd,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let asked = draft.blanks(way).into_iter().enumerate();
    let field = |(place, (blank, typed)): (usize, (Blank, TextField))| {
        let id = SharedString::from(format!("account-blank-{}", blank.name));
        let input = Input::new(id, &typed, blank.label.clone()).placeholder(blank.example);
        let field = design::field(input, ladder, theme);
        let missed = missed(form, Needed::Blank(place), &typed);
        let field = field.when_some(missed, design::Field::problem);
        labelled(blank.label, field.into_any_element())
    };
    asked.map(field).collect()
}

fn adding(
    view: &Models,
    form: &Form,
    draft: &Adding,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let busy = form.sending.is_some();
    let offered = draft.offered(&view.served);
    let title = match &draft.again {
        Some(again) => {
            let named = titled(view, &again.provider, &again.name);
            match offered.is_some_and(WayToAdd::signs_in) {
                true => say!(sign_in_again_named, named),
                false => say!(new_key_named, named),
            }
        }
        None => say!(add_ai_account).to_owned(),
    };
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let cancel = design::button("account-cancel", say!(cancel), ladder, theme, cancel);
    let cancel = cancel.kind(design::Kind::Quiet);
    let verbs = div().flex().flex_wrap().items_center().gap(space::SM);
    let instead = no_node_yet(view, cx, theme, ladder).filter(|_| draft.login.is_none());
    if let Some(instead) = instead {
        let has_none = view.served.model_nodes.ready().is_some();
        let open = open_nodes(view, theme, ladder).filter(|_| has_none);
        let verbs = verbs.children(open).child(cancel);
        let parts = vec![instead, verbs.into_any_element()];
        return framed("account-adding", title, parts, theme, ladder);
    }
    let help = caption(say!(account_is_shared), theme, ladder);
    let mut parts = vec![help.into_any_element()];
    let terms = offered.and_then(|offered| offered.terms.clone());
    let terms = terms.map(|terms| caption(terms, theme, ladder).into_any_element());
    if draft.again.is_none() {
        let provider = offered.map(|offered| offered.provider_name.clone());
        let words = (provider.unwrap_or_default(), None);
        let picker = trigger(
            (view, draft),
            Picked::Provider,
            say!(provider),
            words,
            cx,
            theme,
            ladder,
        );
        parts.push(picker);
        parts.extend(ways(view, draft, cx, theme, ladder));
        parts.extend(terms);
        let input = Input::new("account-label", &draft.label, say!(name));
        let field = design::field(input, ladder, theme)
            .caption(say!(everyone_on_network_sees_this))
            .when_some(
                missed(form, Needed::Name, &draft.label),
                design::Field::problem,
            );
        parts.push(labelled(say!(name), field.into_any_element()));
    } else {
        parts.extend(terms);
    }
    parts.extend(node_choice(view, draft, cx, theme, ladder));
    parts.extend(
        offered
            .into_iter()
            .flat_map(|way| blanks(form, draft, way, theme, ladder)),
    );
    if !offered.is_some_and(WayToAdd::signs_in) {
        let input = Input::new("account-key", &draft.key, say!(api_key)).secure(true);
        let field = design::field(input, ladder, theme).when_some(
            missed(form, Needed::Key, &draft.key),
            design::Field::problem,
        );
        parts.push(labelled(say!(api_key), field.into_any_element()));
    }
    let awaited = awaited(form);
    let awaited = awaited.map(|words| caption(words, theme, ladder).into_any_element());
    match &draft.login {
        Some(login) => {
            parts.push(caption(say!(open_sign_in_page_and), theme, ladder).into_any_element());
            let open = design::button(
                "account-open",
                say!(open_sign_in_page),
                ladder,
                theme,
                pressing(Press::Open, cx),
            );
            parts.push(open.kind(design::Kind::Outline).into_any_element());
            let address = login.opening.url.clone();
            let page = address.split('?').next().unwrap_or_default().to_owned();
            let what = say!(address_of_sign_in_page);
            let address = design::value_to_copy("account-page", what, address, ladder, theme);
            let address = address
                .shown(page)
                .copies(&view.answers, |view| &mut view.answers, cx);
            parts.push(address.into_any_element());
            let input = Input::new("account-pasted", &draft.pasted, say!(code));
            let field = design::field(input, ladder, theme).when_some(
                missed(form, Needed::Code, &draft.pasted),
                design::Field::problem,
            );
            parts.push(labelled(say!(code), field.into_any_element()));
            parts.extend(problem(form, theme));
            parts.extend(awaited);
            let finish = pressing(Press::Finish, cx);
            let finish = design::button("account-finish", say!(finish), ladder, theme, finish);
            let finish = finish.kind(design::Kind::Primary).busy(busy);
            parts.push(verbs.child(finish).child(cancel).into_any_element());
        }
        None => {
            parts.extend(problem(form, theme));
            parts.extend(awaited);
            let add = pressing(Press::Add, cx);
            let goes_on = offered.is_some_and(WayToAdd::signs_in);
            let word = match (goes_on, &draft.again) {
                (true, _) => say!(continue_),
                (false, None) => say!(add),
                (false, Some(_)) => say!(save),
            };
            let add = design::button("account-add", word, ladder, theme, add);
            let add = add.kind(design::Kind::Primary).busy(busy);
            parts.push(verbs.child(add).child(cancel).into_any_element());
        }
    }
    framed("account-adding", title, parts, theme, ladder)
}

fn renaming(
    view: &Models,
    form: &Form,
    (account, name): (&model_contract::Registered, &TextField),
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let save = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.confirm(cx));
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let busy = form.sending.is_some();
    let cancel = design::button("account-rename-cancel", say!(cancel), ladder, theme, cancel);
    let save = design::button("account-rename-save", say!(save), ladder, theme, save);
    let verbs = design::form_verbs(
        cancel.kind(design::Kind::Quiet),
        save.kind(design::Kind::Primary).busy(busy),
    );
    let input = Input::new("account-rename-name", name, say!(name));
    let field = design::field(input, ladder, theme)
        .label(say!(name))
        .caption(say!(everyone_on_network_sees_this_name));
    let mut parts = vec![field.into_any_element()];
    parts.extend(problem(form, theme));
    parts.push(verbs.into_any_element());
    let title = match view.told(account) {
        Some(told) => say!(rename_told, told = words::title(told)),
        None => say!(rename_account).to_owned(),
    };
    framed("account-renaming", title, parts, theme, ladder)
}

fn removing(
    view: &Models,
    form: &Form,
    account: &model_contract::Registered,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let confirm = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.confirm(cx));
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let busy = form.sending.is_some();
    let cancel = design::button("account-remove-cancel", say!(cancel), ladder, theme, cancel);
    let confirm = design::button(
        "account-remove-confirm",
        say!(remove),
        ladder,
        theme,
        confirm,
    );
    let verbs = design::form_verbs(
        cancel.kind(design::Kind::Quiet),
        confirm.kind(design::Kind::Primary).busy(busy),
    );
    let mut parts =
        vec![caption(say!(model_stops_asking_this_account), theme, ladder).into_any_element()];
    parts.extend(problem(form, theme));
    parts.push(verbs.into_any_element());
    let title = match view.told(account) {
        Some(told) => say!(remove_told, told = words::title(told)),
        None => say!(remove_name, name = account.name),
    };
    framed("account-removing", title, parts, theme, ladder)
}

fn sheet(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let Some(form) = view.form.as_ref().map(Entity::get) else {
        return match ladder.touch {
            true => controls::menu_sheet(view, cx, theme, ladder),
            false => None,
        };
    };
    let body = match &form.asks {
        Asks::Add(draft) => adding(view, &form, draft, cx, theme, ladder),
        Asks::Rename(account, name, _) => renaming(view, &form, (account, name), cx, theme, ladder),
        Asks::Remove(account) => removing(view, &form, account, cx, theme, ladder),
    };
    let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss(cx));
    let id = "account-form";
    let label = say!(ai_account);
    let sheet = match &form.asks {
        Asks::Add(_) => design::changing_sheet(id, label, ladder, theme),
        Asks::Rename(..) | Asks::Remove(_) => design::sheet(id, label, ladder, theme),
    };
    Some(sheet.on_dismiss(dismiss).child(body).into_any_element())
}

/// The accounts, or what stands for them while there are none or they are still to be read.
fn accounts(view: &Models, cx: &mut Context<Models>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let held = match &*view.served.held {
        Loadable::Ready(held) | Loadable::Reloading(held, _) => &held.accounts,
        Loadable::Failed(refusal) => {
            let again = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.read_held(cx));
            let refusal = design::sentence(refusal);
            let line = design::refused("accounts", refusal, ladder, theme, again);
            return line.into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let words = say!(reading_ai_accounts);
            let accounts = design::coming("accounts-loading", words, ladder, theme).inset();
            let accounts = accounts.rows(design::Lead::Face, design::placeholder::PAGE);
            return accounts.build().into_any_element();
        }
    };
    let add = view.me.map(|_| {
        let open = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| {
            view.open_form(Asks::Add(Box::default()), cx);
        });
        let kind = match held.is_empty() {
            true => design::Kind::Primary,
            false => design::Kind::Outline,
        };
        let add = design::button("accounts-add", say!(add_account), ladder, theme, open).kind(kind);
        match ladder.touch & held.is_empty() {
            true => add.small().into_any_element(),
            false => add.into_any_element(),
        }
    });
    if held.is_empty() {
        return tanks::nobody(add, theme, ladder).into_any_element();
    }
    let first = tanks::first(held, add, theme, ladder);
    let is_measured = held.iter().any(|told| told.left.part.is_some());
    let tanks = is_measured.then(|| tanks::tanks(view, held, cx, theme, ladder));
    let rule = div().h(px(1.)).w_full().bg(theme.border);
    div()
        .flex()
        .flex_col()
        .gap(space::MD)
        .child(first)
        .children(tanks)
        .child(rule)
        .children(controls::controls(view, cx, theme, ladder))
        .child(rows::list(view, held, cx, theme, ladder))
        .into_any_element()
}

fn in_agents(view: &Models, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    if view.account_tab.ready() != Some(&true) {
        return None;
    }
    let path = view.tab_path()?;
    let link = view.agents.mint(&view.chain, &path)?;
    let open = design::open_button(
        "accounts-in-agents",
        say!(open_in_agents),
        link,
        ladder,
        theme,
    );
    Some(open.kind(design::Kind::Quiet).into_any_element())
}

/// The accounts in a pane of their own, which a link to them opens.
fn alone(
    view: &Models,
    nowhere: Option<AnyElement>,
    problem: Option<AnyElement>,
    accounts: Div,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let title = say!(ai_accounts);
    let open = in_agents(view, theme, ladder);
    let scroller = div()
        .id("models-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col();
    if ladder.touch {
        return design::page("models-page", title, Nav::Child, ladder, theme)
            .children(nowhere)
            .children(problem)
            .children(open)
            .child(scroller.child(accounts))
            .into_any_element();
    }
    let heading = div()
        .flex()
        .items_center()
        .justify_between()
        .pb(space::MD)
        .child(design::heading("models-title", title, 1, theme))
        .children(open);
    div()
        .size_full()
        .flex()
        .flex_col()
        .children(nowhere)
        .children(problem)
        .child(scroller.p(space::BLOCK).child(heading).child(accounts))
        .into_any_element()
}

pub(crate) fn render(view: &Models, window: &mut Window, cx: &mut Context<Models>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let Some(layout) = view.layout else {
        return div().id("models-unframed").w_full().into_any_element();
    };
    let problem = view.problem.as_ref();
    let problem = problem.or_else(|| view.refused_on_a_row_gone()).cloned();
    let problem = problem.map(|problem| {
        let line = div()
            .px(space::BLOCK)
            .py(space::SM)
            .text_color(theme.danger);
        let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss_problem(cx));
        let (id, words) = ("accounts-problem", problem.clone());
        design::goes_line(id, words, problem, line, ladder, &theme, dismiss).into_any_element()
    });
    let nowhere = view.nowhere.as_deref().map(|route| {
        let dismiss = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| {
            view.nowhere = None;
            cx.notify();
        });
        design::opens_nothing(route, ladder, &theme, dismiss).into_any_element()
    });
    let accounts = div()
        .id("models-column")
        .flex_none()
        .w_full()
        .max_w(WIDEST)
        .when(ladder.touch, |column| {
            column.px(space::BLOCK).py(space::BLOCK)
        })
        .child(accounts(view, cx, &theme, ladder));
    let root = div()
        .id("models")
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body);
    let is_a_tab = layout == FrameLayout::Flow;
    let root = match is_a_tab {
        true => root.children(nowhere).children(problem).child(accounts),
        false => {
            let accounts = div().child(accounts);
            let page = alone(view, nowhere, problem, accounts, &theme, ladder);
            root.h_full().child(page)
        }
    };
    let sheet = sheet(view, cx, &theme, ladder);
    let backs = sheet.is_some() && ladder.touch;
    let back = cx.listener(|view: &mut Models, _: &BackEvent, _, cx| view.dismiss(cx));
    let root = root
        .children(sheet)
        .child(view.told.tells("models-told", view.tells(), cx))
        .when_some(backs.then_some(back), |root, back| root.on_back(back));
    match ladder.touch {
        true => root.into_any_element(),
        false => controls::over(view, root.into_any_element(), is_a_tab, cx, &theme, ladder),
    }
}

//! Models drawn: one row an account, in fixed columns under a pointer and stacked under a finger:
//! its name and login, one standing word, its usage and its registrant's acts; moving and removing
//! sit in a menu, and the forms open as sheets. Both layouts take their words from `words`.
use view::accounts::Principal;
use view::design::{Ladder, Nav, space, width};
use view::prelude::*;
use view::{Div, Entity, FontWeight, Stateful};

use crate::accounts::{Adding, ModelNodes, Press};
use crate::form::{Asks, Form};
use crate::login::Shown;
use crate::words::Told;
use crate::{MENU, Models, Picked, RowMenu, key, login, registered, words};

const ABOUT: &str = "The model accounts agents run on, in the order calls use them. Agents see the same usage and limits as this page.";

const NAMED: &str =
    "Everyone on the network sees this name, so leave the login's address out of it.";

const UNNAMED: &str = "Everyone on the network sees this name, so leave the login's address out of it. Left empty, the account shows the key it was added under.";

const SIGN_IN: &str = "Open the sign-in page and sign in, then paste here the code it shows, or the address it ended on.";

const NO_NODE: &str = "No node runs model yet, so no account can be added.";

const REMOVES: &str = "Model stops asking this account.";

fn pressing(
    press: Press,
    cx: &mut Context<Models>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| view.press(press.clone(), cx))
}

fn caption(words: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.caption)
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

fn same_provider(one: &Told, next: &Told) -> bool {
    one.account.provider == next.account.provider
}

fn titled(view: &Models, provider: &str, name: &str) -> String {
    let named = |row: &&Told| row.account.provider == provider && row.account.name == name;
    let held = view.served.accounts().iter().find(named);
    held.map_or(name.to_owned(), words::title)
}

fn pick(id: impl Into<ElementId>, picked: bool, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::LG)
        .min_h(ladder.row)
        .px(space::LG)
        .border_1()
        .border_color(match picked {
            true => theme.foreground,
            false => theme.border,
        });
    design::pressed_row(row, ladder)
        .role(Role::Button)
        .aria_toggled(picked.into())
        .focusable()
}

fn choices(
    id: &'static str,
    label: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    picked: Option<usize>,
    options: impl IntoIterator<Item = (ElementId, SharedString)>,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    if !ladder.touch {
        return design::segmented(id, label, ladder, theme, picked, options, on_pick);
    }
    let options: Vec<_> = options.into_iter().collect();
    let active = picked.unwrap_or(0);
    let group = design::composite(id, Role::RadioGroup, label)
        .wrap()
        .active(active, options.len())
        .on_move(on_pick);
    let items = group.items();
    let rows: Vec<_> = options
        .into_iter()
        .enumerate()
        .map(|(index, (id, words))| {
            let row = pick(id, Some(index) == picked, theme, ladder)
                .justify_center()
                .child(div().min_w_0().child(words));
            items.item(index, row, Role::RadioButton)
        })
        .collect();
    group
        .build()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(rows)
}

fn identity(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(told);
    let slug = key(&account);
    let mine = view.me == Some(told.account.owner);
    let names_login = mine && told.account.kind == model_contract::Kind::Grant;
    let shown = view.login_of(&account).filter(|_| names_login);
    let who = match shown {
        Some(shown) => login::words(shown),
        None => words::added_by(told, view.me, view.owners.names()),
    };
    let line = std::iter::once(who).chain(words::key_name(told).map(str::to_owned));
    let colour = match shown {
        Some(Shown::Failed(_)) => theme.danger,
        _ => theme.muted,
    };
    let said = div()
        .id(SharedString::from(format!("account-login-{slug}")))
        .text_type(ladder.caption)
        .text_color(colour)
        .child(line.collect::<Vec<_>>().join(" · "));
    let said = match shown {
        Some(Shown::Asking) => design::spinner_after(said, login::ASKING, theme),
        _ => said,
    };
    let asks = names_login && matches!(shown, None | Some(Shown::Failed(_)));
    let ask = asks.then(|| {
        let asked = account.clone();
        let node = told.account.node.clone();
        let press = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.ask_login(asked.clone(), node.clone(), cx);
        });
        let id = SharedString::from(format!("account-email-{slug}"));
        design::button(id, "Show email", ladder, theme, press).kind(design::Kind::Quiet)
    });
    let title = words::title(told);
    let name = div().font_weight(FontWeight::MEDIUM).child(title);
    let login = div()
        .id(SharedString::from(format!("account-who-{slug}")))
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(said)
        .child(div().flex().children(ask));
    div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w_0()
        .child(name)
        .child(login)
}

fn state(told: &Told, theme: &Theme, ladder: &Ladder) -> Div {
    let standing = told.standing.clone();
    let slug = key(&registered(told));
    let id = SharedString::from(format!("account-state-{slug}"));
    let note = standing.note.map(|note| caption(note, theme, ladder));
    div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w_0()
        .child(design::status(id, standing.word, standing.tone, theme))
        .children(note)
}

fn usage(told: &Told, theme: &Theme, ladder: &Ladder) -> Div {
    let slug = key(&registered(told));
    let bars = told.bars.clone();
    let unknown = bars.is_empty().then(|| {
        div()
            .id(SharedString::from(format!("account-unread-{slug}")))
            .flex()
            .flex_col()
            .child("Usage unknown")
            .child(caption(told.unread.clone(), theme, ladder))
    });
    let meters = bars.into_iter().map(|bar| {
        let id = SharedString::from(format!("account-usage-{slug}-{}", bar.window));
        let meter = design::meter(id, bar.label, bar.reading, bar.share, ladder, theme);
        div()
            .flex_1()
            .min_w(design::rem(width::LABEL))
            .child(meter.note(bar.note))
    });
    let lines = told.read_at.clone();
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .min_w_0()
        .children(unknown)
        .child(div().flex().flex_wrap().gap(space::LG).children(meters))
        .children(lines.map(|line| caption(line, theme, ladder)))
}

fn sign_in_again(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let held = &told.account;
    let lapsed = matches!(
        held.state,
        model_contract::State::Lapsed(_) | model_contract::State::Failed(_)
    );
    let mine = view.me == Some(held.owner);
    let signs_in = lapsed && mine && held.kind == model_contract::Kind::Grant;
    let slug = key(&registered(told));
    signs_in.then(|| {
        let account = held.clone();
        let again = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.sign_in_again(account.clone(), cx);
        });
        design::button(
            SharedString::from(format!("account-again-{slug}")),
            "Sign in again",
            ladder,
            theme,
            again,
        )
        .kind(design::Kind::Outline)
        .into_any_element()
    })
}

fn actions(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(told);
    let slug = key(&account);
    let mine = view.me == Some(told.account.owner);
    let again = sign_in_again(view, told, cx, theme, ladder).filter(|_| !ladder.touch);
    let rename = (mine && !ladder.touch).then(|| {
        let renamed = account.clone();
        let press = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.start_rename(renamed.clone(), cx);
        });
        let id = SharedString::from(format!("account-rename-{slug}"));
        design::button(id, "Rename", ladder, theme, press).kind(design::Kind::Quiet)
    });
    let offers = !view.acts(told, ladder.touch).is_empty();
    let menu = offers.then(|| {
        let opened = account.clone();
        let open = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.open_menu(opened.clone(), cx);
        });
        let glyph = design::icon("ellipsis", ladder.icon);
        let button = design::icon_button(
            crate::more(&account),
            glyph,
            "More actions",
            ladder,
            theme,
            open,
        );
        let unplaced = |menu: &RowMenu| menu.account == account && menu.at.is_none();
        let waits = view.menu.as_ref().is_some_and(unplaced) && !ladder.touch;
        let placed = cx.listener(|view: &mut Models, bounds: &Bounds<Pixels>, window, cx| {
            view.place_menu(*bounds, window, cx);
        });
        let anchor = sensor("account-menu-anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed);
        let trigger = div().relative().child(button);
        trigger.children(waits.then_some(anchor))
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XS)
        .children(again)
        .children(rename)
        .children(menu)
}

fn row(
    view: &Models,
    told: &Told,
    place: usize,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let slug = key(&registered(told));
    let ordinal = div()
        .flex_none()
        .w(space::XL)
        .text_color(theme.muted)
        .child((place + 1).to_string());
    let identity = identity(view, told, cx, theme, ladder);
    let state = state(told, theme, ladder);
    let usage = usage(told, theme, ladder);
    let actions = actions(view, told, cx, theme, ladder);
    let again = sign_in_again(view, told, cx, theme, ladder)
        .filter(|_| ladder.touch)
        .map(|button| div().flex().flex_col().child(button));
    let frame = div()
        .id(SharedString::from(format!("account-{slug}")))
        .border_b_1()
        .border_color(theme.border);
    match ladder.touch {
        true => {
            let head = div()
                .flex()
                .items_start()
                .gap(space::SM)
                .child(ordinal)
                .child(identity.flex_1())
                .child(actions);
            frame
                .flex()
                .flex_col()
                .gap(space::SM)
                .p(space::BLOCK)
                .child(head)
                .child(state)
                .child(usage)
                .children(again)
        }
        false => frame
            .flex()
            .flex_wrap()
            .items_start()
            .gap(space::LG)
            .py(space::MD)
            .child(ordinal)
            .child(identity.flex_none().w(design::rem(width::SIDE)))
            .child(state.flex_none().w(design::rem(width::COLUMN)))
            .child(usage.flex_1().min_w(design::rem(width::SIDE)))
            .child(actions),
    }
}

fn list(view: &Models, cx: &mut Context<Models>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let message = |line: Stateful<Div>| line.p(space::BLOCK).into_any_element();
    let held = match &*view.served.held {
        Loadable::Ready(held) | Loadable::Reloading(held, _) => held,
        Loadable::Failed(refusal) => {
            let line = caption(design::sentence(refusal), theme, ladder);
            return message(line.id("accounts-refused"));
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return message(design::waiting("accounts-loading", "Reading", theme));
        }
    };
    if held.accounts.is_empty() {
        let line = caption("No model account yet.", theme, ladder);
        return message(line.id("accounts-empty"));
    }
    let mut body = div().flex().flex_col();
    for same in held.accounts.chunk_by(same_provider) {
        let provider = &same[0].account.provider;
        let id = SharedString::from(format!("accounts-of-{provider}"));
        let head = design::section_head(
            id,
            words::provider(provider, view.served.ways()),
            ladder,
            theme,
        );
        let count = design::plural(same.len() as u64, "account", "accounts");
        body = body.child(head.child(count));
        for (place, told) in same.iter().enumerate() {
            body = body.child(row(view, told, place, cx, theme, ladder));
        }
    }
    body.into_any_element()
}

fn popup(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Menu> {
    let menu = view.menu.as_ref()?;
    let at = menu.at?;
    let told = view.told(&menu.account)?;
    let moved = cx.processor(|view: &mut Models, index: usize, _, cx| view.move_in_menu(index, cx));
    let mut popup = design::menu(MENU, "Account actions", at, theme)
        .active(menu.active)
        .on_move(moved);
    for (slug, word, act, danger) in view.acts(told, ladder.touch) {
        let run = cx.listener(move |view: &mut Models, _: &ClickEvent, window, cx| {
            view.run(act, window, cx);
        });
        let item = design::menu_item(format!("{MENU}/{slug}"), word, ladder, theme, run);
        popup = popup.item(item.when(danger, |item| item.danger()));
    }
    Some(popup)
}

fn over(
    view: &Models,
    screen: AnyElement,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = popup(view, cx, theme, ladder);
    let close = cx.listener(|view: &mut Models, _: &(), window, cx| view.close_menu(window, cx));
    modal_overlay("account-menu-overlay", "Account actions", screen, menu)
        .on_dismiss(close)
        .into_any_element()
}

fn menu_sheet(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = view.menu.as_ref()?;
    let told = view.told(&menu.account)?;
    let title = words::title(told);
    let head = design::sheet_title("account-sheet-head", title, ladder, theme);
    let mut rows = div().flex().flex_col().pb(space::BLOCK).child(head);
    for (slug, word, act, danger) in view.acts(told, ladder.touch) {
        let run = cx.listener(move |view: &mut Models, _: &ClickEvent, window, cx| {
            view.run(act, window, cx);
        });
        let id = SharedString::from(format!("account-sheet-{slug}"));
        let row = design::sheet_row(id, word, ladder, theme, run);
        rows = rows.child(row.when(danger, |row| row.danger()));
    }
    let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss(cx));
    let sheet = design::sheet("account-sheet", "Account actions", ladder, theme);
    Some(sheet.on_dismiss(dismiss).child(rows).into_any_element())
}

fn problem(form: &Form, theme: &Theme) -> Option<AnyElement> {
    let problem = form.problem.clone()?;
    let line = div()
        .id("account-problem")
        .text_color(theme.danger)
        .child(problem);
    Some(line.into_any_element())
}

fn framed(
    id: &'static str,
    title: String,
    parts: Vec<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = div().flex().flex_col().gap(space::LG).children(parts);
    let frame = div().id(id).flex().flex_col();
    let head = SharedString::from(format!("{id}-head"));
    match ladder.touch {
        true => frame
            .child(design::sheet_title(head, title, ladder, theme))
            .child(body.p(design::SHEET_INSET))
            .into_any_element(),
        false => frame
            .gap(space::LG)
            .child(design::heading(head, title, 2, theme))
            .child(body)
            .into_any_element(),
    }
}

fn labelled(
    label: &'static str,
    control: AnyElement,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(caption(label, theme, ladder))
        .child(control)
        .into_any_element()
}

fn trigger(
    draft: &Adding,
    picked: Picked,
    label: &'static str,
    (shown, note): (String, Option<String>),
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = picker_id(picked);
    let opening = cx.listener(move |view: &mut Models, _: &(), window, cx| {
        view.toggle_picker(picked, window, cx);
    });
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
    let held = div()
        .relative()
        .child(control)
        .children(waits.then_some(anchor));
    labelled(label, held.into_any_element(), theme, ladder)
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
    let ways = choices(
        "account-way",
        "Sign in with",
        ladder,
        theme,
        at,
        options,
        pick,
    );
    Some(labelled(
        "Sign in with",
        ways.into_any_element(),
        theme,
        ladder,
    ))
}

fn node_choice(
    view: &Models,
    draft: &Adding,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let label = "Node that holds it";
    let placed = match &*view.served.model_nodes {
        Loadable::Ready(placed) | Loadable::Reloading(placed, _) => placed,
        Loadable::Failed(refusal) => {
            let line = caption(design::sentence(refusal), theme, ladder);
            let line = line.id("account-node-refused").into_any_element();
            return labelled(label, line, theme, ladder);
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let waiting = design::waiting("account-node-loading", "Reading", theme);
            return labelled(label, waiting.into_any_element(), theme, ladder);
        }
    };
    let Some(chosen) = draft.chosen_node(&view.served) else {
        let line = caption(NO_NODE, theme, ladder);
        let line = line.id("account-node-none").into_any_element();
        return labelled(label, line, theme, ladder);
    };
    let words = node_words(view, placed, &chosen);
    trigger(draft, Picked::Node, label, words, cx, theme, ladder)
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
        let same = served.ways().iter().filter(|way| way.provider == provider);
        let ways: Vec<&str> = same.map(|way| way.name.as_str()).collect();
        let pick = cx.listener(move |view: &mut Models, _: &(), window, cx| {
            view.pick(Press::Provider(place), window, cx);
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
        let pick = cx.listener(move |view: &mut Models, _: &(), window, cx| {
            view.pick(Press::Node(place), window, cx);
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
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let picking = draft.picking.as_ref()?;
    let over = picking.over?;
    let (label, placeholder, choices) = match picking.picked {
        Picked::Provider => (
            "Providers",
            "Search providers",
            provider_choices(view, draft, cx),
        ),
        Picked::Node => ("Nodes", "Search nodes", node_choices(view, draft, cx)),
    };
    let moved = cx.processor(|view: &mut Models, index: usize, _, cx| {
        view.move_in_picker(index, cx);
    });
    let closing =
        cx.listener(|view: &mut Models, _: &(), window, cx| view.close_picker(window, cx));
    let id = picker_id(picking.picked);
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
    let list = choices.into_iter().fold(list, design::PickerList::choice);
    Some(list.into_any_element())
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
    let mut parts = Vec::new();
    if draft.again.is_none() {
        let provider = offered.map_or_else(
            || "Reading".to_owned(),
            |offered| offered.provider_name.clone(),
        );
        let words = (provider, None);
        let picker = trigger(
            draft,
            Picked::Provider,
            "Provider",
            words,
            cx,
            theme,
            ladder,
        );
        parts.push(picker);
        parts.extend(ways(view, draft, cx, theme, ladder));
        let input = Input::new("account-label", &draft.label, "Name");
        let field = design::field(input, ladder, theme)
            .label("Name")
            .caption(NAMED);
        parts.push(field.into_any_element());
    }
    parts.push(node_choice(view, draft, cx, theme, ladder));
    if !offered.is_some_and(|offered| offered.plan) {
        let input = Input::new("account-key", &draft.key, "API key")
            .secure(true)
            .placeholder("sk-…");
        let field = design::field(input, ladder, theme).label("API key");
        parts.push(field.into_any_element());
    }
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let cancel = design::button("account-cancel", "Cancel", ladder, theme, cancel);
    let cancel = cancel.kind(design::Kind::Quiet);
    match &draft.login {
        Some(_) => {
            parts.push(caption(SIGN_IN, theme, ladder).into_any_element());
            let terms = offered.and_then(|offered| offered.terms.clone());
            parts.extend(terms.map(|terms| caption(terms, theme, ladder).into_any_element()));
            let open = design::button(
                "account-open",
                "Open the sign-in page",
                ladder,
                theme,
                pressing(Press::Open, cx),
            );
            parts.push(open.kind(design::Kind::Outline).into_any_element());
            let input = Input::new("account-pasted", &draft.pasted, "Code");
            let field = design::field(input, ladder, theme).label("Code");
            parts.push(field.into_any_element());
            parts.extend(problem(form, theme));
            let finish = pressing(Press::Finish, cx);
            let finish = design::button("account-finish", "Finish", ladder, theme, finish);
            let finish = finish.kind(design::Kind::Primary).busy(busy);
            parts.push(design::form_verbs(cancel, finish).into_any_element());
        }
        None => {
            parts.extend(problem(form, theme));
            let add = pressing(Press::Add, cx);
            let add = design::button("account-add", "Continue", ladder, theme, add);
            let add = add.kind(design::Kind::Primary).busy(busy);
            parts.push(design::form_verbs(cancel, add).into_any_element());
        }
    }
    let title = match &draft.again {
        Some(again) => format!(
            "Sign in again: {}",
            titled(view, &again.provider, &again.name)
        ),
        None => "Add a model account".to_owned(),
    };
    parts.extend(picker_list(view, draft, cx, theme, ladder));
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
    let cancel = design::button("account-rename-cancel", "Cancel", ladder, theme, cancel);
    let save = design::button("account-rename-save", "Save", ladder, theme, save);
    let verbs = design::form_verbs(
        cancel.kind(design::Kind::Quiet),
        save.kind(design::Kind::Primary).busy(busy),
    );
    let input = Input::new("account-rename-name", name, "Name");
    let field = design::field(input, ladder, theme)
        .label("Name")
        .caption(UNNAMED);
    let mut parts = vec![field.into_any_element()];
    parts.extend(problem(form, theme));
    parts.push(verbs.into_any_element());
    let title = match view.told(account) {
        Some(told) => format!("Rename {}", words::title(told)),
        None => "Rename the account".to_owned(),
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
    let cancel = design::button("account-remove-cancel", "Cancel", ladder, theme, cancel);
    let confirm = design::button("account-remove-confirm", "Remove", ladder, theme, confirm);
    let verbs = design::form_verbs(
        cancel.kind(design::Kind::Quiet),
        confirm.kind(design::Kind::Primary).busy(busy),
    );
    let mut parts = vec![caption(REMOVES, theme, ladder).into_any_element()];
    parts.extend(problem(form, theme));
    parts.push(verbs.into_any_element());
    let title = match view.told(account) {
        Some(told) => format!("Remove {}?", words::title(told)),
        None => format!("Remove {}?", account.name),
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
            true => menu_sheet(view, cx, theme, ladder),
            false => None,
        };
    };
    let body = match &form.asks {
        Asks::Add(draft) => adding(view, &form, draft, cx, theme, ladder),
        Asks::Rename(account, name) => renaming(view, &form, (account, name), cx, theme, ladder),
        Asks::Remove(account) => removing(view, &form, account, cx, theme, ladder),
    };
    let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss(cx));
    let sheet = design::sheet("account-form", "Model account", ladder, theme);
    Some(sheet.on_dismiss(dismiss).child(body).into_any_element())
}

pub(crate) fn render(view: &Models, window: &mut Window, cx: &mut Context<Models>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::ladder(window.touch());
    let add = view.me.map(|_| {
        let add = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| {
            view.open_form(Asks::Add(Box::default()), cx);
        });
        design::button("accounts-add", "Add an account…", ladder, &theme, add)
            .kind(design::Kind::Outline)
    });
    let problem = view.problem.clone().map(|problem| {
        div()
            .id("accounts-problem")
            .text_color(theme.danger)
            .when(ladder.touch, |line| line.px(space::BLOCK))
            .child(problem)
    });
    let about = caption(ABOUT, &theme, ladder);
    let list = list(view, cx, &theme, ladder);
    let page = match ladder.touch {
        true => {
            let intro = div()
                .id("models-intro")
                .flex()
                .flex_col()
                .gap(space::SM)
                .p(space::BLOCK)
                .child(about)
                .children(add);
            let scroller = div()
                .id("models-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .pb(space::BLOCK)
                .child(intro)
                .children(problem)
                .child(list);
            design::page("models-page", "Models", Nav::Child, ladder, &theme)
                .child(scroller)
                .into_any_element()
        }
        false => {
            let words = div()
                .flex_1()
                .min_w(design::rem(width::SIDE))
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(design::heading("models-title", "Models", 1, &theme))
                .child(about);
            let head = div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(space::LG)
                .child(words)
                .children(add);
            div()
                .id("models-scroll")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(space::SM)
                .p(space::BLOCK)
                .child(head)
                .children(problem)
                .child(list)
                .into_any_element()
        }
    };
    let sheet = sheet(view, cx, &theme, ladder);
    let backs = sheet.is_some() && ladder.touch;
    let back = cx.listener(|view: &mut Models, _: &BackEvent, _, cx| view.dismiss(cx));
    let root = div()
        .id("models")
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(page)
        .children(sheet)
        .when_some(backs.then_some(back), |root, back| root.on_back(back));
    match ladder.touch {
        true => root.into_any_element(),
        false => over(view, root.into_any_element(), cx, &theme, ladder),
    }
}

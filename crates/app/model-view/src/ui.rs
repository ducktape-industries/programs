//! Models drawn: one row an account, in fixed columns under a pointer and stacked under a finger:
//! its name and login, one standing word, its usage and its registrant's acts; moving and removing
//! sit in a menu, and the forms open as sheets. Both layouts take their words from `words`.
use model::AccountStatus;
use view::design::{Ladder, Nav, space, width};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::accounts::{Kind, Press};
use crate::login::Shown;
use crate::{MENU, Models, Renaming, RowMenu, key, login, registered, words};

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
    cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
        view.press_account(press.clone(), cx)
    })
}

fn caption(words: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(words.into())
}

fn node_words(node: &[u8], here: Option<&[u8]>) -> String {
    let short = words::short(node);
    match here == Some(node) {
        true => format!("{short} · this app's node"),
        false => short,
    }
}

fn same_provider(one: &AccountStatus, next: &AccountStatus) -> bool {
    one.account.provider == next.account.provider
}

fn titled(view: &Models, provider: &str, name: &str) -> String {
    let named = |row: &&AccountStatus| row.account.provider == provider && row.account.name == name;
    let held = view.held().iter().find(named);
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
    design::pressed(row, ladder)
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
    let on_pick = std::rc::Rc::new(on_pick);
    let active = picked.unwrap_or(0);
    let rows: Vec<_> = options
        .into_iter()
        .enumerate()
        .map(|(index, (id, words))| {
            let select = on_pick.clone();
            let row = pick(id, Some(index) == picked, theme, ladder)
                .justify_center()
                .child(div().min_w_0().child(words))
                .on_click(move |_, window, app| select(index, window, app));
            design::item(row, Role::RadioButton, index == active)
        })
        .collect();
    design::composite(id, Role::RadioGroup, label)
        .wrap()
        .active(active, rows.len())
        .on_move(move |index, window, app| on_pick(index, window, app))
        .build()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(rows)
}

fn identity(
    view: &Models,
    status: &AccountStatus,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(status);
    let slug = key(&account);
    let mine = view.me == Some(status.account.owner);
    let names_login = mine && status.account.kind == model::Kind::Grant;
    let shown = view.login_of(&account).filter(|_| names_login);
    let who = match shown {
        Some(shown) => login::words(shown),
        None => words::added_by(status, view.me, &view.names),
    };
    let line = std::iter::once(who).chain(words::key_name(status).map(str::to_owned));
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
        Some(Shown::Asking) => design::in_progress_after(said, login::ASKING, theme),
        _ => said,
    };
    let asks = names_login && matches!(shown, None | Some(Shown::Failed(_)));
    let ask = asks.then(|| {
        let asked = account.clone();
        let node = status.account.node.clone();
        let press = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.ask_login(asked.clone(), node.clone(), cx);
        });
        let id = SharedString::from(format!("account-email-{slug}"));
        design::button(id, "Show email", ladder, theme, press).kind(design::Kind::Quiet)
    });
    let title = words::title(status);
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

fn state(
    status: &AccountStatus,
    limit: Option<&model::Limit>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let standing = words::standing(status, limit);
    let slug = key(&registered(status));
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

fn usage(status: &AccountStatus, theme: &Theme, ladder: &Ladder) -> Div {
    let slug = key(&registered(status));
    let bars = words::bars(status);
    let unknown = bars.is_empty().then(|| {
        div()
            .id(SharedString::from(format!("account-unread-{slug}")))
            .flex()
            .flex_col()
            .child("Usage unknown")
            .child(caption(words::unread(status), theme, ladder))
    });
    let meters = bars.into_iter().map(|bar| {
        let id = SharedString::from(format!("account-usage-{slug}-{}", bar.window));
        let meter = design::meter(id, bar.label, bar.reading, bar.share, ladder, theme);
        div()
            .flex_1()
            .min_w(design::rem(width::LABEL))
            .child(meter.note(bar.note))
    });
    let lines = words::read_at(status);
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
    status: &AccountStatus,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let held = &status.account;
    let lapsed = matches!(
        held.state,
        model::State::Lapsed(_) | model::State::Failed(_)
    );
    let mine = view.me == Some(held.owner);
    let signs_in = lapsed && mine && held.kind == model::Kind::Grant;
    let slug = key(&registered(status));
    signs_in.then(|| {
        design::button(
            SharedString::from(format!("account-again-{slug}")),
            "Sign in again",
            ladder,
            theme,
            pressing(Press::Again(held.clone()), cx),
        )
        .kind(design::Kind::Outline)
        .into_any_element()
    })
}

fn actions(
    view: &Models,
    status: &AccountStatus,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(status);
    let slug = key(&account);
    let mine = view.me == Some(status.account.owner);
    let again = sign_in_again(view, status, cx, theme, ladder).filter(|_| !ladder.touch);
    let rename = (mine && !ladder.touch).then(|| {
        let renamed = account.clone();
        let press = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.start_rename(renamed.clone(), cx);
        });
        let id = SharedString::from(format!("account-rename-{slug}"));
        design::button(id, "Rename", ladder, theme, press).kind(design::Kind::Quiet)
    });
    let offers = !view.acts(status, ladder.touch).is_empty();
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
    status: &AccountStatus,
    limit: Option<&model::Limit>,
    place: usize,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let slug = key(&registered(status));
    let ordinal = div()
        .flex_none()
        .w(space::XL)
        .text_color(theme.muted)
        .child((place + 1).to_string());
    let identity = identity(view, status, cx, theme, ladder);
    let state = state(status, limit, theme, ladder);
    let usage = usage(status, theme, ladder);
    let actions = actions(view, status, cx, theme, ladder);
    let again = sign_in_again(view, status, cx, theme, ladder)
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
    let held = match &*view.accounts.held {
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
        let head = design::section_head(id, words::provider(provider), ladder, theme);
        let count = design::plural(same.len() as u64, "account", "accounts");
        body = body.child(head.child(count));
        for (place, status) in same.iter().enumerate() {
            let account = &status.account;
            let named = (account.provider.clone(), account.name.clone());
            let limit = held.limits.get(&named);
            body = body.child(row(view, status, limit, place, cx, theme, ladder));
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
    let status = view.status(&menu.account)?;
    let moved = cx.processor(|view: &mut Models, index: usize, _, cx| view.move_in_menu(index, cx));
    let mut popup = design::menu(MENU, "Account actions", at, theme)
        .active(menu.active)
        .on_move(moved);
    for (slug, word, act, danger) in view.acts(status, ladder.touch) {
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
    let status = view.status(&menu.account)?;
    let title = words::title(status);
    let head = design::sheet_title("account-sheet-head", title, ladder, theme);
    let mut rows = div().flex().flex_col().pb(space::BLOCK).child(head);
    for (slug, word, act, danger) in view.acts(status, ladder.touch) {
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

fn problem(view: &Models, theme: &Theme) -> Option<AnyElement> {
    let problem = view.accounts.problem.clone()?;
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

fn kinds(view: &Models, cx: &mut Context<Models>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let draft = &view.accounts;
    let at = Kind::ALL.iter().position(|kind| *kind == draft.kind);
    let options = Kind::ALL.iter().enumerate().map(|(place, kind)| {
        (
            ElementId::Name(format!("account-kind-{place}").into()),
            SharedString::from(kind.label()),
        )
    });
    let pick = cx.processor(|view: &mut Models, place: usize, _, cx| {
        view.press_account(Press::Kind(place), cx);
    });
    let kinds = choices("account-kind", "Kind", ladder, theme, at, options, pick);
    kinds.into_any_element()
}

fn node_choice(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let draft = &view.accounts;
    let placed = match &draft.model_nodes {
        Loadable::Ready(placed) | Loadable::Reloading(placed, _) => placed,
        Loadable::Failed(refusal) => {
            let line = caption(design::sentence(refusal), theme, ladder);
            return line.id("account-node-refused").into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return design::waiting("account-node-loading", "Reading", theme).into_any_element();
        }
    };
    if placed.nodes.is_empty() {
        let line = caption(NO_NODE, theme, ladder);
        return line.id("account-node-none").into_any_element();
    }
    let here = placed.here.clone();
    let chosen = draft.chosen();
    let nodes = placed.nodes.iter();
    let at = nodes.clone().position(|node| Some(node) == chosen.as_ref());
    let options = nodes.enumerate().map(|(place, node)| {
        (
            ElementId::Name(format!("account-node-{place}").into()),
            SharedString::from(node_words(node, here.as_deref())),
        )
    });
    let pick = cx.processor(|view: &mut Models, place: usize, _, cx| {
        view.press_account(Press::Node(place), cx);
    });
    let choice = choices(
        "account-node",
        "Node that holds it",
        ladder,
        theme,
        at,
        options,
        pick,
    );
    choice.into_any_element()
}

fn adding(view: &Models, cx: &mut Context<Models>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let draft = &view.accounts;
    let busy = draft.sending.is_some();
    let mut parts = Vec::new();
    if draft.again.is_none() {
        parts.push(kinds(view, cx, theme, ladder));
        let input = Input::new("account-label", &draft.label, "Name");
        let field = design::field(input, ladder, theme)
            .label("Name")
            .caption(NAMED);
        parts.push(field.into_any_element());
    }
    let node = node_choice(view, cx, theme, ladder);
    parts.push(labelled("Node that holds it", node, theme, ladder));
    if draft.kind.plan().is_none() {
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
            parts.extend(problem(view, theme));
            let finish = pressing(Press::Finish, cx);
            let finish = design::button("account-finish", "Finish", ladder, theme, finish);
            let finish = finish.kind(design::Kind::Primary).busy(busy);
            parts.push(design::form_verbs(cancel, finish).into_any_element());
        }
        None => {
            parts.extend(problem(view, theme));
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
    framed("account-adding", title, parts, theme, ladder)
}

fn renaming(
    view: &Models,
    renaming: &Renaming,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let save = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.rename(cx));
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let busy = view.accounts.sending.is_some();
    let cancel = design::button("account-rename-cancel", "Cancel", ladder, theme, cancel);
    let save = design::button("account-rename-save", "Save", ladder, theme, save);
    let verbs = design::form_verbs(
        cancel.kind(design::Kind::Quiet),
        save.kind(design::Kind::Primary).busy(busy),
    );
    let input = Input::new("account-rename-name", &renaming.name, "Name");
    let field = design::field(input, ladder, theme)
        .label("Name")
        .caption(UNNAMED);
    let mut parts = vec![field.into_any_element()];
    parts.extend(problem(view, theme));
    parts.push(verbs.into_any_element());
    let title = match view.status(&renaming.account) {
        Some(status) => format!("Rename {}", words::title(status)),
        None => "Rename the account".to_owned(),
    };
    framed("account-renaming", title, parts, theme, ladder)
}

fn removing(
    view: &Models,
    account: &model::Registered,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let confirm = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.remove(cx));
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let busy = view.accounts.sending.is_some();
    let cancel = design::button("account-remove-cancel", "Cancel", ladder, theme, cancel);
    let confirm = design::button("account-remove-confirm", "Remove", ladder, theme, confirm);
    let verbs = design::form_verbs(
        cancel.kind(design::Kind::Quiet),
        confirm.kind(design::Kind::Primary).busy(busy),
    );
    let mut parts = vec![caption(REMOVES, theme, ladder).into_any_element()];
    parts.extend(problem(view, theme));
    parts.push(verbs.into_any_element());
    let title = match view.status(account) {
        Some(status) => format!("Remove {}?", words::title(status)),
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
    let body = match (&view.removing, &view.renaming, view.accounts.shown) {
        (Some(account), ..) => removing(view, account, cx, theme, ladder),
        (None, Some(asked), _) => renaming(view, asked, cx, theme, ladder),
        (None, None, true) => adding(view, cx, theme, ladder),
        (None, None, false) => {
            return match ladder.touch {
                true => menu_sheet(view, cx, theme, ladder),
                false => None,
            };
        }
    };
    let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss(cx));
    let sheet = design::sheet("account-form", "Model account", ladder, theme);
    Some(sheet.on_dismiss(dismiss).child(body).into_any_element())
}

pub(crate) fn render(view: &Models, window: &mut Window, cx: &mut Context<Models>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::ladder(window.touch());
    let add = view.me.map(|_| {
        let add = pressing(Press::Toggle, cx);
        design::button("accounts-add", "Add an account…", ladder, &theme, add)
            .kind(design::Kind::Outline)
    });
    let uncovered = view.accounts.problem.clone().filter(|_| !view.covered());
    let problem = uncovered.map(|problem| {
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

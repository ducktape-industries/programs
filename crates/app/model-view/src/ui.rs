//! Models drawn: one row an account, in fixed columns under a pointer and stacked under a finger:
//! its name and login, one standing word, its usage and its registrant's acts; moving and removing
//! sit in a menu, and the forms open as sheets. Both layouts take their words from `words`.
use view::accounts::Principal;
use view::design::{Ladder, Nav, space, width};
use view::prelude::*;
use view::{Div, Entity, FontWeight, Stateful};

use crate::accounts::{Adding, ModelNodes, Needed, Press, Problem};
use crate::form::{Asks, Form};
use crate::login::Shown;
use crate::words::Told;
use crate::{MENU, Models, Picked, RowMenu, key, login, registered, words};

const ABOUT: &str = "The model accounts agents run on, in the order calls use them. Agents see the same usage and limits as this page.";

const NAMED: &str =
    "Everyone on the network sees this name, so leave the login's address out of it.";

const UNNAMED: &str = "Everyone on the network sees this name, so leave the login's address out of it. Left empty, the account shows the key it was added under.";

pub(crate) const SIGN_IN: &str = "Open the sign-in page and sign in, then paste here the code it shows, or the address it ended on.";

pub(crate) const OPENING: &str = "The node is opening the sign-in page. The first time, it fetches the provider's program too, which can take a minute. Cancel ends the wait.";

const ANSWERING: &str = "Waiting for the node that holds this account to answer.";

const NO_NODE: &str = "An account is held by a node that runs Model, and none does yet. A node's owner turns it on in Nodes.";

const HANDED: &str = "Agents hand work to this account. It is never an agent's own model.";

const READING: &str = "Reading the model accounts";
const READING_NODES: &str = "Reading the nodes that run Model";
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

fn identity(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(told);
    let slug = key(&account);
    let mine = view.is_mine(told);
    let answers_turns = !view.served.is_handed(&account.provider);
    let names_login = mine && answers_turns && told.account.kind == model_contract::Kind::Grant;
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
        Some(Shown::Asking) => design::spinner_after(said, theme),
        _ => said,
    };
    let asks = names_login && matches!(shown, None | Some(Shown::Failed(_)));
    let ask = asks.then(|| {
        let asked = account.clone();
        let press = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.ask_login(asked.clone(), cx);
        });
        let id = SharedString::from(format!("account-email-{slug}"));
        design::button(id, "Show email", ladder, theme, press)
            .named(format!("Show email, {}", words::title(told)))
            .kind(design::Kind::Quiet)
            .flush()
    });
    let title = words::title(told);
    let name = div().font_weight(FontWeight::MEDIUM).child(title);
    let on_row = view.on_row(&account).map(|row| {
        let line = div()
            .id(SharedString::from(format!("account-said-{slug}")))
            .text_type(ladder.caption);
        match &row.refused {
            Some(why) => line.text_color(theme.danger).child(why.clone()),
            None => design::spinner_after(line.text_color(theme.muted).child("Sending"), theme),
        }
    });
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
        .children(on_row)
}

fn state(view: &Models, told: &Told, theme: &Theme, ladder: &Ladder) -> Div {
    let standing = told.standing.clone();
    let slug = key(&registered(told));
    let id = SharedString::from(format!("account-state-{slug}"));
    let note = standing.note.map(|note| caption(note, theme, ladder));
    let is_anothers_to_mend = words::is_out_of_use(told) && !view.is_mine(told);
    let mended_by = words::mended_by(told, view.owners.names());
    let mended_by = mended_by.filter(|_| is_anothers_to_mend);
    let mended_by = mended_by.map(|who| caption(who, theme, ladder));
    div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w_0()
        .child(design::status(id, standing.word, standing.tone, theme))
        .children(note)
        .children(mended_by)
}

fn usage(
    view: &Models,
    told: &Told,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let account = registered(told);
    let slug = key(&account);
    let bars = told.bars.clone();
    let asks_again = told.is_read_again_by_asking && view.me.is_some();
    let again = asks_again.then(|| {
        let again = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.ask_usage(account.clone(), cx);
        });
        let id = SharedString::from(format!("account-reread-{slug}"));
        design::button(id, "Read again", ladder, theme, again)
            .named(format!("Read the usage again, {}", words::title(told)))
            .kind(design::Kind::Quiet)
            .flush()
    });
    let unknown = bars.is_empty().then(|| {
        div()
            .id(SharedString::from(format!("account-unread-{slug}")))
            .flex()
            .flex_col()
            .child("Usage unknown")
            .child(caption(told.unread.clone(), theme, ladder))
            .child(div().flex().children(again))
    });
    let meters = bars.into_iter().map(|bar| {
        let id = SharedString::from(format!("account-usage-{slug}-{}", bar.window));
        let meter = design::meter(id, bar.label, bar.reading, bar.share, ladder, theme);
        div()
            .flex_1()
            .flex_basis(design::rem(width::LABEL))
            .min_w_0()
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
    let is_mine_to_mend = words::is_out_of_use(told) && view.is_mine(told);
    let slug = key(&registered(told));
    let word = match held.kind {
        model_contract::Kind::Grant => "Sign in again",
        model_contract::Kind::Key => "Enter a new key",
        model_contract::Kind::None => return None,
    };
    is_mine_to_mend.then(|| {
        let account = held.clone();
        let again = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.sign_in_again(account.clone(), cx);
        });
        design::button(
            SharedString::from(format!("account-again-{slug}")),
            word,
            ladder,
            theme,
            again,
        )
        .named(format!("{word}, {}", words::title(told)))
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
    let mine = view.is_mine(told);
    let again = sign_in_again(view, told, cx, theme, ladder).filter(|_| !ladder.touch);
    let rename = (mine && !ladder.touch).then(|| {
        let renamed = account.clone();
        let press = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
            view.start_rename(renamed.clone(), cx);
        });
        let id = SharedString::from(format!("account-rename-{slug}"));
        design::button(id, "Rename", ladder, theme, press)
            .named(format!("Rename {}", words::title(told)))
            .kind(design::Kind::Quiet)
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
            format!("More actions, {}", words::title(told)),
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
    (place, of): (usize, usize),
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
    let state = state(view, told, theme, ladder);
    let usage = usage(view, told, cx, theme, ladder);
    let actions = actions(view, told, cx, theme, ladder);
    let again = sign_in_again(view, told, cx, theme, ladder)
        .filter(|_| ladder.touch)
        .map(|button| div().flex().flex_col().child(button));
    let frame = div()
        .id(SharedString::from(format!("account-{slug}")))
        .role(Role::Group)
        .aria_label(format!("{}, {} of {of}", words::title(told), place + 1))
        .border_b_1()
        .border_color(theme.border);
    match ladder.touch {
        true => {
            let head = design::wraps(div().flex().gap(space::SM), ladder)
                .items_start()
                .child(ordinal)
                .child(design::beside(identity))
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
            .child(
                identity
                    .flex_none()
                    .w(design::rem(width::SIDE))
                    .max_w_full(),
            )
            .child(state.flex_none().w(design::rem(width::COLUMN)))
            .child(
                usage
                    .flex_1()
                    .flex_basis(design::rem(width::SIDE))
                    .min_w_0(),
            )
            .child(actions.ml_auto()),
    }
}

fn list(view: &Models, cx: &mut Context<Models>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let message = |line: Stateful<Div>| {
        let line = line.py(space::BLOCK);
        line.when(ladder.touch, |line| line.px(space::BLOCK))
            .into_any_element()
    };
    let held = match &*view.served.held {
        Loadable::Ready(held) | Loadable::Reloading(held, _) => held,
        Loadable::Failed(refusal) => {
            let again = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.read_held(cx));
            let refusal = design::sentence(refusal);
            let line = design::refused("accounts", refusal, ladder, theme, again);
            return line.into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let accounts = design::coming("accounts-loading", READING, ladder, theme);
            let accounts = match ladder.touch {
                true => accounts,
                false => accounts.inset(),
            };
            let accounts = accounts.rows(design::Lead::Icon, design::placeholder::PAGE);
            return accounts.build().into_any_element();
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
        body = body.child(head.child(count).when(!ladder.touch, |head| head.px_0()));
        if view.served.is_handed(provider) {
            let line = caption(HANDED, theme, ladder).pb(space::SM);
            body = body.child(line.when(ladder.touch, |line| line.px(space::BLOCK)));
        }
        for (place, told) in same.iter().enumerate() {
            body = body.child(row(view, told, (place, same.len()), cx, theme, ladder));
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

fn problem(view: &Models, form: &Form, theme: &Theme) -> Option<AnyElement> {
    let problem = form.refused(&view.served)?;
    let line = div()
        .id("account-problem")
        .text_color(theme.danger)
        .child(problem);
    Some(line.into_any_element())
}

fn missed(form: &Form, needed: Needed, typed: &TextField) -> Option<String> {
    let problem = form.problem.as_ref()?;
    let is_missed = (*problem == Problem::Empty(needed)) & typed.text().trim().is_empty();
    is_missed.then(|| problem.words().to_owned())
}

/// What the form waits for while a node works on it, for as long as it takes.
fn awaited(view: &Models, draft: &Adding) -> Option<&'static str> {
    let served = &view.served;
    if !draft.waits_for_its_node(served) {
        return None;
    }
    let offered = draft.offered(served);
    let runs_its_program = offered.is_some_and(|offered| served.is_handed(&offered.provider));
    Some(match runs_its_program && draft.page(served).is_none() {
        true => OPENING,
        false => ANSWERING,
    })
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
    let ways = design::segmented(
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
) -> Option<AnyElement> {
    let label = "Node that holds it";
    let placed = view.served.model_nodes.ready()?;
    let chosen = draft.chosen_node(&view.served)?;
    let words = node_words(view, placed, &chosen);
    if draft.nodes(&view.served).len() > 1 {
        let picker = trigger((view, draft), Picked::Node, label, words, cx, theme, ladder);
        return Some(picker);
    }
    let (named, note) = words;
    let note = note.map(|note| caption(note, theme, ladder));
    let only = div().id("account-node-only").flex().flex_col().child(named);
    let only = only.children(note).into_any_element();
    Some(labelled(label, only, theme, ladder))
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
            let reading = design::reading("account-node-loading", READING_NODES, theme);
            Some(reading.into_any_element())
        }
        Loadable::Ready(_) | Loadable::Reloading(..) => view.served.runs_nowhere().then(|| {
            let line = caption(NO_NODE, theme, ladder).id("account-node-none");
            line.into_any_element()
        }),
    }
}

fn open_nodes(view: &Models, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let link = ducklink::mint(&view.chain, halo_contract::PROGRAM, &[])?;
    let open = design::open_button("account-open-nodes", "Open Nodes", link, ladder, theme);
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
    let nodes = draft.nodes(&view.served).into_iter().enumerate();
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
            "Providers",
            "Search providers",
            provider_choices(view, draft, cx),
        ),
        Picked::Node => ("Nodes", "Search nodes", node_choices(view, draft, cx)),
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

fn adding(
    view: &Models,
    form: &Form,
    draft: &Adding,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let busy = form.is_busy(&view.served);
    let offered = draft.offered(&view.served);
    let title = match &draft.again {
        Some(again) => {
            let named = titled(view, &again.provider, &again.name);
            match offered.is_some_and(|offered| offered.plan) {
                true => format!("Sign in again: {named}"),
                false => format!("New key: {named}"),
            }
        }
        None => "Add a model account".to_owned(),
    };
    let cancel = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| view.dismiss(cx));
    let cancel = design::button("account-cancel", "Cancel", ladder, theme, cancel);
    let cancel = cancel.kind(design::Kind::Quiet);
    let instead = no_node_yet(view, cx, theme, ladder).filter(|_| draft.sign_in.is_none());
    if let Some(instead) = instead {
        let has_none = view.served.model_nodes.ready().is_some();
        let open = open_nodes(view, theme, ladder).filter(|_| has_none);
        let verbs = div().flex().flex_wrap().justify_end().gap(space::SM);
        let verbs = verbs.child(cancel).children(open);
        let parts = vec![instead, verbs.into_any_element()];
        return framed("account-adding", title, parts, theme, ladder);
    }
    let mut parts = Vec::new();
    let terms = offered.and_then(|offered| offered.terms.clone());
    let terms = terms.map(|terms| caption(terms, theme, ladder).into_any_element());
    if draft.again.is_none() {
        let provider = offered.map(|offered| offered.provider_name.clone());
        let words = (provider.unwrap_or_default(), None);
        let picker = trigger(
            (view, draft),
            Picked::Provider,
            "Provider",
            words,
            cx,
            theme,
            ladder,
        );
        parts.push(picker);
        parts.extend(ways(view, draft, cx, theme, ladder));
        parts.extend(terms);
        let input = Input::new("account-label", &draft.label, "Name");
        let field = design::field(input, ladder, theme)
            .label("Name")
            .caption(NAMED)
            .when_some(
                missed(form, Needed::Name, &draft.label),
                design::Field::problem,
            );
        parts.push(field.into_any_element());
    } else {
        parts.extend(terms);
    }
    parts.extend(node_choice(view, draft, cx, theme, ladder));
    if !offered.is_some_and(|offered| offered.plan) {
        let input = Input::new("account-key", &draft.key, "API key").secure(true);
        let field = design::field(input, ladder, theme)
            .label("API key")
            .when_some(
                missed(form, Needed::Key, &draft.key),
                design::Field::problem,
            );
        parts.push(field.into_any_element());
    }
    let awaited = awaited(view, draft);
    let awaited = awaited.map(|words| caption(words, theme, ladder).into_any_element());
    match draft.page(&view.served) {
        Some(opening) => {
            parts.push(caption(SIGN_IN, theme, ladder).into_any_element());
            let open = design::button(
                "account-open",
                "Open the sign-in page",
                ladder,
                theme,
                pressing(Press::Open, cx),
            );
            parts.push(open.kind(design::Kind::Outline).into_any_element());
            let address = opening.url.clone();
            let page = address.split('?').next().unwrap_or_default().to_owned();
            let what = "the address of the sign-in page";
            let address = design::value_to_copy("account-page", what, address, ladder, theme);
            let address = address
                .shown(page)
                .copies(&view.answers, |view| &mut view.answers, cx);
            parts.push(address.into_any_element());
            let input = Input::new("account-pasted", &draft.pasted, "Code");
            let field = design::field(input, ladder, theme).label("Code").when_some(
                missed(form, Needed::Code, &draft.pasted),
                design::Field::problem,
            );
            parts.push(field.into_any_element());
            parts.extend(problem(view, form, theme));
            parts.extend(awaited);
            let finish = pressing(Press::Finish, cx);
            let finish = design::button("account-finish", "Finish", ladder, theme, finish);
            let finish = finish.kind(design::Kind::Primary).busy(busy);
            parts.push(design::form_verbs(cancel, finish).into_any_element());
        }
        None => {
            parts.extend(problem(view, form, theme));
            parts.extend(awaited);
            let add = pressing(Press::Add, cx);
            let goes_on = offered.is_some_and(|offered| offered.plan);
            let word = match (goes_on, &draft.again) {
                (true, _) => "Continue",
                (false, None) => "Add",
                (false, Some(_)) => "Save",
            };
            let add = design::button("account-add", word, ladder, theme, add);
            let add = add.kind(design::Kind::Primary).busy(busy);
            parts.push(design::form_verbs(cancel, add).into_any_element());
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
    parts.extend(problem(view, form, theme));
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
    parts.extend(problem(view, form, theme));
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
        Asks::Rename(account, name, _) => renaming(view, &form, (account, name), cx, theme, ladder),
        Asks::Remove(account) => removing(view, &form, account, cx, theme, ladder),
    };
    let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss(cx));
    let sheet = design::sheet("account-form", "Model account", ladder, theme);
    Some(sheet.on_dismiss(dismiss).child(body).into_any_element())
}

pub(crate) fn render(view: &Models, window: &mut Window, cx: &mut Context<Models>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let add = view.me.map(|_| {
        let add = cx.listener(|view: &mut Models, _: &ClickEvent, _, cx| {
            view.open_form(Asks::Add(Box::default()), cx);
        });
        design::button("accounts-add", "Add an account…", ladder, &theme, add)
            .kind(design::Kind::Outline)
    });
    let problem = view.problem.as_ref();
    let problem = problem.or_else(|| view.refused_on_a_row_gone()).cloned();
    let problem = problem.map(|problem| {
        let line = div()
            .px(space::BLOCK)
            .py(space::SM)
            .text_color(theme.danger);
        let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss_problem(cx));
        let (id, words) = ("accounts-problem", problem.clone());
        design::goes_line(id, words, problem, line, ladder, &theme, dismiss)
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
                .child(list);
            design::page("models-page", "Models", Nav::Child, ladder, &theme)
                .children(problem)
                .child(scroller)
                .into_any_element()
        }
        false => {
            let words = div()
                .flex_1()
                .flex_basis(design::rem(width::SIDE))
                .min_w_0()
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
            let scroller = div()
                .id("models-scroll")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(space::SM)
                .p(space::BLOCK)
                .child(head)
                .child(list);
            let page = div().size_full().flex().flex_col();
            page.children(problem).child(scroller).into_any_element()
        }
    };
    let sheet = sheet(view, cx, &theme, ladder);
    let backs = sheet.is_some() && ladder.touch;
    let back = cx.listener(|view: &mut Models, _: &BackEvent, _, cx| view.dismiss(cx));
    let root = div()
        .id("models")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(page)
        .children(sheet)
        .child(view.told.tells("models-told", view.tells(), cx))
        .when_some(backs.then_some(back), |root, back| root.on_back(back));
    match ladder.touch {
        true => root.into_any_element(),
        false => over(view, root.into_any_element(), cx, &theme, ladder),
    }
}

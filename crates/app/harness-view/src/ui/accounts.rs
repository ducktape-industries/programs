//! The model accounts screen, desktop and phone alike: each account model holds, in the order it asks
//! them (whose, its node's word, the owners group's Up and Down), the add form with the node it
//! goes to and the pasted code, and the provider pick the setup forms draw from the same accounts.
use view::design::{Ladder, size, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{caption, pick, waiting};
use crate::Agents;
use crate::accounts::{Kind, Press, moves};
use crate::words::serving_words;

pub(crate) const ABOUT: &str = "The Claude and ChatGPT subscriptions and API keys the network's nodes serve agents with, each held by the node it was added to.";

pub(crate) const ORDER: &str = "A call asks its provider's accounts from the top: the first one serving takes it, and one its provider limited is passed over until its limit ends. A new account goes last, and a member of the owners group moves one with Up and Down.";

fn pressing(
    press: Press,
    cx: &mut Context<Agents>,
) -> impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static {
    cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.press_account(press.clone(), cx)
    })
}

fn owner_words(account: &model::Account, me: Option<u64>) -> String {
    match me == Some(account.owner) {
        true => "you".into(),
        false => format!("account {}", account.owner),
    }
}

fn node_words(node: &[u8], here: Option<&[u8]>) -> String {
    let short: String = node
        .iter()
        .take(2)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    match here == Some(node) {
        true => format!("{short} · this app's node"),
        false => short,
    }
}

fn state_words(state: &model::State) -> (String, bool) {
    match state {
        model::State::Waiting => ("waiting for its node".into(), false),
        model::State::Ready => ("serving".into(), false),
        model::State::Lapsed(why) => (format!("has to sign in again: {why}"), true),
        model::State::Failed(why) => (format!("its node could not take it: {why}"), true),
    }
}

fn input(field: Input, theme: &Theme) -> Input {
    field
        .h(size::CONTROL)
        .w_full()
        .px(space::SM)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_color(theme.foreground)
}

fn row(
    account: &model::Account,
    [up, down]: [Option<u64>; 2],
    me: Option<u64>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let name = account.name.clone();
    let key = format!("{}-{name}", account.provider);
    let (words, wrong) = state_words(&account.state);
    let state = match wrong {
        true => div().text_color(theme.danger).child(words),
        false => div().text_color(theme.muted).child(words),
    };
    let signs_in = wrong && account.kind == model::Kind::Grant;
    let again = signs_in.then(|| {
        design::button(
            SharedString::from(format!("account-again-{key}")),
            "Sign in again",
            ladder,
            theme,
            pressing(Press::Again(account.clone()), cx),
        )
        .kind(design::Kind::Primary)
    });
    let remove = design::button(
        SharedString::from(format!("account-remove-{key}")),
        "Remove",
        ladder,
        theme,
        pressing(Press::Remove(account.provider.clone(), name.clone()), cx),
    )
    .kind(design::Kind::Quiet);
    let up = up.map(|at| {
        design::button(
            SharedString::from(format!("account-up-{key}")),
            "Up",
            ladder,
            theme,
            pressing(Press::Move(account.provider.clone(), name.clone(), at), cx),
        )
        .kind(design::Kind::Quiet)
    });
    let down = down.map(|at| {
        design::button(
            SharedString::from(format!("account-down-{key}")),
            "Down",
            ladder,
            theme,
            pressing(Press::Move(account.provider.clone(), name.clone(), at), cx),
        )
        .kind(design::Kind::Quiet)
    });
    div()
        .id(SharedString::from(format!("account-{key}")))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .py(space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(design::mono(name).font_weight(FontWeight::MEDIUM))
                .child(caption(
                    format!(
                        "{} · added by {}",
                        account.provider,
                        owner_words(account, me)
                    ),
                    theme,
                )),
        )
        .child(state)
        .children(again)
        .children(up)
        .children(down)
        .child(remove)
}

fn node_choice(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let draft = &view.accounts;
    let placed = match &draft.model_nodes {
        Loadable::Ready(placed) | Loadable::Reloading(placed, _) => placed,
        Loadable::Failed(refusal) => {
            return caption(design::sentence(refusal), theme)
                .id("account-node-refused")
                .into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return design::quiet("Reading…", theme)
                .id("account-node-loading")
                .into_any_element();
        }
    };
    let nodes = &placed.nodes;
    if nodes.is_empty() {
        return caption("No node runs model yet, so no account can be added.", theme)
            .id("account-node-none")
            .into_any_element();
    }
    let here = placed.here.clone();
    let chosen = draft.chosen();
    design::segmented(
        "account-node",
        "Node that holds it",
        ladder,
        theme,
        nodes.iter().position(|node| Some(node) == chosen.as_ref()),
        nodes.iter().enumerate().map(|(place, node)| {
            (
                ElementId::Name(format!("account-node-{place}").into()),
                SharedString::from(node_words(node, here.as_deref())),
            )
        }),
        cx.processor(|view: &mut Agents, place: usize, _, cx| {
            view.press_account(Press::Node(place), cx)
        }),
    )
    .into_any_element()
}

fn form(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Div {
    let draft = &view.accounts;
    let kinds = design::segmented(
        "account-kind",
        "Kind",
        ladder,
        theme,
        Kind::ALL.iter().position(|kind| *kind == draft.kind),
        Kind::ALL.iter().enumerate().map(|(place, kind)| {
            (
                ElementId::Name(format!("account-kind-{place}").into()),
                SharedString::from(kind.label()),
            )
        }),
        cx.processor(|view: &mut Agents, place: usize, _, cx| {
            view.press_account(Press::Kind(place), cx)
        }),
    );
    let node = node_choice(view, cx, theme, ladder);
    let key = draft.kind.plan().is_none().then(|| {
        input(
            Input::new("account-key", &draft.key, "API key").secure(true),
            theme,
        )
        .placeholder("sk-…")
    });
    let next = match &draft.login {
        Some(_) => div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(caption(
                "Open the sign-in page and sign in, then paste here the code it shows, or the address it ended on.",
                theme,
            ))
            .child(design::button(
                "account-open",
                "Open the sign-in page",
                ladder,
                theme,
                pressing(Press::Open, cx),
            ))
            .child(input(
                Input::new("account-pasted", &draft.pasted, "Code"),
                theme,
            ))
            .child(
                design::button(
                    "account-finish",
                    "Finish",
                    ladder,
                    theme,
                    pressing(Press::Finish, cx),
                )
                .kind(design::Kind::Primary),
            ),
        None => div().flex().child(
            design::button(
                "account-add",
                "Continue",
                ladder,
                theme,
                pressing(Press::Add, cx),
            )
            .kind(design::Kind::Primary),
        ),
    };
    let heading = match &draft.again {
        Some(again) => format!("Sign in again: {}", again.name),
        None => "Add a model account".to_owned(),
    };
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(design::heading("account-form", heading, 2, theme))
        .when(draft.again.is_none(), |form| {
            form.child(div().flex().child(kinds))
        })
        .child(div().flex().child(node))
        .children(key)
        .child(next)
}

pub(crate) fn section(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let draft = &view.accounts;
    let body = match &draft.held {
        Loadable::Ready(held) | Loadable::Reloading(held, ..) => {
            let moves = moves(&held.accounts, held.orders);
            let rows: Vec<Stateful<Div>> = view::keyed(&held.accounts, |account| {
                format!("held-{}-{}", account.provider, account.name)
            })
            .zip(moves)
            .map(|((_, account), moves)| row(account, moves, view.me, cx, theme, ladder))
            .collect();
            div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .when(held.accounts.is_empty(), |body| {
                    body.child(caption("No model account yet.", theme))
                })
                .children(rows)
                .into_any_element()
        }
        Loadable::Failed(refusal) => caption(design::sentence(refusal), theme)
            .id("accounts-refused")
            .into_any_element(),
        Loadable::Idle | Loadable::Loading(_) => design::quiet("Reading…", theme)
            .id("accounts-loading")
            .into_any_element(),
    };
    let add = design::button(
        "accounts-add",
        "Add an account…",
        ladder,
        theme,
        pressing(Press::Toggle, cx),
    );
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(space::LG)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(space::HAIR)
                        .child(design::heading(
                            "accounts-title",
                            "Model accounts",
                            1,
                            theme,
                        ))
                        .child(caption(ABOUT, theme))
                        .child(caption(ORDER, theme)),
                )
                .children(view.me.map(|_| add)),
        )
        .child(body)
        .children(draft.problem.clone().map(|problem| {
            div()
                .id("accounts-problem")
                .text_color(theme.danger)
                .child(problem)
        }))
        .children(
            view.me
                .filter(|_| draft.shown)
                .map(|_| form(view, cx, theme, ladder)),
        )
        .into_any_element()
}

// the providers a setup form picks from: each one model holds accounts for, with how many it holds
// and how many are ready now; `set` takes the provider a press picked
pub(crate) fn providers(
    view: &Agents,
    picked: Option<&str>,
    id: &'static str,
    set: impl Fn(&mut Agents, String, &mut Context<Agents>) + Clone + 'static,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(shown) = waiting(id, &view.providers, cx, theme, ladder) {
        return shown;
    }
    let providers = view.providers.ready().map_or(&[][..], Vec::as_slice);
    let rows: Vec<_> = view::keyed(providers, |held| format!("{id}-{}", held.provider))
        .map(|(row_id, held)| {
            let provider = held.provider.clone();
            let (now, tone) = serving_words(held.serving, theme);
            let chose = provider.clone();
            let set = set.clone();
            let choose = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                set(view, chose.clone(), cx);
                cx.notify();
            });
            pick(row_id, picked == Some(provider.as_str()), theme, ladder)
                .on_click(choose)
                .child(
                    design::mono(provider)
                        .text_type(ladder.small)
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child(design::plural(held.accounts as u64, "account", "accounts")),
                )
                .child(
                    div()
                        .flex_none()
                        .text_type(ladder.caption)
                        .text_color(tone)
                        .child(now),
                )
        })
        .collect();
    let unheld = picked
        .filter(|provider| !providers.iter().any(|held| held.provider == *provider))
        .map(|provider| {
            div()
                .id(SharedString::from(format!("{id}-unheld")))
                .text_type(ladder.caption)
                .text_color(theme.danger)
                .child(format!(
                    "The file names provider {provider}, which no node holds an account for: pick one above."
                ))
        });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(rows)
        .children(unheld)
        .when(providers.is_empty(), |list| {
            list.child(design::quiet(
                "No node holds a model account yet: add one under Model accounts.",
                theme,
            ))
        })
        .into_any_element()
}

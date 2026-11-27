//! The model accounts section the routes screen opens with, desktop and phone alike: each account
//! model holds (whose, who uses it, whether its node took it, lapsed or failed it), the node
//! operator's members switch, and the add form with the pasted code.
use view::design::{Ladder, size, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::caption;
use crate::Agents;
use crate::accounts::{Held, Kind, Press, Who};

pub(crate) const ABOUT: &str = "The Claude and ChatGPT subscriptions and API keys the network's nodes serve agents with. One kept for your agents is tried first by them and falls back to every agent's.";

fn pressing(
    press: Press,
    cx: &mut Context<Agents>,
) -> impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static {
    cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.press_account(press.clone(), cx)
    })
}

fn who_words(account: &model::Account) -> &'static str {
    match account.provider.contains('.') {
        true => "its owner's agents first",
        false => "every agent",
    }
}

fn owner_words(account: &model::Account, me: Option<u64>) -> String {
    match (account.owner, me) {
        (None, _) => "the node's operator".into(),
        (Some(owner), Some(me)) if owner == me => "you".into(),
        (Some(owner), _) => format!("account {owner}"),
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
                        "{} · {} · added by {}",
                        account.provider,
                        who_words(account),
                        owner_words(account, me)
                    ),
                    theme,
                )),
        )
        .child(state)
        .children(again)
        .child(remove)
}

fn members_switch(
    held: &Held,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    design::segmented(
        "accounts-members",
        "Who may add accounts",
        ladder,
        theme,
        Some(usize::from(
            held.target
                .as_ref()
                .is_some_and(|target| target.adds.members),
        )),
        ["Only the operator", "Members too"]
            .into_iter()
            .enumerate()
            .map(|(place, label)| {
                (
                    ElementId::Name(format!("accounts-members-{place}").into()),
                    SharedString::from(label),
                )
            }),
        cx.processor(|view: &mut Agents, place: usize, _, cx| {
            view.press_account(Press::MembersAdd(place == 1), cx)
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
    let whos = [Who::Mine, Who::Everyone];
    let who = design::segmented(
        "account-who",
        "Who uses it",
        ladder,
        theme,
        whos.iter().position(|who| *who == draft.who(view.me)),
        ["My agents only", "Every agent"]
            .into_iter()
            .enumerate()
            .map(|(place, label)| {
                (
                    ElementId::Name(format!("account-who-{place}").into()),
                    SharedString::from(label),
                )
            }),
        cx.processor(move |view: &mut Agents, place: usize, _, cx| {
            let who = whos.get(place).copied().unwrap_or_default();
            view.press_account(Press::Who(who), cx)
        }),
    );
    let who = match draft.shares(view.me) {
        true => who.into_any_element(),
        false => caption(
            format!(
                "Kept for your agents: the node it goes to serves no {} account to every agent.",
                draft.kind.provider()
            ),
            theme,
        )
        .id("account-who-mine")
        .into_any_element(),
    };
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
                .child(div().flex().child(who))
        })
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
            let switch = held
                .operator(view.me)
                .then(|| members_switch(held, cx, theme, ladder));
            let rows: Vec<Stateful<Div>> = view::keyed(&held.accounts, |account| {
                format!("held-{}-{}", account.provider, account.name)
            })
            .map(|(_, account)| row(account, view.me, cx, theme, ladder))
            .collect();
            div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .children(switch)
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
                            2,
                            theme,
                        ))
                        .child(caption(ABOUT, theme)),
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

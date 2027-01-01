//! What an agent answers with, picked the one way wherever Agents asks for it (a new agent, an
//! agent's setup, the first team): the provider whose accounts answer, one of its models, how hard
//! it thinks. The accounts themselves are shown and changed in the AI accounts tab, which frames model's own view.
use harness_contract::Thinking;
use model_wire::naming::{self, Naming};
use view::FontWeight;
use view::design::{Ladder, Presses, space};
use view::prelude::*;

use super::{caption, opens_models, picked_row, placeholders, thinking_picker, waiting_as};
use crate::Agents;
use crate::offers::Offers;
use crate::problem::{At, Problem};
use crate::read::{Offered, Provided};
use crate::walked::List;
use crate::words::serving_words;

const NO_MODEL: Words = crate::sentences::this_provider_lists_no_model;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Picked {
    Provider(String),
    Model(String),
    Thinking(Option<Thinking>),
}

pub(crate) enum Named<'a> {
    Typed(&'a TextField, Option<&'a Problem>),
    Chosen(Option<&'a str>),
}

pub(crate) struct Ids {
    pub provider: &'static str,
    pub model: &'static str,
    pub thinking: &'static str,
}

pub(crate) struct Asked<'a> {
    pub ids: Ids,
    pub provider: Option<&'a str>,
    pub model: Named<'a>,
    pub thinking: Option<Thinking>,
    /// The provider named answers without an account, so none of its is missed.
    pub needs_no_account: bool,
}

pub(crate) struct Part {
    pub label: &'static str,
    pub hint: Option<&'static str>,
    pub held: AnyElement,
}

pub(crate) fn parts(
    view: &Agents,
    asked: &Asked<'_>,
    set: impl Fn(&mut Agents, Picked, &mut Context<Agents>) + Clone + 'static,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> [Part; 3] {
    let providers = providers(view, asked, set.clone(), cx, theme, ladder);
    let models = models(view, asked, set.clone(), cx, theme, ladder);
    let typed = match asked.model {
        Named::Typed(field, sent) => {
            let input =
                Input::new(asked.ids.model, field, say!(model)).placeholder("claude-opus-5-5");
            Some(
                design::field(input, ladder, theme)
                    .caption(say!(model_as_its_vendor_names))
                    .when_some(At::Model.says(sent, field), design::Field::problem),
            )
        }
        Named::Chosen(_) => None,
    };
    let picker = thinking_picker(
        asked.ids.thinking,
        asked.thinking,
        ladder,
        theme,
        cx.processor(
            move |view: &mut Agents, thinking: Option<Thinking>, _, cx| {
                set(view, Picked::Thinking(thinking), cx);
            },
        ),
    );
    let thinking = match ladder.touch {
        true => div().flex().flex_col().child(picker),
        false => div().flex().child(picker),
    };
    [
        Part {
            label: say!(provider),
            hint: asked
                .provider
                .filter(|_| !asked.needs_no_account)
                .filter(|provider| provided(&view.offers(), provider).is_some())
                .map(|_| say!(its_accounts_answer_agent_models)),
            held: providers,
        },
        Part {
            label: say!(model),
            hint: typed.is_none().then(|| say!(model_as_its_vendor_names)),
            held: div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(typed)
                .children(models)
                .into_any_element(),
        },
        Part {
            label: say!(thinking),
            hint: Some(say!(how_hard_model_thinks_before)),
            held: thinking.into_any_element(),
        },
    ]
}

fn providers(
    view: &Agents,
    asked: &Asked<'_>,
    set: impl Fn(&mut Agents, Picked, &mut Context<Agents>) + Clone + 'static,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = asked.ids.provider;
    let offers = view.offers();
    if let Some(shown) = waiting_as(
        placeholders::choice,
        id,
        &offers.providers,
        cx,
        theme,
        ladder,
    ) {
        return shown;
    }
    let providers = offers.providers.ready().map_or(&[][..], Vec::as_slice);
    let row_id = |held: &Provided| SharedString::from(format!("{id}-{}", held.provider));
    let accounts = |held: &Provided| say!(count_of_accounts, count = held.accounts);
    let named = |held: &Provided| {
        let settings = asked.provider?;
        held.is_named_by(settings).then_some(settings)
    };
    let presses = providers.iter().map(|held| {
        let chose = named(held).unwrap_or(held.in_settings.as_str()).to_owned();
        let set = set.clone();
        let choose = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            set(view, Picked::Provider(chose.clone()), cx);
        });
        Presses::of(row_id(held)).press(choose)
    });
    let presses: Vec<Presses> = presses.collect();
    let rows = (!presses.is_empty()).then(|| {
        let (list, made) = view.walks(List::Providers, say!(provider), presses, cx);
        let rows = providers.iter().enumerate().map(|(at, held)| {
            let (now, tone) = serving_words(held.serving, theme);
            let heard = design::heard([held.name.clone(), accounts(held), now.clone()]);
            let picked = named(held).is_some();
            let row = picked_row(row_id(held), picked, theme, ladder)
                .child(name(&held.name, ladder))
                .child(
                    design::one_line(design::beside(div()), ladder)
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(accounts(held)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_type(ladder.secondary)
                        .text_color(tone)
                        .child(now),
                );
            made.option(at, row, picked).aria_label(heard)
        });
        let rows: Vec<_> = rows.collect();
        list.flex().flex_col().gap(space::XS).children(rows)
    });
    let unheld = asked
        .provider
        .filter(|_| !providers.is_empty())
        .filter(|provider| !providers.iter().any(|held| held.is_named_by(provider)))
        .map(|provider| {
            let (id, tone, words) = match asked.needs_no_account {
                true => (
                    format!("{id}-no-account"),
                    theme.muted,
                    say!(agent_is_answered_by_provider, provider),
                ),
                false => (
                    format!("{id}-unheld"),
                    theme.danger,
                    say!(file_names_provider_provider_which, provider),
                ),
            };
            div()
                .id(SharedString::from(id))
                .text_type(ladder.secondary)
                .text_color(tone)
                .child(words)
        });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(rows)
        .children(unheld)
        .when(providers.is_empty(), |list| {
            list.child(mended_in_models(
                id,
                say!(no_node_holds_model_account),
                view,
                theme,
                ladder,
            ))
        })
        .into_any_element()
}

fn mended_in_models(
    id: &str,
    words: &'static str,
    view: &Agents,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let models = opens_models(format!("{id}-models"), view, theme, ladder);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(space::SM)
        .child(design::quiet(words, theme))
        .children(models)
}

fn provided<'a>(offers: &'a Offers, provider: &str) -> Option<&'a Provided> {
    let mut held = offers.providers.ready()?.iter();
    held.find(|held| held.is_named_by(provider))
}

pub(crate) fn off_the_list(provider: &str) -> String {
    say!(models_provider_lists_you_can, provider)
}

fn name(words: &str, ladder: &Ladder) -> view::Div {
    div()
        .when(!ladder.narrow, Styled::flex_none)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.to_owned())
}

fn listed(offered: &Offered) -> Vec<naming::Model<'_>> {
    let named = offered.models.iter().map(|model| naming::Model {
        provider: &model.provider,
        id: &model.id,
        name: &model.name,
    });
    named.collect()
}

fn namings(offers: &Offers, provider: &str) -> Vec<(String, Naming)> {
    let held = provided(offers, provider);
    let naming = held.and_then(|held| Some((held.provider.clone(), held.naming.clone()?)));
    naming.into_iter().collect()
}

pub(crate) fn newest(offers: &Offers, offered: &Offered) -> Option<String> {
    let namings = namings(offers, &offered.provider);
    naming::newest(&listed(offered), &namings).map(|model| model.id.to_owned())
}

fn models(
    view: &Agents,
    asked: &Asked<'_>,
    set: impl Fn(&mut Agents, Picked, &mut Context<Agents>) + Clone + 'static,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let (id, provider) = (asked.ids.model, asked.provider?);
    let offers = view.offers();
    if let Some(shown) = waiting_as(placeholders::choice, id, &offers.models, cx, theme, ladder) {
        return Some(shown);
    }
    let offered = offers.models.ready();
    let Some(offered) = offered.filter(|offered| offered.provider == provider) else {
        let reading = placeholders::choice(format!("{id}-loading"), theme, ladder);
        return Some(reading.into_any_element());
    };
    let shown = naming::shown(&listed(offered), &namings(&offers, provider));
    let picked = match asked.model {
        Named::Typed(field, _) => field.text().trim().to_owned(),
        Named::Chosen(_) if shown.is_empty() => {
            let none = mended_in_models(id, NO_MODEL.said(), view, theme, ladder);
            return Some(none.into_any_element());
        }
        Named::Chosen(model) => model.unwrap_or_default().to_owned(),
    };
    let alike = |label: &str| shown.iter().filter(|row| row.label == label).count() > 1;
    let row_id = |row: &naming::Shown<'_>| SharedString::from(format!("{id}-{}", row.model.id));
    let presses = shown.iter().map(|row| {
        let (chose, set) = (row.model.id.to_owned(), set.clone());
        let choose = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            set(view, Picked::Model(chose.clone()), cx);
        });
        Presses::of(row_id(row)).press(choose)
    });
    let presses: Vec<Presses> = presses.collect();
    let rows = (!presses.is_empty()).then(|| {
        let (list, made) = view.walks(List::Models, say!(model), presses, cx);
        let rows = shown.iter().enumerate().map(|(at, row)| {
            let picked = picked == row.model.id;
            let known_by = alike(&row.label).then(|| row.model.id.to_owned());
            let heard = design::heard(
                [Some(row.label.clone()), known_by.clone()]
                    .into_iter()
                    .flatten(),
            );
            let row = picked_row(row_id(row), picked, theme, ladder)
                .child(name(&row.label, ladder))
                .children(known_by.map(|known_by| {
                    design::one_line(design::beside(design::mono(known_by)), ladder)
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                }));
            made.option(at, row, picked).aria_label(heard)
        });
        let rows: Vec<_> = rows.collect();
        list.flex().flex_col().gap(space::XS).children(rows)
    });
    let typed = matches!(asked.model, Named::Typed(..)) & !shown.is_empty();
    let provider = provided(&offers, provider).map_or(provider, |held| held.name.as_str());
    let list = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(typed.then(|| caption(off_the_list(provider), theme)))
        .children(rows);
    Some(list.into_any_element())
}

//! What an agent answers with, picked the one way wherever Agents asks for it (a new agent, an
//! agent's setup, the first team): the provider whose accounts answer, one of its models, how hard
//! it thinks. The accounts themselves are shown and changed in model's own view, Models.
use harness_contract::Thinking;
use model_wire::{naming, sign_in};
use view::FontWeight;
use view::design::{Ladder, space};
use view::prelude::*;

use super::{caption, pick, placeholders, thinking_picker, waiting_as};
use crate::Agents;
use crate::read::Offered;
use crate::words::serving_words;

const PROVIDER_HINT: &str = "Its accounts answer the agent: Models lists them.";
const MODEL_HINT: &str = "The model as its vendor names it, like claude-opus-5-5.";
const THINKING_HINT: &str = "How hard the model thinks before it answers.";
const NO_MODEL: &str = "This provider lists no model yet: look at its accounts in Models.";

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Picked {
    Provider(String),
    Model(String),
    Thinking(Option<Thinking>),
}

pub(crate) enum Named<'a> {
    Typed(&'a TextField),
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
}

pub(crate) struct Part {
    pub label: &'static str,
    pub hint: &'static str,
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
        Named::Typed(field) => {
            let input = Input::new(asked.ids.model, field, "Model").placeholder("claude-opus-5-5");
            Some(design::field(input, ladder, theme))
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
            label: "Provider",
            hint: PROVIDER_HINT,
            held: providers,
        },
        Part {
            label: "Model",
            hint: MODEL_HINT,
            held: div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(typed)
                .children(models)
                .into_any_element(),
        },
        Part {
            label: "Thinking",
            hint: THINKING_HINT,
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
        placeholders::lines,
        id,
        &offers.providers,
        cx,
        theme,
        ladder,
    ) {
        return shown;
    }
    let providers = offers.providers.ready().map_or(&[][..], Vec::as_slice);
    let rows: Vec<_> = view::keyed(providers, |held| format!("{id}-{}", held.provider))
        .map(|(row_id, held)| {
            let (now, tone) = serving_words(held.serving, theme);
            let chose = held.provider.clone();
            let set = set.clone();
            let choose = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                set(view, Picked::Provider(chose.clone()), cx);
            });
            let picked = asked.provider == Some(held.provider.as_str());
            pick(row_id, picked, theme, ladder)
                .on_click(choose)
                .child(name(provider_name(&held.provider), ladder))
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
    let unheld = asked
        .provider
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
                "No node holds a model account yet: add one in Models.",
                theme,
            ))
        })
        .into_any_element()
}

fn provider_name(provider: &str) -> &str {
    sign_in::offering(provider).map_or(provider, |offering| offering.name)
}

pub(crate) fn off_the_list(provider: &str) -> String {
    let provider = provider_name(provider);
    format!("The models {provider} lists. You can also type one that isn’t here.")
}

fn name(words: &str, ladder: &Ladder) -> view::Div {
    div()
        .flex_none()
        .text_type(ladder.small)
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

pub(crate) fn newest(offered: &Offered) -> Option<String> {
    naming::newest(&listed(offered)).map(|model| model.id.to_owned())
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
    if let Some(shown) = waiting_as(placeholders::lines, id, &offers.models, cx, theme, ladder) {
        return Some(shown);
    }
    let offered = offers.models.ready();
    let Some(offered) = offered.filter(|offered| offered.provider == provider) else {
        let reading = placeholders::lines(format!("{id}-loading"), theme, ladder);
        return Some(reading.into_any_element());
    };
    let shown = naming::shown(&listed(offered));
    let picked = match asked.model {
        Named::Typed(field) => field.text().trim().to_owned(),
        Named::Chosen(_) if shown.is_empty() => {
            return Some(design::quiet(NO_MODEL, theme).into_any_element());
        }
        Named::Chosen(model) => model.unwrap_or_default().to_owned(),
    };
    let alike = |label: &str| shown.iter().filter(|row| row.label == label).count() > 1;
    let rows: Vec<_> = view::keyed(&shown, |row| format!("{id}-{}", row.model.id))
        .map(|(row_id, row)| {
            let chose = row.model.id.to_owned();
            let set = set.clone();
            let choose = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                set(view, Picked::Model(chose.clone()), cx);
            });
            pick(row_id, picked == row.model.id, theme, ladder)
                .on_click(choose)
                .child(name(&row.label, ladder))
                .children(alike(&row.label).then(|| {
                    design::mono(row.model.id.to_owned())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                }))
        })
        .collect();
    let typed = matches!(asked.model, Named::Typed(_)) & !shown.is_empty();
    let list = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(typed.then(|| caption(off_the_list(provider), theme)))
        .children(rows);
    Some(list.into_any_element())
}

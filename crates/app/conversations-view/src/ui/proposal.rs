//! The card a message's proposed op draws: what the op does in its program's own words, who
//! signs it and who proposed it, the proposer's reason set apart, who answered, and the verbs.
use chat_contract::Principal;
use conversations_contract::view::Names;
use view::FontWeight;
use view::design::{Ladder, space};
use view::methods::Value;
use view::prelude::*;

use crate::message::ChatMessage;
use crate::proposals::{Card, Offer, Read};
use crate::{Control, Conversation, words};

/// One press a proposal's card offers: its control, its words, its id's last part and its look.
pub(crate) struct Verb {
    pub(crate) control: Control,
    pub(crate) said: &'static str,
    pub(crate) suffix: &'static str,
    pub(crate) kind: design::Kind,
    pub(crate) busy: bool,
}

pub(crate) fn verbs(card: &Card) -> Vec<Verb> {
    let readable = matches!(card.read, Read::Op { .. });
    match card.offer {
        Offer::Nothing => Vec::new(),
        Offer::Post => vec![Verb {
            control: Control::PostOutcome,
            said: words::POST_OUTCOME,
            suffix: "post",
            kind: design::Kind::Primary,
            busy: false,
        }],
        Offer::Open { sending } => {
            let approve = readable.then_some(Verb {
                control: Control::Approve,
                said: words::APPROVE,
                suffix: "approve",
                kind: design::Kind::Primary,
                busy: sending,
            });
            let decline = (!sending).then_some(Verb {
                control: Control::Decline,
                said: words::DECLINE,
                suffix: "decline",
                kind: design::Kind::Outline,
                busy: false,
            });
            approve.into_iter().chain(decline).collect()
        }
    }
}

pub(crate) fn card(
    chat: &Conversation,
    id: &str,
    message: &ChatMessage,
    card: &Card,
    verbs: AnyElement,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let mut lines: Vec<AnyElement> = match &card.read {
        Read::Reading => vec![
            view::design::waiting("proposal-reading", words::READING_PROPOSAL, theme)
                .text_type(ladder.secondary)
                .into_any_element(),
        ],
        Read::Unread(why) => vec![quiet(why.clone(), theme, ladder)],
        Read::Op {
            program,
            role,
            said,
            why,
            ..
        } => {
            let title = div()
                .text_type(ladder.label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(said.title.clone());
            let mut lines = vec![
                title.into_any_element(),
                fact(
                    format!("{id}-program"),
                    words::PROGRAM,
                    program.clone(),
                    theme,
                    ladder,
                ),
            ];
            let vote = role.as_deref().map(words::as_vote);
            lines.extend(vote.map(|said| quiet(said, theme, ladder)));
            lines.extend((said.fields.iter()).enumerate().map(|(n, field)| {
                let shown = value(&field.value, names);
                fact(
                    format!("{id}-field-{n}"),
                    &field.label,
                    shown,
                    theme,
                    ladder,
                )
            }));
            let signer = chat.my_account().map(|me| {
                let name = names.author(&Principal::Account(me));
                quiet(words::signed_as(&name, me), theme, ladder)
            });
            lines.extend(signer);
            lines.push(quiet(words::proposed_by(&message.author), theme, ladder));
            if !why.is_empty() {
                lines.push(reason(why, theme, ladder));
            }
            lines
        }
    };
    lines.extend(card.answered.iter().enumerate().map(|(n, (by, said))| {
        let name = names.author(&Principal::Account(*by));
        fact(
            format!("{id}-answered-{n}"),
            &name,
            said.clone(),
            theme,
            ladder,
        )
    }));
    let trouble = (card.problem.clone()).map(|why| problem(why, theme, ladder));
    let unposted = (card.unposted.clone()).map(|said| problem(said, theme, ladder));
    div()
        .id(id.to_owned())
        .w_full()
        .mt(space::XS)
        .p(space::SM)
        .flex()
        .flex_col()
        .gap(space::XS)
        .rounded_md()
        .border_1()
        .border_color(theme.warning)
        .bg(theme.warning_soft)
        .children(lines)
        .children(trouble)
        .children(unposted)
        .child(verbs)
        .into_any_element()
}

fn quiet(text: String, theme: &Theme, ladder: &Ladder) -> AnyElement {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text)
        .into_any_element()
}

fn problem(text: String, theme: &Theme, ladder: &Ladder) -> AnyElement {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(text)
        .into_any_element()
}

fn fact(id: String, label: &str, shown: String, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let value_id = format!("{id}-value");
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .child(
            div()
                .text_color(theme.muted)
                .child(words::fact_label(label)),
        )
        .child(
            div()
                .id(value_id)
                .min_w(px(0.))
                .text_color(theme.foreground)
                .child(shown),
        )
        .into_any_element()
}

fn reason(why: &str, theme: &Theme, ladder: &Ladder) -> AnyElement {
    div()
        .border_l_2()
        .border_color(theme.border_strong)
        .pl(space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(why.to_owned())
        .into_any_element()
}

fn value(shown: &Value, names: &Names) -> String {
    match shown {
        Value::Text(text) => text.clone(),
        Value::Account(number) => {
            let name = names.author(&Principal::Account(*number));
            words::named_account(&name, *number)
        }
        Value::Key(bytes) | Value::Hash(bytes) => design::preview(bytes),
        Value::Program(name) => name.clone(),
        Value::Amount { value, decimals } => amount(*value, *decimals),
        Value::Time(millis) => design::day(*millis),
        Value::Bytes { len, preview } => words::bytes_of(*len, &design::preview(preview)),
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(|item| value(item, names)).collect();
            items.join(", ")
        }
    }
}

fn amount(value: u128, decimals: u8) -> String {
    let width = usize::from(decimals);
    match 10u128.checked_pow(u32::from(decimals)) {
        Some(scale) if decimals > 0 => format!("{}.{:0width$}", value / scale, value % scale),
        _ => value.to_string(),
    }
}

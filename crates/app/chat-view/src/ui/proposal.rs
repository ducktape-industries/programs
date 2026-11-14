//! The card an ask's proposed op draws for its addressee: what the op does in its program's own
//! words, who signs it and who proposed it, the proposer's reason set apart, and the verbs below.
use chat::Principal;
use chat::view::Names;
use view::FontWeight;
use view::design::{Ladder, space};
use view::methods::Value;
use view::prelude::*;

use crate::message::ChatMessage;
use crate::proposals::{Pressed, Read};
use crate::{Chat, words};

pub(crate) fn card(
    chat: &Chat,
    id: &str,
    message: &ChatMessage,
    (read, pressed): &(Read, Option<Pressed>),
    verbs: AnyElement,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let body: Vec<AnyElement> = match read {
        Read::Reading => vec![quiet(words::READING_PROPOSAL.to_owned(), theme, ladder)],
        Read::Unread(why) => vec![quiet(why.clone(), theme, ladder)],
        Read::Op {
            program, said, why, ..
        } => {
            let title = div()
                .text_type(ladder.label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(said.title.clone());
            let mut lines = vec![
                title.into_any_element(),
                fact(words::PROGRAM, program.clone(), theme, ladder),
            ];
            lines.extend(
                (said.fields.iter())
                    .map(|field| fact(&field.label, value(&field.value, names), theme, ladder)),
            );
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
    let unsent = match pressed {
        Some(Pressed::Unsent(problem)) => Some(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.danger)
                .child(problem.clone()),
        ),
        Some(Pressed::Sent(said)) => Some(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.foreground)
                .child(words::outcome_unposted(said)),
        ),
        _ => None,
    };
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
        .children(body)
        .children(unsent)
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

fn fact(label: &str, shown: String, theme: &Theme, ladder: &Ladder) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .child(
            div()
                .text_color(theme.muted)
                .child(words::fact_label(label)),
        )
        .child(div().text_color(theme.foreground).child(shown))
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

//! An op as a person reads it (`program.describe`): what it does, what it is called where nothing
//! describes it, and a value of its description as one line of text.
use abi::bulk::{self, Bulk};
use futures::future::try_join_all;

use crate::design;
use crate::host::{Error, Host};
use crate::methods::{Description, Field, Outcome, ProgramDescribe, Receipt, Value};
use crate::says;

pub const MOST_READ_FOR_A_ROW: u32 = 64 << 10;

pub async fn op(
    host: &Host,
    target: &str,
    payload: Vec<u8>,
    ran: Option<&Receipt>,
) -> Result<Option<Description>, Error> {
    if target != bulk::PROGRAM {
        let asked = (target.to_owned(), payload);
        return host.ask::<ProgramDescribe>(asked).await;
    }
    let Ok(Bulk { steps }) = abi::decode(&payload) else {
        return Ok(None);
    };
    let outputs = ran.map(outputs).unwrap_or_default();
    let said = steps.iter().enumerate().map(|(at, step)| {
        let earlier = &outputs[..at.min(outputs.len())];
        let whole = bulk::payload(step, earlier).unwrap_or_else(|_| step.payload.clone());
        host.ask::<ProgramDescribe>((step.target.clone(), whole))
    });
    let said = try_join_all(said).await?;
    let did = steps.iter().zip(said).map(|(step, said)| {
        let title = said.map(|said| said.title);
        let title = title.filter(|title| !title.is_empty());
        (step.target.as_str(), title)
    });
    Ok(several(did.collect()))
}

fn outputs(ran: &Receipt) -> Vec<Vec<u8>> {
    let answered = ran.nested.iter().map_while(|step| match &step.outcome {
        Outcome::Applied { output } => Some(output.clone()),
        Outcome::Rejected(_) => None,
    });
    answered.collect()
}

fn several(did: Vec<(&str, Option<String>)>) -> Option<Description> {
    let fields = did.into_iter().map(|(target, title)| Field {
        label: called(target).to_owned(),
        value: Value::Text(title.unwrap_or_else(|| called(target).to_owned())),
    });
    let fields: Vec<Field> = fields.collect();
    let first = text(&fields.first()?.value);
    let title = match fields.len() - 1 {
        0 => first,
        more => says!(
            format!("{first} and {more} more"),
            format!("{first} 외 {more}개")
        ),
    };
    Some(Description { title, fields })
}

pub fn called(target: &str) -> &str {
    match target {
        bulk::PROGRAM => says!("Several changes at once", "여러 변경 사항을 한꺼번에"),
        target => abi::shown_name(target),
    }
}

/// A transaction of which only the program it went to is known, as something done and not a name.
pub fn untold(target: &str) -> String {
    let called = called(target);
    match target {
        bulk::PROGRAM => called.to_owned(),
        _ => {
            let name = design::program_name(called);
            says!(format!("Used {name}"), format!("{name} 사용"))
        }
    }
}

pub fn sized(target: &str, size: u64) -> String {
    let size = says!(
        design::plural(size, "byte", "bytes"),
        format!("{}바이트", design::grouped(size))
    );
    format!("{} · {size}", called(target))
}

pub fn text(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Account(number) => says!(format!("account {number}"), format!("계정 {number}")),
        Value::Key(bytes) | Value::Hash(bytes) => design::preview(bytes),
        Value::Program(name) => name.clone(),
        Value::Amount { value, decimals } => amount(*value, *decimals),
        Value::Time(millis) => design::day(*millis),
        Value::Bytes { len, preview } => {
            let preview = design::preview(preview);
            says!(
                format!("{len} bytes: {preview}"),
                format!("{len}바이트: {preview}")
            )
        }
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(text).collect();
            items.join(", ")
        }
        Value::Op { op, .. } => text(&Value::bytes(op)),
        Value::Item { said, .. } => said.clone(),
    }
}

fn amount(value: u128, decimals: u8) -> String {
    let width = usize::from(decimals);
    match 10u128.checked_pow(u32::from(decimals)) {
        Some(scale) if decimals > 0 => format!("{}.{:0width$}", value / scale, value % scale),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::task::{Context, Poll};

    use abi::bulk::{Fill, Step};

    use super::*;
    use crate::methods::Method;

    fn step(target: &str, payload: &[u8], fills: Vec<Fill>) -> Step {
        Step {
            target: target.to_owned(),
            payload: payload.to_vec(),
            fills,
        }
    }

    fn answered(outcome: Outcome) -> Receipt {
        Receipt {
            program: String::new(),
            outcome,
            events: Vec::new(),
            nested: Vec::new(),
        }
    }

    fn ran(steps: Vec<Receipt>) -> Receipt {
        Receipt {
            nested: steps,
            ..answered(Outcome::Applied { output: Vec::new() })
        }
    }

    fn described(steps: Vec<Step>, ran: Option<&Receipt>) -> Option<Description> {
        let host = Host::default();
        let payload = abi::encode(&Bulk { steps });
        let mut said = Box::pin(op(&host, bulk::PROGRAM, payload, ran));
        let mut cx = Context::from_waker(futures::task::noop_waker_ref());
        if let Poll::Ready(said) = said.as_mut().poll(&mut cx) {
            return said.expect("nothing was asked");
        }
        for request in host.drain_outbox() {
            let (target, payload) = ProgramDescribe::decode_request(&request.payload).unwrap();
            let says = match target.as_str() {
                "quiet" => None,
                target => Some(Description {
                    title: format!("{target} {payload:?}"),
                    fields: Vec::new(),
                }),
            };
            host.fulfill(request.id, Ok(ProgramDescribe::encode_reply(&says)), true);
        }
        match said.as_mut().poll(&mut cx) {
            Poll::Ready(said) => said.expect("each step has its answer"),
            Poll::Pending => panic!("each step has its answer"),
        }
    }

    fn lines(said: &Description) -> Vec<(String, String)> {
        let fields = said.fields.iter();
        fields
            .map(|field| (field.label.clone(), text(&field.value)))
            .collect()
    }

    #[test]
    fn a_bulk_is_said_by_its_first_step_and_how_many_more_ran_with_it() {
        let steps = vec![
            step("task", &[1], Vec::new()),
            step("chat", &[2], Vec::new()),
            step("quiet", &[3], Vec::new()),
        ];
        let said = described(steps, None).expect("a bulk of steps");
        assert_eq!(said.title, "task [1] and 2 more");
        let line = |label: &str, title: &str| (label.to_owned(), title.to_owned());
        assert_eq!(
            lines(&said),
            [
                line("task", "task [1]"),
                line("chat", "chat [2]"),
                line("quiet", "quiet"),
            ]
        );
        let only = described(vec![step("task", &[1], Vec::new())], None);
        assert_eq!(only.expect("a step").title, "task [1]");
        assert_eq!(described(Vec::new(), None), None);
    }

    #[test]
    fn a_step_is_described_with_what_an_earlier_one_answered_it() {
        let fill = Fill {
            step: 0,
            len: 1,
            at: 1,
        };
        let steps = || {
            vec![
                step("task", &[1], Vec::new()),
                step("chat", &[2, 0], vec![fill]),
            ]
        };
        let second = |ran: Option<&Receipt>| lines(&described(steps(), ran).unwrap())[1].1.clone();
        let applied = |output: Vec<u8>| answered(Outcome::Applied { output });
        let whole = ran(vec![applied(vec![9]), applied(Vec::new())]);
        assert_eq!(second(Some(&whole)), "chat [2, 9]");
        assert_eq!(second(None), "chat [2, 0]", "before it runs");
        let refused = Outcome::Rejected(Error::new("unauthorized", "not yours"));
        let cut = ran(vec![answered(refused)]);
        assert_eq!(second(Some(&cut)), "chat [2, 0]", "it never ran");
    }

    #[test]
    fn an_op_nothing_describes_is_called_in_plain_words() {
        assert_eq!(sized("chat", 806), "chat · 806 bytes");
        assert_eq!(called("$programs"), "kernel/programs");
        assert_eq!(called(bulk::PROGRAM), "Several changes at once");
        assert_eq!(untold("ducktape-industries/chat"), "Used chat");
        assert_eq!(untold(bulk::PROGRAM), called(bulk::PROGRAM));
    }
}

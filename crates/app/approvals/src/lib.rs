//! An account asks for a decision or a signature. Only a signature or a program’s own choice
//! can run an op. Each request keeps its words and who answered.
mod ahead;
mod announced;
mod by_trait;
mod decisions;
mod panels;
mod program;
mod reads;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;

sentence::sentences!();

pub use approvals_contract::*;
pub use program::Approvals;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let kept = |path: Vec<String>, said: String| Value::Item {
        program: PROGRAM.to_owned(),
        path,
        said,
    };
    let suggested = |target: &Target, why: &str, signers: &[AccountNumber]| {
        let sends = match target {
            Target::Op { program, .. } => format!("an operation of {program}"),
            Target::Vote { role, .. } => format!("an operation for the {role} role"),
            Target::Choice { program, .. } => format!("a choice of {program}"),
            Target::Ops(ops) => format!("{} operations run as one", ops.len()),
        };
        let signers = signers.iter().copied().map(Value::Account).collect();
        let fields = vec![
            field("why", Value::text(why)),
            field("signers", Value::List(signers)),
        ];
        (format!("Ask for approval of {sends}"), fields)
    };
    let (title, fields) = match op {
        Op::Ask {
            target,
            why,
            signers,
        } => suggested(target, why, signers),
        Op::AskFrom {
            target,
            why,
            signers,
            from,
        } => {
            let (title, mut fields) = suggested(target, why, signers);
            fields.push(field("from", Value::text(from)));
            (title, fields)
        }
        Op::AskDecision {
            asks,
            decision,
            signers,
            from,
        } => (
            asks.clone(),
            vec![
                field("about", Value::text(&decision.about)),
                field("from", Value::text(from)),
                field("points", Value::text(decisions::words(decision))),
                field(
                    "asked",
                    Value::List(signers.iter().copied().map(Value::Account).collect()),
                ),
            ],
        ),
        // Now's list signs these two from its own view, so the app asks on a card of its own. The card
        // knows only these bytes: what it names as kept here, it calls by this program's link labels.
        Op::AnswerDecision { n, answer } => {
            let side = match answer {
                DecisionAnswer::Points { yes } if yes.is_empty() => Some("no"),
                DecisionAnswer::Points { yes } if yes.as_slice() == [0] => Some("yes"),
                _ => None,
            };
            let said = answer.describe();
            let answered = match side {
                Some(side) => kept(vec![n.to_string(), side.to_owned()], said),
                None => Value::text(said),
            };
            let question = kept(vec![n.to_string()], format!("decision {n}"));
            (
                format!("Answer decision {n}"),
                vec![field("question", question), field("answer", answered)],
            )
        }
        Op::AnsweredAt { n, at } => (
            format!("Record the reply to decision {n}"),
            vec![field("at", Value::text(at))],
        ),
        Op::TellEarlier { n } => (format!("Tell those waiting on decision {n}"), Vec::new()),
        Op::Decline { n } => (
            format!("Decline request {n}"),
            vec![field(
                "request",
                kept(vec![n.to_string()], format!("request {n}")),
            )],
        ),
        Op::Withdraw { n } => (format!("Withdraw request {n}"), Vec::new()),
        Op::Ran { n } => (format!("Mark request {n} as completed"), Vec::new()),
        Op::RanAs { n, called } => {
            let names = called.iter().map(|thing| Value::text(&thing.name));
            let mut fields = Vec::new();
            if !called.is_empty() {
                fields.push(field("Names shown", Value::List(names.collect())));
            }
            (format!("Mark request {n} as completed"), fields)
        }
        Op::PassOn { n, to } => {
            let to = to.iter().copied().map(Value::Account).collect();
            (
                format!("Pass request {n} on"),
                vec![field("to", Value::List(to))],
            )
        }
        Op::CarryOn => (
            "Move approvals' older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Settle { key, by, approved } => {
            let answer = match approved {
                true => "approved",
                false => "declined",
            };
            (
                format!("Settle choice {key}: {answer}"),
                vec![field("by", Value::Account(*by))],
            )
        }
        Op::WithdrawChoice { key } => (format!("Withdraw choice {key}"), Vec::new()),
        Op::Decided { role, refused, .. } => (
            format!("Close the approved requests for the {role} role"),
            refused
                .iter()
                .map(|why| field("refused", Value::text(why.clone())))
                .collect(),
        ),
        Op::Voted { role, came, .. } => match came {
            VoteCame::GoesOn(call) => (
                format!("Close the approved requests for the {role} role"),
                vec![field("goes on in", Value::text(call.program.clone()))],
            ),
            VoteCame::Dropped { why, .. } => (
                format!("End the requests for the {role} role that came to nothing"),
                vec![field("why", Value::text(why.clone()))],
            ),
        },
    };
    describe::Description { title, fields }
}

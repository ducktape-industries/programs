//! The `approvals` program: an account suggests one exact op, or several kept all or none, for
//! named people to run themselves, or a program asks a choice of two of its own ops and settles
//! it; each request keeps who answered it.
mod ahead;
mod announced;
mod by_trait;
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
        Op::Decline { n } => (format!("Decline request {n}"), Vec::new()),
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

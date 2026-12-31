//! How much is used of the plans of a person's own that an agent's answers use up, over its tabs: the same
//! words in a window and under a finger, and nothing of an agent that uses up none. What a product doesn't
//! say is told as that, and never shown as a figure.
use abi::open::Open;
use harness_provider_trait::{Lasts, Left, Limit, Plan};
use limits_view::{Drawn, Limit as Used, Said, Since, lasting, lasting_months, of_a_part};
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Agents;

const PLANS: &str = "agent-plans";
const MINUTES_A_MONTH: u64 = 30 * 24 * 60;

pub(super) fn of_agent(
    view: &Agents,
    agent: u64,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Memo> {
    let uses_one = |view: &Agents| {
        let read = view.detail();
        let detail = read.data.ready();
        detail.is_some_and(|detail| !detail.done_whole.plans.is_empty())
    };
    let (theme, ladder) = (*theme, *ladder);
    uses_one(view).then(|| {
        cx.part(PLANS, move |view, _, cx| {
            let read = view.detail();
            let plans = read.data.ready().into_iter();
            let plans = plans
                .flat_map(|detail| &detail.done_whole.plans)
                .enumerate();
            let name = view.agent_name(agent);
            let plans = plans.map(|(at, plan)| {
                let owner = view.agent_name(plan.owner);
                drawn(at, plan, &owner, &name, cx, &theme, &ladder)
            });
            let page = div().id(PLANS).flex().flex_col().gap(space::BLOCK);
            page.children(plans)
        })
    })
}

fn drawn(
    at: usize,
    plan: &Plan,
    owner: &str,
    agent: &str,
    cx: &App,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let id = format!("agent-plan-{at}");
    let product = plan.name.as_str();
    let words = |words: String| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words)
    };
    let block = div()
        .id(SharedString::from(id.clone()))
        .flex()
        .flex_col()
        .gap(space::XS)
        .when(ladder.touch, |block| block.px(space::BLOCK).py(space::MD));
    let told = match &plan.left {
        Left::Unsaid => return block.child(words(say!(plan_unsaid, product))),
        Left::NotYet => words(say!(plan_not_read_yet, agent)),
        Left::Unread { .. } => words(say!(plan_unread, agent)),
        Left::Read {
            at,
            used_since,
            limits,
        } => {
            let since = match used_since {
                true => Since::Used,
                false => Since::Nothing,
            };
            let (limits, read) = (
                called(limits.iter().filter_map(Open::read).collect()),
                (*at, since),
            );
            let said = cx.timed(move |now| Said::of(&limits, Some(read), now));
            let drawn = Drawn {
                rests: false,
                a_line_each: true,
            };
            limits_view::meters(&said.unwrap_or_default(), &id, drawn, ladder, theme)
        }
    };
    let heading = SharedString::from(format!("{id}-heading"));
    let heading = design::heading(heading, say!(owners_plan, owner, product), 2, theme);
    block.child(heading).child(told)
}

/// The limits as they are drawn: those of one part of the plan beside each other, the shortest first. Each
/// is called by how long it runs, and by its product's own name where it names no length or where two would
/// read the same.
fn called(mut limits: Vec<Limit>) -> Vec<Used> {
    let mut parts: Vec<Option<String>> = Vec::new();
    for limit in &limits {
        if !parts.contains(&limit.part) {
            parts.push(limit.part.clone());
        }
    }
    let minutes = |limit: &Limit| match limit.lasts {
        Some(Lasts::Minutes(minutes)) => minutes,
        Some(Lasts::Months(months)) => u64::from(months) * MINUTES_A_MONTH,
        None => u64::MAX,
    };
    limits.sort_by_key(|limit| {
        let part = parts.iter().position(|part| *part == limit.part);
        (part, minutes(limit))
    });
    let by_length: Vec<String> = limits
        .iter()
        .map(|limit| {
            let length = limit.lasts.map(|lasts| match lasts {
                Lasts::Minutes(minutes) => lasting(minutes),
                Lasts::Months(months) => lasting_months(months),
            });
            worded(limit, length.or_else(|| limit.name.clone()))
        })
        .collect();
    let reads_as_another = |at: usize| {
        let mut others = by_length.iter().enumerate();
        others.any(|(other, called)| other != at && *called == by_length[at])
    };
    let limits = limits.iter().enumerate().map(|(at, limit)| Used {
        id: at.to_string(),
        called: match limit.name.clone().filter(|_| reads_as_another(at)) {
            Some(name) => worded(limit, Some(name)),
            None => by_length[at].clone(),
        },
        used: u64::from(limit.used),
        resets: limit.resets,
    });
    limits.collect()
}

fn worded(limit: &Limit, called: Option<String>) -> String {
    match (called, limit.part.clone()) {
        (Some(called), Some(part)) => of_a_part(called, part),
        (Some(called), None) => called,
        (None, Some(part)) => part,
        (None, None) => say!(plan_limit).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(name: Option<&str>, part: Option<&str>, lasts: Option<Lasts>) -> Limit {
        Limit {
            name: name.map(Into::into),
            part: part.map(Into::into),
            lasts,
            used: 0,
            resets: None,
        }
    }

    fn read_as(limits: Vec<Limit>) -> Vec<String> {
        let limits = called(limits).into_iter();
        limits.map(|limit| limit.called).collect()
    }

    const FIVE_HOURS: Option<Lasts> = Some(Lasts::Minutes(300));
    const A_WEEK: Option<Lasts> = Some(Lasts::Minutes(10_080));

    #[test]
    fn a_limit_is_called_by_its_length_and_its_part_and_the_shortest_of_a_part_stands_first() {
        let (gemini, claude) = (Some("Gemini Models"), Some("Claude and GPT models"));
        let limits = vec![
            limit(Some("Weekly Limit"), gemini, A_WEEK),
            limit(Some("Five Hour Limit"), gemini, FIVE_HOURS),
            limit(Some("Weekly Limit"), claude, A_WEEK),
            limit(Some("Five Hour Limit"), claude, FIVE_HOURS),
        ];
        let told = [
            "5 hours, Gemini Models",
            "7 days, Gemini Models",
            "5 hours, Claude and GPT models",
            "7 days, Claude and GPT models",
        ];
        assert_eq!(read_as(limits), told);
    }

    #[test]
    fn two_that_would_read_the_same_go_by_the_names_their_product_gives_them() {
        let limits = vec![
            limit(Some("5-hour limit"), None, FIVE_HOURS),
            limit(Some("Weekly limit"), None, A_WEEK),
            limit(Some("Weekly limit (overage included)"), None, A_WEEK),
        ];
        let told = ["5 hours", "Weekly limit", "Weekly limit (overage included)"];
        assert_eq!(read_as(limits), told);
    }

    #[test]
    fn one_with_no_length_goes_by_its_name_and_one_with_neither_by_its_part() {
        let a_month = Some(Lasts::Months(1));
        let limits = vec![
            limit(Some("Credits"), None, None),
            limit(None, None, a_month),
            limit(None, Some("Fable"), None),
            limit(None, None, None),
        ];
        assert_eq!(read_as(limits), ["1 month", "Credits", "Limit", "Fable"]);
    }
}

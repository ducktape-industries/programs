//! What belongs together: the events that come after one another, as one plan with what is due in
//! it, and what is due by itself.
use std::collections::BTreeMap;

use calendar_contract::{EventId, Shown, Stands};

use crate::days::Day;
use crate::held::Thing;
use crate::laid::{span, touches};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The one it is called by, among the items: what is due last in it, else what comes last.
    pub(crate) named_by: usize,
    /// Everything in it, among the items, in the order it takes place.
    pub(crate) steps: Vec<usize>,
}

fn event(item: &Thing) -> Option<&Shown> {
    match item {
        Thing::Event(shown) if shown.stands == Stands::On => Some(shown),
        _ => None,
    }
}

/// The event that stands for all that one is joined with.
fn first_of(joined: &BTreeMap<EventId, EventId>, event: EventId) -> EventId {
    let mut at = event;
    while let Some(next) = joined.get(&at).filter(|next| **next != at) {
        at = *next;
    }
    at
}

/// The plans on these days, the one that is over first coming first.
pub(crate) fn plans(items: &[Thing], (first, last): (Day, Day)) -> Vec<Plan> {
    let event = |item| {
        let (from, to) = touches(item)?;
        event(item).filter(|_| (from <= last) & (first <= to))
    };
    let mut joined: BTreeMap<EventId, EventId> = BTreeMap::new();
    let mut is_joined: Vec<EventId> = Vec::new();
    for shown in items.iter().filter_map(&event) {
        joined.entry(shown.event).or_insert(shown.event);
        for before in &shown.after {
            joined.entry(*before).or_insert(*before);
            let (one, other) = (first_of(&joined, shown.event), first_of(&joined, *before));
            joined.insert(one.max(other), one.min(other));
            is_joined.extend([shown.event, *before]);
        }
    }
    let mut together: BTreeMap<EventId, Vec<usize>> = BTreeMap::new();
    for (at, item) in items.iter().enumerate() {
        let Some(shown) = event(item) else { continue };
        if shown.due.is_some() | is_joined.contains(&shown.event) {
            let of = first_of(&joined, shown.event);
            together.entry(of).or_default().push(at);
        }
    }
    let starts = |at: usize| span(&items[at]).map(|(starts, _)| starts.count());
    let is_due = |at: usize| event(&items[at]).is_some_and(|shown| shown.due.is_some());
    let mut plans: Vec<Plan> = together
        .into_values()
        .filter_map(|mut steps| {
            // on one day, what is due stands after what leads to it
            steps.sort_by_key(|at| {
                (
                    span(&items[*at]).map(|(starts, _)| starts.day),
                    is_due(*at),
                    starts(*at),
                )
            });
            let due = steps.iter().rev().find(|at| is_due(**at));
            let named_by = *due.or(steps.last())?;
            Some(Plan { named_by, steps })
        })
        .collect();
    plans.sort_by_key(|plan| (starts(plan.named_by), plan.named_by));
    plans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::made::{due, joined, listed, shown};

    const EVER: (Day, Day) = (Day::MIN, Day::MAX);

    #[test]
    fn what_comes_after_one_another_is_one_plan_called_by_what_is_due_in_it() {
        let mut words = joined(
            shown("Write the words", "2027-02-01 09:00", "2027-02-01 09:00"),
            1,
            &[],
        );
        let page = joined(due("Landing page done", "2027-02-05"), 2, &[1, 3]);
        let review = joined(
            shown("Review call", "2027-02-05 10:00", "2027-02-05 11:00"),
            3,
            &[1],
        );
        let launch = joined(
            shown("Launch", "2027-02-09 10:00", "2027-02-09 11:00"),
            4,
            &[2],
        );
        let samples = joined(due("Samples back", "2027-02-02"), 5, &[]);
        let lunch = joined(
            shown("Lunch", "2027-02-05 12:00", "2027-02-05 13:00"),
            6,
            &[],
        );
        let row = listed("Customers", "Corner Loaf", "2027-02-05");
        let items = [launch, page, review, lunch, samples, row, words.clone()];
        let made = plans(&items, EVER);
        assert_eq!(made.len(), 2);
        assert_eq!((made[0].named_by, made[0].steps.clone()), (4, vec![4]));
        assert_eq!(
            (made[1].named_by, made[1].steps.clone()),
            (1, vec![6, 2, 1, 0])
        );
        // what was called off leads to nothing
        if let Thing::Event(shown) = &mut words {
            shown.stands = Stands::CalledOff;
        }
        assert_eq!(plans(&[words], EVER), []);
    }

    #[test]
    fn a_plan_without_anything_due_is_called_by_what_comes_last() {
        let first = joined(
            shown("Pack", "2027-02-01 09:00", "2027-02-01 10:00"),
            1,
            &[],
        );
        let then = joined(
            shown("Move", "2027-02-02 09:00", "2027-02-02 18:00"),
            2,
            &[1],
        );
        let made = plans(&[then, first], EVER);
        assert_eq!((made[0].named_by, made[0].steps.clone()), (0, vec![1, 0]));
    }
}
